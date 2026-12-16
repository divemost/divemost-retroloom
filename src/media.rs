use std::{io::Write, path::Path, time::Duration};

#[derive(Debug, PartialEq, Eq)]
pub enum DownloadError {
    InvalidUrl,
    Transport,
    Http(u16),
    TooLarge,
    InvalidMedia,
    Storage,
    Exists,
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MediaFormat {
    Png,
    Jpeg,
    Mp4,
}

/// ScreenScraper can return media URLs with this placeholder instead of a host.
const SERVER_PLACEHOLDER: &str = "#screenscraperserveur#";

/// Media is served from ScreenScraper hosts such as www, neoclone or clone, not only
/// from the API host. Accept HTTPS on port 443 for screenscraper.fr and its subdomains.
fn trusted_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    host == "screenscraper.fr" || host.ends_with(".screenscraper.fr")
}

fn approved_url(raw: &str) -> Result<reqwest::Url, DownloadError> {
    if raw.len() > 8192 || raw.chars().any(char::is_control) {
        return Err(DownloadError::InvalidUrl);
    }
    let raw = raw.trim();
    let expanded;
    let raw = match raw.strip_prefix(SERVER_PLACEHOLDER) {
        Some(rest) => {
            expanded = format!(
                "https://www.screenscraper.fr/{}",
                rest.trim_start_matches('/')
            );
            expanded.as_str()
        }
        None => raw,
    };
    let url = reqwest::Url::parse(raw).map_err(|_| DownloadError::InvalidUrl)?;
    if url.scheme() != "https"
        || !url.host_str().is_some_and(trusted_host)
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(DownloadError::InvalidUrl);
    }
    Ok(url)
}

fn valid_header(format: MediaFormat, header: &[u8]) -> bool {
    match format {
        MediaFormat::Png => header.starts_with(b"\x89PNG\r\n\x1a\n"),
        MediaFormat::Jpeg => header.starts_with(&[0xff, 0xd8, 0xff]),
        MediaFormat::Mp4 => header.get(4..8) == Some(b"ftyp"),
    }
}

pub async fn fetch(raw_url: &str, video: bool) -> Result<Vec<u8>, DownloadError> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| DownloadError::Transport)?;
    fetch_logged(&client, raw_url, video, &crate::api_log::ApiLog::default()).await
}

/// `client` must refuse redirects. The provider client is reused so media shares its
/// connection pool and connect timeout.
pub(crate) async fn fetch_logged(
    client: &reqwest::Client,
    raw_url: &str,
    video: bool,
    log: &crate::api_log::ApiLog,
) -> Result<Vec<u8>, DownloadError> {
    let url = approved_url(raw_url)
        .inspect_err(|_| log.error("Media URL rejected: not HTTPS on a screenscraper.fr host."))?;
    let limit = if video {
        128 * 1024 * 1024
    } else {
        16 * 1024 * 1024
    };
    let start = log.request(if video { "Video" } else { "Artwork" }, 1);
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .map_err(|_| DownloadError::Transport)?;
    log.response(&response, start);
    if response.status() != reqwest::StatusCode::OK {
        return Err(DownloadError::Http(response.status().as_u16()));
    }
    if response.content_length().is_some_and(|n| n > limit) {
        return Err(DownloadError::TooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| DownloadError::Transport)?
    {
        if (bytes.len() + chunk.len()) as u64 > limit {
            return Err(DownloadError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    log.received(bytes.len(), start);
    Ok(bytes)
}

pub fn decode(bytes: &[u8]) -> Result<image::DynamicImage, DownloadError> {
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(DownloadError::TooLarge);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| DownloadError::InvalidMedia)?;
    reader.limits(limits);
    reader.decode().map_err(|_| DownloadError::InvalidMedia)
}

// Walk a fixed ISO BMFF hierarchy. No allocations or recursion on untrusted box depths.
fn boxes(mut data: &[u8]) -> impl Iterator<Item = Option<(&[u8], &[u8])>> {
    std::iter::from_fn(move || {
        if data.is_empty() {
            return None;
        }
        let size = data
            .get(..4)
            .map(|s| u32::from_be_bytes(s.try_into().unwrap()) as usize)
            .unwrap_or(0);
        if size < 8 || size > data.len() {
            data = &[];
            return Some(None);
        }
        let (atom, rest) = data.split_at(size);
        data = rest;
        Some(Some((&atom[4..8], &atom[8..])))
    })
}

fn video_track(track: &[u8]) -> bool {
    boxes(track).flatten().any(|(tag, mdia)| {
        tag == b"mdia"
            && boxes(mdia)
                .flatten()
                .any(|(tag, handler)| tag == b"hdlr" && handler.get(8..12) == Some(b"vide"))
            && boxes(mdia).flatten().any(|(tag, minf)| {
                tag == b"minf"
                    && boxes(minf).flatten().any(|(tag, stbl)| {
                        tag == b"stbl"
                            && boxes(stbl).flatten().any(|(tag, stsd)| {
                                tag == b"stsd"
                                    && stsd.len() > 16
                                    && boxes(&stsd[8..]).flatten().any(|(codec, description)| {
                                        matches!(
                                            codec,
                                            b"avc1"
                                                | b"avc3"
                                                | b"hev1"
                                                | b"hvc1"
                                                | b"mp4v"
                                                | b"vp09"
                                                | b"av01"
                                        ) && description.len() >= 78
                                    })
                            })
                    })
            })
    })
}

fn valid_mp4(data: &[u8]) -> bool {
    let (mut video, mut payload) = (false, false);
    if !valid_header(MediaFormat::Mp4, data) {
        return false;
    }
    for atom in boxes(data) {
        let Some((tag, body)) = atom else {
            return false;
        };
        match tag {
            b"ftyp" if body.len() < 8 => return false,
            b"moov" => {
                video = boxes(body)
                    .flatten()
                    .any(|(tag, track)| tag == b"trak" && video_track(track))
            }
            b"mdat" => payload |= !body.is_empty(),
            _ => {}
        }
    }
    video && payload
}

pub fn validate(data: &[u8], video: bool) -> Result<MediaFormat, DownloadError> {
    if video {
        if data.len() <= 128 * 1024 * 1024 && valid_mp4(data) {
            return Ok(MediaFormat::Mp4);
        }
    } else {
        for kind in [MediaFormat::Png, MediaFormat::Jpeg] {
            if valid_header(kind, data) {
                decode(data)?;
                return Ok(kind);
            }
        }
    }
    Err(DownloadError::InvalidMedia)
}

use std::sync::atomic::{AtomicBool, Ordering};
fn persist(destination: &Path, bytes: &[u8], stop: &AtomicBool) -> Result<(), DownloadError> {
    let parent = destination
        .parent()
        .filter(|p| crate::roms::safe(p))
        .ok_or(DownloadError::Storage)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|_| DownloadError::Storage)?;
    for chunk in bytes.chunks(65536) {
        if stop.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        temp.write_all(chunk).map_err(|_| DownloadError::Storage)?;
    }
    temp.as_file()
        .sync_all()
        .map_err(|_| DownloadError::Storage)?;
    temp.persist_noclobber(destination).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            DownloadError::Exists
        } else {
            DownloadError::Storage
        }
    })?;
    Ok(())
}

pub async fn download(
    raw_url: &str,
    destination: &Path,
    format: MediaFormat,
) -> Result<(), DownloadError> {
    let bytes = fetch(raw_url, format == MediaFormat::Mp4).await?;
    if validate(&bytes, format == MediaFormat::Mp4)? != format {
        return Err(DownloadError::InvalidMedia);
    }
    persist(destination, &bytes, &AtomicBool::new(false))
}

/// A filename base safe on FAT, exFAT, NTFS and in gamelist paths. ROM names
/// that are valid on Linux can contain characters other filesystems reject.
fn file_base(name: &str) -> String {
    let mut base: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Leave room for "-NN.ext" within the 255-byte name limit.
    if base.len() > 200 {
        let mut end = 200;
        while !base.is_char_boundary(end) {
            end -= 1;
        }
        base.truncate(end);
    }
    let base = base.trim_end_matches(['.', ' ']);
    if base.is_empty() {
        "game".into()
    } else {
        base.to_owned()
    }
}

/// Most numbered alternatives tried when a name holds different media.
const MAX_ALTERNATIVES: u32 = 99;

/// Save validated media as `images/<name>.<ext>` or `videos/<name>.<ext>`, the
/// naming KNULLI's scraper uses (`name` is `<ROM stem>-<type>`, e.g.
/// `Game-thumb`). The extension follows the validated format. A file already
/// holding the same bytes is reused. A file with different bytes is never
/// replaced; the media goes to `<name>-2`, `<name>-3` and so on instead.
pub fn store(
    system: &Path,
    name: &str,
    data: &[u8],
    video: bool,
    stop: &AtomicBool,
) -> Result<String, DownloadError> {
    place(system, name, data, video, stop).map(|(path, _)| path)
}

/// Like [`store`], also reporting whether the file was created (`true`) rather than
/// an identical existing file reused, so a caller can remove only what it added.
pub fn place(
    system: &Path,
    name: &str,
    data: &[u8],
    video: bool,
    stop: &AtomicBool,
) -> Result<(String, bool), DownloadError> {
    use std::{fs, io::Read};
    let ext = match validate(data, video)? {
        MediaFormat::Png => "png",
        MediaFormat::Jpeg => "jpg",
        MediaFormat::Mp4 => "mp4",
    };
    let folder = if video { "videos" } else { "images" };
    let base = file_base(name);
    let dir = system.join(folder);
    if !crate::roms::safe(system) {
        return Err(DownloadError::Storage);
    }
    if !dir.try_exists().map_err(|_| DownloadError::Storage)? {
        fs::create_dir(&dir).map_err(|_| DownloadError::Storage)?;
    }
    if !crate::roms::safe(&dir) {
        return Err(DownloadError::Storage);
    }
    for n in 1..=MAX_ALTERNATIVES {
        let file = if n == 1 {
            format!("{base}.{ext}")
        } else {
            format!("{base}-{n}.{ext}")
        };
        let relative = format!("{folder}/{file}");
        let path = dir.join(&file);
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                match persist(&path, data, stop) {
                    Ok(()) => return Ok((relative, true)),
                    // Created by someone else meanwhile: compare it on the next pass.
                    Err(DownloadError::Exists) => continue,
                    Err(e) => return Err(e),
                }
            }
            // Links, reparse points and folders are never followed or replaced.
            Ok(_) if !crate::roms::safe(&path) || !path.is_file() => continue,
            Ok(_) => {
                let mut existing = Vec::new();
                fs::File::open(&path)
                    .map_err(|_| DownloadError::Storage)?
                    .take(data.len() as u64 + 1)
                    .read_to_end(&mut existing)
                    .map_err(|_| DownloadError::Storage)?;
                if existing == data {
                    return Ok((relative, false));
                }
            }
            Err(_) => return Err(DownloadError::Storage),
        }
    }
    Err(DownloadError::Exists)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_untrusted_origins() {
        assert!(approved_url("https://api.screenscraper.fr/api2/mediaJeu.php").is_ok());
        assert!(
            approved_url("https://neoclone.screenscraper.fr/api2/mediaJeu.php?media=ss").is_ok()
        );
        assert!(approved_url("https://www.screenscraper.fr/medias/1/2/ss.png").is_ok());
        assert_eq!(
            approved_url("#screenscraperserveur#api2/mediaJeu.php?media=ss")
                .unwrap()
                .as_str(),
            "https://www.screenscraper.fr/api2/mediaJeu.php?media=ss"
        );
        assert!(approved_url("http://api.screenscraper.fr/").is_err());
        assert!(approved_url("https://api.screenscraper.fr.example.org/").is_err());
        assert!(approved_url("https://evilscreenscraper.fr/").is_err());
        assert!(approved_url("https://www.screenscraper.fr:8443/").is_err());
        assert!(approved_url("https://user@www.screenscraper.fr/").is_err());
        assert!(approved_url("https://127.0.0.1/").is_err());
    }
    #[test]
    fn file_bases_are_portable() {
        assert_eq!(
            file_base("Zelda: A Link? <EU>-thumb"),
            "Zelda_ A Link_ _EU_-thumb"
        );
        assert_eq!(file_base("a/b\\c"), "a_b_c");
        assert_eq!(file_base("Trailing. "), "Trailing");
        assert_eq!(file_base(""), "game");
        let long = "é".repeat(150);
        let base = file_base(&long);
        assert!(base.len() <= 200 && base.chars().all(|c| c == 'é'));
    }
    #[test]
    fn rejects_html_as_image() {
        assert!(!valid_header(MediaFormat::Png, b"<html>error</html>"));
        assert!(valid_header(MediaFormat::Png, b"\x89PNG\r\n\x1a\n"));
    }
}
#[cfg(test)]
mod validation {
    use super::*;
    #[test]
    fn signatures_alone_are_not_enough() {
        assert_eq!(
            validate(b"\x89PNG\r\n\x1a\n", false),
            Err(DownloadError::InvalidMedia)
        );
        assert_eq!(
            validate(b"1234ftyp", true),
            Err(DownloadError::InvalidMedia)
        );
    }
}

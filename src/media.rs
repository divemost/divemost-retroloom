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

fn approved_url(raw: &str) -> Result<reqwest::Url, DownloadError> {
    let url = reqwest::Url::parse(raw).map_err(|_| DownloadError::InvalidUrl)?;
    if url.scheme() != "https"
        || url.host_str() != Some("api.screenscraper.fr")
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
    let url = approved_url(raw_url)?;
    let limit = if video {
        128 * 1024 * 1024
    } else {
        16 * 1024 * 1024
    };
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|_| DownloadError::Transport)?;
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|_| DownloadError::Transport)?;
    if !response.status().is_success() {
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

fn valid_mp4(mut data: &[u8]) -> bool {
    let (mut video, mut payload) = (false, false);
    if !valid_header(MediaFormat::Mp4, data) {
        return false;
    }
    while data.len() >= 8 {
        let size = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
        if size < 8 || size > data.len() {
            return false;
        }
        match &data[4..8] {
            b"moov" => video = data[8..size].windows(4).any(|s| s == b"vide"),
            b"mdat" => payload = size > 8,
            _ => {}
        }
        data = &data[size..];
    }
    data.is_empty() && video && payload
}

fn validate(data: &[u8], video: bool) -> Result<MediaFormat, DownloadError> {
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

pub fn store(
    system: &Path,
    data: &[u8],
    video: bool,
    stop: &AtomicBool,
) -> Result<String, DownloadError> {
    use sha1::{Digest, Sha1};
    use std::fs;
    let ext = match validate(data, video)? {
        MediaFormat::Png => "png",
        MediaFormat::Jpeg => "jpg",
        MediaFormat::Mp4 => "mp4",
    };
    let folder = if video { "videos" } else { "images" };
    let relative = format!("{folder}/retroloom-{:x}.{ext}", Sha1::digest(data));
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
    let path = system.join(&relative);
    if path.exists() {
        use std::io::Read;
        if !crate::roms::safe(&path) || !path.is_file() {
            return Err(DownloadError::Storage);
        }
        let mut existing = Vec::new();
        fs::File::open(&path)
            .map_err(|_| DownloadError::Storage)?
            .take(data.len() as u64 + 1)
            .read_to_end(&mut existing)
            .map_err(|_| DownloadError::Storage)?;
        if existing != data {
            return Err(DownloadError::Exists);
        }
    } else {
        persist(&path, data, stop)?
    }
    Ok(relative)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_untrusted_origins() {
        assert!(approved_url("https://api.screenscraper.fr/api2/mediaJeu.php").is_ok());
        assert!(approved_url("http://api.screenscraper.fr/").is_err());
        assert!(approved_url("https://api.screenscraper.fr.example.org/").is_err());
        assert!(approved_url("https://127.0.0.1/").is_err());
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

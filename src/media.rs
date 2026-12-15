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
}

#[derive(Clone, Copy)]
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

/// Destination must be selected by the trusted local library layer.
/// Never derive a filesystem path directly from remote metadata.
pub async fn download(
    raw_url: &str,
    destination: &Path,
    format: MediaFormat,
) -> Result<(), DownloadError> {
    let url = approved_url(raw_url)?;
    let limit: u64 = match format {
        MediaFormat::Mp4 => 128 * 1024 * 1024,
        _ => 16 * 1024 * 1024,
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
    let parent = destination.parent().ok_or(DownloadError::Storage)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|_| DownloadError::Storage)?;
    let mut size = 0u64;
    let mut header = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| DownloadError::Transport)?
    {
        if chunk.len() as u64 > limit.saturating_sub(size) {
            return Err(DownloadError::TooLarge);
        }
        size += chunk.len() as u64;
        let needed = 16usize.saturating_sub(header.len()).min(chunk.len());
        header.extend_from_slice(&chunk[..needed]);
        temp.write_all(&chunk).map_err(|_| DownloadError::Storage)?;
    }
    if !valid_header(format, &header) {
        return Err(DownloadError::InvalidMedia);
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

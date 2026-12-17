//! Bounded, session-only diagnostics. Only literal labels and typed metrics cross
//! this boundary. Never send provider strings, paths, request builders or errors.
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Instant, SystemTime},
};

pub const CAPACITY: usize = 500;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Request,
    Reply,
    Warning,
    Error,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Self::Info => "Info",
            Self::Request => "Request",
            Self::Reply => "Response",
            Self::Warning => "Warning",
            Self::Error => "Error",
        }
    }
    pub fn issue(self) -> bool {
        matches!(self, Self::Warning | Self::Error)
    }
}

#[derive(Clone)]
pub struct Entry {
    pub at: SystemTime,
    pub level: Level,
    pub text: String,
}

impl Entry {
    /// The entry's time of day, in the computer's time zone or in UTC.
    pub fn clock(&self, utc: bool) -> String {
        let at = chrono::DateTime::<chrono::Utc>::from(self.at);
        if utc {
            at.format("%H:%M:%S").to_string()
        } else {
            at.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        }
    }
}

/// The last [`CAPACITY`] entries in memory, plus every entry appended to the
/// session's log file when one is set. Both hold the same sanitized lines.
#[derive(Clone, Default)]
pub struct ApiLog {
    entries: Arc<Mutex<VecDeque<Arc<Entry>>>>,
    file: Arc<Mutex<Option<std::io::BufWriter<std::fs::File>>>>,
}

impl ApiLog {
    fn push(&self, level: Level, text: String) {
        let at = SystemTime::now();
        let entry = Arc::new(Entry { at, level, text });
        if let Some(file) = self.file.lock().unwrap().as_mut() {
            use std::io::Write;
            let at = chrono::DateTime::<chrono::Local>::from(at);
            // A full disk only loses log lines, never the scrape.
            let _ = writeln!(
                file,
                "{}  {:8}  {}",
                at.format("%Y-%m-%d %H:%M:%S %:z"),
                level.label(),
                entry.text
            )
            .and_then(|_| file.flush());
        }
        let mut entries = self.entries.lock().unwrap();
        if entries.len() == CAPACITY {
            entries.pop_front();
        }
        entries.push_back(entry);
    }

    /// From now on, also append each entry to `file` (a new session log).
    pub fn save_to(&self, file: std::fs::File) {
        use std::io::Write;
        let mut file = std::io::BufWriter::new(file);
        let _ = writeln!(
            file,
            "Retroloom {} | ScreenScraper API log",
            env!("CARGO_PKG_VERSION")
        )
        .and_then(|_| file.flush());
        *self.file.lock().unwrap() = Some(file);
    }

    pub fn snapshot(&self) -> Vec<Arc<Entry>> {
        self.entries.lock().unwrap().iter().cloned().collect()
    }
    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }
    pub fn note(&self, text: &'static str) {
        self.push(Level::Info, text.into());
    }
    pub fn error(&self, text: &'static str) {
        self.push(Level::Error, text.into());
    }
    pub(crate) fn warning(&self, text: &'static str) {
        self.push(Level::Warning, text.into());
    }
    pub(crate) fn game(&self, index: usize, total: usize, system: Option<u32>) {
        let id = system.map_or_else(|| "unsupported".into(), |n| n.to_string());
        self.push(
            Level::Info,
            format!("Game {index} of {total}  ·  System ID {id}"),
        );
    }
    pub(crate) fn quota(&self, used: u64, limit: u64) {
        self.push(
            Level::Info,
            format!("Daily quota  ·  {used} of {limit} requests used"),
        );
    }
    pub(crate) fn pace(&self, per_minute: u64, interval_ms: u64) {
        self.push(
            Level::Info,
            format!("Rate limit  ·  {per_minute} requests per minute  ·  {interval_ms} ms between requests"),
        );
    }
    pub(crate) fn request(&self, endpoint: &'static str, attempt: u32) -> Instant {
        self.push(
            Level::Request,
            format!("GET {endpoint}  ·  Attempt {attempt}"),
        );
        Instant::now()
    }
    pub(crate) fn response(&self, response: &reqwest::Response, start: Instant) {
        let code = response.status().as_u16();
        let level = match code {
            200 => Level::Reply,
            404 => Level::Warning,
            _ => Level::Error,
        };
        let header = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|h| h.to_str().ok())
            .unwrap_or_default();
        let kind = match header
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "application/json" | "text/json" => "JSON",
            "text/html" => "HTML",
            "application/xml" | "text/xml" => "XML",
            "text/plain" => "Plain text",
            "image/jpeg" => "JPEG",
            "image/png" => "PNG",
            "video/mp4" => "MP4",
            "" => "No content type",
            _ => "Other content type",
        };
        self.push(
            level,
            format!(
                "HTTP {code}  ·  {kind}  ·  {} ms to headers",
                start.elapsed().as_millis()
            ),
        );
    }
    pub(crate) fn received(&self, size: usize, start: Instant) {
        self.push(
            Level::Reply,
            format!(
                "{size} bytes received in {} ms",
                start.elapsed().as_millis()
            ),
        );
    }
    pub(crate) fn media(&self, kind: crate::metadata::MediaKind) {
        self.push(Level::Info, format!("Downloading {kind:?}"));
    }
    pub(crate) fn failure(&self, error: &crate::screenscraper::ApiError) {
        self.push(Level::Error, error.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times_show_in_utc_or_local_time() {
        let entry = Entry {
            at: SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(3661),
            level: Level::Info,
            text: String::new(),
        };
        assert_eq!(entry.clock(true), "01:01:01");
        let local = entry.clock(false);
        assert_eq!((local.len(), &local[2..3], &local[3..]), (8, ":", "01:01"));
    }
    #[test]
    fn entries_are_appended_to_the_session_file() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("session.log");
        let log = ApiLog::default();
        log.note("Before the file.");
        log.save_to(std::fs::File::create(&path).unwrap());
        log.clone().error("Missing game.");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("Retroloom "));
        assert!(text.contains("Error     Missing game."));
        assert!(!text.contains("Before the file."));
    }
    #[test]
    fn bounded_and_shared_until_cleared() {
        let log = ApiLog::default();
        let worker = log.clone();
        worker.note("oldest");
        for _ in 0..CAPACITY {
            worker.note("newer");
        }
        assert_eq!(log.snapshot().len(), CAPACITY);
        assert_eq!(log.snapshot()[0].text, "newer");
        log.clear();
        assert!(worker.snapshot().is_empty());
    }
}

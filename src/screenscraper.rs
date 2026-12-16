use crate::{api_log::ApiLog, roms::Fingerprint};
use serde_json::Value;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::time::{Instant, sleep, sleep_until};
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Credentials {
    pub developer_id: String,
    pub developer_password: String,
    pub username: String,
    pub password: String,
}

impl Credentials {
    fn entry() -> Result<keyring::Entry, ApiError> {
        keyring::Entry::new("org.retroloom.desktop", "screenscraper").map_err(|_| ApiError::Vault)
    }
    pub fn save(&self) -> Result<(), ApiError> {
        self.validate()?;
        let data = serde_json::to_string(self).map_err(|_| ApiError::Vault)?;
        Self::entry()?
            .set_password(&data)
            .map_err(|_| ApiError::Vault)
    }
    pub fn load() -> Result<Self, ApiError> {
        let data = Self::entry()?.get_password().map_err(|_| ApiError::Vault)?;
        serde_json::from_str(&data).map_err(|_| ApiError::Vault)
    }
    pub fn forget() -> Result<(), ApiError> {
        Self::entry()?
            .delete_credential()
            .map_err(|_| ApiError::Vault)
    }
    fn validate(&self) -> Result<(), ApiError> {
        if [
            &self.developer_id,
            &self.developer_password,
            &self.username,
            &self.password,
        ]
        .iter()
        .any(|s| s.trim().is_empty())
        {
            Err(ApiError::MissingCredentials)
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApiError {
    MissingCredentials,
    Vault,
    Transport,
    Authentication,
    RateLimited,
    Http(u16),
    InvalidResponse(&'static str),
    NotFound,
    UnsupportedSystem,
    Ambiguous,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::MissingCredentials => "Enter both developer and account credentials in Settings.",
            Self::Vault => "Cannot access saved account. Check your system keyring.",
            Self::Transport => "Connection failed or timed out.",
            Self::Authentication => "ScreenScraper rejected the credentials.",
            Self::RateLimited => "Quota or request limit reached. Try later.",
            Self::Http(code) => return write!(f, "ScreenScraper returned HTTP {code}"),
            Self::InvalidResponse(reason) => reason,
            Self::NotFound => "No matching game.",
            Self::UnsupportedSystem => "Unsupported system.",
            Self::Ambiguous => "More than one provider match.",
        })
    }
}

fn classify_status(status: u16) -> Result<(), ApiError> {
    match status {
        200 => Ok(()),
        401 | 403 => Err(ApiError::Authentication),
        404 => Err(ApiError::NotFound),
        429..=431 => Err(ApiError::RateLimited),
        other => Err(ApiError::Http(other)),
    }
}

pub struct Client {
    pub(crate) log: ApiLog,
    pub(crate) http: reqwest::Client,
    next: tokio::sync::Mutex<Instant>,
    remaining: AtomicU64,
}

fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

impl Client {
    pub fn new() -> Result<Self, ApiError> {
        Self::with_log(ApiLog::default())
    }
    pub fn with_log(log: ApiLog) -> Result<Self, ApiError> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ApiError::Transport)?;
        Ok(Self {
            log,
            http,
            next: tokio::sync::Mutex::new(Instant::now()),
            remaining: AtomicU64::new(u64::MAX),
        })
    }

    fn update_quota(&self, data: &Value) {
        if let Some(user) = data.pointer("/response/ssuser")
            && let (Some(limit), Some(used)) = (
                number(&user["maxrequestsperday"]),
                number(&user["requeststoday"]),
            )
            && limit > 0
        {
            self.log.quota(used, limit);
            self.remaining
                .fetch_min(limit.saturating_sub(used), Ordering::Relaxed);
        }
    }

    pub(crate) async fn reserve(&self) -> Result<(), ApiError> {
        let mut next = self.next.lock().await;
        self.remaining
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            })
            .map_err(|_| {
                self.log
                    .error("Daily quota exhausted. Request stopped locally.");
                ApiError::RateLimited
            })?;
        sleep_until(*next).await;
        *next = Instant::now() + Duration::from_secs(1);
        Ok(())
    }

    async fn request(
        &self,
        c: &Credentials,
        endpoint: &'static str,
        fields: &[(&str, &str)],
    ) -> Result<Value, ApiError> {
        c.validate()?;
        let request = self
            .http
            .get(format!("https://api.screenscraper.fr/api2/{endpoint}.php"))
            .query(&[
                ("devid", &*c.developer_id),
                ("devpassword", &*c.developer_password),
                ("ssid", &*c.username),
                ("sspassword", &*c.password),
                ("softname", "Retroloom"),
                ("output", "json"),
            ])
            .query(fields);
        let label = match endpoint {
            "ssuserInfos" => "ssuserInfos.php  ·  Account",
            _ if fields.iter().any(|(key, _)| *key == "crc") => "jeuInfos.php  ·  Hash lookup",
            _ => "jeuInfos.php  ·  Filename only",
        };
        self.exchange(request, label).await
    }
    async fn exchange(
        &self,
        request: reqwest::RequestBuilder,
        label: &'static str,
    ) -> Result<Value, ApiError> {
        for attempt in 0..3 {
            self.reserve().await?;
            let start = self.log.request(label, attempt + 1);
            let sent = request.try_clone().ok_or(ApiError::Transport)?.send().await;
            match &sent {
                Ok(response) => self.log.response(response, start),
                Err(e) if e.is_timeout() => self.log.error("Request timed out."),
                Err(e) if e.is_connect() => self.log.error("Could not connect to ScreenScraper."),
                Err(_) => self
                    .log
                    .error("Request failed before receiving a response."),
            }
            if attempt < 2
                && sent.as_ref().map_or_else(
                    |e| e.is_timeout() || e.is_connect(),
                    |r| matches!(r.status().as_u16(), 500 | 502..=504),
                )
            {
                drop(sent);
                self.log.warning(if attempt == 0 {
                    "Retrying in 1 second."
                } else {
                    "Retrying in 2 seconds."
                });
                sleep(Duration::from_secs(1 << attempt)).await;
                continue;
            }
            let mut response = sent.map_err(|_| ApiError::Transport)?;
            classify_status(response.status().as_u16())?;
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| ApiError::Transport)? {
                if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
                    return Err(ApiError::InvalidResponse(
                        "Response exceeds the 4 MiB limit.",
                    ));
                }
                bytes.extend_from_slice(&chunk);
            }
            self.log.received(bytes.len(), start);
            let data = serde_json::from_slice(&bytes).map_err(|_| {
                ApiError::InvalidResponse(if bytes.is_empty() {
                    "ScreenScraper returned an empty body."
                } else {
                    "ScreenScraper returned invalid JSON."
                })
            })?;
            self.update_quota(&data);
            return Ok(data);
        }
        Err(ApiError::Transport)
    }

    pub async fn authenticate(&self, c: &Credentials) -> Result<(), ApiError> {
        let result = self.check_account(c).await;
        match &result {
            Ok(()) => self.log.note("Account verified."),
            Err(e) => self.log.failure(e),
        }
        result
    }
    async fn check_account(&self, c: &Credentials) -> Result<(), ApiError> {
        let data = self.request(c, "ssuserInfos", &[]).await?;
        if data
            .pointer("/response/ssuser/id")
            .and_then(Value::as_str)
            .ok_or(ApiError::InvalidResponse(
                "Missing account ID in response.ssuser.",
            ))?
            .eq_ignore_ascii_case(&c.username)
        {
            Ok(())
        } else {
            Err(ApiError::Authentication)
        }
    }

    pub async fn lookup(
        &self,
        c: &Credentials,
        system: &str,
        filename: &str,
        hash: &Fingerprint,
    ) -> Result<Value, ApiError> {
        let game = self.find(c, system, filename, Some(hash)).await?;
        if game.is_array() {
            Err(ApiError::Ambiguous)
        } else {
            Ok(game)
        }
    }
    pub async fn find(
        &self,
        c: &Credentials,
        system: &str,
        filename: &str,
        hash: Option<&Fingerprint>,
    ) -> Result<Value, ApiError> {
        let id = system_id(system)
            .ok_or(ApiError::UnsupportedSystem)?
            .to_string();
        let mut fields = vec![
            ("systemeid", id.as_str()),
            ("romtype", "rom"),
            ("romnom", filename),
        ];
        let size;
        if let Some(hash) = hash {
            size = hash.size.to_string();
            fields.extend([
                ("romtaille", size.as_str()),
                ("crc", &hash.crc32),
                ("md5", &hash.md5),
                ("sha1", &hash.sha1),
            ]);
        }
        let data = self.request(c, "jeuInfos", &fields).await?;
        Self::extract_game(data)
    }

    fn extract_game(mut data: Value) -> Result<Value, ApiError> {
        if data
            .get("erreur")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
        {
            return Err(ApiError::InvalidResponse(
                "ScreenScraper returned an API error in JSON.",
            ));
        }
        let game = data
            .pointer_mut("/response/jeu")
            .ok_or(ApiError::InvalidResponse(
                "Missing response.jeu in game lookup.",
            ))?;
        if game.as_array().is_some_and(Vec::is_empty) {
            return Err(ApiError::NotFound);
        }
        if game.is_array() || game.is_object() {
            Ok(game.take())
        } else {
            Err(ApiError::InvalidResponse(
                "Expected an object or list in response.jeu.",
            ))
        }
    }
}
pub fn system_id(system: &str) -> Option<u32> {
    match system {
        "megadrive" => Some(1),
        "nes" => Some(3),
        "snes" => Some(4),
        "gb" => Some(9),
        "gbc" => Some(10),
        "n64" => Some(14),
        "nds" => Some(15),
        "gamegear" => Some(21),
        "mastersystem" => Some(2),
        "atari2600" => Some(26),
        "gba" => Some(12),
        "psx" => Some(57),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_http_errors() {
        assert_eq!(classify_status(403), Err(ApiError::Authentication));
        assert_eq!(classify_status(429), Err(ApiError::RateLimited));
        assert_eq!(classify_status(503), Err(ApiError::Http(503)));
        assert_eq!(classify_status(200), Ok(()));
    }
}
#[cfg(test)]
mod quota_tests {
    use super::*;
    #[tokio::test]
    async fn quota_is_a_hard_stop() {
        let c = Client::new().unwrap();
        c.update_quota(&serde_json::json!({"response":{"ssuser":{"maxrequestsperday":"50","requeststoday":49}}}));
        c.reserve().await.unwrap();
        assert_eq!(c.reserve().await, Err(ApiError::RateLimited));
        assert_eq!(
            c.authenticate(&Credentials::default()).await,
            Err(ApiError::MissingCredentials)
        );
    }
}

#[cfg(test)]
mod transport {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    #[test]
    fn distinguishes_no_match_from_malformed_and_api_errors() {
        use serde_json::json;
        assert_eq!(
            Client::extract_game(json!({"response":{"jeu":[]}})),
            Err(ApiError::NotFound)
        );
        for body in [
            json!({"erreur":"private"}),
            json!({"response":{}}),
            json!({"response":{"jeu":"private"}}),
        ] {
            let error = Client::extract_game(body).unwrap_err();
            assert!(matches!(error, ApiError::InvalidResponse(_)));
            assert!(!error.to_string().contains("private"));
        }
    }

    #[tokio::test]
    async fn log_classifies_invalid_response_without_echoing_secrets() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut input = [0; 1024];
            assert!(socket.read(&mut input).unwrap() > 0);
            write!(socket,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html; private-header\r\n\r\n<html>private-body</html>").unwrap();
        });
        let log = ApiLog::default();
        let client = Client::with_log(log.clone()).unwrap();
        let request = client
            .http
            .get(format!("http://{addr}/private-path?sspassword=private-key"));
        let error = client.exchange(request, "jeuInfos.php").await.unwrap_err();
        log.failure(&error);
        server.join().unwrap();
        let entries = log.snapshot();
        assert!(
            entries
                .iter()
                .any(|e| e.text.contains("HTTP 200") && e.text.contains("HTML"))
        );
        assert!(entries.iter().any(|e| e.text.contains("invalid JSON")));
        assert!(
            entries
                .iter()
                .all(|e| !e.text.contains("private") && !e.text.contains("http://"))
        );
    }

    #[tokio::test]
    async fn transient_failure_retries_but_redirects_stop() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for (status, body) in [
                ("503 Unavailable", ""),
                (
                    "200 OK",
                    r#"{"response":{"jeu":{"id":"99"},"ssuser":{"maxrequestsperday":"25","requeststoday":24}}}"#,
                ),
                ("302 Found", ""),
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut input = [0; 1024];
                assert!(socket.read(&mut input).unwrap() > 0);
                write!(socket,"HTTP/1.1 {status}\r\nConnection: close\r\nLocation: /other\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        let client = Client::new().unwrap();
        let request = || client.http.get(format!("http://{addr}/fixture"));
        let start = Instant::now();
        let game = client.exchange(request(), "fixture").await.unwrap();
        assert_eq!(game.pointer("/response/jeu/id").unwrap(), "99");
        assert!(start.elapsed() >= Duration::from_secs(1));
        assert_eq!(
            client.exchange(request(), "fixture").await,
            Err(ApiError::Http(302))
        );
        assert_eq!(
            client.exchange(request(), "fixture").await,
            Err(ApiError::RateLimited)
        );
        server.join().unwrap();
        let entries = client.log.snapshot();
        for marker in [
            "HTTP 503",
            "Retrying",
            "Attempt 2",
            "HTTP 302",
            "quota exhausted",
        ] {
            assert!(entries.iter().any(|e| e.text.contains(marker)), "{marker}");
        }
    }
}

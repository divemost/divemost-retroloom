use crate::{api_log::ApiLog, roms::Fingerprint};
use serde_json::Value;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::time::{Instant, sleep, sleep_until};
mod built_in {
    include!(concat!(env!("OUT_DIR"), "/developer.rs"));
}

/// Retroloom's own developer ID and password, when this build has them
/// (see `build.rs`). Users then only enter their ScreenScraper account.
pub fn built_in_developer() -> Option<(String, String)> {
    let (key, id, password) = built_in::BUILT_IN?;
    let unmask = |data: &[u8]| {
        let bytes = data.iter().enumerate().map(|(i, b)| b ^ key[i % key.len()]);
        String::from_utf8(bytes.collect()).ok()
    };
    Some((unmask(id)?, unmask(password)?))
}

/// A build with Retroloom's developer ID always uses it, so a developer ID left
/// in the keyring by an older build can't override it. Builds without one need
/// both typed values.
fn developer(
    own_id: &str,
    own_password: &str,
    built_in: Option<(String, String)>,
) -> Result<(String, String), ApiError> {
    if let Some(pair) = built_in {
        return Ok(pair);
    }
    match (own_id.trim(), own_password.trim()) {
        (id, password) if !id.is_empty() && !password.is_empty() => {
            Ok((id.to_owned(), password.to_owned()))
        }
        _ => Err(ApiError::MissingCredentials),
    }
}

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
    /// The developer ID and password requests use.
    fn developer(&self) -> Result<(String, String), ApiError> {
        developer(
            &self.developer_id,
            &self.developer_password,
            built_in_developer(),
        )
    }
    fn validate(&self) -> Result<(), ApiError> {
        self.developer()?;
        if [&self.username, &self.password]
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
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::MissingCredentials => {
                if built_in_developer().is_some() {
                    "Enter your ScreenScraper username and password in Settings."
                } else {
                    "Enter both developer and account credentials in Settings."
                }
            }
            Self::Vault => "Cannot access saved account. Check your system keyring.",
            Self::Transport => "Connection failed or timed out.",
            Self::Authentication => "ScreenScraper rejected the credentials.",
            Self::RateLimited => "Quota or request limit reached. Try later.",
            Self::Http(code) => return write!(f, "ScreenScraper returned HTTP {code}"),
            Self::InvalidResponse(reason) => reason,
            Self::NotFound => "No matching game.",
            Self::UnsupportedSystem => "Unsupported system.",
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

struct Pace {
    next: Instant,
    last_reserve: Option<Instant>,
}

impl Pace {
    fn deadline(&self, interval: Duration) -> Instant {
        self.last_reserve
            .map_or(self.next, |last| self.next.max(last + interval))
    }
}

pub struct Client {
    pub(crate) log: ApiLog,
    pub(crate) http: reqwest::Client,
    pace: tokio::sync::Mutex<Pace>,
    remaining: AtomicU64,
    /// Lookups left today for ROMs ScreenScraper doesn't recognise ("KO" requests).
    unrecognised: AtomicU64,
    /// Minimum spacing between requests, from the account's per-minute limit.
    interval_ms: AtomicU64,
}

const MIN_INTERVAL_MS: u64 = 1000;

fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

/// Quota numbers ScreenScraper reports for the signed-in account. A number
/// the `ssuser` response doesn't carry, or that isn't a plain count, is
/// `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccountInfo {
    /// Lookups made today.
    pub requests_today: Option<u64>,
    /// Lookups allowed per day.
    pub requests_per_day: Option<u64>,
    /// Lookups made today for ROMs ScreenScraper doesn't recognise.
    pub unrecognised_today: Option<u64>,
    /// Lookups allowed per day for unrecognised ROMs.
    pub unrecognised_per_day: Option<u64>,
    /// Lookups allowed per minute.
    pub requests_per_minute: Option<u64>,
}

impl AccountInfo {
    /// From one `response.ssuser` object, whose numbers may be strings or
    /// numbers.
    fn parse(user: &Value) -> Self {
        Self {
            requests_today: number(&user["requeststoday"]),
            requests_per_day: number(&user["maxrequestsperday"]),
            unrecognised_today: number(&user["requestskotoday"]),
            unrecognised_per_day: number(&user["maxrequestskoperday"]),
            requests_per_minute: number(&user["maxrequestspermin"]),
        }
    }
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
            pace: tokio::sync::Mutex::new(Pace {
                next: Instant::now(),
                last_reserve: None,
            }),
            remaining: AtomicU64::new(u64::MAX),
            unrecognised: AtomicU64::new(u64::MAX),
            interval_ms: AtomicU64::new(MIN_INTERVAL_MS),
        })
    }

    fn update_quota(&self, data: &Value) {
        let Some(user) = data.pointer("/response/ssuser") else {
            return;
        };
        if let Some(per_minute) = number(&user["maxrequestspermin"]).filter(|n| *n > 0) {
            let interval = 60_000u64.div_ceil(per_minute).max(MIN_INTERVAL_MS);
            if self.interval_ms.swap(interval, Ordering::Relaxed) != interval {
                self.log.pace(per_minute, interval);
            }
        }
        if let (Some(limit), Some(used)) = (
            number(&user["maxrequestskoperday"]),
            number(&user["requestskotoday"]),
        ) && limit > 0
        {
            self.unrecognised
                .fetch_min(limit.saturating_sub(used), Ordering::Relaxed);
        }
        if let (Some(limit), Some(used)) = (
            number(&user["maxrequestsperday"]),
            number(&user["requeststoday"]),
        ) && limit > 0
        {
            self.log.quota(used, limit);
            self.remaining
                .fetch_min(limit.saturating_sub(used), Ordering::Relaxed);
        }
    }

    /// Keep the process-local pacing window alive while the caller still holds
    /// the cross-process online lock. The next process can then start a client
    /// without issuing its first request inside this client's reserved interval.
    pub async fn wait_idle(&self) {
        let pace = self.pace.lock().await;
        let interval = Duration::from_millis(self.interval_ms.load(Ordering::Relaxed));
        sleep_until(pace.deadline(interval)).await;
    }

    pub(crate) async fn reserve(&self) -> Result<(), ApiError> {
        let mut pace = self.pace.lock().await;
        self.remaining
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            })
            .map_err(|_| {
                self.log
                    .error("Daily quota exhausted. Request stopped locally.");
                ApiError::RateLimited
            })?;
        let interval = Duration::from_millis(self.interval_ms.load(Ordering::Relaxed));
        sleep_until(pace.deadline(interval)).await;
        let reserved = Instant::now();
        pace.last_reserve = Some(reserved);
        pace.next = reserved + Duration::from_millis(self.interval_ms.load(Ordering::Relaxed));
        Ok(())
    }

    async fn request(
        &self,
        c: &Credentials,
        endpoint: &'static str,
        fields: &[(&str, &str)],
    ) -> Result<Value, ApiError> {
        c.validate()?;
        let (developer_id, developer_password) = c.developer()?;
        let request = self
            .http
            .get(format!("https://api.screenscraper.fr/api2/{endpoint}.php"))
            .query(&[
                ("devid", &*developer_id),
                ("devpassword", &*developer_password),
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

    /// The signed-in account's quota numbers, from the same single
    /// `ssuserInfos` request `authenticate` makes. A number the response
    /// doesn't carry is `None`.
    pub async fn account(&self, c: &Credentials) -> Result<AccountInfo, ApiError> {
        let data = self.request(c, "ssuserInfos", &[]).await?;
        let user = data
            .pointer("/response/ssuser")
            .ok_or(ApiError::InvalidResponse(
                "Missing account ID in response.ssuser.",
            ))?;
        if user
            .get("id")
            .and_then(Value::as_str)
            .ok_or(ApiError::InvalidResponse(
                "Missing account ID in response.ssuser.",
            ))?
            .eq_ignore_ascii_case(&c.username)
        {
            Ok(AccountInfo::parse(user))
        } else {
            Err(ApiError::Authentication)
        }
    }

    pub async fn authenticate(&self, c: &Credentials) -> Result<(), ApiError> {
        let result = self.account(c).await.map(|_| ());
        match &result {
            Ok(()) => self.log.note("Account verified."),
            Err(e) => self.log.failure(e),
        }
        result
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
        if self.unrecognised.load(Ordering::Relaxed) == 0 {
            self.log
                .error("Daily limit for unrecognised ROMs reached. Lookup stopped locally.");
            return Err(ApiError::RateLimited);
        }
        let result = self
            .request(c, "jeuInfos", &fields)
            .await
            .and_then(Self::extract_game);
        if result == Err(ApiError::NotFound) {
            // A miss counts against the unrecognised-ROM limit. A 404 carries no
            // ssuser counters, so track it locally.
            let _ = self
                .unrecognised
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1));
        }
        result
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
    crate::systems::find(system).map(|s| s.screenscraper)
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
mod developer_tests {
    use super::*;
    fn pair(id: &str, password: &str) -> Option<(String, String)> {
        Some((id.into(), password.into()))
    }
    #[test]
    fn the_built_in_developer_id_comes_back_unmasked() {
        let value = |v: Option<&str>| v.map(str::trim).filter(|v| !v.is_empty()).map(String::from);
        let expected =
            value(option_env!("RETROLOOM_DEVID")).zip(value(option_env!("RETROLOOM_DEVPASSWORD")));
        assert_eq!(built_in_developer(), expected);
    }
    #[test]
    fn the_built_in_developer_id_always_wins_and_otherwise_both_values_are_needed() {
        let app = Ok(("app".into(), "secret".into()));
        assert_eq!(developer("", "", pair("app", "secret")), app);
        assert_eq!(developer("own", "pw", pair("app", "secret")), app);
        assert_eq!(
            developer(" own ", "pw", None),
            Ok(("own".into(), "pw".into()))
        );
        assert_eq!(developer("", "", None), Err(ApiError::MissingCredentials));
        assert_eq!(
            developer("own", "", None),
            Err(ApiError::MissingCredentials)
        );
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

    #[tokio::test]
    async fn wait_idle_keeps_the_reserved_window_until_the_deadline() {
        let client = Client::new().unwrap();
        let deadline = Instant::now() + Duration::from_millis(40);
        client.pace.lock().await.next = deadline;
        client.wait_idle().await;
        assert!(Instant::now() >= deadline);
        // Waiting again does not reserve another request or extend the window.
        client.wait_idle().await;
        assert_eq!(client.pace.lock().await.next, deadline);
    }

    #[tokio::test]
    async fn increased_interval_extends_the_current_reserved_window() {
        let client = Client::new().unwrap();
        client.reserve().await.unwrap();
        let reserved = client.pace.lock().await.last_reserve.unwrap();
        let old_deadline = client.pace.lock().await.next;

        client.update_quota(&serde_json::json!({
            "response": {"ssuser": {"maxrequestspermin": "30"}}
        }));
        assert_eq!(client.interval_ms.load(Ordering::Relaxed), 2000);
        client.wait_idle().await;

        assert!(Instant::now() >= reserved + Duration::from_secs(2));
        assert!(old_deadline < reserved + Duration::from_secs(2));
    }

    #[tokio::test]
    async fn per_minute_and_unrecognised_limits_are_respected() {
        let c = Client::new().unwrap();
        c.update_quota(&serde_json::json!({"response":{"ssuser":{"maxrequestspermin":"40"}}}));
        assert_eq!(c.interval_ms.load(Ordering::Relaxed), 1500);
        c.update_quota(&serde_json::json!({"response":{"ssuser":{"maxrequestspermin":"600"}}}));
        assert_eq!(c.interval_ms.load(Ordering::Relaxed), MIN_INTERVAL_MS);
        c.update_quota(&serde_json::json!({"response":{"ssuser":{"maxrequestskoperday":"8","requestskotoday":8}}}));
        assert_eq!(
            c.find(&Credentials::default(), "gba", "x.gba", None).await,
            Err(ApiError::RateLimited)
        );
        assert!(
            c.log
                .snapshot()
                .iter()
                .any(|e| e.text.contains("unrecognised ROMs"))
        );
    }
}

#[cfg(test)]
mod account_tests {
    use super::*;

    #[test]
    fn account_info_parses_strings_numbers_and_missing_fields() {
        let user = serde_json::json!({
            "requeststoday": "49",
            "maxrequestsperday": 50,
            "requestskotoday": 3,
            "maxrequestskoperday": "8",
            "maxrequestspermin": 40,
        });
        assert_eq!(
            AccountInfo::parse(&user),
            AccountInfo {
                requests_today: Some(49),
                requests_per_day: Some(50),
                unrecognised_today: Some(3),
                unrecognised_per_day: Some(8),
                requests_per_minute: Some(40),
            }
        );
        // Fields the response doesn't carry, or that aren't counts, stay None.
        let partial = serde_json::json!({"requeststoday": "", "maxrequestspermin": "many"});
        assert_eq!(AccountInfo::parse(&partial), AccountInfo::default());
        assert_eq!(
            AccountInfo::parse(&serde_json::json!({})),
            AccountInfo::default()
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

//! Asks GitHub whether a newer Retroloom release is out.
//!
//! One unauthenticated request to the public releases list. Only the
//! User-Agent (`Retroloom/<version>`) identifies the app; nothing about the
//! library, the account or the computer is sent.

use std::{cmp::Ordering, time::Duration};

use serde_json::Value;

pub const RELEASES: &str = "https://github.com/divemost/divemost-retroloom/releases";
pub const API: &str =
    "https://api.github.com/repos/divemost/divemost-retroloom/releases?per_page=30";
/// How long to wait between checks.
pub const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// The releases list is a few kilobytes per release; anything larger is not it.
const MAX_BODY: usize = 2 << 20;

/// A version like `0.1.0`, `v0.2.0-beta.3` or `1.0.0-rc.1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    core: [u64; 3],
    /// alpha 0, beta 1, rc 2 with their number; `None` for a final release.
    pre: Option<(u8, u64)>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        // `u64::from_str` also takes a leading `+`; tags end up in a URL path.
        if !text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            return None;
        }
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut numbers = core.split('.').map(|n| n.parse().ok());
        let core = [numbers.next()??, numbers.next()??, numbers.next()??];
        if numbers.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => None,
            Some(pre) => {
                let (stage, n) = pre.split_once('.')?;
                let stage = ["alpha", "beta", "rc"].iter().position(|s| *s == stage)?;
                Some((stage as u8, n.parse().ok()?))
            }
        };
        Some(Self { core, pre })
    }
    pub fn is_prerelease(&self) -> bool {
        self.pre.is_some()
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        // A final release comes after all of its alphas, betas and release candidates.
        let rank = |v: &Self| v.pre.map_or((1, 0, 0), |(stage, n)| (0, stage, n));
        self.core
            .cmp(&other.core)
            .then(rank(self).cmp(&rank(other)))
    }
}
impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Whether `tag` names a later version than `current`.
pub fn is_newer(tag: &str, current: &str) -> bool {
    matches!((Version::parse(tag), Version::parse(current)), (Some(t), Some(c)) if t > c)
}

/// The tag of the newest published release later than `current`, from GitHub's
/// releases list. People on a beta also hear about newer betas; people on a
/// final release only about final releases.
pub fn newest(releases: &Value, current: &str) -> Option<String> {
    let current = Version::parse(current)?;
    releases
        .as_array()?
        .iter()
        .filter(|r| r["draft"] != Value::Bool(true))
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            let version = Version::parse(tag)?;
            let offered = current.is_prerelease() || !version.is_prerelease();
            (offered && version > current).then(|| (version, tag.to_owned()))
        })
        .max_by_key(|(version, _)| *version)
        .map(|(_, tag)| tag)
}

/// The release page for a tag. Tags that don't parse as a version get the
/// releases list, so nothing from the response ends up in the address as is.
pub fn release_page(tag: &str) -> String {
    if Version::parse(tag).is_some() {
        format!("{RELEASES}/tag/{tag}")
    } else {
        RELEASES.to_owned()
    }
}

/// Fetches the releases list from `url` and returns the newest tag later than
/// `current`, or `None` when this is the newest. Errors are plain text.
pub async fn check(url: &str, current: &str) -> Result<Option<String>, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(format!("Retroloom/{current}"))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(format!("GitHub answered {}", response.status()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| e.without_url().to_string())?
    {
        if body.len() + chunk.len() > MAX_BODY {
            return Err("The releases list is unexpectedly large".into());
        }
        body.extend_from_slice(&chunk);
    }
    let releases: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    Ok(newest(&releases, current))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    #[test]
    fn versions_order_alphas_betas_candidates_then_the_release() {
        let order = [
            "0.1.0-alpha.2",
            "0.1.0-beta.1",
            "v0.1.0-beta.2",
            "0.1.0-beta.10",
            "0.1.0-rc.1",
            "0.1.0",
            "0.1.1-beta.1",
            "0.2.0",
            "1.0.0",
        ];
        for pair in order.windows(2) {
            assert!(is_newer(pair[1], pair[0]), "{} > {}", pair[1], pair[0]);
            assert!(!is_newer(pair[0], pair[1]), "{} < {}", pair[0], pair[1]);
        }
        assert!(!is_newer("0.1.0-beta.1", "0.1.0-beta.1"));
        for bad in [
            "",
            "v",
            "1.0",
            "1.0.0.0",
            "1.0.0-beta",
            "1.0.0-dev.1",
            "x.1.0",
            "1.0.0-beta.x",
            "+1.0.0",
            "1.+0.0",
            "1.0.0-beta.+1",
            "1.0.0 ",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
            assert!(!is_newer(bad, "0.0.1"), "{bad}");
        }
    }

    #[test]
    fn betas_hear_of_newer_betas_and_releases_only_of_releases() {
        let releases = json!([
            {"tag_name": "v0.3.0", "draft": true, "prerelease": false},
            {"tag_name": "v0.2.0-beta.1", "draft": false, "prerelease": true},
            {"tag_name": "v0.1.0", "draft": false, "prerelease": false},
            {"tag_name": "nightly", "draft": false, "prerelease": true},
            {"tag_name": "v0.1.0-beta.2", "draft": false, "prerelease": true},
            {"tag_name": "v0.1.0-beta.1", "draft": false, "prerelease": true}
        ]);
        assert_eq!(
            newest(&releases, "0.1.0-beta.1").as_deref(),
            Some("v0.2.0-beta.1")
        );
        assert_eq!(newest(&releases, "0.1.0").as_deref(), None);
        assert_eq!(newest(&releases, "0.0.9").as_deref(), Some("v0.1.0"));
        assert_eq!(newest(&releases, "0.2.0-beta.1"), None);
        assert_eq!(newest(&json!({"message": "Not Found"}), "0.1.0"), None);
    }

    #[test]
    fn release_pages_only_take_version_tags() {
        assert_eq!(
            release_page("v0.1.0-beta.2"),
            "https://github.com/divemost/divemost-retroloom/releases/tag/v0.1.0-beta.2"
        );
        assert_eq!(release_page("v1.0.0/../../evil"), RELEASES);
        assert_eq!(release_page("v1.0.0?x=1"), RELEASES);
        assert_eq!(release_page("v+1.0.0"), RELEASES);
    }

    fn serve_once(status: &str, body: String) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/releases", listener.local_addr().unwrap());
        let status = status.to_owned();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let n = stream.read(&mut request).unwrap();
            let reply = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&request[..n]).into_owned()
        });
        (url, server)
    }

    fn run<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn check_reads_the_list_and_names_itself_only_by_version() {
        let body = json!([{"tag_name": "v0.1.0-beta.2", "draft": false}]).to_string();
        let (url, server) = serve_once("200 OK", body);
        assert_eq!(
            run(check(&url, "0.1.0-beta.1")),
            Ok(Some("v0.1.0-beta.2".into()))
        );
        let request = server.join().unwrap().to_ascii_lowercase();
        assert!(request.starts_with("get /releases "));
        assert!(request.contains("user-agent: retroloom/0.1.0-beta.1\r\n"));
        assert!(!request.contains("cookie") && !request.contains("authorization"));
    }

    #[test]
    fn check_reports_errors_instead_of_guessing() {
        let (url, server) = serve_once("403 Forbidden", "{}".into());
        assert!(run(check(&url, "0.1.0")).unwrap_err().contains("403"));
        server.join().unwrap();
        let (url, server) = serve_once("200 OK", "not json".into());
        assert!(run(check(&url, "0.1.0")).is_err());
        server.join().unwrap();
    }
}

use super::*;
use crate::{engine::Provider, roms::Fingerprint, screenscraper::AccountInfo, systems::KNULLI};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io,
    path::Path,
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Capture {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn fake_credentials() -> Result<Credentials, ApiError> {
    Ok(Credentials {
        developer_id: "private-dev".into(),
        developer_password: "private-dev-password".into(),
        username: "private-user".into(),
        password: "private-password".into(),
    })
}

fn forbidden_credentials() -> Result<Credentials, ApiError> {
    panic!("a usage error must not read the keyring")
}

fn test_env(dir: &Path) -> (Env, Capture, Capture) {
    let stdout = Capture::default();
    let stderr = Capture::default();
    let env = Env::new(
        Some(dir.to_path_buf()),
        dir.join("default-storage"),
        fake_credentials,
        stdout.clone(),
        stderr.clone(),
        false,
    );
    (env, stdout, stderr)
}

fn save_settings(dir: &Path, saved: &SavedSettings) {
    let preferences = ron::to_string(saved).unwrap();
    let outer = ron::to_string(&BTreeMap::from([("preferences", preferences)])).unwrap();
    std::fs::write(dir.join("app.ron"), outer).unwrap();
}

struct Mock;

struct MockProvider;

impl Provider for MockProvider {
    async fn game(
        &self,
        _system: &str,
        _name: &str,
        _hash: Option<&Fingerprint>,
    ) -> Result<Value, ApiError> {
        Ok(json!({
            "noms": [{"region": "wor", "text": "Café 🎮"}],
            "synopsis": [{"langue": "en", "text": "Story"}]
        }))
    }

    async fn media(&self, _url: &str, _video: bool) -> Result<Vec<u8>, ApiError> {
        panic!("the fixture has no media URLs")
    }
}

impl OnlineClient for Mock {
    fn account(
        &self,
        _credentials: &Credentials,
    ) -> impl Future<Output = Result<AccountInfo, ApiError>> {
        std::future::ready(Ok(AccountInfo {
            requests_today: Some(4),
            requests_per_day: Some(50),
            ..AccountInfo::default()
        }))
    }

    fn authenticate(
        &self,
        _credentials: &Credentials,
    ) -> impl Future<Output = Result<(), ApiError>> {
        std::future::ready(Ok(()))
    }

    fn provider<'a>(&'a self, _credentials: &'a Credentials) -> impl Provider + 'a {
        MockProvider
    }

    fn wait_idle(&self) -> impl Future<Output = ()> {
        std::future::ready(())
    }
}

fn assert_private(output: &str) {
    for secret in [
        "private-user",
        "private-password",
        "private-dev",
        "sspassword",
        "devpassword",
        "http",
    ] {
        assert!(!output.contains(secret), "output leaked {secret}: {output}");
    }
}

#[test]
fn systems_json_happy_path() {
    let temp = tempfile::tempdir().unwrap();
    let (env, stdout, stderr) = test_env(temp.path());
    let code = run_with(["retroloom", "systems", "--json"], &env, |_| {
        Ok::<_, ApiError>(Mock)
    });
    assert_eq!(code, 0, "{}", stderr.text());
    let value: Value = serde_json::from_str(&stdout.text()).unwrap();
    assert_eq!(value["schema"], 1);
    assert_eq!(value["ok"], true);
    assert_eq!(value["systems"].as_array().unwrap().len(), KNULLI.len());
}

#[test]
fn scan_json_happy_path() {
    let temp = tempfile::tempdir().unwrap();
    let card = temp.path().join("card");
    std::fs::create_dir_all(card.join("gba")).unwrap();
    std::fs::write(card.join("gba/a.gba"), b"fixture").unwrap();
    let (env, stdout, stderr) = test_env(temp.path());
    let card = card.to_string_lossy().into_owned();
    let code = run_with(
        ["retroloom", "scan", &card, "--json", "--defaults"],
        &env,
        |_| Ok::<_, ApiError>(Mock),
    );
    assert_eq!(code, 0, "{}", stderr.text());
    let value: Value = serde_json::from_str(&stdout.text()).unwrap();
    assert_eq!(value["games"][0]["path"], "gba/a.gba");
    assert_eq!(value["games"][0]["action"], "look_up");
    assert_eq!(value["systems"][0]["to_look_up"], 1);
}

#[test]
fn account_json_happy_path_is_private() {
    let temp = tempfile::tempdir().unwrap();
    let saved = SavedSettings {
        log_dir: temp.path().join("logs"),
        ..SavedSettings::default()
    };
    save_settings(temp.path(), &saved);
    let (env, stdout, stderr) = test_env(temp.path());
    let code = run_with(["retroloom", "account", "--json"], &env, |_| {
        Ok::<_, ApiError>(Mock)
    });
    assert_eq!(code, 0, "{}", stderr.text());
    let value: Value = serde_json::from_str(&stdout.text()).unwrap();
    assert_eq!(value["account"], "verified");
    assert_eq!(value["quota"]["requests_today"], 4);
    assert!(value["quota"]["requests_per_minute"].is_null());
    assert_private(&format!("{}{}", stdout.text(), stderr.text()));
}

#[test]
fn scrape_without_a_write_flag_is_usage_before_any_service() {
    let temp = tempfile::tempdir().unwrap();
    let stdout = Capture::default();
    let stderr = Capture::default();
    let env = Env::new(
        Some(temp.path().join("missing-settings")),
        temp.path().join("default-storage"),
        forbidden_credentials,
        stdout.clone(),
        stderr.clone(),
        false,
    );
    let missing = temp.path().join("missing-card");
    let missing = missing.to_string_lossy().into_owned();
    let code = run_with(["retroloom", "scrape", &missing, "--json"], &env, |_| {
        panic!("a usage error must not construct a provider");
        #[allow(unreachable_code)]
        Ok::<_, ApiError>(Mock)
    });
    assert_eq!(code, 2);
    let value: Value = serde_json::from_str(&stdout.text()).unwrap();
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["exit"], 2);
    assert!(stdout.text().contains("Add --dry-run"));
}

#[test]
fn scrape_dry_run_happy_path_escapes_json_and_writes_no_gamelist() {
    let temp = tempfile::tempdir().unwrap();
    let card = temp.path().join("card");
    std::fs::create_dir_all(card.join("gba")).unwrap();
    std::fs::write(card.join("gba/a.gba"), b"fixture").unwrap();
    let saved = SavedSettings {
        log_dir: temp.path().join("logs"),
        ..SavedSettings::default()
    };
    save_settings(temp.path(), &saved);
    let (env, stdout, stderr) = test_env(temp.path());
    let card_arg = card.to_string_lossy().into_owned();
    let code = run_with(
        [
            "retroloom",
            "scrape",
            &card_arg,
            "--dry-run",
            "--show-xml",
            "--json",
        ],
        &env,
        |_| Ok::<_, ApiError>(Mock),
    );
    assert_eq!(code, 0, "{}", stderr.text());
    let raw = stdout.text();
    assert!(raw.contains(r"Caf\u00e9 \ud83c\udfae"), "{raw}");
    let value: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(value["summary"]["prepared"], 1);
    assert_eq!(value["summary"]["systems_written"], 0);
    assert!(
        value["systems"][0]["proposed_gamelist"]
            .as_str()
            .unwrap()
            .contains("Café 🎮")
    );
    assert!(!card.join("gba/gamelist.xml").exists());
    assert!(!card.join("gba/images").exists());
    assert_private(&format!("{}{}", raw, stderr.text()));
}

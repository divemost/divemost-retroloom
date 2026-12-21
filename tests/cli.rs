//! Integration tests for the command line library API.
//!
//! Every online command uses a mock provider, a fake credential loader and a
//! temporary settings directory, so no test reaches the network, the real
//! keyring or the real settings folder. Tests share the process-global signal
//! handler and counters, so they run one at a time.

use retroloom::{
    api_log::ApiLog,
    cli::{self, Env, OnlineClient, settings::SavedSettings},
    engine::{self, Options, Plan, Policy, Provider},
    gamelist, library,
    roms::Fingerprint,
    screenscraper::{AccountInfo, ApiError, Credentials},
    storage::{self, Keep},
    systems::{self, ARCHIVES, Identity, KNULLI},
};
use serde_json::{Value, json};
#[cfg(unix)]
use std::time::Duration;
use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

static SERIAL: Mutex<()> = Mutex::new(());
static LOADER_CALLS: AtomicUsize = AtomicUsize::new(0);
static FACTORY_CALLS: AtomicUsize = AtomicUsize::new(0);

/// Serialize tests and reset the call counters they inspect.
fn serial() -> MutexGuard<'static, ()> {
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    LOADER_CALLS.store(0, Ordering::SeqCst);
    FACTORY_CALLS.store(0, Ordering::SeqCst);
    guard
}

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

#[cfg(unix)]
#[derive(Clone, Default)]
struct InterruptingWriter(Arc<AtomicBool>);

#[cfg(unix)]
impl Write for InterruptingWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !self.0.swap(true, Ordering::SeqCst) {
            // Deliver the second interrupt while the listener is blocked in
            // its first diagnostic write. The persistent stream must retain it.
            unsafe {
                assert_eq!(raise(2), 0, "raise(SIGINT) failed");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn fake_credentials() -> Credentials {
    Credentials {
        developer_id: "devpassword-fixture".into(),
        developer_password: "sspassword-fixture".into(),
        username: "mock-user-secret".into(),
        password: "mock-pass-secret".into(),
    }
}

fn fake_loader() -> Result<Credentials, ApiError> {
    LOADER_CALLS.fetch_add(1, Ordering::SeqCst);
    Ok(fake_credentials())
}

fn missing_loader() -> Result<Credentials, ApiError> {
    LOADER_CALLS.fetch_add(1, Ordering::SeqCst);
    Err(ApiError::MissingCredentials)
}

fn vault_loader() -> Result<Credentials, ApiError> {
    LOADER_CALLS.fetch_add(1, Ordering::SeqCst);
    Err(ApiError::Vault)
}

fn test_env(
    settings_dir: &Path,
    loader: fn() -> Result<Credentials, ApiError>,
) -> (Env, Capture, Capture) {
    let stdout = Capture::default();
    let stderr = Capture::default();
    let env = Env::new(
        Some(settings_dir.to_path_buf()),
        settings_dir.join("default-storage"),
        loader,
        stdout.clone(),
        stderr.clone(),
        false,
    );
    (env, stdout, stderr)
}

fn assert_private(stdout: &str, stderr: &str) {
    let combined = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    for secret in [
        "devpassword-fixture",
        "sspassword-fixture",
        "mock-user-secret",
        "mock-pass-secret",
        "devpassword",
        "sspassword",
        "http",
    ] {
        assert!(
            !combined.contains(secret),
            "output leaked {secret}: {combined}"
        );
    }
}

fn run_cli<'a, P, F>(
    args: impl AsRef<[&'a str]>,
    env: &Env,
    stdout: &Capture,
    stderr: &Capture,
    factory: F,
) -> i32
where
    P: OnlineClient,
    F: FnOnce(ApiLog) -> Result<P, ApiError>,
{
    let args = args.as_ref();
    let code = cli::run_with(args.iter().copied(), env, factory);
    assert_private(&stdout.text(), &stderr.text());
    code
}

fn json_output(stdout: &Capture) -> Value {
    let raw = stdout.text();
    serde_json::from_str(&raw).unwrap_or_else(|error| panic!("invalid JSON ({error}): {raw}"))
}

fn save_settings(dir: &Path, saved: &SavedSettings) {
    fs::create_dir_all(dir).unwrap();
    let preferences = ron::to_string(saved).unwrap();
    let outer = ron::to_string(&BTreeMap::from([("preferences", preferences)])).unwrap();
    fs::write(dir.join("app.ron"), outer).unwrap();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Behavior {
    Ok,
    Ambiguous,
    RateLimited,
    Escapes,
    #[cfg(unix)]
    Cancel,
    #[cfg(unix)]
    CancelWait,
}

struct Mock {
    behavior: Behavior,
}

struct MockProvider {
    behavior: Behavior,
}

#[cfg(unix)]
unsafe extern "C" {
    fn raise(signal: i32) -> i32;
}

impl Provider for MockProvider {
    async fn game(
        &self,
        system: &str,
        name: &str,
        _hash: Option<&Fingerprint>,
    ) -> Result<Value, ApiError> {
        assert_eq!(system, "gba");
        assert!(name.ends_with(".gba"), "unexpected game name: {name}");
        match self.behavior {
            Behavior::Ok => Ok(json!({
                "noms": [{"region": "eu", "text": "Test Title"}],
                "synopsis": [{"langue": "en", "text": "Test description"}],
                "medias": [
                    {"type": "ss", "region": "eu", "url": "mock:screen", "width": "640"},
                    {"type": "box-2D", "region": "eu", "url": "mock:cover", "width": "640"},
                    {"type": "wheel", "region": "eu", "url": "mock:logo", "width": "640"}
                ]
            })),
            Behavior::Ambiguous => Ok(json!([
                {"id": "11", "noms": [{"region": "eu", "text": "First"}]},
                {"id": 12, "noms": [{"region": "eu", "text": "Second"}]}
            ])),
            Behavior::RateLimited => Err(ApiError::RateLimited),
            Behavior::Escapes => Ok(json!({
                "noms": [{"region": "eu", "text": "Bad \u{001b}]52;c;AAAA\u{0007} and \u{001b}[2J"}]
            })),
            #[cfg(unix)]
            Behavior::Cancel => {
                // The CLI installs a Ctrl+C handler; delivering SIGINT to
                // ourselves exercises the real cancellation path.
                unsafe {
                    assert_eq!(raise(2), 0, "raise(SIGINT) failed");
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
                Ok(json!({
                    "noms": [{"region": "eu", "text": "Cancelled Title"}]
                }))
            }
            #[cfg(unix)]
            Behavior::CancelWait => Ok(json!({
                "noms": [{"region": "eu", "text": "Completed Title"}]
            })),
        }
    }

    async fn media(&self, url: &str, video: bool) -> Result<Vec<u8>, ApiError> {
        assert!(!video, "no video was selected");
        assert!(url.starts_with("mock:"), "unexpected media URL: {url}");
        Ok(include_bytes!("../packaging/retroloom.png").to_vec())
    }
}

impl OnlineClient for Mock {
    fn account(
        &self,
        _credentials: &Credentials,
    ) -> impl Future<Output = Result<AccountInfo, ApiError>> {
        std::future::ready(Ok(AccountInfo::default()))
    }

    fn authenticate(
        &self,
        _credentials: &Credentials,
    ) -> impl Future<Output = Result<(), ApiError>> {
        std::future::ready(Ok(()))
    }

    fn provider<'a>(&'a self, _credentials: &'a Credentials) -> impl Provider + 'a {
        MockProvider {
            behavior: self.behavior,
        }
    }

    fn wait_idle(&self) -> impl Future<Output = ()> {
        #[cfg(unix)]
        {
            let cancel = self.behavior == Behavior::CancelWait;
            async move {
                if cancel {
                    unsafe {
                        assert_eq!(raise(2), 0, "raise(SIGINT) failed");
                    }
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
        }
        #[cfg(not(unix))]
        {
            std::future::ready(())
        }
    }
}

fn factory_for(behavior: Behavior) -> impl FnOnce(ApiLog) -> Result<Mock, ApiError> {
    move |_log| {
        FACTORY_CALLS.fetch_add(1, Ordering::SeqCst);
        Ok(Mock { behavior })
    }
}

fn card_with_unlisted_game(temp: &Path) -> PathBuf {
    let card = temp.join("card");
    fs::create_dir_all(card.join("gba")).unwrap();
    fs::write(card.join("gba/a.gba"), b"fixture-rom").unwrap();
    card
}

fn saved_settings(temp: &Path) -> SavedSettings {
    SavedSettings {
        options: Options {
            backup_dir: temp.join("backups"),
            ..Options::default()
        },
        log_dir: temp.join("logs"),
        keep_logs: Keep(3),
        ..SavedSettings::default()
    }
}

#[test]
fn usage_errors_exit_2_without_service_calls() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let missing_card = temp.path().join("missing-card");
    let missing_card = missing_card.to_string_lossy().into_owned();
    let missing_settings = temp.path().join("missing-settings");
    let card = card_with_unlisted_game(temp.path());
    let card_arg = card.to_string_lossy().into_owned();

    // Scrape needs exactly one write flag.
    let (env, stdout, stderr) = test_env(&missing_settings, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &missing_card, "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 2, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["command"], "scrape");
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["exit"], 2);
    assert_eq!(value["error"]["code"], "usage");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Add --dry-run to preview or --yes to write."),
        "{value}"
    );
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
    assert!(!missing_settings.exists());
    assert!(!missing_settings.join("online.lock").exists());

    let (env, stdout, stderr) = test_env(&missing_settings, fake_loader);
    let code = run_cli(
        [
            "retroloom",
            "scrape",
            &missing_card,
            "--dry-run",
            "--yes",
            "--json",
        ],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 2, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["exit"], 2);
    assert_eq!(value["error"]["code"], "usage");
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
    assert!(!missing_settings.exists());

    // An unknown --game is a usage error after the offline card scan, before
    // any keyring or provider use.
    for extra in [
        vec![
            "retroloom",
            "scan",
            &card_arg,
            "--game",
            "gba/missing.gba",
            "--json",
            "--defaults",
        ],
        vec![
            "retroloom",
            "scrape",
            &card_arg,
            "--dry-run",
            "--game",
            "gba/missing.gba",
            "--json",
            "--defaults",
        ],
    ] {
        let (env, stdout, stderr) = test_env(&missing_settings, fake_loader);
        let code = run_cli(
            extra.as_slice(),
            &env,
            &stdout,
            &stderr,
            factory_for(Behavior::Ok),
        );
        assert_eq!(code, 2, "{}{}", stdout.text(), stderr.text());
        let value = json_output(&stdout);
        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["exit"], 2);
        assert_eq!(value["error"]["code"], "usage");
        assert_eq!(
            value["error"]["message"],
            "Game not found in this card: gba/missing.gba"
        );
        assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
        assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
        assert!(!missing_settings.exists());
    }

    // A language outside metadata::LANGUAGES is rejected before card access.
    for extra in [
        vec![
            "retroloom",
            "scan",
            &missing_card,
            "--language",
            "zz",
            "--json",
            "--defaults",
        ],
        vec![
            "retroloom",
            "scrape",
            &missing_card,
            "--dry-run",
            "--language",
            "zz",
            "--json",
            "--defaults",
        ],
    ] {
        let (env, stdout, stderr) = test_env(&missing_settings, fake_loader);
        let code = run_cli(
            extra.as_slice(),
            &env,
            &stdout,
            &stderr,
            factory_for(Behavior::Ok),
        );
        assert_eq!(code, 2, "{}{}", stdout.text(), stderr.text());
        let value = json_output(&stdout);
        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["exit"], 2);
        assert_eq!(value["error"]["code"], "usage");
        let message = value["error"]["message"].as_str().unwrap();
        assert!(message.contains("Unsupported language 'zz'"), "{message}");
        assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
        assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
        assert!(!missing_settings.exists());
    }
}

#[test]
fn json_stderr_filters_controls_from_invalid_game_paths() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let card_arg = card.to_string_lossy().into_owned();
    let requested = "gba/\u{001b}[2J.gba";
    let (env, stdout, stderr) = test_env(temp.path(), fake_loader);
    let code = run_cli(
        [
            "retroloom",
            "scan",
            &card_arg,
            "--game",
            requested,
            "--json",
            "--defaults",
        ],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 2, "{}{}", stdout.text(), stderr.text());
    let diagnostic = stderr.text();
    assert!(!diagnostic.contains('\u{001b}'), "{diagnostic:?}");
    assert!(diagnostic.contains('\u{fffd}'), "{diagnostic:?}");
    assert!(!stdout.text().contains('\u{001b}'));
    assert!(
        json_output(&stdout)["error"]["message"]
            .as_str()
            .unwrap()
            .contains(requested)
    );
}

#[test]
fn systems_json_matches_knulli_and_accepts_every_extension() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let (env, stdout, stderr) = test_env(temp.path(), fake_loader);
    let code = run_cli(
        ["retroloom", "systems", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
    let value = json_output(&stdout);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["command"], "systems");
    assert_eq!(value["ok"], true);
    assert_eq!(value["profile"], "knulli");
    let systems = value["systems"].as_array().unwrap();
    assert_eq!(systems.len(), KNULLI.len());
    for (entry, system) in systems.iter().zip(KNULLI) {
        assert_eq!(entry["folder"], system.folder);
        assert_eq!(entry["screenscraper_id"], system.screenscraper);
        let identity = match system.identity {
            Identity::Cartridge => "cartridge",
            Identity::Arcade => "arcade",
            Identity::Disc => "disc",
        };
        assert_eq!(entry["identity"], identity, "{}", system.folder);
        let mut expected = system.extensions.to_vec();
        if system.identity == Identity::Cartridge {
            expected.extend(ARCHIVES.iter().copied());
        }
        let extensions: Vec<&str> = entry["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|extension| extension.as_str().unwrap())
            .collect();
        assert_eq!(extensions, expected, "{}", system.folder);
        for extension in &extensions {
            assert!(system.accepts(extension), "{}: {extension}", system.folder);
        }
        assert!(systems::find(system.folder).is_some());
    }
}

#[test]
fn scan_reports_plans_media_states_markers_and_shadowed_paths() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = temp.path().join("card");
    let gba = card.join("gba");
    fs::create_dir_all(gba.join("images")).unwrap();
    for name in ["a", "b", "c", "d", "e"] {
        fs::write(gba.join(format!("{name}.gba")), format!("rom-{name}")).unwrap();
    }
    for name in ["a-image.png", "a-thumb.png", "a-marquee.png", "b-image.png"] {
        fs::write(gba.join("images").join(name), b"png").unwrap();
    }
    let xml = r#"<gameList>
  <game>
    <path>./a.gba</path>
    <name>Complete</name>
    <desc>Complete description</desc>
    <scrap name="ScreenScraper" date="20240101T000000" />
    <image>./images/a-image.png</image>
    <thumbnail>./images/a-thumb.png</thumbnail>
    <marquee>./images/a-marquee.png</marquee>
  </game>
  <game>
    <path>./b.gba</path>
    <name>Needs Media</name>
    <desc>Description</desc>
    <scrap name="ScreenScraper" date="20240101T000000" />
    <image>./images/b-image.png</image>
  </game>
  <game>
    <path>./c.gba</path>
    <name>Broken</name>
    <desc>Description</desc>
    <scrap name="ScreenScraper" date="20240101T000000" />
    <image>./images/c-image.png</image>
  </game>
  <game>
    <path>E:\old\e.gba</path>
    <name>Shadowed</name>
  </game>
</gameList>
"#;
    fs::write(gba.join("gamelist.xml"), xml).unwrap();

    // Expected decisions come from the same engine::plan the engine uses.
    let (root, games) = library::read(&card, "", &AtomicBool::new(false)).unwrap();
    assert_eq!(root, card);
    let (index, unresolved) = {
        let saved = gamelist::read(&gba).unwrap().unwrap();
        gamelist::survey(&saved, Some("gba")).unwrap()
    };
    let mut expected_plans: HashMap<String, Plan> = HashMap::new();
    for game in &games {
        let relative = format!("gba/{}", &game.key[2..]);
        let plan = engine::plan(
            &Options::default(),
            &game.dir,
            index.get(&game.key),
            &unresolved,
            &game.key,
        );
        expected_plans.insert(relative, plan);
    }
    assert_eq!(expected_plans.len(), 5);

    let card_arg = card.to_string_lossy().into_owned();
    let (env, stdout, stderr) = test_env(temp.path(), fake_loader);
    let code = run_cli(
        ["retroloom", "scan", &card_arg, "--json", "--defaults"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
    let value = json_output(&stdout);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["command"], "scan");
    assert_eq!(value["ok"], true);
    assert_eq!(
        value["card"],
        std::path::absolute(&card).unwrap().display().to_string()
    );
    assert_eq!(value["settings"]["source"], "defaults");
    assert_eq!(value["settings"]["policy"], "fill");
    assert_eq!(
        value["settings"]["media"],
        json!(["screenshot", "box2d", "logo"])
    );
    assert_eq!(value["settings"]["media_only"], false);
    assert_eq!(value["settings"]["refresh_metadata"], false);
    assert_eq!(
        value["systems"],
        json!([{
            "folder": "gba",
            "screenscraper_id": 12,
            "games": 5,
            "to_look_up": 3,
            "complete": 1,
            "shadowed": 1
        }])
    );
    let output_games = value["games"].as_array().unwrap();
    assert_eq!(output_games.len(), 5);

    // Every reported action and reason equals engine::plan's decision.
    for game in output_games {
        let path = game["path"].as_str().unwrap();
        let plan = *expected_plans.get(path).unwrap();
        let (action, reason) = match plan {
            Plan::LookUp => ("look_up", None),
            Plan::Skip(reason) => ("skip", Some(reason)),
            Plan::Shadowed => (
                "shadowed",
                Some("listed in gamelist.xml under a path Retroloom can't match"),
            ),
        };
        assert_eq!(game["action"], action, "{path}: {game}");
        assert_eq!(game["reason"].as_str(), reason, "{path}: {game}");
    }

    let find = |path: &str| -> &Value {
        output_games
            .iter()
            .find(|game| game["path"] == path)
            .unwrap_or_else(|| panic!("missing game {path}"))
    };
    let all_missing = json!({
        "box2d": "missing",
        "box3d": "missing",
        "screenshot": "missing",
        "logo": "missing",
        "fanart": "missing",
        "video": "missing"
    });

    let a = find("gba/a.gba");
    assert_eq!(a["listed"], true);
    assert_eq!(a["title"], "Complete");
    assert_eq!(a["scrape_marker"], true);
    assert_eq!(a["metadata"], json!({"name": true, "desc": true}));
    assert_eq!(a["action"], "skip");
    assert_eq!(
        a["reason"],
        "Skipped because this game already has a scrape marker. Use Refresh metadata to update it."
    );
    assert_eq!(
        a["media"],
        json!({
            "box2d": "present",
            "box3d": "missing",
            "screenshot": "present",
            "logo": "present",
            "fanart": "missing",
            "video": "missing"
        })
    );

    let b = find("gba/b.gba");
    assert_eq!(b["listed"], true);
    assert_eq!(b["title"], "Needs Media");
    assert_eq!(b["scrape_marker"], true);
    assert_eq!(b["metadata"], json!({"name": true, "desc": true}));
    assert_eq!(b["action"], "look_up");
    assert!(b["reason"].is_null());
    assert_eq!(
        b["media"],
        json!({
            "box2d": "missing",
            "box3d": "missing",
            "screenshot": "present",
            "logo": "missing",
            "fanart": "missing",
            "video": "missing"
        })
    );

    let c = find("gba/c.gba");
    assert_eq!(c["listed"], true);
    assert_eq!(c["scrape_marker"], true);
    assert_eq!(c["action"], "look_up");
    assert!(c["reason"].is_null());
    let mut c_media = all_missing.clone();
    c_media["screenshot"] = json!("broken");
    assert_eq!(c["media"], c_media);

    let d = find("gba/d.gba");
    assert_eq!(d["listed"], false);
    assert!(d["title"].is_null());
    assert_eq!(d["scrape_marker"], false);
    assert_eq!(d["metadata"], json!({"name": false, "desc": false}));
    assert_eq!(d["action"], "look_up");
    assert!(d["reason"].is_null());
    assert_eq!(d["media"], all_missing);

    let e = find("gba/e.gba");
    assert_eq!(e["listed"], false);
    assert!(e["title"].is_null());
    assert_eq!(e["scrape_marker"], false);
    assert_eq!(e["metadata"], json!({"name": false, "desc": false}));
    assert_eq!(e["action"], "shadowed");
    assert_eq!(
        e["reason"],
        "listed in gamelist.xml under a path Retroloom can't match"
    );
    assert_eq!(e["media"], all_missing);
}

#[test]
fn scrape_yes_writes_gamelist_and_backup_then_fill_rerun_skips() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let old = "<gameList>\n  <game><path>./a.gba</path><name>Old</name></game>\n</gameList>\n";
    fs::write(card.join("gba/gamelist.xml"), old).unwrap();
    let settings_dir = temp.path().join("settings");
    let saved = saved_settings(temp.path());
    let backups = saved.options.backup_dir.clone();
    let logs = saved.log_dir.clone();
    save_settings(&settings_dir, &saved);
    let card_arg = card.to_string_lossy().into_owned();

    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--yes", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 1);
    let value = json_output(&stdout);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["command"], "scrape");
    assert_eq!(value["ok"], true);
    assert_eq!(value["mode"], "write");
    assert_eq!(value["summary"]["prepared"], 1);
    assert_eq!(value["summary"]["skipped"], 0);
    assert_eq!(value["summary"]["failed"], 0);
    assert_eq!(value["summary"]["systems_written"], 1);
    assert_eq!(value["summary"]["cancelled"], false);
    assert_eq!(value["games"][0]["status"], "saved");
    assert_eq!(value["systems"][0]["folder"], "gba");
    assert_eq!(value["systems"][0]["written"], true);
    let backup_reported = value["systems"][0]["backup"].as_str().unwrap();
    let backup_path = PathBuf::from(backup_reported);
    assert!(
        backup_path.starts_with(&backups),
        "{backup_reported} not under {}",
        backups.display()
    );
    assert_eq!(fs::read_to_string(&backup_path).unwrap(), old);
    assert!(
        backup_path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("gamelist-")
    );
    let xml = fs::read_to_string(card.join("gba/gamelist.xml")).unwrap();
    for part in [
        "<name>Old</name>",
        "<desc>Test description</desc>",
        "<retroloom_names>eu · Test Title</retroloom_names>",
        "<scrap name=\"ScreenScraper\"",
        "<image>./images/a-image.png</image>",
        "<thumbnail>./images/a-thumb.png</thumbnail>",
        "<marquee>./images/a-marquee.png</marquee>",
    ] {
        assert!(xml.contains(part), "{part} missing from {xml}");
    }
    assert!(!xml.contains("<name>Test Title</name>"), "{xml}");
    for file in [
        "images/a-image.png",
        "images/a-thumb.png",
        "images/a-marquee.png",
    ] {
        assert!(card.join("gba").join(file).is_file(), "{file}");
    }
    let log_files: Vec<_> = fs::read_dir(&logs)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        log_files.iter().any(|name| name.starts_with("cli-")),
        "{log_files:?}"
    );

    // Fill sees the marker and all selected media present, so the rerun skips
    // before taking the online lock, reading credentials or calling the factory.
    LOADER_CALLS.store(0, Ordering::SeqCst);
    FACTORY_CALLS.store(0, Ordering::SeqCst);
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--yes", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
    let value = json_output(&stdout);
    assert_eq!(value["ok"], true);
    assert_eq!(value["summary"]["prepared"], 0);
    assert_eq!(value["summary"]["skipped"], 1);
    assert_eq!(value["summary"]["systems_written"], 0);
    assert_eq!(value["games"][0]["status"], "skipped");
    assert_eq!(
        value["games"][0]["note"],
        "Skipped because this game already has a scrape marker. Use Refresh metadata to update it."
    );
    assert_eq!(value["systems"][0]["written"], false);
    assert!(value["systems"][0]["backup"].is_null());
    assert_eq!(
        fs::read_to_string(card.join("gba/gamelist.xml")).unwrap(),
        xml
    );
}

#[test]
fn defaults_write_logs_and_backups_only_under_the_environment_base() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    fs::write(
        card.join("gba/gamelist.xml"),
        "<gameList>\n  <game><path>./a.gba</path><name>Old</name></game>\n</gameList>\n",
    )
    .unwrap();
    let settings_dir = temp.path().join("settings");
    let default_dir = settings_dir.join("default-storage");
    let card_arg = card.to_string_lossy().into_owned();
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        [
            "retroloom",
            "scrape",
            &card_arg,
            "--yes",
            "--json",
            "--defaults",
        ],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    let backup = PathBuf::from(value["systems"][0]["backup"].as_str().unwrap());
    assert!(backup.starts_with(default_dir.join("Backup")), "{backup:?}");
    assert!(backup.is_file());
    let logs = default_dir.join("Logs");
    let log_files: Vec<_> = fs::read_dir(&logs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(log_files.len(), 1, "{log_files:?}");
    assert!(log_files[0].starts_with(&default_dir));
    assert!(
        log_files[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("cli-")
    );
}

#[test]
fn ambiguous_match_exits_1_with_choices_and_match_rerun_saves() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let settings_dir = temp.path().join("settings");
    save_settings(&settings_dir, &saved_settings(temp.path()));
    let card_arg = card.to_string_lossy().into_owned();

    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--yes", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ambiguous),
    );
    assert_eq!(code, 1, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["exit"], 1);
    assert_eq!(value["error"]["code"], "problems");
    assert_eq!(value["summary"]["prepared"], 0);
    assert_eq!(value["summary"]["needs_choice"], 1);
    assert_eq!(value["summary"]["systems_written"], 0);
    assert_eq!(value["games"][0]["status"], "needs_match");
    let choices: Vec<String> = value["games"][0]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|choice| choice.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(choices, ["First (#11)", "Second (#12)"]);
    assert!(!card.join("gba/gamelist.xml").exists());
    assert!(stderr.text().contains("need a choice"), "{}", stderr.text());

    LOADER_CALLS.store(0, Ordering::SeqCst);
    FACTORY_CALLS.store(0, Ordering::SeqCst);
    let match_arg = format!("gba/a.gba={}", choices[1]);
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        [
            "retroloom",
            "scrape",
            &card_arg,
            "--yes",
            "--json",
            "--match",
            &match_arg,
        ],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ambiguous),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 1);
    let value = json_output(&stdout);
    assert_eq!(value["ok"], true);
    assert_eq!(value["summary"]["prepared"], 1);
    assert_eq!(value["summary"]["needs_choice"], 0);
    assert_eq!(value["summary"]["systems_written"], 1);
    assert_eq!(value["games"][0]["status"], "saved");
    let xml = fs::read_to_string(card.join("gba/gamelist.xml")).unwrap();
    assert!(xml.contains("<name>Second</name>"), "{xml}");
    assert!(!xml.contains("<name>First</name>"), "{xml}");
    assert!(xml.contains("<scrap name=\"ScreenScraper\""), "{xml}");
}

#[test]
fn provider_rate_limit_exits_6_and_stops() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let settings_dir = temp.path().join("settings");
    save_settings(&settings_dir, &saved_settings(temp.path()));
    let card_arg = card.to_string_lossy().into_owned();
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--dry-run", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::RateLimited),
    );
    assert_eq!(code, 6, "{}{}", stdout.text(), stderr.text());
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 1);
    let value = json_output(&stdout);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "quota");
    assert_eq!(value["error"]["exit"], 6);
    assert_eq!(value["error"]["message"], ApiError::RateLimited.to_string());
    assert_eq!(value["summary"]["failed"], 1);
    assert_eq!(value["summary"]["blocked"], true);
    assert_eq!(value["summary"]["cancelled"], false);
    assert_eq!(value["summary"]["systems_written"], 0);
    assert_eq!(value["games"][0]["status"], "failed");
    assert_eq!(
        value["games"][0]["error"],
        ApiError::RateLimited.to_string()
    );
    assert!(!card.join("gba/gamelist.xml").exists());
    assert!(!card.join("gba/images").exists());
}

#[test]
fn missing_credentials_and_vault_exit_4_before_any_log() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let settings_dir = temp.path().join("settings");
    let saved = saved_settings(temp.path());
    let logs = saved.log_dir.clone();
    save_settings(&settings_dir, &saved);
    let card_arg = card.to_string_lossy().into_owned();

    for (label, loader, expected) in [
        (
            "missing_credentials",
            missing_loader as fn() -> Result<Credentials, ApiError>,
            ApiError::MissingCredentials.to_string(),
        ),
        (
            "vault",
            vault_loader as fn() -> Result<Credentials, ApiError>,
            ApiError::Vault.to_string(),
        ),
    ] {
        LOADER_CALLS.store(0, Ordering::SeqCst);
        FACTORY_CALLS.store(0, Ordering::SeqCst);
        let (env, stdout, stderr) = test_env(&settings_dir, loader);
        let code = run_cli(
            ["retroloom", "scrape", &card_arg, "--dry-run", "--json"],
            &env,
            &stdout,
            &stderr,
            factory_for(Behavior::Ok),
        );
        assert_eq!(code, 4, "{label}: {}{}", stdout.text(), stderr.text());
        assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 1, "{label}");
        assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0, "{label}");
        let value = json_output(&stdout);
        assert_eq!(value["ok"], false, "{label}");
        assert_eq!(value["error"]["code"], "no_account", "{label}");
        assert_eq!(value["error"]["exit"], 4, "{label}");
        assert_eq!(value["error"]["message"], expected, "{label}");
        assert!(!card.join("gba/gamelist.xml").exists(), "{label}");
        assert!(
            !logs.exists(),
            "{label}: a credential error creates no session log"
        );
    }
}

#[cfg(unix)]
#[test]
fn cancellation_mid_run_exits_130_and_writes_no_system() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let settings_dir = temp.path().join("settings");
    save_settings(&settings_dir, &saved_settings(temp.path()));
    let card_arg = card.to_string_lossy().into_owned();
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--yes", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Cancel),
    );
    assert_eq!(code, 130, "{}{}", stdout.text(), stderr.text());
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 1);
    let value = json_output(&stdout);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "cancelled");
    assert_eq!(value["error"]["exit"], 130);
    assert_eq!(value["summary"]["cancelled"], true);
    assert_eq!(value["summary"]["prepared"], 0);
    assert_eq!(value["summary"]["systems_written"], 0);
    assert_eq!(value["systems"][0]["written"], false);
    assert!(value["systems"][0]["backup"].is_null());
    assert!(!card.join("gba/gamelist.xml").exists());
    assert!(!card.join("gba/images").exists());
    assert!(stderr.text().contains("Stopping"), "{}", stderr.text());
}

#[cfg(unix)]
#[test]
fn cancellation_during_final_wait_overrides_success() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let settings_dir = temp.path().join("settings");
    save_settings(&settings_dir, &saved_settings(temp.path()));

    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "account", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::CancelWait),
    );
    assert_eq!(code, 130, "{}{}", stdout.text(), stderr.text());
    assert_eq!(json_output(&stdout)["error"]["code"], "cancelled");

    let card = card_with_unlisted_game(temp.path());
    let card_arg = card.to_string_lossy().into_owned();
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--dry-run", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::CancelWait),
    );
    assert_eq!(code, 130, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["error"]["code"], "cancelled");
    assert_eq!(value["error"]["exit"], 130);
    assert_eq!(value["summary"]["prepared"], 1);
    assert_eq!(value["summary"]["cancelled"], true);
}

#[cfg(unix)]
#[test]
fn second_interrupt_during_blocked_diagnostic_exits_130() {
    const HELPER_DIR: &str = "RETROLOOM_SECOND_INTERRUPT_TEST_DIR";
    const TEST_NAME: &str = "second_interrupt_during_blocked_diagnostic_exits_130";

    if let Some(dir) = std::env::var_os(HELPER_DIR) {
        let dir = PathBuf::from(dir);
        let settings_dir = dir.join("settings");
        save_settings(&settings_dir, &saved_settings(&dir));
        let env = Env::new(
            Some(settings_dir.clone()),
            dir.join("default-storage"),
            fake_loader,
            Capture::default(),
            InterruptingWriter::default(),
            false,
        );
        let code = cli::run_with(
            ["retroloom", "account", "--json"],
            &env,
            factory_for(Behavior::CancelWait),
        );
        // The second signal must exit from the listener. Returning here means
        // it was missed and the command merely completed its graceful cancel.
        eprintln!("second interrupt was not handled; command returned {code}");
        std::process::exit(70);
    }

    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST_NAME, "--nocapture"])
        .env(HELPER_DIR, temp.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let output = child.wait_with_output().unwrap();
            assert_eq!(
                status.code(),
                Some(130),
                "stdout: {}\nstderr: {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        if start.elapsed() > Duration::from_secs(5) {
            child.kill().unwrap();
            let output = child.wait_with_output().unwrap();
            panic!(
                "second interrupt timed out; stdout: {}\nstderr: {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn held_online_lock_exits_8_before_loading_credentials() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let settings_dir = temp.path().join("settings");
    let saved = saved_settings(temp.path());
    let logs = saved.log_dir.clone();
    save_settings(&settings_dir, &saved);
    let lock = storage::try_lock(&settings_dir, "online.lock")
        .unwrap()
        .expect("the test holds online.lock");
    let card_arg = card.to_string_lossy().into_owned();
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--dry-run", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 8, "{}{}", stdout.text(), stderr.text());
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
    let value = json_output(&stdout);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "busy");
    assert_eq!(value["error"]["exit"], 8);
    assert_eq!(
        value["error"]["message"],
        "Another Retroloom scrape is running."
    );
    assert!(!card.join("gba/gamelist.xml").exists());
    assert!(!logs.exists());
    drop(lock);
}

#[test]
fn settings_missing_defaults_corrupt_9_and_defaults_flag_bypasses() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let card_arg = card.to_string_lossy().into_owned();
    let settings_dir = temp.path().join("settings");

    // Missing app.ron uses built-in defaults.
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scan", &card_arg, "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["settings"]["source"], "defaults");
    assert_eq!(value["settings"]["policy"], "fill");
    assert_eq!(
        value["settings"]["media"],
        json!(["screenshot", "box2d", "logo"])
    );
    assert_eq!(value["settings"]["media_only"], false);
    assert_eq!(value["settings"]["refresh_metadata"], false);
    assert!(!settings_dir.join("app.ron").exists());
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);

    // Saved settings are read and reflected in scan output.
    let saved = SavedSettings {
        options: Options {
            policy: Policy::Skip,
            kinds: vec![],
            ..Options::default()
        },
        aliases: String::new(),
        log_dir: temp.path().join("logs"),
        keep_logs: Keep::default(),
    };
    save_settings(&settings_dir, &saved);
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scan", &card_arg, "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["settings"]["source"], "saved");
    assert_eq!(value["settings"]["policy"], "skip");
    assert_eq!(value["settings"]["media"], json!([]));

    // A corrupt app.ron exits 9 with guidance; --defaults bypasses it.
    fs::write(settings_dir.join("app.ron"), "not ron").unwrap();
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scan", &card_arg, "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 9, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "settings");
    assert_eq!(value["error"]["exit"], 9);
    let message = value["error"]["message"].as_str().unwrap();
    assert!(message.contains("Cannot read saved settings"), "{message}");
    assert!(
        message.contains("Use --defaults to ignore them."),
        "{message}"
    );
    assert!(
        stderr.text().contains("Use --defaults"),
        "{}",
        stderr.text()
    );

    // Human mode reports the settings error on stderr only.
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scan", &card_arg],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 9, "{}{}", stdout.text(), stderr.text());
    assert!(stdout.text().is_empty(), "{}", stdout.text());
    assert!(
        stderr.text().contains("Error: Cannot read saved settings"),
        "{}",
        stderr.text()
    );

    // Scrape also stops at settings before the lock, keyring or card work.
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--dry-run", "--json"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 9, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["error"]["code"], "settings");
    assert_eq!(value["error"]["exit"], 9);
    assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);

    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scan", &card_arg, "--json", "--defaults"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["ok"], true);
    assert_eq!(value["settings"]["source"], "defaults");
    assert_eq!(value["settings"]["policy"], "fill");
}

#[test]
fn system_selection_and_summaries_use_actual_aliased_folders() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = temp.path().join("card");
    fs::create_dir_all(card.join("gba")).unwrap();
    fs::create_dir_all(card.join("advance")).unwrap();
    fs::write(card.join("gba/a.gba"), b"fixture-a").unwrap();
    fs::write(card.join("advance/b.gba"), b"fixture-b").unwrap();
    let card_arg = card.to_string_lossy().into_owned();

    let (env, stdout, stderr) = test_env(temp.path(), fake_loader);
    let code = run_cli(
        [
            "retroloom",
            "scan",
            &card_arg,
            "--json",
            "--defaults",
            "--alias",
            "advance=gba",
        ],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(
        value["systems"],
        json!([
            {"folder":"advance", "screenscraper_id":12, "games":1, "to_look_up":1, "complete":0, "shadowed":0},
            {"folder":"gba", "screenscraper_id":12, "games":1, "to_look_up":1, "complete":0, "shadowed":0}
        ])
    );

    let (env, stdout, stderr) = test_env(temp.path(), fake_loader);
    let code = run_cli(
        [
            "retroloom",
            "scan",
            &card_arg,
            "--json",
            "--defaults",
            "--alias",
            "advance=gba",
            "--system",
            "gba",
        ],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["systems"].as_array().unwrap().len(), 1);
    assert_eq!(value["systems"][0]["folder"], "gba");
    assert_eq!(value["games"].as_array().unwrap().len(), 1);
    assert_eq!(value["games"][0]["path"], "gba/a.gba");

    let (env, stdout, stderr) = test_env(temp.path(), fake_loader);
    let code = run_cli(
        [
            "retroloom",
            "scrape",
            &card_arg,
            "--dry-run",
            "--json",
            "--defaults",
            "--alias",
            "advance=gba",
            "--system",
            "gba",
        ],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ok),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["summary"]["prepared"], 1);
    assert_eq!(value["systems"].as_array().unwrap().len(), 1);
    assert_eq!(value["systems"][0]["folder"], "gba");
    assert_eq!(value["games"].as_array().unwrap().len(), 1);
    assert_eq!(value["games"][0]["path"], "gba/a.gba");
}

#[test]
fn choice_paths_accept_dot_and_backslash_normalization() {
    let _guard = serial();
    for choice_path in ["./gba/a.gba", r"gba\a.gba"] {
        let temp = tempfile::tempdir().unwrap();
        let card = card_with_unlisted_game(temp.path());
        let settings_dir = temp.path().join("settings");
        save_settings(&settings_dir, &saved_settings(temp.path()));
        let card_arg = card.to_string_lossy().into_owned();
        let match_arg = format!("{choice_path}=Second (#12)");
        let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
        let code = run_cli(
            [
                "retroloom",
                "scrape",
                &card_arg,
                "--yes",
                "--json",
                "--match",
                &match_arg,
            ],
            &env,
            &stdout,
            &stderr,
            factory_for(Behavior::Ambiguous),
        );
        assert_eq!(code, 0, "{choice_path}: {}{}", stdout.text(), stderr.text());
        let xml = fs::read_to_string(card.join("gba/gamelist.xml")).unwrap();
        assert!(xml.contains("<name>Second</name>"), "{xml}");
    }
}

#[test]
fn choice_paths_with_multiple_discovered_matches_are_rejected() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = temp.path().join("card");
    fs::create_dir_all(card.join("gba")).unwrap();
    fs::write(card.join("gba/a.gba"), b"fixture-a").unwrap();
    fs::write(card.join("gba/a.gba=First.gba"), b"fixture-b").unwrap();
    let settings_dir = temp.path().join("settings-not-created");
    let card_arg = card.to_string_lossy().into_owned();

    for flag in ["--match", "--member"] {
        let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
        let code = run_cli(
            [
                "retroloom",
                "scrape",
                &card_arg,
                "--dry-run",
                "--json",
                "--defaults",
                flag,
                "gba/a.gba=First.gba=Second (#12)",
            ],
            &env,
            &stdout,
            &stderr,
            factory_for(Behavior::Ambiguous),
        );
        assert_eq!(code, 2, "{flag}: {}{}", stdout.text(), stderr.text());
        let value = json_output(&stdout);
        assert_eq!(value["error"]["exit"], 2);
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Ambiguous"),
            "{value}"
        );
        assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn match_paths_containing_equals_resolve_when_only_one_discovered_path_matches() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = temp.path().join("card");
    fs::create_dir_all(card.join("gba")).unwrap();
    fs::write(card.join("gba/a=b.gba"), b"fixture-rom").unwrap();
    let settings_dir = temp.path().join("settings");
    save_settings(&settings_dir, &saved_settings(temp.path()));
    let card_arg = card.to_string_lossy().into_owned();
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        [
            "retroloom",
            "scrape",
            &card_arg,
            "--yes",
            "--json",
            "--match",
            "gba/a=b.gba=Second (#12)",
        ],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ambiguous),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    let value = json_output(&stdout);
    assert_eq!(value["games"][0]["path"], "gba/a=b.gba");
    assert_eq!(value["games"][0]["status"], "saved");
    let xml = fs::read_to_string(card.join("gba/gamelist.xml")).unwrap();
    assert!(xml.contains("<name>Second</name>"), "{xml}");
}

#[test]
fn empty_and_unknown_choice_arguments_exit_2_before_online_work() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let card_arg = card.to_string_lossy().into_owned();
    let settings_dir = temp.path().join("settings-not-created");
    for flag in ["--match", "--member"] {
        for value in ["gba/a.gba=", "gba/missing.gba=First", "not-a-pair"] {
            LOADER_CALLS.store(0, Ordering::SeqCst);
            FACTORY_CALLS.store(0, Ordering::SeqCst);
            let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
            let code = run_cli(
                [
                    "retroloom",
                    "scrape",
                    &card_arg,
                    "--dry-run",
                    "--json",
                    "--defaults",
                    flag,
                    value,
                ],
                &env,
                &stdout,
                &stderr,
                factory_for(Behavior::Ok),
            );
            assert_eq!(
                code,
                2,
                "{flag} {value}: {}{}",
                stdout.text(),
                stderr.text()
            );
            assert_eq!(json_output(&stdout)["error"]["exit"], 2);
            assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
            assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
            assert!(!settings_dir.join("online.lock").exists());
        }
    }
}

#[test]
fn human_choices_print_exact_match_arguments() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let settings_dir = temp.path().join("settings");
    save_settings(&settings_dir, &saved_settings(temp.path()));
    let card_arg = card.to_string_lossy().into_owned();
    let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--dry-run"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Ambiguous),
    );
    assert_eq!(code, 1, "{}{}", stdout.text(), stderr.text());
    let text = stdout.text();
    assert!(text.contains("needs_match · gba/a.gba"), "{text}");
    assert!(text.contains("  --match gba/a.gba=First (#11)\n"), "{text}");
    assert!(
        text.contains("  --match gba/a.gba=Second (#12)\n"),
        "{text}"
    );
}

#[test]
fn human_show_xml_prints_gamelist_and_sanitizes_provider_controls() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let card = card_with_unlisted_game(temp.path());
    let settings_dir = temp.path().join("settings");
    save_settings(&settings_dir, &saved_settings(temp.path()));
    let card_arg = card.to_string_lossy().into_owned();
    let (mut env, stdout, stderr) = test_env(&settings_dir, fake_loader);
    env.interactive = true;
    let code = run_cli(
        ["retroloom", "scrape", &card_arg, "--dry-run", "--show-xml"],
        &env,
        &stdout,
        &stderr,
        factory_for(Behavior::Escapes),
    );
    assert_eq!(code, 0, "{}{}", stdout.text(), stderr.text());
    let text = stdout.text();
    assert!(
        text.contains("Proposed gba/gamelist.xml:\n<gameList>"),
        "{text}"
    );
    assert!(
        text.contains("Bad \u{fffd}]52;c;AAAA\u{fffd} and \u{fffd}[2J"),
        "{text:?}"
    );
    assert!(!text.contains('\u{001b}'), "{text:?}");
    assert!(!text.contains('\u{0007}'), "{text:?}");
    let progress = stderr.text();
    assert!(
        progress.contains("Bad \u{fffd}]52;c;AAAA\u{fffd}"),
        "{progress:?}"
    );
    assert!(!progress.contains('\u{001b}'), "{progress:?}");
    assert!(!progress.contains('\u{0007}'), "{progress:?}");
}

#[test]
fn refresh_metadata_rejects_contradictory_overrides_before_any_work() {
    let _guard = serial();
    let temp = tempfile::tempdir().unwrap();
    let missing_card = temp.path().join("missing-card");
    let card_arg = missing_card.to_string_lossy().into_owned();
    let settings_dir = temp.path().join("settings-not-created");
    for extra in [
        vec!["--policy", "fill"],
        vec!["--media", "screenshot"],
        vec!["--media-only"],
    ] {
        let mut args = vec![
            "retroloom",
            "scrape",
            &card_arg,
            "--dry-run",
            "--json",
            "--defaults",
            "--refresh-metadata",
        ];
        args.extend(extra);
        let (env, stdout, stderr) = test_env(&settings_dir, fake_loader);
        let code = run_cli(args, &env, &stdout, &stderr, factory_for(Behavior::Ok));
        assert_eq!(code, 2, "{}{}", stdout.text(), stderr.text());
        let value = json_output(&stdout);
        assert_eq!(value["error"]["exit"], 2);
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--refresh-metadata cannot be combined"),
            "{value}"
        );
        assert_eq!(LOADER_CALLS.load(Ordering::SeqCst), 0);
        assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 0);
        assert!(!settings_dir.exists());
    }
}

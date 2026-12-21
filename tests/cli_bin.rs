//! Process-level checks of the `retroloom` binary's command line.
//!
//! Every invocation is isolated to a temporary HOME/XDG/APPDATA and passes
//! `--defaults`. The commands exercised here exit before credentials or the
//! network are needed (`--version`, `--help`, offline `systems`/`scan`, and
//! usage/card errors), so the tests never reach the real keyring.

use retroloom::cli::args::EXIT_CODES;
use retroloom::systems::KNULLI;
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

struct Sandbox {
    dir: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self) -> &std::path::Path {
        self.dir.path()
    }

    fn command(&self) -> Command {
        let home = self.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_retroloom"));
        command
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("APPDATA", home.join("appdata"))
            .env("LOCALAPPDATA", home.join("localappdata"));
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command()
            .args(args)
            .output()
            .expect("retroloom binary starts")
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn json_stdout(output: &Output) -> Value {
    let raw = stdout(output);
    serde_json::from_str(&raw).unwrap_or_else(|error| panic!("invalid JSON ({error}): {raw}"))
}

fn code(output: &Output) -> i32 {
    output.status.code().expect("process exited with a code")
}

fn card_with_game() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let card = temp.path().join("card");
    fs::create_dir_all(card.join("gba")).unwrap();
    fs::write(card.join("gba/a.gba"), b"fixture-rom").unwrap();
    (temp, card)
}

#[test]
fn version_is_printed_on_stdout() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&["--version", "--defaults"]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        format!("retroloom {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));
}

#[test]
fn help_lists_subcommands_and_exit_codes() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&["--help", "--defaults"]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));
    let text = stdout(&output);
    for needle in [
        "Usage: retroloom",
        "systems",
        "scan",
        "account",
        "scrape",
        "--json",
        "--defaults",
        EXIT_CODES,
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
}

#[test]
fn systems_json_parses_with_serde_json() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&["systems", "--json", "--defaults"]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));
    let value = json_stdout(&output);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["command"], "systems");
    assert_eq!(value["ok"], true);
    assert_eq!(value["profile"], "knulli");
    let systems = value["systems"].as_array().unwrap();
    assert_eq!(systems.len(), KNULLI.len());
    let gba = systems
        .iter()
        .find(|system| system["folder"] == "gba")
        .expect("gba is listed");
    assert_eq!(gba["screenscraper_id"], 12);
    assert_eq!(gba["identity"], "cartridge");
    let extensions: Vec<&str> = gba["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|extension| extension.as_str().unwrap())
        .collect();
    assert!(extensions.contains(&"gba") && extensions.contains(&"zip"));
}

#[test]
fn scan_card_json_lists_games_and_settings_defaults() {
    let sandbox = Sandbox::new();
    let (_temp, card) = card_with_game();
    let card_arg = card.to_string_lossy().into_owned();
    let output = sandbox.run(&["scan", &card_arg, "--json", "--defaults"]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));
    let value = json_stdout(&output);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["command"], "scan");
    assert_eq!(value["ok"], true);
    assert_eq!(
        value["card"],
        std::path::absolute(&card).unwrap().display().to_string()
    );
    assert_eq!(value["settings"]["source"], "defaults");
    assert_eq!(value["games"][0]["path"], "gba/a.gba");
    assert_eq!(value["games"][0]["action"], "look_up");
    assert_eq!(value["systems"][0]["folder"], "gba");
    assert_eq!(value["systems"][0]["to_look_up"], 1);
}

#[test]
fn scrape_without_write_flag_exits_2() {
    let sandbox = Sandbox::new();
    let card = sandbox.path().join("some-card");
    let card_arg = card.to_string_lossy().into_owned();
    let output = sandbox.run(&["scrape", &card_arg, "--defaults"]);
    assert_eq!(code(&output), 2);
    assert!(stdout(&output).is_empty(), "{}", stdout(&output));
    let error = stderr(&output);
    assert!(
        error.contains("Add --dry-run to preview or --yes to write."),
        "{error}"
    );
}

#[test]
fn nonexistent_card_exits_3() {
    let sandbox = Sandbox::new();
    let missing = sandbox.path().join("no-such-card");
    let missing_arg = missing.to_string_lossy().into_owned();
    for args in [
        vec!["scan", &missing_arg, "--json", "--defaults"],
        vec!["scrape", &missing_arg, "--dry-run", "--json", "--defaults"],
    ] {
        let output = sandbox.run(&args);
        assert_eq!(code(&output), 3, "{}{}", stdout(&output), stderr(&output));
        let value = json_stdout(&output);
        assert_eq!(value["schema"], 1);
        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["exit"], 3);
        assert_eq!(value["error"]["code"], "card");
        assert!(
            stderr(&output).contains("Select a real ROM folder"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn usage_error_with_json_emits_envelope_on_stdout() {
    let sandbox = Sandbox::new();
    let path = sandbox.path().join("card-or-anything");
    let path_arg = path.to_string_lossy().into_owned();
    for args in [
        vec!["scrape", &path_arg, "--json", "--defaults"],
        vec!["scan", &path_arg, "--not-a-flag", "--json", "--defaults"],
    ] {
        let output = sandbox.run(&args);
        assert_eq!(code(&output), 2, "{}{}", stdout(&output), stderr(&output));
        let value = json_stdout(&output);
        assert_eq!(value["schema"], 1);
        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["exit"], 2);
        assert_eq!(value["error"]["code"], "usage");
        assert!(
            !value["error"]["message"].as_str().unwrap().is_empty(),
            "{value}"
        );
        assert!(!stderr(&output).trim().is_empty(), "{}", stderr(&output));
    }
}

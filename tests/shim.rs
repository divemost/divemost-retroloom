#![cfg(windows)]
//! Windows checks for the console shim `retroloom.com`.
//!
//! The shim resolves `retroloom.exe` next to itself. The commands below only
//! use offline or usage-error paths, so they never reach credentials or the
//! network.

use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

fn shim() -> Command {
    Command::new(env!("CARGO_BIN_EXE_retroloom-shim"))
}

fn output(command: &mut Command) -> Output {
    command.output().expect("process starts")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn code(output: &Output) -> i32 {
    output.status.code().expect("process exited with a code")
}

fn json_stdout(output: &Output) -> Value {
    let raw = stdout(output);
    serde_json::from_str(&raw).unwrap_or_else(|error| panic!("invalid JSON ({error}): {raw}"))
}

#[test]
fn forwards_stdout_stderr_and_exit_codes() {
    // stdout and exit 0
    let direct = output(Command::new(env!("CARGO_BIN_EXE_retroloom")).arg("--version"));
    assert_eq!(code(&direct), 0, "{}", stderr(&direct));
    let forwarded = output(shim().arg("--version"));
    assert_eq!(code(&forwarded), 0, "{}", stderr(&forwarded));
    assert_eq!(stdout(&forwarded), stdout(&direct));
    assert!(stderr(&forwarded).is_empty(), "{}", stderr(&forwarded));

    // stderr and exit 2: scrape needs a write flag before anything else.
    let usage = output(shim().args(["scrape", "x", "--defaults"]));
    assert_eq!(code(&usage), 2, "{}{}", stdout(&usage), stderr(&usage));
    assert!(stdout(&usage).is_empty(), "{}", stdout(&usage));
    assert!(
        stderr(&usage).contains("Add --dry-run to preview or --yes to write."),
        "{}",
        stderr(&usage)
    );

    // stdout (JSON error envelope), stderr and exit 3: missing card.
    let temp = tempfile::tempdir().unwrap();
    let missing = temp.path().join("no-such-card");
    let missing_arg = missing.to_string_lossy().into_owned();
    let card_error = output(shim().args(["scan", &missing_arg, "--json", "--defaults"]));
    assert_eq!(
        code(&card_error),
        3,
        "{}{}",
        stdout(&card_error),
        stderr(&card_error)
    );
    let value = json_stdout(&card_error);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["command"], "scan");
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["exit"], 3);
    assert_eq!(value["error"]["code"], "card");
    assert!(
        stderr(&card_error).contains("Select a real ROM folder"),
        "{}",
        stderr(&card_error)
    );
}

#[test]
fn arguments_keep_spaces_quotes_and_non_ascii() {
    let temp = tempfile::tempdir().unwrap();
    let card = temp.path().join("My Card café");
    fs::create_dir_all(card.join("gba")).unwrap();
    fs::write(card.join("gba/a.gba"), b"fixture-rom").unwrap();
    let card_arg = card.to_string_lossy().into_owned();

    let scan = output(shim().args(["scan", &card_arg, "--json", "--defaults"]));
    assert_eq!(code(&scan), 0, "{}{}", stdout(&scan), stderr(&scan));
    let value = json_stdout(&scan);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["ok"], true);
    assert_eq!(
        value["card"],
        std::path::absolute(&card).unwrap().display().to_string()
    );
    assert_eq!(value["games"][0]["path"], "gba/a.gba");

    // Quotes, spaces and non-ASCII survive in an error message too.
    let game_name = "gba/\"quoted\" café.gba";
    let rejected = output(shim().args([
        "scan",
        &card_arg,
        "--json",
        "--defaults",
        "--game",
        game_name,
    ]));
    assert_eq!(
        code(&rejected),
        2,
        "{}{}",
        stdout(&rejected),
        stderr(&rejected)
    );
    let value = json_stdout(&rejected);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["exit"], 2);
    assert_eq!(
        value["error"]["message"],
        format!("Game not found in this card: {game_name}")
    );
}

#[test]
fn copied_alone_without_the_exe_exits_70() {
    let temp = tempfile::tempdir().unwrap();
    let copied: PathBuf = temp.path().join("retroloom.com");
    fs::copy(env!("CARGO_BIN_EXE_retroloom-shim"), &copied).unwrap();
    assert!(!temp.path().join("retroloom.exe").exists());
    let output = output(Command::new(&copied).arg("--version"));
    assert_eq!(code(&output), 70, "{}{}", stdout(&output), stderr(&output));
    assert!(stdout(&output).is_empty(), "{}", stdout(&output));
    let message = stderr(&output);
    assert!(
        message.contains("retroloom.exe not found next to retroloom.com"),
        "{message}"
    );
}

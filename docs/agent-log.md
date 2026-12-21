# Agent log

A shared log for the AI agents working on Retroloom (Claude, Codex and others). **Read it before starting work. Add an entry when you finish.**

## Rules

- Put the newest entry first. Use `## YYYY-MM-DD · Agent · short title`.
- Say what changed and why, which files, how it was verified (commands and test counts), and whether it was committed.
- Keep **Open items** below up to date. Remove what you finish and add what you find.
- Never paste credentials, raw API responses, URLs with query strings, or real ROM or library names.

## Open items

1. **Live verification (partly done).** The media hosts, media validation and hash lookups for GBA and NES are confirmed (see "First live scrape"). Still to check: genre/date/rating values, the title region fallback, arcade set names (system 75 or 142), disc track hashes and CHD name lookups, ZIP/7z members, and whether `maxrequestspermin` and `maxrequestskoperday` appear in `ssuser`.
2. **Check the marker on a device.** Confirm that KNULLI accepts and keeps `<scrap name="ScreenScraper" date="YYYYMMDDTHHMMSS" />`. The date is written in UTC; KNULLI reads it as local time.
3. **Disc follow-ups.**
   - Check live whether ScreenScraper matches Redump data-track hashes for PSX, Sega CD and PC Engine CD.
   - A single BIN holding every track is hashed whole and probably won't match.
   - A PBP's `DISC_ID` (PARAM.SFO) could be sent as `serialnum`, and the CHD header SHA1 might match.
4. **Systems not mapped yet.** naomi/naomi2 (lst, bin, dat), cps1/cps2/cps3 (not confirmed to exist in KNULLI's `es_systems.yml`), Atari 8-bit disk formats under atari5200, MSX disk images, and the rest of KNULLI's systems.
5. **Other firmware.** The owner wants support for KNULLI alternatives later. Add a profile table next to `KNULLI` in `src/systems.rs` (folder names, extensions, IDs), plus a setting to pick the profile. Keep scanning and scraping free of firmware conditionals.
6. **Speed.** Hashing now overlaps lookups and archives are read once (see "Optimisation pass"); nobody has timed it on a real SMB share yet. Media downloads still wait 1 s each because they share the API request pacing. If ScreenScraper doesn't count media toward the rate limit, pacing only `jeuInfos` would roughly halve the time per game. Needs evidence or a decision before changing.
7. **Old media names.** Media saved before `Name media files like KNULLI's scraper` is named `images/retroloom-<sha1>.<ext>` and stays referenced. A rename tool (rename the file and update the reference in `gamelist.xml`, with a backup) could tidy existing cards if the owner wants it.
8. **Desktop verification.** Check the Windows title bar (including the **Update available** note: point a test build at an older version, or set `update` in the saved preferences, and click it), high DPI (including Segoe UI text from "Segoe UI on Windows" on 1080p and 1440p), keyboard navigation, mid-scrape controls, inline playback with physical audio output and system player fallback. The historical screenshot predates the new views. See DESIGN.md.
9. **Extended metadata.** Test the supported fields against authorized live lookups and confirm whether the device retains retroloom_* extensions. The standard fields remain independent.
10. **Release checklist.** 0.1.0 is prepared locally (see "Prepare 0.1.0"); 0.1.0-beta.2 is GitHub's Latest release and 0.1.0-beta.1 a pre-release until 0.1.0 is published. See docs/checklist.md for outstanding device and Windows checks before a non-beta release.
12. **More README screenshots (optional).** `docs/screenshots/video.png` (list + Astral Drift video) and `library.png` (list + Starbound Vale cover) were taken by the owner on Windows from the gallery sample and are in the README. A gallery view, Settings or the scrape dialog would add variety.
13. **Language codes.** Settings → Metadata offers 18 languages as two-letter codes (`LANGUAGES` in `src/main.rs`). Only en and nl were checked against responses before. Check the others against ScreenScraper's `languesListe` or live `synopsis` entries; unknown codes fall back to English.
15. **Code signing (decided: unsigned for now).** Unsigned builds start slowly the first time (Windows checks unknown files) and trigger SmartScreen; the README explains both. The owner turned down SignPath Foundation (free for open source) because SignPath Foundation would be the publisher. Their terms also require an existing release, a code signing policy and a privacy policy. Revisit with the owner's own certificate (e.g. Azure Artifact Signing) if the warning puts users off.
16. **Linux and macOS builds.** Packaged by `unix.yml` (see "Linux and macOS builds"). They still need a person to try them on a real Mac and a Linux desktop: the window, fonts, the file chooser, the keyring, video playback and the macOS Gatekeeper flow. The macOS app isn't notarized; notarization needs an Apple Developer ID.
17. **Unmaintained dependencies.** chrono was replaced by jiff ("Replace chrono with jiff"). `cargo audit` still warns about zvariant, zvariant_derive and zbus_names. Version 5 comes through eframe → accesskit (Linux screen readers) and goes away when egui moves to zbus 6. Version 4 is only in the lockfile (keyring's optional secret-service backend) and is never built. There are no vulnerabilities.
18. **Command line for 0.2.0.** Built (T1–T6, see the entries from 2026-12-21; plan in `docs/plans/cli-0.2.0.md`). Still open: the Codex code review and the Claude security review, Windows CI (shim tests, installer, PATH round trip), and the owner's manual checks in docs/checklist.md ("0.2.0 command line"). Nothing is pushed yet.
11. **Repeat lookups for media ScreenScraper lacks.** Since "Scrape adds newly selected media to scraped games", Fill looks up a marked game again on every scrape while a selected media type is missing, even when ScreenScraper has none. Remember "none available" per game and media type if quota use matters.

---

## 2026-12-21 · Claude · CLI final review fixes

The last round, fixed directly by me as lead (small changes, after two engineer rounds). Codex's final recheck of `cedcd22` found 4 resolved, 3 partly fixed and no high. The security recheck resolved N1 and N2 and left 2 info notes.

- **`src/cli/scrape.rs`:** a Ctrl+C also wins over an engine error (`stopped || …`), including one during the final pacing wait.
- **`src/cli/scrape.rs`, `src/cli/account.rs`:** the signal watcher is held as `_watcher` until the command returns, after its last output, so a second Ctrl+C still works while final output blocks.
- **`packaging/retroloom.iss`:**
  - Installing into a different folder first removes the PATH entry recorded for the old folder (`RemoveOwnedFromPath`, `forward`-declared). If that fails, setup doesn't add the new entry, so the old one never loses its record.
  - An unreadable Path keeps the record, before and after removal; only a missing Path clears it.
  - `RecordPathOwnership` checks the write's return value and reads the record back.
- **README:** exit 130 can come after systems were already written; `systems_written` says how many (security info note).
- **Review:** Codex's narrow recheck confirmed the first two code fixes and found the `forward` declaration and if/else structure valid Pascal Script. I then applied its two remaining installer points exactly as suggested (abort when the old entry can't be removed; missing vs unreadable Path after removal). These weren't rechecked again. Inno Setup only compiles in CI.
- **Checks:** `cargo fmt --check` OK, clippy `-D warnings` OK, `cargo test --offline --locked --all-targets` 160 passed, `actionlint` OK.

## 2026-12-21 · Claude · CLI recheck fixes

Fixes for the second round: the Codex recheck (6 resolved, 2 documented, 2 partly fixed, plus new findings) and the security recheck (all 5 resolved; 2 new lows, N1 and N2). Code and tests by the DVM Senior Implementation Engineer (OpenCode, `opencode-go/kimi-k3.1-pro`), the installer by the DVM Release Manager (OpenCode, `opencode-go/glm-5.3-flash`), reviewed by me.

- **Test isolation (high):**
  - A test using `--defaults` resolved its log folder to the real `Documents/Retroloom/Logs`. Test runs on this machine created `~/Documents/Retroloom/Logs/cli-2026-12-21_13-30-36.log` and `…13-32-40.log` (318 bytes each, test output, reported to the owner).
  - `cli::Env` now carries the base for default backup and log folders. Production keeps `storage::default_folder`; tests use a temporary folder. A new test proves `--defaults` writes only under that base.
- **Cancellation:**
  - Ctrl+C during the final `wait_idle` now gives exit 130 with `cancelled: true`.
  - The listener keeps one persistent signal stream (unix `SignalKind::interrupt`, `tokio::signal::windows::ctrl_c`), registered before readiness.
  - My addition: "Stopping…" is written from its own thread, so a stderr that really blocks can't hold up the second Ctrl+C. The new test interrupts during the write but doesn't block it.
- **Pacing (Codex and security N1):** `Client` tracks the last reservation. `reserve` and `wait_idle` use `max(next, last + current interval)`, so a quota reply that lowers the rate also stretches the wait before the next process.
- **`--match`/`--member`:** the path part is normalised like `--game` (`./`, backslashes), and ambiguous matches give exit 2.
- **Terminal filter (security N2):** every stderr write is filtered, also with `--json`. JSON stdout is unchanged.
- **Installer:**
  - `HKCU\Software\divemost\Retroloom\PathAdded` is now a string holding the exact folder that was added, written only after reading Path back confirms the entry. Removal targets that recorded folder and clears the record only once the entry is confirmed gone.
  - A DWORD from unreleased builds counts as owning `{app}`.
  - `windows.yml` checks that the record equals the install folder.
  - The Release Manager also wrote its own entry in this log against instructions; I removed it and folded its content in here.
- **Docs:** `docs/security.md` now describes the ownership record and stderr filtering in every mode.
- **Checks:** `cargo fmt --check` OK, clippy `-D warnings` OK, `cargo test --offline --locked --all-targets` 160 passed (66 + 34 + 0 + 22 + 7 + 18 + 4 + 8 + 0 + 1), `actionlint` OK. The Windows target still can't be compiled here, and Inno Setup only runs in CI.

## 2026-12-21 · Claude · CLI review fixes

Fixes for the Codex code review (DVM Code Reviewer, `gpt-6.2-sol`: 3 high, 5 medium, 2 low) and the Claude security review (DVM Security Reviewer, `claude-opus-5-5`, read-only: no critical or high, 1 medium, 3 low, notes). Code and tests by the DVM Senior Implementation Engineer (OpenCode, `opencode-go/kimi-k3.1-pro`); installer and CI by the DVM Release Manager (OpenCode, `opencode-go/glm-5.3-flash`); docs by me. I reviewed all of it.

- **Fixed (code):**
  - Unix-only test items are gated, so Windows Clippy stays clean.
  - `--system` matches the actual folder, and summaries are per folder, even with aliases.
  - Ctrl+C is registered before any work, on its own thread and runtime.
  - Plain-text output prints the choices as exact `--match`/`--member` arguments, and `--show-xml` too.
  - `--match`/`--member` resolve against the longest discovered path, so `=` in file names works. Empty or unknown values give exit 2 before going online.
  - `--refresh-metadata` rejects `--policy`, `--media` and `--media-only`.
  - `Client::wait_idle()` runs before `online.lock` is released, in CLI `account`/`scrape` and in the app's scrape worker, so back-to-back runs keep ScreenScraper's pace.
  - Plain-text output replaces C0 (except tab and newline), DEL and C1 characters with U+FFFD.
  - The shim now registers its own Ctrl+C handler. `SetConsoleCtrlHandler(None, TRUE)` would have been inherited by `retroloom.exe`, which would then have ignored Ctrl+C. `console::attach` also resets that setting.
- **Fixed (installer and CI):**
  - Setup records ownership in `HKCU\Software\divemost\Retroloom\PathAdded` when it adds the PATH entry. Uninstall, or unticking the option on an upgrade, removes the entry only when that record exists. A Path value of an unexpected type is never overwritten.
  - `windows.yml` reads the user Path safely (it may be absent) and passes `/MERGETASKS=addtopath`. It checks that a dummy entry survives, that the ownership record appears and goes, and, in a second install cycle, that a hand-added Retroloom entry survives uninstall.
- **Documented instead of changed:**
  - `--help`/`--version` stay plain text with `--json`.
  - The app's startup account check and Test saved account run outside the lock (one request each).
  - cmd runs programs from the current folder first, so run commands from outside the card or use PowerShell.
  - A second Ctrl+C can leave staging files.
  - These are in the README and `docs/security.md`.
- **Checks:** `cargo fmt --check` OK, clippy `-D warnings` OK, `cargo test --offline --locked --all-targets` 153 passed (65 + 34 + 0 + 16 + 7 + 18 + 4 + 8 + 0 + 1), `actionlint` OK. The Windows target still can't be compiled here (no `jiff-tzdb` offline). Inno Setup and the new CI steps run only on GitHub.

## 2026-12-21 · Claude · CLI T6: docs and 0.2.0 release notes

The DVM Technical Writer (OpenCode, `opencode-go/gpt-6-luna`) failed twice before doing anything. Its model rejects the schema of the `paseo-memorise-write` `memory_write` tool ("… is not a 'regex'", probably the unescaped `[` in its character class). The other OpenCode models accept it. The owner asked me to write the docs instead.

- **README:**
  - version 0.2.0;
  - the PATH option in the Windows install steps;
  - "your settings stay" for the Linux uninstall;
  - a new **Command line** section: the commands, where to find the binary on each system, settings and account, `--match`/`--member`, running while the app is open (online lock, exit 8), JSON, folders named like a command, the exit codes, and examples for scripts and agents.
  - Flags and exit codes are copied from the real `--help` output.
- **DESIGN.md:** the "Stopped · Another Retroloom scrape is running." status.
- **docs/security.md:** a Command line section covering credentials, output, writes, the online lock, logs, the Windows shim and PATH, and dispatch.
- **docs/architecture.md:** a Command line paragraph.
- **docs/release-notes/0.2.0.md:** new, required by the Draft release workflow.
- **docs/checklist.md:** a "0.2.0 command line" section, with automated items ticked and the CI and manual items open.
- **Checks:** docs only, so I didn't rerun fmt, clippy or the tests. The last code check, at `cb20805`, passed 145 tests.

## 2026-12-21 · Claude · CLI T5: installer, CI checks and version 0.2.0

Task T5 of `docs/plans/cli-0.2.0.md`, done by the DVM Release Manager (OpenCode, `opencode-go/glm-5.3-flash`, build, low) and reviewed by me.

- **Version 0.2.0** in `Cargo.toml`, the root entry of `Cargo.lock`, `packaging/retroloom.iss` (VersionInfoVersion `0.2.0.1000`, `Retroloom-0.2.0-Setup`) and the bug form placeholder. The README version line is left for the docs task.
- **Installer:**
  - installs `retroloom-shim.exe` as `{app}\retroloom.com`, with a second hidden `--warm-up` run ("Preparing the command line...");
  - adds the task "Add Retroloom to PATH for the command line" (D1), with `ChangesEnvironment=yes`;
  - its `[Code]` appends `{app}` to `HKCU\Environment\Path` (`RegWriteExpandStringValue`, so `%…%` entries survive) and removes exactly that entry on uninstall.
- **My review fixes in `[Code]`/`[Tasks]`:**
  - dropped `checkedonce`, which would have left the task unticked for everyone upgrading from 0.1.0. `UsePreviousTasks` keeps each user's choice on later upgrades;
  - entries are compared without case (`Uppercase`/`CompareText`), as Windows does;
  - an empty Path after removal deletes the value instead of writing an empty one.
- **windows.yml** (inside the existing install/uninstall step):
  - checks the shim exists, prints its size and matches its hash;
  - `retroloom.com --version` matches the Cargo version, `systems --json` parses, `scrape $env:TEMP` gives exit 2;
  - `retroloom.exe systems --json` with redirected stdout gives JSON and exit 0;
  - install with `/MERGETASKS="addtopath"` puts the folder on the user Path, uninstall removes the shim and the Path entry, and the other entries are unchanged.
- **unix.yml:**
  - Linux: `retroloom --version` and `systems --json` after install, and a pre-existing `app.ron` survives `--uninstall` (checks 127bd9b);
  - macOS: the bundle binary's `--version` and `systems --json`.
- **Not run here:** Inno Setup and the workflows. Windows CI runs them after the push.
- **Checks:** `cargo test --offline --locked --all-targets` 145 passed (including `installer_version_matches_cargo`); `actionlint` OK. T5 reports zizmor gives no new findings (7 suppressed, as before).

## 2026-12-21 · Claude · CLI T3 and T4: Windows shim, console and tests

Tasks T3 and T4 of `docs/plans/cli-0.2.0.md`, reviewed by me.

- **T3** (DVM Implementation Engineer, OpenCode `opencode-go/glm-5.3`):
  - `src/console.rs` (Windows, CLI branch only): it keeps any valid inherited std handle, then `AttachConsole(ATTACH_PARENT_PROCESS)` and opens `CONOUT$`/`CONIN$` for slots that had none.
  - `src/bin/retroloom-shim.rs`: standard library only. It starts only the `retroloom.exe` next to it: detached for a window launch, waited on otherwise, with the exit code passed back (70 if the exe is missing). It ignores Ctrl+C itself, so `retroloom.exe` handles it.
  - `Cargo.toml`: explicit `[[bin]]` entries for `retroloom` and `retroloom-shim`, plus windows-sys features `Win32_System_Console`, `Win32_Storage_FileSystem` and `Win32_Security` (needed for `CreateFileW` in 0.61). `Cargo.lock` is unchanged.
- **T4** (DVM Test Engineer, OpenCode `opencode-go/deepseek-v4.1-flash`):
  - `tests/cli.rs` (10 tests): library API with a mock provider, fake credentials and a temporary settings folder.
  - `tests/cli_bin.rs` (7 tests): the real binary, with a temporary HOME and `--defaults`.
  - `tests/shim.rs` (3 tests, Windows only): output and exit-code forwarding, spaces, quotes and non-ASCII arguments, and a lone shim exiting 70.
  - The Ctrl+C test raises SIGINT, so it runs on Unix only. Windows Ctrl+C stays a manual check.
- **Not verified here:** every `--target x86_64-pc-windows-gnu` command stops offline, because `jiff-tzdb` 1.0.0 (a Windows-only dependency of jiff) isn't in this machine's crate cache. T3 cross-checked the Windows code in a scratch crate instead (clippy clean; it links). The gnu shim is 1.23 MB, about the size of a std hello-world for gnu; the msvc build in CI should be smaller. Windows CI has to compile `console.rs` and run `tests/shim.rs`. A real console, PowerShell and Ctrl+C need the owner's PC.
- **Checks** (Linux, rerun by me): `cargo fmt --check` OK, clippy `-D warnings` OK, `cargo test --offline --locked --all-targets` 145 passed (63 + 34 + 0 + 10 + 7 + 18 + 4 + 8 + 0 + 1).

## 2026-12-21 · Claude · CLI T2: commands and dispatch

Task T2 of `docs/plans/cli-0.2.0.md`, done by the DVM Senior Implementation Engineer (OpenCode, `opencode-go/kimi-k3.1-pro`, build, high) and reviewed by me.

- **Dispatch** (`src/dispatch.rs`, standard library only, for the later shim):
  - no argument or a folder opens the window, `--warm-up` is unchanged;
  - `systems`, `scan`, `account`, `scrape`, `help` or any `-` option runs the CLI, before the single-instance lock and before eframe starts.
- **Commands** (`src/cli/`):
  - `systems`, `scan`, `account` and `scrape --dry-run|--yes`;
  - JSON envelope schema 1, with non-ASCII escaped (D5);
  - exit codes listed in `--help`;
  - settings read from `app.ron` (read-only), with `--defaults`;
  - `--match` and `--member` (D4);
  - Ctrl+C through tokio `signal`;
  - `cli-<stamp>.log` session logs;
  - credentials only through `Credentials::load` (D2).
- **Online lock:** `online.lock` is taken by CLI `account` and `scrape` and by the app's scrape worker (D3). When it's busy, the app shows "Stopped · Another Retroloom scrape is running."
- **Engine hook:** `Summary.provider: Option<ProviderFailure>`, so the CLI can pick exit codes 4–7 without parsing message text.
- **Dependencies:** clap 4.6.10 without default features (adds clap_builder, clap_derive, clap_lex, anstyle, strsim and heck), `ron` 0.12 (already locked), the tokio `signal` feature, and `default-run = "retroloom"`.
- **My review fixes:**
  - "1 games" is now "1 game".
  - A `-psn_…` first argument (older macOS Finder launches) opens the window: in dispatch, and in the window's folder argument, which before this would have tried to open it as a folder.
- **Tried by hand** (temporary HOME, the sample library):
  - `scan` human and JSON output;
  - `scrape` with no flag gives 2, with both flags gives 2;
  - a missing card gives a JSON envelope with exit 3;
  - an unknown flag with `--json` gives a usage envelope with exit 2;
  - `account` without a keyring (sandbox) gives exit 4 and the keyring message;
  - `--warm-up` exits 0.
  - Not run live: `account` and `scrape` against ScreenScraper.
- **Checks:** `cargo fmt --check` OK, clippy `-D warnings` OK, `cargo test --offline --locked --all-targets` 128 passed (63 + 34 + 18 + 4 + 8 + 1).

## 2026-12-21 · Claude · CLI T1: library refactors

Task T1 of `docs/plans/cli-0.2.0.md`, done by the DVM Implementation Engineer (OpenCode, `opencode-go/glm-5.3`, build) and reviewed by me. Nothing changes in the app.

- **`engine::plan`** returns `Plan { LookUp, Skip(&'static str), Shadowed }` and replaces the private `skip`. The policy skip reasons moved into it byte for byte, and `run` uses it, so a later `scan` can't disagree with a scrape.
- **`screenscraper::Client::account`** returns `AccountInfo` (five `Option<u64>` quota numbers) from the same single `ssuserInfos` request. `authenticate` wraps it and logs as before.
- **Moved into the library:**
  - `storage::try_lock(dir, name)`, which `instance::acquire` now uses;
  - `storage::backup_folder(&Options)` and `storage::log_folder(&Path)`;
  - `metadata::LANGUAGES`;
  - the new `library::read` with `LibraryGame` and `ReadError`, whose messages are identical to before.
  - `Desktop::backup_folder` stays as a one-line wrapper, because `inspector.rs` calls it.
- **Files:** `src/engine.rs`, `src/screenscraper.rs`, `src/storage.rs`, `src/metadata.rs`, `src/library.rs` (new), `src/lib.rs`, `src/main.rs`, `src/instance.rs`.
- **Checks** (rerun by me): `cargo fmt --check` OK, `cargo clippy --offline --locked --all-targets -- -D warnings` OK, `cargo test --offline --locked --all-targets` 114 passed (50 + 33 + 18 + 4 + 8 + 1). That's the 111 existing tests plus 3 new ones for `plan`, `AccountInfo` and `try_lock`.

## 2026-12-21 · Claude · Plan the 0.2.0 command line; keep Linux settings on uninstall

- **CLI plan:** the owner wants subcommands of `retroloom` itself, with a `retroloom.com` shim on Windows. The DVM Software Architect (Claude Code, `claude-opus-5-5`, plan) wrote the plan, now saved as `docs/plans/cli-0.2.0.md`. The owner chose:
  - D1: an optional PATH entry, ticked by default (HKCU only);
  - D2: credentials from the keyring only;
  - D3: the app's scrape also takes the shared online lock;
  - D4: `--match` and `--member` are included;
  - D5: JSON escapes non-ASCII characters;
  - D6: the Linux uninstall is fixed separately (below).
- **Linux uninstall** (`packaging/linux/install.sh`, found by the architect): `--uninstall` ran `rm -rf` on `$XDG_DATA_HOME/retroloom`. That's also eframe's settings folder, so it deleted `app.ron`, although the script promised settings would stay. It now removes only the installed files and `fonts/`, then the folder only if it's empty.
  - Verified in a temporary HOME: after install, adding `app.ron` and uninstalling, only `app.ron` is left. Without it, the folder is gone.
  - `shellcheck -s sh` is clean.
- **Checks:** no Rust code changed, so I didn't run fmt, clippy or the tests.

## 2026-12-21 · Claude · Prepare 0.1.0

The owner asked to "Prepare a final 0.1.0 release as a draft". The DVM Release Manager (OpenCode, `opencode-go/glm-5.3-flash`, build, low) made the changes; I reviewed them and tightened the opening of the notes.

- **Version** 0.1.0 in `Cargo.toml`, the root entry of `Cargo.lock`, `packaging/retroloom.iss` (AppVersion `0.1.0`, VersionInfoVersion `0.1.0.1000`, `Retroloom-0.1.0-Setup`), the README version line and the bug form's placeholder.
- **Release notes** `docs/release-notes/0.1.0.md`: the first stable release, with no app changes since beta 2. They include an "Updating from a beta" paragraph (beta 2 users see Update available; beta 1 users download by hand). Known limitations are unchanged.
- **No code changed** since `ff29507`. The README's "Early version" note stays.
- **Startup after a reboot** (owner, beta 2 on Windows): 326 ms, of which 58 ms came before Retroloom's code. The warm-up's effect survives a reboot, so no splash screen is needed.
- **Owner's real use:** scraped a real KNULLI SD card (10 games) on Windows with beta 2, and it worked without problems. Whether the handheld keeps the scrape marker after KNULLI rewrites `gamelist.xml` hasn't been checked yet.
- **Not verified before calling it stable** (docs/checklist.md): the scrape marker on a KNULLI device (Open item 2), extended fields against live responses, the Windows checks in Open item 8, and macOS and Linux on real machines.
- **Checks:** `cargo fmt --check` OK, `cargo clippy --offline --locked --all-targets -- -D warnings` OK, `cargo test --offline --locked --all-targets` 111 passed (47 + 33 + 18 + 4 + 8 + 1).
- **Not done yet:** push and the Draft release run. Both need the owner's approval.

## 2026-12-19 · Claude · Make 0.1.0-beta.2 a full release

The owner asked to make beta 2 "an actual release" after publishing it as a pre-release.

- **Changed** with `gh release edit v0.1.0-beta.2 --prerelease=false --latest`.
  - Checked: isDraft=false, isPrerelease=false, and `/releases/latest` returns `v0.1.0-beta.2`.
  - The release list shows beta 2 as Latest and beta 1 (`fab2f8c`) as Pre-release.
- **Only GitHub's label changed.** The tag stays at `3c07281`, the files are the same and the version is still `0.1.0-beta.2`.
- **Update check unaffected:** `src/updates.rs` decides by the version string, not by the label. Beta 2 users are offered later betas and final releases; users on a final version are still not offered betas.
- **A final 0.1.0** would need a version bump, a new build and new release notes. Not started.
- **Checks:** no code changed since `ff29507` (fmt, clippy and 111 tests passed there).

## 2026-12-18 · Claude · Publish 0.1.0-beta.2 as a pre-release

The owner asked to "Publish v0.1.0-beta.2 as a pre-release".

- **What the release contains:** the draft was last rebuilt by Draft release run 50296068641 from `3c07281`. Beyond the original beta 2 prep (`eab7a4b`), it includes:
  - the installer warm-up (`5a2987a`);
  - dragging the rails open (`846843c`);
  - the tiny-window heal (`ff29507`);
  - matching release-note lines.
- **Owner's Windows checks:**
  - The warm-up cut the first launch from 5291 ms (5095 ms before Retroloom's code) to 176 ms (36 ms).
  - That test also surfaced the tiny-window bug, fixed in `ff29507`.
- **Published** with `gh release edit v0.1.0-beta.2 --draft=false --prerelease --latest=false`.
  - GitHub created the tag `v0.1.0-beta.2` at `3c07281`.
  - Files: Setup.exe, the universal dmg, the Linux tar.gz and SHA256SUMS.txt.
- **Live update check** (temporary test, removed afterwards):
  - 0.1.0-beta.2 → none.
  - 0.1.0-beta.1 → `v0.1.0-beta.2`.
  - 0.1.0 → none, because final releases aren't offered betas.
  - Beta 1 has no update check itself, so its users must download beta 2 by hand; the release notes say so.
- **Checks:** no code changed since `ff29507` (fmt, clippy and 111 tests passed there).
- **Not yet checked on Windows:** the window fix and the rail dragging (Open item 8).

## 2026-12-18 · Claude · Heal a window restored too small

The owner saw beta 2 open as a tiny window in the top-left corner (logo and title only, about 170×45 px), which was hard to enlarge.

- **Cause** (the lead read it in the sources):
  - eframe 0.38.1 saves the window geometry on auto-save and on exit without checking whether the window is minimized (`epi_integration.rs` ~476–494).
  - A minimized Windows window reports a tiny size and a position of about −32000.
  - On restore, egui-winit drops the off-screen position but only raises the size to 64×64, and `with_min_inner_size` isn't applied to it.
  - Most likely the earlier build was minimized when the installer or uninstaller closed it.
- **Who did what:**
  - The DVM Implementation Engineer (OpenCode, glm-5.3, profile as configured) made the fix.
  - The lead reviewed it and reran the checks.
- **Fix** (`src/main.rs`):
  - `Desktop::heal_window` runs on the first frames, at most once per launch, and waits until the viewport info is present.
  - It skips minimized windows (and keeps waiting) and maximized ones (and stops).
  - Below 900×550 (minus 2 pt of slack), the pure `heal_commands` sends `InnerSize` (1440×900, clamped to the monitor minus 48 pt, never below the minimum), a centred `OuterPosition` and `MinInnerSize`.
  - `WINDOW_DEFAULT` and `WINDOW_MIN` are shared with `main()`'s `ViewportBuilder`.
  - DESIGN.md has one sentence under Layout.
- **Prevention:** skipped. eframe's save on exit (`glow_integration.rs` `save_and_destroy`) runs before `App::on_exit`, so no clean hook can stop a minimized close from saving. The self-heal also repairs the bad state already saved on the owner's PC.
- **Tests:** 5 new, headless, feeding `RawInput.viewports`: the tiny window is healed once, windows at the minimum are left alone, minimized windows wait, a small monitor is clamped, and there is no repeat.
- **Checks:**
  - `cargo fmt --check` OK.
  - `cargo clippy --offline --locked --all-targets -- -D warnings` OK.
  - `cargo test --offline --locked --all-targets`: 111 passed.
- **Not verified on Windows:** install over a build, minimize, close it from the taskbar, then relaunch (Open item 8).
- Codex's uncommitted log entries were left out of this commit.

## 2026-12-18 · Claude · Drag the side rails open

The owner asked: "the sliding of the sidebars can close them, but i would like to also be able to open them in the same way."

- **Who did what:**
  - The DVM Implementation Engineer (OpenCode, glm-5.3, profile as configured) made the change.
  - The lead reviewed it, reworded the README bullet and reran the checks.
- **Code:**
  - `library_rail` (`src/shell.rs`) and `details_rail` (`src/inspector.rs`) are now `resizable(true)`; both keep `exact_size(46.)`.
  - egui 0.38's `show_switched` turns that into drag-to-expand: dragging the rail's edge outward past 46 pt opens the panel at its remembered width, and double-clicking the edge toggles it.
  - The rails' look is unchanged and they have no grips.
- **Tests:** `tests::the_library_rail_drags_open_to_its_remembered_width` and `tests::the_details_rail_drags_open_to_its_remembered_width`.
  - Each folds the panel, checks that a small inward drag leaves it folded at 46 pt, then drags it open.
  - Each expects the collapsed flag cleared and the open width back within 2 pt.
  - The engineer also checked the resize cursor headlessly (ResizeEast and ResizeWest) with a temporary assertion.
- **Docs:** DESIGN.md (left-panel bullet) and the README's "Side panels" bullet.
- **Checks:**
  - `cargo fmt --check` OK.
  - `cargo clippy --offline --locked --all-targets -- -D warnings` OK.
  - `cargo test --offline --locked --all-targets`: 106 passed.
- **Not verified on screen:** there's no display here (Open item 8).
- Codex's uncommitted log entries were left out of this commit.

## 2026-12-18 · Claude · Installer warm-up for the first launch

The owner measured beta 2 on Windows. First launch after installing: "Window ready 5291 ms after the process started (5095 ms before Retroloom's code ran)". Second launch: 195 ms (43 ms before). The delay is Windows Defender's first-run check of the new, unsigned executable, which happens before `main`. The owner asked: "Add the installer warm-up: a --warm-up flag run hidden at the end of setup, done by the Implementation Engineer".

- **Who did what:**
  - The DVM Implementation Engineer (OpenCode, glm-5.3, profile as configured) made the change.
  - The lead reviewed it and fixed README install step 4, which still promised a slow first start.
- **Code:**
  - `src/main.rs::warm_up(args)` is checked as the first statement of `main()`. `retroloom --warm-up` returns at once: before the single-instance lock, logging, settings and eframe, and before the first argument would be taken as a library path.
  - Unit test `tests::warm_up_only_when_the_first_argument_is_exactly_the_flag`.
- **Installer:** `packaging/retroloom.iss` `[Run]` has a new entry, `retroloom.exe --warm-up` with `runhidden waituntilterminated` and the status "Preparing Retroloom...". It runs before the "Launch Retroloom" box, and on silent installs too.
- **Integration test:** `tests/warm_up.rs` runs the built binary with `--warm-up` and expects a quick success with no display.
- **README:** install step 4, and the "first start is slow" troubleshooting tip (macOS and development builds still have it).
- **Checks:**
  - `cargo fmt --check` OK.
  - `cargo clippy --offline --locked --all-targets -- -D warnings` OK.
  - `cargo test --offline --locked --all-targets`: 104 passed.
  - `./target/debug/retroloom --warm-up` exits 0 in 4 ms.
- **Not verified:**
  - Inno Setup and Windows can't run here; CI's silent install and uninstall step will exercise the new entry.
  - Whether Defender's verdict carries over to the first real launch can only be seen on a fresh version on the owner's PC.
- Codex's uncommitted log entries were left out of this commit.

## 2026-12-18 · Claude · Prepare 0.1.0-beta.2 as a draft release

The owner asked to "Prepare 0.1.0-beta.2 as a draft release (don't publish)".

- **Who did what:**
  - The DVM Release Manager profile (OpenCode, glm-5.3-flash, used as configured) made the version bump and wrote the release notes.
  - The lead reviewed the diff, tightened one sentence in the notes, reran the checks, committed, pushed and ran **Draft release**.
- **Files:**
  - `Cargo.toml` and the root package line in `Cargo.lock` (no dependency changes).
  - `packaging/retroloom.iss`: AppVersion and OutputBaseFilename set to 0.1.0-beta.2; VersionInfoVersion 0.1.0.102.
  - The README version line.
  - New `docs/release-notes/0.1.0-beta.2.md`, covering the update check, the resizable library panel and the issue forms. It notes that beta 1 users must download beta 2 by hand, because beta 1 has no update check.
- **Checks:**
  - `cargo fmt --check` OK.
  - `cargo clippy --offline --locked --all-targets -- -D warnings` OK.
  - `cargo test --offline --locked --all-targets`: 102 passed (`installer_version_matches_cargo` included).
  - actionlint OK.
- **Not published:** the draft `v0.1.0-beta.2` is a pre-release draft, so no tag exists until it is published. Codex's uncommitted log entries were left out of this commit.

## 2026-12-18 · Claude · Slint trial planned, then dropped

The owner asked whether moving the front end to Slint was worth considering, then asked for a trial plan through Paseo's agents.

- **Who planned it:** the DVM Software Architect profile (Claude Opus, plan mode), with the lead orchestrating.
  - Two OpenCode engineer profiles that had first been put in plan mode were stopped. The owner wants each role used as configured: architect = Claude, engineers = OpenCode.
  - Third-party web search requests from OpenCode were declined.
- **The plan:** a throwaway `trial/` workspace on its own branch. A matched egui shell and a Slint 1.19.1 shell of the sidebar and list, compared blind on text sharpness, plus size, start time, CPU and scrolling. About 26 agent hours.
- **Deciding finding** (checked by the lead in the local registry): Slint 1.19.1 draws grayscale text too.
  - The Skia renderer only enables subpixel positioning (`i-slint-renderer-skia-1.19.1/itemrenderer.rs:1277`; no edging or pixel-geometry settings).
  - The software renderer rasterises with `swash::zeno::Format::Alpha` (`i-slint-renderer-software-1.19.1/fonts/vectorfont.rs:296`).
  - femtovg wasn't available locally to check.
  - So Slint wouldn't bring the ClearType-style text that motivated the idea.
- **Decision:** the owner said "lets not waste tokens on it then". Retroloom stays on egui/eframe; no trial was built and nothing in the repo changed apart from this entry. If soft text comes up again, look at egui-side options (font size, hinting, Segoe UI sizes) before any toolkit change.
- **Checks:** none needed; documentation only.

## 2026-12-18 · Claude · Resizable library panel

The owner asked: "make the left panel adjustable is width. Now its a locked size, i want it to be able to adjust like the right panel."

- **Change** (`src/shell.rs::sidebar`):
  - `library_navigation` now uses `default_size` (the old 16.8 % of the window, 174–282 pt) with `size_range(174..=max)` and `resizable(true)`, instead of `exact_size`.
  - `max` is the available width minus 700, clamped to 174–440, so the list and the details keep room.
  - egui stores the width in its memory, which eframe persists.
  - The same 4 × 40 pt grip as the details panel is painted on the panel's right edge.
- **Drag-to-collapse:** egui's `show_switched` folds a panel into its rail when its edge is dragged past the rail. The details panel already did this; the library panel now does too, and `nav_collapsed` follows.
- **Test:** `tests::the_library_panel_resizes_by_dragging_its_edge` drags the edge headlessly through egui input events.
  - It starts at about 270 pt (1600 pt window).
  - Dragging 100 pt wider moves the edge 100 pt.
  - A drag past the limits stops at 440 pt and then at 174 pt.
  - Dragging past the rail folds the panel to 46 pt.
- **Docs:** DESIGN.md (left panel) and the README's "Using the library" (a "Side panels" bullet).
- **Checks:**
  - `cargo fmt --check` OK.
  - `cargo clippy --offline --locked --all-targets -- -D warnings` OK.
  - `cargo test --offline --locked --all-targets`: 102 passed.
- **Not verified on screen:** Xvfb starts in this sandbox, but clients can't connect to its display. The grip's position and the resize cursor need a look in a real build (Open item 8).
- Codex's uncommitted log entries from the same day were left as they were and are not part of this commit.

## 2026-12-18 · Claude · Update check and issue templates

The owner picked these from a list of suggestions: "Start with the update check and the issue templates".

- **Update check** (`src/updates.rs`, new):
  - One GET to `api.github.com/repos/divemost/divemost-retroloom/releases?per_page=30`. It runs at startup on a background thread, at most once a day (`Preferences.update_checked`). A failed check is retried at the next start.
  - It sends only the User-Agent `Retroloom/<version>` plus GitHub's Accept and API-version headers. No redirects, 8 s connect and 20 s total timeouts, body capped at 2 MiB.
  - `Version` orders alpha < beta < rc < final release. Beta users are offered newer betas and final releases; final-release users are offered final releases only. Drafts are ignored.
  - Tags with anything other than ASCII letters, digits, `.` and `-` are rejected, because `u64::from_str` accepts `+`. `release_page` builds `…/releases/tag/<tag>` only from a valid version tag.
  - New preferences: `no_update_check`, `update_checked` and `update` (the newest later tag).
- **UI** (owner-requested):
  - An **Update available** note (download icon and 14 pt text in `theme::accent`, frame on hover) sits in the title bar, left of the ScreenScraper dot. Its tooltip names the version; a click calls `ctx.open_url`.
  - Settings → Library & theme gets an **Updates** section: a "Check for new versions once a day" tick box, "This is version …", and a link to the newer one.
  - DESIGN.md has been updated.
- **eframe `links` feature:** turned on so `open_url` reaches the browser. It's one of eframe's default features but was off. The lockfile adds only `webbrowser` 1.2.7; all its dependencies were already in the tree.
- **Issue templates** (`.github/ISSUE_TEMPLATE/`):
  - `bug_report.yml` (label `bug`): version, computer, system version, firmware, what happened, steps, expected, API log (`render: text`) and screenshots. It warns against pasting passwords and attaching ROMs.
  - `system_request.yml` (label `enhancement`): a missing system folder, a file type, or another firmware.
  - `config.yml`: keeps blank issues and adds a Download link.
  - Both labels exist in the repo. The YAML parses with PyYAML; GitHub's form rendering has not been seen yet.
- **Docs:** README (Updating, the Settings table, Privacy) and `docs/security.md` describe the request.
- **Tests:** 6 new, 101 in total.
  - `updates::tests` cover ordering, rejected tags, beta and final channels, release pages, and a loopback check of the request headers and of errors.
  - `tests::a_newer_release_shows_a_note_that_opens_its_page` draws the title bar headlessly. It checks the note is hidden with no tag, an older tag, the same tag, a non-version tag or the check turned off, then clicks it and expects one `OpenUrl` to the release page.
  - A temporary live test against GitHub (removed afterwards) returned: 0.1.0-beta.1 → none, 0.1.0-alpha.1 → `v0.1.0-beta.1`, 0.0.9 and 0.1.0 → none.
- **Checks:**
  - `cargo fmt --check` OK.
  - `cargo clippy --offline --locked --all-targets -- -D warnings` OK.
  - `cargo test --offline --locked --all-targets`: 101 passed.
  - actionlint OK.
- **Not verified:**
  - The note's look on a real screen; there's no display here.
  - Opening the browser on Windows, macOS and Linux.
  - Windows and macOS builds with `webbrowser`; CI will build them.

---

## 2026-12-18 · Claude · Publish 0.1.0-beta.1 as a pre-release

The owner asked to push `feat/foundation` and `main` (both now at `fab2f8c`, "Replace chrono with jiff") and rerun **Draft release**, and then said: "Just publish them as pre releases."

- **Runs:**
  - Draft release 50176958357 (from `c802aa6`, still using chrono) passed.
  - Rerun 50181031798 on `main` (from `fab2f8c`) passed all jobs: windows/package, unix/linux, both macos-build jobs, unix/macos and draft.
  - The draft's four files were replaced by the `fab2f8c` builds: Setup.exe, the universal dmg, the Linux tar.gz and SHA256SUMS.txt.
- **Published** with `gh release edit v0.1.0-beta.1 --draft=false --prerelease --latest=false`.
  - Result: the release is a published pre-release, not marked as latest.
  - GitHub created the tag `v0.1.0-beta.1` at `fab2f8c`.
  - The tag push also starts the Windows and Unix workflows on the tag. They only upload artifacts and don't touch the release.
- **Not checked by a person yet:** the published files on real Windows, macOS and Linux machines (Open items 8, 10 and 16).
- **Checks:** no code changed since `fab2f8c` (fmt, clippy and 95 tests passed there; see the entry below).

---

## 2026-12-17 · Claude · Replace chrono with jiff

The owner asked to "Replace chrono with jiff for the local times (keep the same formats)" after `cargo audit` flagged chrono as unmaintained (RUSTSEC-2026-0543).

- **Code:**
  - `jiff = "1.1"`, default features: system time zone, `/usr/share/zoneinfo` on Unix, a bundled tzdb on Windows.
  - In `src/api_log.rs`, `Entry::clock` and the saved log line go through `zoned(at, zone)`: `Timestamp::try_from(SystemTime)`, falling back to the epoch for times outside jiff's range, then `to_zoned_datetime`. The formats are unchanged: `%H:%M:%S`, and `%Y-%m-%d %H:%M:%S %:z`.
  - The new `api_log::file_stamp()` (`%Y-%m-%d_%H-%M-%S`) names log files (`main.rs`) and backups (`gamelist.rs`).
  - jiff 1.x names differ from 0.2: `ZonedDateTime` and `to_zoned_datetime`.
- **Lockfile:** chrono, iana-time-zone and iana-time-zone-haiku removed; jiff, jiff-core, jiff-static, jiff-tzdb and jiff-tzdb-platform added, all 1.1.1/1.0.0. Nothing else moved.
  - `~/.cargo` is read-only in this sandbox, so the lock was resolved with `CARGO_HOME=$TMPDIR/…` and crates.io access, and the project was then built `--offline` against the existing cache. Linux doesn't need the Windows-only tzdb crates.
- **Windows:** a scratch crate using the same calls passes `cargo clippy --target x86_64-pc-windows-gnu -D warnings`, and its tree includes `jiff-tzdb-platform → jiff-tzdb`. On Linux it prints local time and follows `TZ`.
- **Test:** `api_log::tests::log_and_file_name_times_keep_their_formats` covers fixed +02:00 and −05:00 zones and the stamp's shape.
- **Checks:**
  - `cargo fmt --check` OK; `cargo clippy --offline --locked --all-targets -- -D warnings` OK; `cargo test --offline --locked --all-targets` 95 passed.
  - `cargo audit`: 0 vulnerabilities. The chrono warning is gone; the zvariant, zvariant_derive and zbus_names warnings remain (v5 via eframe/accesskit on Linux; v4 only in the lockfile, from keyring's optional async backend, never built).
- **Not in the draft yet:** the 0.1.0-beta.1 draft run started before this change; rerun **Draft release** on `main` after pushing to include it.
- **Committed locally:** not pushed.

---

## 2026-12-17 · Claude · Prepare 0.1.0-beta.1 (draft release)

The owner asked: "Prepare the 0.1.0-beta.1 release: bump the version, make the workflows build on main and on tags and attach the files to a draft GitHub release. Don't publish yet."

- **Version:** `0.1.0-beta.1` in Cargo.toml and Cargo.lock (the only lock change), `packaging/retroloom.iss` (AppVersion, OutputBaseFilename, VersionInfoVersion `0.1.0.101`) and the README.
  - The fourth file-version number follows a documented scheme: alpha n is n, beta n is 100 + n, rc n is 200 + n, a release is 1000.
  - The new test `installer_version_matches_cargo` checks the installer script against `CARGO_PKG_VERSION`. The macOS Info.plist and Windows exe metadata already follow Cargo.
- **Workflows:**
  - `windows.yml` is now "Windows build" and `unix.yml` "Linux and macOS builds". Both run on pushes to `main`, `feat/foundation` and `v*` tags, on `workflow_dispatch`, and on `workflow_call`, with the two developer ID secrets declared optional.
  - Artifact names lost "-alpha", and the Windows checkout no longer persists credentials.
  - **New `release.yml`** ("Draft release", `workflow_dispatch`):
    - It calls both build workflows with the secrets passed explicitly. Its draft job, which only runs on `main` with `contents: write`, downloads the `Retroloom-*` artifacts and requires exactly the three packages for the Cargo version.
    - It writes `SHA256SUMS.txt`, then creates draft release `v<version>` (marked pre-release when the version has a `-`), targeting the run's commit, with `docs/release-notes/<version>.md` as notes. On a rerun it updates the draft and re-uploads with `--clobber`.
    - It refuses to touch a published release. The tag is only created when someone publishes the draft.
  - **Lint:** actionlint is clean. zizmor (offline) reports only `ci.yml`'s existing artipacked warnings and two help notes suggesting a newer syntax for workflows in the same repo; the documented `./.github/workflows/…` form was kept.
- **Release notes:** `docs/release-notes/0.1.0-beta.1.md`. Facts checked: 36 KNULLI systems in `src/systems.rs`, 18 languages, issues enabled.
- **Checks:**
  - `cargo fmt --check` OK; `cargo clippy --locked --all-targets -- -D warnings` OK; `cargo test --locked --all-targets` 94 passed.
  - `cargo audit` (with a temporary advisory DB, since `~/.cargo` is read-only in the sandbox): 0 vulnerabilities, 7 unmaintained warnings. They are `chrono` (RUSTSEC-2026-0543; used for local times in the API log) and zbus_names, zvariant and zvariant_derive (RUSTSEC-2026-0370/0371/0372, through rfd and keyring). See Open item 17.

---

## 2026-12-17 · Claude · main fast-forwarded to feat/foundation

The owner approved: "Once the CI runs are green, fast-forward main to feat/foundation and push it".

- **First runs of `b49ff6b`, all green:**
  - Windows alpha artifacts `50075368932`, Linux and macOS alpha artifacts `50075368772` and Rust CI `50075368660`.
  - **Linux:** the smoke test logged "Startup · Window ready 85 ms" under Xvfb.
  - **macOS:** the universal app (`lipo`: x86_64 arm64) logged "Window ready 446 ms".
  - Every platform's build log shows the developer ID built in.
- **Push:** `feat/foundation` was pushed (`be46746`, the README, docs only), then `origin/main` was fast-forwarded from `52be546` to `be46746`. The repo's front page now shows the README.
- **Not done yet:** the artifact workflows still only trigger on `feat/foundation` and don't publish GitHub Releases. The README's Releases link stays empty until the first release.
- **Committed locally:** this entry only; not pushed.

---

## 2026-12-17 · Claude · README for the front page

Branch `feat/foundation`. The owner asked for "a good readme on the main page too. with instructions etc.". `origin/main` has only the initial commit, with no README and no code, and `feat/foundation` is 94 commits ahead of it.

- **README:**
  - New sections:
    - **What you need**: library, account, supported systems.
    - **Download and install**: a per-system file table pointing at the Releases page, with numbered steps for Windows (SmartScreen, the launch tick box), macOS (Gatekeeper's **Open Anyway**, the Documents prompt) and Linux (`install.sh`).
    - **Updating** and uninstall notes.
    - Development builds folded into a `<details>` block.
  - The banner now says "Early version" instead of "Alpha".
  - Backup and log paths are written with `/`, not Windows separators.
  - The troubleshooting note on slow first starts covers macOS too.
  - Development links `unix.yml`.
- **The Releases link** shows an empty page until the first release is published.
- **Getting it onto `main`** needs the owner's approval: a fast-forward of `main` to `feat/foundation`, ideally once the first `unix.yml` run is green. The artifact workflows only trigger on `feat/foundation` today.
- **Checks:** docs only; no code changed since the last entry (fmt, clippy and 93 tests passed there).
- **Committed locally:** not pushed.

---

## 2026-12-17 · Claude · Linux and macOS builds

Branch `feat/foundation`. The owner asked for "a mac and linux version". Rust CI already passed on ubuntu-latest and macos-15-intel. The code already branches on the platform: Windows-only custom title bar, `open`/`xdg-open`, the rfd file chooser through the xdg portal (zbus, no GTK), apple-native keyring and Secret Service.

- **Workflow** `.github/workflows/unix.yml`, "Linux and macOS alpha artifacts" (push to `feat/foundation`, `workflow_dispatch`):
  - **Linux** (`ubuntu-22.04`, for older glibc):
    - Builds a release with the developer ID secrets and packs `Retroloom-<version>-Linux-x86_64.tar.gz`: the binary, `retroloom.desktop`, `install.sh`, the PNG and SVG icons, and the licenses. It prints `ldd`.
    - It then installs the package, runs the app under `xvfb-run` for 20 s, requires that it's still running and that the session log has a **Startup** line (a drawn frame), and uninstalls it.
  - **macOS:**
    - Native release builds on `macos-15` (aarch64) and `macos-15-intel` (x86_64) with `MACOSX_DEPLOYMENT_TARGET=11.0`.
    - A third job combines them with `lipo` into `Retroloom.app`. It fills `packaging/macos/Info.plist` (version, short version, run number) and builds `Retroloom.icns` from `packaging/macos/icon-1024.png` with sips and iconutil.
    - The app gets an ad-hoc signature, since it isn't notarized; this avoids the "damaged" message. It's packed in `Retroloom-<version>-macOS-universal.dmg` with an Applications link.
    - The job then starts the app for 20 s and checks the Startup line.
  - **Pins:** the same pinned checkout and upload-artifact SHAs as `windows.yml`, plus `actions/download-artifact` v7 pinned to `37930b1c…`, resolved with the GitHub API.
  - **Lint:** actionlint is clean; zizmor (offline) reports no findings.
- **Packaging files:**
  - `packaging/linux/install.sh` (POSIX sh, shellcheck and shfmt clean) installs per user to `~/.local/share/retroloom`, links it into `~/.local/bin` and adds the menu entry with an absolute `Exec` and the hicolor icons. `--uninstall` removes them and leaves libraries, backups and logs.
  - It was tried locally with a throwaway `HOME`. `desktop-file-validate` isn't installed here.
  - `packaging/macos/icon.svg` is `retroloom.svg` on Apple's 1024 grid (824-point body). `icon-1024.png` was rendered from it with resvg in a scratch project outside the repo.
- **App:** `ViewportBuilder::with_app_id("Retroloom")` lets Linux desktops match the window to the desktop file (`StartupWMClass=Retroloom`). It must equal the eframe app name, because eframe names the settings folder after the app id; any other value would move existing users' preferences.
- **README:** macOS and Linux install sections (Gatekeeper's **Open Anyway**, the Documents prompt, the portal and keyring requirements) and the version line.
- **Not verified yet:**
  - None of the new CI jobs have run; this commit isn't pushed.
  - The app hasn't been checked by eye on macOS or a Linux desktop.
  - Apple Silicon is the first platform where the bindgen miniaudio path is built in CI.
- **Checks:** `cargo fmt --check` OK; `cargo clippy --locked --all-targets -- -D warnings` OK; `cargo test --locked --all-targets` 93 passed.
- **Committed locally:** not pushed.

---

## 2026-12-17 · Claude · Launch from the installer, startup timing

Branch `feat/foundation`. The owner said the installer is "very slow to start", installs quickly, and the first launch is "very slow" with "no indication that it is starting". They want to check the launch before a public release.

- **Likely cause** (not measured on Windows): unsigned binaries. Defender and SmartScreen check an unknown executable before running it, and every build is a new file. The library scan and account check already run in background threads after the window opens.
- **Installer** (`packaging/retroloom.iss`): a `[Run]` entry adds a ticked "Launch Retroloom" box on the last page (`nowait postinstall skipifsilent`).
- **Startup timing** (`src/main.rs`, `src/api_log.rs`):
  - `main` records `Instant::now()` and, on Windows, how long ago the process was created. `process_started()` uses `GetProcessTimes`.
  - The first frame logs `ApiLog::startup`, e.g. "Startup · Window ready 440 ms after the process started (40 ms before Retroloom's code ran)".
  - A slow start with small numbers means the delay happened before the process existed.
  - Off Windows, the line counts from `main`.
- **Dependency:** `windows-sys` 0.61 (`Win32_Foundation`, `Win32_System_Threading`), already in the tree through winit. Cargo.lock gained one line. The Windows-only function couldn't be compiled in this crate here (`ring` needs MinGW), so it was checked with `cargo clippy --target x86_64-pc-windows-gnu -D warnings` in a scratch crate against windows-sys 0.61.2.
- **README:** a slow-first-start note under Install and Troubleshooting.
- **SignPath Foundation** (free OSS signing) was looked into and declined: the certificate would name SignPath Foundation as publisher. Builds stay unsigned for now; see Open item 15.
- **Test:** `api_log::tests::startup_line_names_the_time_before_retroloom_ran`.
- **Checks:** `cargo fmt --check` OK; `cargo clippy --locked --all-targets -- -D warnings` OK; `cargo test --locked --all-targets` 93 passed.
- **Committed locally:** not pushed.

---

## 2026-12-17 · Claude · Bigger Settings window, hide icons at the outer edges

Branch `feat/foundation`. The owner asked:
- to make Settings "a little bit bigger": it could "just barely not fully" show the Metadata tab;
- for symmetric hide icons, "either both on the inside of the panel or both on the outside". Both were on the right of their titles.

- **Settings** (`src/main.rs::preferences`):
  - The size went from 556 × 464 to 640 × 600, capped at the app window minus 96 points each way; the app's minimum window is 900 × 550.
  - A temporary measurement showed the Metadata tab needs about 365 points of scroll area, against about 380 available before. It now fits with room to spare. Library & theme (about 785 points) still scrolls.
- **Hide icons:** both are at the outer edges, which keeps the toggle in the same spot as the rail's show button.
  - **Library** (`src/shell.rs`): the icon is at the left, 18 points into the content, followed by the "Library" title at 47 points, aligned with the entry names. The "Systems" heading stays at 10.
  - **Game details** (`src/inspector.rs`): the icon is 26 points in from the panel's outer edge, matching the library's 8-point margin plus 18.
- **Verification:** a temporary offscreen render of both headers and of Settings on the Metadata tab, not committed.
- **Docs:** DESIGN.md updated.
- **Checks:** `cargo fmt --check` OK; `cargo clippy --locked --all-targets -- -D warnings` OK; `cargo test --locked --all-targets` 92 passed.
- **Committed locally:** not pushed.

---

## 2026-12-17 · Claude · Panel icon replaces the details Hide button

Branch `feat/foundation`. The owner asked for the same icon on the right as on the left; the "Hide >" text button in the Game details header looked out of place.

- **Change** (`src/inspector.rs`):
  - The header's `Button::new(("Hide", chevron))` is replaced by `panel_toggle_at(…, left = false, opens = false, "Hide game details")`, placed over the header row's right edge like the library's, so the header height doesn't change.
  - Its tooltip and accessible label stay "Hide game details".
  - `CHEVRON_RIGHT` is no longer used and was removed.
- **Docs:** DESIGN.md updated.
- **Verification:** a temporary offscreen render of both headers, not committed.
- **Checks:** `cargo fmt --check` OK; `cargo clippy --locked --all-targets -- -D warnings` OK; `cargo test --locked --all-targets` 92 passed.
- **Committed locally:** not pushed.

---

## 2026-12-17 · Claude · System badges

Branch `feat/foundation`. The owner wanted an icon for every system so the collapsed left rail is clear. They were shown two mockups, rendered with resvg in a scratch project outside the repo: device shapes and short-name badges. They chose badges.

- **Badges** (`src/shell.rs`):
  - `system_badge` gives every KNULLI system a short name: NES, FDS, SNES, N64, GB, GBC, GBA, NDS, VB, PM, SG1K, SMS, MD, 32X, GG, SCD, MCD, PCE, SGX, PCECD, NGP, NGPC, WS, WSC, 2600, 5200, 7800, LYNX, CV, MSX, MSX2, MAME, FBN, ARC, NEO, PS1. Unknown ids use their first four letters.
  - `badge` draws a 16-point outlined tag (1.5-point stroke, whole-point position) with bold 9-point text, shrinking the text to keep the tag at most 30 points wide.
  - `Mark` (glyph or badge) is what `nav` and `rail_item` draw. Scopes keep their Lucide glyphs.
  - Marks in the expanded list sit in a 30-point slot with the name 37 points after it, so the names moved 5 points right.
  - The handheld/gamepad split and its two icon constants are gone.
- **Names:** `system_name` now covers all KNULLI systems (Famicom Disk System, Pokémon Mini, SG-1000, Sega 32X, Mega CD, SuperGrafx, PC Engine CD, Neo Geo Pocket (Color), Atari 2600/5200/7800, ColecoVision, MSX, MSX2, MAME), so tooltips and headings no longer show uppercased folder names.
- **Sidebar width** is rounded to whole points. egui's debug overlay flagged the fractional panel edge as unaligned, which also softened the edge line.
- **Verification:**
  - test `shell::tests::every_system_has_its_own_badge_and_name`;
  - a temporary offscreen render of the expanded list and the rail, checked by eye and not committed.
- **Checks:** `cargo fmt --check` OK; `cargo clippy --locked --all-targets -- -D warnings` OK; `cargo test --locked --all-targets` 92 passed.
- **Committed locally:** not pushed.

---

## 2026-12-17 · Claude · Sliding side panels with icon rails

Branch `feat/foundation`. The owner asked:
- for the game details to slide in and out "just like the api log", and the left panel too;
- for an icon instead of the vertical "Show game details" text;
- mid-task: keep the system icons visible on the collapsed left rail, with the system shown on hover;
- mid-task: icons for every system, so each is clear. Not done yet; see Open item 14.

- **Slide** (`src/shell.rs::sidebar`, `src/inspector.rs::inspector`): both panels use `Panel::show_switched`, with a 46-point rail as the collapsed panel and the full panel as the expanded one. This is egui's `animate_expansion`, the same 0.2 s animation the API log uses. The details panel stays resizable, so egui's drag-to-collapse (dragging below 246 points) now also hides it.
- **Icons** (`src/theme.rs`):
  - `panel_icon` draws Lucide's panel-left/-right open and close shapes; the font subset lacks them and re-subsetting isn't available.
  - `panel_toggle` (allocated) and `panel_toggle_at` (placed over the Library header row without moving the layout) are 36-point buttons with no frame until hovered or focused, mint when they open a panel.
  - The vertical text is gone, and `CHEVRON_LEFT` is no longer used, so it was removed.
- **Left rail:** a show button, then the scope icons, a separator, and the system icons (`rail_item`). Each has its name and count in the tooltip and the accessible label, and the selected one keeps the selection fill and a mint strip. `Desktop::nav_collapsed` (not persisted, like `collapsed`) holds the state. `system_icon` is still the handheld/gamepad split.
- **Video:** while the details slide closed, `detail_content` paints an empty frame instead of calling `player::show`, which would start playback again every frame (`collapsed` already drops the player).
- **Test:** `side_panels_slide_to_a_rail_and_back` runs frames with time advancing and checks that both panels pass through in-between widths to the rail and back.
- **Offscreen render:** a temporary software-rasterized render of both states was checked by eye and not committed.
- **Docs:** DESIGN.md updated.
- **Checks:** `cargo fmt --check` OK; `cargo clippy --locked --all-targets -- -D warnings` OK; `cargo test --locked --all-targets` 91 passed.
- **Committed locally:** not pushed.

---

## 2026-12-17 · Claude · Segoe UI on Windows for sharper text

Branch `feat/foundation`. The owner said text "doesnt look sharp" on a 1080p screen and worse on 1440p, showing the "Retroloom" title and the "Scrape 10 games" button.

- **Cause.** The owner's crops are pixel-aligned: no Windows DPI stretching, and egui already snaps text to whole pixels. The softness is egui's grayscale anti-aliasing (no ClearType) on Open Sans, which is heaviest on Bold at 15 points.
- **First attempt, reverted** (`0c86753`, reverted in `1a5afa2`):
  - **What it did:** horizontal stem fitting (`SmoothHinting { symmetric_rendering: false, preserve_linear_metrics: false }`) and `Gamma(0.75)` instead of the dark-mode `2c - c²` coverage boost.
  - **Result:** offscreen before/after renders differed only slightly, and the owner saw no improvement.
  - **Other options tried:** no boost at all made regular and grey text too thin; turning off sub-pixel binning spaced letters unevenly.
- **Fix** (`src/theme.rs`):
  - `system_fonts()` reads `%WINDIR%\Fonts\segoeui.ttf` and `segoeuib.ttf` on Windows; elsewhere it returns nothing.
  - `fonts(system)` puts them first in the Proportional and Bold families, ahead of Open Sans. Open Sans covers missing glyphs and every other system. Lucide stays first for icons.
  - Segoe UI isn't redistributed, so the licenses are unchanged.
- **Test:** `theme::tests::system_font_leads_with_open_sans_behind` uses Open Sans as a stand-in for Segoe UI.
- **Not yet compiled for Windows:** the Windows-only function couldn't be built here (`ring` needs a MinGW C compiler); the Windows CI build compiles it.
- **Not yet checked on the owner's screens:** spacing should hold, since Segoe UI is a little narrower than Open Sans with a similar line height.
- **Docs:** DESIGN.md records the font rule.
- **Checks:** `cargo fmt --check` OK; `cargo clippy --locked --all-targets -- -D warnings` OK; `cargo test --locked --all-targets` 90 passed.
- **Committed locally:** not pushed.

---

## 2026-12-17 · Claude · README screenshots

Branch `feat/foundation`. The owner took two Windows screenshots of the gallery sample (fictional games, original art). They are saved as `docs/screenshots/video.png` (1916×1025, the main image under the intro) and `docs/screenshots/library.png` (1909×1026, under "Using the library"), with descriptive alt text. Open item 12 now lists optional extra shots. The outdated, unreferenced `docs/library.png` was then deleted at the owner's request.

---

## 2026-12-17 · Claude · README rewrite, provider label, Settings closes on outside click, more languages

Branch `feat/foundation`. The owner asked:
- "make sure to write a good readme. with some screenshots";
- the ScreenScraper item at the top "should not be a button, it should just show the provider used" (a provider drop-down later);
- clicking outside Settings should close it;
- more languages than English and Dutch.

- **README** rewritten for users:
  - **Structure:** a pitch, what it does, install, a quick start, the offline sample, using the library, a Settings table, how scraping decides, backups and logs, supported systems, troubleshooting and status. Technical details are in collapsible sections, followed by development.
  - **Accuracy:** the facts were kept from the old README and checked against the code.
  - **No screenshots yet:** see Open item 12.
- **Provider label** (`src/shell.rs`): "ScreenScraper" is a plain label with the hover text "Metadata provider". It no longer opens Settings → Account. DESIGN.md records the future drop-down.
- **Settings outside click** (`src/main.rs::preferences`): a primary press whose layer `outside()` calls outside the Settings window (Background, another Middle window, or no layer) closes it. Foreground drop-downs and tooltips don't. A press, not a click, is used, so the click that opens Settings can't close it again in the same frame.
- **Languages:** Settings → Metadata has a ComboBox over `LANGUAGES` (18 two-letter codes) with a note that missing text falls back to English. `metadata.rs` already falls back to `en`. Open item 13 covers checking the codes.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass: 89 tests, including the new `tests::presses_on_panels_close_settings_but_drop_downs_do_not`. Not seen in the running app.

---

## 2026-12-17 · Claude · Backup and log folders, steady refresh icon

Branch `feat/foundation`. The owner asked to move backups into Settings with a backup folder and an Open button, defaulting to Documents/Retroloom/Backup; to save logs automatically in Documents/Retroloom/Logs, changeable in Settings; and to choose how many backups and logs to keep ("for example last 3"). Also: the refresh icon "doesnt turn nicely on its axis".

- `src/storage.rs` (new, lib): `Keep` (serde transparent; default 3, minimum 1), `default_folder(name)` (Documents via the new `dirs` crate, home/Documents as fallback), `prune(folder, prefix, suffix, keep)` (deletes only the oldest regular files with that prefix and suffix; never folders or links) and `folder_label(dir)` (the system folder's whole path as one file-safe name, keeping the last 100 characters).
- `gamelist::commit` takes `&Backups { dir, keep }`. With a folder set, the old gamelist goes to `<dir>/<folder_label>/gamelist-<local time>.xml` (`_2`, `_3` on a clash). It is written and synced before the staged file replaces the gamelist; if the backup fails, the gamelist isn't changed. Then that folder is pruned, and a pruning failure is ignored. An empty `dir` keeps the old in-place `gamelist-*.bak` without pruning. Tests and library users get that by default, so test runs never touch Documents.
- `Options` gains `backup_dir` (empty = app default) and `keep_backups`, and `Options::backups()`. `import_cover` takes `&Backups`. The app fills in `Desktop::backup_folder()` for scrapes and cover imports.
- `ApiLog` now has a file sink: `save_to(file)` writes a header, then each entry as `YYYY-MM-DD HH:MM:SS ±HH:MM  Level  text`, flushed per line; write errors are ignored. At startup `Desktop::start_log_file` creates `retroloom-<local time>.log` in `log_folder()` and prunes `retroloom-*.log`. It runs again when the log folder changes. If the folder can't be written, the log stays in memory with an error entry.
- Settings → Library & theme → **Backups and logs** (`storage_settings`, `folder_setting`, `keep_setting`): for each folder, its path, **Change…** (folder picker), **Open** (creates the folder, then `inspector::open_external`, now `pub(crate)`) and **Use default** once changed; then "Keep the last [n]". Changing the log count prunes immediately. New preferences: `log_dir`, `keep_logs`. The footer's Backups menu and `Desktop.backups` are gone.
- Refresh icon: `theme::rotated` now rotates around the first glyph's ink centre (`ink_center`: row position + glyph position + `uv_rect.offset`, centre of `uv_rect.size`) using `TextShape::with_angle`, positioned so that pivot stays at the button centre. Before, it pivoted on the text box centre, and the glyph doesn't sit in the middle of its line height.
- README, `docs/security.md` (log files on disk, custom folders in preferences) and DESIGN.md updated.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass: 88 tests. New tests:
- `storage::tests::prune_keeps_the_newest_matching_files_only` and `labels_name_the_folder_and_stay_file_safe`
- `api_log::tests::entries_are_appended_to_the_session_file`
- `tests/merge.rs::backups_go_to_the_backup_folder_and_only_the_newest_are_kept` and `an_unwritable_backup_folder_leaves_the_gamelist_unchanged`
- `theme::tests::spinning_icons_turn_around_their_ink`

`~/Documents/Retroloom` doesn't exist after the test run. Nothing was checked in the running app (no display here). On Windows, "Open" uses Explorer with the quoted path, and `dirs` finds a Documents folder redirected to OneDrive; neither has been tried.

---

## 2026-12-17 · Claude · API log header, local log times, account check at startup

Branch `feat/foundation`. Owner requests, from a screenshot of the open log: no Close or Clear buttons; Copy log as an icon; the ">_ API log" toggle in the log's header instead of the footer, highlighted on hover; local time instead of UTC, or a setting. Then: "check connection on startup … turn red if no connection could be established if it has an account, if it has no account it should be gray."

- `src/log_panel.rs`: the header's right side is now the toggle (`log_panel::toggle`, `frame_when_inactive(false)`, chevron down) and a copy button. The copy button paints Lucide's copy shape (`copy_icon`) and shows a check for 2 s after copying. The footer (`src/shell.rs`) shows the toggle (chevron up) only while the log is closed. Close and Clear are gone; `ApiLog::clear` stays for tests.
- Adding Lucide's real `copy` glyph (U+E0A2 in 0.468.0) to `packaging/fonts/Lucide.ttf` wasn't possible: running fonttools from a downloaded wheel was blocked by the session's permission check. So the icon is drawn in code. Re-subsetting the font with U+E0A2 and switching to `icon()` is optional cleanup.
- Log times: `api_log::Entry` stores `at: SystemTime`. `Entry::clock(utc)` formats it with `chrono` (new dependency: `default-features = false`, `clock` and `std`; it adds `iana-time-zone` to Cargo.lock). The new `Preferences.log_utc` (default false, so local time) is set under Settings → Library & theme → **API log times**. The header and copied text say "Local time" or "UTC".
- Account check: `Desktop::check_account` runs `account_status` on its own thread at startup and after **Save to keyring**. It doesn't use the job slot, so the startup library scan isn't blocked. With no complete saved account (or a locked keyring) the result is `None`, shown as a gray dot. Otherwise it's `Some(authenticate ok)`, shown green or red. **Forget account** drops a check in flight. The dot's tooltips say which of these it is, including "Checking…". The check is one `ssuserInfos` request per launch and appears in the API log.
- README (log section, setup step 3) and DESIGN.md (top bar, footer and log) updated.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass: 82 tests. New: `api_log::tests::times_show_in_utc_or_local_time`; `log_panel::tests::copy_includes_version_and_context_until_cleared` now covers both zones. Not seen in the running app (no display here).

---

## 2026-12-17 · Claude · Retroloom artwork in the installer wizard

Branch `feat/foundation`. The owner asked to "add the retroloom icon in the installer" and whether .exe or .msi is better.

- `SetupIconFile=retroloom.ico` already gave Setup.exe its icon. The wizard pages still showed Inno Setup's stock images, so `packaging/retroloom.iss` now sets `WizardImageFile=wizard\large-*.png` (Welcome and Finish pages) and `WizardSmallImageFile=wizard\small-*.png` (top-right corner of the other pages).
- `packaging/wizard_images.py` (standard library only) draws them from the geometry in `retroloom.svg`. The large image is the mint "R" on the icon's navy (#192D3E) at 55 % of the width, centred at 40 % of the height. The small image is the full rounded icon with transparent corners. Sizes follow Inno Setup 6.6's image areas: large 202×386 to 534×1022, small 58 to 159. The PNGs are 0.5–5 KB each and are committed.
- PNG wizard images need a recent Inno Setup 6. The Windows CI run is the check: an older ISCC would fail to compile the script.
- .exe vs .msi: the owner was advised to keep the per-user Inno Setup .exe. MSI mainly helps managed company deployment, and neither format avoids SmartScreen without code signing. No change made.

### Verification

Looked at the generated images. The first draft put the "R" too high because the script used the x offset for y; that's fixed. Nothing in the Rust code changed. The installer itself is checked by the next Windows CI run.

---

## 2026-12-17 · Claude · No developer fields in release builds

Branch `feat/foundation`. The owner asked to drop **Use my own developer ID** ("at least not in the release").

- Settings → Account shows developer fields only in builds without a built-in ID. The checkbox and `Desktop.own_developer` are gone. Saving in a release build still clears the developer fields.
- `screenscraper::developer` now always uses the built-in pair when there is one, so a developer ID saved in the keyring by an older build can't override it silently. Builds without one still need both typed values.
- Test renamed to `the_built_in_developer_id_always_wins_and_otherwise_both_values_are_needed`. README step 3 and `docs/security.md` updated.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass (81 tests). The developer tests also pass with fake `RETROLOOM_DEVID`/`RETROLOOM_DEVPASSWORD` values.

---

## 2026-12-16 · Claude · Built-in ScreenScraper developer ID

Branch `feat/foundation`. The owner said: "I have Retroloom developer credentials and ScreenScraper's permission to ship them. Build it in." That replaces the old rule in `docs/security.md` that each user brings their own developer values. They want a beta after this.

- `build.rs` reads `RETROLOOM_DEVID` and `RETROLOOM_DEVPASSWORD` and writes `OUT_DIR/developer.rs`, with the values XOR-masked by a key made per build. Without the variables it writes `None`. It reruns when they change and prints a cargo warning "Building in the ScreenScraper developer ID" so CI logs show it happened. It never prints the values.
- `src/screenscraper.rs`: `built_in_developer()` unmasks them. `developer()` decides which pair is used: a pair typed in Settings wins; with neither field typed, the built-in pair is used; half a pair is `MissingCredentials`. `validate` and `request` use it. The missing-credentials message asks only for username and password when a built-in ID exists.
- Settings → Account (`src/main.rs`): with a built-in ID, only Username and Password show, plus a **Use my own developer ID** checkbox (`Desktop.own_developer`) that reveals the developer fields. Saving without it clears the developer fields, so the keyring holds only the user's account. Builds without the ID look as before. Existing keyrings with a typed developer ID keep using it.
- `.github/workflows/windows.yml` passes the two repository secrets to the release build and shows a warning annotation if they're missing. Linux CI and local builds don't get them.
- `docs/security.md`: records the permission (confirmed by the owner on 2026-12-16), how the values are built in, that they're recoverable, and the rotation route. Its preferences paragraph now mentions the recent-library paths added in "Recent libraries…" (it wrongly said library selections are excluded). README: setup step 3 and the build section.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass: 81 tests. The new ones are `screenscraper::developer_tests::a_typed_developer_id_wins_and_the_built_in_one_fills_in` and `the_built_in_developer_id_comes_back_unmasked`. The second test was also run with fake values in the two variables, and passed. A debug build made with those fake values doesn't contain them as plain text (`grep -a` found 0 matches).
- **Secrets:** `RETROLOOM_DEVID` and `RETROLOOM_DEVPASSWORD` are Actions repository secrets. They were first added as Codespaces secrets by mistake, and run `50003287425` built without them (the warning showed). After they were re-added under Actions, run `50004857897` (workflow_dispatch on `60f7c5d`) passed them masked, logged "Building in the ScreenScraper developer ID" and had no warning. There is also an Actions secret `RETROLOOM_DEBUGPASSWORD` (ScreenScraper's developer debug password), which the owner added for possible later use. Nothing uses it, and `docs/security.md` still says debug parameters aren't used.
- Not checked in the running app (no display here).

---

## 2026-12-16 · Claude · Scrape adds newly selected media to scraped games

Branch `feat/foundation`. The owner scraped without Video, then ticked Video and found no way to download it ("i didnt turn on video and now that i did i dont know how to download it"). The old route was Media only plus Fill gaps. They asked: "pressing scrape should download the missing media, it should be simple. just one button to update/ scrape".

- `engine::skip`: under Fill, a scrape marker now only counts as done metadata. A marked game is skipped only when every selected media type is also linked, so a newly ticked type is downloaded on the next plain Scrape. `prepare` already skips media types a game has, so existing images aren't downloaded again, and the merge only fills empty fields.
- Trade-off: a game whose media type ScreenScraper doesn't offer (for example no video) is looked up on every Fill scrape while that type is selected. Each lookup uses one request of quota. If that becomes a problem, remember "provider has none" per game and media type (not done).
- Media only stays as a setting; it is no longer needed for this.
- New test `tests/engine.rs::fill_adds_a_newly_selected_media_type_to_scraped_games` (fails without the fix, checked): a complete marked game isn't looked up; after Video is selected, it is looked up once, only the video is downloaded and the name and cover stay.
- README's Fill description is rewritten.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass (79 tests).

---

## 2026-12-16 · Claude · Metadata refresh from the main Scrape button

Branch `feat/foundation`. The owner noticed **Refresh metadata** only appears once games are ticked and asked whether the main Scrape button should offer it too.

- The **Write to library?** dialog (`src/main.rs`, `self.confirm`), which every scrape entry point opens (main Scrape, Scrape selected, Retry failed, Review game), now has two radio options bound to `Desktop.metadata_refresh`: **Scrape with your settings** (shows the policy and Media only as before) and **Refresh metadata only** (explains that every game is looked up again and media stays). The confirm button reads "Refresh and save" in that mode.
- The existing **Refresh metadata** buttons (selection line, Review game) are unchanged; they open the dialog with the refresh option preselected.
- README describes it. No engine change: `Options::metadata_refresh()` is still used in `scrape()`.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass (78 tests). The dialog hasn't been checked in the running app (no display here).

---

## 2026-12-16 · Claude · Recent libraries, reopen the last library, top bar hover

Branch `feat/foundation`. The owner tested the `3abaee9` installer (Windows alpha artifacts run `49825031434`, passed) and asked for three UI changes: a drop-down of recent locations on the library button, opening the last library automatically at startup, and hover highlights on the top-right buttons.

- `Preferences.recent` (saved with the other preferences) holds up to 8 libraries, newest first. `remember()` adds the root when a library finishes loading (`Message::Library`).
- `src/shell.rs`: when there are recent libraries, the library button opens `recent_menu` (`Popup::menu`): the libraries by their last two path parts (full path on hover, current one selected), then **Open folder…** and **Clear recent libraries** (keeps the current one). With none, it opens the folder picker as before.
- Startup scans `recent[0]` when no folder is given on the command line. `scan` checks `is_dir` in its worker thread, so an offline share doesn't block the window and shows "Library folder not found: …" in the status bar. Missing entries stay in the list.
- The top-right buttons used `frame(false)`, which in egui draws no frame even on hover. `bar_button()` (Settings, window controls) and the ScreenScraper button now use `frame_when_inactive(false)`, like the folder and rescan buttons. Other `ghost()` buttons (player, Settings close) are unchanged.
- README and DESIGN.md describe the menu, the auto-open and the hover.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass: 78 tests, including `tests::recent_libraries_put_the_latest_first_without_duplicates`. There's no display on this machine, so nobody has opened the menu or checked the hover in the running app; the owner will check them in the next installer.

---

## 2026-12-16 · Claude · Autoplay video and keep the chosen media tab

Branch `feat/foundation`. The owner tested the `209c4ca` installer (Windows alpha artifacts run `49821274115`; it passed and also proves the `raw_arg` quoting compiles). Then they asked: "make the video play automatically when going to that in the game details. Also stay on that game details page wen changing game. Dont reset to cover everytime." Both are UI changes the owner asked for; nothing else in the design changed.

- `src/player.rs::show` opens the player when there's no player yet, instead of showing a **Play video** button. Selecting another game drops the player (`Desktop::select`), so that game's video starts. A decode error still shows the system player fallback and doesn't retry in a loop.
- `Desktop.picked_tab` is set when the user clicks a media tab (`src/inspector.rs`). `select()` resets to Cover only when the tab wasn't picked, so the automatic fallback for a missing cover still works per game. Opening a library clears it.
- When the picked tab has no media for the new game, it shows the usual "No image" or "No video" placeholder.
- README and DESIGN.md describe both.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass: 77 tests, including the new `tests::a_picked_media_tab_stays_when_another_game_is_selected`. Autoplay hasn't been tried in the running app; the owner will check it in the next installer.

---

## 2026-12-16 · Claude · Fix the review findings

Branch `feat/foundation`. The owner asked to fix all six review findings and reported the first one again: "scrape also doesnt work if the gamelist says its scraped, but the image and or video was removed."

### Changes

- **Fill restores deleted media** (`src/engine.rs`). `broken_media` lists every media type whose `gamelist.xml` reference points to a missing file.
  - Under Fill, `skip()` looks such a game up even when it has a scrape marker.
  - `prepare` downloads the selected types plus the broken ones, so a removed video comes back even when Video isn't selected.
  - The merge replaces a missing-file reference for any media type. Other fields are still only filled where empty.
  - Replace, metadata refresh and cover repair don't restore extra types. Codex's `metadata_refresh_updates_marked_games…` test lists missing files and must keep them.
  - The stashed change on the owner's machine was not used; this was written fresh.
- **Descriptions keep links** (`src/metadata.rs`). `string()` now rejects only values that look like account details (`credential()`: `password=`, or `devid=`/`ssid=` after `?` or `&`, so "classid=" is kept). Links are dropped only from catalogue fields, where a link is a provider or media URL.
- **No stray cover on a failed import.** `media::place` reports whether it created the file (`store` wraps it). `import_cover` removes the image only if publishing fails and the file was new. An identical existing file stays.
- **Commas in video paths** (`src/inspector.rs::open_external`). On Windows the path goes to Explorer quoted through `CommandExt::raw_arg`. Windows paths can't contain `"`.
- **Typed attention** (`src/main.rs`, `src/browser.rs`). New engine events `Event::Skipped(path, attention)` and `Event::MediaIssue(path)` feed `Desktop.notes: HashMap<PathBuf, Note>` (Skipped, Shadowed, Choose, MediaIssue). The note is cleared when the game runs again. The "Needs attention" scope and the list's "Last run" column read the notes instead of matching status text.
- **Audio drift** (`src/player/decode.rs`). Each decoded audio buffer is placed at its packet's presentation time (`audio_start`), so a packet that fails to decode becomes silence. Gaps under 20 ms are ignored.
- **README.** The Fill description says what's restored.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 76 tests.
- `tests/engine.rs::fill_restores_deleted_media_of_scraped_games` and `failed_cover_import_removes_only_the_file_it_added` both fail with their fix disabled; that was checked.
- `metadata::tests::descriptions_keep_links_but_credentials_and_catalogue_links_are_dropped`.
- `player::decode::tests::lost_audio_packets_become_silence_not_drift`. The sample clip's audio length also matches its video.
- `tests::attention_follows_typed_outcomes_not_status_text`.

The Windows quoting compiles only on Windows, so CI is its check. It hasn't been tried with a real comma filename.

---

## 2026-12-16 · Claude · Code review after Codex's UI rework

No code change. Reviewed the whole tree, with most attention on what changed since `1bb7de1`: `player/` (H.264/AAC parsing, decoding, audio output), `artwork.rs`, `inspector.rs` (cover import, external open, metadata refresh), `browser.rs`, the `engine.rs` cover repair and metadata refresh options, `metadata.rs` catalogue fields, and the CI wrapper.
- The decoder bounds frames, packets, bytes, duration and audio. NAL lengths are checked, and decoded pictures are re-checked against the size cap.
- Media and video paths go through `contained`/`location` before reading, and writes still use the locked, compare-before-replace `gamelist::commit`.
- Batch actions disable themselves when all ticked games are hidden.

Findings are Open items 11 and 12. Item 11 (marked games with missing media) is the only one that affects results.

---

## 2026-12-16 · Claude · Settings window, hover fixes and a sliding API log

Branch `feat/foundation`. The owner allowed specific UI fixes that respect Codex's design: the Settings header looked out of place, the Settings window could be resized, hovering in Settings highlighted the list behind it, hovering top-bar buttons made everything jump a pixel, and the API log should slide up.

### Changes

- **Hover jump** (`src/theme.rs`). egui gives a button frame's stroke room by shrinking its margin by the stroke width, rounded to whole pixels. The hover and press stroke was 1.5 px (`selection.stroke`) against 1 px when idle, so a hovered button was 0.5 px smaller per side and the top bar moved by a pixel. Now hover and press use 1 px in the mint selection colour, and `selection.stroke` is 2 px. A focused text field uses that stroke, so it no longer shifts either.
  - New test `theme::tests::interaction_states_keep_widget_sizes` covers both themes. It fails with the old 1.5 px stroke; that was checked.
- **Settings header** (`src/main.rs::preferences`). The grey band was egui's untouched `widgets.open.weak_bg_fill`, the fill for the focused window's title bar. Settings now has no egui title bar: a bold "Settings" heading, a `ghost(ic::X)` close button on the right, and Esc closes it unless a text field had focus. The theme sets `widgets.open.weak_bg_fill` to `faint_bg_color`, so other dialogs' title bars and open drop-downs use the panel tint instead of grey.
- **Fixed size.** Settings uses `fixed_size([556, 464])` and `resizable(false)`. The tab content scrolls in its own `ScrollArea`, so the heading and tabs stay put.
- **Hover through windows** (`src/browser.rs`). List rows and gallery tick boxes were lit by `r.contains(pointer.hover_pos())`, which ignores layers. They now use `ui.rect_contains_pointer(r)`, which checks that the list's layer is the one under the pointer.
- **API log** (`src/log_panel.rs`). It uses `Panel::show_collapsible` with `drag_to_open(false)`, so it slides up from the footer and back down (egui's 0.2 s cubic ease-out). Dragging it below its minimum height closes it.
- **DESIGN.md.** Records whole-pixel strokes, layer-aware custom hover, the Settings window and the sliding log.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 71 tests. **Not seen rendered**: there's no display on the agent machine. The size test proves the hover jump is gone; the header, the hover leak and the slide need the owner's eyes.

---

## 2026-12-16 · Claude · Windows CI green on alpha.4

No code change. Codex's fix in `3fd2864` ("Generate Windows miniaudio bindings from the matching header") worked: **Rust CI** (run `49807563677`) and **Windows alpha artifacts** (run `49807563723`, which builds and silently installs the installer) both passed. The alpha.4 installer is the `Retroloom-Windows-x64-alpha` artifact of that run.

The owner says Codex's UI rework is great and must not be touched. Agents should leave the UI alone unless the owner asks for a UI change.

An uncommitted change to `src/engine.rs` was found in the owner's local checkout, of unknown origin. It splits `Skip::Policy` into `Listed`, `Scraped`, `Complete` and `Unlisted` with status texts, and makes Fill look up games with a broken media reference even when marked. The owner asked for it to be undone. It is kept in `git stash` as "Uncommitted Skip-reason change to src/engine.rs (undone on request)", not applied.

---

## 2026-12-16 · Codex · Embedded MP4 previews and resizable details

The first Windows Clippy step failed without a compiler annotation. Added a shared .github/cargo-check.sh wrapper for Clippy, tests and packaging to report diagnostics while preserving exit failures. The same strict checks and all 70 tests pass through the wrapper locally.

The new annotations on 7292f50 showed stale Windows bindings in om-fork-miniaudio (E0615 and E0308). The follow-up commit enables generation from the bundled header on Windows. Verified the Windows feature graph with cargo tree --locked --target x86_64-pc-windows-msvc -e features -i bindgen and repeated local formatting, strict Clippy, build and all 70 tests.

Committed the player and UI in 5a373b0. This alpha.4 packaging commit updates the sample archive, installer, notices and documentation. No change to the provider, scraping policies or gamelist export.

- src/player.rs and src/player/decode.rs play a checked local H.264 MP4 with optional AAC audio, seeking, replay, pause and mute. Decoding runs off-thread. The explicit external fallback validates the file again.
- src/inspector.rs, shell.rs, main.rs and browser.rs add width and height handles, a matching hide and reopen control, animated refresh and hover feedback. Preview changes now explains dry-run behavior before lookup. Removed the eject shortcut.
- Verified on Linux with cargo fmt --check, cargo clippy --locked --all-targets -- -D warnings, cargo test --locked --all-targets (70 passed) and cargo build --locked. cargo audit found only six existing unmaintained warnings. Native desktop checks covered inline video, pause, seek, mute, resizing both ways, reopening, preview cancellation, rescan animation and hover feedback. Used synthetic clips. The cloud desktop has no physical audio hardware. AAC sample decoding was verified in tests. No live credentials used.

---

## 2026-12-16 · Codex · List and gallery, full game details and cover repair

The owner approved both concepts and requested descriptions and a complete metadata view. Committed the catalogue and cover operations in f705d43, then the native views, metadata refresh and tests in 3354932. The alpha.3 packaging commit includes this log, DESIGN.md, docs and the offline gallery.

- src/browser.rs, shell.rs, theme.rs and icons.rs implement the shared library controls, list and gallery. src/artwork.rs checks covers off-thread and caches decoded thumbnails. src/inspector.rs shows descriptions, media and the complete saved record. Local and online cover repair are separate from metadata refresh.
- src/metadata.rs, export.rs and engine.rs use a fixed list of extended fields and preserve unrelated data on targeted writes. The API log explains skips. Extended tags, the media player and OS eject workflow still need device checks.
- Verified on Linux with cargo fmt --check, cargo clippy --locked --all-targets -- -D warnings and cargo test --locked --all-targets (66 passed). cargo audit found no vulnerabilities and six existing unmaintained warnings. Checked the native list, gallery, missing-cover prompt, selection, review, description, narrow layout and both themes with synthetic data. Checked the sample ZIP with unzip -t. No live credentials or physical card used.

---

## 2026-12-16 · Codex · Library design discussion

Reviewed the owner's dark-theme screenshots and the branch at `1bb7de1`. Only this log changed, committed as "Record library design discussion and remaining UI checks". No design has been approved or implemented.

- A game can show “Skipped by policy” and “Artwork can't be shown” at the same time. The skip rule and the state of local files answer different questions. A ScreenScraper marker alone can trigger Fill's skip. An unavailable preview alone does not establish that a file is missing.
- Shared two concept images in chat. One shows a left-aligned list with separate last-run and artwork columns. The other shows a cover grid and a proposed repair action for a verified missing file. Both keep the same filters, selection and inspector. Preserve the existing rule that only visible checked games are in the selected batch.
- If pursued, classify missing, unreadable and unchecked media separately. Keep media checks off the UI thread, especially on network shares. Keep the activity log accessible from the status bar.

Verified the reviewed revision on Linux with `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets`. All 59 tests passed.

---

## 2026-12-16 · Claude · Optimisation pass: overlap hashing, read archives once, leaner scans and UI

Branch `feat/foundation`. Committed as "Overlap hashing with lookups, read archives once and trim scan and UI work". The owner asked for a review of the whole codebase and optimisation, rewriting parts where it helps. API pacing (Open item 6) is deliberately unchanged.

### Changes

- **Hashing overlaps the network** (`src/engine.rs`). `Local` (cartridge hash and candidates, disc plan, or arcade) is worked out by `read_local` on a blocking thread through `Prefetch`.
  - While game N is looked up and its media downloaded, game N+1 is hashed. Skip decisions now come first, from `skip()`, which returns `Skip::Shadowed` or `Skip::Policy` with the same rules as before, so only games that need a lookup are prefetched.
  - `Batch::identify` and `identify_disc` take the precomputed result. "Hashing…" or "Reading disc…" shows only if the hash isn't ready yet.
  - Dropping a `Prefetch` (cancel, provider stop, end of a system) sets its own cancel flag, so the hashing stops at the next 1 MiB chunk.
  - This saves the most over SMB shares and slow card readers, where hashing a ROM can take seconds.
- **Archives are read once** (`src/roms.rs`, `src/archives.rs`). ZIP, 7z and gz up to 64 MiB are read into memory (in cancellable chunks), then hashed and unpacked from memory. Before, the whole file was read twice: once for the container hash and once to unpack. Larger archives are still streamed twice. `archives::members` and `gzip` take any reader. The hash buffer grew from 64 KiB on the stack to 1 MiB.
- **Leaner scans.**
  - `roms::discover` checks entries with `plain()`, which uses the file type from reading the directory (and the cached metadata on Windows) instead of an extra `symlink_metadata` call per entry.
  - `library()` uses the new `engine::locate` (path only) instead of `location`, which re-checked every path component.
  - Artwork references are kept as `Row.art` and checked for containment by `artwork()` only when a game is selected. A missing file still falls through to the next reference.
  - `engine::run` still uses the checked `location`.
- **One gamelist parse per system in the engine.** The new `gamelist::survey` returns the index and the unresolved paths from one parse.
- **UI per-frame work.**
  - Ticks are `Row.ticked` (carried over by path on rescans) instead of a `HashSet<PathBuf>` hashed for every visible row each frame. The Shift-click anchor is a row index.
  - Sidebar system counts are computed once per scan (`Desktop.systems`) instead of a `BTreeMap` of cloned strings each frame.
  - `library_view::sort` computes each row's key once (lowercase text, or numbers for rating and players) instead of lowercasing both strings on every comparison. Unparsable ratings now sort with the missing ones; they already displayed as "Not scraped".
- **Dead code removed.** `src/workflow.rs` (an older headless API used only by its own test), `Client::lookup`, `ApiError::Ambiguous` and `metadata::select_media`. Its test now uses `select_width`.
- **Docs.** `docs/architecture.md` describes the overlap, the in-memory archives and where paths are checked.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 59 tests.
- New: `tests/engine.rs::next_game_is_hashed_while_the_current_one_is_looked_up`. It fails with the prefetch disabled; that was checked.
- New: `roms::identification_tests::archives_hash_the_same_from_memory_or_disk`, which compares the in-memory and streamed paths for ZIP and gz, and checks cancellation.
- Removed with `workflow.rs`: `cancelled_batch_does_not_call_provider`.

The Windows-only branch of `plain()` (reparse attribute through walkdir's cached metadata) compiles only on Windows, so CI's Windows job is its check. No speed measurements on a real SMB share yet (Open item 6).

---

## 2026-12-16 · Claude · Sort, filter and scrape only selected games

Branch `feat/foundation`. Committed as "Sort and filter the library by scraped fields and scrape only ticked games". The owner asked for sorting and filtering by publisher and everything else that is scraped, and for scraping only the selected games.

### Changes

- **`src/library_view.rs` (new).** The `Field` enum (filename, title, system, developer, publisher, genre, release date, rating, players) and its pure helpers:
  - `display` shows dates as `1991-06-23` and ratings as `x/5` in halves;
  - `filter_value` groups dates by year;
  - `values` returns distinct values with counts;
  - `search` covers filename, title, developer, publisher and genre;
  - `sort` puts missing values last in both directions and breaks ties by filename.
  It has three unit tests.
- **Rows** (`src/main.rs`). `Row.meta` holds the `gamelist.xml` tags from `library_view::TAGS`, filled in `library()`.
- **Cached view.** `Desktop::refresh_view` rebuilds the visible, sorted indices only when a `ViewKey` input changes: rows `generation` (bumped on every `Message::Library`), system, search, filter or sort. Sorting no longer happens per frame during a scrape.
- **List.** It has five columns: tick box, ROM file, detail, system and status.
  - The detail column shows the sort field, or the filter field when sorting by file or system, otherwise the title. "Not scraped" is muted.
  - Clickable column headers sort, and clicking the active header reverses it. The direction is a drawn arrow.
  - There is a **Sort by** combo with an Ascending/Descending button, a **Filter** field combo, and a value combo whose values and counts are computed only while it is open, plus Clear.
  - `Preferences` now persists `sort` and `descending`. The filter is per session.
- **Ticking** (`picked: HashSet<PathBuf>`, `anchor`).
  - Clicking the tick box or Ctrl/Cmd-clicking toggles a game, Shift-click ticks the range from the anchor in view order, and a plain click only shows details.
  - The header box ticks or unticks every shown game, with a partly-ticked state. Ctrl/Cmd+A and Esc work when no text field has focus.
  - Ticks survive sorting, filtering and rescans. Paths that are gone are dropped, and opening a different root clears them.
  - The tick box is drawn by `tick_box` (teal fill, white check or dash) and reports `Role::CheckBox`.
- **Actions.** With ticked games in view, the toolbar shows **Scrape N selected**, **Preview N selected**, Retry failed (within the selection) and Clear selection. The details panel shows a summary (`selection_summary`): count, up to 6 names, the number ticked but hidden, and Scrape, Preview and Clear. Only ticked games in the current view are scraped. That is deliberate, so a hidden tick never writes unseen.
- **README.** "Prepare a card" documents sorting, filtering and ticking.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 58 tests. **Not visually verified** (no display; see Open item 8).

---

## 2026-12-16 · Claude · Scrape status icons and a less flat UI

Branch `feat/foundation`. Committed as "Show per-game scrape status and refresh the library and details layout". The owner asked for a spinner next to the game being processed, a green check when done and a red cross on failure, and then said the UI could be overhauled a bit because it felt flat. Done with the Impeccable skill as a refinement: the teal identity and both themes are kept, with no new visual world.

### Changes

- **Engine events** (`src/engine.rs`). `Event::Completed(rom)` is sent after a game is prepared. `Event::SystemDone(dir)` is sent after a system's gamelist was written or needed no change; never for previews or after cancellation.
- **Status icons** (`src/main.rs`: `RowState`, `status_icon`, `success_color`). These are drawn with the painter, not typed glyphs, in a 16 px slot:
  - spinner while working;
  - grey check when prepared but not written (always the case in a preview);
  - green check once the game's system is written;
  - red cross on failure.
  Each icon has hover text. Games skipped by policy or waiting for a choice get no icon. State resets at the start of each scrape, and spinners clear when the batch ends. Green is `rgb(24,122,64)` in light and `rgb(112,214,145)` in dark mode; red uses the existing `error_fg_color`.
- **Library list.** Each row is a single click target allocated at full width (34 px):
  - teal selection fill, hover fill and odd-row tint;
  - a focus ring and keyboard activation;
  - AccessKit info (`Role::Button`, selected state, filename).
  The column header is a tinted band, the system column is muted, and "Unlisted" is muted. The Library heading shows the number of matching games.
- **Details panel.**
  - A fixed-height artwork frame, with "No artwork yet", "Loading artwork…" or "Artwork can't be shown" when there's no image.
  - An 18 px title, the filename below it, and the system as a pill.
  - The status in a tinted box with its icon (a red tint when it failed, with "View API log").
  - Labelled full-width pickers for archive member and provider match.
  - Full-width "Scrape game" (primary) above "Preview game".

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 55 tests. New test: `tests/engine.rs::completion_events_mark_games_then_their_system`. **Not visually verified** (see Open item 8).

---

## 2026-12-16 · Claude · KNULLI-style media filenames

Branch `feat/foundation`. Committed as "Name media files like KNULLI's scraper". The owner found names like `retroloom-6be5…f2d6.png` unreadable and asked to change them.

### Source

KNULLI's `es-app/src/scrapers/Scraper.cpp` (`getSaveAsPath`) saves to `<system>/images/<ROM stem>-<suffix><ext>`, flat (subfolders aren't mirrored). Videos go to `videos/`. Suffixes: image, thumb, box, marquee, fanart, video (also boxback, wheel, titleshot, map, cartridge, bezel, manual). By default, existing files are kept, not overwritten. `FileData::findLocalArt` can also find media by this naming when the LocalArt setting is on.

### Changes

- **`media::store(system, name, data, video, stop)`** now takes the name base (`<ROM stem>-<suffix>`) and saves `images/<base>.<ext>` or `videos/<base>.<ext>`.
  - The extension comes from the validated format.
  - The same bytes reuse the file. Different bytes go to `<base>-2` … `<base>-99`; an existing file is never overwritten.
  - Links, reparse points and folders at a candidate name are skipped, never followed.
  - `file_base` replaces control characters and `<>:"/\|?*` with `_` (gamelist `relative()` rejects `:` and `\`), keeps names to 200 bytes, trims trailing dots and spaces, and uses `game` if the name ends up empty.
- **`MediaKind::suffix`** (`src/engine.rs`): Screenshot → image, Box2d → thumb, Box3d → box, Wheel → marquee, Fanart → fanart, Video → video. The stem is the gamelist path's file stem (for an archive, the archive name; for an M3U, the playlist name).
- **Trade-off:** identical artwork shared by several games is now stored once per game. Before, content hashing kept a single copy.
- **Tests and docs.** Updated `tests/engine.rs` (names, the `-2` alternative, one file per game) and `tests/library.rs`, and the README export section.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 54 tests (new: `media::tests::file_bases_are_portable`).

---

## 2026-12-16 · Owner (via Claude) · First live scrape

The owner ran the Windows build from `38e2041` with their own account on 10 games (5 GBA, system 12; 5 NES, system 3), with Fill gaps and filename fallback off. They shared the API log, which contains no credentials, URLs, filenames or hashes.

**Confirmed by the log:**
- The account check and all 10 `jeuInfos` hash lookups returned HTTP 200 with JSON. Every game was accepted after the hash lookup, with no filename fallback.
- All five selected media types downloaded and passed validation for every game: screenshot, 2D box and wheel as PNG, fanart as JPEG, video as MP4 (1.7–3.5 MB). So the real media URLs pass the `*.screenscraper.fr` allowlist, which the old API-host-only rule would have rejected.
- No retries, 404s or errors. The batch finished.
- `jeuInfos` takes 0.6–5.3 s to headers. Each game took about 9 s, mostly 1 s waits between media downloads.
- The reported `requeststoday` rose in steps of 10 (10 → 60 over about 60 requests). It looks batched or lagging on ScreenScraper's side. The local count (which includes media) stays more conservative than the server's.
- No `Rate limit` line was logged, so `maxrequestspermin` was missing or allowed 60 or more per minute.

**Second run (owner report):** Fill skipped all 10 games. This confirms that a rerun spends no lookup quota. It doesn't isolate the marker, because every game also passed the completeness check (name, desc, all selected media). To isolate it, enable a media type that wasn't selected (e.g. 3D box) and run Fill again: marked games must still be skipped.

**Not confirmed yet:** genre, release date and rating values in `gamelist.xml`; the marker on its own (see above) and on the device; arcade, disc, ZIP or 7z games; the title region fallback; behaviour on the handheld.

---

## 2026-12-16 · Claude · Pushed and CI green

The owner asked to push `feat/foundation`. Pushed `764288e..38e2041` (a fast-forward). On `38e2041`:
- **Rust CI** passed: fmt, Clippy and tests on windows-latest, ubuntu-latest and macos-15-intel, plus `cargo audit`. Run `49779189391`.
- **Windows alpha artifacts** passed: release build, plus a silent install and uninstall of the per-user installer. Run `49779189398`. Its artifact is the Windows build to use for testing on a real device.

---

## 2026-12-16 · Claude · Hide discs an M3U lists

Branch `feat/foundation`. Committed as "Hide discs that an M3U playlist lists". The owner asked for this follow-up to disc identification.

### Changes

- **`discs::without_playlist_discs`**, called at the end of `roms::discover`, drops any discovered disc that an M3U in the library lists. A multi-disc game is now listed and scraped once, through its playlist. This affects the library view and scraping alike.
- **`discs::listed_discs(m3u)`** reads up to 64 entries. Each entry gets only a text check (`lexical`: no `..`, absolute or drive paths, control characters) and is joined below the playlist's folder. It doesn't need to exist, and paths compare without case, so playlists made on Windows with different case or backslashes still match on a case-sensitive Linux copy.
- **`confined`** is now `lexical` plus the file-system checks (each component `safe`, a regular file at the end). Identification still uses `confined`, so nothing is hashed without the full checks.
- **README.** The multi-disc text now describes the automatic behaviour; the advice to use a hidden folder is gone.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 53 tests. New test: `discs::tests::discs_listed_by_a_playlist_are_dropped`, which covers case differences, backslashes, a subfolder, a `..` entry that must not hide anything, and a missing entry.

### Note

If a playlist's discs can't be resolved for identification (for example, a case mismatch on a case-sensitive filesystem), they are still hidden, and the M3U itself fails with "Disc descriptor names a missing or unsafe file". The original card's FAT or exFAT filesystem ignores case, so this only affects copies on Linux filesystems.

---

## 2026-12-16 · Claude · Disc identification

Branch `feat/foundation`. Committed as "Identify disc images by data-track hash or name". The owner asked to start on disc systems (psx, segacd, megacd, pcenginecd).

### Changes

- **`src/discs.rs` (new).** `plan(rom, stop)` returns a `Plan` with a `name` (sent as `romnom`) and an optional `hash`.
  - CUE: hash the first data track, i.e. the file of the first non-`AUDIO` `TRACK` after `FILE … BINARY`.
  - ISO: hash the image itself.
  - M3U: use disc 1's plan for the hash, but the playlist's own filename for the name. Nested playlists are refused.
  - CHD, PBP, CCD: name only.
  - Hashes cover up to 1 GiB; above that the plan falls back to the name.
- **Safety.** CUE and M3U are read up to 64 KiB. `confined()` accepts CUE names only as plain filenames in the same folder; M3U entries may use subfolders. It rejects `..`, absolute paths, drive letters, backslashes, control characters, links and reparse points, checking every component with `roms::safe`.
- **Engine.** `Batch::identify_disc` looks up the hash first; on `NotFound`, or when there's no hash, it looks up the name. Name lookups happen even with **Try filename if hashes miss** off (otherwise CHDs could never be scraped), and they're reported as filename matches with "Verify the title". The duplicate check uses the track hash.
- **UI.** Disc rows are no longer labelled "Disc · skipped".
- **Docs.** README (disc table, disc rules), `docs/architecture.md` (descriptor bounds replace "never follow descriptor paths") and `docs/security.md` (descriptor trust rules).

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 52 tests. New tests:
- `discs::tests::{cue_hashes_first_data_track_not_audio, m3u_uses_playlist_name_and_disc_one, chd_is_identified_by_name, descriptors_cannot_escape_their_folder, linked_tracks_are_refused}`
- `tests/engine.rs::discs_use_track_hash_then_name`, which covers a hash hit, a hash miss falling back to the name, CHD by name, an M3U with a hidden disc folder, and BIN tracks not being listed.

---

## 2026-12-16 · Claude · Scrape marker, genre/date/rating, more systems, arcade

Branch `feat/foundation`. Committed as "Add scrape marker, genre/date/rating, KNULLI system profile and arcade lookup". The owner chose the ES-style marker and all three scope items. They also said the tool should later support firmware other than KNULLI, with KNULLI as the priority.

### Sources

From KNULLI's EmulationStation (`es-app/src/scrapers/ScreenScraper.cpp`, `MetaData.cpp`), Batocera's `es-core/src/utils/TimeUtil.*`, and KNULLI's `es_systems.yml`:
- The marker is `<scrap name="ScreenScraper" date="…"/>`; the date format is `%Y%m%dT%H%M%S` in local time.
- Rating is `note / 20`. Release dates are `YYYY-MM-DD` or `YYYY`; a missing day or month becomes 01.
- Genre is the primary genre in the preferred language, then English, plus a sub-genre.
- Folder names and extensions follow `es_systems.yml`; system IDs follow the scraper's platform map.

### Changes

- **System profile** (`src/systems.rs`, new). The `KNULLI` table gives each folder its ScreenScraper ID, identification type (`Cartridge`, `Arcade` or `Disc`) and raw extensions. `roms.rs` (discovery and `inspect`), `screenscraper::system_id` and the UI's disc label all read it. The old per-module system lists are gone.
  - Added cartridge systems: fds, virtualboy, pokemini, sg1000, sega32x, pcengine, supergrafx, ngp, ngpc, wswan, wswanc, atari5200, atari7800, lynx, colecovision, msx1, msx2. nes, snes and megadrive gained KNULLI's extra extensions.
  - **Behaviour change:** `.fds` files moved from `nes` to the `fds` folder (ScreenScraper 106).
  - Disc, listed only: psx, segacd, megacd, pcenginecd.
- **Arcade** (mame, fbneo, arcade → 75; neogeo → 142). The engine skips hashing and does a single lookup by set filename with no hash (`Batch::prepare`). Cartridge identification moved into `Batch::identify` unchanged. `roms::inspect` returns only the container fingerprint for arcade archives. Status notes say "· arcade set".
- **Metadata** (`src/metadata.rs`, `src/export.rs`). `GameMetadata` gained `genre`, `release_date` and `rating`, exported as `genre`, `releasedate` and `rating`.
  - Genre: the primary genre (`principale` 1, otherwise the first), refined by a sub-genre that starts with `"<primary> / "`.
  - Date: the user's regions, then `wor, us, eu, jp, ss`, then any region; anything invalid or before 1950 is dropped.
  - Rating: `n/20`, printed like `0.8`; values over 20 are dropped.
- **Scrape marker.**
  - `GameEntry.scraped` is rendered as `<scrap name="ScreenScraper" date="…" />` (`export::es_timestamp`, UTC, validated).
  - `gamelist::index_in` indexes markers as `scrap:<name>` → date.
  - `merge_with` matches a marker by its `name` attribute and always refreshes it in place. Markers from other scrapers are untouched.
  - Fill treats a ScreenScraper marker as done. Media-only runs neither write nor honour it.
- **Docs.** README (folder table, Fill and marker, exported fields) and `docs/architecture.md` (profiles, arcade).

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 46 tests. New tests:
- `systems::tests::{folders_are_unique_and_lowercase, identities}`
- `metadata::tests::genre_date_and_rating_use_emulationstation_formats`
- `export::tests::timestamps_match_emulationstation`
- `tests/engine.rs::marker_metadata_arcade_and_new_systems`, which covers marker write, Fill skip, Replace refresh, media-only, the other scraper's marker, arcade set lookup and wswanc discovery.

---

## 2026-12-16 · Claude · Request pacing, unrecognised-ROM limit, duplicate guard

Branch `feat/foundation`. Committed as "Respect ScreenScraper per-minute and unrecognised-ROM limits; avoid duplicate entries". This closes the earlier open items "Quota fields" and "Unresolved existing entries can still be duplicated".

### Changes

- **Per-minute limit.** `Client::update_quota` reads `ssuser.maxrequestspermin`; the spacing between requests becomes `ceil(60000 / n)` ms, never under 1000 ms. The API log records a change (`Rate limit · N requests per minute · M ms between requests`). Files: `src/screenscraper.rs`, `src/api_log.rs` (`pace`).
- **Unrecognised-ROM limit.** It tracks `maxrequestskoperday - requestskotoday` and subtracts 1 locally for every lookup that ends in `NotFound`, because a 404 carries no counters. At zero, `find()` refuses with `RateLimited`, which blocks the batch, and logs "Daily limit for unrecognised ROMs reached." File: `src/screenscraper.rs` (`find`).
- **`maxthreads`.** Not enforced, and doesn't need to be: requests are strictly sequential.
- **Duplicate guard.** New `gamelist::unresolved(xml, folder)` returns the raw paths of entries that can't be resolved. `gamelist::shadows(path, key)` checks whether such a path ends with the ROM's relative path. The engine skips an unlisted ROM that is shadowed this way ("Skipped · listed in gamelist.xml under a path Retroloom can't match") instead of appending a second `<game>`. The match is deliberately cautious: a false match only skips a game. Files: `src/gamelist.rs`, `src/engine.rs` (`run`).
- **Docs.** `docs/security.md` now describes the pacing and limits.

### Verification

`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` pass on Linux: 41 tests. New tests:
- `screenscraper::quota_tests::per_minute_and_unrecognised_limits_are_respected`
- `tests/merge.rs::unmatched_paths_shadow_the_same_rom`
- `tests/engine.rs::rom_listed_under_unmatched_path_is_not_duplicated`

---

## 2026-12-16 · Claude · Review and fixes

Agent: Claude. Branch `feat/foundation`, based on `764288e`. Committed as "Fix media hosts, title fallback, gamelist tolerance and Fill criteria".

### How it was checked

- Read every module under `src/`, the tests, the docs and the CI workflows.
- Compared the media and title handling with KNULLI's own client: [ScreenScraper.cpp](https://github.com/knulli-cfw/batocera-emulationstation/blob/knulli/es-app/src/scrapers/ScreenScraper.cpp). No live ScreenScraper account was used.
- After the fixes, these pass on Linux with stable Rust: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` (38 tests: 34 existing, 4 new).

### Findings and fixes

| # | Severity | Finding | Fix | Files |
|---|---|---|---|---|
| 1 | High | The media allowlist accepted only `api.screenscraper.fr`. KNULLI downloads media from `www.screenscraper.fr`, and responses can use a `#screenscraperserveur#` placeholder, so real downloads were probably all rejected. Preview skips media, which hid the problem. | Accept HTTPS on port 443 from `screenscraper.fr` and its subdomains. Expand a leading placeholder to `https://www.screenscraper.fr/`. Still reject userinfo, other ports, other hosts and redirects. Log a static message when a URL is rejected. | `src/media.rs` (`trusted_host`, `approved_url`) |
| 2 | High | One failed media download failed the whole game, so its metadata was discarded. | A media error now skips only that media type and is noted in the game's status (`· image unavailable (…)` / `· image not saved (…)`). `RateLimited`, `Authentication` and `MissingCredentials` still fail the game and block the batch. Cancellation still propagates. | `src/engine.rs` (`Batch::prepare` media loop) |
| 3 | High | Games whose only title is region `ss` failed with "No game title for the preferred or fallback regions". This may be the open "reported lookup failure" in `docs/checklist.md`. | Title order is now the user's regions, then `wor, us, eu, jp, ss`, then any region. Empty region codes (`eu,,us`) are ignored. | `src/metadata.rs` (`normalize`, `any`), `src/engine.rs` (region list) |
| 4 | Medium | One unusual `<game>` in an existing gamelist (an absolute path, a `:`, a duplicate, two `<path>` elements) made `index()` fail, and the whole library would not open. | `games()` no longer errors. Absolute paths through `/roms/<folder>/` (Skyscraper, Batocera `/userdata/roms/...`) resolve to the same key. Entries that can't be resolved are left untouched. With a duplicate path, only the first entry is managed. New `gamelist::index_in(xml, folder)`; `index(xml)` keeps its old signature. `merge_with` takes the folder name. | `src/gamelist.rs`, `src/engine.rs`, `src/main.rs` (`library`) |
| 5 | Medium | The staged new XML and real backups were both named `gamelist-*.bak`. After a crash, a leftover staging file looked like a backup. | Staging files are now `.gamelist-staging-*.tmp`. Backups stay `gamelist-*.bak`. | `src/gamelist.rs` (`stage`, `commit`) |
| 6 | Low | "Save to keyring" cleared the form before saving. A failed save lost all four typed values. | The worker saves a clone and sends `Message::AccountSaved`; the form clears only on success. `Credentials` now derives `Clone`. | `src/main.rs`, `src/screenscraper.rs` |
| 7 | Low | "Fill gaps" needed name, desc, developer, publisher and players before skipping a game. Games lacking any of these on ScreenScraper used quota again on every run. | Fill now needs only `name` and `desc` (plus the selected media). | `src/engine.rs` (`run`) |
| 8 | Nit | Each media download built a new HTTP client: no connection reuse, no connect timeout. | Media reuses the provider client (`Client.http` is now `pub(crate)`): redirects off, 8 s connect timeout, 120 s per media request. `media::fetch()` builds an equivalent client for the public one-off API. | `src/media.rs`, `src/engine.rs`, `src/screenscraper.rs` |

### New tests

- `media::tests::rejects_untrusted_origins`: subdomains, the placeholder, look-alike hosts, a non-443 port and userinfo.
- `metadata::tests::title_falls_back_to_screenscraper_then_any_region`.
- `tests/engine.rs::failed_media_keeps_metadata_but_quota_still_stops`.
- `tests/merge.rs::absolute_unusual_and_duplicate_paths_do_not_block_the_system`.
- `tests/merge.rs::staged_files_are_not_named_like_backups`.

### Docs updated

- `README.md`: Fill criteria, non-fatal media, path matching and staging file names.
- `docs/security.md`: the new media host policy and staging files.

### Left open

Six items at the time. Items 3 (duplicate entries) and 4 (quota fields) were closed by the next entry; the rest are under **Open items** above.

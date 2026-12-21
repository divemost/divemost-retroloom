# retroloom-cli-0.2.0 — CLI subcommands in the `retroloom` binary (plan)

## Owner's decisions (2026-12-21)

The owner approved this plan with these choices. Where the plan below says "recommendation" or "if accepted", follow this list.

- **D1 PATH:** the installer offers "Add Retroloom to PATH", ticked by default, in HKCU only, removed on uninstall.
- **D2 Credentials:** keyring only. No environment variable, stdin option or `account save` in 0.2.0.
- **D3 Online lock in the app:** yes. The app's scrape takes the shared online lock and ends with "Stopped · Another Retroloom scrape is running." when it's busy.
- **D4 `--match` / `--member`:** yes, in 0.2.0.
- **D5 ASCII-escaped JSON:** yes.
- **D6 Linux uninstall:** fixed separately before 0.2.0 (not part of the CLI tasks).

Role: DVM Software Architect · Lead: DVM Orchestrator · Planning only, nothing edited.

## Context

Retroloom 0.1.0 is GUI-only (`src/main.rs`, eframe 0.38). The owner wants scripts and agents to call the same engine from a terminal in 0.2.0: `retroloom <subcommand>` inside the existing binary. On Windows a console-subsystem `retroloom.com` shim sits next to the GUI-subsystem `retroloom.exe`. Fixed: no arguments or one folder path opens the window exactly as now, and `--warm-up` is unchanged. The owner's global CLI rules apply: clap, `--help`/`--version`, `--json`, documented exit codes, no prompts, an explicit write flag, `--dry-run`, Ctrl+C, no credentials in argv, output or logs, the same validation as the GUI, and integration tests.

What the code gives us already:
- `retroloom` lib (`src/lib.rs`) has no eframe/egui use. The engine (`engine::run`, `Options`, `Control`, `Event`, `Summary`), provider trait (`engine::Provider`), `screenscraper::{Client, Credentials}` (keyring entry `org.retroloom.desktop/screenscraper`), `gamelist::commit` (per-system `.retroloom.lock`, stale check "Gamelist changed. Scan again.", backups), `roms::discover`, `systems::KNULLI` are all reusable.
- `Options.preview = true` already means "look up, do not download media, do not write" and emits `Event::Preview(dir, xml)`. That is `--dry-run`.
- GUI-only bits the CLI needs are in `src/main.rs`: `library()` (≈249), `LANGUAGES` (88), `backup_folder`/`log_folder`/`start_log_file` (617–656), `Preferences` (48) persisted by eframe as RON in `eframe::storage_dir("Retroloom")/app.ron` (key `"preferences"`; eframe's `FileStorage` is not public).
- The engine's skip decision (`engine::skip`, engine.rs:779) and its reason strings (engine.rs:880–889) are private.
- Quota numbers are private atomics in `Client` (`update_quota`, screenscraper.rs:174).

## 1. Dispatch, locking, module layout

**Dispatch** (`src/dispatch.rs`, dependency-free, `pub mod dispatch` in lib and `#[path]`-included by the shim):
```
pub const SUBCOMMANDS: &[&str] = &["systems", "scan", "account", "scrape", "help"];
pub enum Mode { Gui, WarmUp, Cli }
pub fn mode(first: Option<&OsStr>) -> Mode
```
- `None` → Gui. `--warm-up` → WarmUp, keeping today's `warm_up()` and its test.
- First arg exactly a subcommand name or starting with `-` (`--help`, `-h`, `--version`, `-V`, `--json`) → Cli.
- Anything else → Gui with that folder. Extra args are ignored as today.
- Exact, case-sensitive match and no file-system heuristics, so scripts see the same thing every time.
- A folder literally named `scan` (or `-x`) has to be typed as `./scan` or as an absolute path. Explorer drag-and-drop and shortcuts always pass absolute paths, so only typed relative names are affected. The README will say so.
- A unit test asserts that `SUBCOMMANDS` equals clap's subcommand names plus `help`.

**main()** order: `dispatch::mode` → WarmUp returns `Ok(())` (unchanged) → Cli: `#[cfg(windows)] console::attach()`, then `std::process::exit(retroloom::cli::run(args, &env))` → Gui: the existing path, untouched. The CLI branch runs before `instance::acquire()` and before eframe or rfd start, so the CLI never opens a window or a dialog box.

**Single-instance lock: the CLI does not take it.**
- `instance.lock` exists to bring the GUI forward instead of starting a second window. It silently exits a second launch (main.rs:1520), which would make every CLI call do nothing while the window is open.
- Instead, all online work takes a new shared **online lock**, `storage_dir/online.lock` (non-blocking `try_lock`). It is held by CLI `account`/`scrape` and by the GUI scrape worker (`Desktop::scrape`).
- Why: ScreenScraper pacing (`Client::reserve`, 1 req/s or slower; `maxthreads`) is per process. Two paced clients at once would double the rate and get the batch "Stopped by provider".
- A busy lock means CLI exit 8. The GUI job ends "Stopped · Another Retroloom scrape is running." (owner decision D3).
- Offline commands (`systems`, `scan`) take no lock.
- Generalise `instance::lock(dir)` into lib `storage::try_lock(dir, name) -> io::Result<Option<File>>` and keep `instance::acquire` as a caller.

**Module layout** (CLI in the lib, so integration tests can drive it with a mock provider; nothing GUI-related):
```
src/dispatch.rs            mode(), SUBCOMMANDS (std only; shared with the shim)
src/library.rs             moved from main.rs library(): root (+roms/), aliases, discover, per-system index → Vec<LibraryGame{rom, dir, key, meta}>
src/cli/mod.rs             pub fn run(args, &Env) -> i32; Env { settings_dir: Option<PathBuf>, credentials: fn() -> Result<Credentials, ApiError>, stdout, stderr, interactive: bool }
src/cli/args.rs            clap derive (Cli, Command, ScrapeArgs, SettingsArgs)
src/cli/settings.rs        read app.ron (read-only) → SavedSettings{options, aliases, log_dir, keep_logs}; defaults; flag overrides
src/cli/output.rs          serde output structs (schema 1), human renderer, error envelope, exit-code enum
src/cli/{systems,scan,account,scrape}.rs
src/cli/signal.rs          Ctrl+C → Control.stop (tokio "signal")
src/console.rs  (bin, cfg(windows))  AttachConsole / std-handle fix-up
src/bin/retroloom-shim.rs  Windows shim (std only; non-Windows stub main)
```
- The binary supplies `Env`: `settings_dir = eframe::storage_dir("Retroloom")`, `credentials = Credentials::load`.
- Tests supply a temp dir and a fake loader, so the lib never sees eframe and tests never touch the real keyring or settings.
- `Cargo.toml`: add `default-run = "retroloom"` so `cargo run` keeps working with two bins.

**Lib refactors (no behaviour change, existing 111 tests must still pass):**
- `engine::plan(settings, dir, existing, unresolved, key) -> Plan { LookUp, Skip(&'static str), Shadowed }`. It wraps the private `skip` and moves the reason strings from `run` into it; `run` uses it, so the CLI's `scan` and the engine can't drift apart.
- `screenscraper::Client::account(&Credentials) -> Result<AccountInfo, ApiError>` (typed `Option<u64>` fields only: requests today/per day, unrecognised today/per day, per minute). `authenticate` stays a wrapper.
- `metadata::LANGUAGES` moves from main.rs. `storage::backup_folder(&Options)` and `storage::log_folder(&Path)` move from the `Desktop` methods. GUI call sites change to the moved items; the GUI looks and behaves the same.
- `library::read` replaces the body of main.rs `library()`. The GUI's `Row` building stays in main.rs.

## 2. Windows console handling and the shim

**Inside `retroloom.exe` (CLI branch only), `src/console.rs`:**
1. Save `GetStdHandle` for in, out and err. A handle counts as valid if it is non-null, not `INVALID_HANDLE_VALUE`, and `GetFileType != FILE_TYPE_UNKNOWN`.
2. `AttachConsole(ATTACH_PARENT_PROCESS)` (ignore failure: no parent console, e.g. an agent with pipes). Attaching is what lets console Ctrl+C reach the GUI-subsystem process.
3. For each handle: if it was valid, `SetStdHandle(original)`, so redirected pipes and files win. Otherwise, if attached, open `CONOUT$`/`CONIN$` (`CreateFileW`) and `SetStdHandle`. Rust's std looks up the handle on each write, so `stdout()` works afterwards.
- Uses the existing `windows-sys 0.61` with extra features `Win32_System_Console` and `Win32_Storage_FileSystem`. No new crate.
- The GUI path never calls this.

**Shim `retroloom.com`: a bin target in the same package (`[[bin]] name = "retroloom-shim"`, path `src/bin/retroloom-shim.rs`), std only, installed as `retroloom.com` via Inno `DestName`.**
- A PE file with a `.com` name loads normally (devenv.com does the same).
- The same package means one `cargo build --release --locked` builds both, with no workspace or lockfile restructuring, and `build.rs`'s winresource icon and version info are linked into all bins.
- Expected size about 150–300 KB.
- A workspace member was rejected: the gain is small and it changes `cargo test`/CI semantics.

Shim behaviour:
- Target = `current_exe()?.with_file_name("retroloom.exe")`. Never searches PATH or the cwd (no hijack). Missing → stderr "retroloom.exe not found next to retroloom.com" and exit 70.
- `dispatch::mode(first)`:
  - Gui → `Command::new(target).args(rest).stdin/out/err(Stdio::null()).spawn()` and exit 0 at once. Typing `retroloom` or `retroloom D:\card` opens the window and gives the prompt back, as `retroloom.exe` does today.
  - Cli/WarmUp → `Command::new(target).args(args_os().skip(1)).status()`. std inherits all three handles (`STARTF_USESTDHANDLES`, inheritable dupes). The shim exits with `status.code().unwrap_or(70)`.
- Arguments go through `args_os` and Rust's Windows quoting, which round-trips spaces, quotes and Unicode. A test covers this.
- Ctrl+C: the shim calls `SetConsoleCtrlHandler(None, TRUE)` (raw `extern "system"` from kernel32, still std only) to ignore Ctrl+C and Ctrl+Break. The child, attached to the same console, gets the event, cancels gracefully and exits 130, which the shim passes on. A second Ctrl+C makes the child exit 130 immediately.
- Non-Windows: `fn main() { eprintln!("retroloom-shim is only used on Windows"); exit(70) }`, so `cargo test --all-targets` builds everywhere.

**Installer (`packaging/retroloom.iss`):**
- `[Files]`: `Source: "..\target\release\retroloom-shim.exe"; DestDir: "{app}"; DestName: "retroloom.com"; Flags: ignoreversion`.
- `[Run]`: keep the `retroloom.exe --warm-up` line and add `{app}\retroloom.com --warm-up` (runhidden, waituntilterminated) so Defender's first-run check of the new unsigned shim also happens during setup. The shim runs the exe's warm-up, which exits at once.
- `[Icons]`: unchanged (still `retroloom.exe`). Inno uninstalls the file automatically.
- **PATH** (D1): an optional `[Tasks] addtopath` ("Add Retroloom to PATH for the command line"), plus `ChangesEnvironment=yes`.
  - It changes only `HKCU\Environment\Path`, so no admin is needed and `PrivilegesRequired=lowest` holds.
  - `[Code]`: in `CurStepChanged(ssPostInstall)`, append `{app}` if the task is selected and the exact entry is absent, written with `RegWriteExpandStringValue` and never `setx`.
  - In `CurUninstallStepChanged(usPostUninstall)`, remove that exact entry and leave the others alone.
  - `UsePreviousTasks` keeps the choice on upgrade. Silent installs can pass `/MERGETASKS=addtopath`.
- Without PATH, users type `"%LOCALAPPDATA%\Programs\Retroloom\retroloom"`.

**When to use which:** humans in cmd or PowerShell use `retroloom` (PATHEXT resolves `.COM` before `.EXE`). Agents and scripts can call either. `retroloom.exe` with redirected pipes needs no console at all (no console window flash). Ctrl+C then doesn't apply, so the caller terminates the process.

## 3. Commands

Global flags: `--json`, `--defaults` (ignore saved Settings and use built-in defaults), `-v/--verbose` (print the sanitized API log to stderr at the end), `--help`, `--version` (`retroloom 0.2.0`). clap is built without the color feature, so the output is plain text.

**Output rules:**
- Results go to stdout (human text, or exactly one JSON document with `--json`). Diagnostics go to stderr.
- Progress lines go to stderr only when stderr is a terminal (`IsTerminal`) and not with `--json`.
- In `--json` mode, errors are also a JSON envelope on stdout (and one plain line on stderr). Usage errors are covered by scanning the raw args for `--json` before clap parses.
- A broken pipe ends quietly. Use `writeln!` everywhere, never `println!`.
- JSON is UTF-8. The README notes `[Console]::OutputEncoding` for PowerShell 5.1 (see Risks).

Envelope: `{"schema":1,"command":"scan","ok":true, …payload}`, or `{"schema":1,"command":"scrape","ok":false,"error":{"code":"no_account","exit":4,"message":"…"}}`.

**Settings resolution** (scan and scrape): built-in `Options::default()` ← saved `preferences.options` and `aliases` from `app.ron` (unless `--defaults`) ← flags.
- The CLI never writes `app.ron`, so it can't race the GUI's autosave.
- `app.ron` missing → defaults. Present but unreadable → exit 9 ("use --defaults").
- Backup folder and keep count, and log folder and keep count, come from the saved settings via the moved `storage::backup_folder`/`log_folder` helpers (Documents/Retroloom/Backup and Logs by default).

**Shared selection and setting flags (scan, scrape):**
- `--system <folder>` (repeatable), `--game <card-relative path>` (repeatable; must match a discovered ROM, else exit 2), `--alias folder=system` (repeatable; replaces the saved aliases).
- `--policy fill|skip|replace`, `--media <list>|none`, `--media-only`, `--refresh-metadata` (= `Options::metadata_refresh()`, as the confirm dialog's second choice), `--filename-fallback`/`--no-filename-fallback`, `--language <code>` (must be in `metadata::LANGUAGES`), `--regions eu,wor,us,jp`, `--width <px>`.
- Media names follow the GUI labels: `box2d` (alias `cover`), `box3d`, `screenshot`, `logo` (alias `wheel`), `fanart`, `video`.

**`retroloom systems`** — offline.
- JSON: `{"profile":"knulli","systems":[{"folder":"gba","screenscraper_id":12,"identity":"cartridge|arcade|disc","extensions":["gba","zip","7z","gz"]}]}`, with extensions from `System::accepts` (`ARCHIVES` for cartridges).
- Human output: aligned columns. Exit 0.

**`retroloom scan <card>`** — offline. It answers "what would `scrape` do with these settings".
- Uses `library::read` (the same root/`roms` handling and per-system index as the GUI) and `engine::plan` per game.
- `--pending` lists only games to look up or shadowed.
- JSON: `{"card":"<abs>","settings":{"source":"saved|defaults","policy":"fill","media":[…],"media_only":false,"refresh_metadata":false},"systems":[{"folder","screenscraper_id","games","to_look_up","complete","shadowed"}],"games":[{"system","path":"gba/sets/a.gba","listed":bool,"title":str|null,"scrape_marker":bool,"metadata":{"name":bool,"desc":bool},"media":{"box2d":"present|missing|broken",…all six},"action":"look_up|skip|shadowed","reason":str|null}]}`.
- "broken" uses `engine::missing_file`, "present" uses `engine::contained`.
- Human output: a per-system summary plus the games to look up. Exit 0. Card problems (not found, unsafe, unreadable `gamelist.xml`) → 3, as the GUI fails the whole library load.

**`retroloom account`** — online, 1 request (`ssuserInfos`), under the online lock.
- `Credentials::load` → `Client::account`.
- JSON: `{"account":"verified","developer":"built_in|saved","quota":{"requests_today","requests_per_day","unrecognised_today","unrecognised_per_day","requests_per_minute"}}`. Absent values are `null` (Open item 1: some fields are unconfirmed).
- No username. It is part of the credentials.
- Exit 0, 4, 5, 6, 7 or 8.

**`retroloom scrape <card> (--dry-run | --yes)`**
- Exactly one of the two is required (a clap `ArgGroup`, required). Without either → exit 2: "Add --dry-run to preview or --yes to write", before any network, keyring or file access. Both → exit 2.
- Flow:
  1. Settings.
  2. `library::read`, then filters.
  3. If no game plans `LookUp`, exit 0 with a zero summary (no lock, no keyring, no quota).
  4. Online lock.
  5. `Credentials::load`.
  6. `Client::with_log(log)` with the session log file.
  7. `authenticate`, interruptible.
  8. `engine::run(&root, &roms, &ScreenScraper(..), &opt, &ctl, collect)`, with `opt.preview = dry_run` and `opt.backup_dir = backup_folder`. This is the same call the GUI makes (main.rs:508).
- `--member PATH=MEMBER` / `--match PATH=LABEL` (repeatable) fill `Options.choices`/`matches`. LABEL is exactly as reported in a previous run's `choices`, which lets an agent settle ambiguous games without the GUI.
- `--show-xml` (dry-run only) includes each proposed `gamelist.xml` (from `Event::Preview`).
- JSON: `{"card","mode":"dry_run|write","settings":{…},"summary":{"prepared","skipped","failed","needs_choice","media_issues","systems_written","cancelled","blocked"},"systems":[{"folder","written":bool,"backup":path|null,"proposed_gamelist":str?}],"games":[{"path","status":"saved|prepared|skipped|shadowed|needs_member|needs_match|failed","note":str|null,"error":str|null,"choices":[str]|null,"media_issue":bool}]}`.
- `note` is the engine's final `Progress` text (title, "+ image" in a preview, "filename match"). `error` is the `Event::Failed` text (`ApiError` `Display` / io message). Neither carries URLs or secrets.
- Human output: one line per game plus a summary like the GUI status bar ("Preview only · 3 prepared · 0 skipped · 0 failed · 0 systems written"), with backup paths.
- Exit: 0 when done with no failures and no pending choices; 1 when ≥1 failed or needs a choice; 3, 4, 5, 6, 7, 8 or 130 as below.

**Exit codes** (in `--help` `after_long_help`, the README and `cli::output::Exit`):
- 0 OK
- 1 finished with problems
- 2 usage
- 3 card or write error (incl. "Gamelist changed. Scan again.")
- 4 no usable saved account (none saved, keyring locked or unavailable)
- 5 account rejected
- 6 quota or rate limit stopped the run
- 7 network or provider error
- 8 busy (online lock held)
- 9 saved settings unreadable
- 70 internal (incl. shim can't start retroloom.exe)
- 130 cancelled

## 4. Credentials

- Only `Credentials::load()` (the keyring entry the GUI saves). The built-in developer ID is applied inside `Credentials::developer()` as now.
- None saved or keyring error → exit 4 with `ApiError::MissingCredentials`/`Vault` text pointing to Settings → Account.
- No `--password`/`--user` flags, so they never reach argv.
- **No env var and no stdin option in 0.2.0** (D2). Env vars leak to child processes and shell history, and the GUI never accepted them; the keyring gives "same data protection as the GUI".
- Headless Linux without a Secret Service then can't use online commands. That is documented and could come back later as `account save --stdin` (writes to the keyring only).
- `Credentials` is never serialized into output. Tests assert that no output contains the mock credential strings, `http`, `sspassword` or `devpassword`.

## 5. Safety

- **Writes:** only with `--yes`. A missing flag fails before any work. `--dry-run` writes nothing: no media, no gamelist, no settings, no logs beyond the session log. `scan` and `systems` write nothing at all.
- **Backups and atomicity:** unchanged `gamelist::commit` (staged temp file, `.retroloom.lock`, stale check, backup into `backup_folder/<folder_label>/gamelist-<stamp>.xml`, keep N). Media goes through `media::store` (validated, collision-safe).
- **Quota and rate:** the same `Client` (sequential, `reserve()` pacing, daily and unrecognised-ROM hard stops, retry policy). `engine::run` stops on `RateLimited`/`Authentication`/`MissingCredentials` (`summary.blocked` → exit 6 or 5). The online lock rules out a parallel client.
- **Cancellation:** `cli/signal.rs` spawns `tokio::signal::ctrl_c()` (enable tokio feature `signal`; `signal-hook-registry 1.4.9` is already in Cargo.lock).
  - The first Ctrl+C sets `Control.stop` and prints "Stopping…" to stderr. The engine stops cooperatively, and no system that was interrupted is written.
  - The command then prints the partial summary with `cancelled: true` and exits 130. A second Ctrl+C exits 130 at once.
  - Media downloaded for an unwritten system can be left unreferenced, the same as a GUI cancel. That is documented.
  - The runtime is current-thread like the GUI's.
- **Path safety:** the card goes through `roms::discover` (`safe` root, no links or reparse points) and `engine::location` in `run`. `--game`, `--member` and `--match` keys are only compared with discovered relative keys and are never joined into paths to open. No flag sets a write location (no `--backup-dir` in 0.2.0).
- **Privacy:** JSON and human output may contain local paths, gamelist titles and provider titles (the user's own data). They never contain credentials, usernames, media URLs or query strings, because the engine preview only notes tags and the CLI never touches `select_width` URLs. The `-v` log goes through `ApiLog`'s sanitized entries only.

## 6. Running GUI, logs

- **Same card:** safe by construction. `gamelist::commit` takes the per-system lock, and the stale check rejects a write based on an outdated read ("Gamelist changed. Scan again." → CLI exit 3 / GUI status). The GUI shows the old state until it rescans. That is documented, with no auto-refresh in 0.2.0.
- **Preferences:** the CLI only reads them, so there is no conflict. A half-written `app.ron` → exit 9, and a retry works.
- **API log:** online commands write a session log in the same log folder as `cli-<stamp>.log` (`File::create_new`, `_2` suffix on collision) and prune `cli-*.log` to `keep_logs`.
  - A different prefix means the GUI's `prune("retroloom-", …)` never deletes CLI logs, and agent loops can't rotate the GUI's logs away.
  - Offline commands write no log. Content rules are those of `ApiLog` (static labels, typed metrics).

## 7. macOS and Linux

- **Linux:** already exposed. `install.sh` links `~/.local/bin/retroloom`, so `retroloom scan …` works with no installer change. The README gets a CLI section. `unix.yml` adds `"$HOME/.local/bin/retroloom" --version` and `systems --json` (no display needed) after install.
- **macOS:** no installer change in 0.2.0.
  - The README documents `/Applications/Retroloom.app/Contents/MacOS/retroloom <command>` and an optional `ln -s … ~/bin/retroloom` or `/usr/local/bin`.
  - The CLI path starts no eframe, so no Dock icon appears.
  - Risk: the first keyring read from a terminal may show the macOS Keychain "allow" dialog (an OS prompt, ad-hoc signature).
  - `unix.yml` macOS job adds `dist/Retroloom.app/Contents/MacOS/retroloom --version` and `systems --json`.
- **Found while reading (pre-existing, outside this scope):** on Linux, eframe's settings dir is `$XDG_DATA_HOME/retroloom`, the same folder `install.sh` installs into (`app=$data/retroloom`). `install.sh --uninstall` (`rm -rf "$app"`) therefore deletes `app.ron`, contradicting its own header ("settings … stay"). Recommend a separate small fix, e.g. remove only the files it installed.

## 8. Tests

All run with `cargo test --locked --all-targets` in `ci.yml` on windows-latest, ubuntu-latest and macos-15-intel unless marked otherwise. None use the network or the real keyring.

- `tests/cli.rs` (lib API, mock provider, fake credential loader, temp settings dir):
  - Usage: `scrape` with neither or both flags → 2, with no provider or loader call (counting mock).
  - Unknown `--game` → 2. Bad `--language` → 2.
  - `systems` JSON matches `KNULLI.len()` and accepts.
  - `scan` on a temp card (gba ROMs plus a `gamelist.xml` with a marker, missing media, a broken reference and an unresolved/shadowed path): actions and reasons equal `engine::plan`, and the media states are right.
  - `scrape --dry-run`: prepared counts, no `images/` or `gamelist.xml` written, `--show-xml` content.
  - `scrape --yes`: gamelist written, backup in the temp backup dir, reported path. A rerun skips everything (Fill).
  - Ambiguous match → exit 1 with `choices`; a rerun with `--match` → saved.
  - Mock `RateLimited` → 6. Loader `MissingCredentials`/`Vault` → 4.
  - Cancellation: the mock sets `stop` mid-run → 130, `cancelled: true`, no system written.
  - Online lock held by the test → 8.
  - Settings: missing → defaults, corrupt → 9, `--defaults` bypasses.
  - Privacy assertion on every captured stdout and stderr.
- `tests/cli_bin.rs` (spawn `CARGO_BIN_EXE_retroloom`, always `--defaults`):
  - `--version`, `--help`, `systems --json` (parse with serde_json).
  - `scan <tmp> --json`.
  - `scrape <tmp>` without a flag → 2.
  - Nonexistent card → 3.
  - Usage error with `--json` → JSON envelope.
  - The existing `tests/warm_up.rs` stays.
  - It never reaches the keyring: every case either fails before credentials or has nothing to look up.
- `src/dispatch.rs` unit tests: the mode table (`[]`, `--warm-up`, `/userdata/roms`, `C:\roms`, `./scan`, `scan`, `-h`, `--json`, `scan x`, a non-UTF-8 OsStr on unix). Plus `SUBCOMMANDS` ⇔ clap.
- `src/main.rs` unit test (drift guard): serialize a non-default `Preferences` to RON the way eframe does (map `{"preferences": ron_string}`), then read it with `cli::settings` → same `options`, `aliases`, `log_dir`, `keep_logs`. This proves unknown GUI fields (theme, sort, …) are ignored.
- `src/screenscraper.rs` unit test: `AccountInfo` from `ssuser` with string and numeric values, plus missing fields → `None`.
- `tests/shim.rs` (`#![cfg(windows)]`, runs in ci.yml's windows job; `CARGO_BIN_EXE_retroloom-shim` sits next to `retroloom.exe` in target/debug):
  - Forwards stdout and stderr and exit codes (`--version` 0, `scrape x` 2, missing card 3).
  - Args with spaces, quotes and non-ASCII, checked via `scan "<tmp>\My Card" --json`.
  - The shim copied alone into a temp dir → 70 with a message.
- `windows.yml` (after the installer build):
  - Assert `{app}\retroloom.com` exists and its hash equals `target\release\retroloom-shim.exe`.
  - `& "$dir\retroloom.com" --version` matches the Cargo version. `systems --json | ConvertFrom-Json` works. `$LASTEXITCODE` is 2 for `scrape $env:TEMP`.
  - `Start-Process retroloom.exe -ArgumentList 'systems','--json' -RedirectStandardOutput` → valid JSON and exit 0 (the pipe path without the shim).
  - Install with `/MERGETASKS=addtopath` → HKCU Path contains `{app}`. After uninstall, `retroloom.com` is gone and the Path entry is removed, with the other entries intact.
- **Manual checks (Windows, not automatable in CI):**
  - Ctrl+C during `retroloom scrape --dry-run` in cmd and in PowerShell gives exit 130 and a clean prompt.
  - `retroloom` with no args from cmd opens the window and gives the prompt back.
  - Start menu shortcut unchanged.
  - A double-clicked `retroloom.com` (console flashes; acceptable).
  - macOS Keychain prompt behaviour. A live `account` and `scrape --dry-run` against the owner's account.

## 9. Docs and dependency

- **README:** a new "Command line" section (calling it per OS, commands, flags, JSON, exit codes, examples for agents, folder-named-`scan` note, PowerShell UTF-8 note, GUI concurrency). Version line 0.2.0.
- **DESIGN.md:** no change unless D3's status message is accepted (one sentence).
- **docs/security.md:** a CLI section (keyring only; no argv or env credentials; output privacy; online lock; `cli-*.log`; PATH change is HKCU only and removed on uninstall; shim resolves only its sibling exe).
- **docs/architecture.md:** the dispatch and module layout paragraph.
- **docs/release-notes/0.2.0.md**, the `docs/checklist.md` items, the agent-log entry and Open items.
- **Version bump:** `Cargo.toml`, the root of `Cargo.lock`, `packaging/retroloom.iss` (AppVersion 0.2.0, VersionInfoVersion 0.2.0.1000, OutputBaseFilename), README, `.github/ISSUE_TEMPLATE/bug_report.yml` placeholder. The main.rs version tests cover the iss.
- **New dependencies:**
  - `clap = { version = "4.6", default-features = false, features = ["std", "derive", "help", "usage", "error-context", "suggestions"] }`. 4.6.10 is in the local registry cache. It brings clap_builder, clap_derive, clap_lex and strsim (MIT/Apache-2.0 or MIT, compatible with GPL-3.0-only). No color, so no anstream/wincon.
  - `ron = "0.12"`, matching the already-locked 0.12.3 from eframe, so no new crate.
  - tokio feature `signal` and windows-sys features `Win32_System_Console`, `Win32_Storage_FileSystem`: no new crates.
  - Run `cargo audit` after the lockfile change.

## 10. Work breakdown (OpenCode engineers; the lead assigns and reviews)

- **T1 Implementation Engineer — lib refactors** (`src/engine.rs`, `src/screenscraper.rs`, `src/storage.rs`, `src/metadata.rs`, new `src/library.rs`, `src/lib.rs`, call sites in `src/main.rs`, `src/instance.rs`).
  - Scope: `engine::plan`, `Client::account`/`AccountInfo`, `storage::{try_lock, backup_folder, log_folder}`, `metadata::LANGUAGES`, `library::read`.
  - Accept: no behaviour change; fmt, clippy `-D warnings` and all existing tests pass; new unit tests for `plan` and `AccountInfo`.
- **T2 Senior Implementation Engineer — CLI** (`src/dispatch.rs`, `src/cli/**`, `src/main.rs` dispatch branch, `Cargo.toml` clap/ron/tokio-signal/default-run, `Cargo.lock`). Depends on T1.
  - Scope: §1, §3–§6, including the GUI scrape worker taking the online lock (only if D3 is accepted).
  - Accept: every command and exit code as specified, and `--help` lists the exit codes. With no args or a folder path, the GUI opens as before; `--warm-up` is unchanged (existing test).
- **T3 Implementation Engineer — Windows console and shim** (`src/console.rs`, `src/bin/retroloom-shim.rs`, windows-sys features). Depends on T2's `dispatch`. Can run in parallel with the rest of T2.
  - Accept: tests/shim.rs passes on Windows CI; the shim has no non-std dependencies (`cargo tree -e normal --target x86_64-pc-windows-msvc` shows the package deps only, unused by the shim); release size ≤ 400 KB.
- **T4 Test Engineer** (`tests/cli.rs`, `tests/cli_bin.rs`, `tests/shim.rs`, unit tests in `src/dispatch.rs`, `src/main.rs`). Starts after T1. Can write tests against the spec while T2 lands.
  - Accept: §8 list; no network or real keyring; green on all three CI OSes.
- **T5 Release Manager / Build-CI** (`packaging/retroloom.iss`, `.github/workflows/windows.yml`, `.github/workflows/unix.yml`, version files).
  - Scope: §2 installer (shim, warm-up, PATH task per D1), §8 CI steps, version 0.2.0.
  - Accept: the Windows install/uninstall step verifies the shim and the PATH round trip; unix smoke steps pass; actionlint and zizmor are clean.
  - Push and a Draft release run need owner approval.
- **T6 Technical Writer** (`README.md`, `docs/security.md`, `docs/architecture.md`, `docs/release-notes/0.2.0.md`, `docs/checklist.md`; DESIGN.md only if D3). After T2/T3 behaviour is verified.
  - Accept: the docs match `--help` and actual exit codes; no credentials or query-string URLs in examples.
- **Reviews:**
  - Codex independent code review of the combined diff, focused on dispatch regressions, console handle logic and the engine refactor.
  - An independent **security review** (Claude, Application Security Reviewer): credential loading, the no-argv rule, output privacy, the shim's exe resolution, the PATH registry code, the online lock and the log naming.
  - Accessibility and UX review is not needed unless D3 is accepted.
- At most 3 workers at once. A suggested wave: T1 → (T2 + T3 + T4) → (T5 + T6) → reviews.

## 11. Risks, decisions, effort

**Risks**
- Console handle edge cases on Windows (PowerShell 5.1 vs 7, Windows Terminal, ConPTY, agents with/without a console). Mitigated by the "keep valid inherited handles, else attach" rule, CI pipe tests and the manual checklist.
- Non-ASCII in PowerShell 5.1 pipes is decoded with the OEM codepage (mojibake). Option: escape non-ASCII in JSON as `\uXXXX` (a small serde_json Formatter) for an encoding-proof agent output (D5).
- Typed relative folder names equal to a subcommand change meaning (documented; absolute paths are unaffected).
- macOS Keychain prompt on first CLI keyring access. Linux without a Secret Service → exit 4.
- Two Retroloom versions side by side (0.1 GUI open, 0.2 CLI): the 0.1 GUI doesn't take the online lock. Acceptable; documented.
- `app.ron` format is eframe-internal (a map of RON strings). The drift test guards it within eframe 0.38. An eframe upgrade must rerun it.
- Unsigned `retroloom.com` triggers its own SmartScreen/Defender first-run check (covered by the added warm-up).

**Decisions for the owner**
- D1: PATH task in the installer. Recommendation: offer it, ticked by default, HKCU only, removed on uninstall. Alternatives: unticked, or never touch PATH.
- D2: credentials beyond the keyring (env var or `--credentials-stdin`, or an `account save --stdin` command). Recommendation: none in 0.2.0.
- D3: the GUI scrape also takes the shared online lock, showing "Another Retroloom scrape is running." in the status bar. Recommendation: yes. Without it, CLI+GUI parallel scrapes can trip the provider limits.
- D4: `--member`/`--match` for ambiguous games in 0.2.0. Recommendation: yes; it is small and makes the CLI self-sufficient.
- D5: ASCII-escaped JSON. Recommendation: yes, low cost.
- D6: fix `install.sh --uninstall` deleting Linux settings: a separate task, not part of the CLI scope.

**Effort** (engineer-days): T1 0.5–1 · T2 2–2.5 · T3 1 · T4 1–1.5 · T5 0.5–1 · T6 0.5 · reviews and fixes 0.5–1. **About 6–8 days** in total, with a critical path of roughly 4–5 days using three parallel workers.

## Verification (end to end)

1. `cargo fmt --check`; `cargo clippy --locked --all-targets -- -D warnings`; `cargo test --locked --all-targets` (local Linux). Then CI on Windows, Ubuntu and macOS, including tests/shim.rs.
2. Local Linux: `cargo run -- systems --json | jq .`, `cargo run -- scan docs-sample --json --defaults` on the extracted `docs/Retroloom-Sample.zip`, `cargo run -- scrape <sample> --defaults` → exit 2, `cargo run --` with no args → window (owner or a display), `cargo run -- --warm-up` → exit 0.
3. Windows CI: install with `/MERGETASKS=addtopath`, shim smoke tests, pipe test, uninstall and PATH cleanup.
4. Owner (live, authorized): `retroloom account`, `retroloom scrape <card> --dry-run --json`, then `--yes` on a copy of a card. Check the backup and `cli-*.log` content (no credentials or URLs). Ctrl+C mid-run.
5. `cargo audit` and Gitleaks on the diff. Codex review and security review both closed before tagging 0.2.0.

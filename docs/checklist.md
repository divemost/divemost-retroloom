# Alpha 1 readiness

- [x] Inspect foundation, CI failures and native dependencies. Six historical failures had no macOS steps. Runner annotations report hosted capacity exhaustion. Keep all platforms independent.
- [x] Lock dependencies and require formatting, strict Clippy, tests and RustSec audit in CI.
- [x] Recursive read-only discovery, bounded archive processing, manual member selection and duplicate reporting.
- [x] ScreenScraper provider, localization, account vault and quota controls.
- [x] Validate and stage selected media.
- [x] Preview, merge and back up KNULLI gamelists.
- [x] Cancellable headless workflow and offline integration tests.
- [x] Native desktop library and settings.
- [x] Security review and regression tests.
- [x] Windows executable, installer, documentation and artifact workflow.
- [ ] Check official developer authorization, real responses, quota and CDN behavior.
- [ ] Test KNULLI Scarab and Alekfull NX on RG35XX Plus.
- [x] Build and run the Windows per-user installer and uninstaller on GitHub Actions.
- [ ] Verify native credential vaults, Windows interactive launch and upgrade, accessibility and display scaling on real desktops.
- [ ] Confirm all CI jobs on the candidate commit before release.

## Alpha 2 diagnostics

- [x] Record bounded, credential-free diagnostics for account checks, lookups, quota, retries and media. Distinguish invalid responses, missing titles and media policy failures.
- [x] Exercise malformed responses, log privacy and opt-in filename fallback offline.
- [x] Add the live API log, copying and filtering. Check the library and settings on the Linux desktop with the four synthetic entries.
- [x] Prevent concurrent clients per user profile. Verify with a child process and a repeated Linux desktop launch.
- [ ] Reproduce the reported lookup failure with an authorized account on Windows.

## Alpha 3 library and game details

- [x] Share filters, selections and detail views across the list and gallery. Test Shift selection under a filter.
- [x] Check the native desktop in dark and light modes, including a narrow window and a missing cover.
- [x] Show descriptions, extended catalogue fields and additional local gamelist fields offline. Exercise metadata-only updates of marked entries with a mocked provider.
- [x] Separate last scrape from artwork status. Verify local and online cover-only repairs with synthetic data.
- [ ] Verify extended catalogue fields against an authorized response, then check whether KNULLI retains custom tags after saving.
- [ ] Check Windows title bar, high DPI, keyboard navigation, mid-scrape controls, and playback on a Windows desktop.

## Alpha 4 playback and library controls

- [x] Play a local H.264/AAC MP4 inline and test pause, mute, seeking, replay and teardown. Check invalid clips and containment.
- [x] Verify both resize directions, the right-edge reopen tab, toolbar hover, refresh animation and preview explanation on Linux. Remove the eject shortcut.
- [x] Include an original clip in the gallery ZIP and a short test pattern in the decoder tests.
- [ ] Verify sound on physical speakers, Windows display scaling and playback of real ScreenScraper MP4s.

## 0.2.0 command line

- [x] Dispatch keeps the window for no arguments, a folder and `-psn_…`; `--warm-up` is unchanged (unit tests).
- [x] `systems`, `scan`, `account` and `scrape --dry-run`/`--yes` with JSON output, exit codes, settings, `--match`/`--member`, the online lock and Ctrl+C on Unix, against a mock provider (`tests/cli.rs`, `src/cli/tests.rs`).
- [x] The real binary's `--version`, `--help`, `systems --json`, `scan --json` and usage errors (`tests/cli_bin.rs`).
- [x] Output never contains credentials, `http`, `sspassword` or `devpassword` (tests).
- [ ] Windows CI: `tests/shim.rs`, the installed `retroloom.com`, redirected `retroloom.exe` output, and the PATH task round trip (`windows.yml`).
- [ ] Linux and macOS CI: `retroloom --version` and `systems --json` after install; Linux uninstall keeps `app.ron` (`unix.yml`).
- [ ] Windows: `retroloom` in cmd and PowerShell (5.1 and 7), Windows Terminal, and with no arguments (window opens, prompt returns).
- [ ] Windows: Ctrl+C during `retroloom scrape --dry-run` gives exit 130 and a clean prompt.
- [ ] Windows: the PATH option ticked on a fresh install and on an upgrade from 0.1.0, and removed on uninstall.
- [ ] macOS: the Keychain prompt on the first `retroloom account`.
- [ ] Live, with the owner's account: `retroloom account`, then `scrape --dry-run --json` and `scrape --yes` on a copy of a card; check the backup and the `cli-*.log` content.

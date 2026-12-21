# Retroloom foundation

Windows-first native desktop application; ScreenScraper first, KNULLI export first.
Keep provider, ROM scanning, media storage, export and UI separate. Never modify ROM files.
Use streaming CRC32, MD5 and SHA1 plus file size for identification; require manual confirmation for ambiguous matches.
Preserve existing gamelist fields, use relative paths, stage writes and back up existing XML.
Use OS credential storage; never log URLs containing credentials or raw API responses.
API requests stay sequential and paced by the account's quotas. Only local work overlaps them: while one game is looked up and its media downloaded, `engine::Prefetch` hashes the next game to look up on a blocking thread (dropping it cancels the hashing). Archives up to 64 MiB are read once into memory, then hashed and unpacked from there; larger ones are streamed twice. Scanning checks each path for links and reparse points once, in `roms::discover`, using what reading the directory returned. The library view then trusts those paths (`engine::locate`) and checks artwork containment only when a game is shown. The writer still re-checks every path (`engine::location`).
Developer credentials must be issued by ScreenScraper; do not borrow or commit secrets.
API reference: https://www.screenscraper.fr/webapi2.php
Live API response validation is pending. See the desktop toolkit decision below.

## Command line

`retroloom` is one binary. `src/dispatch.rs` (standard library only) looks at the first argument: none or a folder opens the window, `--warm-up` exits at once, and `systems`, `scan`, `account`, `scrape`, `help` or an option runs the command line. The command line lives in the library (`src/cli/`), never touches eframe, and reuses the engine: `library::read` for the card, `engine::plan` for what `scan` reports (the same decision `engine::run` makes), and `engine::run` with `preview` for `scrape --dry-run`. `cli::Env` injects the settings folder, the credential loader and the output streams, so tests drive it with a mock provider. `account` and `scrape` and the window's scrape share the `online.lock` file lock (`storage::try_lock`), because pacing is per process.

On Windows `retroloom.exe` stays a GUI-subsystem program. In the command-line branch, `src/console.rs` keeps inherited handles and attaches to the parent console. The console-subsystem shim `src/bin/retroloom-shim.rs`, installed as `retroloom.com`, starts the sibling `retroloom.exe` and passes stdio and the exit code through, so `retroloom` works in cmd and PowerShell. The plan and its decisions are in `docs/plans/cli-0.2.0.md`.

## Compressed ROM requirements
ZIP, 7z and gzip are first-class formats. Retain the original archive path for export; calculate both container fingerprints and supported internal ROM fingerprints using bounded streaming reads. Never extract onto the SD card. Multiple plausible members require explicit selection; do not silently select the first. Reject encrypted or unsupported archives with actionable errors. Enforce entry count, decompressed byte and processing limits, cancellation, and avoid following archive paths or links. Test corrupt archives, traversal names, oversized expansion and multiple ROM members. CHD/PBP are disc containers and require separate identification logic; preserve original files. RAR support deferred pending licensing and library review.

## Mapping evidence

Cross-check folder names and file types in [KNULLI systems](https://github.com/knulli-cfw/distribution/blob/knulli-main/package/batocera/emulationstation/batocera-es-system/es_systems.yml) with the platform ID table in [KNULLI ScreenScraper](https://github.com/knulli-cfw/batocera-emulationstation/blob/knulli/es-app/src/scrapers/ScreenScraper.cpp). The profile table in `src/systems.rs` records each folder, ScreenScraper ID and identification type. Arcade sets (mame, fbneo, arcade, neogeo) are identified by set name, because set archives hold many chip dumps and their container hashes vary by packer. Firmware other than KNULLI should get its own profile table rather than conditionals in scanning or scraping. Gzip is an input feature, not a promise of launcher support. KNULLI [metadata definitions](https://github.com/knulli-cfw/batocera-emulationstation/blob/knulli/es-app/src/MetaData.cpp) call thumbnail the box, marquee the logo and boxart the alternate box. Theme and firmware versions can differ.

A CUE file indexes tracks, often multiple BINs. M3U references a set of discs. CHD hashes can refer to logical contents and PBP may encapsulate several discs. Never guess a cartridge identity from these files. `src/discs.rs` follows descriptors only within strict bounds. A CUE's first data track (a non-audio `TRACK` after `FILE … BINARY`) must be a plain filename in the CUE's folder. An M3U entry may use subfolders but never leaves the playlist's folder, and playlists can't nest. Every path component is checked for links and reparse points, descriptors are capped at 64 KiB, and hashed tracks at 1 GiB. CHD, PBP and CCD are looked up by name until there's evidence ScreenScraper indexes their hashes (the CHD header SHA1 or a PBP's disc ID could be used later).

## Desktop toolkit decision

Compared egui/eframe (MIT or Apache 2.0), iced (MIT) and Slint (GPLv3 option). All can run without a webview. Slint has a separate markup language and licensing choices. Iced offers retained application state with custom widgets. Egui offers virtual rows, AccessKit, integrated preference storage and a small OpenGL renderer without shipping a browser. Use it with rfd for OS folder dialogs. Controls are custom drawn and need keyboard, screen reader and display scaling checks. Keep work off the UI thread, run one batch at a time and send progress to the view. Artwork is optional and supplied by the library or provider.

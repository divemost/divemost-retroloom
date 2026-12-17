# Retroloom · 0.1.0-alpha.4

Retroloom prepares a ROM library or mounted KNULLI card from a desktop computer. Metadata and media live alongside the games, so the handheld can use them offline. The project is licensed under [GPL-3.0-only](LICENSE).

**Development build.** Live ScreenScraper authentication, quotas, media origins and device compatibility still need verification. Use a copy of your card for testing. Scanning and artwork previews work offline. The desktop scraper needs official API access. Mocked responses are confined to tests.

## Try it offline

[Download the gallery sample](docs/Retroloom-Gallery.zip?raw=true), extract it and open **Handheld SD**. Switch between the list and the gallery with the buttons beside **Filter**. Select a game to see its art and description, then choose **Review game** for the complete saved record. Choose **Astral Drift → Video** for a 16-second synthetic driving clip with sound. **Circuit Break** has a screenshot and a deliberately missing cover. Use **Choose local image** to try a repair on the sample. The ten fictional games use non-playable placeholder files and original AI-generated art. They won't match a live catalogue.

The [smaller five-system sample](docs/Retroloom-Sample.zip?raw=true) is also available. Open its extracted `RetroLibrary` folder. Both samples work without an account.

## Review and update a library

- **Game details** shows a scrollable description and key facts. Use the tabs to switch between local artwork, screenshots, logos and video. Additional media appears under **•••**. The tab you choose stays open when you select another game. Drag the panel’s left edge to change its width. Drag the handle under the artwork to change its height or double-click it to reset. **Hide** leaves a **Show game details** tab on the same edge.
- **Video** plays a local H.264 MP4 inside Retroloom as soon as the tab opens, with play, pause, replay, seeking and optional AAC sound. Click the picture to pause or resume. Selecting another game on the Video tab plays its video. Leaving the tab or hiding details stops playback. Inline previews support up to five minutes, 36,000 frames, 128 MiB and 1080p. Audio supports mono or stereo AAC up to 48 kHz. A valid MP4 that cannot be decoded inline can be opened in the system player.
- **Preview changes** (**Preview XML** at narrow widths) explains the lookup before you run it. **Run preview** uses ScreenScraper quota and shows the proposed gamelist without downloading media or writing to your library. The rotating refresh icon by the library path shows activity. Clicking it when idle rescans local files.
- **Review game** shows the stored game fields, ScreenScraper details, media paths and additional flat gamelist fields such as favorites and play counts. **Refresh metadata** rechecks a marked game and replaces the fields ScreenScraper supplies. It uses API quota, backs up an existing gamelist before changes and leaves artwork and video alone. For a batch, choose **Refresh metadata only** in the **Write to library?** dialog that every scrape button opens, so the main **Scrape** button can refresh all shown games. Ticking games and choosing **Refresh metadata** above the list preselects it.
- **Last run** describes the scrape. **Artwork** reports the local cover separately. A skipped game can still be missing its cover. **Missing artwork** shows games with no cover reference or a missing file. **Needs attention** also includes unreadable covers, errors and unresolved choices. File checks run in the background. Image decoding occurs on demand.
- **Find missing cover** uses ScreenScraper for a 2D cover. **Choose local image** imports a PNG or JPEG. Confirming either action changes only the cover reference and leaves other metadata and media intact.

## Test filename lookup

[Download the filename test library](docs/Retroloom-Filename-Test.zip?raw=true) and open the extracted `roms` folder separately. Its four real game titles are attached to text placeholders. In **Settings → Metadata**, enable **Try filename if hashes miss** and use **Review game → Preview changes → Run preview** on one entry. This uses ScreenScraper quota. Retroloom tries a filename alone after an HTTP 404 or an empty game list. Other errors stop that lookup. A match is not guaranteed.

## Diagnose a ScreenScraper error

Open **API log** at the bottom right. Drag the top edge to resize it. The log records activity even while closed. **Clear** the log, run **Test saved account** or **Review game → Preview changes → Run preview** once, then inspect **All activity**. The account check and game lookup use separate endpoints. A successful account test only verifies the account. A preview skips media downloads, so a problem during a download will appear only when scraping.

The log shows UTC time, lookup method, HTTP status, content type, timing, retries, reported quota and specific errors. **Warnings & errors** filters the display. **Copy log** copies all retained entries to the clipboard. Review the text before sharing. Only the last 500 entries are held in memory. The log excludes credentials, URLs, response bodies, filenames and hashes. Logging itself sends no requests and uses no developer debug quota.

## Windows

1. Open a successful [Windows alpha artifacts run](https://github.com/divemost/divemost-retroloom/actions/workflows/windows.yml?query=branch%3Afeat%2Ffoundation) and download the Windows x64 artifact while signed into GitHub. Check that the Rust CI run for the same commit passed.
2. Extract the archive. Run the standalone `retroloom.exe` under `target/release` or the per-user setup program under `target/installer`. Builds are unsigned. The installer uses the current user's Programs directory and Start menu. It does not need administrator rights.
3. Only one copy of this build runs per user profile. A repeat launch exits immediately, including when a folder argument is supplied. Open another library from the running window. Close older builds before starting this one.
4. To remove an installation, use Windows **Installed apps**. Use **Forget account** first if you also want to remove the credential record. Preferences live in the user profile outside the installation directory. Uninstalling leaves your library alone.

## Prepare a card

1. Close EmulationStation, mount the share on the computer and open or drop the folder containing the system folders. Selecting its parent also works if it contains a `roms` subdirectory. Retroloom reopens the last library at startup. The library button at the top lists the last eight libraries for a quick switch, with **Open folder…** for a new one. System filters, search and the value filter determine the batch scope. Search matches the filename, title, developer, publisher and genre. Sort by any column (filename, title, system, developer, publisher, genre, release date, rating or players) from **Filter**, or click the Game or System header. Click again to reverse the order; games without that value stay last. **Filter** narrows the list to one genre, publisher, developer, release year, rating or player count, with the number of games for each value. Select a game and open **Review game** for individual controls.
2. To scrape only some games, tick them: click the tick box or Ctrl/Cmd-click a row to toggle it, Shift-click to tick a range, Ctrl/Cmd+A to tick every shown game and Esc to clear. The header box ticks or unticks all shown games. The selection line shows how many checked games are visible and how many are hidden. Only ticked games that the current view shows are scraped.
3. Under **Settings**, enter your own ScreenScraper username and password. Official Retroloom builds include Retroloom's developer ID, so that's all they ask for. Builds made without it (for example your own build from source) ask for a developer ID and password too. **Save to keyring** stores the complete account in Windows Credential Manager, macOS Keychain or Linux Secret Service. **Test saved account** checks those saved values. A locked or missing vault blocks use. There is no plaintext fallback.
4. Select English or Dutch with English fallback. Set ordered region codes such as `eu,wor,us,jp`, choose media and optionally specify the preferred width. The closest reported width wins within a region and type. Uncheck all artwork for metadata only. **Media only** updates listed games without changing descriptions or names. Filename fallback is opt-in and less reliable.
5. Choose **Skip listed**, **Fill gaps** (default), or **Replace scraped fields**. Fill skips a listed game whose metadata is done and that has every selected media type. Metadata counts as done when the game has a `<scrap name="ScreenScraper">` marker (written by Retroloom or by KNULLI's own scraper) or a name and a description. Developer, publisher and players aren't required because ScreenScraper often lacks them. So after ticking a new media type, such as Video, pressing **Scrape** downloads it for the games that lack it, without touching their names or descriptions. A game whose media ScreenScraper doesn't have is looked up again on each scrape while that type stays selected, which uses quota. Every saved scrape writes or refreshes the marker, except in **Media only** mode. Fill also restores media whose file was deleted or lost: a game whose `gamelist.xml` lists an image or video that no longer exists is looked up again and the file downloaded, even when the game has a scrape marker and even for media types not selected in Settings. Its other fields are only filled where empty. A media type that can't be downloaded or validated is skipped and noted in the game's status; the game's metadata is still saved. Quota and account errors still stop the batch. Replace updates supplied fields and references, keeping the original media files. Use **Preview changes** for a dry run. This queries ScreenScraper and consumes quota but makes no library writes or media downloads. The preview shows metadata XML up to 256 KiB and lists proposed media types in game status.
6. For ambiguous entries, select the game, choose the archive member or provider match and run it again. Confirm **Scrape and save** to write. Previewing and saving are separate requests. Pause takes effect between operations. Cancellation discards the current system's uncommitted XML. Earlier systems and completed downloads remain. Use the **Retry** button or rescan with **Fill gaps** after interruptions.
7. Review the summary. Close Retroloom and safely eject the card using the operating system. Wait for confirmation before removing it. Refresh game lists on the handheld.

### Folder mappings

Folder names and extensions follow KNULLI's `es_systems.yml`. The table lives in `src/systems.rs`, which is laid out so other firmware can get its own profile later.

| Identification | System folders (ScreenScraper ID) |
| --- | --- |
| Cartridge: hashes the ROM, or the ROM inside ZIP, 7z or gzip | nes (3), fds (106), snes (4), n64 (14), gb (9), gbc (10), gba (12), nds (15), virtualboy (11), pokemini (211), sg1000 (109), mastersystem (2), megadrive (1), sega32x (19), gamegear (21), pcengine (31), supergrafx (105), ngp (25), ngpc (82), wswan (45), wswanc (46), atari2600 (26), atari5200 (40), atari7800 (41), lynx (28), colecovision (48), msx1 (113), msx2 (116) |
| Arcade: looks up the set name, e.g. `sf2.zip`, without hashing | mame (75), fbneo (75), arcade (75), neogeo (142) |
| Disc: hashes a CUE's first data track or an ISO, otherwise looks up the disc name | psx (57), segacd (20), megacd (20), pcenginecd (114) |

Raw ROM extensions per folder are in `src/systems.rs`. `.fds` files belong in `fds`, not `nes`.

Use comma-separated aliases like `advance=gba,genesis=megadrive` and rescan. Discovery goes up to 32 levels deep. For discs, a CUE is identified by its first data track (the BIN it names) and an ISO by its own hash, with a lookup by name if the hash misses. CHD, PBP and CCD have no hash ScreenScraper indexes, so they're looked up by filename. An M3U is identified through disc 1 but looked up by the playlist's name. These name lookups happen even when **Try filename if hashes miss** is off, and they're marked as filename matches, so check the title. BIN tracks aren't listed separately. Discs an M3U lists are left out of the library, so a multi-disc game is listed and scraped once, through its playlist. This also works when the playlist's names differ in case or use backslashes. CUE and M3U files can only point at files inside their own folder; M3U may also use subfolders. See [mapping evidence](docs/architecture.md).

Raw, ZIP (stored or Deflate), supported 7z streams and single-member gzip such as `game.gba.gz` are hashed in memory using streaming reads. Maximum input and expanded sizes are 512 MiB each, with up to 4,096 entries. ZIP64, encrypted archives, nested compression and unsupported codecs are excluded. The exported path always names the original file. Launcher support for individual file types, especially gzip, varies by firmware.

### Export and recovery

The KNULLI/Batocera profile writes relative paths into each system's `gamelist.xml`. Metadata covers `name`, `desc`, `developer`, `publisher`, `players`, `genre` (primary genre, refined by a matching sub-genre), `releasedate` (`YYYYMMDDT000000`; a missing month or day becomes 01) and `rating` (ScreenScraper's score out of 20 as 0–1). The scrape marker's date is written in UTC; KNULLI reads it as local time. Screenshot, 2D cover, 3D cover, logo, fanart and video map to `image`, `thumbnail`, `boxart`, `marquee`, `fanart` and `video`. PNG and JPEG are decoded under size limits. MP4 validation checks container and video track structure, without testing playback. Images are limited to 16 MiB and video to 128 MiB. Media files are named like KNULLI's scraper names them: `images/<ROM name>-image.png` (screenshot), `-thumb` (2D box), `-box` (3D box), `-marquee` (logo), `-fanart`, and `videos/<ROM name>-video.mp4`. A file that already holds the same bytes is reused. A file with different content is never replaced; the new media gets `-2`, `-3` and so on. Characters that FAT or Windows reject are replaced with `_`. Files from earlier builds, named `retroloom-<hash>`, stay where they are and remain referenced.

Where supplied, Retroloom stores extra catalogue fields under `retroloom_*` tags. These include alternate regional titles and dates, all genres, series, modes, themes, age classifications, platform and publisher identifiers, and matched ROM details such as size, languages, regions, serial, version and checksums. The [mapping table](src/metadata.rs) lists all supported fields. The app reads these extensions offline. Firmware may ignore or drop custom fields when rewriting the gamelist. Account information, transport fields and remote URLs are excluded.

Existing XML must be UTF-8, at most 32 MiB, with a gameList root and no DTD. Relative paths are matched directly. Absolute paths that pass through `/roms/<folder>/`, as written by Skyscraper and similar tools, are matched to the same game. Other entries that can't be resolved, and later duplicates of a path, are kept unchanged and never edited. Unknown fields, play history, favorites, hidden status and comments are preserved. Each changed existing document gets a uniquely named `gamelist-*.bak` before staged replacement. The new XML is staged as `.gamelist-staging-*.tmp`; a leftover staging file is never a backup. The Backups menu lists the paths. If power or media removal interrupts a write, stop all writers, copy the folder to safety, inspect the current XML and backups and restore a verified prior copy as `gamelist.xml` if needed. Do not rely on removable storage for the only copy. Concurrent outside changes, untrusted mounts and physical removal during writes are unsafe.

## Development

Use current stable Rust with rustfmt, Clippy and a C/C++ toolchain. Windows and non-x86-64 builds also need libclang for the audio bindings. The playback libraries are compiled into Retroloom. See [playback licenses](packaging/PLAYBACK-LICENSES.txt). Linux needs a graphical desktop with OpenGL, a file portal and an unlocked Secret Service for account storage. Windows builds need the MSVC tools and Windows SDK. To build the installer run Inno Setup 6 on `packaging/retroloom.iss` after the release build. Its wizard images in `packaging/wizard` are drawn from the icon by `packaging/wizard_images.py`; run it again after changing the icon. To build in a ScreenScraper developer ID, set `RETROLOOM_DEVID` and `RETROLOOM_DEVPASSWORD` while compiling; never commit them.

```sh
cargo build --locked
cargo run --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo install cargo-audit --version 0.23.0 --locked
cargo audit
cargo build --release --locked
```

Pass a library path after `cargo run --locked --` for direct opening. Tests use synthetic ROMs, a loopback HTTP server, mocked game responses and a short blank MP4 generated with FFmpeg. They need no account. See the [development checklist](docs/checklist.md) and [security review](docs/security.md).

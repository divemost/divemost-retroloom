# Retroloom

**Scrape your retro handheld's game library from your computer.** Retroloom reads the ROM folders of a KNULLI card (or a copy of one), looks every game up on [ScreenScraper](https://www.screenscraper.fr), and writes names, descriptions, covers, screenshots and videos into each system's `gamelist.xml`. Everything lands next to the games, so the handheld shows it offline.

Version 0.2.0 · Windows, macOS and Linux · [GPL-3.0-only](LICENSE)

> **Early version.** It works on real libraries, but try it on a copy of your card first. Device compatibility and some ScreenScraper details are still being verified (see [Status](#status)).

![Retroloom showing the game list, with Astral Drift's video playing in the game details panel](docs/screenshots/video.png)

## What it does

- **Finds the right game.** It identifies cartridge games by their checksum, including inside ZIP, 7z and gzip files. Arcade sets are looked up by set name, and discs by their first data track. Filenames are only a fallback.
- **Fills in what's missing, and nothing else.** The default **Fill gaps** mode only looks up games that lack metadata or a selected media type. It never overwrites the names and descriptions you already have.
- **Covers, screenshots, logos, fanart and video.** Media files are named the way KNULLI's own scraper names them, so the handheld picks them up.
- **Shows your library as it is.** A list or cover gallery with search, sort and filters. Game details show artwork, the description and an inline video player.
- **Fixes problems.** It finds games with missing or broken covers, restores deleted media, and imports a cover from a local image.
- **Keeps your data safe.** It backs up every gamelist before changing it, keeps play counts and favourites, and only writes after you confirm.

## What you need

- **A KNULLI library:** the handheld's SD card in a card reader, a network share of it, or a copy on your computer. Each system has its own folder (`gba`, `snes`, `psx`…).
- **A free [ScreenScraper](https://www.screenscraper.fr) account** for scraping. You can look around the [sample library](#try-it-without-an-account) without one.
- **A computer** running Windows 10 or 11 (64-bit), macOS 11 or later (Apple Silicon or Intel), or 64-bit Linux (Ubuntu 22.04, Debian 12 or newer).

## Download and install

Get the newest version from the [**Releases**](https://github.com/divemost/divemost-retroloom/releases) page. Under **Assets**, pick the file for your computer:

| Your computer | File to download |
| --- | --- |
| Windows | `Retroloom-<version>-Setup.exe` |
| macOS | `Retroloom-<version>-macOS-universal.dmg` |
| Linux | `Retroloom-<version>-Linux-x86_64.tar.gz` |

Retroloom isn't code-signed yet, so each system warns you the first time. The steps below show how to get past that.

### Windows

1. Run `Retroloom-<version>-Setup.exe`.
2. If **Windows protected your PC** appears, choose **More info → Run anyway**. Windows checks a program it hasn't seen before, so the installer can take several seconds to appear.
3. Click through the installer. It installs for your user only (no administrator rights needed) and adds a Start menu entry. **Add Retroloom to PATH for the command line** is ticked by default; it lets you type `retroloom` in a terminal (see [Command line](#command-line)).
4. Leave **Launch Retroloom** ticked on the last page and click **Finish**. Just before that page, setup shows **Preparing Retroloom...** for a few seconds while Windows checks the new program, so the first start itself is quick.

To uninstall, use **Settings → Apps → Installed apps → Retroloom**.

### macOS

1. Open `Retroloom-<version>-macOS-universal.dmg` and drag **Retroloom** into **Applications**.
2. Open Retroloom from Applications. macOS says it can't check the app for malware, because it isn't notarized by Apple. Click **Done**.
3. Open **System Settings → Privacy & Security**, scroll down to the message about Retroloom, click **Open Anyway** and confirm with your password or Touch ID.
4. If macOS asks whether Retroloom may use your Documents folder, allow it. That's where backups and logs go.

You only need to do this once per version. To uninstall, drag Retroloom from Applications to the Bin.

### Linux

1. Extract the archive: `tar -xzf Retroloom-<version>-Linux-x86_64.tar.gz`
2. Install it for your user: `cd Retroloom-<version>-Linux-x86_64 && ./install.sh`. This adds Retroloom to your applications menu; no root needed.
3. Start **Retroloom** from the menu, or run `~/.local/bin/retroloom`.

You can also run `./retroloom` from the extracted folder without installing. Folder pickers use your desktop's file chooser portal (`xdg-desktop-portal`), and saved accounts use the system keyring (Secret Service, as in GNOME Keyring or KWallet); most desktops include both. To uninstall, run `./install.sh --uninstall`; your settings stay.

### Updating

Retroloom checks GitHub for a new version once a day and shows **Update available** at the top when there is one; click it to open the download page. Users of a beta also hear about newer betas. Turn the check off under **Settings → Library & theme → Updates**.

Install the new version the same way; your settings, accounts, recent libraries, backups and logs stay. Only one Retroloom window runs at a time, so close it before updating.

<details>
<summary>Development builds</summary>

Every push to `main` or the development branch builds all three systems. Sign in to GitHub, open the newest successful run of [Windows build](https://github.com/divemost/divemost-retroloom/actions/workflows/windows.yml) or [Linux and macOS builds](https://github.com/divemost/divemost-retroloom/actions/workflows/unix.yml), and download its artifact. The Windows zip holds the installer under `target/installer/` and the bare program under `target/release/`.

</details>

## Quick start

1. **Make a ScreenScraper account** at [screenscraper.fr](https://www.screenscraper.fr) if you don't have one. It's free.
2. **Open Retroloom and add your account** under **Settings → Account**: your ScreenScraper username and password, then **Save to keyring**. The dot next to **ScreenScraper** at the top turns green once it connects.
3. **Open your library.** Click **Open library…** at the top and choose the folder that holds the system folders (`gba`, `snes`, `psx`…). Choosing its parent works too if it has a `roms` folder. For a card, close EmulationStation on the handheld first, then mount the card or network share.
4. **Choose what to download** under **Settings → Artwork & video** (screenshot, cover, logo and so on, plus video) and **Settings → Metadata** (language and regions).
5. **Press Scrape.** It scrapes every game the current view shows: all games, one system, a search result or a filter. Tick games first to scrape only those. Confirm **Scrape and save**, and watch the progress in the footer.
6. **Eject the card safely** when it's done, then refresh the game lists on the handheld.

Retroloom reopens your last library at startup. The library button at the top lists the last eight libraries, so you can switch between them quickly.

### Try it without an account

[Download the gallery sample](docs/Retroloom-Gallery.zip?raw=true), extract it and open **Handheld SD**. It has ten fictional games with original artwork. **Astral Drift → Video** plays a short clip with sound, and **Circuit Break** has a deliberately missing cover to try a repair on. A [smaller five-system sample](docs/Retroloom-Sample.zip?raw=true) is also available (open its `RetroLibrary` folder).

## Using the library

![The game list with Starbound Vale selected and its cover in the game details panel](docs/screenshots/library.png)

- **Side panels:** drag the edge of the library panel (left) or the game details panel (right) to make it wider or narrower; the panel icon at the top folds it into a slim rail, as does dragging it nearly shut. Drag the rail's edge outward, or use its icon, to open it again.
- **List or gallery:** switch with the buttons beside **Filter**. Search matches the filename, title, developer, publisher and genre.
- **Sort and filter:** **Filter** sorts by any column and narrows the list to one genre, publisher, developer, year, rating or player count. Click a column header to sort, and click again to reverse.
- **Pick games:** click a tick box or Ctrl-click a row to tick it, Shift-click to tick a range, Ctrl+A to tick everything shown, Esc to clear. Only ticked games that are visible are scraped.
- **Game details** (right panel): artwork tabs (cover, screenshot, logo, video, with more under **•••**) above the description and key facts. The tab you pick stays open when you move to another game. Video starts on its own; click it to pause.
- **Review game:** everything stored for one game, a single-game scrape or preview, **Refresh metadata**, **Find missing cover** (from ScreenScraper) and **Choose local image** (import a PNG or JPEG).
- **Needs attention** and **Missing artwork** (left sidebar) collect games with errors, unresolved choices, or missing or unreadable covers.

## Settings

| Tab | What you set there |
| --- | --- |
| **Account** | Your ScreenScraper username and password, saved in the system keyring (Windows Credential Manager, macOS Keychain or Linux Secret Service). **Test saved account** and **Forget account**. |
| **Metadata** | Language for names, descriptions and genres (English, French, German, Spanish, Italian, Portuguese, Dutch, Swedish, Danish, Norwegian, Finnish, Polish, Hungarian, Turkish, Russian, Japanese, Korean or Chinese; English when ScreenScraper has no text in yours). Region order such as `eu,wor,us,jp`. **Try filename if hashes miss**. |
| **Artwork & video** | Which media to download, the preferred image width, and **Media only** (update media without touching names or descriptions). |
| **Library & theme** | How listed games are treated (see below), folder aliases, the backup and log folders and how many of each to keep, light or dark theme, API log times (local or UTC), and the daily update check. |

Click outside the Settings window or press Esc to close it.

## How scraping decides what to change

Each scrape asks before writing. The **Write to library?** dialog offers two modes:

- **Scrape with your settings:** uses the policy chosen under **Settings → Library & theme**:
  - **Fill gaps** (default): skips a game that already has its metadata and every selected media type. A game counts as having metadata when it has a name and description, or a ScreenScraper scrape marker (written by Retroloom or by KNULLI's own scraper). Otherwise it fills only what's empty. If you tick a new media type such as Video and press Scrape, only that media is downloaded. Media whose file was deleted is restored too.
  - **Skip listed:** only adds games that aren't in the gamelist yet.
  - **Replace scraped fields:** updates everything ScreenScraper supplies, keeping existing media files.
- **Refresh metadata only:** looks every game up again and replaces the text fields, leaving images and videos alone.

**Preview changes** runs the lookups and shows the resulting `gamelist.xml` without downloading or writing anything. Lookups and previews use your daily ScreenScraper quota.

If a game matches more than one result, or an archive holds several ROMs, the game is listed under **Needs attention**. Choose the right one in **Review game** and scrape again. Pause takes effect between operations. Cancelling discards the current system's unsaved changes; finished systems and downloads stay.

## Backups and logs

- **Gamelist backups.** Before a `gamelist.xml` is changed, the old one is copied to `Documents/Retroloom/Backup`. Each library folder gets its own subfolder, named after its whole path (for example `E_roms_gba`). The copy is saved first; if that fails, the gamelist isn't touched. To restore one, copy it back as `gamelist.xml`. A gamelist holds more than scraped data, such as play counts, favourites and your own edits, which is why the backups are worth keeping.
- **Logs.** Each session's API log is saved to `Documents/Retroloom/Logs`. The log never contains passwords, URLs, file names or checksums.
- **Settings → Library & theme → Backups and logs** changes either folder, opens it, and sets how many to keep (the last 3 by default).

## Command line

Retroloom also runs from a terminal, for scripts and AI agents. Running `retroloom` with no command, or with a folder, still opens the window.

| Command | What it does | Online | Writes |
| --- | --- | --- | --- |
| `retroloom systems` | Lists the supported system folders. | no | no |
| `retroloom scan <card>` | Shows what a scrape would do with your settings: per game, what's missing and whether it would be looked up. | no | no |
| `retroloom account` | Checks the account saved in the app and shows its quotas. | 1 request | no |
| `retroloom scrape <card> --dry-run` | Looks the games up and reports what would change, like **Preview changes**. `--show-xml` adds each proposed `gamelist.xml`. | yes | no |
| `retroloom scrape <card> --yes` | Scrapes and writes, with the usual gamelist backups. | yes | yes |

`scrape` needs exactly one of `--dry-run` or `--yes`; without either it stops before doing anything. `retroloom --help` and `retroloom <command> --help` list every option.

**Where to find it**
- **Windows:** with **Add Retroloom to PATH** ticked during setup, open a new terminal and type `retroloom`. Otherwise use the full path, `"%LOCALAPPDATA%\Programs\Retroloom\retroloom"`. The installer adds a small `retroloom.com` next to `retroloom.exe`, so output and exit codes reach cmd and PowerShell.
- **macOS:** `/Applications/Retroloom.app/Contents/MacOS/retroloom`. For a shorter name: `ln -s /Applications/Retroloom.app/Contents/MacOS/retroloom ~/bin/retroloom` (or any folder on your PATH). The first online command may ask whether Retroloom may use its Keychain item.
- **Linux:** `~/.local/bin/retroloom`, installed by `install.sh`.

**Settings and account.** `scan` and `scrape` use the settings saved in the app (media, language, regions, policy, aliases, backup folder); flags such as `--media`, `--policy`, `--language` and `--system` change them for one run, and `--defaults` ignores them. The command line never changes the app's settings. It uses the ScreenScraper account saved in the app's keyring; there are no password options. Save the account in the app first.

**Ambiguous games.** If a game matches several results, or an archive holds several ROMs, the run lists the choices. Run it again with `--match PATH=LABEL` or `--member PATH=MEMBER`, using a label exactly as reported.

**While the app is open.** Commands work while the window is open, but only one scrape runs at a time, because two would double the request rate. A second one stops with exit code 8, and the app shows **Stopped · Another Retroloom scrape is running.** Rescan in the app after a command-line scrape to see the new data. Retroloom also keeps ScreenScraper's pace between runs: a command waits up to a few seconds before exiting, so a script that calls it in a loop doesn't send requests faster than a single scrape would. The app's own account check at startup and **Test saved account** are single requests and don't wait for the lock. Online commands save their API log as `cli-<time>.log` in the log folder.

**JSON.** `--json` prints exactly one JSON document on stdout, errors included (`"ok": false` with an `error` object). `--help` and `--version` are for people and always print plain text. Characters outside ASCII are escaped (`\u00e9`), so older PowerShell versions can't garble titles. Progress and messages go to stderr.

**Run it from outside the card on Windows.** cmd looks in the current folder before PATH, so a `retroloom.com` or `retroloom.bat` placed on a card would run instead of the installed one. Start cmd somewhere else and pass the card's path, or use PowerShell, which doesn't search the current folder.

**A folder named like a command.** A folder literally called `scan` (or `systems`, `account`, `scrape`, `help`) must be typed as `./scan` or as a full path.

<details>
<summary>Exit codes</summary>

| Code | Meaning |
| --- | --- |
| 0 | OK |
| 1 | Finished with problems (a game failed or needs a choice) |
| 2 | Usage error |
| 3 | Card or write error |
| 4 | No usable saved account |
| 5 | Account rejected |
| 6 | Quota or rate limit stopped the run |
| 7 | Network or provider error |
| 8 | Busy: another Retroloom scrape or account check is running |
| 9 | Saved settings unreadable (use `--defaults`) |
| 70 | Internal error |
| 130 | Cancelled with Ctrl+C. Systems finished before the Ctrl+C stay written; `systems_written` in the JSON summary says how many. |

</details>

**For scripts and AI agents**

```sh
retroloom scan /media/card --json                  # offline: what needs a lookup
retroloom scrape /media/card --dry-run --json      # online: what would change, nothing written
retroloom scrape /media/card --yes --json          # write, with backups
```

Ctrl+C stops a scrape cleanly: systems that were interrupted aren't written, and the exit code is 130. A second Ctrl+C exits at once; it can leave `.gamelist-staging-*.tmp` files, which are safe to delete.

## Supported systems

Folder names and file types follow KNULLI's `es_systems.yml`. The table lives in [`src/systems.rs`](src/systems.rs), and other firmware can get its own profile there later.

| How a game is identified | System folders (ScreenScraper ID) |
| --- | --- |
| Cartridge: the ROM's checksum, also inside ZIP, 7z or gzip | nes (3), fds (106), snes (4), n64 (14), gb (9), gbc (10), gba (12), nds (15), virtualboy (11), pokemini (211), sg1000 (109), mastersystem (2), megadrive (1), sega32x (19), gamegear (21), pcengine (31), supergrafx (105), ngp (25), ngpc (82), wswan (45), wswanc (46), atari2600 (26), atari5200 (40), atari7800 (41), lynx (28), colecovision (48), msx1 (113), msx2 (116) |
| Arcade: the set name, e.g. `sf2.zip` | mame (75), fbneo (75), arcade (75), neogeo (142) |
| Disc: a CUE's first data track or an ISO, otherwise the disc name | psx (57), segacd (20), megacd (20), pcenginecd (114) |

If your folders have other names, add aliases under **Settings → Library & theme**, such as `advance=gba,genesis=megadrive`, and rescan. `.fds` files belong in `fds`, not `nes`. Multi-disc games are listed once, through their M3U playlist. CHD, PBP and CCD files are looked up by name, so check the title.

## Troubleshooting

- **The dot at the top is red.** A saved account couldn't connect. Check your internet connection, then **Settings → Account → Test saved account**. A gray dot means no account is saved yet.
- **A game isn't found.** Rename it closer to its real title and turn on **Settings → Metadata → Try filename if hashes miss**. Then use **Review game → Preview changes** to check the match before saving. [This test library](docs/Retroloom-Filename-Test.zip?raw=true) shows how filename lookups behave.
- **Something went wrong during a scrape.** Open **API log** at the bottom right. It shows every request, the response, timings, your remaining quota and errors. **Warnings & errors** filters it. The copy icon copies the log for a bug report; read it before sharing.
- **The first start is slow.** Builds aren't code-signed yet, so Windows and macOS check each new version before running it. The Windows installer now runs that check during setup, so the first start after installing should be quick. On macOS, and when running the executable from a development build, the first start can still take a few seconds; later starts are quick. The **Startup** line near the top of the API log shows how long Retroloom itself took to open its window.
- **"Quota or request limit reached".** ScreenScraper limits requests per day. Wait until the next day, or check your limits on screenscraper.fr.

## Status

Things still being verified:
- that KNULLI keeps Retroloom's scrape marker;
- some ScreenScraper fields and regions;
- arcade and disc lookups;
- the Windows title bar and high-DPI screens.

The [checklist](docs/checklist.md) and [agent log](docs/agent-log.md) track the details.

## Technical details

<details>
<summary>What is written to <code>gamelist.xml</code></summary>

Paths are relative. Metadata covers `name`, `desc`, `developer`, `publisher`, `players`, `genre` (the primary genre, refined by a matching sub-genre), `releasedate` (`YYYYMMDDT000000`; a missing month or day becomes 01) and `rating` (ScreenScraper's score out of 20, as 0–1). The scrape marker `<scrap name="ScreenScraper" date="…"/>` is written in UTC; KNULLI reads it as local time.

Screenshot, 2D cover, 3D cover, logo, fanart and video map to `image`, `thumbnail`, `boxart`, `marquee`, `fanart` and `video`. Files are named like KNULLI's scraper names them:
- `images/<ROM name>-image.png` (screenshot)
- `-thumb` (2D box), `-box` (3D box), `-marquee` (logo) and `-fanart`
- `videos/<ROM name>-video.mp4`

A file holding the same bytes is reused. A different file is never replaced; the new one gets `-2`, `-3` and so on. Characters that FAT or Windows reject become `_`.

Extra catalogue fields go under `retroloom_*` tags, where ScreenScraper supplies them: regional titles and dates, all genres, series, modes, themes, age ratings, and ROM details. The [mapping table](src/metadata.rs) lists them. Firmware may ignore these tags or drop them.

</details>

<details>
<summary>Reading and writing gamelists safely</summary>

- **Accepted input:** existing XML must be UTF-8, at most 32 MiB, with a `gameList` root and no DTD. Absolute paths through `/roms/<folder>/` (as Skyscraper writes them) are matched to the same game.
- **Left alone:** entries that can't be resolved, duplicates, unknown fields, play history, favourites, hidden status and comments.
- **How a write happens:** the new XML is staged as `.gamelist-staging-*.tmp` and swapped in only after the backup is written. A lock file stops two writers at once.
- **If power or the card is lost mid-write:** stop all writers, copy the folder somewhere safe, and restore a backup as `gamelist.xml` if needed.

</details>

<details>
<summary>Archives, discs and limits</summary>

- **Archives:** raw files, ZIP (stored or Deflate), supported 7z streams and single-file gzip are hashed in memory. Inputs and expanded sizes are limited to 512 MiB each, with up to 4,096 entries. ZIP64, encrypted archives and nested compression aren't supported.
- **Discs and playlists:** CUE and M3U files may only point inside their own folder.
- **Media:** images are limited to 16 MiB and videos to 128 MiB.
- **Inline video:** H.264 MP4 up to five minutes and 1080p, with mono or stereo AAC sound. Other MP4s open in the system player.

</details>

<details>
<summary>Privacy and security</summary>

Your ScreenScraper password is stored only in the system keyring and is sent only to ScreenScraper, over HTTPS (their API requires it in each request). Official builds include Retroloom's developer ID, with ScreenScraper's permission. Media is only downloaded from screenscraper.fr. Once a day Retroloom asks api.github.com for its list of releases; that request carries only the app version (`Retroloom/<version>`) and can be turned off in Settings. See the [security review](docs/security.md).

</details>

## Development

Use current stable Rust with rustfmt and Clippy, and a C/C++ toolchain.

- **Audio:** Windows and non-x86-64 builds also need libclang for the audio bindings.
- **Linux:** a graphical desktop with OpenGL, a file portal and an unlocked Secret Service.
- **Windows:** the MSVC tools and Windows SDK.

```sh
cargo run --locked                       # or: cargo run --locked -- /path/to/library
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --release --locked
```

- **Tests** use synthetic ROMs, a loopback HTTP server and mocked responses. They need no account.
- **Installer:** run Inno Setup 6 on `packaging/retroloom.iss` after the release build. Its wizard images come from `packaging/wizard_images.py`.
- **macOS and Linux packages:** [`.github/workflows/unix.yml`](.github/workflows/unix.yml) builds the universal app and disk image, and the Linux tarball with `packaging/linux/install.sh`.
- **Developer ID:** to build one in, set `RETROLOOM_DEVID` and `RETROLOOM_DEVPASSWORD` while compiling. Never commit them.
- **Licences:** the playback libraries' licences are in [packaging/PLAYBACK-LICENSES.txt](packaging/PLAYBACK-LICENSES.txt).
- **Further reading:** the [development checklist](docs/checklist.md) and [architecture notes](docs/architecture.md).

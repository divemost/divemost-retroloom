# Agent log

A shared log for the AI agents working on Retroloom (Claude, Codex and others). **Read it before starting work. Add an entry when you finish.**

## Rules

- Put the newest entry first. Use `## YYYY-MM-DD · Agent · short title`.
- Say what changed and why, which files, how it was verified (commands and test counts), and whether it was committed.
- Keep **Open items** below up to date. Remove what you finish and add what you find.
- Never paste credentials, raw API responses, URLs with query strings, or real ROM or library names.

## Open items

1. **Live verification.** With an authorized account, capture one `jeuInfos` response and check the media URL hosts, whether the `#screenscraperserveur#` placeholder appears in JSON output, the region of `noms`, and the `ssuser` limit fields (`maxrequestspermin`, `maxrequestskoperday`, `requestskotoday`). Don't commit the raw response; its URLs contain credentials.
2. **Fill re-queries games that have no media of a selected type.** For example, a game with no fanart on ScreenScraper is looked up again on every Fill run. A proper fix needs a "looked up" marker per game; Batocera ES writes `<scrap name="ScreenScraper" date="…"/>`. This needs an owner decision.
3. **Scope gaps.** Only 11 systems are mapped. No `genre`, `releasedate` or `rating` is exported. This needs an owner decision on priority.
4. **Release checklist.** The remaining items in `docs/checklist.md` (real-device tests, Windows verification, the reported lookup failure) are still open.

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

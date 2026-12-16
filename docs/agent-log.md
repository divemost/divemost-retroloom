# Agent log

A shared log for the AI agents working on Retroloom (Claude, Codex and others). **Read it before starting work. Add an entry when you finish.**

## Rules

- Put the newest entry first. Use `## YYYY-MM-DD · Agent · short title`.
- Say what changed and why, which files, how it was verified (commands and test counts), and whether it was committed.
- Keep **Open items** below up to date. Remove what you finish and add what you find.
- Never paste credentials, raw API responses, URLs with query strings, or real ROM or library names.

## Open items

1. **Live verification.** With an authorized account, capture one `jeuInfos` response and check the media URL hosts, whether the `#screenscraperserveur#` placeholder appears in JSON output, and the region of `noms`. Don't commit the raw response; its URLs contain credentials.
2. **Fill re-queries games that have no media of a selected type.** For example, a game with no fanart on ScreenScraper is looked up again on every Fill run. A proper fix needs a "looked up" marker per game; Batocera ES writes `<scrap name="ScreenScraper" date="…"/>`. This needs an owner decision.
3. **Unresolved existing entries can still be duplicated.** If an existing entry's path can't be resolved, for example an absolute path outside `/roms/<folder>/`, scraping that ROM appends a second `<game>`.
4. **Quota fields.** `maxrequestskoperday`, `maxthreads` and `maxrequestspermin` are not enforced. The client uses a fixed 1 request per second.
5. **Scope gaps.** Only 11 systems are mapped. No `genre`, `releasedate` or `rating` is exported.
6. **Release checklist.** The remaining items in `docs/checklist.md` (real-device tests, Windows verification, the reported lookup failure) are still open.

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

Items 1–6 under **Open items** above.

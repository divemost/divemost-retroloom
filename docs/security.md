# Alpha security review

## Local credentials and provider trust

The desktop loads and saves a single account through the OS credential vault. The preferences record contains only display and scraping options. It excludes credentials, library selections, matches and URLs. Network errors are classified before returning to the UI. Do not enable HTTP tracing or record request URLs. The ScreenScraper protocol sends credentials in query parameters over TLS. The provider and TLS-terminating infrastructure may see them. Raw provider responses and URLs must stay out of logs, exports and bug reports.

Obtain credentials and redistribution terms directly from [ScreenScraper](https://www.screenscraper.fr/webapi2.php). A compiled binary, build secret embedded in it, or obfuscated resource is recoverable. Until the provider authorizes another arrangement, each developer must supply their own official values through Settings. Distributing provider identifiers or operating an authentication relay requires explicit provider permission and a privacy review. No borrowed keys, shared accounts or bypasses.

Media is accepted only over HTTPS on port 443 from screenscraper.fr or its subdomains (api, www, neoclone, clone and others). A leading `#screenscraperserveur#` placeholder expands to `https://www.screenscraper.fr/`. No userinfo, non-ScreenScraper hosts or redirects of any kind. The API host alone was too narrow: KNULLI's own client downloads media from www.screenscraper.fr. Confirm the hosts against responses from an authorized live account. A rejected URL is logged without its host or query. Client-side scheduling runs one request at a time, at most one per second, and slower when the account's `maxrequestspermin` requires it. Retries and media requests count toward the reported daily limit. Lookups stop locally once the daily limit for unrecognised ROMs (`maxrequestskoperday`) is used up; each miss counts against it. Requests are sequential, so `maxthreads` is never exceeded. Other limits still rely on HTTP throttling. Local cancellation cannot undo quota consumed on the server.

## Desktop diagnostics and startup

The log accepts static messages, classified HTTP data, numeric metrics and typed errors. It never formats a raw transport error. Entries expire after 500 events or on exit. Copying is explicit and includes all retained entries. System clipboard history can outlive the session. Developer debug parameters are not used.

An OS file lock on an empty instance.lock in the application profile prevents duplicate launches. The file remains after shutdown. The OS releases the lock when the process exits, including after a crash. This covers builds using the same profile and lock protocol. Separate per-library write protection remains necessary.

## Untrusted data and local storage

- ROM inputs are read only. The supported workflow scans regular files, checks path components for links or Windows reparse points, and never opens archive member names as file paths. Hashes serve identification. Existing media is compared byte-for-byte before reuse.
- CUE and M3U descriptors are untrusted. Retroloom reads at most 64 KiB of each and follows only names that stay inside the descriptor's folder: CUE names must be plain filenames, M3U entries may use subfolders, and there is no `..`, no absolute or drive path, no link or reparse point, and no nested playlist. Disc tracks are only hashed, never opened as anything else, and limited to 1 GiB.
- XML parsing disallows DTDs and limits input size and node count. Merge patches selected ranges. It refuses to modify managed fields containing child elements, attributes or comments. Never interpret extensions as commands.
- The exporter holds a nonblocking OS lock on an empty .retroloom.lock file per system, checks for stale XML, writes same-directory temporary files, syncs file contents and saves the previous XML before replacement. The lock file remains for safe reuse. It becomes unlocked when the process exits. New gamelists and media use no-clobber writes. Avoid writers that ignore the lock. Separate checks and opens do not prevent malicious concurrent directory swaps. Use a trusted local filesystem and keep a separate card backup.
- Power loss can leave staged `.gamelist-staging-*.tmp` files or media that have not yet been referenced. Staged files hold unconfirmed new XML and are never backups. Delete them after checking `gamelist.xml`. Resume with Fill gaps. Backups are retained until the user cleans them up. There is no transactional rollback across systems, filesystem durability guarantee or automatic restoration from an unverified backup.
- Image and video downloads have separate size limits. MP4 checks are structural and do not guarantee codec support or safe decoding by other applications. Archives have byte, dictionary and item limits. Cancellation is cooperative. A codec call, filesystem operation or native credential prompt may take time to return. Whole-library memory grows with the number of paths and prepared fields.

## Dependency and test review

The initial ZIP 2.6.1 lockfile failed RustSec auditing with six vulnerabilities. Updated to 9.9.0. No advisory is suppressed. Track the six unmaintained warnings covering zbus_names, zvariant and zvariant_derive in the desktop dependency graph. Run cargo audit with a fresh advisory database before packaging.

Regression coverage includes corrupt archives, traversal and encryption flags, inflated size claims, ambiguous members and provider responses, duplicate media, symlinks, DTD rejection, interrupted or concurrent exports, retries, quotas and redirect refusal. The blank MP4 fixture is a synthetic black frame sequence generated with FFmpeg using the lavfi color source. Never attach real ROMs, account records, raw API results or identifying library logs to tests.

## Library inspector

The catalogue exports a fixed set of descriptive fields and matched ROM identifiers. It never flattens arbitrary provider data into the gamelist. Review game can show local paths, checksums and other fields already on the card. Check screenshots and XML previews for private data before sharing them.

Artwork checks run on a worker with bounded queues and a limited texture cache. Local cover import uses the same validation, collision handling and XML backup path as a downloaded cover. Playback checks containment and the local MP4 structure before handing bytes to Symphonia and OpenH264. A single worker handles parsing and decoding, with bounded request and frame queues. Inline playback limits compressed input to 128 MiB, duration to five minutes, pictures to 1080p pixel count, and decoded PCM to 30 million samples. These limits do not sandbox the codecs. The system player fallback requires a separate click and repeats the file checks. Browsing the library never autoplays media.

# Retroloom foundation

Windows-first native desktop application; ScreenScraper first, KNULLI export first.
Keep provider, ROM scanning, media storage, export and UI separate. Never modify ROM files.
Use streaming CRC32, MD5 and SHA1 plus file size for identification; require manual confirmation for ambiguous matches.
Preserve existing gamelist fields, use relative paths, stage writes and back up existing XML.
Use OS credential storage; never log URLs containing credentials or raw API responses.
Start with sequential API requests and enforce account quotas before adding concurrency.
Developer credentials must be issued by ScreenScraper; do not borrow or commit secrets.
API reference: https://www.screenscraper.fr/webapi2.php
Native UI toolkit selection and license review pending. Live API response validation pending.

## Compressed ROM requirements
ZIP, 7z and gzip are first-class formats. Retain the original archive path for export; calculate both container fingerprints and supported internal ROM fingerprints using bounded streaming reads. Never extract onto the SD card. Multiple plausible members require explicit selection; do not silently select the first. Reject encrypted or unsupported archives with actionable errors. Enforce entry count, decompressed byte and processing limits, cancellation, and avoid following archive paths or links. Test corrupt archives, traversal names, oversized expansion and multiple ROM members. CHD/PBP are disc containers and require separate identification logic; preserve original files. RAR support deferred pending licensing and library review.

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

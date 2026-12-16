# Retroloom desktop design

The list and gallery are two views of one library. Preserve the active system, search, checked games, focused game and inspector on a view change. A row click inspects a game. Its checkbox adds it to the batch. Show checked games hidden by filters and exclude them from writes.

## Layout

- Keep the library picker, rescan, account status and settings in the top bar. Windows integrates the window controls. Linux and macOS retain native decorations.
- Use the left rail for library scopes and system counts. Keep **Eject card** separate at the bottom.
- Put the title, count, preview and primary scrape action above search, filter and the list/gallery switch. At narrow widths shorten button labels and retain tooltips.
- List rows are 66 points tall. Show the title over the filename, then the system, last scrape outcome and cover availability. Gallery tiles fit the whole cover with a title and system below. Missing artwork uses a cartridge outline.
- Keep the inspector on the right, with a large media preview, tabs, game name, system and year, then a readable description and key facts. Keep **Review game** reachable while the content scrolls. Use the full record for long descriptions, media paths and extra metadata.
- Report progress in the footer. The API log expands upward. Errors and missing files use text and icons as well as color.

## Visual language

Use the shared styles in `src/theme.rs`. Dark mode uses a navy library surface (#0C121B), lighter panels (#101722), cool secondary text (#A4B7CE) and mint (#5DF3CB) for primary actions, focus and selection. Light mode uses a white library, pale side panels and dark teal accents. Keep artwork at its original aspect ratio. Use Open Sans for text and the bundled Lucide subset for icons. Body text is 15 points. Use bold for headings, game titles and primary actions.

Use the synthetic gallery in `docs/Retroloom-Gallery.zip` to check layout changes. Test both views, a missing cover, multi-selection, the full record, light mode and a narrow window.

# Retroloom desktop design

The list and gallery are two views of one library. Preserve the active system, search, checked games, focused game and inspector on a view change. A row click inspects a game. Its checkbox adds it to the batch. Show checked games hidden by filters and exclude them from writes.

## Layout

- Keep the library picker, rescan, account status and settings in the top bar. Every top bar button shows the hover background: the folder, rescan, ScreenScraper, Settings and window controls (frame hidden until hovered). Once a library has been opened, the folder button opens a menu with up to eight recent libraries (the current one selected), **Open folder…** and **Clear recent libraries**; with none it opens the folder picker directly. The last library opens at startup; a missing folder only shows a status message. Rotate the refresh icon during scans and scrapes. Windows integrates the window controls. Linux and macOS retain native decorations.
- Use the left rail for library scopes and system counts.
- Put the title, count, preview and primary scrape action above search, filter and the list/gallery switch. At narrow widths shorten button labels and retain tooltips.
- List rows are 66 points tall. Show the title over the filename, then the system, last scrape outcome and cover availability. Gallery tiles fit the whole cover with a title and system below. Missing artwork uses a cartridge outline.
- Keep the inspector on the right, with a large media preview, tabs, game name, system and year, then a readable description and key facts. Keep **Review game** reachable while the content scrolls. Use the full record for long descriptions, media paths and extra metadata. Expose horizontal resizing at the left edge and vertical media resizing below the preview. Keep the **Show game details** tab on the right when hidden.
- Keep MP4 playback within the Video tab. Playback starts when the tab opens and again for each game selected on it. A tab the user picked stays across game changes; a tab chosen automatically for a missing cover goes back to Cover. Show elapsed time and transport controls under the picture. Stop when leaving the tab or hiding details. Explain preview scope, API quota and the absence of writes before starting a preview.
- Report progress in the footer. The API log slides up from the footer and back down (egui's 0.2 s ease-out). Errors and missing files use text and icons as well as color.
- Settings is a fixed-size window with no egui title bar: a bold "Settings" heading, a close icon on the right (Esc also closes) and the tabs below. Its content scrolls inside.

## Visual language

Use the shared styles in `src/theme.rs`. Keep widget stroke widths whole pixels (1 px hover and press, 2 px focus). egui rounds the margin it trades for a stroke, so a fractional width shifts the layout on hover. `theme::tests` checks this. Custom-painted hover states must use `Ui::rect_contains_pointer`, which respects windows above them, never a raw pointer position. Dark mode uses a navy library surface (#0C121B), lighter panels (#101722), cool secondary text (#A4B7CE) and mint (#5DF3CB) for primary actions, focus and selection. Light mode uses a white library, pale side panels and dark teal accents. Keep artwork at its original aspect ratio. Use Open Sans for text and the bundled Lucide subset for icons. Body text is 15 points. Use bold for headings, game titles and primary actions.

Use the synthetic gallery in `docs/Retroloom-Gallery.zip` to check layout changes. Test both views, a missing cover, multi-selection, the full record, light mode and a narrow window.

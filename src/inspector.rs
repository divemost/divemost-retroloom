use super::*;
use artwork::TABS;
use shell::system_name;

fn field(ui: &mut Ui, name: &str, value: &str) {
    ui.horizontal_top(|ui| {
        let w = (ui.available_width() * 0.38).clamp(78., 178.);
        ui.allocate_ui(vec2(w, 19.), |ui| {
            ui.set_width(w);
            ui.label(RichText::new(name).weak().size(14.));
        });
        ui.add(Label::new(value).wrap().selectable(true));
    });
}
fn label(row: &Row, key: &str) -> String {
    match key {
        "releasedate" => library_view::display(row, Field::Released),
        "rating" => library_view::display(row, Field::Rating),
        _ => row.meta.get(key).filter(|s| !s.trim().is_empty()).cloned(),
    }
    .unwrap_or_else(|| "—".to_string())
}

const STANDARD: [(&str, &str); 7] = [
    ("name", "Title"),
    ("releasedate", "Release date"),
    ("genre", "Genre"),
    ("players", "Players"),
    ("publisher", "Publisher"),
    ("developer", "Developer"),
    ("rating", "Rating"),
];

fn description(ui: &mut Ui, row: &Row) {
    ui.label(title("Description", 15.));
    if let Some(desc) = row.meta.get("desc").filter(|d| !d.trim().is_empty()) {
        ui.add(
            Label::new(RichText::new(desc).size(14.))
                .wrap()
                .selectable(true),
        );
    } else {
        ui.weak("No description saved.");
    }
}

fn metadata(ui: &mut Ui, row: &Row) {
    use retroloom::metadata::CATALOGUE;
    ui.label(title(row.name(), 22.));
    ui.weak(&row.filename);
    ui.separator();
    description(ui, row);
    ui.add_space(6.);
    ui.heading("Game");
    field(ui, "System", &system_name(&row.rom.system));
    field(ui, "ROM path", &label(row, "path"));
    for (tag, name) in STANDARD {
        field(ui, name, &label(row, tag));
    }
    if let Some(raw) = row.meta.get("rating") {
        field(ui, "Stored rating", raw);
    }
    ui.separator();
    ui.heading("ScreenScraper");
    field(ui, "Last scrape (UTC)", &label(row, "scrap:ScreenScraper"));
    for &(tag, name, _) in CATALOGUE {
        if let Some(value) = row.meta.get(tag) {
            field(ui, name, value);
        }
    }
    ui.separator();
    ui.heading("Media");
    for (name, tag) in TABS {
        field(ui, name, &label(row, tag));
    }
    let mut other = row
        .meta
        .iter()
        .filter(|(k, _)| {
            !matches!(k.as_str(), "desc" | "scrap:ScreenScraper" | "path")
                && !STANDARD.iter().any(|(t, _)| t == k)
                && !TABS.iter().any(|(_, t)| t == k)
                && !CATALOGUE.iter().any(|(t, _, _)| t == k)
        })
        .collect::<Vec<_>>();
    other.sort_by_key(|(k, _)| *k);
    if !other.is_empty() {
        ui.separator();
        ui.heading("Other gamelist fields");
    }
    for (key, value) in other {
        field(ui, key, value);
    }
}

impl Desktop {
    pub fn inspector(&mut self, ui: &mut Ui, w: f32, ready: bool) {
        if self.collapsed {
            Panel::right("details_rail")
                .exact_size(46.)
                .resizable(false)
                .frame(Frame::new().fill(ui.visuals().panel_fill).inner_margin(5))
                .show(ui, |ui| {
                    let (r, response) = ui.allocate_exact_size(vec2(36., 184.), Sense::click());
                    response.widget_info(|| {
                        WidgetInfo::labeled(Role::Button, true, "Show game details")
                    });
                    if response.hovered() || response.has_focus() {
                        ui.painter()
                            .rect_filled(r, 5., ui.visuals().widgets.hovered.weak_bg_fill);
                    }
                    glyph(
                        ui,
                        Rect::from_min_size(r.min, vec2(36., 36.)),
                        ic::CHEVRON_LEFT,
                        20.,
                        accent(ui),
                    );
                    rotated(
                        ui,
                        r.center() + vec2(0., 15.),
                        "Show game details",
                        bold(14.),
                        ui.visuals().text_color(),
                        std::f32::consts::FRAC_PI_2,
                    );
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.collapsed = false;
                    }
                });
            return;
        }
        let max_width = (ui.available_width() - 440.).max(246.);
        Panel::right("resizable_details")
            .default_size((w * 0.268).clamp(246., 470.))
            .size_range(246. ..=max_width)
            .resizable(true)
            .frame(
                Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(if w >= 1180. { 16 } else { 11 }),
            )
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let handle = Rect::from_center_size(
                    pos2(
                        ui.max_rect().left() - if w >= 1180. { 16. } else { 11. },
                        ui.max_rect().center().y,
                    ),
                    vec2(4., 40.),
                );
                ui.painter()
                    .with_clip_rect(ui.ctx().content_rect())
                    .rect_filled(handle, 2., ui.visuals().weak_text_color());
                ui.horizontal(|ui| {
                    ui.label(title("Game details", if w > 1260. { 23. } else { 19. }));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                Button::new(("Hide", icon(ic::CHEVRON_RIGHT)))
                                    .frame_when_inactive(false),
                            )
                            .on_hover_text("Hide game details")
                            .clicked()
                        {
                            self.collapsed = true;
                        }
                    });
                });
                let Some(i) = self.selected else {
                    ui.weak("Select a game to see its details.");
                    return;
                };
                let max_height = (ui.available_height() - 110.).max(125.);
                ScrollArea::vertical()
                    .id_salt(("details", i))
                    .max_height((ui.available_height() - 46.).max(60.))
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        self.detail_content(ui, i, max_height, ready);
                    });
                if ui
                    .add_sized(
                        [ui.available_width(), 38.],
                        Button::new(title("Review game", 15.)).stroke(outline(ui)),
                    )
                    .clicked()
                {
                    self.review = true;
                }
            });
    }
    fn detail_content(&mut self, ui: &mut Ui, i: usize, max_height: f32, ready: bool) {
        let width = ui.available_width();
        let row = &self.rows[i];
        let rom = row.rom.clone();
        let cover = self.art.cover(i);
        let missing = matches!(cover, Art::Missing | Art::Unreadable);
        let automatic = (max_height * 0.49).min(if missing { width * 0.73 } else { width });
        let height = self
            .prefs
            .media_height
            .unwrap_or(automatic)
            .clamp(120., max_height);
        let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let mut external = false;
        if self.tab == 3 {
            if let Some(key) = row.asset(3) {
                external = player::show(ui, r, &mut self.player, &self.root, &rom, key, ready);
            } else {
                browser::placeholder(ui, r, "No video", false);
            }
        } else {
            match self.art.texture(&self.root, row, i, self.tab, true) {
                Ok(tex) => browser::picture(ui, &tex, r, false),
                Err(state) => {
                    let label = match state {
                        Art::Unreadable => "Cannot open image",
                        Art::Missing if self.tab == 0 => "Cover missing",
                        _ => "No image",
                    };
                    browser::placeholder(ui, r, label, state == Art::Checking);
                }
            }
        }
        let (bar, drag) = ui.allocate_exact_size(vec2(width, 8.), Sense::click_and_drag());
        let drag = drag
            .on_hover_cursor(CursorIcon::ResizeVertical)
            .on_hover_text("Drag to resize artwork and video. Double-click to reset.");
        let color = if drag.hovered() || drag.dragged() {
            accent(ui)
        } else {
            ui.visuals().weak_text_color()
        };
        ui.painter().rect_filled(
            Rect::from_center_size(bar.center(), vec2(42., 4.)),
            2.,
            color,
        );
        if drag.double_clicked() {
            self.prefs.media_height = None;
        } else if drag.dragged() {
            self.prefs.media_height = Some((height + drag.drag_delta().y).clamp(120., max_height));
        }
        let (tabs, _) = ui.allocate_exact_size(vec2(width, 33.), Sense::hover());
        ui.painter().hline(tabs.x_range(), tabs.bottom(), rule(ui));
        let extra = row.asset(4).is_some() || row.asset(5).is_some();
        let span = tabs.width() - if extra { 29. } else { 0. };
        let breaks = [0., 0.26, 0.61, 0.8, 1.];
        for (t, (name, _)) in TABS.iter().take(4).enumerate() {
            let rect = area(tabs, breaks[t] * span, (breaks[t + 1] - breaks[t]) * span);
            let active = t == self.tab;
            let response = ui
                .interact(rect, ui.scope_id().with(("tab", t)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, *name));
            if response.clicked() {
                self.tab = t;
                self.auto_tab = false;
                self.picked_tab = true;
            }
            let col = if active || response.hovered() {
                accent(ui)
            } else {
                ui.visuals().text_color()
            };
            let warn = t == 0 && missing && width >= 270.;
            if warn {
                glyph(
                    ui,
                    area(rect, 0., 18.),
                    ic::TRIANGLE_ALERT,
                    15.,
                    ui.visuals().warn_fg_color,
                );
            }
            let font = if width < 260. {
                11.
            } else if width < 310. {
                13.
            } else {
                14.
            };
            text(
                ui,
                if warn {
                    area(rect, 18., rect.width() - 18.)
                } else {
                    rect
                },
                name,
                if active {
                    bold(font)
                } else {
                    FontId::proportional(font)
                },
                col,
                Align::Center,
            );
            if active || response.has_focus() {
                ui.painter().hline(
                    rect.shrink(5.).x_range(),
                    rect.bottom(),
                    Stroke::new(3., accent(ui)),
                );
            }
        }
        if extra {
            let b = ui.place(area(tabs, span, 29.), Button::new("•••").frame(false));
            Popup::menu(&b).show(|ui| {
                for (n, (label, _)) in TABS.iter().enumerate().skip(4) {
                    if ui.selectable_label(self.tab == n, *label).clicked() {
                        self.tab = n;
                        self.auto_tab = false;
                        self.picked_tab = true;
                    }
                }
            });
            if self.tab >= 4 {
                ui.weak(TABS[self.tab].0);
            }
        }
        ui.add_space(4.);
        ui.label(title(row.name(), if width < 285. { 19. } else { 22. }));
        let date = library_view::display(row, Field::Released);
        let mut subtitle = system_name(&rom.system);
        if let Some(year) = date.as_deref().and_then(|d| d.get(..4)) {
            subtitle.push_str(&format!("  ·  {year}"));
        }
        ui.weak(subtitle);
        if missing {
            ui.separator();
            let (headline, reason) = if cover == Art::Unreadable {
                (
                    "Cover needs review",
                    "The linked image is unreadable or outside the system folder.",
                )
            } else if row.asset(0).is_some() {
                (
                    "Cover file missing",
                    "The gamelist points to a file that isn’t on this card.",
                )
            } else {
                ("Cover missing", "There is no cover linked to this game.")
            };
            ui.horizontal_wrapped(|ui| {
                let color = ui.visuals().warn_fg_color;
                ui.label(icon(ic::TRIANGLE_ALERT).color(color));
                ui.label(title(headline, 16.).color(color));
            });
            ui.label(reason);
            ui.add_enabled_ui(ready, |ui| {
                if ui
                    .add_sized(
                        [width, 38.],
                        action(
                            ic::SEARCH,
                            if cover == Art::Unreadable {
                                "Find another cover"
                            } else {
                                "Find missing cover"
                            },
                        ),
                    )
                    .clicked()
                {
                    self.repair = Some(Repair::Find(rom.clone()));
                }
                if ui
                    .add_sized(
                        [width, 36.],
                        Button::new((icon(ic::FILE_IMAGE), "Choose local image"))
                            .stroke(outline(ui)),
                    )
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Cover image", &["png", "jpg", "jpeg"])
                        .pick_file()
                {
                    self.repair = Some(Repair::Import(rom.clone(), path));
                }
            });
            ui.weak("Other media and metadata stay unchanged.");
        }
        ui.separator();
        description(ui, row);
        ui.add_space(3.);
        for (tag, name) in &STANDARD[2..] {
            field(ui, name, &label(row, tag));
        }
        ui.separator();
        let (sym, run) = self.last_run(i);
        if run != "Idle" {
            ui.horizontal(|ui| {
                let color = match run {
                    "Saved" => success_color(ui.visuals()),
                    "Failed" => ui.visuals().error_fg_color,
                    _ => ui.visuals().weak_text_color(),
                };
                if run == "Working" {
                    ui.spinner();
                } else {
                    ui.label(icon(sym).color(color));
                }
                ui.label(if run == "Saved" {
                    "Saved to library"
                } else {
                    run
                });
            });
            if let Some(s) = self.status.get(&rom.path)
                && s != &row.title
            {
                ui.weak(s);
            }
            if run == "Failed" && ui.link("View API log").clicked() {
                self.activity.open = true;
            }
        }
        self.choices(ui, &rom);
        if external && ready {
            self.play_video(i)
        }
    }

    fn choices(&mut self, ui: &mut Ui, rom: &Rom) {
        let width = ui.available_width();
        if let Some(choices) = self.members.get(&rom.path) {
            ui.weak("Archive member");
            let choice = self
                .prefs
                .options
                .choices
                .entry(rom.path.clone())
                .or_default();
            ComboBox::from_id_salt("member")
                .width(width)
                .selected_text(if choice.is_empty() {
                    "Choose ROM"
                } else {
                    choice.as_str()
                })
                .show_ui(ui, |ui| {
                    for name in choices {
                        if ui.selectable_value(choice, name.clone(), name).changed() {
                            self.prefs.options.matches.remove(&rom.path);
                            self.matches.remove(&rom.path);
                        }
                    }
                });
            ui.add_space(10.);
        }
        if let Some(names) = self.matches.get(&rom.path) {
            ui.weak("Provider match");
            let choice = self
                .prefs
                .options
                .matches
                .entry(rom.path.clone())
                .or_default();
            ComboBox::from_id_salt("provider_match")
                .width(width)
                .selected_text(if choice.is_empty() {
                    "Choose match"
                } else {
                    choice.as_str()
                })
                .show_ui(ui, |ui| {
                    for name in names {
                        ui.selectable_value(choice, name.clone(), name);
                    }
                });
            ui.add_space(10.);
        }
    }
    fn play_video(&mut self, i: usize) {
        let Some(key) = self.rows[i].asset(3).map(str::to_owned) else {
            return;
        };
        let root = self.root.clone();
        let rom = self.rows[i].rom.clone();
        self.start("Checking video…", move |_, ctl| {
            let (path, _) = player::checked_file(&root, &rom, &key)?;
            if ctl.stopped() {
                return Ok("Cancelled".into());
            }
            open_external(&path)?;
            Ok("Opened the system video player".into())
        });
    }

    fn import(&mut self, rom: Rom, file: PathBuf) {
        let root = self.root.clone();
        let aliases = self.prefs.aliases.clone();
        let mut backups = self.prefs.options.backups();
        backups.dir = self.backup_folder();
        self.start("Adding cover…", move |tx, ctl| {
            let bytes = artwork::read_file(&file, 16 << 20)?;
            let backup = engine::import_cover(&root, &rom, &bytes, &backups, &ctl)
                .map_err(|e| e.to_string())?;
            let _ = tx.send(Message::Update(Event::Saved(root.clone(), backup)));
            let (root, rows) = library(root, aliases, &ctl)?;
            let _ = tx.send(Message::Library(root, rows));
            Ok("Cover saved · Other media and metadata unchanged".into())
        });
    }

    pub fn dialogs(&mut self, ctx: &Context, ready: bool) {
        if self.review
            && let Some(i) = self.selected
        {
            let mut open = true;
            let mut action = None;
            let row = &self.rows[i];
            Window::new("Review game")
                .open(&mut open)
                .default_pos(ctx.content_rect().center() - vec2(280., 292.))
                .collapsible(false)
                .default_size([560., 585.])
                .show(ctx, |ui| {
                    ui.add_enabled_ui(ready, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui.add(primary("Scrape game")).clicked() {
                                action = Some(false);
                            }
                            if ui.button("Preview changes").clicked() {
                                action = Some(true);
                            }
                            let refresh = ui.button("Refresh metadata").on_hover_text(
                                "Update catalogue fields, even if already scraped. Keep existing media.",
                            );
                            if refresh.clicked() {
                                self.metadata_refresh = true;
                                action = Some(false);
                            }
                        });
                    });
                    ui.separator();
                    ScrollArea::vertical()
                        .id_salt(i)
                        .auto_shrink(false)
                        .show(ui, |ui| metadata(ui, row));
                });
            self.review = open;
            if let Some(preview) = action {
                self.review = false;
                let games = vec![row.rom.clone()];
                if preview {
                    self.preview_request = Some(games)
                } else {
                    self.confirm = Some(games)
                }
            }
        }
        if let Some(repair) = &self.repair {
            let mut proceed = false;
            let mut cancel = false;
            let (rom, what) = match repair {
                Repair::Find(r) => (
                    r,
                    "Look up the game and download its 2D cover from ScreenScraper. This uses API quota.",
                ),
                Repair::Import(r, _) => (
                    r,
                    "Copy the selected image into this system’s images folder.",
                ),
            };
            Window::new("Save cover?")
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.set_width(390.);
                    ui.strong(rom.path.file_name().unwrap_or_default().to_string_lossy());
                    ui.label(what);
                    if let Repair::Import(_, file) = repair {
                        ui.weak(file.display().to_string());
                    }
                    ui.label("Only the cover reference changes. Existing gamelists are backed up.");
                    ui.horizontal(|ui| {
                        cancel = ui.button("Cancel").clicked();
                        proceed = ui.add(primary("Save cover")).clicked();
                    });
                });
            if cancel {
                self.repair = None
            }
            if proceed {
                match self.repair.take().unwrap() {
                    Repair::Find(rom) => self.scrape(vec![rom], false, true),
                    Repair::Import(rom, file) => self.import(rom, file),
                }
            }
        }
    }
}

pub(crate) fn open_external(path: &std::path::Path) -> Result<(), String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    let command = "explorer.exe";
    #[cfg(target_os = "macos")]
    let command = "open";
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let command = "xdg-open";
    let mut process = std::process::Command::new(command);
    // Explorer splits its arguments at commas unless the path is quoted, and the
    // standard library only quotes paths with spaces. Windows paths can't contain `"`.
    #[cfg(target_os = "windows")]
    std::os::windows::process::CommandExt::raw_arg(&mut process, format!("\"{}\"", path.display()));
    #[cfg(not(target_os = "windows"))]
    process.arg(path);
    process.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

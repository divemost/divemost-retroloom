#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod instance;
mod library_view;
mod log_panel;
use eframe::egui::*;
use library_view::Field;
use retroloom::{
    engine::{self, Control, Event, Options, Policy, ScreenScraper},
    gamelist, media,
    metadata::MediaKind,
    roms::{self, Rom},
    screenscraper::{Client, Credentials},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
    time::Duration,
};

const ACCENT: Color32 = Color32::from_rgb(15, 111, 97);
fn primary(text: impl Into<String>) -> Button<'static> {
    Button::new(RichText::new(text.into()).color(Color32::WHITE).strong())
        .fill(ACCENT)
        .min_size(vec2(0., 30.))
}
#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
struct Preferences {
    options: Options,
    theme: ThemePreference,
    aliases: String,
    sort: Field,
    descending: bool,
}

/// Where a game stands in the current scrape or preview.
#[derive(Clone, Copy, PartialEq)]
enum RowState {
    Working,
    /// Prepared, but its system's gamelist.xml isn't written (yet, or at all in a preview).
    Prepared,
    Saved,
    Failed,
}

/// Success green, tuned per theme for contrast against the list background.
fn success_color(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(112, 214, 145)
    } else {
        Color32::from_rgb(24, 122, 64)
    }
}

/// A 16 px status mark: spinner, check or cross, drawn rather than typed so it
/// stays crisp at any scale. Empty space keeps rows aligned when there's no state.
fn status_icon(ui: &mut Ui, state: Option<RowState>, busy: bool, preview: bool) {
    let (rect, response) = ui.allocate_exact_size(vec2(16., 16.), Sense::hover());
    let Some(state) = state else { return };
    let visuals = ui.visuals().clone();
    let at = |x: f32, y: f32| rect.min + vec2(x * rect.width(), y * rect.height());
    let painter = ui.painter();
    match state {
        RowState::Working if busy => Spinner::new().size(14.).paint_at(ui, rect),
        RowState::Working => {}
        RowState::Prepared | RowState::Saved => {
            let color = if state == RowState::Saved {
                success_color(&visuals)
            } else {
                visuals.weak_text_color()
            };
            painter.add(Shape::line(
                vec![at(0.18, 0.54), at(0.42, 0.76), at(0.84, 0.28)],
                Stroke::new(2.2, color),
            ));
        }
        RowState::Failed => {
            let stroke = Stroke::new(2.2, visuals.error_fg_color);
            painter.line_segment([at(0.24, 0.24), at(0.76, 0.76)], stroke);
            painter.line_segment([at(0.76, 0.24), at(0.24, 0.76)], stroke);
        }
    }
    response.on_hover_text(match state {
        RowState::Working => "Working on this game",
        RowState::Prepared if preview => "Prepared in a preview. Nothing was written",
        RowState::Prepared => "Prepared. Not written to gamelist.xml yet",
        RowState::Saved => "Saved to gamelist.xml",
        RowState::Failed => "Couldn't complete. The status text says why",
    });
}

struct Row {
    rom: Rom,
    filename: String,
    title: String,
    /// Artwork references from `gamelist.xml`, best first. Checked only when shown.
    art: Vec<String>,
    /// Ticked for "Scrape selected". Kept across rescans by path.
    ticked: bool,
    /// Scraped `gamelist.xml` fields by tag (see `library_view::TAGS`).
    meta: HashMap<&'static str, String>,
}
enum Message {
    Library(PathBuf, Vec<Row>),
    Update(Event),
    Done(String),
    Artwork(PathBuf, ColorImage),
    AccountSaved,
}
#[derive(Default)]
struct Desktop {
    logo: Option<TextureHandle>,
    prefs: Preferences,
    account: Credentials,
    settings: bool,
    settings_tab: usize,
    activity: log_panel::LogPanel,
    root: PathBuf,
    rows: Vec<Row>,
    system: String,
    query: String,
    selected: Option<usize>,
    status: HashMap<PathBuf, String>,
    errors: HashSet<PathBuf>,
    members: HashMap<PathBuf, Vec<String>>,
    matches: HashMap<PathBuf, Vec<String>>,
    control: Arc<Control>,
    job: Option<mpsc::Receiver<Message>>,
    info: String,
    preview: String,
    texture: Option<TextureHandle>,
    total: usize,
    started: HashSet<PathBuf>,
    backups: Vec<PathBuf>,
    confirm: Option<Vec<Rom>>,
    progress: HashMap<PathBuf, RowState>,
    current: Option<PathBuf>,
    previewing: bool,
    /// Where a Shift-click range starts (a row index).
    anchor: Option<usize>,
    /// Games per system for the sidebar, counted once per scan.
    systems: Vec<(String, usize)>,
    filter: Option<(Field, Option<String>)>,
    /// Bumped whenever `rows` is replaced, so the cached view knows to rebuild.
    generation: u64,
    view: Vec<usize>,
    view_key: Option<ViewKey>,
}

/// Everything the visible, sorted list depends on.
#[derive(Clone, PartialEq)]
struct ViewKey {
    generation: u64,
    system: String,
    query: String,
    filter: Option<(Field, Option<String>)>,
    sort: Field,
    descending: bool,
}
fn library(
    mut root: PathBuf,
    aliases: String,
    ctl: &Control,
) -> Result<(PathBuf, Vec<Row>), String> {
    if root.join("roms").is_dir() {
        root.push("roms")
    }
    let mut map = BTreeMap::new();
    for pair in aliases.split(',').filter(|v| !v.trim().is_empty()) {
        let (a, b) = pair
            .split_once('=')
            .ok_or("Use folder=system for aliases")?;
        map.insert(a.trim().to_lowercase(), b.trim().to_lowercase());
    }
    let roms = roms::discover(&root, &map, &ctl.stop).map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    let mut last = PathBuf::new();
    let mut index = gamelist::Index::new();
    for rom in roms {
        roms::check_cancel(&ctl.stop).map_err(|e| e.to_string())?;
        // `discover` just checked these paths, so skip the per-file checks here.
        let (dir, key) = engine::locate(&root, &rom).map_err(|e| e.to_string())?;
        if dir != last {
            let folder = dir.file_name().and_then(|f| f.to_str());
            index = gamelist::read(&dir)
                .and_then(|v| {
                    v.as_deref()
                        .map(|xml| gamelist::index_in(xml, folder))
                        .transpose()
                })
                .map_err(|e| format!("{} · {e}", dir.display()))?
                .unwrap_or_default();
            last = dir.clone();
        }
        let fields = index.get(&key);
        let title = fields
            .and_then(|m| m.get("name"))
            .cloned()
            .unwrap_or_default();
        let art = fields
            .map(|m| {
                ["thumbnail", "image", "boxart", "marquee"]
                    .iter()
                    .filter_map(|k| m.get(*k).filter(|p| !p.is_empty()).cloned())
                    .collect()
            })
            .unwrap_or_default();
        let meta = fields
            .map(|m| {
                library_view::TAGS
                    .iter()
                    .filter_map(|tag| Some((*tag, m.get(*tag)?.clone())))
                    .collect()
            })
            .unwrap_or_default();
        rows.push(Row {
            rom,
            filename: key[2..].to_string(),
            title,
            art,
            meta,
            ticked: false,
        });
    }
    Ok((root, rows))
}

/// Rows in `system` (all when empty) matching the search, before the value filter.
fn searched(rows: &[Row], system: &str, query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    rows.iter()
        .enumerate()
        .filter(|(_, r)| {
            (system.is_empty() || r.rom.system == system) && library_view::search(r, &query)
        })
        .map(|(i, _)| i)
        .collect()
}

/// A 14 px tick box: empty, ticked (`Some(true)`) or partly ticked (`None`).
fn tick_box(ui: &Ui, rect: Rect, state: Option<bool>) {
    let visuals = ui.visuals();
    let rect = Rect::from_center_size(rect.center(), vec2(14., 14.));
    let painter = ui.painter();
    if state == Some(false) {
        painter.rect(
            rect,
            3.,
            visuals.extreme_bg_color,
            Stroke::new(1.3, visuals.weak_text_color()),
            StrokeKind::Inside,
        );
        return;
    }
    painter.rect_filled(rect, 3., ACCENT);
    let at = |x: f32, y: f32| rect.min + vec2(x * rect.width(), y * rect.height());
    let stroke = Stroke::new(2., Color32::WHITE);
    if state.is_none() {
        painter.line_segment([at(0.25, 0.5), at(0.75, 0.5)], stroke);
    } else {
        painter.add(Shape::line(
            vec![at(0.22, 0.52), at(0.42, 0.72), at(0.8, 0.3)],
            stroke,
        ));
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "game" } else { "games" }
}

/// The first artwork file of a row that exists inside its system folder.
fn artwork(root: &std::path::Path, rom: &Rom, art: &[String]) -> Option<PathBuf> {
    let (dir, _) = engine::locate(root, rom).ok()?;
    art.iter()
        .find(|key| engine::contained(&dir, key))
        .map(|key| dir.join(key))
}

fn saved_account(ctl: &Control) -> Result<(Credentials, Client), String> {
    let credentials = Credentials::load().map_err(|e| {
        ctl.log
            .error("Cannot load saved account. Check Settings and your system keyring.");
        e.to_string()
    })?;
    let client = Client::with_log(ctl.log.clone()).map_err(|e| {
        ctl.log.error("Could not start the HTTP client.");
        e.to_string()
    })?;
    Ok((credentials, client))
}

impl Desktop {
    fn start(
        &mut self,
        info: &str,
        work: impl FnOnce(mpsc::SyncSender<Message>, Arc<Control>) -> Result<String, String>
        + Send
        + 'static,
    ) {
        if self.job.is_some() {
            return;
        }
        self.info = info.into();
        self.control = Arc::new(Control {
            log: self.activity.log.clone(),
            ..Default::default()
        });
        let ctl = self.control.clone();
        let (tx, rx) = mpsc::sync_channel(128);
        self.job = Some(rx);
        std::thread::spawn(move || {
            let text = work(tx.clone(), ctl).unwrap_or_else(|e| format!("Stopped · {e}"));
            let _ = tx.send(Message::Done(text));
        });
    }
    fn scan(&mut self, root: PathBuf) {
        let aliases = self.prefs.aliases.clone();
        self.start("Reading library…", move |tx, ctl| {
            let (root, rows) = library(root, aliases, &ctl)?;
            let count = rows.len();
            let _ = tx.send(Message::Library(root, rows));
            Ok(format!("{count} files found"))
        });
    }
    fn scrape(&mut self, games: Vec<Rom>, preview: bool) {
        if games.is_empty() {
            return;
        }
        self.total = games.len();
        self.started.clear();
        self.progress.clear();
        self.current = None;
        self.previewing = preview;
        self.preview.clear();
        self.backups.clear();
        let root = self.root.clone();
        let mut opt = self.prefs.options.clone();
        opt.preview = preview;
        let aliases = self.prefs.aliases.clone();
        self.start("Checking ScreenScraper account…", move |tx, ctl| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            ctl.log.note(if preview {
                "Starting preview."
            } else {
                "Starting scrape."
            });
            ctl.log.note(if opt.filename_fallback {
                "Filename fallback enabled."
            } else {
                "Filename fallback disabled."
            });
            let (credentials, client) = saved_account(&ctl)?;
            runtime.block_on(async {
                ctl.interruptible(client.authenticate(&credentials))
                    .await
                    .ok_or("Cancelled")?
                    .map_err(|e| e.to_string())?;
                let result = engine::run(
                    &root,
                    &games,
                    &ScreenScraper(&client, &credentials),
                    &opt,
                    &ctl,
                    |event| {
                        let _ = tx.send(Message::Update(event));
                    },
                )
                .await
                .map_err(|e| {
                    ctl.log
                        .error("Library processing stopped. Check the status bar.");
                    e.to_string()
                })?;
                ctl.log.note(if result.cancelled {
                    "Cancelled."
                } else if result.blocked {
                    "Stopped by provider."
                } else if result.failed > 0 {
                    "Finished with errors."
                } else {
                    "Finished."
                });
                if result.systems_written > 0 && !ctl.stopped() {
                    let (root, rows) = library(root, aliases, &ctl)?;
                    let _ = tx.send(Message::Library(root, rows));
                }
                let state = if result.cancelled {
                    "Cancelled"
                } else if result.blocked {
                    "Provider stopped"
                } else if preview {
                    "Preview only"
                } else {
                    "Finished"
                };
                Ok(format!(
                    "{state} · {} prepared · {} skipped · {} failed · {} systems written",
                    result.prepared, result.skipped, result.failed, result.systems_written
                ))
            })
        })
    }
    /// The visible rows in display order, rebuilt only when an input changes.
    fn refresh_view(&mut self) {
        let key = ViewKey {
            generation: self.generation,
            system: self.system.clone(),
            query: self.query.clone(),
            filter: self.filter.clone(),
            sort: self.prefs.sort,
            descending: self.prefs.descending,
        };
        if self.view_key.as_ref() == Some(&key) {
            return;
        }
        let mut view = searched(&self.rows, &self.system, &self.query);
        if let Some((field, Some(value))) = &self.filter {
            view.retain(|&i| {
                library_view::filter_value(&self.rows[i], *field).as_ref() == Some(value)
            });
        }
        library_view::sort(&mut view, &self.rows, key.sort, key.descending);
        self.view = view;
        self.view_key = Some(key);
    }
    fn ticked(&self) -> usize {
        self.rows.iter().filter(|r| r.ticked).count()
    }
    fn untick_all(&mut self) {
        for row in &mut self.rows {
            row.ticked = false;
        }
    }
    /// The ticked games and what you can do with them, above the game details.
    fn selection_summary(&mut self, ui: &mut Ui, chosen: &[usize], ready: bool) {
        let hidden = self.ticked().saturating_sub(chosen.len());
        let mut action = None;
        Frame::new()
            .fill(ACCENT.gamma_multiply(0.12))
            .stroke(Stroke::new(1., ACCENT.gamma_multiply(0.5)))
            .corner_radius(10)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!("{} games selected", chosen.len()))
                        .size(16.)
                        .strong(),
                );
                if hidden > 0 {
                    ui.weak(format!(
                        "{hidden} more ticked but hidden by the current view."
                    ));
                }
                ui.add_space(6.);
                for &i in chosen.iter().take(6) {
                    let row = &self.rows[i];
                    let name = if row.title.is_empty() {
                        &row.filename
                    } else {
                        &row.title
                    };
                    ui.add(Label::new(name.as_str()).truncate());
                }
                if chosen.len() > 6 {
                    ui.weak(format!("and {} more", chosen.len() - 6));
                }
                ui.add_space(8.);
                let width = ui.available_width();
                let n = chosen.len();
                if ui
                    .add_enabled(
                        ready,
                        primary(format!("Scrape {n} selected")).min_size(vec2(width, 34.)),
                    )
                    .clicked()
                {
                    action = Some(false);
                }
                if ui
                    .add_enabled(
                        ready,
                        Button::new(format!("Preview {n} selected")).min_size(vec2(width, 32.)),
                    )
                    .clicked()
                {
                    action = Some(true);
                }
                if ui
                    .add(
                        Button::new("Clear selection")
                            .frame(false)
                            .min_size(vec2(width, 26.)),
                    )
                    .clicked()
                {
                    self.untick_all();
                }
            });
        ui.add_space(16.);
        if let Some(preview) = action {
            let games = chosen.iter().map(|&i| self.rows[i].rom.clone()).collect();
            if preview {
                self.scrape(games, true)
            } else {
                self.confirm = Some(games)
            }
        }
    }
    fn select(&mut self, i: usize) {
        self.selected = Some(i);
        self.texture = None;
        let row = &self.rows[i];
        if !row.art.is_empty() {
            let text = self.info.clone();
            let (root, rom, art) = (self.root.clone(), row.rom.clone(), row.art.clone());
            self.start("Loading artwork…", move |tx, _| {
                let Some(path) = artwork(&root, &rom, &art) else {
                    return Ok(text);
                };
                let rom = rom.path;
                let mut data = Vec::new();
                std::fs::File::open(path)
                    .and_then(|f| f.take(16 * 1024 * 1024 + 1).read_to_end(&mut data))
                    .map_err(|e| e.to_string())?;
                let pixels = media::decode(&data)
                    .map_err(|_| "Unsupported artwork")?
                    .thumbnail(480, 600)
                    .into_rgba8();
                let _ = tx.send(Message::Artwork(
                    rom,
                    ColorImage::from_rgba_unmultiplied(
                        [pixels.width() as usize, pixels.height() as usize],
                        &pixels,
                    ),
                ));
                Ok(text)
            })
        }
    }
    fn poll(&mut self, ctx: &Context) {
        while let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(Message::Library(root, mut rows)) => {
                    if self.root != root {
                        self.status.clear();
                        self.errors.clear();
                        self.members.clear();
                        self.matches.clear();
                        self.prefs.options.matches.clear();
                        self.prefs.options.choices.clear();
                        self.system.clear();
                        self.query.clear();
                        self.filter = None;
                    } else {
                        let ticked: HashSet<&PathBuf> = self
                            .rows
                            .iter()
                            .filter(|r| r.ticked)
                            .map(|r| &r.rom.path)
                            .collect();
                        if !ticked.is_empty() {
                            for row in &mut rows {
                                row.ticked = ticked.contains(&row.rom.path);
                            }
                        }
                    }
                    let mut systems = BTreeMap::new();
                    for row in &rows {
                        *systems.entry(row.rom.system.as_str()).or_insert(0) += 1;
                    }
                    self.systems = systems
                        .into_iter()
                        .map(|(s, n)| (s.to_owned(), n))
                        .collect();
                    self.root = root;
                    self.rows = rows;
                    self.anchor = None;
                    self.generation += 1;
                    self.selected = None;
                    self.texture = None;
                }
                Ok(Message::Artwork(rom, image)) => {
                    if self.selected.is_some_and(|i| self.rows[i].rom.path == rom) {
                        self.texture = Some(ctx.load_texture("art", image, Default::default()))
                    }
                }
                Ok(Message::Update(e)) => match e {
                    Event::Progress(p, s) => {
                        self.info = s.clone();
                        self.started.insert(p.clone());
                        self.errors.remove(&p);
                        // A game that moved on without a result (skipped by policy)
                        // loses its spinner when the next one starts.
                        if self.current.as_ref() != Some(&p) {
                            if let Some(previous) = self.current.take()
                                && self.progress.get(&previous) == Some(&RowState::Working)
                            {
                                self.progress.remove(&previous);
                            }
                            self.current = Some(p.clone());
                        }
                        self.progress.insert(p.clone(), RowState::Working);
                        self.status.insert(p, s);
                    }
                    Event::Completed(p) => {
                        self.current = None;
                        self.progress.insert(p, RowState::Prepared);
                    }
                    Event::SystemDone(dir) => {
                        for (path, state) in &mut self.progress {
                            if *state == RowState::Prepared && path.starts_with(&dir) {
                                *state = RowState::Saved;
                            }
                        }
                    }
                    Event::Failed(p, s) => {
                        self.current = None;
                        self.progress.insert(p.clone(), RowState::Failed);
                        self.errors.insert(p.clone());
                        self.status.insert(p, s);
                    }
                    Event::Matches(p, names) => {
                        self.current = None;
                        self.progress.remove(&p);
                        self.matches.insert(p.clone(), names);
                        self.status.insert(p, "Select a provider match".into());
                    }
                    Event::Choose(p, names) => {
                        self.current = None;
                        self.progress.remove(&p);
                        self.members.insert(p.clone(), names);
                        self.status.insert(p, "Select a member".into());
                    }
                    Event::Preview(dir, xml) => {
                        if self.preview.len() < 256 * 1024 {
                            self.preview.push_str(&format!("{}\n", dir.display()));
                            self.preview.push_str(
                                &xml[..xml.floor_char_boundary(xml.len().min(256 * 1024))],
                            );
                            if self.preview.len() >= 256 * 1024 {
                                self.preview.push_str("\nPreview truncated at 256 KiB.");
                            }
                        }
                    }
                    Event::Saved(_, Some(path)) => self.backups.push(path),
                    _ => {}
                },
                Ok(Message::AccountSaved) => self.account = Credentials::default(),
                Ok(Message::Done(s)) => {
                    self.current = None;
                    self.progress.retain(|_, state| *state != RowState::Working);
                    self.info = s;
                    self.total = 0;
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.info = "Worker stopped unexpectedly".into();
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(70));
                    break;
                }
            }
        }
    }
    fn account_settings(&mut self, ui: &mut Ui) {
        ui.heading("ScreenScraper");
        ui.label("Use official developer credentials and a personal account.");
        Grid::new("account")
            .max_col_width(315.)
            .spacing([18., 8.])
            .show(ui, |ui| {
                for (name, value, password) in [
                    ("Developer ID", &mut self.account.developer_id, false),
                    (
                        "Developer password",
                        &mut self.account.developer_password,
                        true,
                    ),
                    ("Username", &mut self.account.username, false),
                    ("Password", &mut self.account.password, true),
                ] {
                    ui.label(name);
                    ui.add(
                        TextEdit::singleline(value)
                            .min_size(vec2(292., 28.))
                            .password(password)
                            .desired_width(300.),
                    );
                    ui.end_row();
                }
            });
        ui.add_enabled_ui(self.job.is_none(), |ui| {
            ui.horizontal(|ui| {
                if ui.add(primary("Save to keyring")).clicked() {
                    // Clear the fields only after a successful save, so a locked
                    // keyring or an empty field doesn't lose what was typed.
                    let c = self.account.clone();
                    self.start("Saving…", move |tx, _| {
                        c.save().map_err(|e| e.to_string())?;
                        let _ = tx.send(Message::AccountSaved);
                        Ok("Saved securely".into())
                    })
                }
                if ui.button("Test saved account").clicked() {
                    self.start("Connecting…", |_, ctl| {
                        ctl.log.note("Testing saved account.");
                        let (c, client) = saved_account(&ctl)?;
                        tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                            .map_err(|e| e.to_string())?
                            .block_on(ctl.interruptible(client.authenticate(&c)))
                            .ok_or("Cancelled")?
                            .map_err(|e| e.to_string())?;
                        Ok("Connected to ScreenScraper".into())
                    })
                }
                if ui.button("Forget account").clicked() {
                    self.start("Removing…", |_, _| {
                        Credentials::forget()
                            .map(|_| "Account removed".into())
                            .map_err(|e| e.to_string())
                    })
                }
            })
        });
        ui.add_space(4.);
        ui.weak("Saved credentials stay in the system keyring. Fields clear after saving.");
        ui.label(&self.info);
    }
    fn metadata_settings(&mut self, ui: &mut Ui) {
        ui.heading("Game matching");
        let o = &mut self.prefs.options;
        ui.checkbox(&mut o.filename_fallback, "Try filename if hashes miss");
        ui.weak("Filename matches can be inaccurate. Preview the game before saving.");
        ui.add_space(8.);
        ui.heading("Language and region");
        ui.horizontal(|ui| {
            ui.label("Language");
            ui.selectable_value(&mut o.language, "en".into(), "English");
            ui.selectable_value(&mut o.language, "nl".into(), "Dutch (English fallback)");
        });
        ui.horizontal(|ui| {
            ui.label("Regions in order");
            ui.text_edit_singleline(&mut o.regions);
        });
        ui.weak("Enter region codes in priority order, separated by commas.");
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label("Folder aliases");
            ui.add(
                TextEdit::singleline(&mut self.prefs.aliases)
                    .hint_text("advance=gba,genesis=megadrive"),
            );
        });
        ui.weak("Rescan after changing folder aliases.");
    }
    fn artwork_settings(&mut self, ui: &mut Ui) {
        let o = &mut self.prefs.options;
        ui.heading("Artwork and video");
        ui.checkbox(&mut o.media_only, "Media only for listed games");
        ui.horizontal_wrapped(|ui| {
            for (kind, name) in [
                (MediaKind::Box2d, "2D box"),
                (MediaKind::Box3d, "3D box"),
                (MediaKind::Screenshot, "Screenshot"),
                (MediaKind::Wheel, "Logo"),
                (MediaKind::Fanart, "Fanart"),
                (MediaKind::Video, "Video"),
            ] {
                let mut selected = o.kinds.contains(&kind);
                if ui.checkbox(&mut selected, name).changed() {
                    o.kinds.retain(|v| *v != kind);
                    if selected {
                        o.kinds.push(kind)
                    }
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Preferred width");
            for (width, name) in [(0, "Auto"), (320, "320"), (640, "640"), (1280, "1280")] {
                ui.selectable_value(&mut o.width, width, name);
            }
        });
        ui.weak("Clear all media types to download metadata only.");
    }
    fn library_settings(&mut self, ui: &mut Ui) {
        let o = &mut self.prefs.options;
        ui.heading("KNULLI / Batocera · gamelist.xml");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut o.policy, Policy::Skip, "Skip listed");
            ui.selectable_value(&mut o.policy, Policy::Fill, "Fill gaps");
            ui.selectable_value(&mut o.policy, Policy::Replace, "Replace scraped fields");
        });
        ui.weak("Retroloom backs up existing gamelists before writing changes.");
        ui.add_space(10.);
        ui.heading("Appearance");
        ui.horizontal(|ui| {
            ui.label("Theme");
            for (theme, name) in [
                (ThemePreference::System, "System"),
                (ThemePreference::Light, "Light"),
                (ThemePreference::Dark, "Dark"),
            ] {
                if ui
                    .selectable_value(&mut self.prefs.theme, theme, name)
                    .changed()
                {
                    ui.ctx().set_theme(theme)
                }
            }
        });
    }
    fn preferences(&mut self, ctx: &Context) {
        let mut open = self.settings;
        Window::new("Settings")
            .open(&mut open)
            .default_size([556., 464.])
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.set_min_size(vec2(518., 340.));
                ui.horizontal(|ui| {
                    for (i, title) in ["Account", "Metadata", "Artwork & video", "Library & theme"]
                        .into_iter()
                        .enumerate()
                    {
                        ui.selectable_value(&mut self.settings_tab, i, title);
                    }
                });
                ui.separator();
                ui.add_space(4.);
                match self.settings_tab {
                    0 => self.account_settings(ui),
                    1 => self.metadata_settings(ui),
                    2 => self.artwork_settings(ui),
                    _ => self.library_settings(ui),
                }
            });
        if !open {
            self.account = Credentials::default()
        }
        self.settings = open;
    }
}

impl eframe::App for Desktop {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "preferences", &self.prefs)
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        if self.job.is_none()
            && self.confirm.is_none()
            && let Some(path) =
                ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()))
            && path.is_dir()
        {
            self.scan(path)
        }
        let busy = self.job.is_some();
        let ready = !busy && self.confirm.is_none();
        self.refresh_view();
        let indices = self.view.clone();
        if ready && !self.settings && !ctx.egui_wants_keyboard_input() {
            let (all, escape) = ctx.input(|i| {
                (
                    i.modifiers.command && i.key_pressed(Key::A),
                    i.key_pressed(Key::Escape),
                )
            });
            if all {
                for &i in &indices {
                    self.rows[i].ticked = true;
                }
            }
            if escape {
                self.untick_all();
            }
        }
        // Ticked games that are currently visible: what "Scrape selected" acts on.
        let chosen: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&i| self.rows[i].ticked)
            .collect();
        Panel::top("tools")
            .frame(Frame::new().fill(ui.visuals().panel_fill).inner_margin(12))
            .show(ui, |ui| {
                ui.set_min_height(32.);
                ui.horizontal(|ui| {
                    if let Some(logo) = &self.logo {
                        ui.add(Image::new(logo).fit_to_exact_size(vec2(32., 32.)));
                    }
                    ui.label(
                        RichText::new("Retroloom")
                            .size(21.)
                            .strong()
                            .color(ui.visuals().strong_text_color()),
                    );
                    ui.add_space(16.);
                    if ui.add_enabled(ready, primary("Open library…")).clicked()
                        && let Some(path) = rfd::FileDialog::new().pick_folder()
                    {
                        self.scan(path)
                    }
                    if ui
                        .add_enabled(
                            ready && !self.root.as_os_str().is_empty(),
                            Button::new("Rescan"),
                        )
                        .clicked()
                    {
                        self.scan(self.root.clone())
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Settings").clicked() {
                            self.settings = true
                        }
                        if ui
                            .add(Button::new("API log").selected(self.activity.open))
                            .on_hover_text("Show ScreenScraper requests and responses")
                            .clicked()
                        {
                            self.activity.open = !self.activity.open;
                        }
                        ui.add(
                            Label::new(RichText::new(self.root.display().to_string()).weak())
                                .truncate(),
                        );
                    });
                });
            });
        Panel::bottom("status")
            .frame(Frame::new().fill(ui.visuals().panel_fill).inner_margin(10))
            .show(ui, |ui| {
                if busy {
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            if self.total > 0 {
                                self.activity.log.note("Cancellation requested.");
                            }
                            self.control.stop.store(true, Ordering::Relaxed)
                        }
                        if self.total > 0 {
                            if ui
                                .button(if self.control.paused.load(Ordering::Relaxed) {
                                    "Resume"
                                } else {
                                    "Pause"
                                })
                                .clicked()
                            {
                                self.control.paused.fetch_xor(true, Ordering::Relaxed);
                            }
                            ui.add(
                                ProgressBar::new(self.started.len() as f32 / self.total as f32)
                                    .text(format!("{} / {}", self.started.len(), self.total)),
                            );
                        } else {
                            ui.spinner();
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(&self.info);
                    if !self.activity.open
                        && (!self.errors.is_empty() || self.info.starts_with("Stopped"))
                        && ui.link("View API log").clicked()
                    {
                        self.activity.open = true;
                    }
                    if !self.backups.is_empty() {
                        ui.menu_button("Backups", |ui| {
                            for p in &self.backups {
                                ui.label(p.display().to_string());
                            }
                        });
                    }
                });
            });
        self.activity.show(ui);
        if !self.rows.is_empty() {
            Panel::left("systems")
                .exact_size(162.)
                .frame(
                    Frame::new()
                        .fill(ui.visuals().faint_bg_color)
                        .inner_margin(14),
                )
                .show(ui, |ui| {
                    ui.heading("Systems");
                    ui.add_space(8.);
                    ScrollArea::vertical().show(ui, |ui| {
                        for (system, n) in std::iter::once((String::new(), self.rows.len()))
                            .chain(self.systems.iter().cloned())
                        {
                            let name = if system.is_empty() {
                                "All games".into()
                            } else {
                                system.to_uppercase()
                            };
                            let button = Button::selectable(self.system == system, name)
                                .right_text(n.to_string())
                                .truncate();
                            if ui.add_sized([ui.available_width(), 31.], button).clicked() {
                                self.system = system;
                                self.selected = None;
                            }
                        }
                    });
                });
            Panel::right("details")
                .exact_size(252.)
                .frame(Frame::new().fill(ui.visuals().panel_fill).inner_margin(16))
                .show(ui, |ui| {
                    ui.heading("Game details");
                    ui.add_space(12.);
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        if chosen.len() > 1 {
                            self.selection_summary(ui, &chosen, ready);
                        }
                        let Some(i) = self.selected else {
                            ui.weak("Select a game to see its artwork, preview its metadata or scrape it on its own.");
                            return;
                        };
                        let visuals = ui.visuals().clone();
                        let r = &self.rows[i];
                        let rom = r.rom.clone();
                        // Artwork well: a fixed-height frame so the panel doesn't jump.
                        Frame::new()
                            .fill(visuals.extreme_bg_color)
                            .corner_radius(10)
                            .inner_margin(10)
                            .show(ui, |ui| {
                                ui.set_min_size(vec2(ui.available_width(), 160.));
                                ui.vertical_centered(|ui| {
                                    if let Some(texture) = &self.texture {
                                        ui.add(
                                            Image::new(texture)
                                                .max_size(vec2(200., 220.))
                                                .corner_radius(4),
                                        );
                                    } else {
                                        ui.add_space(62.);
                                        ui.weak(match (r.art.is_empty(), busy) {
                                            (true, _) => "No artwork yet",
                                            (false, true) => "Loading artwork…",
                                            (false, false) => "Artwork can't be shown",
                                        });
                                    }
                                });
                            });
                        ui.add_space(12.);
                        let title = if r.title.is_empty() { &r.filename } else { &r.title };
                        ui.add(Label::new(RichText::new(title).size(18.).strong()).wrap());
                        if !r.title.is_empty() {
                            ui.add(Label::new(RichText::new(&r.filename).weak()).wrap());
                        }
                        ui.add_space(6.);
                        Frame::new()
                            .fill(visuals.faint_bg_color)
                            .corner_radius(10)
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(RichText::new(rom.system.to_uppercase()).size(12.).strong());
                            });
                        ui.add_space(12.);
                        let mut open_log = false;
                        if let Some(text) = self.status.get(&rom.path) {
                            let failed = self.errors.contains(&rom.path);
                            let (tint, color) = if failed {
                                (visuals.error_fg_color.gamma_multiply(0.14), visuals.error_fg_color)
                            } else {
                                (visuals.faint_bg_color, visuals.text_color())
                            };
                            Frame::new()
                                .fill(tint)
                                .corner_radius(8)
                                .inner_margin(10)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal_top(|ui| {
                                        status_icon(
                                            ui,
                                            self.progress.get(&rom.path).copied(),
                                            busy,
                                            self.previewing,
                                        );
                                        ui.add(Label::new(RichText::new(text).color(color)).wrap());
                                    });
                                    if failed {
                                        open_log = ui.link("View API log").clicked();
                                    }
                                });
                            ui.add_space(12.);
                        }
                        if open_log {
                            self.activity.open = true;
                        }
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
                                        if ui.selectable_value(choice, name.clone(), name).changed()
                                        {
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
                        if ui
                            .add_enabled(ready, primary("Scrape game").min_size(vec2(width, 34.)))
                            .clicked()
                        {
                            self.confirm = Some(vec![rom.clone()])
                        }
                        ui.add_space(2.);
                        if ui
                            .add_enabled(ready, Button::new("Preview game").min_size(vec2(width, 32.)))
                            .clicked()
                        {
                            self.scrape(vec![rom], true)
                        }
                    });
                });
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .inner_margin(18)
                    .fill(ui.visuals().extreme_bg_color),
            )
            .show(ui, |ui| {
                if self.rows.is_empty() {
                    ui.add_space(((ui.available_height() - 208.) * 0.44).max(0.));
                    ui.vertical_centered(|ui| {
                        if let Some(logo) = &self.logo {
                            ui.add(Image::new(logo).fit_to_exact_size(vec2(62., 62.)));
                        }
                        ui.label(RichText::new("Open a ROM library").strong().size(24.));
                        ui.label("Drop a roms folder or mounted KNULLI card here.");
                        ui.weak("Scanning leaves your files unchanged.");
                        ui.add_space(12.);
                        if ui.add_enabled(ready, primary("Choose folder…")).clicked()
                            && let Some(path) = rfd::FileDialog::new().pick_folder()
                        {
                            self.scan(path)
                        }
                    });
                    return;
                }
                let weak = ui.visuals().weak_text_color();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Library").strong().size(21.));
                    ui.label(
                        RichText::new(format!("{} {}", indices.len(), plural(indices.len())))
                            .color(weak),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let bg = ui.visuals().panel_fill;
                        ui.add(
                            TextEdit::singleline(&mut self.query)
                                .background_color(bg)
                                .hint_text("Search title, file, genre…")
                                .desired_width(208.),
                        );
                    });
                });
                // Actions apply to the ticked games when there are any, else to the whole view.
                let target: &[usize] = if chosen.is_empty() { &indices } else { &chosen };
                let games = |set: &[usize]| {
                    set.iter()
                        .map(|&i| self.rows[i].rom.clone())
                        .collect::<Vec<_>>()
                };
                let mut confirm = None;
                let mut preview = None;
                let mut clear_picks = false;
                ui.horizontal_wrapped(|ui| {
                    let n = target.len();
                    let enabled = ready && n > 0;
                    let (scrape, preview_label) = if chosen.is_empty() {
                        (
                            format!("Scrape {n} {}", plural(n)),
                            "Preview XML".to_owned(),
                        )
                    } else {
                        (
                            format!("Scrape {n} selected"),
                            format!("Preview {n} selected"),
                        )
                    };
                    if ui.add_enabled(enabled, primary(scrape)).clicked() {
                        confirm = Some(games(target))
                    }
                    if ui
                        .add_enabled(enabled, Button::new(preview_label))
                        .clicked()
                    {
                        preview = Some(games(target))
                    }
                    let failed: Vec<usize> = target
                        .iter()
                        .copied()
                        .filter(|i| self.errors.contains(&self.rows[*i].rom.path))
                        .collect();
                    if ui
                        .add_enabled(ready && !failed.is_empty(), Button::new("Retry failed"))
                        .clicked()
                    {
                        confirm = Some(games(&failed))
                    }
                    if self.ticked() > 0 {
                        clear_picks = ui.button("Clear selection").on_hover_text("Esc").clicked();
                    }
                });
                ui.add_space(4.);
                let mut clear_filter = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Sort by").color(weak));
                    ComboBox::from_id_salt("sort")
                        .selected_text(self.prefs.sort.label())
                        .show_ui(ui, |ui| {
                            for field in Field::ALL {
                                ui.selectable_value(&mut self.prefs.sort, field, field.label());
                            }
                        });
                    let direction = if self.prefs.descending {
                        "Descending"
                    } else {
                        "Ascending"
                    };
                    if ui
                        .button(direction)
                        .on_hover_text("Reverse the order. Games without a value stay last.")
                        .clicked()
                    {
                        self.prefs.descending = !self.prefs.descending;
                    }
                    ui.add_space(14.);
                    ui.label(RichText::new("Filter").color(weak));
                    let current = self.filter.as_ref().map(|(field, _)| *field);
                    ComboBox::from_id_salt("filter_field")
                        .selected_text(current.map_or("None", Field::filter_label))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(current.is_none(), "None").clicked() {
                                self.filter = None;
                            }
                            for field in Field::FILTERS {
                                if ui
                                    .selectable_label(current == Some(field), field.filter_label())
                                    .clicked()
                                    && current != Some(field)
                                {
                                    self.filter = Some((field, None));
                                }
                            }
                        });
                    if let Some((field, value)) = &mut self.filter {
                        let field = *field;
                        let rows = &self.rows;
                        let (system, query) = (&self.system, &self.query);
                        ComboBox::from_id_salt("filter_value")
                            .width(190.)
                            .selected_text(value.as_deref().unwrap_or("Any"))
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(value.is_none(), "Any").clicked() {
                                    *value = None;
                                }
                                // Values are counted only while the list is open.
                                let base = searched(rows, system, query);
                                for (v, n) in library_view::values(rows, &base, field) {
                                    let button = Button::selectable(
                                        value.as_deref() == Some(v.as_str()),
                                        &v,
                                    )
                                    .right_text(n.to_string());
                                    if ui.add(button).clicked() {
                                        *value = Some(v);
                                    }
                                }
                            });
                        clear_filter = ui.button("Clear").clicked();
                    }
                });
                if clear_filter {
                    self.filter = None;
                }
                ui.add_space(10.);
                // The extra column shows what you sort or filter by, else the title.
                let detail = match (self.prefs.sort, &self.filter) {
                    (Field::Filename | Field::System, Some((field, _))) => *field,
                    (Field::Filename | Field::System, None) => Field::Title,
                    (field, _) => field,
                };
                let full = ui.available_width();
                let rest = (full - 28. - 84. - 40.).max(0.);
                let file_width = (rest * 0.44).clamp(140., 520.);
                let detail_width = (rest * 0.24).clamp(90., 260.);
                // Tick, file, detail, system and status columns inside a row or header rect.
                let columns = move |rect: Rect| {
                    let tick =
                        Rect::from_min_size(rect.min + vec2(6., 0.), vec2(22., rect.height()));
                    let file = Rect::from_min_size(
                        pos2(tick.max.x + 6., rect.min.y),
                        vec2(file_width, rect.height()),
                    );
                    let detail = Rect::from_min_size(
                        pos2(file.max.x + 10., rect.min.y),
                        vec2(detail_width, rect.height()),
                    );
                    let system = Rect::from_min_size(
                        pos2(detail.max.x + 10., rect.min.y),
                        vec2(84., rect.height()),
                    );
                    let status = Rect::from_min_max(
                        pos2(system.max.x + 10., rect.min.y),
                        pos2(rect.max.x - 10., rect.max.y),
                    );
                    [tick, file, detail, system, status]
                };
                let cell = |text| {
                    Label::new(text)
                        .halign(Align::Min)
                        .truncate()
                        .selectable(false)
                };
                let (header, _) = ui.allocate_exact_size(vec2(full, 30.), Sense::hover());
                ui.painter()
                    .rect_filled(header, 6., ui.visuals().faint_bg_color);
                let [tick, file, detail_rect, system, status] = columns(header);
                let all_state = match chosen.len() {
                    0 => Some(false),
                    n if n == indices.len() => Some(true),
                    _ => None,
                };
                tick_box(ui, tick, all_state);
                let toggle_all = ui
                    .interact(tick, ui.scope_id().with("tick_all"), Sense::click())
                    .on_hover_text(if all_state == Some(true) {
                        "Untick all shown games"
                    } else {
                        "Tick all shown games (Ctrl+A)"
                    });
                toggle_all.widget_info(|| {
                    WidgetInfo::selected(Role::CheckBox, true, all_state == Some(true), "Tick all")
                });
                if toggle_all.clicked() {
                    let tick = all_state != Some(true);
                    for &i in &indices {
                        self.rows[i].ticked = tick;
                    }
                }
                let mut sort_by = None;
                for (rect, field) in [
                    (file, Some(Field::Filename)),
                    (detail_rect, Some(detail)),
                    (system, Some(Field::System)),
                    (status, None),
                ] {
                    let title = field.map_or("Status", Field::label);
                    let active = field == Some(self.prefs.sort);
                    let color = if active {
                        ui.visuals().text_color()
                    } else {
                        weak
                    };
                    let shown = ui.put(
                        rect,
                        cell(RichText::new(title).size(12.5).strong().color(color)),
                    );
                    let Some(field) = field else { continue };
                    if active {
                        // A small drawn arrow after the title shows the direction.
                        let x = shown.rect.max.x + 8.;
                        let y = rect.center().y;
                        let (tip, base) = if self.prefs.descending {
                            (3., -2.)
                        } else {
                            (-3., 2.)
                        };
                        ui.painter().add(Shape::convex_polygon(
                            vec![
                                pos2(x - 4., y + base),
                                pos2(x + 4., y + base),
                                pos2(x, y + tip),
                            ],
                            color,
                            Stroke::NONE,
                        ));
                    }
                    let response = ui
                        .interact(
                            rect,
                            ui.scope_id().with(("sort_header", title)),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("Sort by {}", field.label().to_lowercase()));
                    if response.clicked() {
                        sort_by = Some(field);
                    }
                }
                if let Some(field) = sort_by {
                    if self.prefs.sort == field {
                        self.prefs.descending = !self.prefs.descending;
                    } else {
                        self.prefs.sort = field;
                        self.prefs.descending = false;
                    }
                }
                ui.add_space(4.);
                if indices.is_empty() {
                    ui.add_space(12.);
                    ui.weak("No games match this system, search and filter.");
                }
                const ROW: f32 = 34.;
                ui.spacing_mut().item_spacing.y = 0.;
                let mut clicked = None;
                ScrollArea::vertical().auto_shrink(false).show_rows(
                    ui,
                    ROW,
                    indices.len(),
                    |ui, range| {
                        for (offset, &i) in indices[range.clone()].iter().enumerate() {
                            let row = &self.rows[i];
                            let path = &row.rom.path;
                            let selected = self.selected == Some(i);
                            let ticked = row.ticked;
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), ROW),
                                Sense::click(),
                            );
                            response.widget_info(|| {
                                WidgetInfo::selected(Role::Button, true, ticked, &row.filename)
                            });
                            let visuals = ui.visuals();
                            let fill = if selected {
                                visuals.selection.bg_fill
                            } else if ticked {
                                visuals.selection.bg_fill.gamma_multiply(0.45)
                            } else if response.hovered() {
                                visuals.widgets.hovered.weak_bg_fill
                            } else if (range.start + offset) % 2 == 1 {
                                visuals.faint_bg_color
                            } else {
                                Color32::TRANSPARENT
                            };
                            ui.painter().rect_filled(rect, 6., fill);
                            if response.has_focus() {
                                ui.painter().rect_stroke(
                                    rect.shrink(1.),
                                    6.,
                                    visuals.selection.stroke,
                                    StrokeKind::Inside,
                                );
                            }
                            let failed = self.errors.contains(path);
                            let label = self.status.get(path).map(String::as_str).unwrap_or(
                                if row.title.is_empty() {
                                    "Unlisted"
                                } else {
                                    "Listed"
                                },
                            );
                            let label_color = if failed {
                                visuals.error_fg_color
                            } else if self.status.contains_key(path) || !row.title.is_empty() {
                                visuals.text_color()
                            } else {
                                visuals.weak_text_color()
                            };
                            let weak = visuals.weak_text_color();
                            let [tick, file, detail_rect, system, status] = columns(rect);
                            tick_box(ui, tick, Some(ticked));
                            ui.put(file, cell(RichText::new(&row.filename)));
                            let value = library_view::display(row, detail);
                            ui.put(
                                detail_rect,
                                cell(match &value {
                                    Some(v) => RichText::new(v),
                                    None => RichText::new("Not scraped").color(weak),
                                }),
                            );
                            ui.put(
                                system,
                                cell(
                                    RichText::new(row.rom.system.to_uppercase())
                                        .size(12.5)
                                        .color(weak),
                                ),
                            );
                            ui.scope_builder(
                                UiBuilder::new()
                                    .max_rect(status)
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.;
                                    status_icon(
                                        ui,
                                        self.progress.get(path).copied(),
                                        busy,
                                        self.previewing,
                                    );
                                    ui.add(cell(RichText::new(label).color(label_color)))
                                        .on_hover_text(label);
                                },
                            );
                            let response = response.on_hover_text(&row.filename);
                            if response.clicked() {
                                let on_box = response
                                    .interact_pointer_pos()
                                    .is_some_and(|p| tick.expand(4.).contains(p));
                                clicked = Some((i, on_box));
                            }
                        }
                    },
                );
                // Tick box or Ctrl/Cmd-click toggles, Shift-click ticks a range,
                // a plain click shows the game's details.
                if let Some((i, on_box)) = clicked {
                    let modifiers = ui.input(|i| i.modifiers);
                    let range = self.anchor.filter(|_| modifiers.shift).and_then(|anchor| {
                        let a = indices.iter().position(|&j| j == anchor)?;
                        let b = indices.iter().position(|&j| j == i)?;
                        Some(a.min(b)..=a.max(b))
                    });
                    if let Some(range) = range {
                        for &j in &indices[range] {
                            self.rows[j].ticked = true;
                        }
                    } else if on_box || modifiers.command {
                        self.rows[i].ticked = !self.rows[i].ticked;
                        self.anchor = Some(i);
                    } else {
                        self.anchor = Some(i);
                        if ready {
                            self.select(i)
                        }
                    }
                }
                if clear_picks {
                    self.untick_all();
                }
                if let Some(games) = preview {
                    self.scrape(games, true)
                } else if confirm.is_some() {
                    self.confirm = confirm
                }
            });
        if self.settings {
            self.preferences(&ctx)
        }
        if let Some(games) = &self.confirm {
            let mut go = false;
            let mut cancel = false;
            Window::new("Write to library?")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    ui.label(format!("{} files in {}", games.len(), self.root.display()));
                    if self.prefs.options.media_only {
                        ui.label("Media only for listed games.");
                    }
                    ui.label(match self.prefs.options.policy {
                        Policy::Fill => "Fill missing fields.",
                        Policy::Skip => "Skip listed games.",
                        Policy::Replace => "Replace scraped fields and media references.",
                    });
                    ui.label("Existing gamelists will be backed up. ROMs stay untouched.");
                    ui.horizontal(|ui| {
                        cancel = ui.button("Cancel").clicked();
                        go = ui.add(primary("Scrape and save")).clicked();
                    });
                });
            if go {
                let games = self.confirm.take().unwrap();
                self.scrape(games, false)
            } else if cancel {
                self.confirm = None
            }
        }
        if !self.preview.is_empty() && !busy {
            let mut open = true;
            Window::new("XML preview · media downloads omitted")
                .open(&mut open)
                .default_size(vec2(640., 440.))
                .show(&ctx, |ui| {
                    ScrollArea::both().show(ui, |ui| {
                        ui.monospace(&self.preview);
                    });
                });
            if !open {
                self.preview.clear()
            }
        }
    }
}

fn main() -> eframe::Result {
    let _instance = match instance::acquire() {
        Ok(Some(file)) => file,
        Ok(None) => return Ok(()),
        Err(e) => {
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("Retroloom could not start")
                .set_description(format!(
                    "Cannot lock the settings directory. Check your user profile permissions.\n{e}"
                ))
                .show();
            return Err(eframe::Error::AppCreation(Box::new(e)));
        }
    };
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../packaging/retroloom.png")).unwrap();
    let native = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1100., 700.])
            .with_min_inner_size([900., 550.])
            .with_icon(icon.clone()),
        ..Default::default()
    };
    eframe::run_native(
        "Retroloom",
        native,
        Box::new(move |cc| {
            let mut app = Desktop {
                prefs: cc
                    .storage
                    .and_then(|s| eframe::get_value(s, "preferences"))
                    .unwrap_or_default(),
                info: "Ready · KNULLI / Batocera".into(),
                ..Default::default()
            };
            app.logo = Some(cc.egui_ctx.load_texture(
                "logo",
                ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                ),
                Default::default(),
            ));
            cc.egui_ctx.set_theme(app.prefs.theme);
            cc.egui_ctx.all_styles_mut(|style| {
                if style.visuals.dark_mode {
                    style.visuals.extreme_bg_color = Color32::from_rgb(20, 25, 31);
                    style.visuals.panel_fill = Color32::from_rgb(31, 39, 48);
                    style.visuals.faint_bg_color = Color32::from_rgb(26, 33, 42);
                    style.visuals.override_text_color = Some(Color32::from_rgb(226, 233, 238));
                    style.visuals.weak_text_color = Some(Color32::from_rgb(166, 181, 191));
                    style.visuals.selection.bg_fill = Color32::from_rgb(17, 97, 88);
                    style.visuals.window_fill = style.visuals.panel_fill;
                    style.visuals.error_fg_color = Color32::from_rgb(255, 142, 135);
                    style.visuals.warn_fg_color = Color32::from_rgb(248, 192, 106);
                    style.visuals.hyperlink_color = Color32::from_rgb(99, 222, 196);
                    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(48, 62, 75);
                    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(60, 79, 94);
                } else {
                    style.visuals.panel_fill = Color32::from_rgb(239, 244, 246);
                    style.visuals.faint_bg_color = Color32::from_rgb(230, 238, 241);
                    style.visuals.selection.bg_fill = Color32::from_rgb(183, 231, 220);
                    style.visuals.error_fg_color = Color32::from_rgb(171, 40, 35);
                    style.visuals.warn_fg_color = Color32::from_rgb(132, 72, 10);
                    style.visuals.weak_text_color = Some(Color32::from_rgb(69, 89, 105));
                    style.visuals.hyperlink_color = ACCENT;
                }
                style.spacing.window_margin = Margin::same(16);
                style.spacing.item_spacing = vec2(9., 8.);
                style.spacing.button_padding = vec2(10., 6.);
                style.spacing.interact_size.y = 26.;
                style
                    .text_styles
                    .insert(TextStyle::Body, FontId::proportional(15.));
                style
                    .text_styles
                    .insert(TextStyle::Button, FontId::proportional(14.));
            });
            if let Some(root) = std::env::args_os().nth(1) {
                app.scan(root.into())
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scan_card_and_import_details() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("roms").join("advance");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("game.gba"), b"abc").unwrap();
        std::fs::write(
            dir.join("box.png"),
            include_bytes!("../packaging/retroloom.png"),
        )
        .unwrap();
        std::fs::write(dir.join("gamelist.xml"),"<gameList><game><path>./game.gba</path><name>Test</name><thumbnail>./box.png</thumbnail></game></gameList>").unwrap();
        let (_, rows) =
            library(d.path().into(), "advance=gba".into(), &Control::default()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Test");
        assert_eq!(
            artwork(&d.path().join("roms"), &rows[0].rom, &rows[0].art),
            Some(dir.join("box.png"))
        );
        // A reference to a missing file falls through to the next one.
        let art = ["./missing.png".to_owned(), "./box.png".to_owned()];
        assert_eq!(
            artwork(&d.path().join("roms"), &rows[0].rom, &art),
            Some(dir.join("box.png"))
        );
    }
}

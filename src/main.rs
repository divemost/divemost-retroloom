#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod instance;
mod log_panel;
use eframe::egui::*;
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
}

struct Row {
    rom: Rom,
    filename: String,
    title: String,
    image: Option<PathBuf>,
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
        let (dir, key) = engine::location(&root, &rom).map_err(|e| e.to_string())?;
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
        let image = fields
            .and_then(|m| {
                ["thumbnail", "image", "boxart", "marquee"]
                    .iter()
                    .filter_map(|k| m.get(*k))
                    .find(|p| engine::contained(&dir, p))
            })
            .map(|p| dir.join(p));
        rows.push(Row {
            rom,
            filename: key[2..].to_string(),
            title,
            image,
        });
    }
    Ok((root, rows))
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
    fn select(&mut self, i: usize) {
        self.selected = Some(i);
        self.texture = None;
        if let Some(path) = self.rows[i].image.clone() {
            let text = self.info.clone();
            let rom = self.rows[i].rom.path.clone();
            self.start("Loading artwork…", move |tx, _| {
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
                Ok(Message::Library(root, rows)) => {
                    if self.root != root {
                        self.status.clear();
                        self.errors.clear();
                        self.members.clear();
                        self.matches.clear();
                        self.prefs.options.matches.clear();
                        self.prefs.options.choices.clear();
                        self.system.clear();
                        self.query.clear()
                    }
                    self.root = root;
                    self.rows = rows;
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
                        self.status.insert(p, s);
                    }
                    Event::Failed(p, s) => {
                        self.errors.insert(p.clone());
                        self.status.insert(p, s);
                    }
                    Event::Matches(p, names) => {
                        self.matches.insert(p.clone(), names);
                        self.status.insert(p, "Select a provider match".into());
                    }
                    Event::Choose(p, names) => {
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
                    let mut counts = BTreeMap::new();
                    for row in &self.rows {
                        *counts.entry(row.rom.system.clone()).or_insert(0usize) += 1;
                    }
                    ScrollArea::vertical().show(ui, |ui| {
                        for (system, n) in
                            std::iter::once((String::new(), self.rows.len())).chain(counts)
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
                    ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(10.);
                    if let Some(i) = self.selected {
                        let r = &self.rows[i];
                        let rom = r.rom.clone();
                        if let Some(texture) = &self.texture {
                            ui.add(Image::new(texture).max_size(vec2(216., 224.)));
                        }
                        ui.add_space(8.);
                        ui.heading(if r.title.is_empty() {
                            &r.filename
                        } else {
                            &r.title
                        });
                        if !r.title.is_empty() { ui.weak(&r.filename); }
                        ui.label(rom.system.to_uppercase());
                        ui.separator();
                        if let Some(text) = self.status.get(&rom.path) {
                            if self.errors.contains(&rom.path) {
                                ui.colored_label(ui.visuals().error_fg_color, text);
                                if ui.link("View API log").clicked() {
                                    self.activity.open = true;
                                }
                            } else {
                                ui.label(text);
                            }
                        }
                        if let Some(choices) = self.members.get(&rom.path) {
                            let choice = self
                                .prefs
                                .options
                                .choices
                                .entry(rom.path.clone())
                                .or_default();
                            ComboBox::from_id_salt("member")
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
                        }
                        if let Some(names) = self.matches.get(&rom.path) {
                            let choice = self
                                .prefs
                                .options
                                .matches
                                .entry(rom.path.clone())
                                .or_default();
                            ComboBox::from_id_salt("provider_match")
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
                        }
                        if ui.add_enabled(ready, Button::new("Preview game")).clicked() {
                            self.scrape(vec![rom.clone()], true)
                        }
                        if ui.add_enabled(ready, primary("Scrape game")).clicked() {
                            self.confirm = Some(vec![rom])
                        }
                    } else {
                        ui.weak("Select a ROM to view its artwork, preview metadata or scrape one game.");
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
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Library").strong().size(21.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let bg = ui.visuals().panel_fill;
                        ui.add(
                            TextEdit::singleline(&mut self.query)
                                .background_color(bg)
                                .hint_text("Search games")
                                .desired_width(208.),
                        );
                    });
                });
                let q = self.query.to_lowercase();
                let indices: Vec<_> = self
                    .rows
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| {
                        (self.system.is_empty() || r.rom.system == self.system)
                            && (q.is_empty()
                                || r.filename.to_lowercase().contains(&q)
                                || r.title.to_lowercase().contains(&q))
                    })
                    .map(|(i, _)| i)
                    .collect();
                ui.horizontal_wrapped(|ui| {
                    let games = || {
                        indices
                            .iter()
                            .map(|&i| self.rows[i].rom.clone())
                            .collect::<Vec<_>>()
                    };
                    let enabled = ready && !indices.is_empty();
                    if ui
                        .add_enabled(
                            enabled,
                            primary(format!(
                                "Scrape {} {}",
                                indices.len(),
                                if indices.len() == 1 { "game" } else { "games" }
                            )),
                        )
                        .clicked()
                    {
                        self.confirm = Some(games())
                    }
                    let preview = ui
                        .add_enabled(enabled, Button::new("Preview XML"))
                        .clicked();
                    let retry = ui
                        .add_enabled(
                            ready
                                && indices
                                    .iter()
                                    .any(|i| self.errors.contains(&self.rows[*i].rom.path)),
                            Button::new("Retry failed"),
                        )
                        .clicked();
                    if preview {
                        self.scrape(games(), true)
                    } else if retry {
                        self.confirm = Some(
                            games()
                                .into_iter()
                                .filter(|r| self.errors.contains(&r.path))
                                .collect(),
                        )
                    }
                });
                ui.separator();
                let width = ((ui.available_width() - 120.) * 0.49).clamp(150., 530.);
                let cell = |text| Label::new(text).halign(Align::Min).truncate();
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [width, 20.],
                        Button::new(RichText::new("ROM file").weak())
                            .frame(false)
                            .sense(Sense::hover())
                            .right_text(""),
                    );
                    ui.add_sized([100., 20.], cell(RichText::new("System").weak()));
                    ui.weak("Status");
                });
                ui.separator();
                if indices.is_empty() {
                    ui.weak("No games match this search and system.");
                }
                ScrollArea::vertical().show_rows(ui, 30., indices.len(), |ui, range| {
                    for &i in &indices[range] {
                        let row = &self.rows[i];
                        let path = &row.rom.path;
                        let label = self.status.get(path).map(String::as_str).unwrap_or(
                            if retroloom::systems::find(&row.rom.system)
                                .is_some_and(|s| s.identity == retroloom::systems::Identity::Disc)
                            {
                                "Disc · skipped"
                            } else if row.title.is_empty() {
                                "Unlisted"
                            } else {
                                "Listed"
                            },
                        );
                        let color = if self.errors.contains(path) {
                            ui.visuals().error_fg_color
                        } else {
                            ui.visuals().text_color()
                        };
                        let clicked = ui
                            .horizontal(|ui| {
                                let button =
                                    Button::selectable(self.selected == Some(i), &row.filename)
                                        .right_text("")
                                        .truncate();
                                let clicked = ui
                                    .add_sized([width, 30.], button)
                                    .on_hover_text(&row.filename)
                                    .clicked();
                                ui.add_sized(
                                    [100., 30.],
                                    cell(RichText::new(row.rom.system.to_uppercase()).size(13.)),
                                );
                                ui.add(Label::new(RichText::new(label).color(color)).truncate())
                                    .on_hover_text(label);
                                clicked
                            })
                            .inner;
                        if clicked && ready {
                            self.select(i)
                        }
                    }
                });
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
            rows[0].image.as_deref(),
            Some(dir.join("box.png").as_path())
        );
    }
}

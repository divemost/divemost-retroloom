#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod artwork;
mod browser;
#[cfg(windows)]
mod console;
mod icons;
mod inspector;
mod instance;
mod player;
mod shell;
mod theme;
use artwork::State as Art;
use icons as ic;
use theme::*;
mod library_view;
mod log_panel;
use eframe::egui::*;
use library_view::Field;
use retroloom::{
    engine::{self, Control, Event, Options, Policy, ScreenScraper},
    library, media,
    metadata::{LANGUAGES, MediaKind},
    roms::{self, Rom},
    screenscraper::{Client, Credentials, built_in_developer},
    storage::{self, Keep},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::{OsStr, OsString},
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering, mpsc},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Default)]
enum Scope {
    #[default]
    All,
    Attention,
    Missing,
}

enum Repair {
    Find(Rom),
    Import(Rom, PathBuf),
}
#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
struct Preferences {
    options: Options,
    theme: ThemePreference,
    aliases: String,
    gallery: bool,
    media_height: Option<f32>,
    sort: Field,
    descending: bool,
    /// Libraries opened before, newest first. The first one opens at startup.
    recent: Vec<PathBuf>,
    /// Show API log times in UTC instead of the computer's time zone.
    log_utc: bool,
    /// Where each session's API log is saved. Empty is Documents/Retroloom/Logs.
    log_dir: PathBuf,
    keep_logs: Keep,
    /// Don't ask GitHub for new versions at startup.
    no_update_check: bool,
    /// When GitHub was last asked, in seconds since 1970.
    update_checked: u64,
    /// The newest release tag GitHub reported that is later than this version.
    update: Option<String>,
}

const RECENT_LIBRARIES: usize = 8;

/// The window's default and minimum size in points, shared by `main`'s
/// `ViewportBuilder` and the first-frame heal of a window that eframe
/// restored too small to use.
const WINDOW_DEFAULT: Vec2 = vec2(1440., 900.);
const WINDOW_MIN: Vec2 = vec2(900., 550.);
/// How far below `WINDOW_MIN` a restored window may be before the first-frame
/// heal resizes it: slack for rounding, not for user choices.
const HEAL_SLACK: f32 = 2.;
/// Points left free at a monitor's edge when a healed window is clamped to
/// fit, so the taskbar and shell bars stay uncovered.
const HEAL_MARGIN: f32 = 48.;

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn remember(recent: &mut Vec<PathBuf>, root: &Path) {
    recent.retain(|p| p != root);
    recent.insert(0, root.to_path_buf());
    recent.truncate(RECENT_LIBRARIES);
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

/// The outcome of a game's last run, kept until it runs again. Drives the
/// "Needs attention" scope and the list's "Last run" column, never status text.
#[derive(Clone, Copy, PartialEq)]
enum Note {
    /// Skipped by the library policy.
    Skipped,
    /// Skipped because it's listed under a path Retroloom can't match.
    Shadowed,
    /// Waiting for an archive member or provider match to be chosen.
    Choose,
    /// Prepared, but a media type couldn't be downloaded or saved.
    MediaIssue,
}

/// Success green, tuned per theme for contrast against the list background.
fn success_color(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(112, 214, 145)
    } else {
        Color32::from_rgb(24, 122, 64)
    }
}

struct Row {
    rom: Rom,
    filename: String,
    title: String,
    /// Ticked for "Scrape selected". Kept across rescans by path.
    ticked: bool,
    meta: HashMap<String, String>,
}
enum Message {
    Library(PathBuf, Vec<Row>),
    Update(Event),
    Done(String),
    Connection(bool),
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
    notes: HashMap<PathBuf, Note>,
    members: HashMap<PathBuf, Vec<String>>,
    matches: HashMap<PathBuf, Vec<String>>,
    control: Arc<Control>,
    job: Option<mpsc::Receiver<Message>>,
    info: String,
    preview: String,
    art: artwork::Cache,
    tab: usize,
    auto_tab: bool,
    /// The user chose the media tab, so it stays when another game is selected.
    picked_tab: bool,
    scope: Scope,
    review: bool,
    repair: Option<Repair>,
    collapsed: bool,
    /// The library navigation is folded to a rail of icons.
    nav_collapsed: bool,
    /// When Retroloom's code started, and how long Windows spent before that;
    /// logged once the first frame is drawn.
    launched: Option<(std::time::Instant, Option<std::time::Duration>)>,
    /// Whether the first-frame window heal has run, or was found unnecessary.
    /// At most once per launch, so it never fights a later user resize.
    window_healed: bool,
    /// Green when the last account check worked, red when a saved account
    /// couldn't connect, gray when no account is saved (or not checked yet).
    connected: Option<bool>,
    /// The background account check started at launch or after saving.
    account_check: Option<mpsc::Receiver<Option<bool>>>,
    /// The background update check, at most once a day.
    update_check: Option<mpsc::Receiver<Result<Option<String>, String>>>,
    preview_request: Option<Vec<Rom>>,
    refreshing: Option<std::time::Instant>,
    player: Option<player::Player>,
    reveal: bool,
    total: usize,
    started: HashSet<PathBuf>,
    confirm: Option<Vec<Rom>>,
    progress: HashMap<PathBuf, RowState>,
    current: Option<PathBuf>,
    previewing: bool,
    metadata_refresh: bool,
    /// Where a Shift-click range starts (a row index).
    anchor: Option<usize>,
    /// Games per system for the sidebar, counted once per scan.
    systems: Vec<(String, usize)>,
    counts: Option<(usize, usize)>,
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
    scope: Scope,
    system: String,
    query: String,
    filter: Option<(Field, Option<String>)>,
    sort: Field,
    descending: bool,
}
fn library(root: PathBuf, aliases: String, ctl: &Control) -> Result<(PathBuf, Vec<Row>), String> {
    let (root, games) = library::read(&root, &aliases, &ctl.stop).map_err(|e| e.to_string())?;
    let rows = games
        .into_iter()
        .map(|game| Row {
            filename: game.key[2..].to_string(),
            title: game.meta.get("name").cloned().unwrap_or_default(),
            rom: game.rom,
            meta: game.meta,
            ticked: false,
        })
        .collect();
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

/// Whether a press on `layer` lies outside the `window` layer: on the panels
/// behind it or another window, but not on a drop-down list or tooltip.
fn outside(layer: Option<LayerId>, window: LayerId) -> bool {
    layer.is_none_or(|l| l != window && matches!(l.order, Order::Background | Order::Middle))
}

/// A folder setting: the folder in use, then **Change…**, **Open** and, once
/// changed, **Use default**. Returns whether the folder changed, and a message
/// when it couldn't be opened.
fn folder_setting(
    ui: &mut Ui,
    label: &str,
    current: &Path,
    chosen: &mut PathBuf,
) -> (bool, Option<String>) {
    let mut changed = false;
    let mut problem = None;
    ui.label(RichText::new(label).strong());
    let path = current.display().to_string();
    ui.add(Label::new(RichText::new(&path).weak()).truncate())
        .on_hover_text(&path);
    ui.horizontal(|ui| {
        if ui.button("Change…").clicked()
            && let Some(dir) = rfd::FileDialog::new().set_directory(current).pick_folder()
        {
            *chosen = dir;
            changed = true;
        }
        if ui.button("Open").clicked() {
            let opened = std::fs::create_dir_all(current)
                .map_err(|e| e.to_string())
                .and_then(|_| inspector::open_external(current));
            if opened.is_err() {
                problem = Some(format!("Couldn't open {path}"));
            }
        }
        if !chosen.as_os_str().is_empty() && ui.button("Use default").clicked() {
            chosen.clear();
            changed = true;
        }
    });
    (changed, problem)
}

/// "Keep the last [n] <what>". Returns whether the number changed.
fn keep_setting(ui: &mut Ui, what: &str, keep: &mut Keep) -> bool {
    ui.horizontal(|ui| {
        ui.label("Keep the last");
        let changed = ui.add(DragValue::new(&mut keep.0).range(1..=100)).changed();
        ui.label(what);
        changed
    })
    .inner
}

/// `None` without a complete saved account, otherwise whether ScreenScraper
/// accepted it. A locked keyring counts as no account.
fn account_status(log: retroloom::api_log::ApiLog) -> Option<bool> {
    let credentials = Credentials::load().ok()?;
    let client = Client::with_log(log).ok()?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    match runtime.block_on(client.authenticate(&credentials)) {
        Ok(()) => Some(true),
        Err(retroloom::screenscraper::ApiError::MissingCredentials) => None,
        Err(_) => Some(false),
    }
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
        self.refreshing = Some(std::time::Instant::now());
        self.player = None;
        let aliases = self.prefs.aliases.clone();
        self.start("Reading library…", move |tx, ctl| {
            if !root.is_dir() {
                return Err(format!("Library folder not found: {}", root.display()));
            }
            let (root, rows) = library(root, aliases, &ctl)?;
            let count = rows.len();
            let _ = tx.send(Message::Library(root, rows));
            Ok(format!("{count} files found"))
        });
    }
    fn scrape(&mut self, games: Vec<Rom>, preview: bool, repair: bool) {
        if games.is_empty() {
            return;
        }
        self.refreshing = Some(std::time::Instant::now());
        self.total = games.len();
        self.started.clear();
        self.progress.clear();
        self.current = None;
        self.previewing = preview;
        self.preview.clear();
        let root = self.root.clone();
        let mut opt = if repair {
            self.prefs.options.cover_repair()
        } else if std::mem::take(&mut self.metadata_refresh) {
            self.prefs.options.metadata_refresh()
        } else {
            self.prefs.options.clone()
        };
        opt.preview = preview;
        opt.backup_dir = storage::backup_folder(&self.prefs.options);
        let aliases = self.prefs.aliases.clone();
        let online_dir = eframe::storage_dir("Retroloom");
        self.start("Checking ScreenScraper account…", move |tx, ctl| {
            let _online = match online_dir.as_deref() {
                Some(dir) => match storage::try_lock(dir, "online.lock") {
                    Ok(Some(lock)) => lock,
                    Ok(None) => return Err("Another Retroloom scrape is running.".into()),
                    Err(error) => return Err(error.to_string()),
                },
                None => return Err("Cannot lock the settings directory.".into()),
            };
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
                let work = async {
                    let auth = ctl
                        .interruptible(client.authenticate(&credentials))
                        .await
                        .ok_or("Cancelled")?;
                    let _ = tx.send(Message::Connection(auth.is_ok()));
                    auth.map_err(|e| e.to_string())?;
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
                };
                let result = work.await;
                client.wait_idle().await;
                result
            })
        })
    }
    /// The visible rows in display order, rebuilt only when an input changes.
    fn refresh_view(&mut self) {
        let key = ViewKey {
            generation: self.generation,
            scope: self.scope,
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
        view.retain(|&i| self.in_scope(i, self.scope));
        library_view::sort(&mut view, &self.rows, key.sort, key.descending);
        if self.selected.is_none_or(|i| !view.contains(&i)) {
            self.selected = None;
            if let Some(&first) = view.first() {
                self.select(first);
            }
        }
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
    fn in_scope(&self, i: usize, scope: Scope) -> bool {
        let path = &self.rows[i].rom.path;
        match scope {
            Scope::All => true,
            Scope::Missing => self.art.cover(i) == Art::Missing,
            Scope::Attention => {
                matches!(self.art.cover(i), Art::Missing | Art::Unreadable)
                    || self.errors.contains(path)
                    || matches!(
                        self.notes.get(path),
                        Some(Note::Shadowed | Note::Choose | Note::MediaIssue)
                    )
            }
        }
    }

    fn select(&mut self, i: usize) {
        self.player = None;
        self.selected = Some(i);
        if !self.picked_tab {
            self.tab = 0;
            self.auto_tab = true;
        }
    }

    /// The chosen backup folder, or Documents/Retroloom/Backup. A thin wrapper
    /// over [`storage::backup_folder`], kept because the Game details cover
    /// import (inspector.rs) calls it.
    fn backup_folder(&self) -> PathBuf {
        storage::backup_folder(&self.prefs.options)
    }

    /// Starts this session's log file in the log folder and drops the oldest
    /// beyond the number to keep. Called at startup and when the folder changes.
    /// Saving logs is best effort: a folder that can't be written leaves the log
    /// in memory only, with a warning in the log itself.
    fn start_log_file(&mut self) {
        let folder = storage::log_folder(&self.prefs.log_dir);
        let name = format!("retroloom-{}.log", retroloom::api_log::file_stamp());
        let file =
            std::fs::create_dir_all(&folder).and_then(|_| std::fs::File::create(folder.join(name)));
        match file {
            Ok(file) => {
                self.activity.log.save_to(file);
                let _ = storage::prune(&folder, "retroloom-", ".log", self.prefs.keep_logs);
            }
            Err(_) => self
                .activity
                .log
                .error("Couldn't save the log. Check the log folder in Settings."),
        }
    }

    /// Checks the saved account in the background, without taking the job slot,
    /// so it can run while the last library opens. Sends `None` when no
    /// complete account is saved.
    fn check_account(&mut self, ctx: &Context) {
        let (tx, rx) = mpsc::sync_channel(1);
        self.account_check = Some(rx);
        let log = self.activity.log.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = account_status(log);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    /// Asks GitHub for a newer release in the background, unless turned off or
    /// done in the last day. A failed check is tried again at the next start.
    fn check_for_update(&mut self, ctx: &Context) {
        let now = unix_now();
        let since = now.checked_sub(self.prefs.update_checked);
        if self.prefs.no_update_check
            || since.is_some_and(|s| s < retroloom::updates::INTERVAL.as_secs())
        {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.update_check = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
                .and_then(|runtime| {
                    runtime.block_on(retroloom::updates::check(
                        retroloom::updates::API,
                        env!("CARGO_PKG_VERSION"),
                    ))
                });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    /// The newer version to point at, if any and if checking is on.
    fn available_update(&self) -> Option<&str> {
        let tag = self.prefs.update.as_deref()?;
        (!self.prefs.no_update_check
            && retroloom::updates::is_newer(tag, env!("CARGO_PKG_VERSION")))
        .then_some(tag)
    }

    fn poll(&mut self, ctx: &Context) {
        if let Some(rx) = &self.update_check {
            match rx.try_recv() {
                Ok(Ok(update)) => {
                    self.prefs.update = update;
                    self.prefs.update_checked = unix_now();
                    self.update_check = None;
                }
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => self.update_check = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.account_check {
            match rx.try_recv() {
                Ok(status) => {
                    self.connected = status;
                    self.account_check = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.account_check = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.art.poll(ctx) {
            self.counts = None;
            if self.scope != Scope::All {
                self.view_key = None;
            }
        }
        while let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(Message::Library(root, mut rows)) => {
                    let selected = self
                        .selected
                        .and_then(|i| self.rows.get(i))
                        .map(|r| &r.rom.path);
                    self.selected =
                        selected.and_then(|p| rows.iter().position(|r| &r.rom.path == p));
                    if self.root != root {
                        self.scope = Scope::All;
                        self.progress.clear();
                        self.review = false;
                        self.preview.clear();
                        self.status.clear();
                        self.errors.clear();
                        self.notes.clear();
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
                    self.player = None;
                    self.root = root;
                    remember(&mut self.prefs.recent, &self.root);
                    self.rows = rows;
                    self.anchor = None;
                    self.generation += 1;
                    self.counts = None;
                    self.art = artwork::Cache::start(&self.root, &self.rows, ctx);
                    self.tab = 0;
                    self.auto_tab = true;
                    self.picked_tab = false;
                    self.reveal = true;
                }
                Ok(Message::Connection(ok)) => self.connected = Some(ok),
                Ok(Message::Update(e)) => match e {
                    Event::Progress(p, s) => {
                        self.info = s.clone();
                        self.started.insert(p.clone());
                        self.errors.remove(&p);
                        self.notes.remove(&p);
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
                        self.notes.insert(p.clone(), Note::Choose);
                        self.status.insert(p, "Select a provider match".into());
                    }
                    Event::Choose(p, names) => {
                        self.current = None;
                        self.progress.remove(&p);
                        self.members.insert(p.clone(), names);
                        self.notes.insert(p.clone(), Note::Choose);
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
                    Event::Skipped(p, shadowed) => {
                        self.notes.insert(
                            p,
                            if shadowed {
                                Note::Shadowed
                            } else {
                                Note::Skipped
                            },
                        );
                    }
                    Event::MediaIssue(p) => {
                        self.notes.insert(p, Note::MediaIssue);
                    }
                    _ => {}
                },
                Ok(Message::AccountSaved) => {
                    self.connected = None;
                    self.account = Credentials::default();
                    self.check_account(ctx);
                }
                Ok(Message::Done(s)) => {
                    self.counts = None;
                    if self.scope == Scope::Attention {
                        self.view_key = None;
                    }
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
        let built_in = built_in_developer().is_some();
        // Release builds carry Retroloom's developer ID; only builds without it ask.
        let developer_fields = !built_in;
        ui.label(if built_in {
            "Sign in with your ScreenScraper account."
        } else {
            "Use official developer credentials and a personal account."
        });
        Grid::new("account")
            .max_col_width(315.)
            .spacing([18., 8.])
            .show(ui, |ui| {
                let mut fields = vec![
                    ("Username", &mut self.account.username, false),
                    ("Password", &mut self.account.password, true),
                ];
                if developer_fields {
                    fields.insert(0, ("Developer ID", &mut self.account.developer_id, false));
                    fields.insert(
                        1,
                        (
                            "Developer password",
                            &mut self.account.developer_password,
                            true,
                        ),
                    );
                }
                for (name, value, password) in fields {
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
        ui.add_enabled_ui(
            self.job.is_none()
                && self.confirm.is_none()
                && self.repair.is_none()
                && self.preview_request.is_none(),
            |ui| {
                ui.horizontal(|ui| {
                    if ui.add(primary("Save to keyring")).clicked() {
                        // Clear the fields only after a successful save, so a locked
                        // keyring or an empty field doesn't lose what was typed.
                        let mut c = self.account.clone();
                        if !developer_fields {
                            c.developer_id.clear();
                            c.developer_password.clear();
                        }
                        self.start("Saving…", move |tx, _| {
                            c.save().map_err(|e| e.to_string())?;
                            let _ = tx.send(Message::AccountSaved);
                            Ok("Saved securely".into())
                        })
                    }
                    if ui.button("Test saved account").clicked() {
                        self.start("Connecting…", |tx, ctl| {
                            ctl.log.note("Testing saved account.");
                            let (c, client) = saved_account(&ctl)?;
                            let auth = tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                                .map_err(|e| e.to_string())?
                                .block_on(ctl.interruptible(client.authenticate(&c)))
                                .ok_or("Cancelled")?;
                            let _ = tx.send(Message::Connection(auth.is_ok()));
                            auth.map_err(|e| e.to_string())?;
                            Ok("Connected to ScreenScraper".into())
                        })
                    }
                    if ui.button("Forget account").clicked() {
                        self.connected = None;
                        self.account_check = None;
                        self.start("Removing…", |_, _| {
                            Credentials::forget()
                                .map(|_| "Account removed".into())
                                .map_err(|e| e.to_string())
                        })
                    }
                })
            },
        );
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
            let current = LANGUAGES
                .iter()
                .find(|(code, _)| *code == o.language)
                .map_or(o.language.as_str(), |(_, name)| name);
            ComboBox::from_id_salt("language")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (code, name) in LANGUAGES {
                        ui.selectable_value(&mut o.language, code.to_string(), name);
                    }
                });
        });
        ui.weak("Names, descriptions and genres use this language where ScreenScraper has it, and English otherwise.");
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
    fn storage_settings(&mut self, ui: &mut Ui) {
        ui.heading("Backups and logs");
        let backups = storage::backup_folder(&self.prefs.options);
        let (_, problem) = folder_setting(
            ui,
            "Gamelist backups",
            &backups,
            &mut self.prefs.options.backup_dir,
        );
        keep_setting(
            ui,
            "backups per gamelist",
            &mut self.prefs.options.keep_backups,
        );
        ui.weak("A gamelist also holds play counts, favorites and your own edits, which a new scrape can't bring back.");
        ui.add_space(6.);
        let logs = storage::log_folder(&self.prefs.log_dir);
        let (moved, problem2) = folder_setting(ui, "API logs", &logs, &mut self.prefs.log_dir);
        if moved {
            self.start_log_file();
        }
        if keep_setting(ui, "logs", &mut self.prefs.keep_logs) {
            let _ = storage::prune(
                &storage::log_folder(&self.prefs.log_dir),
                "retroloom-",
                ".log",
                self.prefs.keep_logs,
            );
        }
        ui.weak("Each session's API log is saved here as it happens. It holds no account details, URLs or file names.");
        if let Some(problem) = problem.or(problem2) {
            self.info = problem;
        }
    }

    fn library_settings(&mut self, ui: &mut Ui) {
        let o = &mut self.prefs.options;
        ui.heading("KNULLI / Batocera · gamelist.xml");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut o.policy, Policy::Skip, "Skip listed");
            ui.selectable_value(&mut o.policy, Policy::Fill, "Fill gaps");
            ui.selectable_value(&mut o.policy, Policy::Replace, "Replace scraped fields");
        });
        ui.weak("Before changing a gamelist.xml, Retroloom copies it to the backup folder below.");
        ui.add_space(10.);
        self.storage_settings(ui);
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
        ui.horizontal(|ui| {
            ui.label("API log times");
            ui.selectable_value(&mut self.prefs.log_utc, false, "Local time");
            ui.selectable_value(&mut self.prefs.log_utc, true, "UTC");
        });
        ui.add_space(10.);
        ui.heading("Updates");
        let mut check = !self.prefs.no_update_check;
        if ui
            .checkbox(&mut check, "Check for new versions once a day")
            .changed()
        {
            self.prefs.no_update_check = !check;
            if check {
                self.prefs.update_checked = 0;
                self.check_for_update(ui.ctx());
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("This is version {}.", env!("CARGO_PKG_VERSION")));
            if let Some(tag) = self.available_update() {
                ui.hyperlink_to(
                    format!("{} is available", tag.trim_start_matches('v')),
                    retroloom::updates::release_page(tag),
                );
            }
        });
        ui.weak("Retroloom asks github.com for its list of releases. Nothing else is sent.");
        ui.separator();
        ui.collapsing("Open Sans license", |ui| {
            ui.label(include_str!("../packaging/fonts/LICENSE.txt"));
        });
        ui.collapsing("Lucide icon license", |ui| {
            ui.label(include_str!("../packaging/fonts/LUCIDE-LICENSE.txt"));
        });
        ui.collapsing("Video playback licenses", |ui| {
            ui.label(include_str!("../packaging/PLAYBACK-LICENSES.txt"));
        });
    }
    fn preferences(&mut self, ctx: &Context) {
        let mut open = self.settings;
        // Read focus from the last frame, so Esc in a text field only leaves the field.
        if ctx.input(|i| i.key_pressed(Key::Escape)) && !ctx.egui_wants_keyboard_input() {
            open = false;
        }
        // Room for the Metadata tab without scrolling, smaller when the app window is.
        let size = vec2(640., 600.).min(ctx.content_rect().size() - vec2(96., 96.));
        let shown = Window::new("Settings")
            .title_bar(false)
            .fixed_size(size)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Settings");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(ghost(ic::X)).on_hover_text("Close (Esc)").clicked() {
                            open = false;
                        }
                    });
                });
                ui.add_space(4.);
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
                ScrollArea::vertical()
                    .id_salt(self.settings_tab)
                    .auto_shrink(false)
                    .show(ui, |ui| match self.settings_tab {
                        0 => self.account_settings(ui),
                        1 => self.metadata_settings(ui),
                        2 => self.artwork_settings(ui),
                        _ => self.library_settings(ui),
                    });
            });
        // A press outside the window closes it. Drop-down lists and tooltips sit
        // on higher layers, so choosing from them doesn't count as outside.
        if let Some(window) = shown
            && let Some(pos) = ctx.input(|i| {
                i.pointer
                    .primary_pressed()
                    .then(|| i.pointer.interact_pos())
                    .flatten()
            })
            && outside(ctx.layer_id_at(pos), window.response.layer_id)
        {
            open = false;
        }
        if !open {
            self.account = Credentials::default()
        }
        self.settings = open;
    }

    /// Heals, at most once per launch, a window that eframe restored too
    /// small to use. eframe 0.38 saves the window geometry on auto-save and
    /// on exit without checking whether the window is minimized, and a
    /// minimized Windows window reports a tiny inner size and an off-screen
    /// position. On the next start the position is dropped, but the size
    /// survives (`main`'s `with_min_inner_size` isn't applied to it), and
    /// with the app's own title bar there is no OS frame to drag it bigger.
    fn heal_window(&mut self, ctx: &Context) {
        if self.window_healed {
            return;
        }
        // The viewport info can be missing on the very first frame; look
        // again on the next one.
        let (inner, monitor, minimized, maximized) = ctx.input(|i| {
            let viewport = i.viewport();
            (
                viewport.inner_rect.map(|r| r.size()),
                viewport.monitor_size,
                viewport.minimized,
                viewport.maximized,
            )
        });
        let (Some(inner), Some(monitor)) = (inner, monitor) else {
            return;
        };
        if minimized.unwrap_or(false) || maximized.unwrap_or(false) {
            // Resizing a minimized window does nothing; a maximized one is
            // healthy. Keep waiting while minimized, stop once maximized.
            self.window_healed = maximized == Some(true);
            return;
        }
        self.window_healed = true;
        for command in heal_commands(inner, monitor) {
            ctx.send_viewport_cmd(command);
        }
    }
}

impl eframe::App for Desktop {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "preferences", &self.prefs)
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some((started, before_main)) = self.launched.take() {
            self.activity.log.startup(before_main, started.elapsed());
        }
        self.heal_window(&ctx);
        self.poll(&ctx);
        if self.job.is_none()
            && self.confirm.is_none()
            && self.repair.is_none()
            && self.preview_request.is_none()
            && let Some(path) =
                ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()))
            && path.is_dir()
        {
            self.scan(path)
        }
        let busy = self.job.is_some();
        let ready = !busy
            && self.confirm.is_none()
            && self.repair.is_none()
            && self.preview_request.is_none();
        if self.counts.is_none() {
            let count = |scope| {
                (0..self.rows.len())
                    .filter(|&i| self.in_scope(i, scope))
                    .count()
            };
            self.counts = Some((count(Scope::Attention), count(Scope::Missing)));
        }
        self.refresh_view();
        if self.auto_tab
            && let Some(i) = self.selected
            && self.art.cover(i) != Art::Checking
        {
            if matches!(self.art.cover(i), Art::Missing | Art::Unreadable) {
                self.tab = [1, 4, 2, 5]
                    .into_iter()
                    .find(|&t| self.rows[i].asset(t).is_some())
                    .unwrap_or(0);
            }
            self.auto_tab = false;
        }
        let indices = self.view.clone();
        if ready && !self.settings && !self.review && !ctx.egui_wants_keyboard_input() {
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
        self.chrome(ui, ready);
        self.activity.show(ui, self.prefs.log_utc);
        if !self.rows.is_empty() {
            let w = ui.available_width();
            self.sidebar(ui, w);
            self.inspector(ui, w, ready);
        }
        self.browser(ui, &indices, &chosen, ready);
        if self.collapsed || self.tab != 3 || self.selected.is_none() {
            self.player = None;
        }
        self.dialogs(&ctx, ready);
        if let Some(games) = &self.preview_request {
            let response = Modal::new(Id::unique("preview_request")).show(&ctx, |ui| {
                ui.set_width(390.);
                ui.heading("Preview changes");
                ui.label(format!("Check {} {} against ScreenScraper using your current scrape settings.", games.len(), plural(games.len())));
                ui.label("See the proposed gamelist.xml and which artwork would be downloaded. Nothing is written to your library.");
                ui.weak("Lookups use API quota. Media files are not downloaded.");
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() { ui.close(); }
                    ui.add(primary("Run preview")).clicked()
                }).inner
            });
            if response.inner {
                let games = self.preview_request.take().unwrap();
                self.scrape(games, true, false);
            } else if response.should_close() {
                self.preview_request = None;
            }
        }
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
                    ui.add_space(4.);
                    // Every scrape entry point offers the metadata refresh here; the
                    // "Refresh metadata" buttons only preselect it.
                    let policy = match self.prefs.options.policy {
                        Policy::Fill => "Fill missing fields.",
                        Policy::Skip => "Skip listed games.",
                        Policy::Replace => "Replace scraped fields and media references.",
                    };
                    ui.radio_value(&mut self.metadata_refresh, false, "Scrape with your settings");
                    ui.indent("scrape_mode", |ui| {
                        ui.weak(if self.prefs.options.media_only {
                            format!("Media only for listed games. {policy}")
                        } else {
                            policy.to_owned()
                        });
                    });
                    ui.radio_value(&mut self.metadata_refresh, true, "Refresh metadata only");
                    ui.indent("refresh_mode", |ui| {
                        ui.weak("Looks up every game again, even scraped ones, and replaces the supplied metadata. Media files and references stay unchanged.");
                    });
                    ui.add_space(4.);
                    ui.label("Existing gamelists will be backed up. ROMs stay untouched.");
                    ui.horizontal(|ui| {
                        cancel = ui.button("Cancel").clicked();
                        let label = if self.metadata_refresh { "Refresh and save" } else { "Scrape and save" };
                        go = ui.add(primary(label)).clicked();
                    });
                });
            if go {
                let games = self.confirm.take().unwrap();
                self.scrape(games, false, false)
            } else if cancel {
                self.metadata_refresh = false;
                self.confirm = None
            }
        }
        if !self.preview.is_empty() && !busy {
            let mut open = true;
            Window::new("Preview changes · Nothing saved")
                .open(&mut open)
                .default_size(vec2(640., 440.))
                .show(&ctx, |ui| {
                    ui.label(
                        "Proposed gamelist.xml. See individual game results for planned media.",
                    );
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

/// When Windows created this process. The gap between this and `main` is
/// time spent loading Retroloom before any of its code runs.
#[cfg(windows)]
fn process_started() -> Option<std::time::SystemTime> {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };
    let zero = || FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero(), zero(), zero(), zero());
    // SAFETY: the pseudo-handle from GetCurrentProcess needs no closing, and
    // every pointer is to a live FILETIME on this stack frame.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    // 100-nanosecond ticks since 1601-01-01.
    let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    let since_unix = ticks.checked_sub(116_444_736_000_000_000)?;
    Some(std::time::UNIX_EPOCH + std::time::Duration::from_nanos(since_unix.saturating_mul(100)))
}

#[cfg(not(windows))]
fn process_started() -> Option<std::time::SystemTime> {
    None
}

/// Whether this process was started as the installer's warm-up run. The
/// installer runs `retroloom --warm-up` once, hidden, while its progress
/// page is showing, so Windows Defender's first-run check of the new,
/// unsigned executable happens during setup instead of delaying the first
/// real launch. `args` are the arguments after the program name.
fn warm_up(args: impl IntoIterator<Item = OsString>) -> bool {
    args.into_iter()
        .next()
        .is_some_and(|arg| arg.as_os_str() == OsStr::new("--warm-up"))
}

/// The viewport commands that fix a window restored below `WINDOW_MIN` on a
/// monitor `monitor` points in size; empty when the window is big enough.
/// The size is the default clamped to the monitor, and never below the
/// minimum.
fn heal_commands(inner: Vec2, monitor: Vec2) -> Vec<ViewportCommand> {
    if inner.x >= WINDOW_MIN.x - HEAL_SLACK && inner.y >= WINDOW_MIN.y - HEAL_SLACK {
        return Vec::new();
    }
    let size = WINDOW_DEFAULT
        .at_most(monitor - vec2(HEAL_MARGIN, HEAL_MARGIN))
        .at_least(WINDOW_MIN);
    // eframe dropped the restored off-screen position, so the window sits on
    // the primary monitor: centre it on that monitor, measured from the
    // origin. Windows draws Retroloom's own title bar, so the outer size is
    // the inner size; elsewhere the OS decorations shift it a little.
    let position = pos2(
        ((monitor.x - size.x) / 2.).at_least(0.),
        ((monitor.y - size.y) / 2.).at_least(0.),
    );
    vec![
        ViewportCommand::InnerSize(size),
        ViewportCommand::OuterPosition(position),
        // Hold the minimum afterwards; it wasn't applied to the restored size.
        ViewportCommand::MinInnerSize(WINDOW_MIN),
    ]
}

fn main() -> eframe::Result {
    let args: Vec<OsString> = std::env::args_os().collect();
    match retroloom::dispatch::mode(args.get(1).map(OsString::as_os_str)) {
        // Checked before anything else: a warm-up run exits at once, before the
        // single-instance lock could hand it to a running window and before the
        // first argument is taken for a library path to open.
        retroloom::dispatch::Mode::WarmUp => {
            if warm_up(args.iter().skip(1).cloned()) {
                return Ok(());
            }
        }
        retroloom::dispatch::Mode::Cli => {
            // Before any output: a GUI-subsystem process has no console of its
            // own, so borrow the parent's, keeping redirected handles working.
            #[cfg(windows)]
            console::attach();
            let settings_dir = eframe::storage_dir("Retroloom");
            let env = retroloom::cli::Env::stdio(settings_dir);
            std::process::exit(retroloom::cli::run(args, &env));
        }
        retroloom::dispatch::Mode::Gui => {}
    }
    let launched = (
        std::time::Instant::now(),
        process_started().and_then(|t| std::time::SystemTime::now().duration_since(t).ok()),
    );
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
            .with_inner_size(WINDOW_DEFAULT)
            .with_decorations(!cfg!(target_os = "windows"))
            .with_min_inner_size(WINDOW_MIN)
            // Linux desktops match the window to retroloom.desktop by this name.
            // It must stay "Retroloom": eframe also names the settings folder after it.
            .with_app_id("Retroloom")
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
                    .unwrap_or_else(|| Preferences {
                        theme: ThemePreference::Dark,
                        sort: Field::Title,
                        ..Default::default()
                    }),
                info: "Ready · KNULLI / Batocera".into(),
                launched: Some(launched),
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
            theme::install(&cc.egui_ctx);
            app.start_log_file();
            app.check_account(&cc.egui_ctx);
            app.check_for_update(&cc.egui_ctx);
            // A `-psn_…` argument (older macOS, from Finder) isn't a folder.
            if let Some(root) = std::env::args_os()
                .nth(1)
                .filter(|a| !a.to_str().is_some_and(|a| a.starts_with("-psn_")))
            {
                app.scan(root.into())
            } else if let Some(last) = app.prefs.recent.first().cloned() {
                app.scan(last)
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warm_up_only_when_the_first_argument_is_exactly_the_flag() {
        assert!(warm_up([OsString::from("--warm-up")]));
        assert!(!warm_up([]));
        assert!(!warm_up([OsString::from("/userdata/roms")]));
        assert!(!warm_up([
            OsString::from("/userdata/roms"),
            OsString::from("--warm-up")
        ]));
    }

    #[test]
    fn preferences_ron_and_cli_settings_do_not_drift() {
        let temp = tempfile::tempdir().unwrap();
        let preferences = Preferences {
            options: Options {
                language: "nl".into(),
                regions: "us,eu".into(),
                width: 640,
                filename_fallback: true,
                ..Options::default()
            },
            aliases: "advance=gba".into(),
            log_dir: temp.path().join("logs"),
            keep_logs: Keep(9),
            ..Preferences::default()
        };
        let encoded = ron::to_string(&preferences).unwrap();
        let app_ron = ron::to_string(&BTreeMap::from([("preferences", encoded)])).unwrap();
        std::fs::write(temp.path().join("app.ron"), app_ron).unwrap();
        let (saved, source) = retroloom::cli::settings::read(Some(temp.path()), false).unwrap();
        assert_eq!(source, "saved");
        assert_eq!(
            ron::to_string(&saved.options).unwrap(),
            ron::to_string(&preferences.options).unwrap()
        );
        assert_eq!(saved.aliases, preferences.aliases);
        assert_eq!(saved.log_dir, preferences.log_dir);
        assert_eq!(saved.keep_logs, preferences.keep_logs);
    }

    #[test]
    fn presses_on_panels_close_settings_but_drop_downs_do_not() {
        let window = LayerId::new(Order::Middle, Id::unique("Settings"));
        assert!(outside(Some(LayerId::background()), window));
        assert!(outside(
            Some(LayerId::new(Order::Middle, Id::unique("Review"))),
            window
        ));
        assert!(outside(None, window));
        assert!(!outside(Some(window), window));
        assert!(!outside(
            Some(LayerId::new(Order::Foreground, Id::unique("popup"))),
            window
        ));
        assert!(!outside(
            Some(LayerId::new(Order::Tooltip, Id::unique("tip"))),
            window
        ));
    }

    #[test]
    fn recent_libraries_put_the_latest_first_without_duplicates() {
        let mut recent = Vec::new();
        for n in 0..10 {
            remember(&mut recent, Path::new(&format!("/lib/{n}")));
        }
        remember(&mut recent, Path::new("/lib/5"));
        assert_eq!(recent.len(), RECENT_LIBRARIES);
        assert_eq!(recent[0], Path::new("/lib/5"));
        assert_eq!(recent[1], Path::new("/lib/9"));
        assert_eq!(
            recent.iter().filter(|p| *p == Path::new("/lib/5")).count(),
            1
        );
        assert!(!recent.contains(&PathBuf::from("/lib/1")));
    }

    /// Hiding either side panel slides it to its 46-point rail over a few
    /// frames instead of jumping, and showing it slides it back.
    #[test]
    fn a_newer_release_shows_a_note_that_opens_its_page() {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut app = Desktop::default();
        let frame = |app: &mut Desktop, events: Vec<eframe::egui::Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.chrome(ui, true));
            output.textures_delta.clear();
            output
        };
        fn find(shape: &epaint::Shape, text: &str) -> Option<Rect> {
            match shape {
                epaint::Shape::Text(t) if t.galley.text() == text => {
                    Some(Rect::from_min_size(t.pos, t.galley.size()))
                }
                epaint::Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, text)),
                _ => None,
            }
        }
        let note = |output: &FullOutput| {
            output
                .shapes
                .iter()
                .find_map(|s| find(&s.shape, "Update available"))
        };
        let current = concat!("v", env!("CARGO_PKG_VERSION"));
        for tag in [None, Some("v0.0.1"), Some(current), Some("nightly")] {
            app.prefs.update = tag.map(Into::into);
            assert!(note(&frame(&mut app, vec![])).is_none(), "{tag:?}");
        }
        app.prefs.update = Some("v99.0.0".into());
        let at = note(&frame(&mut app, vec![]))
            .expect("a note for v99.0.0")
            .center();
        app.prefs.no_update_check = true;
        assert!(note(&frame(&mut app, vec![])).is_none());
        app.prefs.no_update_check = false;
        let press = |pressed| eframe::egui::Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&mut app, vec![eframe::egui::Event::PointerMoved(at)]);
        frame(&mut app, vec![press(true)]);
        let output = frame(&mut app, vec![press(false)]);
        let opened: Vec<_> = output
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                OutputCommand::OpenUrl(open) => Some(open.url.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            opened,
            ["https://github.com/divemost/divemost-retroloom/releases/tag/v99.0.0"]
        );
    }

    #[test]
    fn the_library_panel_resizes_by_dragging_its_edge() {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut app = Desktop {
            systems: vec![("gba".into(), 5), ("nes".into(), 5)],
            ..Default::default()
        };
        let mut t = 0.;
        let mut frame = |app: &mut Desktop, events: Vec<eframe::egui::Event>| {
            t += 1. / 60.;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))),
                time: Some(t),
                events,
                ..Default::default()
            };
            let mut edge = 0.;
            let mut output = ctx.run_ui(input, |ui| {
                app.sidebar(ui, 1600.);
                app.inspector(ui, 1600., true);
                edge = ui.available_rect_before_wrap().left();
            });
            output.textures_delta.clear();
            edge
        };
        let button = |pos, pressed| eframe::egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let start = (0..5).map(|_| frame(&mut app, vec![])).last().unwrap();
        let mut drag = |app: &mut Desktop, from: f32, to: f32| {
            let (a, b) = (pos2(from, 450.), pos2(to, 450.));
            frame(app, vec![eframe::egui::Event::PointerMoved(a)]);
            frame(app, vec![button(a, true)]);
            for step in 1..=10 {
                let p = a.lerp(b, step as f32 / 10.);
                frame(app, vec![eframe::egui::Event::PointerMoved(p)]);
            }
            frame(app, vec![button(b, false)]);
            (0..3).map(|_| frame(app, vec![])).last().unwrap()
        };
        // 16.8 % of 1600 points, within 174–282, as before.
        assert!((268.0..=272.).contains(&start), "{start}");
        let wider = drag(&mut app, start - 1., start + 99.);
        assert!((wider - start - 100.).abs() <= 2., "{start} → {wider}");
        // At most 440 points, and never narrower than 174.
        let widest = drag(&mut app, wider - 1., 1200.);
        assert!((438.0..=442.).contains(&widest), "{widest}");
        let narrowest = drag(&mut app, widest - 1., 100.);
        assert!((172.0..=176.).contains(&narrowest), "{narrowest}");
        assert!(!app.nav_collapsed);
        // Dragging on past the rail folds the panel into it, as on the details side.
        drag(&mut app, narrowest - 1., 20.);
        let folded = (0..30).map(|_| frame(&mut app, vec![])).last().unwrap();
        assert!(
            app.nav_collapsed && (45.0..=46.).contains(&folded),
            "{folded}"
        );
    }

    /// A folded library panel reopens by dragging its rail's edge outward,
    /// sliding back to the width it had. A drag that stays inside the rail
    /// leaves it folded.
    #[test]
    fn the_library_rail_drags_open_to_its_remembered_width() {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut app = Desktop {
            systems: vec![("gba".into(), 5), ("nes".into(), 5)],
            ..Default::default()
        };
        let mut t = 0.;
        let mut frame = |app: &mut Desktop, events: Vec<eframe::egui::Event>| {
            t += 1. / 60.;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))),
                time: Some(t),
                events,
                ..Default::default()
            };
            let mut edge = 0.;
            let mut output = ctx.run_ui(input, |ui| {
                app.sidebar(ui, 1600.);
                app.inspector(ui, 1600., true);
                edge = ui.available_rect_before_wrap().left();
            });
            output.textures_delta.clear();
            edge
        };
        let button = |pos, pressed| eframe::egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // The open width the panel must return to.
        let open = (0..5).map(|_| frame(&mut app, vec![])).last().unwrap();
        assert!((268.0..=272.).contains(&open), "{open}");
        app.nav_collapsed = true;
        let rail = (0..30).map(|_| frame(&mut app, vec![])).last().unwrap();
        assert!((45.0..=46.).contains(&rail), "{rail}");
        // The gesture, then the frames for the slide to finish.
        let mut drag = |app: &mut Desktop, from: f32, to: f32| {
            let (a, b) = (pos2(from, 450.), pos2(to, 450.));
            frame(app, vec![eframe::egui::Event::PointerMoved(a)]);
            frame(app, vec![button(a, true)]);
            for step in 1..=10 {
                let p = a.lerp(b, step as f32 / 10.);
                frame(app, vec![eframe::egui::Event::PointerMoved(p)]);
            }
            frame(app, vec![button(b, false)]);
            (0..30).map(|_| frame(app, vec![])).last().unwrap()
        };
        // A drag that stays inside the 46-point rail leaves it folded.
        let still_rail = drag(&mut app, 46., 40.);
        assert!(
            app.nav_collapsed && (45.0..=46.).contains(&still_rail),
            "{still_rail}"
        );
        // Dragging the rail's edge outward reopens the panel, and it slides
        // back to the width it had.
        let reopened = drag(&mut app, 46., 300.);
        assert!(
            !app.nav_collapsed && (reopened - open).abs() <= 2.,
            "{open} → {reopened}"
        );
    }

    /// The folded details panel reopens the same way, from its rail's edge.
    #[test]
    fn the_details_rail_drags_open_to_its_remembered_width() {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut app = Desktop::default();
        let mut t = 0.;
        let mut frame = |app: &mut Desktop, events: Vec<eframe::egui::Event>| {
            t += 1. / 60.;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))),
                time: Some(t),
                events,
                ..Default::default()
            };
            let mut edge = 0.;
            let mut output = ctx.run_ui(input, |ui| {
                app.sidebar(ui, 1600.);
                app.inspector(ui, 1600., true);
                edge = 1600. - ui.available_rect_before_wrap().right();
            });
            output.textures_delta.clear();
            edge
        };
        let button = |pos, pressed| eframe::egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // The open width the panel must return to.
        let open = (0..5).map(|_| frame(&mut app, vec![])).last().unwrap();
        assert!((428.0..=432.).contains(&open), "{open}");
        app.collapsed = true;
        let rail = (0..30).map(|_| frame(&mut app, vec![])).last().unwrap();
        assert!((45.0..=46.).contains(&rail), "{rail}");
        // The rail's left edge sits at 1600 - 46; the gesture drags it
        // outward, then the frames let the slide finish.
        let mut drag = |app: &mut Desktop, from: f32, to: f32| {
            let (a, b) = (pos2(from, 450.), pos2(to, 450.));
            frame(app, vec![eframe::egui::Event::PointerMoved(a)]);
            frame(app, vec![button(a, true)]);
            for step in 1..=10 {
                let p = a.lerp(b, step as f32 / 10.);
                frame(app, vec![eframe::egui::Event::PointerMoved(p)]);
            }
            frame(app, vec![button(b, false)]);
            (0..30).map(|_| frame(app, vec![])).last().unwrap()
        };
        // A drag that stays inside the rail leaves it folded.
        let still_rail = drag(&mut app, 1554., 1560.);
        assert!(
            app.collapsed && (45.0..=46.).contains(&still_rail),
            "{still_rail}"
        );
        // Dragging the rail's edge outward reopens the panel, and it slides
        // back to the width it had.
        let reopened = drag(&mut app, 1554., 1300.);
        assert!(
            !app.collapsed && (reopened - open).abs() <= 2.,
            "{open} → {reopened}"
        );
    }

    #[test]
    fn side_panels_slide_to_a_rail_and_back() {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut app = Desktop {
            systems: vec![("gba".into(), 5), ("nes".into(), 5)],
            ..Default::default()
        };
        let frame = |app: &mut Desktop, t: f64| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))),
                time: Some(t),
                ..Default::default()
            };
            let mut edges = (0., 0.);
            let mut output = ctx.run_ui(input, |ui| {
                app.sidebar(ui, 1600.);
                app.inspector(ui, 1600., true);
                let rest = ui.available_rect_before_wrap();
                edges = (rest.left(), 1600. - rest.right());
            });
            output.textures_delta.clear();
            edges
        };
        let mut t = 0.;
        let mut run = |app: &mut Desktop| {
            (0..40)
                .map(|_| {
                    t += 1. / 60.;
                    frame(app, t)
                })
                .collect::<Vec<_>>()
        };
        let open = *run(&mut app).last().unwrap();
        assert!(open.0 > 170. && open.1 > 240., "{open:?}");
        (app.nav_collapsed, app.collapsed) = (true, true);
        let closing = run(&mut app);
        let shut = *closing.last().unwrap();
        // The rails are 46 points; a panel's separator line can take one off.
        assert!(
            (45.0..=46.).contains(&shut.0) && (45.0..=46.).contains(&shut.1),
            "{shut:?}"
        );
        let between = |pick: fn(&(f32, f32)) -> f32, from: f32| {
            closing.iter().map(pick).any(|x| x > 47. && x < from - 1.)
        };
        assert!(between(|e| e.0, open.0), "{closing:?}");
        assert!(between(|e| e.1, open.1), "{closing:?}");
        (app.nav_collapsed, app.collapsed) = (false, false);
        assert_eq!(*run(&mut app).last().unwrap(), open);
    }

    /// A context for window-heal frames, with theme sync off so the harness
    /// doesn't emit `SetTheme` alongside the commands under test.
    fn heal_context() -> Context {
        let ctx = Context::default();
        ctx.options_mut(|options| options.sync_window_theme = false);
        ctx
    }

    /// A root `ViewportInfo` for a window restored at `inner` points on a
    /// monitor `monitor` points in size.
    fn restored(inner: Vec2, monitor: Vec2) -> ViewportInfo {
        ViewportInfo {
            inner_rect: Some(Rect::from_min_size(Pos2::ZERO, inner)),
            monitor_size: Some(monitor),
            minimized: Some(false),
            maximized: Some(false),
            ..Default::default()
        }
    }

    /// Feeds `app.heal_window` one frame with the given root viewport and
    /// returns the viewport commands that frame sent.
    fn healed_commands(
        ctx: &Context,
        app: &mut Desktop,
        info: &ViewportInfo,
    ) -> Vec<ViewportCommand> {
        let mut input = RawInput {
            screen_rect: info.inner_rect,
            ..Default::default()
        };
        input.viewports.insert(ViewportId::ROOT, info.clone());
        let mut output = ctx.run_ui(input, |ui| app.heal_window(ui.ctx()));
        output.textures_delta.clear();
        output.viewport_output[&ViewportId::ROOT].commands.clone()
    }

    #[test]
    fn a_window_restored_too_small_is_healed_once() {
        let ctx = heal_context();
        let mut app = Desktop::default();
        // The very first frame can arrive before the window info does.
        assert_eq!(
            healed_commands(&ctx, &mut app, &ViewportInfo::default()),
            vec![]
        );
        assert!(!app.window_healed);
        // What beta 2 restored on Windows: a geometry saved while the
        // window was minimized, too small to grab.
        let tiny = restored(vec2(160., 28.), vec2(1920., 1080.));
        assert_eq!(
            healed_commands(&ctx, &mut app, &tiny),
            vec![
                ViewportCommand::InnerSize(vec2(1440., 900.)),
                ViewportCommand::OuterPosition(pos2(240., 90.)),
                ViewportCommand::MinInnerSize(vec2(900., 550.)),
            ]
        );
        // At most once per launch: later frames send nothing, even while
        // the window is still tiny, and never fight a later user resize.
        assert_eq!(healed_commands(&ctx, &mut app, &tiny), vec![]);
        assert_eq!(
            healed_commands(
                &ctx,
                &mut app,
                &restored(vec2(1440., 900.), vec2(1920., 1080.))
            ),
            vec![]
        );
        assert!(app.window_healed);
    }

    #[test]
    fn a_window_at_or_above_the_minimum_is_left_alone() {
        let ctx = heal_context();
        // Exactly the minimum is a user choice, and a point or two below it
        // is rounding; both are healthy.
        for inner in [vec2(1440., 900.), vec2(900., 550.), vec2(899., 549.)] {
            let mut app = Desktop::default();
            assert_eq!(
                healed_commands(&ctx, &mut app, &restored(inner, vec2(1920., 1080.))),
                vec![],
                "{inner:?}"
            );
            assert!(app.window_healed, "{inner:?}");
        }
    }

    #[test]
    fn a_minimized_window_waits_instead_of_being_resized() {
        let ctx = heal_context();
        let mut app = Desktop::default();
        let mut tiny = restored(vec2(160., 28.), vec2(1920., 1080.));
        tiny.minimized = Some(true);
        assert_eq!(healed_commands(&ctx, &mut app, &tiny), vec![]);
        assert!(!app.window_healed);
        // Restored from the taskbar, the tiny window is healed after all.
        tiny.minimized = Some(false);
        assert_eq!(
            healed_commands(&ctx, &mut app, &tiny),
            vec![
                ViewportCommand::InnerSize(vec2(1440., 900.)),
                ViewportCommand::OuterPosition(pos2(240., 90.)),
                ViewportCommand::MinInnerSize(vec2(900., 550.)),
            ]
        );
    }

    #[test]
    fn a_maximized_window_is_never_healed() {
        let ctx = heal_context();
        let mut app = Desktop::default();
        let mut tiny = restored(vec2(160., 28.), vec2(1920., 1080.));
        tiny.maximized = Some(true);
        assert_eq!(healed_commands(&ctx, &mut app, &tiny), vec![]);
        assert!(app.window_healed);
        assert_eq!(healed_commands(&ctx, &mut app, &tiny), vec![]);
    }

    #[test]
    fn a_small_monitor_clamps_the_heal_but_not_below_the_minimum() {
        let ctx = heal_context();
        let mut app = Desktop::default();
        // 1280×720: the default shrinks to fit but stays above the minimum.
        assert_eq!(
            healed_commands(
                &ctx,
                &mut app,
                &restored(vec2(160., 28.), vec2(1280., 720.))
            ),
            vec![
                ViewportCommand::InnerSize(vec2(1232., 672.)),
                ViewportCommand::OuterPosition(pos2(24., 24.)),
                ViewportCommand::MinInnerSize(vec2(900., 550.)),
            ]
        );
        // A monitor whose margin-clamped size is below the minimum still
        // gets a usable window, centred as far as it fits.
        let mut app = Desktop::default();
        assert_eq!(
            healed_commands(&ctx, &mut app, &restored(vec2(64., 64.), vec2(800., 580.))),
            vec![
                ViewportCommand::InnerSize(vec2(900., 550.)),
                ViewportCommand::OuterPosition(pos2(0., 15.)),
                ViewportCommand::MinInnerSize(vec2(900., 550.)),
            ]
        );
    }

    /// The Windows installer states the version twice by hand; both must
    /// follow Cargo.toml, including the four-number file version.
    #[test]
    fn installer_version_matches_cargo() {
        let iss = include_str!("../packaging/retroloom.iss");
        let field = |key: &str| {
            iss.lines()
                .find_map(|l| l.strip_prefix(key))
                .unwrap_or_else(|| panic!("{key} missing"))
        };
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(field("AppVersion="), version);
        assert_eq!(
            field("OutputBaseFilename="),
            format!("Retroloom-{version}-Setup")
        );
        let (core, pre) = version.split_once('-').unwrap_or((version, ""));
        let fourth = match pre.split_once('.') {
            None if pre.is_empty() => 1000,
            Some(("alpha", n)) => n.parse::<u32>().unwrap(),
            Some(("beta", n)) => 100 + n.parse::<u32>().unwrap(),
            Some(("rc", n)) => 200 + n.parse::<u32>().unwrap(),
            _ => panic!("unexpected pre-release {pre}"),
        };
        assert_eq!(field("VersionInfoVersion="), format!("{core}.{fourth}"));
    }

    #[test]
    fn a_picked_media_tab_stays_when_another_game_is_selected() {
        let mut app = Desktop::default();
        app.select(0);
        app.tab = 1; // chosen automatically because the cover is missing
        app.select(1);
        assert_eq!((app.tab, app.auto_tab), (0, true));
        // What clicking the Video tab does.
        (app.tab, app.auto_tab, app.picked_tab) = (3, false, true);
        app.select(0);
        assert_eq!((app.tab, app.auto_tab), (3, false));
    }

    #[test]
    fn attention_follows_typed_outcomes_not_status_text() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("gba");
        std::fs::create_dir(&dir).unwrap();
        for name in ["a", "b", "c", "d"] {
            std::fs::write(dir.join(format!("{name}.gba")), b"abc").unwrap();
        }
        let (root, rows) = library(d.path().into(), String::new(), &Control::default()).unwrap();
        let mut app = Desktop {
            root,
            rows,
            ..Default::default()
        };
        let path = |i: usize| app.rows[i].rom.path.clone();
        let (a, b, c, e) = (path(0), path(1), path(2), path(3));
        let (tx, rx) = mpsc::sync_channel(32);
        for event in [
            // Wording that used to count as a problem, without a typed outcome.
            Event::Progress(
                a.clone(),
                "Skipped · Select a member · cover unavailable (x)".into(),
            ),
            Event::Skipped(a.clone(), false),
            Event::Progress(b.clone(), "Done".into()),
            Event::Skipped(b.clone(), true),
            Event::Progress(c.clone(), "Done".into()),
            Event::MediaIssue(c.clone()),
            Event::Choose(e.clone(), vec!["x.gba".into()]),
        ] {
            tx.send(Message::Update(event)).unwrap();
        }
        app.job = Some(rx);
        app.poll(&Context::default());
        let attention: Vec<bool> = (0..4).map(|i| app.in_scope(i, Scope::Attention)).collect();
        assert_eq!(attention, [false, true, true, true]);
        assert_eq!(app.last_run(0).1, "Skipped");
        assert_eq!(app.last_run(3).1, "Review");
        // Running a game again clears its outcome.
        tx.send(Message::Update(Event::Progress(
            b.clone(),
            "Hashing…".into(),
        )))
        .unwrap();
        app.poll(&Context::default());
        assert!(!app.in_scope(1, Scope::Attention));
    }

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
        std::fs::write(
            dir.join("gamelist.xml"),
            "<gameList><game><path>./game.gba</path><name>Test</name>
             <desc>Fly &amp; race</desc><retroloom_serial>ABC</retroloom_serial>
             <playcount>42</playcount><thumbnail>./box.png</thumbnail></game></gameList>",
        )
        .unwrap();
        let (_, rows) =
            library(d.path().into(), "advance=gba".into(), &Control::default()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Test");
        assert_eq!(rows[0].meta["desc"], "Fly & race");
        assert_eq!(rows[0].meta["retroloom_serial"], "ABC");
        assert_eq!(rows[0].meta["playcount"], "42");
        assert_eq!(rows[0].asset(0), Some("./box.png"));
    }
}

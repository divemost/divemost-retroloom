//! Run on a worker thread with its own Tokio runtime. One writer per system.
use crate::{
    discs,
    export::{self, GameEntry, relative},
    gamelist, media,
    metadata::{self, MediaKind},
    roms::{self, Candidate, Fingerprint, Rom, safe},
    screenscraper::{ApiError, Client, Credentials},
    systems::{self, Identity},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub trait Provider {
    fn game(
        &self,
        system: &str,
        name: &str,
        hash: Option<&Fingerprint>,
    ) -> impl Future<Output = Result<Value, ApiError>>;
    fn media(&self, url: &str, video: bool) -> impl Future<Output = Result<Vec<u8>, ApiError>>;
}
pub struct ScreenScraper<'a>(pub &'a Client, pub &'a Credentials);
impl Provider for ScreenScraper<'_> {
    async fn game(
        &self,
        system: &str,
        name: &str,
        hash: Option<&Fingerprint>,
    ) -> Result<Value, ApiError> {
        self.0.find(self.1, system, name, hash).await
    }
    async fn media(&self, url: &str, video: bool) -> Result<Vec<u8>, ApiError> {
        self.0.reserve().await?;
        media::fetch_logged(&self.0.http, url, video, &self.0.log)
            .await
            .map_err(|e| match e {
                media::DownloadError::Http(429..=431) => ApiError::RateLimited,
                media::DownloadError::Http(401 | 403) => ApiError::Authentication,
                media::DownloadError::Http(n) => ApiError::Http(n),
                media::DownloadError::Transport => ApiError::Transport,
                media::DownloadError::InvalidUrl => {
                    ApiError::InvalidResponse("Media URL rejected by HTTPS or host policy.")
                }
                media::DownloadError::TooLarge => {
                    ApiError::InvalidResponse("Media exceeds the download size limit.")
                }
                _ => ApiError::InvalidResponse("Invalid media response."),
            })
    }
}

#[derive(Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum Policy {
    Skip,
    #[default]
    Fill,
    Replace,
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    pub language: String,
    pub regions: String,
    pub kinds: Vec<MediaKind>,
    pub width: u32,
    pub policy: Policy,
    pub filename_fallback: bool,
    pub media_only: bool,
    #[serde(skip)]
    pub choices: HashMap<PathBuf, String>,
    #[serde(skip)]
    pub matches: HashMap<PathBuf, String>,
    #[serde(skip)]
    pub preview: bool,
    #[serde(skip)]
    pub repair_cover: bool,
    /// Where gamelist backups go. Empty keeps them next to the gamelist; the
    /// desktop app fills in Documents/Retroloom/Backup unless changed.
    pub backup_dir: PathBuf,
    pub keep_backups: crate::storage::Keep,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            language: "en".into(),
            regions: "eu,wor,us,jp".into(),
            kinds: vec![MediaKind::Screenshot, MediaKind::Box2d, MediaKind::Wheel],
            width: 0,
            policy: Policy::Fill,
            filename_fallback: false,
            media_only: false,
            choices: HashMap::new(),
            matches: HashMap::new(),
            preview: true,
            repair_cover: false,
            backup_dir: PathBuf::new(),
            keep_backups: Default::default(),
        }
    }
}

impl Options {
    pub fn backups(&self) -> gamelist::Backups {
        gamelist::Backups {
            dir: self.backup_dir.clone(),
            keep: self.keep_backups,
        }
    }
    /// Force a new lookup even for marked games, preserving every media reference.
    pub fn metadata_refresh(&self) -> Self {
        Self {
            repair_cover: false,
            media_only: false,
            kinds: vec![],
            policy: Policy::Replace,
            preview: false,
            ..self.clone()
        }
    }

    /// A one-off repair must not change the user's normal batch settings.
    pub fn cover_repair(&self) -> Self {
        Self {
            repair_cover: true,
            media_only: true,
            kinds: vec![MediaKind::Box2d],
            policy: Policy::Replace,
            preview: false,
            ..self.clone()
        }
    }
}

/// Import only a cover. The same validated, collision-safe storage and checked
/// XML publication as an online scrape are used for manually chosen images.
pub fn import_cover(
    root: &Path,
    rom: &Rom,
    bytes: &[u8],
    backups: &gamelist::Backups,
    ctl: &Control,
) -> io::Result<Option<PathBuf>> {
    let (dir, key) = location(root, rom)?;
    let folder = dir.file_name().and_then(|f| f.to_str());
    let before = gamelist::read(&dir)?;
    let xml = before.as_deref().unwrap_or("<gameList/>");
    let (index, unresolved) = gamelist::survey(xml, folder)?;
    if !index.contains_key(&key) && unresolved.iter().any(|path| gamelist::shadows(path, &key)) {
        return Err(io::Error::other(
            "Resolve the unmatched game path before adding artwork.",
        ));
    }
    let stem = rom
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("game");
    roms::check_cancel(&ctl.stop)?;
    let (stored, created) =
        media::place(&dir, &format!("{stem}-thumb"), bytes, false, &ctl.stop)
            .map_err(|e| io::Error::other(format!("Cannot import this cover ({e:?})")))?;
    let publish = || {
        let entry = GameEntry {
            rom: key.clone(),
            thumbnail: Some(stored.clone()),
            ..Default::default()
        };
        let after = gamelist::merge_with(xml, folder, &[entry], |tag, _| tag == "thumbnail")?;
        verify_cover(&after, folder, &key, &stored)?;
        roms::check_cancel(&ctl.stop)?;
        if after == xml {
            return Ok(None);
        }
        gamelist::commit(&dir, before.as_deref(), &after, backups)
    };
    let result = publish();
    // Don't leave an unreferenced image behind. A reused identical file stays.
    if result.is_err() && created {
        let _ = std::fs::remove_file(dir.join(&stored));
    }
    result
}

fn verify_cover(xml: &str, folder: Option<&str>, key: &str, stored: &str) -> io::Result<()> {
    let index = gamelist::index_in(xml, folder)?;
    if index.get(key).and_then(|fields| fields.get("thumbnail")) != Some(&relative(stored)?) {
        return Err(io::Error::other(
            "Cannot safely change this game's cover reference.",
        ));
    }
    Ok(())
}

#[derive(Default)]
pub struct Control {
    pub log: crate::api_log::ApiLog,
    pub stop: AtomicBool,
    pub paused: AtomicBool,
}
impl Control {
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    pub async fn wait(&self) {
        while self.paused.load(Ordering::Relaxed) && !self.stopped() {
            tokio::time::sleep(Duration::from_millis(80)).await
        }
    }
    pub async fn interruptible<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        tokio::select! {
        result=work=>Some(result),
        _=async{while !self.stopped(){tokio::time::sleep(Duration::from_millis(50)).await}}=>None
        }
    }
}

#[derive(Debug)]
pub enum Event {
    Progress(PathBuf, String),
    Choose(PathBuf, Vec<String>),
    Matches(PathBuf, Vec<String>),
    Failed(PathBuf, String),
    Preview(PathBuf, String),
    Saved(PathBuf, Option<PathBuf>),
    /// A game was prepared. It isn't in `gamelist.xml` until its system is done.
    Completed(PathBuf),
    /// A system's games were written (or needed no change). Not sent for previews
    /// or after cancellation.
    SystemDone(PathBuf),
    /// The game was skipped. `true` when it needs the user's attention (listed under
    /// a path Retroloom can't match) rather than being skipped by policy.
    Skipped(PathBuf, bool),
    /// The game was prepared, but a media type couldn't be downloaded or saved.
    MediaIssue(PathBuf),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderFailure {
    MissingCredentials,
    Authentication,
    RateLimited,
    NotFound,
    Other,
}

#[derive(Default, Debug)]
pub struct Summary {
    pub prepared: usize,
    pub skipped: usize,
    pub failed: usize,
    pub systems_written: usize,
    pub cancelled: bool,
    pub blocked: bool,
    /// Typed provider outcome for callers that must not classify display text.
    pub provider: Option<ProviderFailure>,
}

/// The system folder and `gamelist.xml` key of a ROM, checked against the file
/// system: no links or reparse points on the way, and the ROM is a file.
pub fn location(root: &Path, rom: &Rom) -> io::Result<(PathBuf, String)> {
    let (dir, key) = locate(root, rom)?;
    if !safe(root) || !contained(&dir, &key) {
        return Err(io::Error::other("ROM must be inside a system folder"));
    }
    Ok((dir, key))
}

/// Like [`location`] from the path alone, for ROMs `roms::discover` just checked.
pub fn locate(root: &Path, rom: &Rom) -> io::Result<(PathBuf, String)> {
    let bad = || io::Error::other("ROM must be inside a system folder");
    let path = rom.path.strip_prefix(root).map_err(|_| bad())?;
    let mut parts = path.components();
    let Some(std::path::Component::Normal(folder)) = parts.next() else {
        return Err(bad());
    };
    let dir = root.join(folder);
    let name = parts.as_path().to_str().ok_or_else(bad)?;
    #[cfg(windows)]
    let name = &name.replace('\\', "/");
    Ok((dir, relative(name)?))
}

pub fn contained(dir: &Path, key: &str) -> bool {
    let Ok(name) = relative(key) else {
        return false;
    };
    if !safe(dir) {
        return false;
    }
    let mut path = dir.to_owned();
    for part in name[2..].split('/') {
        path.push(part);
        if !safe(&path) {
            return false;
        }
    }
    path.is_file()
}

pub fn missing_file(dir: &Path, value: &str) -> bool {
    let Ok(key) = relative(value) else {
        return false;
    };
    let mut path = dir.to_owned();
    for part in key[2..].split('/') {
        path.push(part);
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return true,
            Ok(_) if safe(&path) => {}
            _ => return false,
        }
    }
    false
}

impl MediaKind {
    pub const ALL: [MediaKind; 6] = [
        MediaKind::Box2d,
        MediaKind::Box3d,
        MediaKind::Screenshot,
        MediaKind::Wheel,
        MediaKind::Fanart,
        MediaKind::Video,
    ];
    pub fn tag(self) -> &'static str {
        match self {
            Self::Screenshot => "image",
            Self::Box2d => "thumbnail",
            Self::Box3d => "boxart",
            Self::Wheel => "marquee",
            Self::Fanart => "fanart",
            Self::Video => "video",
        }
    }
    /// Filename suffix KNULLI's scraper uses for this media type.
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Screenshot => "image",
            Self::Box2d => "thumb",
            Self::Box3d => "box",
            Self::Wheel => "marquee",
            Self::Fanart => "fanart",
            Self::Video => "video",
        }
    }
    fn slot(self, e: &mut GameEntry) -> &mut Option<String> {
        match self {
            Self::Screenshot => &mut e.image,
            Self::Box2d => &mut e.thumbnail,
            Self::Box3d => &mut e.boxart,
            Self::Wheel => &mut e.marquee,
            Self::Fanart => &mut e.fanart,
            Self::Video => &mut e.video,
        }
    }
}

/// Media types listed for a game whose file is gone: deleted to scrape it again or
/// lost with a card. Fill looks these games up again and restores the files, even
/// when the type isn't selected in Settings and the game has a scrape marker.
fn broken_media(dir: &Path, existing: Option<&HashMap<String, String>>) -> Vec<MediaKind> {
    let Some(fields) = existing else {
        return Vec::new();
    };
    MediaKind::ALL
        .into_iter()
        .filter(|kind| {
            fields
                .get(kind.tag())
                .is_some_and(|path| !path.is_empty() && missing_file(dir, path))
        })
        .collect()
}

enum Problem {
    Error(String),
    Provider(ApiError),
    Choose(Vec<String>),
    Matches(Vec<String>),
}
impl From<io::Error> for Problem {
    fn from(e: io::Error) -> Self {
        Self::Error(e.to_string())
    }
}
impl From<ApiError> for Problem {
    fn from(e: ApiError) -> Self {
        Self::Provider(e)
    }
}

/// What a game's files say about it, worked out before any lookup.
enum Local {
    /// The file (or archive) hash and the candidate ROMs inside it.
    Cartridge(Fingerprint, Vec<Candidate>),
    Disc(discs::Plan),
    /// Arcade sets are looked up by set name only.
    Arcade,
}

fn read_local(rom: &Rom, stop: &AtomicBool) -> io::Result<Local> {
    match systems::find(&rom.system).map(|s| s.identity) {
        Some(Identity::Arcade) => Ok(Local::Arcade),
        Some(Identity::Disc) => discs::plan(rom, stop).map(Local::Disc),
        _ => roms::inspect(rom, stop)
            .map(|(container, candidates)| Local::Cartridge(container, candidates)),
    }
}

/// Hashing on a blocking thread, so the next game is read while the current one
/// waits on ScreenScraper's request pacing. Dropping it stops the hashing.
struct Prefetch {
    task: tokio::task::JoinHandle<io::Result<Local>>,
    cancel: Arc<AtomicBool>,
}

impl Prefetch {
    fn start(rom: &Rom) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let (flag, rom) = (cancel.clone(), rom.clone());
        let task = tokio::task::spawn_blocking(move || read_local(&rom, &flag));
        Self { task, cancel }
    }
    async fn finish(mut self, control: &Control) -> Result<Local, Problem> {
        match control.interruptible(&mut self.task).await {
            None => Err(Problem::Error("Cancelled".into())),
            Some(Ok(local)) => Ok(local?),
            Some(Err(_)) => Err(Problem::Error("Could not read the ROM".into())),
        }
    }
}

impl Drop for Prefetch {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct Batch<'a, P, F> {
    provider: &'a P,
    settings: &'a Options,
    control: &'a Control,
    send: F,
    seen: HashMap<Fingerprint, PathBuf>,
}

impl<P: Provider, F: FnMut(Event)> Batch<'_, P, F> {
    /// Look up a hashed cartridge ROM (or the chosen archive member), falling back
    /// to the archive hash and, when enabled, the filename.
    async fn identify(
        &mut self,
        rom: &Rom,
        container: Fingerprint,
        candidates: Vec<Candidate>,
    ) -> Result<(Value, bool, Option<PathBuf>), Problem> {
        let opt = self.settings;
        let ctl = self.control;
        let status = |text: String| Event::Progress(rom.path.clone(), text);
        let candidate = if candidates.len() == 1 {
            &candidates[0]
        } else {
            candidates
                .iter()
                .find(|c| c.member.as_ref() == opt.choices.get(&rom.path))
                .ok_or_else(|| {
                    Problem::Choose(candidates.iter().filter_map(|c| c.member.clone()).collect())
                })?
        };
        let duplicate = self
            .seen
            .insert(candidate.fingerprint.clone(), rom.path.clone());
        let outer = rom
            .path
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or_else(|| Problem::Error("Invalid filename".into()))?;
        let name = candidate
            .member
            .as_deref()
            .unwrap_or(outer)
            .rsplit('/')
            .next()
            .unwrap_or(outer);
        (self.send)(status("Identifying…".into()));
        let lookup = async {
            let mut result = self
                .provider
                .game(&rom.system, name, Some(&candidate.fingerprint))
                .await;
            if matches!(result, Err(ApiError::NotFound))
                && candidate.member.is_some()
                && candidates.len() == 1
            {
                ctl.log.note("No member match. Trying the archive hash.");
                result = self
                    .provider
                    .game(&rom.system, outer, Some(&container))
                    .await;
            }
            if matches!(result, Err(ApiError::NotFound)) {
                if !opt.filename_fallback {
                    ctl.log
                        .warning("No hash match. Filename fallback is off in Settings.");
                    return Err(ApiError::NotFound);
                }
                ctl.log.note("No hash match. Trying the filename.");
                return self
                    .provider
                    .game(&rom.system, name, None)
                    .await
                    .map(|game| (game, true));
            }
            result.map(|game| (game, false))
        };
        let (data, by_name) = ctl
            .interruptible(lookup)
            .await
            .ok_or_else(|| Problem::Error("Cancelled".into()))??;
        Ok((data, by_name, duplicate))
    }

    /// Look up a disc by its data track or image hash where ScreenScraper indexes
    /// one, then by the disc or playlist name. Formats without such a hash (CHD,
    /// PBP, CCD) go straight to the name, which is reported as a filename match.
    async fn identify_disc(
        &mut self,
        rom: &Rom,
        plan: discs::Plan,
    ) -> Result<(Value, bool, Option<PathBuf>), Problem> {
        let ctl = self.control;
        let provider = self.provider;
        let duplicate = plan
            .hash
            .as_ref()
            .and_then(|h| self.seen.insert(h.clone(), rom.path.clone()));
        (self.send)(Event::Progress(rom.path.clone(), "Identifying…".into()));
        let lookup = async {
            if let Some(hash) = &plan.hash {
                match provider.game(&rom.system, &plan.name, Some(hash)).await {
                    Err(ApiError::NotFound) => {
                        ctl.log.note("No disc hash match. Trying the disc name.")
                    }
                    other => return other.map(|game| (game, false)),
                }
            } else {
                ctl.log
                    .note("Disc format has no indexed hash. Looking up the disc name.");
            }
            provider
                .game(&rom.system, &plan.name, None)
                .await
                .map(|game| (game, true))
        };
        let (data, by_name) = ctl
            .interruptible(lookup)
            .await
            .ok_or_else(|| Problem::Error("Cancelled".into()))??;
        Ok((data, by_name, duplicate))
    }

    async fn prepare(
        &mut self,
        rom: &Rom,
        dir: &Path,
        key: String,
        existing: Option<&HashMap<String, String>>,
        local: Prefetch,
    ) -> Result<GameEntry, Problem> {
        let opt = self.settings;
        let ctl = self.control;
        let status = |text: String| Event::Progress(rom.path.clone(), text);
        if !local.task.is_finished() {
            let identity = systems::find(&rom.system).map(|s| s.identity);
            (self.send)(status(match identity {
                Some(Identity::Disc) => "Reading disc…".into(),
                _ => "Hashing…".into(),
            }));
        }
        let local = local.finish(ctl).await?;
        let arcade = matches!(local, Local::Arcade);
        let (data, by_name, duplicate) = match local {
            Local::Arcade => {
                // Arcade sets are identified by their canonical set name (`sf2.zip`).
                let set = rom
                    .path
                    .file_name()
                    .and_then(|v| v.to_str())
                    .ok_or_else(|| Problem::Error("Invalid filename".into()))?;
                (self.send)(status("Identifying arcade set…".into()));
                ctl.log.note("Arcade set. Looking up the set name.");
                let data = ctl
                    .interruptible(self.provider.game(&rom.system, set, None))
                    .await
                    .ok_or_else(|| Problem::Error("Cancelled".into()))??;
                (data, false, None)
            }
            Local::Disc(plan) => self.identify_disc(rom, plan).await?,
            Local::Cartridge(container, candidates) => {
                self.identify(rom, container, candidates).await?
            }
        };
        let regions: Vec<_> = opt
            .regions
            .split(',')
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .chain(["wor", "us", "eu", "jp", "ss"])
            .collect();
        // The selected identity is checked again on every lookup, never an array offset.
        let data = if let Some(games) = data.as_array() {
            if games.is_empty() {
                return Err(ApiError::NotFound.into());
            }
            if games.len() > 100 {
                return Err(ApiError::InvalidResponse("More than 100 game matches.").into());
            }
            let mut labels = Vec::new();
            for game in games {
                let id = game["id"]
                    .as_u64()
                    .or_else(|| game["id"].as_str()?.parse().ok())
                    .ok_or(ApiError::InvalidResponse(
                        "Match is missing a numeric game ID.",
                    ))?;
                let name = metadata::normalize(game, &opt.language, &regions)
                    .name
                    .ok_or(ApiError::InvalidResponse(
                        "No game title for the preferred or fallback regions.",
                    ))?;
                labels.push(format!("{name} (#{id})"));
            }
            let Some(i) = labels
                .iter()
                .position(|label| Some(label) == opt.matches.get(&rom.path))
            else {
                return Err(Problem::Matches(labels));
            };
            &games[i]
        } else {
            &data
        };
        let mut entry = GameEntry {
            rom: key,
            metadata: metadata::normalize(data, &opt.language, &regions),
            // Media-only runs leave metadata alone, so they don't claim a full scrape.
            scraped: (!opt.media_only).then(|| {
                export::es_timestamp(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs()),
                )
            }),
            ..Default::default()
        };
        let mut note = entry
            .metadata
            .name
            .clone()
            .ok_or(ApiError::InvalidResponse(
                "No game title for the preferred or fallback regions.",
            ))?;
        ctl.log.note(if arcade {
            "Game metadata accepted after set name lookup."
        } else if by_name {
            "Matched by filename. Verify the title before saving."
        } else {
            "Game metadata accepted after hash lookup."
        });
        if opt.preview {
            ctl.log.note("Preview only. Media downloads skipped.");
        }
        if opt.media_only {
            entry.metadata = Default::default()
        }
        if by_name {
            note.push_str(" · filename match")
        }
        if arcade {
            note.push_str(" · arcade set")
        }
        if let Some(path) = duplicate {
            note.push_str(&format!(" · duplicate of {}", path.display()))
        }
        let mut kinds = opt.kinds.clone();
        // Fill restores deleted media. Replace, metadata refresh and cover repair
        // keep to their own media types.
        if opt.policy == Policy::Fill {
            for kind in broken_media(dir, existing) {
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
            }
        }
        let mut media_issue = false;
        for &kind in &kinds {
            ctl.wait().await;
            roms::check_cancel(&ctl.stop)?;
            if opt.policy != Policy::Replace
                && existing
                    .and_then(|m| m.get(kind.tag()))
                    .is_some_and(|p| !p.is_empty() && !missing_file(dir, p))
            {
                continue;
            }
            let Some(url) = metadata::select_width(data, kind, &regions, opt.width) else {
                continue;
            };
            if opt.preview {
                note.push_str(&format!(" + {}", kind.tag()));
                continue;
            }
            (self.send)(status(format!("Downloading {}…", kind.tag())));
            ctl.log.media(kind);
            let video = kind == MediaKind::Video;
            let bytes = match ctl
                .interruptible(self.provider.media(&url, video))
                .await
                .ok_or_else(|| Problem::Error("Cancelled".into()))?
            {
                Ok(bytes) => bytes,
                // Quota and account problems stop the batch. Other media failures only
                // skip this media type and keep the game's metadata.
                Err(
                    e @ (ApiError::RateLimited
                    | ApiError::Authentication
                    | ApiError::MissingCredentials),
                ) => return Err(e.into()),
                Err(e) => {
                    ctl.log.failure(&e);
                    ctl.log.warning("Media skipped. Game metadata is kept.");
                    note.push_str(&format!(" · {} unavailable ({e})", kind.tag()));
                    media_issue = true;
                    continue;
                }
            };
            // `images/<ROM stem>-<type>.<ext>`, as KNULLI's scraper names media.
            let stem = Path::new(&entry.rom)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("game");
            let name = format!("{stem}-{}", kind.suffix());
            match media::store(dir, &name, &bytes, video, &ctl.stop) {
                Ok(path) => *kind.slot(&mut entry) = Some(path),
                Err(media::DownloadError::Cancelled) => {
                    return Err(Problem::Error("Cancelled".into()));
                }
                Err(e) => {
                    ctl.log.error(match e {
                        media::DownloadError::InvalidMedia => {
                            "Downloaded media failed format validation."
                        }
                        media::DownloadError::TooLarge => "Downloaded media exceeds size limits.",
                        _ => "Could not store downloaded media.",
                    });
                    ctl.log.warning("Media skipped. Game metadata is kept.");
                    note.push_str(&format!(" · {} not saved ({e:?})", kind.tag()));
                    media_issue = true;
                }
            }
        }
        if opt.repair_cover && entry.thumbnail.is_none() {
            return Err(Problem::Error(
                "No cover saved. Try a local image or check the API log.".into(),
            ));
        }
        (self.send)(status(note));
        if media_issue {
            (self.send)(Event::MediaIssue(rom.path.clone()));
        }
        Ok(entry)
    }
}

/// What a scrape would do with one game, decided from the local files before
/// any provider lookup.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Plan {
    /// The game needs a provider lookup.
    LookUp,
    /// The game needs no lookup, carrying the reason a run reports for it.
    Skip(&'static str),
    /// Listed under a path Retroloom can't match; scraping would duplicate it.
    Shadowed,
}

/// The decision `run` makes for one game and, when it needs no lookup, the
/// exact reason a run reports. `run` uses this, so reporting the decision on
/// its own can't drift from acting on it.
pub fn plan(
    settings: &Options,
    dir: &Path,
    existing: Option<&HashMap<String, String>>,
    unresolved: &[String],
    key: &str,
) -> Plan {
    let marker = format!("scrap:{}", export::SCRAPER);
    if existing.is_none() && unresolved.iter().any(|p| gamelist::shadows(p, key)) {
        return Plan::Shadowed;
    }
    if settings.policy == Policy::Fill && !broken_media(dir, existing).is_empty() {
        return Plan::LookUp;
    }
    // Fill skips a game once its metadata is done and every selected media type
    // is linked. A ScreenScraper marker (written by Retroloom or by
    // EmulationStation's scraper) counts as done metadata, so a marked game is
    // only looked up again to download a selected media type it lacks.
    let done = existing.is_some_and(|fields| {
        // Developer, publisher and players are often absent on ScreenScraper.
        // Requiring them would query those games again on every Fill run.
        let metadata_done = settings.media_only
            || fields.contains_key(&marker)
            || ["name", "desc"]
                .iter()
                .all(|tag| fields.get(*tag).is_some_and(|v| !v.is_empty()));
        metadata_done
            && settings.kinds.iter().all(|kind| {
                fields
                    .get(kind.tag())
                    .is_some_and(|path| contained(dir, path))
            })
    });
    if (existing.is_some() && settings.policy == Policy::Skip)
        || (settings.policy == Policy::Fill && done)
        || (settings.media_only && !settings.repair_cover && existing.is_none())
    {
        return Plan::Skip(reason(settings, existing, &marker));
    }
    Plan::LookUp
}

/// The text a run reports for a game skipped by policy. Kept beside the
/// decision it explains, so the reason can't drift from it.
fn reason(
    settings: &Options,
    existing: Option<&HashMap<String, String>>,
    marker: &str,
) -> &'static str {
    if existing.is_none() {
        "Skipped because media-only mode needs a listed game."
    } else if settings.policy == Policy::Skip {
        "Skipped because Skip listed is enabled."
    } else if !settings.media_only && existing.is_some_and(|f| f.contains_key(marker)) {
        "Skipped because this game already has a scrape marker. Use Refresh metadata to update it."
    } else {
        "Skipped because the requested fields are already present."
    }
}

pub async fn run(
    root: &Path,
    roms: &[Rom],
    provider: &impl Provider,
    settings: &Options,
    control: &Control,
    send: impl FnMut(Event),
) -> io::Result<Summary> {
    let mut batch = Batch {
        provider,
        settings,
        control,
        send,
        seen: HashMap::new(),
    };
    let mut groups = BTreeMap::new();
    for rom in roms {
        roms::check_cancel(&control.stop)?;
        let (dir, key) = location(root, rom)?;
        groups.entry(dir).or_insert_with(Vec::new).push((rom, key));
    }
    let mut summary = Summary::default();
    let mut index_in_batch = 0;
    for (dir, items) in groups {
        let before = gamelist::read(&dir)?;
        let xml = before.as_deref().unwrap_or("<gameList>\n</gameList>\n");
        let folder = dir.file_name().and_then(|f| f.to_str());
        let (index, unresolved) = gamelist::survey(xml, folder)?;
        let mut entries = Vec::new();
        // Decide up front which games need a lookup, so the next one can be hashed early.
        let skips: Vec<Plan> = items
            .iter()
            .map(|(_, key)| plan(settings, &dir, index.get(key), &unresolved, key))
            .collect();
        let mut upcoming = (0..items.len())
            .filter(|&k| skips[k] == Plan::LookUp)
            .peekable();
        let mut next: Option<(usize, Prefetch)> = None;
        for (k, (rom, key)) in items.iter().enumerate() {
            control.wait().await;
            if control.stopped() {
                break;
            }
            index_in_batch += 1;
            control.log.game(
                index_in_batch,
                roms.len(),
                crate::screenscraper::system_id(&rom.system),
            );
            let existing = index.get(key);
            match skips[k] {
                Plan::Shadowed => {
                    control.log.warning(
                        "Listed under a path Retroloom can't match. Skipped to avoid a duplicate.",
                    );
                    summary.skipped += 1;
                    (batch.send)(Event::Progress(
                        rom.path.clone(),
                        "Skipped · listed in gamelist.xml under a path Retroloom can't match"
                            .into(),
                    ));
                    (batch.send)(Event::Skipped(rom.path.clone(), true));
                    continue;
                }
                Plan::Skip(reason) => {
                    control.log.note(reason);
                    summary.skipped += 1;
                    (batch.send)(Event::Progress(rom.path.clone(), reason.into()));
                    (batch.send)(Event::Skipped(rom.path.clone(), false));
                    continue;
                }
                Plan::LookUp => {}
            }
            let local = match next.take() {
                Some((n, prefetch)) if n == k => prefetch,
                _ => Prefetch::start(rom),
            };
            // Start reading the next game to look up while this one is online.
            while upcoming.next_if(|&n| n <= k).is_some() {}
            if let Some(&n) = upcoming.peek() {
                next = Some((n, Prefetch::start(items[n].0)));
            }
            let result = batch.prepare(rom, &dir, key.clone(), existing, local).await;
            if control.stopped() {
                break;
            }
            match result {
                Ok(entry) => {
                    control.log.note("Game prepared.");
                    entries.push(entry);
                    summary.prepared += 1;
                    (batch.send)(Event::Completed(rom.path.clone()));
                }
                Err(Problem::Matches(names)) => {
                    summary.skipped += 1;
                    control
                        .log
                        .warning("Multiple matches. Choose a game in Game details.");
                    (batch.send)(Event::Matches(rom.path.clone(), names));
                }
                Err(Problem::Choose(names)) => {
                    summary.skipped += 1;
                    control
                        .log
                        .warning("Choose an archive member in Game details.");
                    (batch.send)(Event::Choose(rom.path.clone(), names));
                }
                Err(error) => {
                    summary.failed += 1;
                    let message = match error {
                        Problem::Provider(e) => {
                            control.log.failure(&e);
                            let provider = match &e {
                                ApiError::MissingCredentials => ProviderFailure::MissingCredentials,
                                ApiError::Authentication => ProviderFailure::Authentication,
                                ApiError::RateLimited => ProviderFailure::RateLimited,
                                ApiError::NotFound => ProviderFailure::NotFound,
                                _ => ProviderFailure::Other,
                            };
                            let rank = |failure| match failure {
                                ProviderFailure::NotFound => 1,
                                ProviderFailure::Other => 2,
                                ProviderFailure::MissingCredentials
                                | ProviderFailure::Authentication
                                | ProviderFailure::RateLimited => 3,
                            };
                            if summary
                                .provider
                                .is_none_or(|old| rank(old) <= rank(provider))
                            {
                                summary.provider = Some(provider);
                            }
                            summary.blocked = matches!(
                                e,
                                ApiError::RateLimited
                                    | ApiError::Authentication
                                    | ApiError::MissingCredentials
                            );
                            e.to_string()
                        }
                        Problem::Error(text) => {
                            control
                                .log
                                .error("Local processing failed. See Game details.");
                            text
                        }
                        Problem::Choose(_) | Problem::Matches(_) => unreachable!(),
                    };
                    (batch.send)(Event::Failed(rom.path.clone(), message));
                    if summary.blocked {
                        break;
                    }
                }
            }
        }
        if control.stopped() {
            break;
        }
        if !entries.is_empty() {
            // A reference to a missing file is replaced for any media type, selected or not.
            let after = gamelist::merge_with(xml, folder, &entries, |tag, value| {
                settings.policy == Policy::Replace
                    || (MediaKind::ALL.iter().any(|k| k.tag() == tag) && missing_file(&dir, value))
            })?;
            if settings.repair_cover {
                for entry in &entries {
                    if let Some(cover) = &entry.thumbnail {
                        verify_cover(&after, folder, &entry.rom, cover)?;
                    }
                }
            }
            if settings.preview {
                (batch.send)(Event::Preview(dir.clone(), after));
            } else if !control.stopped() {
                if after != xml {
                    let backup =
                        gamelist::commit(&dir, before.as_deref(), &after, &settings.backups())?;
                    summary.systems_written += 1;
                    (batch.send)(Event::Saved(dir.clone(), backup));
                }
                (batch.send)(Event::SystemDone(dir.clone()));
            }
        }
        if summary.blocked {
            break;
        }
    }
    summary.cancelled = control.stopped();
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(tag, value)| ((*tag).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn plan_decides_and_reports_what_a_run_reports() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("gba");
        std::fs::create_dir_all(dir.join("images")).unwrap();
        for name in ["a-image.png", "a-thumb.png", "a-marquee.png"] {
            std::fs::write(dir.join("images").join(name), b"png").unwrap();
        }
        let key = "./a.gba";
        // Complete for the default media types: metadata done, and every
        // selected media type linked to a file on disk.
        let complete = fields(&[
            ("name", "Mine"),
            ("desc", "Story"),
            ("scrap:ScreenScraper", "20240101T000000"),
            ("image", "./images/a-image.png"),
            ("thumbnail", "./images/a-thumb.png"),
            ("marquee", "./images/a-marquee.png"),
        ]);
        let media_only = Options {
            media_only: true,
            ..Options::default()
        };
        let unresolved = vec!["E:\\old\\a.gba".to_owned()];

        // Unlisted games are looked up, unless a gamelist entry that can't be
        // matched already lists them.
        assert_eq!(
            plan(&Options::default(), &dir, None, &[], key),
            Plan::LookUp
        );
        assert_eq!(
            plan(&Options::default(), &dir, None, &unresolved, key),
            Plan::Shadowed
        );

        // Media-only runs need a listed game, except a cover repair.
        assert_eq!(
            plan(&media_only, &dir, None, &[], key),
            Plan::Skip("Skipped because media-only mode needs a listed game.")
        );
        assert_eq!(
            plan(
                &Options {
                    repair_cover: true,
                    ..media_only.clone()
                },
                &dir,
                None,
                &[],
                key
            ),
            Plan::LookUp
        );

        // Skip listed skips any listed game.
        assert_eq!(
            plan(
                &Options {
                    policy: Policy::Skip,
                    ..Options::default()
                },
                &dir,
                Some(&complete),
                &[],
                key
            ),
            Plan::Skip("Skipped because Skip listed is enabled.")
        );

        // Fill skips complete games: by marker first, then by present fields.
        assert_eq!(
            plan(&Options::default(), &dir, Some(&complete), &[], key),
            Plan::Skip(
                "Skipped because this game already has a scrape marker. Use Refresh metadata to update it."
            )
        );
        let mut unmarked = complete.clone();
        unmarked.remove("scrap:ScreenScraper");
        assert_eq!(
            plan(&Options::default(), &dir, Some(&unmarked), &[], key),
            Plan::Skip("Skipped because the requested fields are already present.")
        );
        // Media-only runs never report the marker reason.
        assert_eq!(
            plan(&media_only, &dir, Some(&complete), &[], key),
            Plan::Skip("Skipped because the requested fields are already present.")
        );

        // Incomplete metadata is looked up, and so is a selected media type
        // whose file is gone.
        let mut no_desc = unmarked.clone();
        no_desc.remove("desc");
        assert_eq!(
            plan(&Options::default(), &dir, Some(&no_desc), &[], key),
            Plan::LookUp
        );
        let mut broken_thumb = complete.clone();
        broken_thumb.insert("thumbnail".into(), "./images/gone.png".into());
        assert_eq!(
            plan(&Options::default(), &dir, Some(&broken_thumb), &[], key),
            Plan::LookUp
        );
        // Fill restores any referenced media whose file is gone, selected or not.
        let mut broken_video = complete.clone();
        broken_video.insert("video".into(), "./videos/gone.mp4".into());
        assert_eq!(
            plan(&Options::default(), &dir, Some(&broken_video), &[], key),
            Plan::LookUp
        );
    }
}

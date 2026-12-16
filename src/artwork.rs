//! One worker per open library. Requests from visible rows take priority over
//! checking references. Dropping the channels discards results from old scans.
use super::*;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Checking,
    Ready,
    Missing,
    Unreadable,
}
impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Checking => "Checking",
            Self::Ready => "Ready",
            Self::Missing => "Missing",
            Self::Unreadable => "Needs review",
        }
    }
}

pub const TABS: [(&str, &str); 6] = [
    ("Cover", "thumbnail"),
    ("Screenshot", "image"),
    ("Logo", "marquee"),
    ("Video", "video"),
    ("3D box", "boxart"),
    ("Fanart", "fanart"),
];

impl Row {
    pub fn asset(&self, tab: usize) -> Option<&str> {
        let field = |tag: &str| {
            self.meta
                .get(tag)
                .map(String::as_str)
                .filter(|s| !s.is_empty())
        };
        field(TABS[tab].1).or_else(|| if tab == 0 { field("boxart") } else { None })
    }
    pub fn name(&self) -> &str {
        if self.title.is_empty() {
            self.filename
                .rsplit_once('.')
                .map_or(&self.filename, |(stem, _)| stem)
        } else {
            &self.title
        }
    }
}

fn check(dir: &Path, key: &str) -> State {
    if engine::contained(dir, key) {
        State::Ready
    } else if roms::safe(dir) && engine::missing_file(dir, key) {
        State::Missing
    } else {
        State::Unreadable
    }
}

pub fn read_file(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    if !roms::safe(path) || !path.is_file() {
        return Err("Choose a regular file.".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err("Media file exceeds the size limit.".into());
    }
    Ok(bytes)
}

fn load(dir: &Path, key: &str, large: bool) -> Result<ColorImage, State> {
    let state = check(dir, key);
    if state != State::Ready {
        return Err(state);
    }
    let bytes = read_file(&dir.join(key), 16 << 20).map_err(|_| State::Unreadable)?;
    let pixels = media::decode(&bytes).map_err(|_| State::Unreadable)?;
    let size = if large { 768 } else { 320 };
    let pixels = if pixels.width().max(pixels.height()) > size {
        pixels.thumbnail(size, size)
    } else {
        pixels
    };
    let rgba = pixels.into_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        &rgba,
    ))
}

type Key = (usize, usize, bool);
struct Request {
    key: Key,
    dir: PathBuf,
    path: String,
}
enum Reply {
    Checked(usize, State),
    Image(Key, Result<ColorImage, State>),
}
struct Worker {
    tx: mpsc::SyncSender<Request>,
    rx: mpsc::Receiver<Reply>,
}
#[derive(Default)]
pub struct Cache {
    worker: Option<Worker>,
    pending: HashSet<Key>,
    textures: HashMap<Key, (TextureHandle, u64)>,
    unavailable: HashMap<(usize, usize), State>,
    covers: Vec<State>,
    clock: u64,
    pub aspect: Option<f32>,
}

impl Cache {
    pub fn start(root: &Path, rows: &[Row], ctx: &Context) -> Self {
        let (tx, requests) = mpsc::sync_channel::<Request>(12);
        let (out, rx) = mpsc::sync_channel(64);
        let mut covers = vec![State::Missing; rows.len()];
        let mut checks = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            if let Some(path) = row.asset(0)
                && let Ok((dir, _)) = engine::locate(root, &row.rom)
            {
                covers[i] = State::Checking;
                checks.push((i, dir, path.to_owned()));
            }
        }
        let context = ctx.clone();
        std::thread::spawn(move || {
            let mut checks = checks.into_iter();
            loop {
                let request = match requests.try_recv() {
                    Ok(request) => request,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                    Err(mpsc::TryRecvError::Empty) => {
                        if let Some((i, dir, path)) = checks.next() {
                            if out.send(Reply::Checked(i, check(&dir, &path))).is_err() {
                                break;
                            }
                            if checks.len() % 32 == 0 {
                                context.request_repaint();
                            }
                            continue;
                        }
                        let Ok(request) = requests.recv() else { break };
                        request
                    }
                };
                let result = load(&request.dir, &request.path, request.key.2);
                if out.send(Reply::Image(request.key, result)).is_err() {
                    break;
                }
                context.request_repaint();
            }
        });
        Self {
            worker: Some(Worker { tx, rx }),
            covers,
            ..Default::default()
        }
    }

    pub fn poll(&mut self, ctx: &Context) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        let mut changed = false;
        for _ in 0..128 {
            let Ok(reply) = worker.rx.try_recv() else {
                return changed;
            };
            match reply {
                Reply::Checked(i, state) if self.covers[i] == State::Checking => {
                    self.covers[i] = state;
                    changed = true;
                }
                Reply::Checked(..) => {}
                Reply::Image(key, result) => {
                    self.pending.remove(&key);
                    let (i, tab, big) = key;
                    if tab == 0 {
                        let state = result.as_ref().map_or_else(|e| *e, |_| State::Ready);
                        changed |= self.covers[i] != state;
                        self.covers[i] = state;
                    }
                    match result {
                        Err(e) => {
                            self.unavailable.insert((i, tab), e);
                        }
                        Ok(image) => {
                            if tab == 0 && self.aspect.is_none() {
                                let [w, h] = image.resolution();
                                self.aspect = Some((h as f32 / w as f32).clamp(1., 1.35));
                            }
                            // Keep at most four inspector images and 96 library thumbnails.
                            let mut group = self.textures.iter().filter(|(k, _)| k.2 == big);
                            if group.clone().count() >= if big { 4 } else { 96 }
                                && let Some((&old, _)) =
                                    group.by_ref().min_by_key(|(_, (_, time))| *time)
                            {
                                self.textures.remove(&old);
                            }
                            self.textures.insert(
                                key,
                                (
                                    ctx.load_texture("library art", image, TextureOptions::LINEAR),
                                    self.clock,
                                ),
                            );
                        }
                    }
                }
            }
        }
        ctx.request_repaint();
        changed
    }

    pub fn cover(&self, i: usize) -> State {
        self.covers.get(i).copied().unwrap_or(State::Checking)
    }

    pub fn texture(
        &mut self,
        root: &Path,
        row: &Row,
        i: usize,
        tab: usize,
        big: bool,
    ) -> Result<TextureHandle, State> {
        let key = (i, tab, big);
        self.clock += 1;
        if let Some((tex, time)) = self.textures.get_mut(&key) {
            *time = self.clock;
            return Ok(tex.clone());
        }
        let Some(path) = row.asset(tab) else {
            return Err(State::Missing);
        };
        if let Some(&state) = self.unavailable.get(&(i, tab)) {
            return Err(state);
        }
        if tab == 0 && matches!(self.cover(i), State::Missing | State::Unreadable) {
            return Err(self.cover(i));
        }
        if !self.pending.contains(&key)
            && let Some(worker) = &self.worker
            && let Ok((dir, _)) = engine::locate(root, &row.rom)
            && worker
                .tx
                .try_send(Request {
                    key,
                    dir,
                    path: path.into(),
                })
                .is_ok()
        {
            self.pending.insert(key);
        }
        Err(State::Checking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_missing_invalid_and_untrusted() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        assert_eq!(check(dir, "./missing.png"), State::Missing);
        assert_eq!(check(dir, "../private.png"), State::Unreadable);
        std::fs::write(dir.join("broken.png"), b"abc").unwrap();
        assert!(matches!(
            load(dir, "./broken.png", false),
            Err(State::Unreadable)
        ));
        std::fs::write(
            dir.join("cover.png"),
            include_bytes!("../packaging/retroloom.png"),
        )
        .unwrap();
        assert!(load(dir, "./cover.png", true).is_ok());
    }
}

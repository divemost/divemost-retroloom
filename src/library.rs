//! Reading a library folder: which games it holds, and the metadata already
//! saved for them in each system's `gamelist.xml`.
use crate::{
    engine,
    gamelist::{self, Index},
    roms::{self, Rom},
};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// A game in a scanned library: the ROM file, the system folder it is in, its
/// key in that system's `gamelist.xml`, and the metadata saved for it.
#[derive(Debug)]
pub struct LibraryGame {
    pub rom: Rom,
    pub dir: PathBuf,
    /// The game's key in `gamelist.xml`, e.g. `./sets/a.gba`.
    pub key: String,
    pub meta: HashMap<String, String>,
}

/// Why a library couldn't be read.
#[derive(Debug)]
pub enum ReadError {
    /// An alias line wasn't `folder=system`.
    Alias,
    /// A system's `gamelist.xml` couldn't be read or indexed.
    Gamelist(PathBuf, io::Error),
    /// Reading the folder or a game failed, or the scan was cancelled.
    Io(io::Error),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Alias => f.write_str("Use folder=system for aliases"),
            Self::Gamelist(dir, e) => write!(f, "{} · {e}", dir.display()),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// Reads the games in a library folder. When `root` has a `roms` subfolder,
/// the library is that subfolder, as on Batocera and KNULLI cards. `aliases`
/// are comma-separated `folder=system` pairs; `stop` cancels the scan. The
/// games come back in `discover`'s order, each with the metadata its system's
/// `gamelist.xml` already holds. The returned path is the folder actually
/// read, which may be `root/roms`.
pub fn read(
    root: &Path,
    aliases: &str,
    stop: &AtomicBool,
) -> Result<(PathBuf, Vec<LibraryGame>), ReadError> {
    let root = if root.join("roms").is_dir() {
        root.join("roms")
    } else {
        root.to_path_buf()
    };
    let mut map = BTreeMap::new();
    for pair in aliases.split(',').filter(|v| !v.trim().is_empty()) {
        let (a, b) = pair.split_once('=').ok_or(ReadError::Alias)?;
        map.insert(a.trim().to_lowercase(), b.trim().to_lowercase());
    }
    let roms = roms::discover(&root, &map, stop)?;
    let mut games = Vec::new();
    let mut last = PathBuf::new();
    let mut index = Index::new();
    for rom in roms {
        roms::check_cancel(stop)?;
        // `discover` just checked these paths, so skip the per-file checks here.
        let (dir, key) = engine::locate(&root, &rom)?;
        if dir != last {
            let folder = dir.file_name().and_then(|f| f.to_str());
            index = gamelist::read(&dir)
                .and_then(|v| {
                    v.as_deref()
                        .map(|xml| gamelist::index_in(xml, folder))
                        .transpose()
                })
                .map_err(|e| ReadError::Gamelist(dir.clone(), e))?
                .unwrap_or_default();
            last = dir.clone();
        }
        let meta = index.remove(&key).unwrap_or_default();
        games.push(LibraryGame {
            rom,
            dir,
            key,
            meta,
        });
    }
    Ok((root, games))
}

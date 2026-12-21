//! Where Retroloom keeps its own files (gamelist backups and saved logs) and how
//! many of each it keeps.
use crate::engine::Options;
use std::{
    fs::{self, File, TryLockError},
    io,
    path::{Path, PathBuf},
};

/// How many backups or logs to keep. At least one; three unless changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Keep(pub usize);

impl Default for Keep {
    fn default() -> Self {
        Self(3)
    }
}

impl Keep {
    pub fn count(self) -> usize {
        self.0.max(1)
    }
}

/// `Documents/Retroloom/<name>`, falling back to the home folder when the system
/// has no Documents folder.
pub fn default_folder(name: &str) -> PathBuf {
    dirs::document_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Documents")))
        .unwrap_or_else(std::env::temp_dir)
        .join("Retroloom")
        .join(name)
}

/// Where gamelist backups go: the folder chosen in settings, or
/// Documents/Retroloom/Backup.
pub fn backup_folder(options: &Options) -> PathBuf {
    let dir = &options.backup_dir;
    if dir.as_os_str().is_empty() {
        default_folder("Backup")
    } else {
        dir.clone()
    }
}

/// Where the API log goes: the folder chosen in settings, or
/// Documents/Retroloom/Logs.
pub fn log_folder(dir: &Path) -> PathBuf {
    if dir.as_os_str().is_empty() {
        default_folder("Logs")
    } else {
        dir.to_path_buf()
    }
}

/// Tries to lock the file `dir/name` without waiting: `Some(handle)` when this
/// process holds the lock, `None` when another one does. The file is kept in
/// place; the OS releases the lock even after an abnormal exit. Deleting it
/// would let another process lock a different file under the same name.
pub fn try_lock(dir: &Path, name: &str) -> io::Result<Option<File>> {
    fs::create_dir_all(dir)?;
    let handle = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join(name))?;
    match handle.try_lock() {
        Ok(()) => Ok(Some(handle)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Deletes the oldest regular files named `<prefix>…<suffix>` in `folder` until
/// `keep` remain. Other files, folders and links are never touched. Returns how
/// many were deleted.
pub fn prune(folder: &Path, prefix: &str, suffix: &str, keep: Keep) -> io::Result<usize> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with(prefix) || !name.ends_with(suffix) {
            continue;
        }
        let meta = entry.path().symlink_metadata()?;
        if meta.is_file() {
            files.push((meta.modified()?, name.to_owned(), entry.path()));
        }
    }
    files.sort();
    let excess = files.len().saturating_sub(keep.count());
    for (_, _, path) in &files[..excess] {
        fs::remove_file(path)?;
    }
    Ok(excess)
}

/// A file name for `dir` (a system folder) that stays readable and unique per
/// library: the whole path with separators and unusual characters as `_`, e.g.
/// `E_roms_gba` or `media_sd_roms_gba`. Long paths keep their end, which names
/// the system.
pub fn folder_label(dir: &Path) -> String {
    use std::path::Component;
    let parts: Vec<String> = dir
        .components()
        .filter_map(|c| match c {
            Component::Prefix(p) => Some(p.as_os_str().to_string_lossy().into_owned()),
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    let clean: String = parts
        .join("_")
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '.' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim_matches(|c| c == '_' || c == '.' || c == ' ');
    let chars: Vec<char> = clean.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(100)..].iter().collect();
    let tail = tail.trim_start_matches(['_', '.', ' ']);
    if tail.is_empty() {
        "library".into()
    } else {
        tail.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prune_keeps_the_newest_matching_files_only() {
        let d = tempfile::tempdir().unwrap();
        for n in 1..=5 {
            fs::write(d.path().join(format!("gamelist-{n}.xml")), "x").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        fs::write(d.path().join("notes.xml"), "x").unwrap();
        fs::create_dir(d.path().join("gamelist-dir.xml")).unwrap();
        assert_eq!(prune(d.path(), "gamelist-", ".xml", Keep(3)).unwrap(), 2);
        let mut left: Vec<_> = fs::read_dir(d.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "gamelist-3.xml",
                "gamelist-4.xml",
                "gamelist-5.xml",
                "gamelist-dir.xml",
                "notes.xml"
            ]
        );
        // Zero still keeps one.
        prune(d.path(), "gamelist-", ".xml", Keep(0)).unwrap();
        assert!(d.path().join("gamelist-5.xml").is_file());
        assert!(!d.path().join("gamelist-4.xml").exists());
    }

    #[test]
    fn try_lock_is_per_name_and_keeps_the_lock_file_in_place() {
        let d = tempfile::tempdir().unwrap();
        // A missing folder is created, as for the settings directory.
        let fresh = d.path().join("settings");
        let first = try_lock(&fresh, "a.lock").unwrap().unwrap();
        assert!(try_lock(&fresh, "a.lock").unwrap().is_none());
        // A different name is a different lock.
        let other = try_lock(&fresh, "b.lock").unwrap();
        assert!(other.is_some());
        drop(first);
        assert!(try_lock(&fresh, "a.lock").unwrap().is_some());
        // The lock files stay behind, so a later process opens the same ones.
        assert!(fresh.join("a.lock").is_file() && fresh.join("b.lock").is_file());
    }

    #[test]
    fn labels_name_the_folder_and_stay_file_safe() {
        assert_eq!(
            folder_label(Path::new("/media/sd/roms/gba")),
            "media_sd_roms_gba"
        );
        let long = format!("/{}/roms/gba", "x".repeat(200));
        let label = folder_label(Path::new(&long));
        assert!(label.len() <= 100 && label.ends_with("_roms_gba"));
        assert_eq!(folder_label(Path::new("/")), "library");
    }
}

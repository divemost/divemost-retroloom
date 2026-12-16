use md5::{Digest, Md5};
use sha1::Sha1;
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rom {
    pub system: String,
    pub path: PathBuf,
}

pub fn scan(root: &Path) -> io::Result<Vec<Rom>> {
    discover(root, &BTreeMap::new(), &AtomicBool::new(false))
}

pub fn check_cancel(stop: &AtomicBool) -> io::Result<()> {
    if stop.load(Ordering::Relaxed) {
        Err(io::Error::other("Cancelled"))
    } else {
        Ok(())
    }
}

pub fn safe(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
        m.is_file() || m.is_dir()
    })
}

/// [`safe`] for a directory entry, from what reading the directory already
/// returned: no extra file system call per entry (Windows included).
fn plain(entry: &walkdir::DirEntry) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if !entry
            .metadata()
            .is_ok_and(|m| m.file_attributes() & 0x400 == 0)
        {
            return false;
        }
    }
    let kind = entry.file_type();
    kind.is_file() || kind.is_dir()
}

pub fn discover(
    root: &Path,
    aliases: &BTreeMap<String, String>,
    stop: &AtomicBool,
) -> io::Result<Vec<Rom>> {
    if !safe(root) {
        return Err(io::Error::other("Select a real ROM folder"));
    }
    let mut result = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        check_cancel(stop)?;
        if !safe(&entry.path()) || !entry.file_type()?.is_dir() {
            continue;
        }
        let system = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let system = aliases.get(&system).cloned().unwrap_or(system);
        let Some(profile) = crate::systems::find(&system) else {
            continue;
        };
        for item in walkdir::WalkDir::new(entry.path())
            .max_depth(32)
            .into_iter()
            .filter_entry(|e| plain(e) && !e.file_name().to_string_lossy().starts_with('.'))
        {
            check_cancel(stop)?;
            let item = item?;
            if !item.file_type().is_file() {
                continue;
            }
            let path = item.into_path();
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if profile.accepts(&ext) {
                result.push(Rom {
                    system: system.clone(),
                    path,
                });
            }
        }
    }
    result.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(crate::discs::without_playlist_discs(result))
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Fingerprint {
    pub size: u64,
    pub crc32: String,
    pub md5: String,
    pub sha1: String,
}

pub fn fingerprint(path: &Path) -> io::Result<Fingerprint> {
    let file = File::open(path)?;
    fingerprint_reader(file, u64::MAX, &AtomicBool::new(false))
}

const CHUNK: usize = 1024 * 1024;
/// Archives up to this size are read once into memory, then hashed and unpacked
/// from there, instead of being read from disk twice.
const IN_MEMORY: u64 = 64 * 1024 * 1024;

/// Read `file` (`len` bytes) into memory in chunks, checking for cancellation.
fn read_all(mut file: impl Read, len: u64, stop: &AtomicBool) -> io::Result<Vec<u8>> {
    let mut data = Vec::with_capacity(len as usize);
    let mut buf = vec![0u8; CHUNK];
    loop {
        check_cancel(stop)?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(data);
        }
        if (data.len() + n) as u64 > len {
            return Err(io::Error::other("ROM changed while reading"));
        }
        data.extend_from_slice(&buf[..n]);
    }
}

pub(crate) fn fingerprint_reader(
    mut file: impl Read,
    limit: u64,
    stop: &AtomicBool,
) -> io::Result<Fingerprint> {
    let mut crc = crc32fast::Hasher::new();
    let mut md5 = Md5::new();
    let mut sha1 = Sha1::new();
    let mut size = 0u64;
    // Large reads keep network shares (SMB) and SD card readers busy.
    let mut buf = vec![0u8; CHUNK];
    loop {
        check_cancel(stop)?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if n as u64 > limit.saturating_sub(size) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "ROM exceeds size limit",
            ));
        }
        let chunk = &buf[..n];
        crc.update(chunk);
        md5.update(chunk);
        sha1.update(chunk);
        size += n as u64;
    }
    Ok(Fingerprint {
        size,
        crc32: format!("{:08x}", crc.finalize()),
        md5: format!("{:x}", md5.finalize()),
        sha1: format!("{:x}", sha1.finalize()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_hashes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.gba");
        fs::write(&path, b"abc").unwrap();
        let hash = fingerprint(&path).unwrap();
        assert_eq!(hash.size, 3);
        assert_eq!(hash.crc32, "352441c2");
        assert_eq!(hash.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hash.sha1, "a9993e364706816aba3e25717850c26c9cd0d89d");
    }
    #[test]
    fn ignores_non_rom_files() {
        let dir = tempfile::tempdir().unwrap();
        let gba = dir.path().join("gba");
        fs::create_dir(&gba).unwrap();
        fs::write(gba.join("game.GBA"), b"abc").unwrap();
        fs::write(gba.join("_info.txt"), b"info").unwrap();
        fs::write(gba.join("gamelist.xml"), b"<gameList/>").unwrap();
        let found = scan(dir.path()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].system, "gba");
        assert_eq!(fs::read(&found[0].path).unwrap(), b"abc");
    }
}

trait ReadSeek: Read + io::Seek {}
impl<T: Read + io::Seek> ReadSeek for T {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub member: Option<String>,
    pub fingerprint: Fingerprint,
}

/// Returns all plausible candidates; the caller must resolve ambiguity.
pub fn identify(rom: &Rom) -> io::Result<Vec<Candidate>> {
    Ok(inspect(rom, &AtomicBool::new(false))?.1)
}

pub fn inspect(rom: &Rom, stop: &AtomicBool) -> io::Result<(Fingerprint, Vec<Candidate>)> {
    inspect_with(rom, stop, IN_MEMORY)
}

fn inspect_with(
    rom: &Rom,
    stop: &AtomicBool,
    in_memory: u64,
) -> io::Result<(Fingerprint, Vec<Candidate>)> {
    use crate::archives;
    let ext = rom
        .path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    use crate::systems::Identity;
    let profile = crate::systems::find(&rom.system)
        .filter(|p| p.identity != Identity::Disc && p.accepts(&ext))
        .ok_or_else(|| {
            io::Error::other("Unsupported format or disc set. Skipped without hashing.")
        })?;
    if !safe(&rom.path) {
        return Err(io::Error::other("Unsafe ROM path"));
    }
    let file = File::open(&rom.path)?;
    let len = file.metadata()?.len();
    if len > archives::MAX_BYTES {
        return Err(io::Error::other("ROM exceeds 512 MiB"));
    }
    let internal = profile.extensions;
    // Arcade sets are identified by name. Their archive is the game, not a wrapper.
    let archive =
        profile.identity != Identity::Arcade && matches!(ext.as_str(), "zip" | "7z" | "gz");
    if !archive {
        let container = fingerprint_reader(file, archives::MAX_BYTES, stop)?;
        return Ok((
            container.clone(),
            vec![Candidate {
                member: None,
                fingerprint: container,
            }],
        ));
    }
    let gz_name = rom
        .path
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    if ext == "gz" && !archives::supported(gz_name, internal) {
        return Err(io::Error::other(
            "Use a supported inner extension before .gz",
        ));
    }
    let unpack = |source: &mut dyn ReadSeek| -> io::Result<Vec<(String, Fingerprint)>> {
        if ext == "gz" {
            let hash = archives::gzip(io::BufReader::new(source), stop)?;
            Ok(vec![(gz_name.to_owned(), hash)])
        } else {
            archives::members(source, len, internal, ext == "7z", stop)
        }
    };
    let (container, members) = if len <= in_memory {
        let data = read_all(file, len, stop)?;
        let container = fingerprint_reader(&data[..], archives::MAX_BYTES, stop)?;
        (container, unpack(&mut io::Cursor::new(&data[..]))?)
    } else {
        let container = fingerprint_reader(file, archives::MAX_BYTES, stop)?;
        (container, unpack(&mut File::open(&rom.path)?)?)
    };
    if members.is_empty() {
        return Err(io::Error::other("Archive has no supported ROM"));
    }
    Ok((
        container,
        members
            .into_iter()
            .map(|(name, fingerprint)| Candidate {
                member: Some(name),
                fingerprint,
            })
            .collect(),
    ))
}

#[cfg(test)]
mod identification_tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn gzip_matches_raw_rom() {
        let dir = tempfile::tempdir().unwrap();
        let gba = dir.path().join("gba");
        fs::create_dir(&gba).unwrap();
        let raw = gba.join("game.gba");
        fs::write(&raw, b"abc").unwrap();
        let compressed = gba.join("game.gba.gz");
        let mut writer = flate2::write::GzEncoder::new(
            File::create(&compressed).unwrap(),
            flate2::Compression::default(),
        );
        writer.write_all(b"abc").unwrap();
        writer.finish().unwrap();
        let games = scan(dir.path()).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(
            identify(&games[0]).unwrap()[0].fingerprint,
            identify(&games[1]).unwrap()[0].fingerprint
        );
    }

    #[test]
    fn archives_hash_the_same_from_memory_or_disk() {
        let dir = tempfile::tempdir().unwrap();
        let gba = dir.path().join("gba");
        fs::create_dir(&gba).unwrap();
        let mut zip = zip::ZipWriter::new(File::create(gba.join("pair.zip")).unwrap());
        for (name, data) in [("one.gba", b"abc"), ("two.gba", b"xyz")] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        let mut gz = flate2::write::GzEncoder::new(
            File::create(gba.join("game.gba.gz")).unwrap(),
            flate2::Compression::default(),
        );
        gz.write_all(b"abc").unwrap();
        gz.finish().unwrap();
        let stop = AtomicBool::new(false);
        for rom in scan(dir.path()).unwrap() {
            let memory = inspect_with(&rom, &stop, u64::MAX).unwrap();
            let disk = inspect_with(&rom, &stop, 0).unwrap();
            assert_eq!(memory, disk);
            assert_eq!(memory.0, fingerprint(&rom.path).unwrap());
            assert!(memory.1.iter().any(|c| c.fingerprint.crc32 == "352441c2"));
        }
        assert!(
            inspect_with(
                &scan(dir.path()).unwrap()[0],
                &AtomicBool::new(true),
                u64::MAX
            )
            .is_err()
        );
    }
}

use std::{fs::{self, File}, io::{self, Read}, path::{Path, PathBuf}};
use md5::{Md5, Digest};
use sha1::Sha1;

#[derive(Debug, PartialEq, Eq)]
pub struct Rom {
    pub system: String,
    pub path: PathBuf,
}

fn extensions(system: &str) -> &'static [&'static str] {
    match system {
        "gba" => &["gba", "zip", "7z"],
        "gb" => &["gb", "zip", "7z"],
        "gbc" => &["gbc", "zip", "7z"],
        "nes" => &["nes", "fds", "zip", "7z"],
        "snes" => &["sfc", "smc", "zip", "7z"],
        "megadrive" => &["md", "gen", "bin", "zip", "7z"],
        "psx" => &["cue", "chd", "pbp", "m3u"],
        _ => &[],
    }
}

pub fn scan(root: &Path) -> io::Result<Vec<Rom>> {
    let mut result = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() { continue; }
        let system = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let allowed = extensions(&system);
        if allowed.is_empty() { continue; }
        for item in fs::read_dir(entry.path())? {
            let item = item?;
            if !item.file_type()?.is_file() { continue; }
            let path = item.path();
            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
            if allowed.contains(&ext.as_str()) {
                result.push(Rom { system: system.clone(), path });
            }
        }
    }
    result.sort_by(|a,b| a.path.cmp(&b.path));
    Ok(result)
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Fingerprint {
    pub size: u64,
    pub crc32: String,
    pub md5: String,
    pub sha1: String,
}

pub fn fingerprint(path: &Path) -> io::Result<Fingerprint> {
    let file = File::open(path)?;
    fingerprint_reader(file, u64::MAX)
}

pub(crate) fn fingerprint_reader(mut file: impl Read, limit: u64) -> io::Result<Fingerprint> {
    let mut crc = crc32fast::Hasher::new();
    let mut md5 = Md5::new();
    let mut sha1 = Sha1::new();
    let mut size = 0u64;
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 { break; }
        if n as u64 > limit.saturating_sub(size) { return Err(io::Error::new(io::ErrorKind::InvalidData, "ROM exceeds size limit")); }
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

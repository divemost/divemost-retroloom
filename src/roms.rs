use md5::{Digest, Md5};
use sha1::Sha1;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub struct Rom {
    pub system: String,
    pub path: PathBuf,
}

fn extensions(system: &str) -> &'static [&'static str] {
    match system {
        "gba" => &["gba", "zip", "7z", "gz"],
        "gb" => &["gb", "zip", "7z", "gz"],
        "gbc" => &["gbc", "zip", "7z", "gz"],
        "nes" => &["nes", "fds", "zip", "7z", "gz"],
        "snes" => &["sfc", "smc", "zip", "7z", "gz"],
        "megadrive" => &["md", "gen", "bin", "zip", "7z", "gz"],
        "psx" => &["cue", "chd", "pbp", "m3u"],
        _ => &[],
    }
}

pub fn scan(root: &Path) -> io::Result<Vec<Rom>> {
    let mut result = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let system = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let allowed = extensions(&system);
        if allowed.is_empty() {
            continue;
        }
        for item in fs::read_dir(entry.path())? {
            let item = item?;
            if !item.file_type()?.is_file() {
                continue;
            }
            let path = item.path();
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if allowed.contains(&ext.as_str()) {
                result.push(Rom {
                    system: system.clone(),
                    path,
                });
            }
        }
    }
    result.sort_by(|a, b| a.path.cmp(&b.path));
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

#[derive(Debug, PartialEq, Eq)]
pub struct Candidate {
    pub member: Option<String>,
    pub fingerprint: Fingerprint,
}

/// Returns all plausible candidates; the caller must resolve ambiguity.
pub fn identify(rom: &Rom) -> io::Result<Vec<Candidate>> {
    let ext = rom
        .path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let allowed = extensions(&rom.system);
    match ext.as_str() {
        "zip" => {
            let internal: Vec<_> = allowed
                .iter()
                .copied()
                .filter(|e| !matches!(*e, "zip" | "7z" | "gz"))
                .collect();
            let members = crate::archives::zip_members(&rom.path, &internal)?;
            if members.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "No supported ROM inside ZIP",
                ));
            }
            Ok(members
                .into_iter()
                .map(|(name, fingerprint)| Candidate {
                    member: Some(name),
                    fingerprint,
                })
                .collect())
        }
        "gz" => {
            let stem = rom.path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let inner = Path::new(stem)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !allowed.contains(&inner.as_str()) || matches!(inner.as_str(), "zip" | "7z" | "gz") {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Unsupported gzip ROM extension",
                ));
            }
            Ok(vec![Candidate {
                member: Some(stem.to_owned()),
                fingerprint: crate::archives::gzip_fingerprint(&rom.path)?,
            }])
        }
        "7z" => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "7z decoding not implemented yet",
        )),
        _ => Ok(vec![Candidate {
            member: None,
            fingerprint: fingerprint(&rom.path)?,
        }]),
    }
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
}

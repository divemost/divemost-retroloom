//! Disc identification. Disc images are never modified or extracted.
//!
//! - CUE: hash the first data track (`FILE … BINARY` followed by a non-audio
//!   `TRACK`), the way Redump hashes tracks.
//! - ISO: hash the image itself.
//! - M3U: identify disc 1, but look the game up by the playlist's name.
//! - CHD, PBP, CCD: no hash ScreenScraper indexes, so look up the filename.
//!
//! CUE and M3U files are untrusted text. They may only name files inside the
//! descriptor's own folder (M3U may also use subfolders of it). No absolute
//! paths, `..`, links or reparse points, and no nested playlists.
use crate::roms::{Fingerprint, Rom, fingerprint_reader, safe};
use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// Largest track or image hashed. A CD data track is at most ~870 MB.
pub const MAX_TRACK: u64 = 1024 * 1024 * 1024;
const MAX_DESCRIPTOR: u64 = 64 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    /// Name sent to ScreenScraper (`romnom`): the CUE, ISO, CHD or M3U filename.
    pub name: String,
    /// Hash of the data track or image, when the format has one ScreenScraper indexes.
    pub hash: Option<Fingerprint>,
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason.to_owned())
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn read_descriptor(path: &Path) -> io::Result<String> {
    if !safe(path) || !path.is_file() {
        return Err(invalid("Unsafe disc descriptor"));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_DESCRIPTOR + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_DESCRIPTOR {
        return Err(invalid("Disc descriptor exceeds 64 KiB"));
    }
    // Descriptors are often Latin-1. Only ASCII matters for keywords; names
    // with other bytes simply won't resolve.
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Join `name` below `dir`, checking every component. `nested` allows subfolders.
fn confined(dir: &Path, name: &str, nested: bool) -> io::Result<PathBuf> {
    let name = name.trim();
    let bad = name.is_empty()
        || name.len() > 1024
        || name.contains(['\\', ':', '\u{fffd}'])
        || name.chars().any(char::is_control)
        || name.starts_with('/')
        || (!nested && name.contains('/'));
    if bad {
        return Err(invalid("Disc descriptor names a file outside its folder"));
    }
    let mut path = dir.to_owned();
    for part in name.split('/') {
        if matches!(part, "" | "." | "..") {
            return Err(invalid("Disc descriptor names a file outside its folder"));
        }
        path.push(part);
        if !safe(&path) {
            return Err(invalid("Disc descriptor names a missing or unsafe file"));
        }
    }
    if !path.is_file() {
        return Err(invalid("Disc descriptor names a missing or unsafe file"));
    }
    Ok(path)
}

/// The file holding the first data track of a CUE sheet.
pub fn first_data_track(cue: &Path) -> io::Result<PathBuf> {
    let text = read_descriptor(cue)?;
    let dir = cue.parent().ok_or_else(|| invalid("Invalid CUE path"))?;
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        let keyword = line
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        match keyword.as_str() {
            "FILE" => {
                let rest = line[4..].trim();
                let name = if let Some(quoted) = rest.strip_prefix('"') {
                    quoted.split('"').next()
                } else {
                    rest.split_whitespace().next()
                };
                current = name.map(str::to_owned);
            }
            "TRACK" => {
                let mode = line.split_whitespace().nth(2).unwrap_or_default();
                if !mode.eq_ignore_ascii_case("AUDIO")
                    && let Some(file) = &current
                {
                    return confined(dir, file, false);
                }
            }
            _ => {}
        }
    }
    Err(invalid("CUE sheet has no data track"))
}

/// The first disc an M3U playlist lists.
pub fn first_disc(m3u: &Path) -> io::Result<PathBuf> {
    let text = read_descriptor(m3u)?;
    let dir = m3u.parent().ok_or_else(|| invalid("Invalid M3U path"))?;
    let entry = text
        .lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .ok_or_else(|| invalid("M3U playlist is empty"))?;
    confined(dir, &entry.replace('\\', "/"), true)
}

fn hash_file(path: &Path, stop: &AtomicBool) -> io::Result<Option<Fingerprint>> {
    if !safe(path) {
        return Err(invalid("Unsafe disc image"));
    }
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_TRACK {
        // Too large to hash in reasonable time; fall back to the name.
        return Ok(None);
    }
    fingerprint_reader(file, MAX_TRACK, stop).map(Some)
}

/// How to identify one disc image or playlist.
pub fn plan(rom: &Rom, stop: &AtomicBool) -> io::Result<Plan> {
    let name = rom
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("Invalid filename"))?
        .to_owned();
    let mut target = rom.path.clone();
    if extension(&target) == "m3u" {
        target = first_disc(&rom.path)?;
        if extension(&target) == "m3u" {
            return Err(invalid("Nested M3U playlists aren't supported"));
        }
    }
    let hash = match extension(&target).as_str() {
        "cue" => hash_file(&first_data_track(&target)?, stop)?,
        "iso" => hash_file(&target, stop)?,
        _ => None,
    };
    Ok(Plan { name, hash })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn rom(path: PathBuf) -> Rom {
        Rom {
            system: "psx".into(),
            path,
        }
    }

    #[test]
    fn cue_hashes_first_data_track_not_audio() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("Game (Track 1).bin"), b"abc").unwrap();
        fs::write(d.path().join("Game (Track 2).bin"), b"audio").unwrap();
        fs::write(
            d.path().join("Game.cue"),
            "REM test\r\nFILE \"Game (Track 1).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n\
             FILE \"Game (Track 2).bin\" BINARY\r\n  TRACK 02 AUDIO\r\n",
        )
        .unwrap();
        let plan = plan(&rom(d.path().join("Game.cue")), &AtomicBool::new(false)).unwrap();
        assert_eq!(plan.name, "Game.cue");
        assert_eq!(plan.hash.unwrap().crc32, "352441c2");
    }

    #[test]
    fn m3u_uses_playlist_name_and_disc_one() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join(".discs")).unwrap();
        fs::write(d.path().join(".discs/d1.bin"), b"abc").unwrap();
        fs::write(
            d.path().join(".discs/d1.cue"),
            "FILE d1.bin BINARY\nTRACK 01 MODE1/2352\n",
        )
        .unwrap();
        fs::write(
            d.path().join("Saga.m3u"),
            "\u{feff}# discs\n.discs/d1.cue\n.discs/d2.cue\n",
        )
        .unwrap();
        let plan = plan(&rom(d.path().join("Saga.m3u")), &AtomicBool::new(false)).unwrap();
        assert_eq!(plan.name, "Saga.m3u");
        assert_eq!(plan.hash.unwrap().crc32, "352441c2");
    }

    #[test]
    fn chd_is_identified_by_name() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("Game.chd"), b"MComprHD").unwrap();
        let plan = plan(&rom(d.path().join("Game.chd")), &AtomicBool::new(false)).unwrap();
        assert_eq!((plan.name.as_str(), plan.hash), ("Game.chd", None));
    }

    #[test]
    fn descriptors_cannot_escape_their_folder() {
        let outer = tempfile::tempdir().unwrap();
        let d = outer.path().join("psx");
        fs::create_dir(&d).unwrap();
        fs::write(outer.path().join("secret.bin"), b"abc").unwrap();
        for target in [
            "../secret.bin",
            "/etc/passwd",
            "C:\\x.bin",
            "sub/x.bin",
            "missing.bin",
        ] {
            fs::write(
                d.join("a.cue"),
                format!("FILE \"{target}\" BINARY\nTRACK 01 MODE1/2048\n"),
            )
            .unwrap();
            assert!(first_data_track(&d.join("a.cue")).is_err(), "{target}");
        }
        for target in ["../secret.bin", "/etc/passwd", "a.m3u"] {
            fs::write(d.join("a.m3u"), target).unwrap();
            assert!(
                plan(&rom(d.join("a.m3u")), &AtomicBool::new(false)).is_err(),
                "{target}"
            );
        }
        fs::write(d.join("audio.cue"), "FILE a.bin BINARY\nTRACK 01 AUDIO\n").unwrap();
        assert!(first_data_track(&d.join("audio.cue")).is_err());
        fs::write(d.join("big.cue"), vec![b' '; MAX_DESCRIPTOR as usize + 1]).unwrap();
        assert!(first_data_track(&d.join("big.cue")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn linked_tracks_are_refused() {
        let outer = tempfile::tempdir().unwrap();
        let d = outer.path().join("psx");
        fs::create_dir(&d).unwrap();
        fs::write(outer.path().join("real.bin"), b"abc").unwrap();
        std::os::unix::fs::symlink(outer.path().join("real.bin"), d.join("t.bin")).unwrap();
        fs::write(d.join("a.cue"), "FILE t.bin BINARY\nTRACK 01 MODE1/2048\n").unwrap();
        assert!(first_data_track(&d.join("a.cue")).is_err());
    }
}

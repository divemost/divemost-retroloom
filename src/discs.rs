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
/// Join `name` below `dir` by text alone. `nested` allows subfolders.
fn lexical(dir: &Path, name: &str, nested: bool) -> io::Result<PathBuf> {
    let name = name.trim();
    let bad = name.is_empty()
        || name.len() > 1024
        || name.contains(['\\', ':', '\u{fffd}'])
        || name.chars().any(char::is_control)
        || name.starts_with('/')
        || (!nested && name.contains('/'))
        || name.split('/').any(|part| matches!(part, "" | "." | ".."));
    if bad {
        return Err(invalid("Disc descriptor names a file outside its folder"));
    }
    Ok(name
        .split('/')
        .fold(dir.to_owned(), |path, part| path.join(part)))
}

/// [`lexical`], then require a regular file with no link or reparse point in
/// any component below `dir`.
fn confined(dir: &Path, name: &str, nested: bool) -> io::Result<PathBuf> {
    let path = lexical(dir, name, nested)?;
    let mut current = dir.to_owned();
    for part in path
        .strip_prefix(dir)
        .map_err(|_| invalid("Invalid path"))?
        .components()
    {
        current.push(part);
        if !safe(&current) {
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
fn entries(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.replace('\\', "/"))
}

pub fn first_disc(m3u: &Path) -> io::Result<PathBuf> {
    let text = read_descriptor(m3u)?;
    let dir = m3u.parent().ok_or_else(|| invalid("Invalid M3U path"))?;
    let entry = entries(&text)
        .next()
        .ok_or_else(|| invalid("M3U playlist is empty"))?;
    confined(dir, &entry, true)
}

/// Most discs one playlist may list. Larger files are probably not playlists.
const MAX_PLAYLIST_ENTRIES: usize = 64;

/// Paths of the discs an M3U playlist lists inside its folder, by text alone.
/// They're only used to hide those discs from the library, so a listed file
/// doesn't have to exist, and its case may differ (playlists from Windows).
pub fn listed_discs(m3u: &Path) -> Vec<PathBuf> {
    let (Ok(text), Some(dir)) = (read_descriptor(m3u), m3u.parent()) else {
        return Vec::new();
    };
    entries(&text)
        .take(MAX_PLAYLIST_ENTRIES)
        .filter_map(|entry| lexical(dir, &entry, true).ok())
        .collect()
}

/// Drop discs that a playlist in the same list already covers, so a multi-disc
/// game is listed and scraped once, through its M3U. Paths compare without case
/// because FAT and exFAT cards ignore it.
pub fn without_playlist_discs(roms: Vec<Rom>) -> Vec<Rom> {
    let key = |p: &Path| p.to_string_lossy().to_lowercase();
    let listed: std::collections::HashSet<String> = roms
        .iter()
        .filter(|r| extension(&r.path) == "m3u")
        .flat_map(|r| listed_discs(&r.path))
        .map(|p| key(&p))
        .collect();
    roms.into_iter()
        .filter(|r| extension(&r.path) == "m3u" || !listed.contains(&key(&r.path)))
        .collect()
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
    fn discs_listed_by_a_playlist_are_dropped() {
        let d = tempfile::tempdir().unwrap();
        let psx = d.path().join("psx");
        fs::create_dir_all(psx.join("sub")).unwrap();
        for name in [
            "Saga (Disc 1).chd",
            "sub/Saga (Disc 2).CHD",
            "Solo.chd",
            "Other.chd",
        ] {
            fs::write(psx.join(name), b"MComprHD").unwrap();
        }
        // Mixed case and backslashes, as playlists made on Windows often have.
        fs::write(
            psx.join("Saga.m3u"),
            "saga (disc 1).chd\nsub\\Saga (Disc 2).chd\n../Other.chd\nmissing.chd\n",
        )
        .unwrap();
        let names: Vec<_> = crate::roms::scan(d.path())
            .unwrap()
            .into_iter()
            .map(|r| {
                r.path
                    .strip_prefix(&psx)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["Other.chd", "Saga.m3u", "Solo.chd"]);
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

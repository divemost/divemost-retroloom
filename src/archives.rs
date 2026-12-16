use crate::roms::{Fingerprint, check_cancel, fingerprint_reader};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
    sync::atomic::AtomicBool,
};

pub(crate) const MAX_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;

pub(crate) fn supported(name: &str, exts: &[&str]) -> bool {
    Path::new(name)
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|ext| exts.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

pub fn zip_members(path: &Path, exts: &[&str]) -> io::Result<Vec<(String, Fingerprint)>> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    members(file, len, exts, false, &AtomicBool::new(false))
}

fn invalid() -> io::Error {
    io::Error::other("Unsafe, corrupt, encrypted or oversized archive")
}

// Bound the central directory before the ZIP parser allocates its entry table.
// Cartridge libraries don't need split archives or ZIP64.
fn check_directory(file: &mut (impl Read + Seek), len: u64) -> io::Result<()> {
    let size = len.min(65557);
    file.seek(SeekFrom::End(-(size as i64)))?;
    let mut tail = vec![0; size as usize];
    file.read_exact(&mut tail)?;
    let pos = tail
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .ok_or_else(invalid)?;
    let end = &tail[pos..];
    if end.len() < 22
        || end.len() != 22 + u16::from_le_bytes([end[20], end[21]]) as usize
        || end[4..8] != [0; 4]
        || end[8..10] != end[10..12]
        || usize::from(u16::from_le_bytes([end[10], end[11]])) > MAX_ENTRIES
        || u32::from_le_bytes(end[12..16].try_into().unwrap()) > 8 * 1024 * 1024
        || (pos >= 20 && &tail[pos - 20..pos - 16] == b"PK\x06\x07")
    {
        return Err(invalid());
    }
    file.rewind()
}

/// Hash the supported members of a ZIP or 7z archive read from `file` (`len` bytes),
/// which may be the open file or the archive already loaded into memory.
pub(crate) fn members<R: Read + Seek>(
    mut file: R,
    len: u64,
    exts: &[&str],
    seven: bool,
    stop: &AtomicBool,
) -> io::Result<Vec<(String, Fingerprint)>> {
    if len > MAX_BYTES {
        return Err(invalid());
    }
    let mut remaining = MAX_BYTES;
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    let mut visit = |name: &str, size: u64, reader: &mut dyn Read| -> io::Result<()> {
        check_cancel(stop)?;
        if size > remaining
            || name.len() > 1024
            || name.contains(['\\', ':'])
            || name.chars().any(char::is_control)
            || name.split('/').any(|p| matches!(p, "" | "." | ".."))
            || !seen.insert(name.to_owned())
        {
            return Err(invalid());
        }
        remaining -= size;
        if seven || supported(name, exts) {
            let hash = fingerprint_reader(reader, size, stop)?;
            if hash.size != size {
                return Err(invalid());
            }
            if supported(name, exts) {
                result.push((name.to_owned(), hash))
            }
        }
        Ok(())
    };
    if seven {
        let mut archive =
            sevenz_rust2::ArchiveReader::new_with_memory_limit(file, Default::default(), 96 * 1024)
                .map_err(|_| invalid())?;
        let info = archive.archive();
        let unpacked = info
            .blocks
            .iter()
            .try_fold(0u64, |sum, block| sum.checked_add(block.get_unpack_size()));
        if unpacked.is_none_or(|n| n > MAX_BYTES) {
            return Err(invalid());
        }
        if info.files.len() > MAX_ENTRIES
            || info.files.iter().enumerate().any(|(i, f)| {
                info.is_file_encrypted(i)
                    || f.is_anti_item
                    || f.windows_attributes & 0x400 != 0
                    || (f.windows_attributes >> 16) & 0xf000 == 0xa000
            })
        {
            return Err(invalid());
        }
        archive
            .for_each_entries(|entry, reader| {
                if entry.is_directory && entry.has_stream {
                    return Err(invalid().into());
                }
                if !entry.is_directory {
                    visit(&entry.name, entry.size, reader)?;
                }
                Ok(true)
            })
            .map_err(|_| invalid())?;
    } else {
        check_directory(&mut file, len)?;
        let mut archive = zip::ZipArchive::new(file).map_err(|_| invalid())?;
        if archive.len() > MAX_ENTRIES {
            return Err(invalid());
        }
        for i in 0..archive.len() {
            let mut item = archive.by_index(i).map_err(|_| invalid())?;
            if item.is_symlink() || item.enclosed_name().is_none() || item.encrypted() {
                return Err(invalid());
            }
            if item.is_file() {
                let name = item.name().map_err(|_| invalid())?.into_owned();
                visit(&name, item.size(), &mut item)?;
            }
        }
    }
    Ok(result)
}

pub fn gzip_fingerprint(path: &Path) -> io::Result<Fingerprint> {
    gzip(BufReader::new(File::open(path)?), &AtomicBool::new(false))
}
/// Hash the decompressed contents of a gzip stream, rejecting trailing data.
pub(crate) fn gzip(source: impl io::BufRead, stop: &AtomicBool) -> io::Result<Fingerprint> {
    let mut decoder = flate2::bufread::GzDecoder::new(source);
    let hash = fingerprint_reader(&mut decoder, MAX_BYTES, stop)?;
    if decoder.into_inner().read(&mut [0])? != 0 {
        return Err(invalid());
    }
    Ok(hash)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn hashes_zip_contents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("game.zip");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        zip.start_file("game.gba", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"abc").unwrap();
        zip.finish().unwrap();
        let entries = zip_members(&path, &["gba"]).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].1.crc32, "352441c2");
    }
}

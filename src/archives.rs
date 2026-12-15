use crate::roms::{Fingerprint, fingerprint_reader};
use std::{fs::File, io, path::Path};

const MAX_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;

pub fn zip_members(path: &Path, extensions: &[&str]) -> io::Result<Vec<(String, Fingerprint)>> {
    let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(io::Error::other)?;
    if archive.len() > MAX_ENTRIES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Too many archive entries",
        ));
    }
    let mut remaining = MAX_BYTES;
    let mut result = Vec::new();
    for index in 0..archive.len() {
        let mut member = archive.by_index(index).map_err(io::Error::other)?;
        if !member.is_file() || member.enclosed_name().is_none() {
            continue;
        }
        let name = member.name().to_owned();
        let ext = Path::new(&name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if !extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)) {
            continue;
        }
        if member.size() > remaining {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Archive exceeds expansion limit",
            ));
        }
        let hash = fingerprint_reader(&mut member, remaining)?;
        remaining -= hash.size;
        result.push((name, hash));
    }
    Ok(result)
}

pub fn gzip_fingerprint(path: &Path) -> io::Result<Fingerprint> {
    fingerprint_reader(
        flate2::read::MultiGzDecoder::new(File::open(path)?),
        MAX_BYTES,
    )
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

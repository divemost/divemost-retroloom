use retroloom::roms::*;
use std::{fs, io::Write, sync::atomic::AtomicBool};
#[test]
fn solid_members_match_raw_and_preserve_archive() {
    let d = tempfile::tempdir().unwrap();
    let system = d.path().join("advance");
    let source = system.join("Japan");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.gba"), b"abc").unwrap();
    fs::write(source.join("b.gba"), b"xyz").unwrap();
    let archive = system.join("double.7z");
    sevenz_rust2::compress_to_path(&source, &archive).unwrap();
    let before = fingerprint(&archive).unwrap();
    let stop = AtomicBool::new(false);
    let roms = discover(d.path(), &[("advance".into(), "gba".into())].into(), &stop).unwrap();
    assert_eq!(roms.len(), 3);
    let rom = roms.iter().find(|r| r.path == archive).unwrap();
    let (hash, choices) = inspect(rom, &stop).unwrap();
    assert_eq!(hash, before);
    assert_eq!(choices.len(), 2);
    assert!(choices.iter().any(|c| c.fingerprint.crc32 == "352441c2"));
    assert!(inspect(rom, &AtomicBool::new(true)).is_err());
    assert_eq!(fingerprint(&archive).unwrap(), before);
}

#[test]
fn rejects_traversal_corruption_and_disc_descriptors() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("bad.zip");
    let mut z = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    z.start_file("../outside.gba", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"abc").unwrap();
    z.finish().unwrap();
    let rom = Rom {
        system: "gba".into(),
        path,
    };
    assert!(identify(&rom).is_err());
    fs::write(&rom.path, b"bad").unwrap();
    assert!(identify(&rom).is_err());
    for ext in ["cue", "chd", "pbp", "m3u"] {
        let path = d.path().join(format!("disc.{ext}"));
        fs::write(&path, b"descriptor").unwrap();
        assert!(
            identify(&Rom {
                system: "psx".into(),
                path
            })
            .is_err()
        );
    }
}

#[test]
fn rejects_encrypted_and_oversized_zip_headers() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("bad.zip");
    let mut z = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    z.start_file("file.gba", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"abc").unwrap();
    z.finish().unwrap();
    let original = fs::read(&path).unwrap();
    let central = original
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .unwrap();
    let rom = Rom {
        system: "gba".into(),
        path,
    };
    let mut encrypted = original.clone();
    encrypted[6] |= 1;
    encrypted[central + 8] |= 1;
    fs::write(&rom.path, encrypted).unwrap();
    assert!(identify(&rom).is_err());
    let mut huge = original;
    huge[central + 24..central + 28].copy_from_slice(&u32::MAX.to_le_bytes());
    fs::write(&rom.path, huge).unwrap();
    assert!(identify(&rom).is_err());
}

#[cfg(unix)]
#[test]
fn skip_symlinks_in_libraries_and_media() {
    use std::os::unix::fs::symlink;
    let d = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir(&dir).unwrap();
    symlink(outside.path(), dir.join("images")).unwrap();
    fs::write(outside.path().join("a.gba"), b"abc").unwrap();
    symlink(outside.path().join("a.gba"), dir.join("a.gba")).unwrap();
    assert!(scan(d.path()).unwrap().is_empty());
    assert!(!retroloom::engine::contained(&dir, "images/a.gba"));
    assert!(
        retroloom::media::store(
            &dir,
            "a-image",
            include_bytes!("../packaging/retroloom.png"),
            false,
            &AtomicBool::new(false)
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
    symlink(outside.path().join("a.gba"), dir.join("gamelist.xml")).unwrap();
    assert!(retroloom::gamelist::read(&dir).is_err());
}

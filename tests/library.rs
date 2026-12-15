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

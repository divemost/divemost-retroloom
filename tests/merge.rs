use retroloom::{export::GameEntry, gamelist::*, metadata::GameMetadata};
#[test]
fn patch_and_recover() {
    let dir = tempfile::tempdir().unwrap();
    let original = r#"<gameList><!--note--><game id="5"><path>sub/A &amp; B.gba</path><favorite>true</favorite><name>Mine</name><extension><custom/></extension></game></gameList>"#;
    let game = GameEntry {
        rom: "sub/A & B.gba".into(),
        metadata: GameMetadata {
            name: Some("Één & <two>".into()),
            description: Some("Test".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    let entries = &[game];
    let preview = merge(original, entries, false).unwrap();
    assert!(preview.contains("<name>Mine</name>"));
    assert!(preview.contains("<desc>Test</desc>"));
    assert!(read(dir.path()).unwrap().is_none());
    let replaced = merge(original, entries, true).unwrap();
    assert!(replaced.contains("Één &amp; &lt;two&gt;"));
    assert!(replaced.contains("<favorite>true</favorite>"));
    assert!(replaced.contains("<extension><custom/></extension>"));
    commit(dir.path(), None, original).unwrap();
    let backup = commit(dir.path(), Some(original), &replaced)
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read_to_string(backup).unwrap(), original);
    assert!(commit(dir.path(), Some(original), &preview).is_err());
    assert_eq!(read(dir.path()).unwrap().unwrap(), replaced);
    assert!(
        merge(
            "<!DOCTYPE x [<!ENTITY x 'boom'>]><gameList/>",
            entries,
            false
        )
        .is_err()
    );
    assert!(
        merge("<gameList/>", entries, false)
            .unwrap()
            .contains("<game>")
    );
}

#[test]
fn concurrent_writer_cannot_publish_or_replace() {
    let dir = tempfile::tempdir().unwrap();
    let guard = std::fs::File::create_new(dir.path().join(".retroloom.lock")).unwrap();
    guard.try_lock().unwrap();
    let original = "<gameList/>";
    assert!(commit(dir.path(), None, original).is_err());
    assert!(read(dir.path()).unwrap().is_none());
    drop(guard);
    commit(dir.path(), None, original).unwrap();
    let guard = std::fs::File::open(dir.path().join(".retroloom.lock")).unwrap();
    guard.try_lock().unwrap();
    assert!(commit(dir.path(), Some(original), "<gameList></gameList>").is_err());
    assert_eq!(read(dir.path()).unwrap().as_deref(), Some(original));
}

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
    commit(dir.path(), None, original, &Backups::default()).unwrap();
    let backup = commit(dir.path(), Some(original), &replaced, &Backups::default())
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read_to_string(backup).unwrap(), original);
    assert!(commit(dir.path(), Some(original), &preview, &Backups::default()).is_err());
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
    assert!(commit(dir.path(), None, original, &Backups::default()).is_err());
    assert!(read(dir.path()).unwrap().is_none());
    drop(guard);
    commit(dir.path(), None, original, &Backups::default()).unwrap();
    let guard = std::fs::File::open(dir.path().join(".retroloom.lock")).unwrap();
    guard.try_lock().unwrap();
    assert!(
        commit(
            dir.path(),
            Some(original),
            "<gameList></gameList>",
            &Backups::default()
        )
        .is_err()
    );
    assert_eq!(read(dir.path()).unwrap().as_deref(), Some(original));
}

#[test]
fn absolute_unusual_and_duplicate_paths_do_not_block_the_system() {
    let original = "<gameList>\
<game><path>/userdata/roms/gba/a.gba</path><name>Abs</name></game>\
<game><path>C:\\odd\\x.gba</path><name>Odd</name></game>\
<game><path>./b.gba</path><name>First</name></game>\
<game><path>./b.gba</path><name>Second</name></game>\
</gameList>";
    let resolved = index_in(original, Some("gba")).unwrap();
    assert_eq!(resolved["./a.gba"]["name"], "Abs");
    assert_eq!(resolved["./b.gba"]["name"], "First");
    assert_eq!(resolved.len(), 2);
    assert_eq!(index(original).unwrap().len(), 1);

    let entry = |rom: &str| GameEntry {
        rom: rom.into(),
        metadata: GameMetadata {
            description: Some(format!("{rom} desc")),
            ..Default::default()
        },
        ..Default::default()
    };
    let merged = merge(original, &[entry("b.gba")], false).unwrap();
    assert_eq!(merged.matches("<path>./b.gba</path>").count(), 2);
    assert_eq!(merged.matches("b.gba desc").count(), 1);
    assert!(merged.contains("<name>Odd</name>"));
}

#[test]
fn staged_files_are_not_named_like_backups() {
    let dir = tempfile::tempdir().unwrap();
    commit(dir.path(), None, "<gameList/>", &Backups::default()).unwrap();
    let backup = commit(
        dir.path(),
        Some("<gameList/>"),
        "<gameList></gameList>",
        &Backups::default(),
    )
    .unwrap()
    .unwrap();
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".bak") || n.ends_with(".tmp"))
        .collect();
    assert_eq!(names, [backup.file_name().unwrap().to_str().unwrap()]);
    assert_eq!(std::fs::read_to_string(backup).unwrap(), "<gameList/>");
}

#[test]
fn unmatched_paths_shadow_the_same_rom() {
    let xml = "<gameList><game><path>D:\\cards\\gba\\sub\\x.gba</path></game>\
<game><path>./ok.gba</path></game></gameList>";
    let paths = unresolved(xml, Some("gba")).unwrap();
    assert_eq!(paths, ["D:\\cards\\gba\\sub\\x.gba"]);
    assert!(shadows(&paths[0], "./sub/x.gba"));
    assert!(
        shadows(&paths[0], "./x.gba"),
        "trailing match is deliberately cautious"
    );
    assert!(!shadows(&paths[0], "./y.gba"));
    assert!(!shadows(&paths[0], "./ok.gba"));
}

#[test]
fn catalogue_and_description_round_trip_without_transport_fields() {
    let data = serde_json::json!({
        "id":"45", "noms":[{"region":"us","text":"Cloud & Sky"}],
        "synopsis":[{"langue":"en","text":"Pilot a ship <above> the clouds."}],
        "familles":[{"noms":[{"langue":"en","text":"Clouds"}]}],
        "classifications":[{"type":"PEGI","text":"7"}],
        "rom":{"serial":"ABC-123","romsize":12345,"regions":{"regions_shortname":["eu","us"]}},
        "styles":[{"text":"https://private.invalid"}],
        "medias":[{"url":"private"}], "untrusted":{"text":"private"}
    });
    let entry = GameEntry {
        rom: "cloud.gba".into(),
        metadata: retroloom::metadata::normalize(&data, "nl", &["us"]),
        ..Default::default()
    };
    let xml = merge("<gameList/>", &[entry], true).unwrap();
    assert!(!xml.contains("private"));
    let fields = &index(&xml).unwrap()["./cloud.gba"];
    assert_eq!(fields["desc"], "Pilot a ship <above> the clouds.");
    assert_eq!(fields["retroloom_regions"], "eu, us");
    assert_eq!(fields["retroloom_serial"], "ABC-123");
    assert_eq!(fields["retroloom_size"], "12345");
    assert_eq!(fields["retroloom_families"], "Clouds");
    assert_eq!(fields["retroloom_classifications"], "PEGI · 7");
}

#[test]
fn backups_go_to_the_backup_folder_and_only_the_newest_are_kept() {
    let library = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let dir = library.path().join("gba");
    std::fs::create_dir(&dir).unwrap();
    let backups = Backups {
        dir: store.path().into(),
        keep: retroloom::storage::Keep(2),
    };
    commit(&dir, None, "<gameList/>", &backups).unwrap();
    let mut previous = "<gameList/>".to_owned();
    let mut last = None;
    for n in 1..=3 {
        let next = format!("<gameList><game><path>./{n}.gba</path></game></gameList>");
        let backup = commit(&dir, Some(&previous), &next, &backups)
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), previous);
        previous = next;
        last = Some(backup);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let folder = last.unwrap().parent().unwrap().to_owned();
    assert!(folder.starts_with(store.path()));
    assert!(
        folder
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .ends_with("_gba")
    );
    let kept: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
    assert_eq!(kept.len(), 2, "only the newest two backups stay");
    // Nothing is left next to the gamelist but the gamelist and its lock.
    let mut beside: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    beside.sort();
    assert_eq!(beside, [".retroloom.lock", "gamelist.xml"]);
}

#[test]
fn an_unwritable_backup_folder_leaves_the_gamelist_unchanged() {
    let library = tempfile::tempdir().unwrap();
    let dir = library.path().join("gba");
    std::fs::create_dir(&dir).unwrap();
    commit(&dir, None, "<gameList/>", &Backups::default()).unwrap();
    // A file where the backup folder should be can't hold backups.
    let blocker = library.path().join("not-a-folder");
    std::fs::write(&blocker, "x").unwrap();
    let backups = Backups {
        dir: blocker,
        keep: Default::default(),
    };
    assert!(commit(&dir, Some("<gameList/>"), "<gameList></gameList>", &backups).is_err());
    assert_eq!(
        std::fs::read_to_string(dir.join("gamelist.xml")).unwrap(),
        "<gameList/>"
    );
}

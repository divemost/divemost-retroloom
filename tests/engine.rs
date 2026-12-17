use retroloom::{
    engine::*,
    gamelist,
    metadata::MediaKind,
    roms::{self, Fingerprint},
    screenscraper::ApiError,
};
use serde_json::{Value, json};
use std::{fs, io::Cursor, sync::atomic::Ordering};
struct Mock;
impl Provider for Mock {
    async fn game(
        &self,
        system: &str,
        name: &str,
        hash: Option<&Fingerprint>,
    ) -> Result<Value, ApiError> {
        assert_eq!(system, "gba");
        assert!(name.ends_with(".gba"));
        if name == "choice.gba" {
            return Ok(
                json!([{"id":"11","noms":[{"region":"eu","text":"First"}]},{"id":12,"noms":[{"region":"eu","text":"Second"}]}]),
            );
        }
        if name == "limit.gba" {
            return Err(ApiError::RateLimited);
        }
        if name == "unknown.gba" && hash.is_some() {
            return Err(ApiError::NotFound);
        }
        if let Some(h) = hash {
            assert_eq!(h.crc32, "352441c2");
        }
        Ok(
            json!({"noms":[{"region":"eu","text":"Orbital & Co"}],"synopsis":[{"langue":"en","text":"English fallback"}],"medias":[
 {"type":"ss","region":"eu","url":"mock:large","width":"1080"},
 {"type":"ss","region":"eu","url":"mock:small","width":"320"}]}),
        )
    }
    async fn media(&self, url: &str, video: bool) -> Result<Vec<u8>, ApiError> {
        assert!(!video);
        assert_eq!(url, "mock:small");
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        Ok(bytes.into_inner())
    }
}
#[tokio::test]
async fn preview_apply_skip_and_stop() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let dir = root.join("gba");
    fs::create_dir_all(dir.join("sets")).unwrap();
    for name in ["sets/a", "b", "unknown"] {
        fs::write(dir.join(format!("{name}.gba")), b"abc").unwrap();
    }
    let roms = roms::scan(root).unwrap();
    let mut options = Options {
        language: "nl".into(),
        width: 320,
        kinds: vec![MediaKind::Screenshot],
        filename_fallback: true,
        ..Options::default()
    };
    let ctl = Control::default();
    let mut xml = String::new();
    let summary = run(root, &roms, &Mock, &options, &ctl, |e| {
        if let Event::Preview(_, v) = e {
            xml = v
        }
    })
    .await
    .unwrap();
    assert_eq!(summary.prepared, 3);
    assert!(xml.contains("English fallback") && xml.contains("./sets/a.gba"));
    assert!(!dir.join("images").exists() && !dir.join("gamelist.xml").exists());
    options.preview = false;
    let mut duplicate = false;
    let result = run(root, &roms, &Mock, &options, &ctl, |e| {
        if let Event::Progress(_, s) = e {
            duplicate |= s.contains("duplicate")
        }
    })
    .await
    .unwrap();
    assert!(duplicate);
    assert_eq!(result.systems_written, 1);
    let saved = gamelist::read(&dir).unwrap().unwrap();
    assert!(saved.contains("<image>./images/a-image.png</image>"));
    // One file per game, named after the ROM like KNULLI's scraper does.
    let mut names: Vec<_> = fs::read_dir(dir.join("images"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["a-image.png", "b-image.png", "unknown-image.png"]);
    options.policy = Policy::Skip;
    assert_eq!(
        run(root, &roms, &Mock, &options, &ctl, |_| {})
            .await
            .unwrap()
            .skipped,
        3
    );
    fs::write(dir.join("limit.gba"), b"abc").unwrap();
    let all = roms::scan(root).unwrap();
    assert!(
        run(root, &all, &Mock, &options, &ctl, |_| {})
            .await
            .unwrap()
            .blocked
    );
    assert_eq!(fs::read(dir.join("sets/a.gba")).unwrap(), b"abc");
}
#[tokio::test]
async fn choose_member_then_cancel() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("collection.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for name in ["one.gba", "two.gba"] {
        use std::io::Write;
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"abc").unwrap();
    }
    zip.finish().unwrap();
    let roms = roms::scan(d.path()).unwrap();
    let ctl = Control::default();
    let mut settings = Options::default();
    let mut choices = vec![];
    run(d.path(), &roms, &Mock, &settings, &ctl, |event| {
        if let Event::Choose(_, names) = event {
            choices = names
        }
    })
    .await
    .unwrap();
    assert_eq!(choices.len(), 2);
    settings.choices.insert(path, choices[1].clone());
    assert_eq!(
        run(d.path(), &roms, &Mock, &settings, &ctl, |_| {})
            .await
            .unwrap()
            .prepared,
        1
    );
    settings.preview = false;
    let summary = run(d.path(), &roms, &Mock, &settings, &ctl, |_| {
        ctl.stop.store(true, Ordering::Relaxed)
    })
    .await
    .unwrap();
    assert!(summary.cancelled && !dir.join("gamelist.xml").exists());
}

#[tokio::test]
async fn provider_choices_never_default_to_first() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("choice.gba");
    fs::write(&path, b"abc").unwrap();
    let roms = roms::scan(d.path()).unwrap();
    let ctl = Control::default();
    let mut settings = Options {
        preview: false,
        ..Default::default()
    };
    let mut choices = vec![];
    run(d.path(), &roms, &Mock, &settings, &ctl, |event| {
        if let Event::Matches(_, names) = event {
            choices = names
        }
    })
    .await
    .unwrap();
    assert_eq!(choices.len(), 2);
    assert!(!dir.join("gamelist.xml").exists());
    settings.matches.insert(path, choices[1].clone());
    run(d.path(), &roms, &Mock, &settings, &ctl, |_| {})
        .await
        .unwrap();
    let xml = gamelist::read(&dir).unwrap().unwrap();
    assert!(xml.contains("<name>Second</name>"));
    assert!(!xml.contains("First"));
}

#[test]
fn video_box_validation_dedup_and_no_overwrite() {
    use retroloom::media::store;
    let dir = tempfile::tempdir().unwrap();
    let bytes = include_bytes!("fixtures/blank.mp4");
    let ctl = Control::default();
    let key = store(dir.path(), "Game-video", bytes, true, &ctl.stop).unwrap();
    assert_eq!(key, "videos/Game-video.mp4");
    // The same bytes reuse the file.
    assert_eq!(
        store(dir.path(), "Game-video", bytes, true, &ctl.stop).unwrap(),
        key
    );
    assert!(
        store(
            dir.path(),
            "Game-video",
            &bytes[..bytes.len() - 1],
            true,
            &ctl.stop
        )
        .is_err()
    );
    // A file with other content under that name is never replaced.
    let file = dir.path().join(&key);
    fs::write(&file, b"local edit").unwrap();
    assert_eq!(
        store(dir.path(), "Game-video", bytes, true, &ctl.stop).unwrap(),
        "videos/Game-video-2.mp4"
    );
    assert_eq!(fs::read(file).unwrap(), b"local edit");
}

#[tokio::test]
async fn repair_broken_reference_without_changing_title() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("a.gba"), b"abc").unwrap();
    fs::write(dir.join("gamelist.xml"),"<gameList><game><path>./a.gba</path><name>Mine</name><image>./images/missing.png</image></game></gameList>").unwrap();
    let roms = roms::scan(d.path()).unwrap();
    let options = Options {
        media_only: true,
        kinds: vec![MediaKind::Screenshot],
        width: 320,
        preview: false,
        ..Default::default()
    };
    let ctl = Control::default();
    let summary = run(d.path(), &roms, &Mock, &options, &ctl, |_| {})
        .await
        .unwrap();
    assert_eq!(summary.systems_written, 1);
    let xml = gamelist::read(&dir).unwrap().unwrap();
    assert!(
        xml.contains("<name>Mine</name>")
            && xml.contains("<image>./images/a-image.png</image>")
            && !xml.contains("<desc>")
    );
    assert_eq!(
        run(d.path(), &roms, &Mock, &options, &ctl, |_| {})
            .await
            .unwrap()
            .skipped,
        1
    );
}

#[tokio::test]
async fn session_log_explains_fallback_without_library_or_provider_text() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("gba");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("unknown.gba"), b"abc").unwrap();
    let games = roms::scan(dir.path()).unwrap();
    let ctl = Control::default();
    for enabled in [false, true] {
        ctl.log.clear();
        let options = Options {
            filename_fallback: enabled,
            ..Default::default()
        };
        let result = run(dir.path(), &games, &Mock, &options, &ctl, |_| {})
            .await
            .unwrap();
        assert_eq!(result.prepared, usize::from(enabled));
        let entries = ctl.log.snapshot();
        assert_eq!(
            entries.iter().any(|e| e.text.contains("fallback is off")),
            !enabled
        );
        assert_eq!(
            entries
                .iter()
                .any(|e| e.text.contains("Matched by filename")),
            enabled
        );
        assert!(entries.iter().all(|e| !e.text.contains("unknown.gba")
            && !e.text.contains("Orbital")
            && !e.text.contains("mock:")));
    }
}

struct NoMedia;
impl Provider for NoMedia {
    async fn game(&self, _: &str, _: &str, _: Option<&Fingerprint>) -> Result<Value, ApiError> {
        Ok(json!({"noms":[{"region":"ss","text":"Only SS"}],"medias":[
            {"type":"ss","region":"wor","url":"mock:gone"},
            {"type":"box-2D","region":"wor","url":"mock:limit"}]}))
    }
    async fn media(&self, url: &str, _: bool) -> Result<Vec<u8>, ApiError> {
        Err(if url == "mock:limit" {
            ApiError::RateLimited
        } else {
            ApiError::Http(404)
        })
    }
}

#[tokio::test]
async fn failed_media_keeps_metadata_but_quota_still_stops() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("a.gba"), b"abc").unwrap();
    let roms = roms::scan(d.path()).unwrap();
    let ctl = Control::default();
    let mut options = Options {
        kinds: vec![MediaKind::Screenshot],
        preview: false,
        ..Default::default()
    };
    let mut note = String::new();
    let summary = run(d.path(), &roms, &NoMedia, &options, &ctl, |e| {
        if let Event::Progress(_, s) = e {
            note = s
        }
    })
    .await
    .unwrap();
    assert_eq!((summary.prepared, summary.failed), (1, 0));
    assert!(note.contains("image unavailable"));
    let xml = gamelist::read(&dir).unwrap().unwrap();
    assert!(xml.contains("<name>Only SS</name>") && !xml.contains("<image>"));

    fs::remove_file(dir.join("gamelist.xml")).unwrap();
    options.kinds = vec![MediaKind::Box2d];
    let summary = run(d.path(), &roms, &NoMedia, &options, &ctl, |_| {})
        .await
        .unwrap();
    assert!(summary.blocked && summary.failed == 1);
}

#[tokio::test]
async fn rom_listed_under_unmatched_path_is_not_duplicated() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("b.gba"), b"abc").unwrap();
    let original = "<gameList><game><path>E:\\old\\b.gba</path><name>Mine</name></game></gameList>";
    fs::write(dir.join("gamelist.xml"), original).unwrap();
    let roms = roms::scan(d.path()).unwrap();
    let options = Options {
        kinds: vec![],
        preview: false,
        ..Default::default()
    };
    let summary = run(
        d.path(),
        &roms,
        &Mock,
        &options,
        &Control::default(),
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!((summary.skipped, summary.systems_written), (1, 0));
    assert_eq!(gamelist::read(&dir).unwrap().unwrap(), original);
}

struct Rich;
impl Provider for Rich {
    async fn game(
        &self,
        system: &str,
        name: &str,
        hash: Option<&Fingerprint>,
    ) -> Result<Value, ApiError> {
        if system == "mame" {
            // Arcade sets are looked up by set name only.
            assert_eq!((name, hash), ("sf2.zip", None));
        } else {
            assert!(hash.is_some());
        }
        Ok(json!({
            "noms":[{"region":"wor","text":"Rich"}],
            "genres":[{"principale":"1","noms":[{"langue":"en","text":"Shooter"}]}],
            "dates":[{"region":"wor","text":"1992-03-01"}],
            "note":{"text":"15"}
        }))
    }
    async fn media(&self, _: &str, _: bool) -> Result<Vec<u8>, ApiError> {
        unreachable!("no media requested")
    }
}

#[tokio::test]
async fn marker_metadata_arcade_and_new_systems() {
    let d = tempfile::tempdir().unwrap();
    let wsc = d.path().join("wswanc");
    let mame = d.path().join("mame");
    fs::create_dir(&wsc).unwrap();
    fs::create_dir(&mame).unwrap();
    fs::write(wsc.join("a.wsc"), b"abc").unwrap();
    fs::write(wsc.join("b.wsc"), b"abd").unwrap();
    // A set archive of chip dumps: no cartridge extension inside.
    let mut zip = zip::ZipWriter::new(fs::File::create(mame.join("sf2.zip")).unwrap());
    zip.start_file("sf2.03c", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut zip, b"chip").unwrap();
    zip.finish().unwrap();
    // Another scraper's marker must survive.
    fs::write(
        wsc.join("gamelist.xml"),
        "<gameList><game><path>./b.wsc</path><name>B</name><scrap name=\"TheGamesDB\" date=\"20200101T000000\" /></game></gameList>",
    )
    .unwrap();
    let roms = roms::scan(d.path()).unwrap();
    assert_eq!(roms.len(), 3);
    let ctl = Control::default();
    let mut options = Options {
        kinds: vec![],
        preview: false,
        ..Default::default()
    };
    let summary = run(d.path(), &roms, &Rich, &options, &ctl, |_| {})
        .await
        .unwrap();
    assert_eq!(
        (summary.prepared, summary.failed, summary.systems_written),
        (3, 0, 2)
    );
    let xml = gamelist::read(&wsc).unwrap().unwrap();
    for part in [
        "<genre>Shooter</genre>",
        "<releasedate>19920301T000000</releasedate>",
        "<rating>0.75</rating>",
        "<scrap name=\"ScreenScraper\" date=\"",
        "<scrap name=\"TheGamesDB\" date=\"20200101T000000\" />",
    ] {
        assert!(xml.contains(part), "{part}");
    }
    assert!(
        gamelist::read(&mame)
            .unwrap()
            .unwrap()
            .contains("<name>Rich</name>")
    );

    // Fill skips games with a ScreenScraper marker.
    let again = run(d.path(), &roms, &Rich, &options, &ctl, |_| {})
        .await
        .unwrap();
    assert_eq!((again.skipped, again.prepared), (3, 0));

    // Replace refreshes the marker in place instead of adding a second one.
    options.policy = Policy::Replace;
    run(d.path(), &roms, &Rich, &options, &ctl, |_| {})
        .await
        .unwrap();
    let xml = gamelist::read(&wsc).unwrap().unwrap();
    assert_eq!(xml.matches("name=\"ScreenScraper\"").count(), 2);

    // Media-only runs never claim a full scrape.
    let fresh = tempfile::tempdir().unwrap();
    let gba = fresh.path().join("gba");
    fs::create_dir(&gba).unwrap();
    fs::write(gba.join("a.gba"), b"abc").unwrap();
    fs::write(
        gba.join("gamelist.xml"),
        "<gameList><game><path>./a.gba</path><name>Mine</name></game></gameList>",
    )
    .unwrap();
    let media_only = Options {
        media_only: true,
        kinds: vec![MediaKind::Screenshot],
        width: 320,
        preview: false,
        ..Default::default()
    };
    let games = roms::scan(fresh.path()).unwrap();
    run(fresh.path(), &games, &Mock, &media_only, &ctl, |_| {})
        .await
        .unwrap();
    assert!(!gamelist::read(&gba).unwrap().unwrap().contains("<scrap"));
}

struct Discs;
impl Provider for Discs {
    async fn game(
        &self,
        system: &str,
        name: &str,
        hash: Option<&Fingerprint>,
    ) -> Result<Value, ApiError> {
        assert_eq!(system, "psx");
        match (name, hash) {
            ("Hashed.cue", Some(h)) => assert_eq!(h.crc32, "352441c2"),
            ("Missed.cue", Some(_)) => return Err(ApiError::NotFound),
            ("Missed.cue" | "Named.chd" | "Saga.m3u", None) => {}
            ("Saga.m3u", Some(h)) => {
                assert_eq!(h.crc32, "352441c2");
                return Err(ApiError::NotFound);
            }
            other => panic!("unexpected lookup {other:?}"),
        }
        Ok(json!({"noms":[{"region":"wor","text":name}]}))
    }
    async fn media(&self, _: &str, _: bool) -> Result<Vec<u8>, ApiError> {
        unreachable!("no media requested")
    }
}

#[tokio::test]
async fn discs_use_track_hash_then_name() {
    let d = tempfile::tempdir().unwrap();
    let psx = d.path().join("psx");
    fs::create_dir_all(psx.join(".multi")).unwrap();
    for (cue, bin, data) in [("Hashed", "h.bin", "abc"), ("Missed", "m.bin", "xyz")] {
        fs::write(psx.join(bin), data).unwrap();
        fs::write(
            psx.join(format!("{cue}.cue")),
            format!("FILE \"{bin}\" BINARY\n  TRACK 01 MODE2/2352\n"),
        )
        .unwrap();
    }
    fs::write(psx.join("Named.chd"), b"MComprHD").unwrap();
    fs::write(psx.join(".multi/d1.bin"), b"abc").unwrap();
    fs::write(
        psx.join(".multi/d1.cue"),
        "FILE d1.bin BINARY\nTRACK 01 MODE2/2352\n",
    )
    .unwrap();
    fs::write(psx.join("Saga.m3u"), ".multi/d1.cue\n").unwrap();
    let roms = roms::scan(d.path()).unwrap();
    // BIN tracks and the hidden disc folder aren't listed; the CUE, CHD and M3U are.
    assert_eq!(roms.len(), 4);
    let options = Options {
        kinds: vec![],
        preview: false,
        ..Default::default()
    };
    let mut notes = std::collections::HashMap::new();
    let summary = run(
        d.path(),
        &roms,
        &Discs,
        &options,
        &Control::default(),
        |e| {
            if let Event::Progress(p, s) = e {
                notes.insert(p.file_name().unwrap().to_string_lossy().into_owned(), s);
            }
        },
    )
    .await
    .unwrap();
    assert_eq!((summary.prepared, summary.failed), (4, 0));
    assert!(!notes["Hashed.cue"].contains("filename match"));
    for name in ["Missed.cue", "Named.chd", "Saga.m3u"] {
        assert!(notes[name].contains("filename match"), "{name}");
    }
    let xml = gamelist::read(&psx).unwrap().unwrap();
    assert!(xml.contains("<path>./Saga.m3u</path>") && xml.contains("<name>Named.chd</name>"));
}

#[tokio::test]
async fn completion_events_mark_games_then_their_system() {
    let d = tempfile::tempdir().unwrap();
    let wsc = d.path().join("wswanc");
    fs::create_dir(&wsc).unwrap();
    fs::write(wsc.join("a.wsc"), b"abc").unwrap();
    fs::write(wsc.join("b.wsc"), b"abd").unwrap();
    let roms = roms::scan(d.path()).unwrap();
    let ctl = Control::default();
    let mut options = Options {
        kinds: vec![],
        ..Default::default()
    };
    let collect = |options: Options| {
        let roms = roms.clone();
        let ctl = &ctl;
        let root = d.path().to_owned();
        async move {
            let mut events = Vec::new();
            run(&root, &roms, &Rich, &options, ctl, |e| match e {
                Event::Completed(p) => {
                    events.push(format!("done {}", p.file_name().unwrap().to_string_lossy()))
                }
                Event::SystemDone(dir) => events.push(format!(
                    "system {}",
                    dir.file_name().unwrap().to_string_lossy()
                )),
                _ => {}
            })
            .await
            .unwrap();
            events
        }
    };
    // A preview prepares games but never reports a written system.
    assert_eq!(collect(options.clone()).await, ["done a.wsc", "done b.wsc"]);
    options.preview = false;
    assert_eq!(
        collect(options).await,
        ["done a.wsc", "done b.wsc", "system wswanc"]
    );
}

/// Answers like `Mock` but slowly, as ScreenScraper's pacing does.
struct Slow;
impl Provider for Slow {
    async fn game(&self, s: &str, n: &str, h: Option<&Fingerprint>) -> Result<Value, ApiError> {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        Mock.game(s, n, h).await
    }
    async fn media(&self, url: &str, video: bool) -> Result<Vec<u8>, ApiError> {
        Mock.media(url, video).await
    }
}

#[tokio::test]
async fn next_game_is_hashed_while_the_current_one_is_looked_up() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir(&dir).unwrap();
    for name in ["a", "b", "c"] {
        fs::write(dir.join(format!("{name}.gba")), b"abc").unwrap();
    }
    let roms = roms::scan(d.path()).unwrap();
    let options = Options {
        kinds: vec![],
        ..Default::default()
    };
    let mut hashing = Vec::new();
    let summary = run(d.path(), &roms, &Slow, &options, &Control::default(), |e| {
        if let Event::Progress(path, text) = e
            && text == "Hashing…"
        {
            hashing.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    })
    .await
    .unwrap();
    assert_eq!(summary.prepared, 3);
    // Only the first game can still be hashing when its turn comes.
    assert!(hashing.iter().all(|name| name == "a.gba"), "{hashing:?}");
}

#[test]
fn import_local_cover_preserves_metadata_and_backs_up() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("gba");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("test.gba"), b"abc").unwrap();
    let old = "<gameList><game><path>./test.gba</path><name>Test</name><desc>Story</desc><thumbnail>./missing.png</thumbnail><image>./keep.png</image></game></gameList>";
    fs::write(dir.join("gamelist.xml"), old).unwrap();
    let game = &roms::scan(tmp.path()).unwrap()[0];
    let ctl = Control::default();
    assert!(import_cover(tmp.path(), game, b"invalid", &Default::default(), &ctl).is_err());
    let backup = import_cover(
        tmp.path(),
        game,
        include_bytes!("../packaging/retroloom.png"),
        &Default::default(),
        &ctl,
    )
    .unwrap()
    .unwrap();
    assert_eq!(fs::read_to_string(backup).unwrap(), old);
    let doc = gamelist::read(&dir).unwrap().unwrap();
    let data = &gamelist::index(&doc).unwrap()["./test.gba"];
    assert_eq!(data["desc"], "Story");
    assert_eq!(data["image"], "./keep.png");
    assert!(dir.join(&data["thumbnail"]).is_file());
}

#[tokio::test]
async fn repair_bypasses_scrape_marker_and_only_changes_cover() {
    struct Covers;
    impl Provider for Covers {
        async fn game(&self, _: &str, _: &str, _: Option<&Fingerprint>) -> Result<Value, ApiError> {
            Ok(
                json!({"noms":[{"text":"Changed","region":"eu"}],"medias":[{"type":"box-2D","region":"eu","url":"cover"}]}),
            )
        }
        async fn media(&self, url: &str, _: bool) -> Result<Vec<u8>, ApiError> {
            assert_eq!(url, "cover");
            Ok(include_bytes!("../packaging/retroloom.png").to_vec())
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("gba");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("test.gba"), b"abc").unwrap();
    let xml = r#"<gameList><game><path>./test.gba</path><name>Original</name><desc>Keep</desc><image>./screen.png</image><scrap name="ScreenScraper" date="20210101T000000"/></game></gameList>"#;
    fs::write(dir.join("gamelist.xml"), xml).unwrap();
    let games = roms::scan(tmp.path()).unwrap();
    let result = run(
        tmp.path(),
        &games,
        &Covers,
        &Options::default().cover_repair(),
        &Control::default(),
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(result.systems_written, 1);
    let doc = gamelist::read(&dir).unwrap().unwrap();
    assert!(
        doc.contains("Original")
            && doc.contains("Keep")
            && doc.contains("20210101T000000")
            && doc.contains("./screen.png")
            && doc.contains("test-thumb.png")
            && !doc.contains("Changed")
    );
}

#[tokio::test]
async fn metadata_refresh_updates_marked_games_without_changing_media_or_preferences() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("a.gba"), b"abc").unwrap();
    let before = r#"<gameList><game><path>./a.gba</path><name>Old</name>
        <scrap name="ScreenScraper" date="20210101T000000"/>
        <image>./custom.png</image><thumbnail>./cover.png</thumbnail>
        <favorite>true</favorite></game></gameList>"#;
    fs::write(dir.join("gamelist.xml"), before).unwrap();
    let options = Options {
        policy: Policy::Skip,
        media_only: true,
        ..Default::default()
    };
    let roms = roms::scan(d.path()).unwrap();
    let result = run(
        d.path(),
        &roms,
        &Mock,
        &options.metadata_refresh(),
        &Control::default(),
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(result.systems_written, 1);
    let after = gamelist::read(&dir).unwrap().unwrap();
    let fields = &gamelist::index(&after).unwrap()["./a.gba"];
    assert_eq!(fields["desc"], "English fallback");
    assert_eq!(fields["name"], "Orbital & Co");
    assert_eq!(fields["retroloom_names"], "eu · Orbital & Co");
    assert_eq!(fields["image"], "./custom.png");
    assert_eq!(fields["thumbnail"], "./cover.png");
    assert_eq!(fields["favorite"], "true");
    assert!(!dir.join("images").exists());
    assert!(options.media_only && options.policy == Policy::Skip);
}

/// Serves a cover, a screenshot and a video, and counts lookups.
struct Restorer(std::sync::atomic::AtomicUsize);
impl Provider for Restorer {
    async fn game(&self, _: &str, _: &str, _: Option<&Fingerprint>) -> Result<Value, ApiError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(
            json!({"noms":[{"region":"eu","text":"From provider"}],"medias":[
            {"type":"box-2D","region":"eu","url":"cover"},
            {"type":"ss","region":"eu","url":"screen"},
            {"type":"video","region":"eu","url":"clip"}]}),
        )
    }
    async fn media(&self, url: &str, video: bool) -> Result<Vec<u8>, ApiError> {
        assert_eq!(video, url == "clip");
        Ok(if video {
            include_bytes!("fixtures/preview.mp4").to_vec()
        } else {
            include_bytes!("../packaging/retroloom.png").to_vec()
        })
    }
}

#[tokio::test]
async fn fill_restores_deleted_media_of_scraped_games() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir_all(dir.join("images")).unwrap();
    fs::write(dir.join("a.gba"), b"abc").unwrap();
    fs::write(dir.join("b.gba"), b"abd").unwrap();
    let png = include_bytes!("../packaging/retroloom.png");
    fs::write(dir.join("images/a-thumb.png"), png).unwrap();
    fs::write(dir.join("images/b-thumb.png"), png).unwrap();
    fs::write(dir.join("images/b-image.png"), png).unwrap();
    let marker = r#"<scrap name="ScreenScraper" date="20240101T000000"/>"#;
    // a: scraped, but its screenshot and video were deleted. b: scraped and complete.
    let xml = format!(
        "<gameList>\
         <game><path>./a.gba</path><name>Kept</name><desc>Story</desc>{marker}\
         <thumbnail>./images/a-thumb.png</thumbnail><image>./images/a-image.png</image>\
         <video>./videos/a-video.mp4</video></game>\
         <game><path>./b.gba</path><name>B</name><desc>Story</desc>{marker}\
         <thumbnail>./images/b-thumb.png</thumbnail><image>./images/b-image.png</image></game>\
         </gameList>"
    );
    fs::write(dir.join("gamelist.xml"), &xml).unwrap();
    let roms = roms::scan(d.path()).unwrap();
    // Video isn't selected, but a listed video whose file is gone is restored too.
    let options = Options {
        preview: false,
        kinds: vec![MediaKind::Box2d, MediaKind::Screenshot],
        ..Default::default()
    };
    let provider = Restorer(Default::default());
    let mut events = Vec::new();
    let summary = run(
        d.path(),
        &roms,
        &provider,
        &options,
        &Control::default(),
        |e| match e {
            Event::Skipped(p, attention) => events.push((p, attention)),
            Event::MediaIssue(p) => panic!("unexpected media issue for {p:?}"),
            _ => {}
        },
    )
    .await
    .unwrap();
    assert_eq!(provider.0.load(Ordering::Relaxed), 1, "only a is looked up");
    assert_eq!((summary.prepared, summary.skipped), (1, 1));
    assert_eq!(events, [(dir.join("b.gba"), false)]);
    let saved = gamelist::read(&dir).unwrap().unwrap();
    let a = &gamelist::index(&saved).unwrap()["./a.gba"];
    assert_eq!(a["name"], "Kept");
    assert_eq!(a["thumbnail"], "./images/a-thumb.png");
    assert!(dir.join(&a["image"]).is_file());
    assert!(dir.join(&a["video"]).is_file());
    assert_eq!(fs::read(dir.join("images/a-thumb.png")).unwrap(), png);
}

#[tokio::test]
async fn fill_adds_a_newly_selected_media_type_to_scraped_games() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("gba");
    fs::create_dir_all(dir.join("images")).unwrap();
    fs::write(dir.join("a.gba"), b"abc").unwrap();
    let png = include_bytes!("../packaging/retroloom.png");
    fs::write(dir.join("images/a-thumb.png"), png).unwrap();
    // Scraped earlier with only covers selected; there is no <video> at all.
    let xml = r#"<gameList><game><path>./a.gba</path><name>Kept</name><desc>Story</desc><scrap name="ScreenScraper" date="20240101T000000"/><thumbnail>./images/a-thumb.png</thumbnail></game></gameList>"#;
    fs::write(dir.join("gamelist.xml"), xml).unwrap();
    let roms = roms::scan(d.path()).unwrap();
    let mut options = Options {
        preview: false,
        kinds: vec![MediaKind::Box2d],
        ..Default::default()
    };
    let provider = Restorer(Default::default());
    let summary = run(
        d.path(),
        &roms,
        &provider,
        &options,
        &Control::default(),
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(
        provider.0.load(Ordering::Relaxed),
        0,
        "complete games aren't looked up"
    );
    assert_eq!(summary.skipped, 1);
    // The owner ticks Video and presses Scrape: only the video is fetched.
    options.kinds.push(MediaKind::Video);
    let summary = run(
        d.path(),
        &roms,
        &provider,
        &options,
        &Control::default(),
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(provider.0.load(Ordering::Relaxed), 1);
    assert_eq!(summary.prepared, 1);
    let saved = gamelist::read(&dir).unwrap().unwrap();
    let a = &gamelist::index(&saved).unwrap()["./a.gba"];
    assert_eq!(a["name"], "Kept");
    assert_eq!(a["thumbnail"], "./images/a-thumb.png");
    assert!(dir.join(&a["video"]).is_file());
    assert_eq!(fs::read_dir(dir.join("images")).unwrap().count(), 1);
}

#[test]
fn failed_cover_import_removes_only_the_file_it_added() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("gba");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("test.gba"), b"abc").unwrap();
    // An attribute makes the cover reference one Retroloom won't edit.
    let xml = r#"<gameList><game><path>./test.gba</path><thumbnail lang="x">./old.png</thumbnail></game></gameList>"#;
    fs::write(dir.join("gamelist.xml"), xml).unwrap();
    let game = &roms::scan(tmp.path()).unwrap()[0];
    let png = include_bytes!("../packaging/retroloom.png");
    let ctl = Control::default();
    assert!(import_cover(tmp.path(), game, png, &Default::default(), &ctl).is_err());
    assert_eq!(fs::read_dir(dir.join("images")).unwrap().count(), 0);
    // An identical file that was already there is reused, so it stays.
    fs::write(dir.join("images/test-thumb.png"), png).unwrap();
    assert!(import_cover(tmp.path(), game, png, &Default::default(), &ctl).is_err());
    assert!(dir.join("images/test-thumb.png").is_file());
    assert_eq!(fs::read_to_string(dir.join("gamelist.xml")).unwrap(), xml);
}

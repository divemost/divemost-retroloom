use crate::{
    engine::{self, Plan},
    export,
    gamelist::{self, Index},
    library::{self, LibraryGame},
    metadata::MediaKind,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use super::{
    args::{ScanArgs, SettingsArgs},
    output::{Failure, Output},
    settings::{self, SavedSettings, SettingsOutput},
};

pub(crate) struct Scanned {
    pub card: PathBuf,
    pub root: PathBuf,
    pub games: Vec<LibraryGame>,
    surveys: HashMap<PathBuf, (Index, Vec<String>)>,
}

pub(crate) fn load(card: &Path, saved: &SavedSettings) -> Result<Scanned, Failure> {
    let card = std::path::absolute(card)
        .map_err(|error| Failure::card(format!("Cannot resolve {}: {error}", card.display())))?;
    let (root, games) = library::read(&card, &saved.aliases, &AtomicBool::new(false))
        .map_err(|error| Failure::card(error.to_string()))?;
    let mut surveys = HashMap::new();
    for game in &games {
        if surveys.contains_key(&game.dir) {
            continue;
        }
        let xml = gamelist::read(&game.dir)
            .map_err(|error| Failure::card(format!("{} · {error}", game.dir.display())))?;
        let survey = match xml {
            Some(xml) => {
                let folder = game.dir.file_name().and_then(|name| name.to_str());
                gamelist::survey(&xml, folder)
                    .map_err(|error| Failure::card(format!("{} · {error}", game.dir.display())))?
            }
            None => (Index::new(), Vec::new()),
        };
        surveys.insert(game.dir.clone(), survey);
    }
    Ok(Scanned {
        card,
        root,
        games,
        surveys,
    })
}

pub(crate) fn existing<'a>(
    scanned: &'a Scanned,
    game: &LibraryGame,
) -> Option<&'a HashMap<String, String>> {
    scanned.surveys.get(&game.dir)?.0.get(&game.key)
}

pub(crate) fn plan(scanned: &Scanned, game: &LibraryGame, options: &engine::Options) -> Plan {
    let (_, unresolved) = &scanned.surveys[&game.dir];
    engine::plan(
        options,
        &game.dir,
        existing(scanned, game),
        unresolved,
        &game.key,
    )
}

pub(crate) fn folder(game: &LibraryGame) -> String {
    game.dir
        .file_name()
        .unwrap_or(game.rom.system.as_ref())
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn relative_path(game: &LibraryGame) -> String {
    format!("{}/{}", folder(game), &game.key[2..])
}

pub(crate) fn normalized_selection(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    normalized
        .strip_prefix("./")
        .unwrap_or(&normalized)
        .to_owned()
}

pub(crate) fn selected<'a>(
    scanned: &'a Scanned,
    args: &SettingsArgs,
) -> Result<Vec<&'a LibraryGame>, Failure> {
    let mut selected = Vec::new();
    for game in &scanned.games {
        let system_match = args.systems.is_empty()
            || args
                .systems
                .iter()
                .any(|system| system == &game.rom.system || system == &folder(game));
        let game_match = args.games.is_empty()
            || args
                .games
                .iter()
                .any(|path| normalized_selection(path) == relative_path(game));
        if system_match && game_match {
            selected.push(game);
        }
    }
    for requested in &args.games {
        if !scanned
            .games
            .iter()
            .any(|game| normalized_selection(requested) == relative_path(game))
        {
            return Err(Failure::usage(format!(
                "Game not found in this card: {requested}"
            )));
        }
    }
    Ok(selected)
}

#[derive(Serialize)]
struct ScanOutput {
    card: String,
    settings: SettingsOutput,
    systems: Vec<SystemSummary>,
    games: Vec<GameOutput>,
}

#[derive(Serialize)]
struct SystemSummary {
    folder: String,
    screenscraper_id: u32,
    games: usize,
    to_look_up: usize,
    complete: usize,
    shadowed: usize,
}

#[derive(Serialize)]
struct GameOutput {
    system: String,
    path: String,
    listed: bool,
    title: Option<String>,
    scrape_marker: bool,
    metadata: MetadataOutput,
    media: BTreeMap<&'static str, &'static str>,
    action: &'static str,
    reason: Option<&'static str>,
}

#[derive(Serialize)]
struct MetadataOutput {
    name: bool,
    desc: bool,
}

pub fn run(args: &ScanArgs, saved: &SavedSettings, source: &'static str, output: &Output) -> i32 {
    match execute(args, saved, source, output) {
        Ok(()) => 0,
        Err(failure) => output.failure(&failure),
    }
}

fn execute(
    args: &ScanArgs,
    saved: &SavedSettings,
    source: &'static str,
    output: &Output,
) -> Result<(), Failure> {
    let scanned = load(&args.card, saved)?;
    let selected = selected(&scanned, &args.settings)?;
    let mut summaries: BTreeMap<String, SystemSummary> = BTreeMap::new();
    let mut games = Vec::new();
    for game in selected {
        let existing = existing(&scanned, game);
        let plan = plan(&scanned, game, &saved.options);
        let summary = summaries
            .entry(game.rom.system.clone())
            .or_insert_with(|| SystemSummary {
                folder: game.rom.system.clone(),
                screenscraper_id: crate::systems::find(&game.rom.system)
                    .map_or(0, |system| system.screenscraper),
                games: 0,
                to_look_up: 0,
                complete: 0,
                shadowed: 0,
            });
        summary.games += 1;
        let (action, reason) = match plan {
            Plan::LookUp => {
                summary.to_look_up += 1;
                ("look_up", None)
            }
            Plan::Skip(reason) => {
                summary.complete += 1;
                ("skip", Some(reason))
            }
            Plan::Shadowed => {
                summary.shadowed += 1;
                (
                    "shadowed",
                    Some("listed in gamelist.xml under a path Retroloom can't match"),
                )
            }
        };
        if !args.pending || !matches!(plan, Plan::Skip(_)) {
            let marker = format!("scrap:{}", export::SCRAPER);
            let media = MediaKind::ALL
                .into_iter()
                .map(|kind| {
                    let state = existing
                        .and_then(|fields| fields.get(kind.tag()))
                        .filter(|path| !path.is_empty())
                        .map_or("missing", |path| {
                            if engine::missing_file(&game.dir, path) {
                                "broken"
                            } else if engine::contained(&game.dir, path) {
                                "present"
                            } else {
                                "missing"
                            }
                        });
                    (settings::media_name(kind), state)
                })
                .collect();
            games.push(GameOutput {
                system: game.rom.system.clone(),
                path: relative_path(game),
                listed: existing.is_some(),
                title: existing.and_then(|fields| fields.get("name")).cloned(),
                scrape_marker: existing.is_some_and(|fields| fields.contains_key(&marker)),
                metadata: MetadataOutput {
                    name: existing
                        .and_then(|fields| fields.get("name"))
                        .is_some_and(|value| !value.is_empty()),
                    desc: existing
                        .and_then(|fields| fields.get("desc"))
                        .is_some_and(|value| !value.is_empty()),
                },
                media,
                action,
                reason,
            });
        }
    }
    let systems: Vec<_> = summaries.into_values().collect();
    if !output.json {
        for system in &systems {
            output.line(&format!(
                "{} · {} {} · {} to look up · {} complete · {} shadowed",
                system.folder,
                system.games,
                if system.games == 1 { "game" } else { "games" },
                system.to_look_up,
                system.complete,
                system.shadowed
            ));
        }
        for game in &games {
            if game.action != "skip" {
                output.line(&format!(
                    "{} · {}{}",
                    game.action,
                    game.path,
                    game.reason
                        .map(|reason| format!(" · {reason}"))
                        .unwrap_or_default()
                ));
            }
        }
    }
    output.success(ScanOutput {
        card: scanned.card.display().to_string(),
        settings: settings::output(saved, source, &args.settings),
        systems,
        games,
    });
    Ok(())
}

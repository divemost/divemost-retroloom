use crate::{
    api_log::ApiLog,
    engine::{self, Control, Event, Plan, ProviderFailure, Summary},
    screenscraper::ApiError,
    storage,
};
use serde::Serialize;
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use super::{
    Env, OnlineClient, api_failure,
    args::ScrapeArgs,
    online_lock,
    output::{Exit, Failure, Output},
    runtime,
    scan::{self, Scanned},
    session_log,
    settings::{self, SavedSettings, SettingsOutput},
    signal,
};

#[derive(Serialize)]
struct ScrapeOutput {
    card: String,
    mode: &'static str,
    settings: SettingsOutput,
    summary: SummaryOutput,
    systems: Vec<SystemOutput>,
    games: Vec<GameOutput>,
}

#[derive(Default, Serialize)]
struct SummaryOutput {
    prepared: usize,
    skipped: usize,
    failed: usize,
    needs_choice: usize,
    media_issues: usize,
    systems_written: usize,
    cancelled: bool,
    blocked: bool,
    #[serde(skip)]
    provider: Option<ProviderFailure>,
}

#[derive(Serialize)]
struct SystemOutput {
    folder: String,
    written: bool,
    backup: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proposed_gamelist: Option<String>,
}

#[derive(Clone, Serialize)]
struct GameOutput {
    path: String,
    status: &'static str,
    note: Option<String>,
    error: Option<String>,
    choices: Option<Vec<String>>,
    media_issue: bool,
}

struct RunState {
    systems: BTreeMap<PathBuf, SystemOutput>,
    games: BTreeMap<PathBuf, GameOutput>,
}

impl RunState {
    fn new(
        selected: &[&crate::library::LibraryGame],
        scanned: &Scanned,
        options: &engine::Options,
    ) -> Self {
        let mut systems = BTreeMap::new();
        let mut games = BTreeMap::new();
        for game in selected {
            systems
                .entry(game.dir.clone())
                .or_insert_with(|| SystemOutput {
                    folder: scan::folder(game),
                    written: false,
                    backup: None,
                    proposed_gamelist: None,
                });
            let (status, note) = match scan::plan(scanned, game, options) {
                Plan::LookUp => ("skipped", None),
                Plan::Skip(reason) => ("skipped", Some(reason.to_owned())),
                Plan::Shadowed => (
                    "shadowed",
                    Some("listed in gamelist.xml under a path Retroloom can't match".to_owned()),
                ),
            };
            games.insert(
                game.rom.path.clone(),
                GameOutput {
                    path: scan::relative_path(game),
                    status,
                    note,
                    error: None,
                    choices: None,
                    media_issue: false,
                },
            );
        }
        Self { systems, games }
    }

    fn event(&mut self, event: Event, show_xml: bool, output: &Output) {
        match event {
            Event::Progress(path, note) => {
                output.progress(&note);
                if let Some(game) = self.games.get_mut(&path) {
                    game.note = Some(note);
                }
            }
            Event::Choose(path, choices) => {
                if let Some(game) = self.games.get_mut(&path) {
                    game.status = "needs_member";
                    game.choices = Some(choices);
                }
            }
            Event::Matches(path, choices) => {
                if let Some(game) = self.games.get_mut(&path) {
                    game.status = "needs_match";
                    game.choices = Some(choices);
                }
            }
            Event::Failed(path, error) => {
                output.progress(&error);
                if let Some(game) = self.games.get_mut(&path) {
                    game.status = "failed";
                    game.error = Some(error);
                }
            }
            Event::Preview(dir, xml) => {
                if show_xml && let Some(system) = self.systems.get_mut(&dir) {
                    system.proposed_gamelist = Some(xml);
                }
            }
            Event::Saved(dir, backup) => {
                if let Some(system) = self.systems.get_mut(&dir) {
                    system.written = true;
                    system.backup = backup.map(|path| path.display().to_string());
                }
            }
            Event::Completed(path) => {
                if let Some(game) = self.games.get_mut(&path) {
                    game.status = "prepared";
                }
            }
            Event::SystemDone(dir) => {
                for (path, game) in &mut self.games {
                    if path.starts_with(&dir) && game.status == "prepared" {
                        game.status = "saved";
                    }
                }
            }
            Event::Skipped(path, shadowed) => {
                if let Some(game) = self.games.get_mut(&path) {
                    game.status = if shadowed { "shadowed" } else { "skipped" };
                }
            }
            Event::MediaIssue(path) => {
                if let Some(game) = self.games.get_mut(&path) {
                    game.media_issue = true;
                }
            }
        }
    }

    fn summary(&self, summary: Summary) -> SummaryOutput {
        SummaryOutput {
            prepared: summary.prepared,
            skipped: summary.skipped,
            failed: summary.failed,
            needs_choice: self
                .games
                .values()
                .filter(|game| matches!(game.status, "needs_member" | "needs_match"))
                .count(),
            media_issues: self.games.values().filter(|game| game.media_issue).count(),
            systems_written: summary.systems_written,
            cancelled: summary.cancelled,
            blocked: summary.blocked,
            provider: summary.provider,
        }
    }
}

pub fn run<P, F>(
    env: &Env,
    args: &ScrapeArgs,
    saved: &SavedSettings,
    source: &'static str,
    verbose: bool,
    output: &Output,
    factory: F,
) -> i32
where
    P: OnlineClient,
    F: FnOnce(ApiLog) -> Result<P, ApiError>,
{
    match execute(env, args, saved, source, verbose, output, factory) {
        Ok(code) => code,
        Err(failure) => output.failure(&failure),
    }
}

fn execute<P, F>(
    env: &Env,
    args: &ScrapeArgs,
    saved: &SavedSettings,
    source: &'static str,
    verbose: bool,
    output: &Output,
    factory: F,
) -> Result<i32, Failure>
where
    P: OnlineClient,
    F: FnOnce(ApiLog) -> Result<P, ApiError>,
{
    let scanned = scan::load(&args.card, saved)?;
    let selected = scan::selected(&scanned, &args.settings)?;
    let mut options = saved.options.clone();
    options.preview = args.dry_run;
    options.backup_dir = storage::backup_folder(&saved.options);
    for (flag, values) in [("member", &args.members), ("match", &args.matches)] {
        for value in values {
            // Try each '=' as the separator because both ROM names and choice
            // labels may contain it. Only the path part is normalized.
            let mut resolutions = selected.iter().filter_map(|game| {
                let path = scan::relative_path(game);
                value.match_indices('=').find_map(|(separator, _)| {
                    (scan::normalized_selection(&value[..separator]) == path)
                        .then(|| (game, path.clone(), &value[separator + 1..]))
                })
            });
            let (game, path, label) = resolutions.next().ok_or_else(|| {
                Failure::usage(format!(
                    "--{flag} value must start with a discovered game path followed by '=': {value}"
                ))
            })?;
            if resolutions.next().is_some() {
                return Err(Failure::usage(format!(
                    "Ambiguous --{flag} value matches more than one discovered game path: {value}"
                )));
            }
            if label.is_empty() {
                return Err(Failure::usage(format!(
                    "Invalid --{flag} value for {path}: LABEL must not be empty."
                )));
            }
            if flag == "member" {
                options
                    .choices
                    .insert(game.rom.path.clone(), label.to_owned());
            } else {
                options
                    .matches
                    .insert(game.rom.path.clone(), label.to_owned());
            }
        }
    }
    let any_lookup = selected
        .iter()
        .any(|game| scan::plan(&scanned, game, &options) == Plan::LookUp);
    let mut state = RunState::new(&selected, &scanned, &options);
    if !any_lookup {
        let summary = state.summary(Summary {
            skipped: selected.len(),
            ..Summary::default()
        });
        return Ok(finish(
            args, &scanned, saved, source, output, state, summary,
        ));
    }

    let _online = online_lock(env)?;
    let credentials = (env.credentials)().map_err(api_failure)?;
    let log = session_log(saved, output);
    let client = factory(log.clone()).map_err(api_failure)?;
    let runtime = runtime()?;
    let control = Arc::new(Control {
        log: log.clone(),
        ..Control::default()
    });
    // Held until the command returns, after its last output, so a second
    // Ctrl+C still ends the process if writing that output blocks.
    let _watcher = signal::watch(&control, output)?;
    let authenticated = runtime.block_on(control.interruptible(client.authenticate(&credentials)));
    let result = match authenticated {
        None => {
            runtime.block_on(client.wait_idle());
            if verbose {
                output.verbose(&log);
            }
            return Ok(output.failure(&Failure::new(Exit::Cancelled, "cancelled", "Cancelled")));
        }
        Some(Err(error)) => {
            runtime.block_on(client.wait_idle());
            let stopped = control.stopped();
            if verbose {
                output.verbose(&log);
            }
            let failure = if stopped {
                Failure::new(Exit::Cancelled, "cancelled", "Cancelled")
            } else {
                api_failure(error)
            };
            return Ok(output.failure(&failure));
        }
        Some(Ok(())) => {
            let roms: Vec<_> = selected.iter().map(|game| game.rom.clone()).collect();
            let provider = client.provider(&credentials);
            runtime.block_on(engine::run(
                &scanned.root,
                &roms,
                &provider,
                &options,
                &control,
                |event| state.event(event, args.show_xml, output),
            ))
        }
    };
    runtime.block_on(client.wait_idle());
    let stopped = control.stopped();
    if verbose {
        output.verbose(&log);
    }
    let summary = result.map_err(|error| {
        // A Ctrl+C wins over the error it may have caused, including one
        // that arrived during the final pacing wait.
        if stopped || error.to_string() == "Cancelled" {
            Failure::new(Exit::Cancelled, "cancelled", "Cancelled")
        } else {
            Failure::card(error.to_string())
        }
    })?;
    let mut summary = state.summary(summary);
    summary.cancelled |= stopped;
    Ok(finish(
        args, &scanned, saved, source, output, state, summary,
    ))
}

#[allow(clippy::too_many_arguments)]
fn finish(
    args: &ScrapeArgs,
    scanned: &Scanned,
    saved: &SavedSettings,
    source: &'static str,
    output: &Output,
    state: RunState,
    summary: SummaryOutput,
) -> i32 {
    let failure = result_failure(&summary);
    if !output.json {
        render_human(output, &state, &summary, args.dry_run);
    }
    let payload = ScrapeOutput {
        card: scanned.card.display().to_string(),
        mode: if args.dry_run { "dry_run" } else { "write" },
        settings: settings::output(saved, source, &args.settings),
        summary,
        systems: state.systems.into_values().collect(),
        games: state.games.into_values().collect(),
    };
    match failure {
        Some(failure) => output.failure_with_payload(&failure, payload),
        None => output.success(payload),
    }
}

fn render_human(output: &Output, state: &RunState, summary: &SummaryOutput, preview: bool) {
    for game in state.games.values() {
        let detail = game
            .error
            .as_ref()
            .or(game.note.as_ref())
            .map(|text| format!(" · {text}"))
            .unwrap_or_default();
        output.line(&format!("{} · {}{}", game.status, game.path, detail));
        let flag = match game.status {
            "needs_member" => Some("--member"),
            "needs_match" => Some("--match"),
            _ => None,
        };
        if let (Some(flag), Some(choices)) = (flag, &game.choices) {
            for choice in choices {
                output.line(&format!("  {flag} {}={choice}", game.path));
            }
        }
    }
    for system in state.systems.values() {
        if let Some(backup) = &system.backup {
            output.line(&format!("Backup · {backup}"));
        }
        if let Some(xml) = &system.proposed_gamelist {
            output.line(&format!("Proposed {}/gamelist.xml:\n{xml}", system.folder));
        }
    }
    output.line(&format!(
        "{} · {} prepared · {} skipped · {} failed · {} systems written",
        if preview { "Preview only" } else { "Finished" },
        summary.prepared,
        summary.skipped,
        summary.failed,
        summary.systems_written
    ));
}

fn result_failure(summary: &SummaryOutput) -> Option<Failure> {
    if summary.cancelled {
        return Some(Failure::new(Exit::Cancelled, "cancelled", "Cancelled"));
    }
    match summary.provider {
        Some(ProviderFailure::MissingCredentials) => {
            return Some(api_failure(ApiError::MissingCredentials));
        }
        Some(ProviderFailure::Authentication) => {
            return Some(api_failure(ApiError::Authentication));
        }
        Some(ProviderFailure::RateLimited) => {
            return Some(api_failure(ApiError::RateLimited));
        }
        Some(ProviderFailure::Other) => {
            return Some(Failure::new(
                Exit::Network,
                "network",
                "Network or provider error.",
            ));
        }
        Some(ProviderFailure::NotFound) => {}
        None if summary.blocked => {
            return Some(Failure::new(
                Exit::Network,
                "network",
                "ScreenScraper stopped the run.",
            ));
        }
        None => {}
    }
    if summary.failed > 0 {
        return Some(Failure::new(
            Exit::Problems,
            "problems",
            "Finished with failed games.",
        ));
    }
    if summary.needs_choice > 0 {
        return Some(Failure::new(
            Exit::Problems,
            "problems",
            "Finished with games that need a choice.",
        ));
    }
    None
}

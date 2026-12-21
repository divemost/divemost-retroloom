//! Headless commands using the same discovery, planning and scrape engine as the GUI.
//! This module and its children never depend on eframe, egui or rfd.
mod account;
pub mod args;
pub mod output;
mod scan;
mod scrape;
pub mod settings;
mod signal;
mod systems;

use crate::{
    api_log::ApiLog,
    engine::{Provider, ScreenScraper},
    screenscraper::{AccountInfo, ApiError, Client, Credentials, built_in_developer},
    storage,
};
use clap::{Parser, error::ErrorKind};
use output::{Exit, Failure, Output, SharedWriter};
use settings::SavedSettings;
use std::{
    ffi::OsString,
    fs::File,
    io::{IsTerminal, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
};

/// Process services and output streams. Tests supply temporary settings and
/// default storage directories, a fake keyring loader and captured writers.
pub struct Env {
    pub settings_dir: Option<PathBuf>,
    /// Base for backup and log folders left empty in the settings. Production
    /// uses `Documents/Retroloom`; tests must use a temporary directory.
    default_dir: PathBuf,
    pub credentials: fn() -> Result<Credentials, ApiError>,
    pub stdout: SharedWriter,
    pub stderr: SharedWriter,
    /// Whether progress lines belong on stderr (normally stderr.is_terminal()).
    pub interactive: bool,
}

impl Env {
    pub fn new(
        settings_dir: Option<PathBuf>,
        default_dir: PathBuf,
        credentials: fn() -> Result<Credentials, ApiError>,
        stdout: impl Write + Send + 'static,
        stderr: impl Write + Send + 'static,
        interactive: bool,
    ) -> Self {
        Self {
            settings_dir,
            default_dir,
            credentials,
            stdout: Arc::new(Mutex::new(Box::new(stdout))),
            stderr: Arc::new(Mutex::new(Box::new(stderr))),
            interactive,
        }
    }

    pub fn stdio(settings_dir: Option<PathBuf>) -> Self {
        Self::new(
            settings_dir,
            storage::default_folder(""),
            Credentials::load,
            std::io::stdout(),
            std::io::stderr(),
            std::io::stderr().is_terminal(),
        )
    }

    fn output(&self, command: &str, json: bool) -> Output {
        Output::new(
            command,
            json,
            self.interactive,
            self.stdout.clone(),
            self.stderr.clone(),
        )
    }
}

/// The online operations needed by `account` and `scrape`. Production uses
/// [`Client`]; integration tests can provide a completely offline mock.
pub trait OnlineClient {
    fn account(
        &self,
        credentials: &Credentials,
    ) -> impl Future<Output = Result<AccountInfo, ApiError>>;
    fn authenticate(&self, credentials: &Credentials)
    -> impl Future<Output = Result<(), ApiError>>;
    fn provider<'a>(&'a self, credentials: &'a Credentials) -> impl Provider + 'a;
    fn wait_idle(&self) -> impl Future<Output = ()>;
}

impl OnlineClient for Client {
    fn account(
        &self,
        credentials: &Credentials,
    ) -> impl Future<Output = Result<AccountInfo, ApiError>> {
        Client::account(self, credentials)
    }

    fn authenticate(
        &self,
        credentials: &Credentials,
    ) -> impl Future<Output = Result<(), ApiError>> {
        Client::authenticate(self, credentials)
    }

    fn provider<'a>(&'a self, credentials: &'a Credentials) -> impl Provider + 'a {
        ScreenScraper(self, credentials)
    }

    fn wait_idle(&self) -> impl Future<Output = ()> {
        Client::wait_idle(self)
    }
}

/// Run one CLI invocation using the real keyring loader supplied by `env` and
/// the real ScreenScraper client.
pub fn run<I, T>(args: I, env: &Env) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    run_with(args, env, Client::with_log)
}

/// Run with an offline client factory. This is public so integration tests can
/// exercise the full command flow without network or keyring access.
#[doc(hidden)]
pub fn run_with<I, T, P, F>(args: I, env: &Env, factory: F) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
    P: OnlineClient,
    F: FnOnce(ApiLog) -> Result<P, ApiError>,
{
    let raw: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let json = raw.iter().any(|arg| arg == "--json");
    let command = raw
        .iter()
        .skip(1)
        .filter_map(|arg| arg.to_str())
        .find(|arg| crate::dispatch::SUBCOMMANDS.contains(arg))
        .unwrap_or("retroloom")
        .to_owned();
    let has_write_mode = raw.iter().any(|arg| arg == "--dry-run" || arg == "--yes");
    let output = env.output(&command, json);
    let cli = match args::Cli::try_parse_from(raw) {
        Ok(cli) => cli,
        Err(error) => {
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) {
                output.stdout(&error.to_string());
                return 0;
            }
            let missing_mode = command == "scrape"
                && error.kind() == ErrorKind::MissingRequiredArgument
                && !has_write_mode;
            let message = if missing_mode {
                "Add --dry-run to preview or --yes to write.".to_owned()
            } else {
                error.to_string()
            };
            if json {
                return output.failure(&Failure::usage(message));
            }
            if missing_mode {
                output.diagnostic("error: Add --dry-run to preview or --yes to write.");
            } else {
                output.stderr(&error.to_string());
            }
            return Exit::Usage.code();
        }
    };

    match cli.command {
        args::CliCommand::Systems => systems::run(&env.output("systems", cli.json)),
        args::CliCommand::Scan(arguments) => {
            let output = env.output("scan", cli.json);
            if let Err(message) = settings::validate_flags(&arguments.settings) {
                return output.failure(&Failure::usage(message));
            }
            let (saved, source) = match load_settings(env, cli.defaults) {
                Ok(saved) => saved,
                Err(failure) => return output.failure(&failure),
            };
            let saved = match settings::apply(saved, &arguments.settings) {
                Ok(saved) => saved,
                Err(message) => return output.failure(&Failure::usage(message)),
            };
            scan::run(&arguments, &saved, source, &output)
        }
        args::CliCommand::Account => {
            let output = env.output("account", cli.json);
            let (saved, _) = match load_settings(env, cli.defaults) {
                Ok(saved) => saved,
                Err(failure) => return output.failure(&failure),
            };
            account::run(env, &saved, cli.verbose, &output, factory)
        }
        args::CliCommand::Scrape(arguments) => {
            let output = env.output("scrape", cli.json);
            if let Err(message) = settings::validate_flags(&arguments.settings) {
                return output.failure(&Failure::usage(message));
            }
            let (saved, source) = match load_settings(env, cli.defaults) {
                Ok(saved) => saved,
                Err(failure) => return output.failure(&failure),
            };
            let saved = match settings::apply(saved, &arguments.settings) {
                Ok(saved) => saved,
                Err(message) => return output.failure(&Failure::usage(message)),
            };
            scrape::run(
                env,
                &arguments,
                &saved,
                source,
                cli.verbose,
                &output,
                factory,
            )
        }
    }
}

fn load_settings(env: &Env, defaults: bool) -> Result<(SavedSettings, &'static str), Failure> {
    let (mut saved, source) = settings::read(env.settings_dir.as_deref(), defaults)
        .map_err(|error| Failure::new(Exit::Settings, "settings", error.message))?;
    if saved.options.backup_dir.as_os_str().is_empty() {
        saved.options.backup_dir = env.default_dir.join("Backup");
    }
    if saved.log_dir.as_os_str().is_empty() {
        saved.log_dir = env.default_dir.join("Logs");
    }
    Ok((saved, source))
}

fn online_lock(env: &Env) -> Result<File, Failure> {
    let dir = env.settings_dir.as_deref().ok_or_else(|| {
        Failure::internal("Cannot take online.lock: the settings directory is unavailable.")
    })?;
    match storage::try_lock(dir, "online.lock") {
        Ok(Some(file)) => Ok(file),
        Ok(None) => Err(Failure::new(
            Exit::Busy,
            "busy",
            "Another Retroloom scrape is running.",
        )),
        Err(error) => Err(Failure::card(format!("Cannot take online.lock: {error}"))),
    }
}

fn session_log(saved: &SavedSettings, output: &Output) -> ApiLog {
    let log = ApiLog::default();
    let folder = storage::log_folder(&saved.log_dir);
    let result = (|| {
        std::fs::create_dir_all(&folder)?;
        let stamp = crate::api_log::file_stamp();
        for n in 1..100 {
            let suffix = if n == 1 {
                String::new()
            } else {
                format!("_{n}")
            };
            let path = folder.join(format!("cli-{stamp}{suffix}.log"));
            match File::create_new(&path) {
                Ok(file) => {
                    log.save_to(file);
                    let _ = storage::prune(&folder, "cli-", ".log", saved.keep_logs);
                    return Ok(());
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "too many session logs share this timestamp",
        ))
    })();
    if let Err(error) = result {
        output.diagnostic(&format!(
            "Warning: Couldn't save the CLI session log: {error}"
        ));
    }
    log
}

fn api_failure(error: ApiError) -> Failure {
    match error {
        ApiError::MissingCredentials | ApiError::Vault => {
            Failure::new(Exit::NoAccount, "no_account", error.to_string())
        }
        ApiError::Authentication => {
            Failure::new(Exit::Rejected, "account_rejected", error.to_string())
        }
        ApiError::RateLimited => Failure::new(Exit::Quota, "quota", error.to_string()),
        _ => Failure::new(Exit::Network, "network", error.to_string()),
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, Failure> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| Failure::internal(format!("Cannot start the async runtime: {error}")))
}

fn developer_kind() -> &'static str {
    if built_in_developer().is_some() {
        "built_in"
    } else {
        "saved"
    }
}

#[cfg(test)]
mod tests;

use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

pub const EXIT_CODES: &str = "Exit codes:\n  0    OK\n  1    Finished with problems\n  2    Usage error\n  3    Card or write error\n  4    No usable saved account\n  5    Account rejected\n  6    Quota or rate limit stopped the run\n  7    Network or provider error\n  8    Busy (another Retroloom online job holds online.lock)\n  9    Saved settings unreadable (use --defaults)\n  70   Internal error\n  130  Cancelled";

#[derive(Parser)]
#[command(
    name = "retroloom",
    version,
    about = "Inspect and scrape a KNULLI / Batocera game library",
    after_long_help = EXIT_CODES
)]
pub struct Cli {
    /// Emit one schema-1 JSON document on stdout.
    #[arg(long, global = true)]
    pub json: bool,
    /// Ignore saved app.ron settings and use built-in defaults.
    #[arg(long, global = true)]
    pub defaults: bool,
    /// Print the sanitized ScreenScraper API log to stderr at the end.
    #[arg(short = 'v', long = "verbose", global = true)]
    pub verbose: bool,
    #[command(subcommand)]
    pub command: CliCommand,
}

#[derive(Subcommand)]
pub enum CliCommand {
    /// List the supported KNULLI system folders (offline).
    Systems,
    /// Show what a scrape would do, without going online or writing anything.
    Scan(ScanArgs),
    /// Verify the account saved in the system keyring and show its quotas.
    Account,
    /// Preview or write metadata and media using the saved account.
    Scrape(ScrapeArgs),
}

#[derive(Args)]
pub struct ScanArgs {
    /// Card or library folder. A nested roms/ folder is detected automatically.
    pub card: PathBuf,
    /// List only games that need a lookup or are shadowed.
    #[arg(long)]
    pub pending: bool,
    #[command(flatten)]
    pub settings: SettingsArgs,
}

#[derive(Args)]
#[command(group(
    ArgGroup::new("write_mode")
        .args(["dry_run", "yes"])
        .required(true)
        .multiple(false)
))]
pub struct ScrapeArgs {
    /// Card or library folder. A nested roms/ folder is detected automatically.
    pub card: PathBuf,
    /// Look up and prepare changes without downloading media or writing gamelists.
    #[arg(long)]
    pub dry_run: bool,
    /// Download selected media and write gamelists, with backups.
    #[arg(long)]
    pub yes: bool,
    /// Include each proposed gamelist.xml in output (requires --dry-run).
    #[arg(long, requires = "dry_run")]
    pub show_xml: bool,
    /// Choose an archive member reported by an earlier run: PATH=MEMBER.
    #[arg(long = "member", value_name = "PATH=MEMBER")]
    pub members: Vec<String>,
    /// Choose a provider match label reported by an earlier run: PATH=LABEL.
    #[arg(long = "match", value_name = "PATH=LABEL")]
    pub matches: Vec<String>,
    #[command(flatten)]
    pub settings: SettingsArgs,
}

#[derive(Clone, Args, Default)]
pub struct SettingsArgs {
    /// Restrict the run to this system folder. Repeatable.
    #[arg(long = "system", value_name = "FOLDER")]
    pub systems: Vec<String>,
    /// Select one discovered card-relative game path. Repeatable.
    #[arg(long = "game", value_name = "PATH")]
    pub games: Vec<String>,
    /// Replace saved folder aliases. Repeatable folder=system pairs.
    #[arg(long = "alias", value_name = "FOLDER=SYSTEM")]
    pub aliases: Vec<String>,
    /// How listed games are handled.
    #[arg(long, value_enum)]
    pub policy: Option<PolicyArg>,
    /// Comma-separated media types, or none. cover=box2d and wheel=logo.
    #[arg(long, value_name = "LIST")]
    pub media: Option<String>,
    /// Scrape media only for games already listed in gamelist.xml.
    #[arg(long)]
    pub media_only: bool,
    /// Refresh metadata, preserving media and selecting no media downloads.
    #[arg(long)]
    pub refresh_metadata: bool,
    /// Try the filename when no hash matches.
    #[arg(long, overrides_with = "no_filename_fallback")]
    pub filename_fallback: bool,
    /// Disable filename fallback, overriding saved settings.
    #[arg(long, overrides_with = "filename_fallback")]
    pub no_filename_fallback: bool,
    /// Two-letter metadata language code.
    #[arg(long)]
    pub language: Option<String>,
    /// Comma-separated region codes in priority order.
    #[arg(long)]
    pub regions: Option<String>,
    /// Preferred media width in pixels; 0 chooses automatically.
    #[arg(long, value_name = "PX")]
    pub width: Option<u32>,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum PolicyArg {
    Fill,
    Skip,
    Replace,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn dispatch_subcommands_match_clap_including_help() {
        let mut command = Cli::command();
        command.build();
        let names: Vec<String> = command
            .get_subcommands()
            .map(|command| command.get_name().to_owned())
            .collect();
        assert_eq!(names, crate::dispatch::SUBCOMMANDS);
    }
}

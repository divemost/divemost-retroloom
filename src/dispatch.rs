//! Decide which kind of process launch this is without touching the file system.
//! This module deliberately uses only `std`: the Windows shim includes it directly.
use std::ffi::OsStr;

pub const SUBCOMMANDS: &[&str] = &["systems", "scan", "account", "scrape", "help"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Gui,
    WarmUp,
    Cli,
}

/// A known subcommand or an option selects the CLI. Every other first argument
/// retains the desktop app's original meaning: it is a library folder to open.
pub fn mode(first: Option<&OsStr>) -> Mode {
    let Some(first) = first else {
        return Mode::Gui;
    };
    if first == OsStr::new("--warm-up") {
        return Mode::WarmUp;
    }
    // Older macOS versions start an app from Finder with a `-psn_…` process
    // serial number. That is a window launch, not an option.
    if first.to_str().is_some_and(|arg| arg.starts_with("-psn_")) {
        return Mode::Gui;
    }
    if first
        .to_str()
        .is_some_and(|arg| arg.starts_with('-') || SUBCOMMANDS.contains(&arg))
    {
        Mode::Cli
    } else {
        Mode::Gui
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_is_exact_and_does_not_inspect_paths() {
        let cases = [
            (None, Mode::Gui),
            (Some("--warm-up"), Mode::WarmUp),
            (Some("/userdata/roms"), Mode::Gui),
            (Some(r"C:\roms"), Mode::Gui),
            (Some("./scan"), Mode::Gui),
            (Some("scan"), Mode::Cli),
            (Some("-h"), Mode::Cli),
            (Some("--json"), Mode::Cli),
            (Some("Scan"), Mode::Gui),
            (Some("-x"), Mode::Cli),
            (Some("-psn_0_12345"), Mode::Gui),
        ];
        for (arg, expected) in cases {
            assert_eq!(mode(arg.map(OsStr::new)), expected, "{arg:?}");
        }
        // Extra arguments never affect dispatch; `scan x` still starts with scan.
        assert_eq!(mode(Some(OsStr::new("scan"))), Mode::Cli);
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_first_argument_is_a_gui_folder() {
        use std::os::unix::ffi::OsStrExt;
        assert_eq!(mode(Some(OsStr::from_bytes(b"roms-\xff"))), Mode::Gui);
    }
}

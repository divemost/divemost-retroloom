//! `retroloom-shim`: the console-subsystem Windows launcher, installed as
//! `retroloom.com` next to the GUI-subsystem `retroloom.exe`.
//!
//! A PE file with a `.com` name loads normally, and PATHEXT resolves `.COM`
//! before `.EXE`, so typing `retroloom` in a shell reaches this shim. It
//! starts its sibling `retroloom.exe` with the same arguments: detached, with
//! null standard handles, for a window launch, and as a waited-on child that
//! inherits this console's standard handles for the command line. Only that
//! sibling is ever started — never anything from `PATH` or the working
//! directory — so the installed pair cannot be split up by a look-alike.
//!
//! The shim uses nothing but `std`, including its one hand-declared `extern`,
//! so it stays small and dependency-free. `dispatch` is the module the main
//! binary also serves through the library. Everywhere else this target is a
//! stub that fails fast, which keeps `cargo test --all-targets` building on
//! the other platforms.

#[cfg(windows)]
#[path = "../dispatch.rs"]
mod dispatch;

#[cfg(windows)]
use std::{
    ffi::OsString,
    path::PathBuf,
    process::{Command, Stdio},
};

// kernel32's `SetConsoleCtrlHandler`, declared by hand so the shim needs no
// crate. A registered handler consumes Ctrl+C and Ctrl+Break only in the shim;
// unlike the process-wide ignore setting, handlers are not inherited by children.
#[cfg(windows)]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(control_type: u32) -> i32>,
        add: i32,
    ) -> i32;
}

#[cfg(not(windows))]
fn main() {
    eprintln!("retroloom-shim is only used on Windows");
    std::process::exit(70);
}

#[cfg(windows)]
fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let Some(target) = sibling_exe() else {
        eprintln!("retroloom.exe not found next to retroloom.com");
        std::process::exit(70);
    };
    match dispatch::mode(args.first().map(OsString::as_os_str)) {
        // A window launch: hand the prompt back at once and let the window
        // open on its own. Null standard handles keep the child quiet.
        dispatch::Mode::Gui => {
            let spawned = Command::new(&target)
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Err(e) = spawned {
                eprintln!("retroloom.exe could not be started: {e}");
                std::process::exit(70);
            }
        }
        // A command-line or warm-up run: wait for the child and pass its exit
        // code on. All three standard handles are inherited, so pipes and
        // redirection set up for the shim reach the child.
        dispatch::Mode::Cli | dispatch::Mode::WarmUp => {
            install_console_handler();
            let status = Command::new(&target).args(&args).status();
            std::process::exit(status.ok().and_then(|s| s.code()).unwrap_or(70));
        }
    }
}

/// The `retroloom.exe` installed next to this shim, or `None` when there is
/// none to run. Only the sibling of this executable is considered, so nothing
/// but the installed GUI binary is ever started.
#[cfg(windows)]
fn sibling_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let target = exe.with_file_name("retroloom.exe");
    target.is_file().then_some(target)
}

/// Consume Ctrl+C and Ctrl+Break in the shim so it survives to forward the
/// child's exit code. Unlike `SetConsoleCtrlHandler(None, TRUE)`, this handler
/// is not inherited, so `retroloom.exe` retains normal Ctrl+C processing.
#[cfg(windows)]
unsafe extern "system" fn console_event(control_type: u32) -> i32 {
    // CTRL_C_EVENT and CTRL_BREAK_EVENT are 0 and 1. Return TRUE only for
    // those events and let Windows handle everything else normally.
    i32::from(matches!(control_type, 0 | 1))
}

#[cfg(windows)]
fn install_console_handler() {
    // SAFETY: `console_event` has the required ABI and remains valid for the
    // entire process. A failure leaves the default behaviour in place.
    unsafe {
        SetConsoleCtrlHandler(Some(console_event), 1);
    }
}

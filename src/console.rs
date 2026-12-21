//! Windows console attachment for the command-line branch.
//!
//! The binary is built with the GUI subsystem, so Windows gives it no console:
//! output written to the standard handles would go nowhere. [`attach`] borrows
//! the console of the process that started this one, keeps redirected pipes
//! and files ahead of it, and lets a console Ctrl+C reach this process. Only
//! the command-line branch calls it; a window launch never does.

use windows_sys::Win32::{
    Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_UNKNOWN,
        GetFileType, OPEN_EXISTING,
    },
    System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE,
        STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleCtrlHandler, SetStdHandle,
    },
};

/// Borrow the parent process's console and point the three standard handles
/// somewhere useful. Must run before any output: `std` looks the handles up
/// again on each write, so `stdout()` and `stderr()` work once it returns.
pub fn attach() {
    // Restore normal console-event delivery before the CLI installs its own
    // handler. In particular, never inherit a parent's process-wide ignore
    // setting: the child must see the first Ctrl+C so it can cancel cleanly.
    // SAFETY: a null handler with FALSE is the documented reset operation.
    unsafe { SetConsoleCtrlHandler(None, 0) };
    let original_in = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    let original_out = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    let original_err = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    // Attaching is also what routes a console Ctrl+C to this process. It fails
    // when the parent has no console (an agent driving pipes, a window
    // launch); that is ignored, because redirected output never needed one.
    let attached = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0;
    point(
        STD_INPUT_HANDLE,
        original_in,
        "CONIN$",
        GENERIC_READ,
        attached,
    );
    point(
        STD_OUTPUT_HANDLE,
        original_out,
        "CONOUT$",
        GENERIC_WRITE,
        attached,
    );
    point(
        STD_ERROR_HANDLE,
        original_err,
        "CONOUT$",
        GENERIC_WRITE,
        attached,
    );
}

/// Point standard handle `slot` somewhere useful after attaching: an inherited
/// pipe or file keeps winning over the console, and only a slot that started
/// without one is pointed at the attached console.
fn point(slot: STD_HANDLE, original: HANDLE, device: &str, access: u32, attached: bool) {
    if usable(original) {
        // Put the caller's redirection back, in case attaching replaced it.
        // SAFETY: `slot` is one of the three standard-handle ids and `original`
        // is a live handle this process owns.
        unsafe { SetStdHandle(slot, original) };
    } else if attached && let Some(console) = open_console(device, access) {
        // SAFETY: as above, with the handle just opened on the attached console.
        unsafe { SetStdHandle(slot, console) };
    }
}

/// Whether a handle this process was given leads somewhere. A GUI-subsystem
/// process starts with none, so a null handle, the invalid sentinel and an
/// unknown file type all count as nothing.
fn usable(handle: HANDLE) -> bool {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return false;
    }
    // SAFETY: the handle is non-null and not the invalid sentinel, so asking
    // the file system what it leads to cannot fault.
    let kind = unsafe { GetFileType(handle) };
    kind != FILE_TYPE_UNKNOWN
}

/// Open `CONIN$` or `CONOUT$` with `access` on the attached console, or `None`
/// when it cannot be opened. The slot then keeps what it had, and output is
/// lost exactly as it would have been without attaching.
fn open_console(device: &str, access: u32) -> Option<HANDLE> {
    let wide: Vec<u16> = device.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` ends in a null terminator and outlives the call, the null
    // pointers are the documented defaults, and the returned handle is left
    // open for the rest of the process: it becomes a standard handle.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    (handle != INVALID_HANDLE_VALUE).then_some(handle)
}

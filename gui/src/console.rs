//! On Windows the GUI is a GUI program (`windows_subsystem = "windows"`), so
//! a double-click opens no console window beside it. Such a program gets no
//! console from the terminal it was started in either, so `--help`,
//! `--version` and an argument error would print nowhere. `attach` borrows
//! that terminal's console for them, before anything prints.
//!
//! Elsewhere it does nothing.

/// Print through the console of the terminal the GUI was started from, if
/// there is one. Output already redirected to a file or a pipe stays there.
#[cfg(windows)]
pub fn attach() {
    use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
    };

    // SAFETY: plain Win32 calls on handles this process owns; every pointer
    // passed is either null or a NUL-terminated string that outlives the call.
    unsafe {
        let unset = |h: windows_sys::Win32::Foundation::HANDLE| h.is_null() || h == INVALID_HANDLE_VALUE;
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        let err = GetStdHandle(STD_ERROR_HANDLE);
        // Redirected (`> file`, a pipe): the handles are set; leave them.
        if !unset(out) && !unset(err) {
            return;
        }
        // Started by a double-click, there is no parent console: nothing to do.
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        // Attaching doesn't fill in a GUI program's standard handles: open
        // the console's output and set the ones that were missing. Rust's
        // stdout and stderr look the handle up on each write.
        let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
        let console = CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if unset(console) {
            return;
        }
        if unset(out) {
            SetStdHandle(STD_OUTPUT_HANDLE, console);
        }
        if unset(err) {
            SetStdHandle(STD_ERROR_HANDLE, console);
        }
        // The terminal printed its prompt when the GUI started, since it
        // doesn't wait for a GUI program: start on a line of our own.
        println!();
    }
}

#[cfg(not(windows))]
pub fn attach() {}

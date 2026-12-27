use std::path::Path;

use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
        },
    },
    core::PWSTR,
};

/// The window that was active before the launcher. Stored as a number so that it can cross threads.
#[derive(Clone, Copy)]
pub struct Focus(isize);

impl Focus {
    #[must_use]
    pub fn current() -> Self {
        Self(foreground().0 as isize)
    }

    pub fn restore(self) {
        if self.0 != 0 {
            // SAFETY: Windows accepts a stale window handle here and simply fails.
            let _ = unsafe { SetForegroundWindow(HWND(self.0 as _)) };
        }
    }
}

pub(super) fn foreground() -> HWND {
    // SAFETY: takes no arguments; a null result is handled by the callers.
    unsafe { GetForegroundWindow() }
}

/// Executable file name of the program that owns a window.
pub(super) fn program_of(window: HWND) -> Option<String> {
    let mut process_id = 0;
    // SAFETY: `process_id` outlives the call. Invalid handles leave it at zero.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut process_id)) };
    if process_id == 0 {
        return None;
    }
    let mut buffer = [0u16; 1024];
    let mut length = 1024;
    // SAFETY: the handle is closed below, and `length` states the true size of `buffer`.
    let result = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &raw mut length,
        );
        let _ = CloseHandle(process);
        result
    };
    result.ok()?;
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    Some(Path::new(&path).file_name()?.to_string_lossy().into_owned())
}

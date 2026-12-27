use std::thread;

use perch_core::clipboard::Origin;
use windows::{
    Win32::{
        Foundation::HGLOBAL,
        System::{
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, GetClipboardData, GetClipboardOwner,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
            },
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, GetMessageW, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE,
            WM_CLIPBOARDUPDATE,
        },
    },
    core::{PCWSTR, w},
};

use super::window::{foreground, program_of};

/// Calls `on_change` on a background thread after every copy. The contents are not read here.
pub fn watch_clipboard(on_change: impl Fn(Origin) + Send + 'static) {
    thread::spawn(move || {
        if let Err(e) = listen(&on_change) {
            log::error!("cannot watch the clipboard: {e}");
        }
    });
}

fn listen(on_change: &impl Fn(Origin)) -> windows::core::Result<()> {
    // SAFETY: plain window creation with a built-in class. The window belongs to this thread, which
    // runs its message loop until the process ends.
    unsafe {
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )?;
        AddClipboardFormatListener(window)?;
    }
    let mut message = MSG::default();
    // SAFETY: `message` outlives the call. The message we need is posted, so no window procedure of
    // our own is required.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        if message.message == WM_CLIPBOARDUPDATE {
            on_change(origin());
        }
    }
    Ok(())
}

fn origin() -> Origin {
    // SAFETY: takes no arguments.
    let owner = unsafe { GetClipboardOwner() }.ok();
    // Some programs copy without an owner window; the active window is then the best guess.
    let app = owner
        .and_then(program_of)
        .or_else(|| program_of(foreground()))
        .unwrap_or_default();
    Origin {
        concealed: is_concealed(),
        app,
    }
}

/// Formats that password managers add to ask not to be recorded.
fn is_concealed() -> bool {
    // SAFETY: registers or looks up constant names, then only asks whether they are present.
    unsafe {
        let present = |name: PCWSTR| {
            let format = RegisterClipboardFormatW(name);
            (format != 0 && IsClipboardFormatAvailable(format).is_ok()).then_some(format)
        };
        present(w!("ExcludeClipboardContentFromMonitorProcessing")).is_some()
            || present(w!("Clipboard Viewer Ignore")).is_some()
            || present(w!("CanIncludeInClipboardHistory"))
                .is_some_and(|format| read_number(format) != Some(1))
    }
}

/// Reads a clipboard format that holds one 32-bit number.
fn read_number(format: u32) -> Option<u32> {
    // SAFETY: the memory belongs to the clipboard, which stays open while it is read. Its size is
    // checked first, and the read does not assume alignment.
    unsafe {
        OpenClipboard(None).ok()?;
        let value = GetClipboardData(format).ok().and_then(|handle| {
            let memory = HGLOBAL(handle.0);
            let pointer = GlobalLock(memory).cast::<u32>();
            let value = (!pointer.is_null() && GlobalSize(memory) >= size_of::<u32>())
                .then(|| pointer.read_unaligned());
            let _ = GlobalUnlock(memory);
            value
        });
        let _ = CloseClipboard();
        value
    }
}

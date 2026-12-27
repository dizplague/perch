//! Win32 calls. All unsafe code in Perch lives in this folder.
#![allow(unsafe_code)]

mod clipboard_watch;
mod icons;
mod input;
mod shell;
mod window;

pub use clipboard_watch::watch_clipboard;
pub use icons::icon_png;
pub use input::{InputHook, replace_typed, send_paste};
pub use shell::{apps, browser_folders, launch_app, open, reveal};
pub use window::Focus;

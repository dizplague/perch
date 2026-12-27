//! Operating-system services for Perch.
//!
//! Windows is the product. The other implementation exists only so that the interface can be
//! developed on a Mac; it has no clipboard history, snippet expansion or icons.

pub mod clipboard;
mod settings_pages;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as system;

#[cfg(not(windows))]
mod fallback;
#[cfg(not(windows))]
use fallback as system;

pub use settings_pages::settings_pages;
pub use system::{
    Focus, InputHook, apps, browser_folders, icon_png, launch_app, open, replace_typed, reveal,
    send_paste, watch_clipboard,
};

/// An installed application.
#[derive(Debug, Clone)]
pub struct App {
    pub name: String,
    pub target: String,
}

pub(crate) fn failed(action: &str, error: impl std::fmt::Display) -> perch_core::Error {
    perch_core::Error::Host(format!("{action}: {error}"))
}

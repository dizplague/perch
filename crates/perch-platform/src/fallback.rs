//! Enough of macOS to develop the interface there.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use perch_core::{Error, Result, clipboard::Origin, input::KeyInput};

use crate::{App, failed};

fn run_open(args: &[&str]) -> Result<()> {
    let status = Command::new("open")
        .args(args)
        .status()
        .map_err(|e| failed("Cannot open this", e))?;
    if status.success() {
        Ok(())
    } else {
        Err(failed("Cannot open this", status))
    }
}

pub fn open(target: &str) -> Result<()> {
    run_open(&[target])
}

pub fn launch_app(target: &str, _admin: bool) -> Result<()> {
    run_open(&["-a", target])
}

pub fn reveal(path: &str) -> Result<()> {
    run_open(&["-R", path])
}

#[must_use]
pub fn apps() -> Vec<App> {
    ["/Applications", "/System/Applications"]
        .iter()
        .filter_map(|folder| Path::new(folder).read_dir().ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "app"))
        .map(|path| App {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            target: path.to_string_lossy().into_owned(),
        })
        .collect()
}

#[must_use]
pub fn icon_png(_target: &str, _size: i32) -> Option<Vec<u8>> {
    None
}

#[must_use]
pub fn browser_folders() -> Vec<PathBuf> {
    Vec::new()
}

/// The window that was active before the launcher.
#[derive(Clone, Copy)]
pub struct Focus;

impl Focus {
    #[must_use]
    pub fn current() -> Self {
        Self
    }
    pub fn restore(self) {}
}

pub fn send_paste() {}

pub fn replace_typed(_count: usize) {}

pub fn watch_clipboard(_on_change: impl Fn(Origin) + Send + 'static) {}

pub struct InputHook;

impl InputHook {
    pub fn start(_on_key: impl Fn(KeyInput) + Send + 'static) -> Result<Self> {
        Err(Error::Host(
            "Global key detection works on Windows only.".into(),
        ))
    }
}

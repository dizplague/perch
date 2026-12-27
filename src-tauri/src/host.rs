use std::{thread, time::Duration};

use perch_core::{
    Error, Result,
    model::{Content, Host},
};
use perch_platform::{self as platform, clipboard};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::{
    state::{State, lock},
    windows,
};

/// Connects the engine to the operating system.
pub struct AppHost {
    app: AppHandle,
}

impl AppHost {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl Host for AppHost {
    fn launch_app(&self, target: &str, admin: bool) -> Result<()> {
        platform::launch_app(target, admin)
    }

    fn open_path(&self, path: &str) -> Result<()> {
        platform::open(path)
    }

    fn open_url(&self, url: &str) -> Result<()> {
        platform::open(url)
    }

    fn reveal(&self, path: &str) -> Result<()> {
        platform::reveal(path)
    }

    fn clipboard_text(&self) -> Option<String> {
        clipboard::text()
    }

    fn copy(&self, content: &Content) -> Result<()> {
        clipboard::set(content, false)
    }

    fn paste(&self, content: &Content) -> Result<()> {
        clipboard::set(content, true)?;
        // A workflow may paste long after the launcher closed; then the active window is right.
        if windows::is_launcher_open(&self.app) {
            windows::hide_launcher(&self.app);
            let focus = *lock(&self.app.state::<State>().focus);
            focus.restore();
        }
        // Wait until the other program has the keyboard again.
        thread::sleep(Duration::from_millis(120));
        platform::send_paste();
        Ok(())
    }

    fn notify(&self, title: &str, body: &str) -> Result<()> {
        self.app
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show()
            .map_err(|e| Error::Host(format!("Cannot show a notification: {e}")))
    }
}

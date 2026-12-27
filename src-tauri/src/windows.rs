//! The launcher and Settings windows.

use std::{sync::atomic::Ordering, thread};

use perch_platform::Focus;
use tauri::{
    App, AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::state::{State, lock};

pub const LAUNCHER: &str = "launcher";
const SETTINGS: &str = "settings";
pub const LAUNCHER_WIDTH: f64 = 680.0;

pub fn create_launcher(app: &App) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == LAUNCHER);
    let config = config.ok_or(tauri::Error::WindowNotFound)?;
    WebviewWindowBuilder::from_config(app.handle(), config)?.build()?;
    Ok(())
}

pub fn is_launcher_open(app: &AppHandle) -> bool {
    app.state::<State>().launcher_open.load(Ordering::SeqCst)
}

pub fn show_launcher(app: &AppHandle) {
    let (Some(window), Some(state)) = (app.get_webview_window(LAUNCHER), app.try_state::<State>())
    else {
        return;
    };
    if !state.launcher_open.swap(true, Ordering::SeqCst) {
        *lock(&state.focus) = Focus::current();
    }
    let _ = window.emit("launcher-shown", ());
    let shown = place(&window)
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(e) = shown {
        log::error!("cannot show the launcher: {e}");
    }
}

pub fn hide_launcher(app: &AppHandle) {
    if app
        .state::<State>()
        .launcher_open
        .swap(false, Ordering::SeqCst)
        && let Some(window) = app.get_webview_window(LAUNCHER)
        && let Err(e) = window.hide()
    {
        log::error!("cannot hide the launcher: {e}");
    }
}

pub fn toggle_launcher(app: &AppHandle) {
    if is_launcher_open(app) {
        hide_launcher(app);
    } else {
        show_launcher(app);
    }
}

/// Centred, a fifth of the way down the screen that has the mouse pointer.
fn place(window: &WebviewWindow) -> tauri::Result<()> {
    let cursor = window.cursor_position()?;
    let Some(monitor) = window
        .monitor_from_point(cursor.x, cursor.y)?
        .or(window.primary_monitor()?)
    else {
        return Ok(());
    };
    let (origin, size) = (monitor.position(), monitor.size());
    #[allow(clippy::cast_possible_truncation)]
    let width = (LAUNCHER_WIDTH * monitor.scale_factor()) as i32;
    let screen_width = i32::try_from(size.width).unwrap_or(i32::MAX);
    let screen_height = i32::try_from(size.height).unwrap_or(i32::MAX);
    window.set_position(PhysicalPosition::new(
        origin.x + (screen_width - width) / 2,
        origin.y + screen_height / 5,
    ))
}

pub fn resize_launcher(app: &AppHandle, height: f64) -> tauri::Result<()> {
    match app.get_webview_window(LAUNCHER) {
        Some(window) => {
            window.set_size(LogicalSize::new(LAUNCHER_WIDTH, height.clamp(48.0, 640.0)))
        }
        None => Ok(()),
    }
}

pub fn open_settings(app: &AppHandle) {
    let app = app.clone();
    // On Windows, creating a web view inside an event handler can deadlock.
    thread::spawn(move || {
        let result = match app.get_webview_window(SETTINGS) {
            Some(window) => window.unminimize().and_then(|()| window.set_focus()),
            None => WebviewWindowBuilder::new(
                &app,
                SETTINGS,
                WebviewUrl::App("index.html?view=settings".into()),
            )
            .title("Perch Settings")
            .inner_size(860.0, 620.0)
            .min_inner_size(640.0, 440.0)
            .center()
            .build()
            .map(|_| ()),
        };
        if let Err(e) = result {
            log::error!("cannot open Settings: {e}");
        }
    });
}

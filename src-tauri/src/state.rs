use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};

use perch_core::{
    Engine, files::IndexCommand, input::SnippetMatcher, settings::DoubleTapKey, snippets,
};
use perch_platform::{Focus, InputHook};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::{background, shortcuts};

pub struct Indexing {
    pub running: AtomicBool,
    pub stop: AtomicBool,
}

pub struct State {
    pub engine: Arc<Engine>,
    pub indexer: Sender<IndexCommand>,
    pub indexing: Arc<Indexing>,
    /// The window to return to when pasting.
    pub focus: Mutex<Focus>,
    pub launcher_open: Arc<AtomicBool>,
    pub input: Mutex<Option<InputHook>>,
    pub matcher: Arc<Mutex<SnippetMatcher>>,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes the running app match the saved settings. Returns problems to show to the user.
pub fn apply_settings(app: &AppHandle) -> Vec<String> {
    let state = app.state::<State>();
    let settings = state.engine.settings();
    let mut problems = shortcuts::register(app);

    let autostart = app.autolaunch();
    if autostart.is_enabled().unwrap_or(false) != settings.launch_at_login {
        let changed = if settings.launch_at_login {
            autostart.enable()
        } else {
            autostart.disable()
        };
        if let Err(e) = changed {
            problems.push(format!("Start at sign-in could not be changed: {e}"));
        }
    }
    if let Err(e) = apply_input(app) {
        problems.push(e);
    }
    let _ = app.emit("settings-changed", ());
    problems
}

/// Restarts indexing with the current folders.
pub fn apply_folders(state: &State) {
    state.indexing.stop.store(true, Ordering::Relaxed);
    let _ = state
        .indexer
        .send(IndexCommand::SetRoots(state.engine.settings().file_folders));
}

/// Installs the global input hook only while a feature needs it.
pub fn apply_input(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<State>();
    let settings = state.engine.settings();
    let mut keywords = Vec::new();
    if settings.expand_snippets {
        keywords = snippets::list(&state.engine.db())
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|s| !s.keyword.is_empty())
            .map(|s| (s.keyword, s.id))
            .collect();
    }
    let needed = !keywords.is_empty() || settings.double_tap != DoubleTapKey::Off;
    lock(&state.matcher).set_keywords(keywords);

    let mut hook = lock(&state.input);
    if !needed {
        *hook = None;
    } else if hook.is_none() {
        *hook = Some(background::start_input(app).map_err(|e| e.to_string())?);
    }
    Ok(())
}

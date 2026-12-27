//! Everything the web view can ask for. Commands run on worker threads, never on the main thread.

use std::sync::atomic::Ordering;

use perch_core::{
    Error, clipboard,
    engine::Results,
    files, history, knowledge,
    model::{Effect, Item, Verb},
    settings::Settings,
    snippets::{self, Snippet},
    workflow::{Trigger, Workflow},
};
use serde::Serialize;
use tauri::{AppHandle, ipc::Response};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::{
    shortcuts,
    state::{self, State},
    windows,
};

type Shared<'a> = tauri::State<'a, State>;

/// A message for the user.
#[derive(Debug, Serialize)]
pub struct Failure(String);

impl<E: std::fmt::Display> From<E> for Failure {
    fn from(error: E) -> Self {
        Self(error.to_string())
    }
}

type Reply<T> = Result<T, Failure>;

// ---- Launcher ----

#[tauri::command(async)]
pub fn search(state: Shared, query: &str) -> Reply<Results> {
    Ok(state.engine.search(query)?)
}

/// `None` means that newer input made this request obsolete.
#[tauri::command(async)]
pub fn run_script_filter(state: Shared, query: &str) -> Reply<Option<Vec<Item>>> {
    match state.engine.run_script_filter(query) {
        Err(Error::Cancelled) => Ok(None),
        other => Ok(Some(other?)),
    }
}

#[tauri::command(async)]
pub fn verbs(state: Shared, id: &str) -> Reply<&'static [Verb]> {
    Ok(state.engine.verbs(id)?)
}

#[tauri::command(async)]
pub fn execute(
    app: AppHandle,
    state: Shared,
    query: &str,
    id: &str,
    verb: Option<Verb>,
) -> Reply<Effect> {
    let effect = state.engine.execute(query, id, verb)?;
    match effect {
        Effect::Hide => windows::hide_launcher(&app),
        Effect::OpenSettings => {
            windows::hide_launcher(&app);
            windows::open_settings(&app);
        }
        Effect::SetQuery(_) | Effect::Refresh => {}
    }
    Ok(effect)
}

#[tauri::command(async)]
pub fn query_history(state: Shared) -> Reply<Vec<String>> {
    Ok(history::queries(&state.engine.db())?)
}

/// PNG data, or nothing if there is no icon.
#[tauri::command(async)]
pub fn icon(target: &str) -> Response {
    Response::new(perch_platform::icon_png(target, 64).unwrap_or_default())
}

#[tauri::command(async)]
pub fn hide_launcher(app: AppHandle) {
    windows::hide_launcher(&app);
}

#[tauri::command(async)]
pub fn resize_launcher(app: AppHandle, height: f64) -> Reply<()> {
    Ok(windows::resize_launcher(&app, height)?)
}

// ---- Settings ----

#[tauri::command(async)]
pub fn open_settings(app: AppHandle) {
    windows::open_settings(&app);
}

#[tauri::command(async)]
pub fn get_settings(state: Shared) -> Settings {
    state.engine.settings()
}

/// Saves and applies the settings. Returns problems that did not prevent saving.
#[tauri::command(async)]
pub fn save_settings(app: AppHandle, state: Shared, settings: Settings) -> Reply<Vec<String>> {
    if !settings.hotkey.is_empty() {
        shortcuts::parse(&settings.hotkey)?;
    }
    let folders = state.engine.settings().file_folders;
    state.engine.save_settings(settings)?;
    if state.engine.settings().file_folders != folders {
        state::apply_folders(&state);
    }
    Ok(state::apply_settings(&app))
}

fn to_path(path: Option<FilePath>) -> Reply<Option<std::path::PathBuf>> {
    Ok(path.map(FilePath::into_path).transpose()?)
}

#[tauri::command(async)]
pub fn pick_folder(app: AppHandle) -> Reply<Option<std::path::PathBuf>> {
    to_path(app.dialog().file().blocking_pick_folder())
}

#[derive(Serialize)]
pub struct Status {
    version: String,
    windows: bool,
    indexing: bool,
    files: i64,
    data_folder: String,
}

#[tauri::command(async)]
pub fn status(app: AppHandle, state: Shared) -> Reply<Status> {
    Ok(Status {
        version: app.package_info().version.to_string(),
        windows: cfg!(windows),
        indexing: state.indexing.running.load(Ordering::Relaxed),
        files: files::count(&state.engine.db())?,
        data_folder: state.engine.paths().data.to_string_lossy().into_owned(),
    })
}

#[tauri::command(async)]
pub fn clear_clipboard(state: Shared) -> Reply<()> {
    Ok(clipboard::clear(
        &state.engine.db(),
        &state.engine.paths().clips(),
    )?)
}

/// Forgets usage, past searches and opened addresses.
#[tauri::command(async)]
pub fn clear_learning(state: Shared) -> Reply<()> {
    let db = state.engine.db();
    knowledge::clear(&db)?;
    Ok(history::clear(&db)?)
}

// ---- Snippets ----

#[tauri::command(async)]
pub fn list_snippets(state: Shared) -> Reply<Vec<Snippet>> {
    Ok(snippets::list(&state.engine.db())?)
}

#[tauri::command(async)]
pub fn save_snippet(app: AppHandle, state: Shared, snippet: Snippet) -> Reply<i64> {
    let id = snippets::save(&state.engine.db(), &snippet)?;
    state::apply_input(&app)?;
    Ok(id)
}

#[tauri::command(async)]
pub fn delete_snippet(app: AppHandle, state: Shared, id: i64) -> Reply<()> {
    snippets::delete(&state.engine.db(), id)?;
    Ok(state::apply_input(&app)?)
}

// ---- Workflows ----

#[tauri::command(async)]
pub fn list_workflows(state: Shared) -> Vec<Workflow> {
    state.engine.workflows()
}

#[derive(Serialize)]
pub struct Saved {
    id: String,
    problems: Vec<String>,
}

#[tauri::command(async)]
pub fn save_workflow(app: AppHandle, state: Shared, workflow: Workflow) -> Reply<Saved> {
    for flow in &workflow.flows {
        if let Trigger::Hotkey { shortcut } = &flow.trigger {
            shortcuts::parse(shortcut)?;
        }
    }
    let id = state.engine.save_workflow(&workflow)?;
    Ok(Saved {
        id,
        problems: shortcuts::register(&app),
    })
}

#[tauri::command(async)]
pub fn delete_workflow(app: AppHandle, state: Shared, id: &str) -> Reply<()> {
    state.engine.delete_workflow(id)?;
    shortcuts::register(&app);
    Ok(())
}

/// Returns the ID of the imported workflow, or nothing if the user closed the dialog.
#[tauri::command(async)]
pub fn import_workflow(app: AppHandle, state: Shared) -> Reply<Option<String>> {
    let picked = app
        .dialog()
        .file()
        .add_filter("Perch workflow", &["json"])
        .blocking_pick_file();
    match to_path(picked)? {
        Some(path) => Ok(Some(state.engine.import_workflow(&path)?)),
        None => Ok(None),
    }
}

#[tauri::command(async)]
pub fn export_workflow(app: AppHandle, state: Shared, id: &str) -> Reply<bool> {
    let picked = app
        .dialog()
        .file()
        .add_filter("Perch workflow", &["json"])
        .set_file_name(format!("{id}.json"))
        .blocking_save_file();
    match to_path(picked)? {
        Some(path) => {
            state.engine.export_workflow(id, &path)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

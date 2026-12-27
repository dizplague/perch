// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background;
mod commands;
mod host;
mod shortcuts;
mod state;
mod tray;
mod windows;

use std::sync::{Arc, Mutex, atomic::AtomicBool};

use perch_core::{Engine, engine::Paths};
use perch_platform::Focus;
use tauri::{App, Manager, RunEvent, WindowEvent, path::BaseDirectory};

use state::State;

fn main() {
    let app = tauri::Builder::default()
        // Must come first: a second start only brings up the running copy.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            windows::show_launcher(app);
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(1_000_000)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .setup(setup)
        .on_window_event(|window, event| {
            if window.label() != windows::LAUNCHER {
                return;
            }
            match event {
                WindowEvent::Focused(false) => windows::hide_launcher(window.app_handle()),
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    windows::hide_launcher(window.app_handle());
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::search,
            commands::run_script_filter,
            commands::verbs,
            commands::execute,
            commands::query_history,
            commands::icon,
            commands::hide_launcher,
            commands::resize_launcher,
            commands::open_settings,
            commands::get_settings,
            commands::save_settings,
            commands::pick_folder,
            commands::status,
            commands::list_snippets,
            commands::save_snippet,
            commands::delete_snippet,
            commands::list_workflows,
            commands::save_workflow,
            commands::delete_workflow,
            commands::import_workflow,
            commands::export_workflow,
            commands::clear_clipboard,
            commands::clear_learning,
        ])
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|_, event| {
            // Closing Settings must not end the background app; only Quit passes an exit code.
            if let RunEvent::ExitRequested {
                api, code: None, ..
            } = event
            {
                api.prevent_exit();
            }
        }),
        Err(e) => {
            log::error!("cannot start: {e}");
            std::process::exit(1);
        }
    }
}

fn paths(app: &App) -> tauri::Result<Paths> {
    // Lets development builds run beside an installed copy.
    #[cfg(debug_assertions)]
    if let Some(root) = std::env::var_os("PERCH_DATA_DIR").map(std::path::PathBuf::from) {
        return Ok(Paths {
            data: root.join("data"),
            cache: root.join("cache"),
        });
    }
    Ok(Paths {
        data: app.path().app_data_dir()?,
        cache: app.path().app_cache_dir()?.join("scripts"),
    })
}

fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);

    let handle = app.handle().clone();
    let engine = Arc::new(Engine::open(
        paths(app)?,
        Arc::new(host::AppHost::new(handle.clone())),
    )?);
    let first_run = !engine.settings().onboarded;
    if first_run {
        let mut settings = engine.settings();
        settings.file_folders = [
            BaseDirectory::Desktop,
            BaseDirectory::Document,
            BaseDirectory::Download,
        ]
        .into_iter()
        .filter_map(|folder| app.path().resolve("", folder).ok())
        .collect();
        settings.onboarded = true;
        engine.save_settings(settings)?;
    }
    let (indexer, indexing) = background::start_indexer(&engine)?;
    app.manage(State {
        engine,
        indexer,
        indexing,
        focus: Mutex::new(Focus::current()),
        launcher_open: Arc::new(AtomicBool::new(false)),
        input: Mutex::default(),
        matcher: Arc::default(),
    });
    // Created only now, because its page calls commands that need the state above.
    windows::create_launcher(app)?;
    tray::create(app)?;
    background::start(&handle);
    state::apply_folders(&app.state::<State>());
    let problems = state::apply_settings(&handle);
    if first_run || !problems.is_empty() {
        windows::open_settings(&handle);
    }
    Ok(())
}

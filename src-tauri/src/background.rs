//! Long-lived threads.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use perch_core::{
    Engine, Result, catalog, clipboard as history, db,
    files::{self, IndexCommand},
    input::{DoubleTap, Expansion, KeyInput},
    model::Content,
    now,
};
use perch_platform::{self as platform, InputHook, clipboard};
use tauri::{AppHandle, Manager};

use crate::{
    state::{Indexing, State, lock},
    windows,
};

const REFRESH: Duration = Duration::from_secs(600);

pub fn start_indexer(engine: &Engine) -> Result<(Sender<IndexCommand>, Arc<Indexing>)> {
    // Its own connection, so that a scan does not hold up searches.
    let connection = db::open(&engine.paths().database())?;
    let (sender, commands) = channel();
    let indexing = Arc::new(Indexing {
        running: AtomicBool::new(false),
        stop: AtomicBool::new(false),
    });
    let shared = Arc::clone(&indexing);
    thread::spawn(move || {
        files::run_indexer(connection, &commands, &shared.stop, |running| {
            shared.running.store(running, Ordering::Relaxed);
        });
    });
    Ok((sender, indexing))
}

pub fn start(app: &AppHandle) {
    let engine = Arc::clone(&app.state::<State>().engine);
    let refreshed = Arc::clone(&engine);
    thread::spawn(move || {
        loop {
            refresh(&refreshed);
            thread::sleep(REFRESH);
        }
    });
    platform::watch_clipboard(move |origin| {
        let settings = engine.settings().clipboard;
        if !history::should_read(&settings, &origin) {
            return;
        }
        let Some(capture) = clipboard::capture(settings.text, settings.images, settings.files)
        else {
            return;
        };
        let folder = engine.paths().clips();
        if let Err(e) = history::record(&engine.db(), &folder, &settings, &capture, &origin, now())
        {
            log::error!("cannot store the clipboard: {e}");
        }
    });
}

/// Finds new apps and bookmarks, and deletes expired data.
fn refresh(engine: &Engine) {
    let mut entries: Vec<catalog::Entry> = platform::apps()
        .into_iter()
        .map(|app| catalog::Entry {
            name: app.name,
            kind: catalog::Kind::App,
            target: app.target,
            alternates: Vec::new(),
        })
        .collect();
    // An empty list means that listing failed; keep what we had.
    if !entries.is_empty() {
        entries.extend(
            platform::settings_pages()
                .iter()
                .map(|(name, address, words)| catalog::Entry {
                    name: (*name).to_owned(),
                    kind: catalog::Kind::Setting,
                    target: (*address).to_owned(),
                    alternates: words.iter().map(ToString::to_string).collect(),
                }),
        );
        if let Err(e) = catalog::replace(&mut engine.db(), &entries) {
            log::error!("cannot update the app list: {e}");
        }
    }
    engine.load_bookmarks(&platform::browser_folders());
    if let Err(e) = engine.prune() {
        log::error!("cannot delete expired data: {e}");
    }
}

/// Starts the input hook and the thread that interprets its events.
pub fn start_input(app: &AppHandle) -> Result<InputHook> {
    let (sender, keys) = channel::<(KeyInput, Duration)>();
    let started = Instant::now();
    // The hook only queues events, so typing is never held up.
    let hook = InputHook::start(move |key| {
        let _ = sender.send((key, started.elapsed()));
    })?;
    let app = app.clone();
    // Ends when the hook is dropped, because that closes the channel.
    thread::spawn(move || {
        let state = app.state::<State>();
        let mut double_tap = DoubleTap::default();
        for (key, at) in keys {
            if double_tap.feed(state.engine.settings().double_tap, key, at) {
                windows::toggle_launcher(&app);
            }
            // Snippet keywords typed into the launcher are searches.
            let key = if windows::is_launcher_open(&app) {
                KeyInput::Interrupt
            } else {
                key
            };
            let expansion = lock(&state.matcher).feed(key);
            if let Some(expansion) = expansion
                && let Err(e) = expand(&state.engine, &expansion)
            {
                log::error!("cannot expand a snippet: {e}");
            }
        }
    });
    Ok(hook)
}

fn expand(engine: &Engine, expansion: &Expansion) -> Result<()> {
    let text = engine.snippet_text(expansion.snippet)?;
    let before = engine
        .settings()
        .restore_clipboard
        .then(clipboard::snapshot);
    clipboard::set(&Content::Text(text), true)?;
    platform::replace_typed(expansion.typed);
    if let Some(before) = before {
        // The other program reads the clipboard some time after the key press.
        thread::sleep(Duration::from_millis(400));
        clipboard::restore(&before)?;
    }
    Ok(())
}

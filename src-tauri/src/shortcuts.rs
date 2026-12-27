use std::sync::Arc;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::{state::State, windows};

pub fn parse(shortcut: &str) -> Result<Shortcut, String> {
    shortcut
        .parse()
        .map_err(|_| format!("“{shortcut}” is not a shortcut Perch understands."))
}

/// Registers the main hotkey and those of workflows. Returns the ones that failed.
pub fn register(app: &AppHandle) -> Vec<String> {
    let shortcuts = app.global_shortcut();
    if let Err(e) = shortcuts.unregister_all() {
        log::warn!("cannot release shortcuts: {e}");
    }
    let engine = &app.state::<State>().engine;
    let mut problems = Vec::new();
    let mut add = |text: &str, action: Box<dyn Fn(&AppHandle) + Send + Sync>| {
        let result = parse(text).and_then(|shortcut| {
            shortcuts
                .on_shortcut(shortcut, move |app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        action(app);
                    }
                })
                .map_err(|e| {
                    log::warn!("shortcut {text}: {e}");
                    format!("{text} is already used by Windows or another program. Choose another shortcut.")
                })
        });
        problems.extend(result.err());
    };
    let main = engine.settings().hotkey;
    if !main.is_empty() {
        add(&main, Box::new(windows::toggle_launcher));
    }
    for (shortcut, workflow, flow) in engine.hotkey_flows() {
        let engine = Arc::clone(engine);
        add(
            &shortcut,
            Box::new(move |_| {
                engine.start_flow(workflow.clone(), flow.clone(), String::new(), Vec::new());
            }),
        );
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::parse;

    /// The names that the shortcut field in Settings can produce.
    #[test]
    fn understands_every_recorded_shortcut() {
        for key in [
            "A", "Z", "0", "9", "F1", "F12", "Space", "Enter", "Tab", "Home", "End", "PageUp",
            "PageDown", "Insert", "Delete", "Up", "Down", "Left", "Right",
        ] {
            for modifiers in ["Ctrl", "Alt", "Shift", "Super", "Ctrl+Alt+Shift+Super"] {
                let shortcut = format!("{modifiers}+{key}");
                assert!(parse(&shortcut).is_ok(), "{shortcut}");
            }
        }
        assert!(parse("Ctrl+Nothing").is_err());
    }
}

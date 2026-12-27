# Perch architecture

## Stack

| Option | Result |
| --- | --- |
| Rust + Tauri 2 + React/TypeScript | **Chosen.** Tray, shortcuts, dialogs, notifications and an installer are ready-made. Windows 11 ships WebView2. |
| Rust with a native toolkit (Slint, egui, Win32) | Would use less memory. Settings, the workflow editor, text input methods and accessibility would take much more work. |

Memory cost is limited by keeping one hidden launcher web view and creating Settings only on demand.
SQLite is compiled in. There is no async runtime in our own code: the work is short blocking calls
and a few long-lived threads.

## Layout

```
crates/perch-core      Rules and storage. No UI or OS calls. Fully unit-tested.
crates/perch-platform  Windows API calls, and all the unsafe code. Small macOS fallback for development.
src-tauri              Wires the two together: commands, windows, tray, hotkeys, background threads.
ui                     React views: launcher and settings.
```

Dependencies point inwards: `src-tauri` → `perch-platform`, `perch-core`. Core reaches the outside
world only through the `Host` trait (open, copy, paste, notify), which tests replace.

## Search

`Engine::search` runs providers in order and collects items. A provider returns `Pass`, `Add(items)`
or `Claim(items)`; `Claim` stops the chain.

1. Built-in modes: file search, `clip`, `snip`
2. User workflows
3. Web search keywords
4. Apps and settings pages, bookmarks, opened URLs
5. Web searches again as a fallback when nothing matched

Script filters never run inside `search`. It returns a `Deferred` with a suggested delay, and the UI
asks for it if the query has not changed. A newer request cancels the older script.

The UI receives display data only. It sends back an item ID, and Rust looks up the action from the
last results. The web view therefore cannot ask Rust to run an arbitrary path or command.

## Database

One SQLite file, `%APPDATA%\app.perch.launcher\perch.db`, in WAL mode with versioned migrations.

| Table | Key | Contents |
| --- | --- | --- |
| `apps` | `id` | Name, normalised name, initials, alternate names, launch target, last used |
| `files` | `path` | Normalised name, folder flag, modified, last used, scan generation |
| `usage` | row | Item, keyword, time; deleted after 31 days |
| `latch` | `keyword` | Item forced to the top, strength |
| `clips` | `id` | Kind, text or image file, hash, source app, time |
| `snippets` | `id` | Name, keyword, content |
| `query_history` | `query` | Time |
| `url_history` | `url` | Time |

Settings are a JSON file. Workflows are folders containing `workflow.json`, so they can be edited,
backed up and shared. Clipboard images are PNG files beside the database.

## Threads

| Thread | Job |
| --- | --- |
| Tauri main | Windows, tray, shortcuts |
| Command pool | Search, storage and script runs |
| Indexer | Scans chosen folders on its own database connection, then applies file-change events |
| Clipboard | Waits for Windows clipboard messages |
| Input hook | Installed only when needed; forwards events to a worker so typing is never delayed |

## Errors

Core uses a typed `Error`. Problems the user can fix (duplicate keyword, bad shortcut, script failure)
carry a message that is shown. A damaged settings file is set aside and defaults are used. One broken
provider or workflow is logged and skipped, and does not stop the others.

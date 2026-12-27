# Perch requirements

Perch (working name) is a keyboard launcher for Windows 10 and 11. Its behaviour is derived from
`Alfred 6.0.6 architecture and code analysis.md`. That document analyses a macOS product; it is not
a specification. Perch is an independent implementation: it reuses no code, assets, branding,
file formats or licence logic from that product.

**Users:** people who work mostly from the keyboard and want to open apps, find files, reuse
clipboard contents, expand text and automate small tasks.

## Main flows

1. Press the hotkey, type, press Enter. The item opens and Perch learns the choice.
2. Start the query with a space or `'` to search files.
3. Press Tab on a result to pick another action (reveal, copy path, run as administrator).
4. Type `clip` or `snip` to browse history or snippets, and paste into the previous app.
5. Type a workflow keyword to run its steps, or see live results from its script.
6. Type a snippet keyword in any app and have it replaced (opt-in).

## Requirements and status

| ID | From the document | Windows behaviour | Status |
| --- | --- | --- | --- |
| R1 | Background app, main hotkey (Option-Space), menu bar icon | Tray icon, `Alt+Space` by default, configurable | Built |
| R2 | Query offered to high-priority built-ins, user workflows, then others; any can claim it | Same provider chain | Built |
| R3 | App and preference search: name, word starts, initials, alternate names; by last use; limit 20 | Start-menu apps (including Store apps) and Windows Settings pages | Built |
| R4 | File search through Spotlight, by last use then modified date | Perch's own index of chosen folders, same order | Built, see D1 |
| R5 | Script delay adapts to typing speed, at most 0.8 s | Same | Built |
| R6 | Ranking: uses for this keyword, uses in 7 days, original position; latching; 31-day expiry | Same | Built |
| R7 | Clipboard history off by default; 24 h / 7 / 28 / 84 days; concealed data and password apps skipped | Same, using the Windows exclusion formats | Built |
| R8 | Snippet expansion, off by default, memory-only buffer, clipboard restored | Low-level keyboard and mouse hooks | Built |
| R9 | Key-combination hotkeys and modifier double-tap | Global shortcuts and optional double-tap | Built |
| R10 | Workflows: triggers, inputs, actions, utilities, outputs; child-process scripts | Triggers with an ordered list of steps | Built, see D2 |
| R11 | Preferences window, themes, query history, bookmarks, opened URLs, custom web searches | Same; Chrome and Edge bookmarks | Built |
| R12 | Signed updates | Needs a release server and a signing key | Not built, see D4 |
| R13 | Phone remote | Needs a phone app | Not built, see D3 |

Platform needs also covered: file picker, notifications, start at sign-in, per-user data folder,
single instance.

## Decisions where the document does not fit

- **D1, file search.** Spotlight does not exist on Windows. Windows Search is reachable only through
  OLE DB, can be switched off, and could not be tested here. A small index of its own is predictable
  and testable. Cost: only the chosen folders are searched, by name, not by content.
- **D2, workflows.** The document counts 67 block types but does not list them. Perch covers the
  groups it names with 4 triggers and 11 steps. External UI windows and Apple automation are omitted.
- **D3, remote.** Without a phone client it would be an unused open port. The document also notes
  that no message integrity check was seen, so that protocol should not be copied.
- **D4, updates.** Use Tauri's signed updater once a release URL and key exist.
- **D5, script PATH.** The document describes a fixed `PATH`. Windows apps already receive the user's
  `PATH`, and interpreters are commonly found only there, so it is inherited.
- **D6, contacts, theme sharing, workflow gallery, licensing.** Out of scope.

## Risks

- `Alt+Space` opens the window menu in Windows and is used by other launchers. If registration
  fails, Perch says so and opens Settings.
- Keyboard hooks can be flagged by antivirus tools, particularly in unsigned builds. The hook is
  installed only while a feature that needs it is on.
- Windows blocks simulated input into elevated windows. Paste and expansion do not work there.
- Clipboard history is not encrypted; anything running as the user can read it.
- Workflow scripts have the user's full permissions. Imported workflows arrive disabled.

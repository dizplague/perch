# Perch

A keyboard launcher for Windows 10 and 11 (64-bit): apps, files, clipboard history, snippets and
workflows. Built with Rust, Tauri 2 and React.

- [Requirements and what is not built](docs/REQUIREMENTS.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Checks still to do on Windows](docs/WINDOWS_CHECKLIST.md)

## Use

| Keys | Result |
| --- | --- |
| `Alt+Space` | Open or close Perch |
| Space or `'` first | Search files |
| `clip `, `snip ` | Clipboard history, snippets |
| `Tab` | Other actions for the selected item |
| `Ctrl+1` to `Ctrl+9` | Open that result |
| `Up` in an empty field | Earlier searches |

Clipboard history, snippet expansion and double-tap are off until you turn them on in Settings.

## Build on Windows

Needs Node.js 24, Rust, and the Visual Studio C++ build tools. The installer is written to
`target\release\bundle\nsis`.

```
npm install
npm run tauri build
```

`npm run tauri dev` starts a development copy. The GitHub workflow in `.github/workflows` tests and
builds the installer on a Windows machine.

## Test

```
cargo test --workspace
```

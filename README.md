# Perch

**A keyboard-first launcher for Windows, built with Rust and Tauri.**

Perch is a lightweight desktop launcher designed to make navigating Windows faster, simpler, and more efficient.

## Features

- Keyboard-first experience
- Native Windows application
- Rust-powered backend
- Modern interface built with Tauri
- Lightweight architecture

## Download

Download the latest Windows installer from the [Releases page](https://github.com/dizplague/perch/releases/latest).

### Installation

1. Download the `.exe` installer.
2. Run the installer.
3. Follow the installation instructions.
4. Launch Perch from the Start menu.

## Built With

- **Rust** — Backend and application logic
- **Tauri** — Desktop application framework
- **TypeScript** — User interface
- **Vite** — Frontend development and build tooling

## Getting Started

### Prerequisites

- Rust
- Node.js and npm
- Microsoft Visual Studio C++ Build Tools
- Microsoft Edge WebView2

### Clone the repository

```bash
git clone https://github.com/dizplague/perch.git
cd perch
```

### Install dependencies

```bash
npm install
```

### Run in development mode

```bash
npm run tauri dev
```

### Build the Windows application

```bash
npm run tauri build
```

## Project Structure

```text
perch/
├── .github/workflows/  # GitHub Actions workflows
├── crates/             # Rust crates
├── docs/               # Project documentation
├── src-tauri/          # Tauri application
├── ui/                 # Frontend interface
├── Cargo.toml          # Rust configuration
├── package.json        # Node.js configuration
└── README.md
```

## Contributing

Contributions, suggestions, and feedback are welcome.

1. Fork the repository.
2. Create a feature branch.
3. Commit your changes.
4. Push your branch.
5. Open a pull request.

## Bug Reports

Found a bug or have a feature request?

Open an issue on the [GitHub Issues page](https://github.com/dizplague/perch/issues).

## Roadmap

- [ ] First public release
- [ ] Improve launcher experience
- [ ] Expand customization options
- [ ] Improve performance
- [ ] Improve documentation

## License

License information will be added in a future release.

---

**Perch** — Stay focused. Launch faster.

<div align="center">
  <img src="client/src-tauri/icons/128x128@2x.png" alt="Underscore" width="96">
  <h1>Underscore</h1>
  <p>A desktop reader for research papers.</p>
  <p><a href="https://github.com/jwchae45/Underscore/releases/latest"><img src="https://img.shields.io/github/v/release/jwchae45/Underscore?label=latest" alt="Latest release"></a></p>
  <img src="client/src/assets/setup/light.webp" alt="A paper open in Underscore" width="800">
</div>

## Features

- Preview citations and figures without leaving the page
- Highlights, notes, text boxes and captures, exported to PDF
- Two papers side by side
- Search across your whole library
- English to Korean translation, on your computer
- MCP server for AI apps

## Installation

Download the file for your system from the [latest release](https://github.com/jwchae45/Underscore/releases/latest).

- Windows: run the `.exe`. Windows may warn before it runs. Choose "More info", then "Run anyway".
- macOS 14+ on Apple Silicon: not every version has a file for it, the newest that does is [beta.14](https://github.com/jwchae45/Underscore/releases/tag/v1.0.0-beta.14). Open the `.dmg` and drag Underscore to Applications. macOS blocks the first start. Choose "Open Anyway" in System Settings, Privacy & Security.
- Ubuntu 22.04+ and Debian 12+: `sudo apt install ./Underscore_*_amd64.deb`

## Build from Source

Requires [Rust](https://rustup.rs) 1.92+, [Node.js](https://nodejs.org) 22.12+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). On Windows, run in Git Bash:

```bash
git clone https://github.com/jwchae45/Underscore.git
cd Underscore
scripts/fetch-pdfium.sh win-x64   # or linux-x64, mac-arm64
scripts/fetch-ocr.sh win-x64      # or linux-x64, mac-arm64
cd client
npm ci
npx tauri build                   # on Linux: npx tauri build --config src-tauri/tauri.deb.json
```

The installer is created in `target/release/bundle/`.

## License

[AGPL-3.0](LICENSE). Bundled fonts, data and components keep their own licenses, found next to them.

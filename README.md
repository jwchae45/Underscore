<div align="center">
  <img src="client/src-tauri/icons/128x128@2x.png" alt="Underscore" width="96">
  <h1>Underscore</h1>
  <p>A desktop reader for research papers.</p>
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

Download the installer for Windows from [Releases](https://github.com/jwchae45/Underscore/releases).
Windows may warn before it runs. Choose "More info", then "Run anyway".

## Build from Source

Requires [Rust](https://rustup.rs) 1.92+, [Node.js](https://nodejs.org) 22.12+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). Run in Git Bash:

```bash
git clone https://github.com/jwchae45/Underscore.git
cd Underscore
scripts/fetch-pdfium.sh win-x64
scripts/fetch-ocr.sh win-x64
cd client
npm ci
npx tauri build
```

The installer is created in `target/release/bundle/nsis/`.

## License

[AGPL-3.0](LICENSE). Bundled fonts, data and components keep their own licenses, found next to them.

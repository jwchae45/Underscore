<div align="center">
  <img src="client/src-tauri/icons/128x128@2x.png" alt="Underscore" width="96">
  <h1>Underscore</h1>
  <p>A desktop reader for research papers.</p>
  <p><a href="https://github.com/jwchae45/Underscore/releases/latest"><img src="https://img.shields.io/github/v/release/jwchae45/Underscore?label=latest" alt="Latest release"></a></p>
  <p>
    <a href="https://tauri.app"><img src="https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fjwchae45%2FUnderscore%2Fmain%2Fclient%2Fsrc-tauri%2FCargo.toml&amp;query=%24.dependencies.tauri.version&amp;label=Tauri&amp;logo=tauri&amp;logoColor=white&amp;color=24C8D8" alt="Tauri"></a>
    <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fjwchae45%2FUnderscore%2Fmain%2Fcore%2FCargo.toml&amp;query=%24.package.rust-version&amp;label=Rust&amp;logo=rust&amp;logoColor=white&amp;color=B7410E" alt="Rust"></a>
    <a href="https://react.dev"><img src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2Fjwchae45%2FUnderscore%2Fmain%2Fclient%2Fpackage-lock.json&amp;query=%24.packages%5B%27node_modules%2Freact%27%5D.version&amp;label=React&amp;logo=react&amp;logoColor=white&amp;color=087EA4" alt="React"></a>
    <a href="https://www.typescriptlang.org"><img src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2Fjwchae45%2FUnderscore%2Fmain%2Fclient%2Fpackage-lock.json&amp;query=%24.packages%5B%27node_modules%2Ftypescript%27%5D.version&amp;label=TypeScript&amp;logo=typescript&amp;logoColor=white&amp;color=3178C6" alt="TypeScript"></a>
    <a href="https://pdfium.googlesource.com/pdfium/"><img src="https://img.shields.io/badge/PDFium-4285F4" alt="PDFium"></a>
    <a href="https://onnxruntime.ai"><img src="https://img.shields.io/badge/ONNX_Runtime-005CED?logo=onnx&amp;logoColor=white" alt="ONNX Runtime"></a>
    <a href="https://sqlite.org"><img src="https://img.shields.io/badge/SQLite-003B57?logo=sqlite&amp;logoColor=white" alt="SQLite"></a>
  </p>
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
- macOS 14+ on Apple Silicon: open the `.dmg` and drag Underscore to Applications. macOS blocks the first start. Choose "Open Anyway" in System Settings, Privacy & Security.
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

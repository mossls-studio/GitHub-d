# GitHub-d

English | [简体中文](README.zh-CN.md)

A fast, lightweight, cross-platform GitHub desktop client built with **Rust** (`eframe`/`egui` + GraphQL v4 + REST v3 + SQLite), designed with GitHub Primer tokens.

## Features

- **6-Language UI (UN 5 LTR Languages + Japanese)**: Built-in interface localization for **Simplified Chinese (`zh-CN`)**, **English (`en`)**, **Français (`fr`)**, **Español (`es`)**, **Русский (`ru`)**, and **日本語 (`ja`)**, with automatic OS locale detection and instant switching in `Settings -> Appearance`.
- **Global Content Translation**: On-demand translation for repository descriptions, Issues, PRs, Releases, READMEs, and Organization profiles (Google / Microsoft Edge / Azure Translator) with bilingual display and local SQLite caching.
- **Fast Startup & Local SQLite Cache**: Direct credential lookup (Windows Credential Manager, `git credential fill`, or `gh auth token`), WAL-mode SQLite cache, and ETag `304` conditional requests.
- **Native Repository Browser & PR Diff**: Code tree, syntax-highlighted source preview, Markdown + HTML/SVG badge rendering, virtualized unified PR diff, branch switcher, and Release viewer.
- **Built-in Multi-Threaded Downloader**: Automatic platform grouping (`Windows`, `macOS`, `Linux`, `Android`, `iOS`, `Other`), multi-threaded HTTP Range downloader (1–16 threads), directory presets, and optional `aria2` JSON-RPC forwarding.
- **Profile & Organization Home**: All-in-one GitHub Profile (contribution heatmap, pinned/top repos, stars, gists, orgs) and native Organization homepages (`Overview`, `Repositories`, `People`) plus Organization settings management.
- **Dockable Workspaces**: Drag-and-drop split panels (`Repositories`, `List`, `Detail`, `Notifications`, `Global Search`, `Profile`) with built-in and custom layouts.

## Installation

Download the latest installer or portable archive from [GitHub Releases](https://github.com/mossls-studio/GitHub-d/releases):

- **Windows (`x86_64`)**: `github-d-v*-windows-x86_64-setup.exe` (GitHub Primer-style native graphical installer) or `github-d-v*-windows-x86_64-portable.zip` (portable)
- **macOS (`Apple Silicon` & `Intel`)**: `github-d-v*-macos-{aarch64,x86_64}.dmg` (installer) or `github-d-v*-macos-{aarch64,x86_64}-portable.zip` (portable `.app`)
- **Linux (`x86_64`)**: `github-d-v*-linux-x86_64.deb` (Debian/Ubuntu) or `github-d-v*-linux-x86_64-portable.tar.gz` (portable)

### Authentication

GitHub-d reads your existing local GitHub credentials automatically (no token is ever written to disk by the app):

1. **Windows**: Git Credential Manager (`git credential fill`) or `gh auth login`.
2. **macOS / Linux**: `git credential fill` (e.g., macOS Keychain / `libsecret`) or GitHub CLI (`gh auth login`).

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+K` | Focus the `owner/repo` quick-jump bar |
| `F5` / `Ctrl+R` | Refresh current repository and notifications |
| `j` / `k` or `↓` / `↑` | Navigate items in the list |
| `o` | Open current item in web browser |
| `c` | Copy current item URL |
| `Ctrl+Enter` | Submit comment |
| `Esc` | Close active modal or detail view |

## Building from Source

### Prerequisites

- Rust stable toolchain (`rustup`)
- **Linux only**:
  ```bash
  sudo apt-get install -y \
    libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libxkbcommon-dev libssl-dev pkg-config libgl1-mesa-dev
  ```

### Build & Run

```bash
cargo test
cargo build --release
cargo run --release
```

Verify data layer connectivity without opening a window:

```bash
cargo run -- --selftest
```

## Automated Releases (GitHub Actions)

Pushing a version tag (e.g. `git tag v2.0.0 && git push origin v2.0.0`) automatically triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) to build and publish installers for Windows, macOS (`aarch64` & `x86_64`), and Linux (`.deb` & `.tar.gz`) along with `SHA256SUMS.txt`.

## License

[MIT](LICENSE)

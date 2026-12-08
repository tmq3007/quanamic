<div align="center">

# Quanamic

**Native Liquid Glass Dynamic Island & Productivity Hub for Windows 10 / 11**

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?style=flat-square&logo=windows)](https://github.com/tmq3007/quandamic)
[![Binary Size](https://img.shields.io/badge/Binary-~1.06%20MB-34d399?style=flat-square)](#performance-budget)
[![Idle CPU](https://img.shields.io/badge/Idle%20CPU-0.0%25-38bdf8?style=flat-square)](#performance-budget)
[![RAM](https://img.shields.io/badge/RAM-~11--13%20MB-a78bfa?style=flat-square)](#performance-budget)
[![License](https://img.shields.io/badge/License-GPL--3.0-blue?style=flat-square)](LICENSE)

*Zero Electron. Zero WebView2. Zero background bloat — built from the ground up with Direct3D 11, Direct2D 1.1, DirectWrite, and Windows.UI.Composition.*

</div>

---

## Visual Showcase

<div align="center">
  <img src="assets/quanamic-hero.svg" alt="Quanamic — Liquid Glass Idle Pill, Expanded 4-Tab Utility Drawer, Device Banner & Studio" width="100%" />
</div>

---

## Core Features

### 1. Liquid Glass Dynamic Island
- **Taskbar-Friendly Idle Pill (`38 DIP`):** Live Clock, Open-Meteo Weather (`°C`), Battery percentage & charging state, color-coded RAM telemetry, Privacy Dots (Camera/Mic), and single-row Live Synced Lyrics with zero-overlap transitions (`Fade`, `Slide`, `Wipe`, `None`).
- **Smart Media Control (SMTC):** Works with Spotify, YouTube, SoundCloud, VLC, and browsers — while automatically ignoring casual Facebook/Messenger Stories & Reels tabs so browsing never hijacks your music pill.
- **AirPods-Style Device & Power Banners:** Event-driven popups when plugging/unplugging power or connecting/switching Bluetooth headphones, speakers, or USB audio devices.
- **Fullscreen Auto-Hide & Ghost Mode:** Automatically hides during fullscreen games/videos and optionally excludes itself from screen capture (`WDA_EXCLUDEFROMCAPTURE`).

### 2. Inline Productivity Drawer (`Apps | Shelf | Clip | Notes`)
- **Quick Launch (`Apps`):** Launch pinned desktop apps or web links in 1 click, with a built-in Start Menu `.lnk` Installed Apps Picker.
- **File Drop Shelf (`Shelf`):** Drag & drop files directly onto the Island (or `Ctrl+C` files in Explorer) to pin them temporarily; click **Copy File** (`CF_HDROP`) to paste the actual file into Zalo, Messenger, Discord, Chrome, or Explorer.
- **Clipboard History (`Clip`):** Pure Win32 `AddClipboardFormatListener` (0% idle CPU) keeps the last 8 copied text/link snippets in RAM only (never written to disk) for 1-click re-copy.
- **Quick Notes (`Notes`):** Jot down and pin up to 6 short reminders directly inside the Island.

### 3. Quanamic Studio (`536 × 412 DIP`)
- **On-Demand Font Search & Downloader:** Search, filter (*All / Vietnamese / Local / Cloud*), download official SIL OFL fonts (`Inter`, `Plus Jakarta Sans`, `Be Vietnam Pro`, `Manrope`, `Lexend`, `Outfit`, `Nunito`, `Space Grotesk`, `JetBrains Mono`) directly to `%APPDATA%\Quanamic\fonts\` via DirectWrite `IDWriteFactory5`, and delete cached fonts anytime — keeping the `.exe` at `~1.06 MB`.
- **PC Boost & System Cleaner:**
  - **One-Click PC Boost:** Safely trims system working-set RAM across accessible user processes.
  - **Process Manager:** Inspect top RAM consumers, trim per-process RAM, or **End Task** with 2-click inline confirmation and strict OS/self-protection denylist.
  - **Startup Manager:** Toggle `HKCU\...\Run` startup apps safely.
  - **Safe System Cleaner (11 Providers):** Browser/App Cache, User Temp (`>24h`), Thumbnail Cache, Recycle Bin, DirectX Shader Cache, Crash Dumps, Dev Caches (NuGet/npm/pip), Prefetch, and safe Windows Settings handoff for Windows Update / `Windows.old` — with per-file inspection, per-file exclusion, and symlink/junction safety validation.
- **3 Built-in Languages:** English (`EN`), Vietnamese (`VI`), and Simplified Chinese (`中文`).

---

## Performance Budget

| Metric | Target / Measured |
|---|---|
| **Standalone Binary (`quanamic.exe`)** | `~1.06 MB` (`opt-level = "s"`, LTO, stripped) |
| **Idle CPU Usage** | `0.0%` (demand-driven `MsgWaitForMultipleObjectsEx(INFINITE)`) |
| **Working Set RAM** | `~11–13 MB` (zero per-frame Direct2D allocations, idle DXGI/working-set trim) |
| **Third-Party Dependencies** | Strictly `serde`, `serde_json`, `windows-core`, `windows` |

---

## Project Architecture

```text
src-tauri/src/
├── main.rs               # Win32 window loop, Raw Input hit-testing, WM_APP_* dispatch
├── core/                 # AppConfig, EN/VI/ZH i18n, display Hz & RAM trim, tray icon
├── graphics/             # Direct3D 11 / Direct2D 1.1 / DirectWrite renderer & Composition blur
├── services/             # SMTC media, LRCLIB lyrics, CoreAudio, Open-Meteo weather,
│                         # on-demand fonts, clipboard/file-shelf tools, system stats, notifications
├── cleaner/              # Safety validator, 11-provider scanner, executor, PC Boost, End Task, Startup
└── ui/                   # Pure state-driven Direct2D UI & unified geometric vector icon set
```

---

## Build from Source

### Prerequisites
- Windows 10 (1903+) or Windows 11 (x64)
- [Rust stable toolchain](https://rustup.rs/) with MSVC (`x86_64-pc-windows-msvc`)

### Commands

```powershell
# Run unit, integration & security tests
cargo test --manifest-path src-tauri/Cargo.toml

# Build optimized standalone release executable (~1.06 MB)
cargo build --release --manifest-path src-tauri/Cargo.toml

# Output binary:
# src-tauri\target\release\quanamic.exe
```

---

## Privacy & Security

Quanamic is **local-first** with zero telemetry, zero analytics, and zero accounts. See [PRIVACY.md](PRIVACY.md) for full details on optional network requests (LRCLIB lyrics, Open-Meteo weather, and on-demand Google Fonts downloads).

---

## Author & License

- **Author:** **tmq3007** (`tmq3007@gmail.com`) — [github.com/tmq3007/quandamic](https://github.com/tmq3007/quandamic)
- **License:** [GNU General Public License v3.0](LICENSE)

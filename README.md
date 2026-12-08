<div align="center">

# Quanamic

**Native Liquid Glass Dynamic Island & Productivity Hub for Windows 10 / 11**

<p>
  <a href="README.md"><img src="https://img.shields.io/badge/English-Active-34d399?style=for-the-badge" alt="English" /></a>
  &nbsp;
  <a href="README.vi.md"><img src="https://img.shields.io/badge/Ti%E1%BA%BFng%20Vi%E1%BB%87t-Switch-1e293b?style=for-the-badge" alt="Tiếng Việt" /></a>
</p>

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?style=flat-square&logo=windows)](https://github.com/tmq3007/quanamic)
[![Binary Size](https://img.shields.io/badge/Binary-~996%20KB-34d399?style=flat-square)](#performance-budget)
[![Idle CPU](https://img.shields.io/badge/Idle%20CPU-0.0%25-38bdf8?style=flat-square)](#performance-budget)
[![RAM](https://img.shields.io/badge/RAM-~11--13%20MB-a78bfa?style=flat-square)](#performance-budget)
[![License](https://img.shields.io/badge/License-GPL--3.0-blue?style=flat-square)](LICENSE)

*Zero Electron. Zero WebView2. Zero background bloat — built from the ground up with Direct3D 11, Direct2D 1.1, DirectWrite, and Windows.UI.Composition.*

</div>

---

## Visual Showcase

<div align="center">
  <img src="assets/quanamic-hero.svg" alt="Quanamic — Liquid Glass Idle Pill, Expanded Productivity Drawer, Device Banner & Studio" width="100%" />
</div>

---

## Core Features

### 1. Liquid Glass Dynamic Island

<p align="center">
  <img src="assets/feature-island-hud.svg" alt="Liquid Glass Dynamic Island, Per-App Volume Mixer, Smart Hardware HUD &amp; Caffeine" width="100%" />
</p>

- **Taskbar-Friendly Idle Pill (`38 DIP`):** Live Clock, Pomodoro `MM:SS` countdown, Open-Meteo Weather (`°C`), Battery & Charging state, color-coded RAM telemetry, Caffeine amber dot, Privacy Dots (Camera/Mic), and single-row Live Synced Lyrics with zero-overlap transitions (`Fade`, `Slide`, `Wipe`, `None`).
- **Smart Media Control (SMTC) & Per-App Volume Mixer:** Works with Spotify, YouTube, SoundCloud, VLC, and browsers (automatically ignoring Facebook/Messenger Stories & Reels tabs). Open the Audio Picker to switch output devices and adjust **per-app volume & mute** (`IAudioSessionManager2`) on demand.
- **Smart Hardware HUD & Subtle System Sounds:** Event-driven Liquid Glass banners + optional `.wav` feedback (`sounds/`) for charging/unplugging, low battery (`≤20%`), Bluetooth/USB audio device connections, and Caps Lock status.
- **One-Tap Caffeine Mode:** Keep your screen awake (`SetThreadExecutionState`) with `Off / 30m / 1h / ∞` presets right from the Island.
- **Fullscreen Auto-Hide & Ghost Mode:** Automatically hides during fullscreen games/videos and optionally excludes itself from screen capture (`WDA_EXCLUDEFROMCAPTURE`).

### 2. Unified 4-Tab Productivity Drawer (`Apps | Share | Timer | Notes`)

<p align="center">
  <img src="assets/feature-share-handoff.svg" alt="Unified Share Tab — AirClip QR Handoff, 2-Way Photo/Video/Clipboard Transfer, Color Picker, Pomodoro &amp; Notes" width="100%" />
</p>

- **Quick Launch (`Apps`):** Launch pinned desktop apps or web links in 1 click, with a built-in Start Menu `.lnk` Installed Apps Picker.
- **Unified File Shelf, Clipboard & AirClip Handoff (`Share`):**
  - **File Drop Shelf + True OLE Drag-Out:** Drag & drop files onto the Island (or `Ctrl+C` in Explorer) to pin them; drag directly **out** (`DoDragDrop` + `CF_HDROP`) into Zalo, Discord, browsers, or folders.
  - **On-Demand AirClip & Handoff (QR Code — iPhone, iPad & Android):** Click **Share** to generate a scannable **29×29 QR Code** with auto-filled 4-digit PIN over local Wi-Fi (no Apple ID, no cloud, zero external crates). Transfer **Clipboard text, Web Handoff URLs, and Photos/Videos/Files (up to 250 MB streamed directly to disk)** both ways between Windows and your phone — with live image thumbnails and 1-tap Apple Shortcuts Back-Tap support.
  - **RAM-Only Clipboard History & Instant 9×9 Pixel Color Picker:** Pure Win32 `WM_CLIPBOARDUPDATE` history with 1-click copy, plus a Direct2D magnified pixel loupe that copies `#HEX` / `rgb(...)` straight to your clipboard.
- **Minimalist Pomodoro Timer (`Timer`):** `15m / 25m / 45m` presets with live `MM:SS` countdown on both Idle Pill and Expanded Island, plus quick Caffeine duration pills.
- **Quick Sticky Notes (`Notes`):** Jot down and pin up to 6 short reminders with instant live **IMM32 Vietnamese/CJK IME** composition (no legacy white Windows popup).

### 3. Quanamic Studio (`536 × 412 DIP`)

<p align="center">
  <img src="assets/feature-studio-glass.svg" alt="Quanamic Studio — 6 Liquid Glass Customizations, On-Demand Font Manager &amp; Safe PC Cleaner" width="100%" />
</p>

- **Full Liquid Glass Customization:** Tune **Backdrop Blur (`0–36 px`)**, **Prismatic Rainbow Rim (`0–100%`)**, **Interactive Cursor Liquid Sheen**, **Adaptive Album / Manual Glass Tint (`Clear | Album | Ice | Violet | Warm`)**, **Glass Mode (`Dark | Light | Auto Windows Theme`)**, **Border Weight (`0.5–2.2 px`)**, and **Corner Softness (`50–135%`)**.
- **On-Demand Font Search & Downloader:** Search, filter (*All / Vietnamese / Local / Cloud*), download official SIL OFL fonts directly to `%APPDATA%\Quanamic\fonts\` via DirectWrite `IDWriteFactory5`, and delete cached fonts anytime.
- **PC Boost, Process Manager & System Cleaner:**
  - **One-Click PC Boost:** Safely trims working-set RAM across accessible user processes.
  - **Process & Startup Manager:** Inspect top RAM consumers, trim per-process RAM, **End Task** with 2-click inline confirmation + OS/self-protection denylist, and toggle `HKCU\...\Run` startup items.
  - **Safe System Cleaner (11 Providers):** Browser/App Cache, User Temp (`>24h`), Thumbnail Cache, Recycle Bin, DirectX Shader Cache, Crash Dumps, Dev Caches, Prefetch, and safe Windows Settings handoff — with per-file inspection, per-file exclusion, and NTFS symlink/junction validation.
- **3 Built-in Languages:** English (`EN`), Vietnamese (`VI`), and Simplified Chinese (`中文`).

---

## Performance Budget

| Metric | Target / Measured |
|---|---|
| **Standalone Binary (`quanamic.exe`)** | `~996 KB` (`opt-level = "z"`, fat LTO, stripped) |
| **Idle CPU Usage** | `0.0%` (demand-driven `MsgWaitForMultipleObjectsEx(INFINITE)`) |
| **Working Set RAM** | `~11–13 MB` (zero per-frame Direct2D allocations, idle DXGI/working-set trim) |
| **Third-Party Dependencies** | Strictly `serde`, `serde_json`, `windows-core`, `windows` |

---

## Project Architecture

```text
src-tauri/src/
├── main.rs               # Win32 window loop, Raw Input hit-testing, IMM32 IME, WM_APP_* dispatch
├── core/                 # AppConfig, EN/VI/ZH i18n, display Hz & RAM trim, tray icon
├── graphics/             # Direct3D 11 / Direct2D 1.1 / DirectWrite renderer & Composition blur
├── services/             # SMTC media, LRCLIB lyrics, CoreAudio + App Mixer, Open-Meteo weather,
│                         # AirClip LAN Handoff + QR encoder, fonts, clipboard/shelf/OLE drag-out, sounds
├── cleaner/              # Safety validator, 11-provider scanner, executor, PC Boost, End Task, Startup
└── ui/                   # Pure state-driven Direct2D UI, tooltips & unified geometric vector icon set
```

---

## Build from Source

### Prerequisites
- Windows 10 (1903+) or Windows 11 (x64)
- [Rust stable toolchain](https://rustup.rs/) with MSVC (`x86_64-pc-windows-msvc`)

### Commands

```powershell
# Run unit, integration & security tests (27 tests)
cargo test --manifest-path src-tauri/Cargo.toml

# Build optimized standalone release executable (~982 KB)
cargo build --release --manifest-path src-tauri/Cargo.toml

# Output binary:
# src-tauri\target\release\quanamic.exe
```

---

## Privacy & Security

Quanamic is **local-first** with zero telemetry, zero analytics, and zero accounts. AirClip runs strictly inside your local Wi-Fi network only when explicitly enabled, protected by a per-session 4-digit PIN. See [PRIVACY.md](PRIVACY.md) for full details.

---

## Author & License

- **Author:** **tmq3007** (`tmq3007@gmail.com`) — [github.com/tmq3007/quanamic](https://github.com/tmq3007/quanamic)
- **License:** [GNU General Public License v3.0](LICENSE)

<div align="center">

# Quanamic

**Native Multi-Style Dynamic Island & Power Productivity Hub for Windows 10 / 11**

<p>
  <a href="README.md"><img src="https://img.shields.io/badge/English-Active-34d399?style=for-the-badge" alt="English" /></a>
  &nbsp;
  <a href="README.vi.md"><img src="https://img.shields.io/badge/Ti%E1%BA%BFng%20Vi%E1%BB%87t-Switch-1e293b?style=for-the-badge" alt="Tiếng Việt" /></a>
</p>

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?style=flat-square&logo=windows)](https://github.com/tmq3007/quanamic)
[![UI Styles](https://img.shields.io/badge/UI%20Styles-4%20Architectures-ec4899?style=flat-square)](#1-4-switchable-ui-styles--native-dock-app-pinning)
[![Binary Size](https://img.shields.io/badge/Binary-~1.15%20MB-34d399?style=flat-square)](#performance-budget)
[![Idle CPU](https://img.shields.io/badge/Idle%20CPU-0.0%25-38bdf8?style=flat-square)](#performance-budget)
[![RAM](https://img.shields.io/badge/RAM-~11--14%20MB-a78bfa?style=flat-square)](#performance-budget)
[![License](https://img.shields.io/badge/License-GPL--3.0-blue?style=flat-square)](LICENSE)

*Zero Electron. Zero WebView2. Zero background bloat — built 100% in native Rust with Direct3D 11, Direct2D 1.1, DirectWrite, and Windows.UI.Composition.*

</div>

---

## Visual Showcase

<div align="center">
  <img src="assets/quanamic-hero.svg" alt="Quanamic — Liquid Glass Idle Pill, Expanded Productivity Drawer, Device Banner &amp; Studio" width="100%" />
</div>

---

## Core Features

### 1. 4 Switchable UI Styles & Native Dock App Pinning

<p align="center">
  <img src="assets/feature-styles-power.svg" alt="4 Native UI Styles (Pearl Bento, TE Industrial, Velvet Rail, Dynamic), Alt+Space Command Bar, Lunar Calendar &amp; Screen OCR/QR" width="100%" />
</p>

- **4 Distinct Native UI Architectures** *(switchable live in `Studio → Glass`)*:
  - **Pearl Bento:** Spatial frosted ceramic glass, dual-column Bento deck, high-contrast micro-capsule time badges, and auto-scaling `3–4` column tool tiles.
  - **TE Industrial:** Matte warm-aluminum chassis, recessed `OLED // 48KHZ` monitor, 24-segment LED progress bar, tactile mechanical keycaps, and physical fader slider.
  - **Velvet Rail:** Deep rose-obsidian backdrop with an **auto-expanding 1- or 2-column Vertical Floating Dock Rail** on the left — zero hidden or clipped icons even without opening the Apps drawer.
  - **Dynamic:** Prismatic Liquid Glass with **exclusive custom accent color presets**, album-adaptive tinting, rainbow rim refraction, and interactive cursor sheen.
- **Pin Installed Apps Directly to the Quick Dock / Bar:** Pin any desktop `.lnk` / `.exe` app or web link straight onto the Quick Bar / Left Dock Rail (`+ Pin` / `On Bar`) with **real native Windows application icons (`SHGetFileInfoW` + WIC GPU cache)** for 1-click launch.
- **Customizable Global Quick Command & Math Calculator (`Alt + Space` / `Alt + Q` / Custom):** Press your shortcut from anywhere (or bind any custom key combo in `Studio → Island`) to evaluate instant math & percentages (`24500 * 18 + 15%`, `25k * 4`), trigger shortcuts (`t 25` Pomodoro, `b 75` brightness, `n <note>`, `qr <text>`, `dns` flush), or fuzzy-launch any installed Windows app with `↑↓` arrow navigation.

### 2. Dynamic Island, Hardware Brightness & Smart Notifications

<p align="center">
  <img src="assets/feature-island-hud.svg" alt="Dynamic Island, Hardware Monitor Brightness, Brand-Aware Notification Icons, Per-App Volume Mixer &amp; Smart Hardware HUD" width="100%" />
</p>

- **Taskbar-Friendly Idle Pill (`38 DIP`):** Live Clock *(click to open Lunar Calendar)*, optional `D-Day` countdown chip, **Smart Auto Net-Speed** *(appears automatically when download/upload `≥ 20 KB/s`, `0` wakeups when idle)*, Pomodoro `MM:SS`, Open-Meteo Weather (`°C`), Battery, RAM telemetry, Caffeine dot, Privacy Dots (Camera/Mic), and single-row Live Synced Lyrics (`Fade`, `Slide`, `Wipe`, `None`).
- **Hardware Monitor Brightness Slider (`1-Click Sun Toggle`):** Switch the Island's volume bar into a live **Monitor Brightness** slider controlling both Laptop internal panels (`\\.\LCD` IOCTL) and external Desktop monitors (`dxva2.dll` DDC/CI async worker + GDI Gamma fallback).
- **Brand-Aware App Notification Toast Banners:** Displays distinct vector/native brand icons per notification source (Zalo, Messenger, Telegram, Discord, Slack, Teams, WhatsApp, Gmail, GitHub, VS Code, Cursor, Claude, ChatGPT, Windows Terminal, and installed desktop apps).
- **Smart Media Control (SMTC) & Per-App Volume Mixer:** Works with Spotify, YouTube, SoundCloud, VLC, and browsers (filtering out Facebook/Messenger Stories & Reels). Open the Audio Picker to switch output devices and adjust **per-app volume & mute** (`IAudioSessionManager2`).
- **Smart Hardware HUD, System Sounds & Caffeine:** Event-driven banners + subtle `.wav` sounds (`sounds/`) for power, low battery (`≤20%`), audio connections, and Caps Lock, plus 1-tap Caffeine (`Off / 30m / 1h / ∞`), Fullscreen Auto-Hide, and Ghost Mode (`WDA_EXCLUDEFROMCAPTURE`).

### 3. 5-Tab Productivity Drawer (`Apps | Share | Timer | Notes | Lunar Calendar`)

<p align="center">
  <img src="assets/feature-share-handoff.svg" alt="Unified Share Tab — AirClip QR Handoff, Screen Region OCR, Offline QR Scanner &amp; Generator, Color Picker, Pomodoro, Notes &amp; Lunar Calendar" width="100%" />
</p>

- **Quick Launch & Bar Pinning (`Apps`):** Launch pinned apps or web links in 1 click, pick from scanned Start Menu apps, and toggle **`On Bar`** per app to promote favorites straight onto the Island's outer Dock Rail / Bento grid.
- **Unified File Shelf, AirClip, Screen OCR & Offline QR (`Share`):**
  - **File Drop Shelf + True OLE Drag-Out:** Drop files onto the Island (or `Ctrl+C` in Explorer) to pin them; drag directly **out** (`DoDragDrop` + `CF_HDROP`) into Zalo, Discord, browsers, or folders.
  - **2-Way AirClip & Handoff (QR Code — iPhone, iPad & Android):** On-demand local Wi-Fi transfer with auto-PIN QR Code for Clipboard text, Web Handoff URLs, and **Photos/Videos/Files up to 250 MB** *(streamed via 8 KB buffer, zero RAM bloat)*.
  - **Region Screen OCR (`Windows.Media.Ocr`):** Drag across any on-screen region to extract Vietnamese, English, or CJK text offline straight into your clipboard.
  - **Pure-Rust Offline Screen QR Reader (`V1–V10`) & Custom QR Generator (`V1–V8`):** Drag over any QR code on screen (including dark-mode inverted QRs) to decode & copy instantly, or type any text/URL/Wi-Fi string in `Share` to generate a scannable offline QR card (`up to 192 bytes`).
  - **RAM-Only Clipboard History & 9×9 Pixel Color Picker:** `WM_CLIPBOARDUPDATE` history with 1-click copy, plus a magnified Direct2D pixel loupe *(hold left mouse `~0.5s` or click to sample `#HEX` / `rgb(...)`)*.
- **Minimalist Pomodoro (`Timer`) & Live IME Sticky Notes (`Notes`):** `15m / 25m / 45m` `MM:SS` presets and up to 6 sticky notes with instant live **IMM32 Vietnamese/CJK** composition.
- **Vietnamese Lunar Calendar & `D-Day` Countdown (`Cal`):** Pure-Rust astronomical `UTC+7` Lunar Calendar (Solar ↔ Lunar conversion, Sexagenary *Can Chi* Day/Month/Year, *Mùng 1 & Rằm* highlights, interactive 42-cell month grid) paired with a `D-Day` target countdown badge.

### 4. Quanamic Studio, Network & Developer Tools (`536 × 412 DIP`)

<p align="center">
  <img src="assets/feature-studio-glass.svg" alt="Quanamic Studio — 4 Style Switcher, 10-Tool Matrix, Localhost Port Killer, Flush DNS, Font Downloader &amp; 11-Provider Safe PC Cleaner" width="100%" />
</p>

- **4-Style Theme Engine & Dynamic Glass Controls:** Switch between `Pearl Bento`, `TE Industrial`, `Velvet Rail`, and `Dynamic` (with `Dynamic`-exclusive accent presets, backdrop blur `0–36 px`, prismatic rim, cursor sheen, glass tint, dark/light/auto mode, border weight, and corner softness).
- **10-Tool Island Button Matrix:** Individual Bento toggle switches in `Studio → Island` for all 10 quick tools (`Caffeine`, `AirClip`, `Screen OCR`, `QR Scanner`, `Color Picker`, `Calendar`, `Alt+Space Cmd`, `Drawer`, `PC Boost`, `Audio Mixer`).
- **Developer Localhost Port Killer & 1-Click `Flush DNS · Ping`:** Inspect active listening dev TCP ports (`3000`, `5173`, `8000`, `8080`, etc. via `GetExtendedTcpTable`) and terminate stuck `node` / `vite` / `python` / `cargo` servers in 1 click, or flush Windows DNS cache (`DnsFlushResolverCache`) with instant TCP latency measurement (`ms`).
- **On-Demand Font Downloader, PC Boost & 11-Provider Safe System Cleaner:** Download SIL OFL Google Fonts via `IDWriteFactory5`, trim working-set RAM in 1 click, manage processes & `HKCU` startup apps, and safely clean 11 cache categories with per-file exclusion and NTFS symlink/junction protection.
- **3 Built-in Languages:** English (`EN`), Vietnamese (`VI`), and Simplified Chinese (`中文`).

---

## Performance Budget

| Metric | Target / Measured |
|---|---|
| **Standalone Binary (`quanamic.exe`)** | `~1.15 MB` (`opt-level = "z"`, fat LTO, stripped, single `.exe`) |
| **Idle CPU Usage** | `0.0%` (demand-driven `MsgWaitForMultipleObjectsEx(INFINITE)`) |
| **Working Set RAM** | `~11–14 MB` (cached GPU brushes, zero per-frame allocations, idle DXGI/RAM trim) |
| **Third-Party Dependencies** | Strictly `serde`, `serde_json`, `windows-core`, `windows` |

---

## Project Architecture

```text
src-tauri/src/
├── main.rs               # Win32 event loop, Raw Input, IMM32 IME, Alt+Space hotkey, WM_APP_* dispatch
├── core/                 # AppConfig, EN/VI/ZH i18n, display Hz & RAM trim, tray icon
├── graphics/             # Direct3D 11 / Direct2D 1.1 / DirectWrite renderer, GPU icon cache & Composition blur
├── services/             # SMTC media, LRCLIB lyrics, CoreAudio + App Mixer, Open-Meteo weather,
│   ├── airclip.rs        # On-demand LAN Handoff HTTP server + PIN auth
│   ├── dev_ocr.rs        # Offline Windows.Media.Ocr region capture & localhost TCP dev port manager
│   ├── power_suite.rs    # UTC+7 Lunar calendar, D-Day, Alt+Space math, QR V1-V10 codec, DDC/CI brightness, HICON
│   └── ...               # Brand notification listener, SIL OFL font manager, shelf/OLE drag-out, sounds
├── cleaner/              # Safety validator, 11-provider scanner, executor, PC Boost, End Task, Startup
└── ui/                   # 4-style state-driven Direct2D UI, auto-expanding dock/bento & geometric vector icons
```

---

## Build from Source

### Prerequisites
- Windows 10 (1903+) or Windows 11 (x64)
- [Rust stable toolchain](https://rustup.rs/) with MSVC (`x86_64-pc-windows-msvc`)

### Commands

```powershell
# Run all unit, integration & security tests (35 tests)
cargo test --manifest-path src-tauri/Cargo.toml

# Build optimized standalone release executable (~1.15 MB)
cargo build --release --manifest-path src-tauri/Cargo.toml

# Output binary:
# src-tauri\target\release\quanamic.exe
```

---

## Privacy & Security

Quanamic is **local-first** with zero telemetry, zero analytics, and zero accounts. Screen OCR, QR scanning/generation, Lunar Calendar, Monitor Brightness, and Dev Port inspection run **100% offline on your device**. AirClip runs strictly inside your local Wi-Fi network only when explicitly enabled, protected by a per-session 4-digit PIN. See [PRIVACY.md](PRIVACY.md) for full details.

---

## Author & License

- **Author:** **tmq3007** (`tmq3007@gmail.com`) — [github.com/tmq3007/quanamic](https://github.com/tmq3007/quanamic)
- **License:** [GNU General Public License v3.0](LICENSE)

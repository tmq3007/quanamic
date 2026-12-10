# Changelog

All notable changes to **Quanamic** (`github.com/tmq3007/quanamic`) are documented in this file.

## [1.2.0] — 2026-12-10

### Added
- **4 Switchable Native Direct2D UI Architectures (`Studio → Glass`):**
  - **Pearl Bento:** Spatial frosted ceramic glass, dual-column Bento deck, high-contrast micro-capsule time indicators, and auto-scaling `3–4` column tool tiles.
  - **TE Industrial:** Matte warm-aluminum chassis, recessed `OLED // 48KHZ` display, 24-segment LED progress bar, tactile mechanical keycaps, and physical fader slider.
  - **Velvet Rail:** Deep rose-obsidian backdrop with an **auto-expanding 1- or 2-column Vertical Floating Dock Rail** on the left so all enabled tools and pinned apps remain 100% visible without clicking `Apps`.
  - **Dynamic:** Renamed from Classic Liquid Glass, with exclusive custom accent color presets, album-adaptive tinting, prismatic rainbow rim, and cursor sheen.
- **Direct App Pinning on Quick Dock / Bento Bar (`+ Pin` / `On Bar`):**
  - Pin installed desktop apps (`.lnk` / `.exe`) or web links directly onto the outer Dock Rail / Quick Bar with real native Windows application icons (`SHGetFileInfoW` + WIC `32bppPBGRA` GPU bitmap cache).
  - Expanded `Studio → Island` quick-tool toggle matrix to all **10 tools**.
- **Built-in Offline Power Suite (`power_suite.rs` & `dev_ocr.rs`):**
  - **Vietnamese Lunar Calendar (`UTC+7`) & `D-Day` Countdown:** Pure-Rust Ho Ngoc Duc astronomical calendar (Solar ↔ Lunar, Sexagenary *Can Chi* Day/Month/Year, *Mùng 1 & Rằm* highlights, interactive 42-cell month grid) + clickable Clock & `D-Day` countdown chip on the Idle Pill.
  - **Customizable Global Quick Command & Instant Math Calculator:** System-wide `RegisterHotKey` launcher (with live custom shortcut recorder, conflict detection & auto-fallback from `Alt + Space` to `Alt + Q` when occupied) supporting arithmetic & percentages (`24500 * 18 + 15%`, `25k * 4`), quick commands (`t 25`, `b 75`, `n <note>`, `qr <text>`, `dns`), and `↑↓` navigable fuzzy search across all installed Windows apps.
  - **Hardware Monitor Brightness Slider:** 1-click Sun toggle next to Volume controlling Laptop internal panels (`\\.\LCD` IOCTL) and external Desktop monitors (`dxva2.dll` DDC/CI async single-flight worker + GDI Gamma fallback).
  - **Region Screen OCR (`Windows.Media.Ocr`):** Drag across any screen area to extract multilingual text offline directly into the clipboard.
  - **Pure-Rust Offline Screen QR Reader (`V1–V10`) & Custom QR Generator (`V1–V8`):** Decode on-screen QR codes (including dark-mode inverted QRs) or generate custom offline QR cards (`up to 192 bytes`) inside `Share`.
  - **Smart Auto Net-Speed, 1-Click `Flush DNS · Ping` & Localhost Dev Port Killer:** Idle Pill network speed indicator (shown automatically only when `≥ 20 KB/s`, `0` idle wakeups), 1-click `DnsFlushResolverCache` + TCP ping (`ms`), and on-demand listening localhost dev port manager (`3000`, `5173`, `8080`, etc.).
- **Brand-Aware Notification Icons:** Distinct vector and native desktop app icons per notification source (Zalo, Messenger, Telegram, Discord, Slack, Teams, WhatsApp, Gmail, GitHub, VS Code, Cursor, Claude, ChatGPT, Terminal, and installed apps).

### Fixed & Optimized
- **Zero Clipped Text & Zero Hidden Quick Icons:** Eliminated dock rail / bento truncation across all 4 styles and added clear hold-duration guidance (`~0.5s`) on the 9×9 Pixel Color Picker.
- **Maintained Ultra-Minimal Footprint:** Full `v1.2.0` suite compiles to **`~1.17 MB`** (`0.0%` idle CPU, `~11–14 MB` working set RAM, **35/35** unit, integration & security tests passing).

## [1.1.0] — 2026-12-08

### Added
- **Unified `Share` Tab (File Shelf + Clipboard + On-Demand AirClip Handoff):**
  - Merged File Shelf, Clipboard History, Color Picker, and LAN AirClip/Handoff into a single streamlined 4-tab Drawer (`Apps | Share | Timer | Notes`).
  - **Pure-Rust ISO/IEC 18004 QR Code (Version 3-L, 29×29):** Scannable directly from iPhone/Android Camera with auto-filled 4-digit PIN — zero external crates.
  - **2-Way LAN Transfer (iPhone / iPad / Android ↔ Windows):** Clipboard text sync, Web Handoff (`http(s)://` validation), and **streaming Photo/Video/File transfer (up to 250 MB via 8 KB buffer, zero RAM bloat)** with live iOS Safari image thumbnails and 1-tap Apple Shortcuts Back-Tap support.
  - **True OLE Drag-Out (`DoDragDrop` + `CF_HDROP`):** Drag pinned files directly out of Quanamic into Zalo, Discord, browsers, or folders.
- **Productivity & Hardware Upgrades:**
  - **Per-App Volume Mixer:** On-demand `IAudioSessionManager2` sliders & mute toggles inside the Audio Picker.
  - **Caffeine Mode:** One-tap keep-awake (`SetThreadExecutionState`) with `Off / 30m / 1h / ∞` presets.
  - **Minimalist Pomodoro Timer:** `15m / 25m / 45m` presets with exact 1-second `MM:SS` ticking on both Idle Pill and Expanded Island.
  - **Instant 9×9 Pixel Color Picker:** Magnified Direct2D pixel loupe copying `#HEX` / `rgb(...)` directly to Clipboard.
  - **Smart Hardware HUD & System Sounds (`sounds/`):** Event-driven banners and subtle `.wav` feedback for charging, low battery, audio device connect, and Caps Lock.
  - **Floating Liquid Glass Tooltips:** Localized (`EN / VI / ZH`) hover tooltips on all top-right action buttons and Share toolbar icons.
- **Bilingual Documentation:** Added [README.vi.md](README.vi.md) with 1-click English / Tiếng Việt switching.

### Fixed & Optimized
- **Instant Vietnamese/CJK Typing (IMM32 Live Composition):** Handled `WM_IME_COMPOSITION` (`GCS_COMPSTR` + `GCS_RESULTSTR`) so every keystroke renders immediately inside Direct2D text inputs with zero legacy white IME popup.
- **Binary & RAM Optimization:** Switched release profile to `opt-level = "z"`, `lto = "fat"`, `overflow-checks = false`, and added aggressive transient buffer shrinking on collapse — keeping the full feature set at **`~982 KB`** (`0.0%` idle CPU, 27/27 tests passing).

## [1.0.0] — 2026-12-08

### Added
- **Native Liquid Glass Dynamic Island (`Direct3D 11` / `Direct2D 1.1` / `DirectComposition`):**
  - Compact `38 DIP` Taskbar-friendly Idle Pill with left-side status cluster (`Clock · Open-Meteo Weather · Battery · RAM`) and right-side single-row Live Synced Lyrics with zero-overlap transitions (`Fade`, `Slide`, `Wipe`, `None`).
  - Smart Windows SMTC media controller that automatically filters out Facebook & Messenger Stories/Reels browser tabs (including Cốc Cốc, Chrome, Edge, Brave, Firefox).
  - AirPods-style Liquid Glass banners for power charging/unplugging and audio output device connections.
- **Expanded Island 4-Tab Productivity Drawer (`Apps | Shelf | Clip | Notes`):**
  - **Quick Launch (`Apps`):** Pinned desktop apps and web links with Start Menu `.lnk` Installed Apps Picker.
  - **File Drop Shelf (`Shelf`):** Native `WM_DROPFILES` drag-and-drop & Explorer `Ctrl+C` file capture with 1-click `CF_HDROP` file copy and open.
  - **Clipboard History (`Clip`):** Event-driven `WM_CLIPBOARDUPDATE` RAM-only history (up to 8 snippets) with 1-click copy.
  - **Quick Notes (`Notes`):** Inline sticky reminders persisted locally in `config.json`.
- **Quanamic Studio (`536 × 412 DIP`):**
  - **Collapsible On-Demand Font Search & Downloader:** Search, filter, download SIL OFL Google Fonts directly into `%APPDATA%\Quanamic\fonts\` via DirectWrite `IDWriteFactory5`, and delete cached fonts with automatic handle release.
  - **PC Boost, Process Manager & System Cleaner:** One-click RAM trim, per-process RAM trim & safe 2-click **End Task** (with critical OS/self-protection denylist), HKCU Startup Manager, and 11-provider System Cleaner with per-file inspector and junction/symlink safety validator.
  - **Trilingual UI:** Full English (`EN`), Vietnamese (`VI`), and Simplified Chinese (`中文`) localization.
- **Minimal Resource Footprint:** `~1.06 MB` standalone release binary, `0.0%` idle CPU, `~11–13 MB` working set RAM, and zero third-party UI/network crates.

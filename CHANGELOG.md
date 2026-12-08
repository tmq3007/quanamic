# Changelog

All notable changes to **Quanamic** (`github.com/tmq3007/quandamic`) are documented in this file.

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

# Privacy Policy — Quanamic

_Last updated: December 10, 2026_

**Quanamic** is a local-first Windows desktop utility developed by **tmq3007**. Your privacy is built into the architecture by default.

## 1. Zero Data Collection
**Quanamic does not collect, track, store externally, sell, or share any personal data.**

- No user accounts, login, or cloud sync.
- No analytics, telemetry, crash reporting, or advertising SDKs.
- No cookies, device fingerprints, or tracking identifiers.

## 2. Optional Network Requests (Strictly On-Demand)
All network activity is local or user-controllable and can be disabled individually:

- **Live Synced Lyrics (Optional):** Sends only the playing track's cleaned title, artist, album, and duration via read-only HTTPS GET (`WinHttp`) to [LRCLIB](https://lrclib.net) to display time-synced lyrics. Turn off **Live Synced Lyrics** in Studio to disable completely.
- **Weather Widget (Optional):** Fetches current temperature and weather condition code from [Open-Meteo](https://open-meteo.com) (using approximate IP coordinates cached in memory only). Turn off **Weather** in Studio to disable completely.
- **On-Demand Font Downloads (User-Initiated Only):** Only when you explicitly click **Download** on a font in **Quanamic Studio**, Quanamic downloads that official SIL OFL `.ttf` file from `raw.githubusercontent.com/google/fonts` into `%APPDATA%\Quanamic\fonts\`.
- **1-Click `Flush DNS · Ping` (User-Initiated Only):** Only when you explicitly click **Flush DNS** (or run `dns` in `Alt+Space`), Quanamic flushes the local Windows DNS cache (`DnsFlushResolverCache`) and measures round-trip TCP connect latency to `1.1.1.1:53` without transmitting any personal payload.
- **AirClip & Handoff (Local Wi-Fi LAN Only, User-Initiated):** Runs strictly on your local network only while **Share** is toggled on, protected by a random 4-digit session PIN. No external servers or cloud relays are ever contacted.

## 3. Data Processed Strictly Locally (Offline / RAM Only)
The following features and system signals run **100% locally on your PC** and **never leave your device**:

| Local Feature / Signal | Purpose | Retention |
|---|---|---|
| Screen Region OCR (`Windows.Media.Ocr`) & Screen QR Scanner | Offline text extraction and QR decoding (`V1–V10`) from user-selected screen pixels | RAM only (discarded immediately after decode) |
| Custom QR Code Generator (`V1–V8`), Lunar Calendar & `Alt+Space` Math | Offline QR rendering, astronomical `UTC+7` calendar, and instant expression evaluation | RAM only (`D-Day` label/date saved locally if set) |
| Windows Notification Listener (`UserNotificationListener`, Optional) | Displays incoming Windows toast banners with matching app icons when enabled by user | RAM only (never logged to disk) |
| Monitor Brightness (`\\.\LCD` IOCTL & `dxva2.dll` DDC/CI) | Hardware brightness slider for internal laptop panels and external desktop monitors | RAM only |
| Network Interface Counters (`GetIfTable`) & Dev Ports (`GetExtendedTcpTable`) | Auto net-speed indicator (`≥ 20 KB/s`) and on-demand localhost dev port manager | RAM only |
| Windows Media Session (SMTC) & CoreAudio / App Mixer | Playback controls, album art, per-app volume mixer, and filtering Facebook/Messenger Stories | RAM only |
| Clipboard text & dropped file paths | **Share** clipboard history (last 8 snippets), **Shelf** pinned files & 9×9 Color Picker | RAM only (cleared on exit) |
| Battery, RAM usage, camera/mic active flags & foreground bounds | Status indicators, power HUD, privacy dots (never accesses camera/mic streams) & fullscreen auto-hide | RAM only |
| Local temp/cache file scan & running processes | On-demand System Cleaner, PC Boost, and End Task | RAM only (history stores aggregate byte counts only — never personal file paths) |

## 4. Local Configuration Files
Preferences, UI style selection, pinned Quick Launch shortcuts, `D-Day` countdown target, Quick Notes, and aggregate cleaner history are stored locally in `%APPDATA%\Quanamic\` (`config.json`, `cleaner_history.json`, and any fonts you choose to download in `%APPDATA%\Quanamic\fonts\`). Delete that folder at any time to remove all local data.

## 5. Contact
For questions or security reports, please open an issue at:
https://github.com/tmq3007/quanamic/issues

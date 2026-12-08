# Privacy Policy — Quanamic

_Last updated: December 8, 2026_

**Quanamic** is a local-first Windows desktop utility developed by **tmq3007**. Your privacy is built into the architecture by default.

## 1. Zero Data Collection
**Quanamic does not collect, track, store externally, sell, or share any personal data.**

- No user accounts, login, or cloud sync.
- No analytics, telemetry, crash reporting, or advertising SDKs.
- No cookies, device fingerprints, or tracking identifiers.

## 2. Optional Network Requests (Strictly On-Demand)
All network requests use Windows native `WinHttp` over HTTPS and can be disabled individually:

- **Live Synced Lyrics (Optional):** Sends only the playing track's cleaned title, artist, album, and duration via read-only HTTPS GET to [LRCLIB](https://lrclib.net) to display time-synced lyrics. Turn off **Live Synced Lyrics** in Studio to disable completely.
- **Weather Widget (Optional):** Fetches current temperature and weather condition code from [Open-Meteo](https://open-meteo.com) (using approximate IP coordinates from `ip-api.com` cached in memory only). Turn off **Weather** in Studio to disable completely.
- **On-Demand Font Downloads (User-Initiated Only):** Only when you explicitly click **Download** on a font in **Quanamic Studio**, Quanamic downloads that official SIL OFL `.ttf` file from `raw.githubusercontent.com/google/fonts` into `%APPDATA%\Quanamic\fonts\`.

## 3. Data Processed Strictly Locally (RAM Only)
The following system information is read locally on your PC to power Quanamic's features and **never leaves your device**:

| Local Signal | Purpose | Retention |
|---|---|---|
| Windows Media Session (SMTC) & browser tab titles | Media playback controls, album art, and filtering out Facebook/Messenger Stories | RAM only |
| CoreAudio volume & output devices | Volume HUD, device switcher, and audio-connect banner | RAM only |
| Clipboard text & dropped file paths | **Clip** history drawer (last 8 text snippets) & **Shelf** pinned files | RAM only (cleared on exit) |
| Battery, RAM usage, camera/mic active flags | Status indicators, power banner, and privacy dots (never accesses camera/mic streams) | RAM only |
| Foreground window bounds | Optional Fullscreen Auto-Hide | RAM only |
| Local temp/cache file scan & running processes | On-demand System Cleaner, PC Boost, and End Task | RAM only (history stores aggregate stats only — never personal file paths) |

## 4. Local Configuration Files
Preferences, pinned Quick Launch shortcuts, Quick Notes, and aggregate cleaner history are stored locally in `%APPDATA%\Quanamic\` (`config.json`, `cleaner_history.json`, and any fonts you choose to download in `%APPDATA%\Quanamic\fonts\`). Delete that folder at any time to remove all local data.

## 5. Contact
For questions or security reports, please open an issue at:
https://github.com/tmq3007/quandamic/issues

<div align="center">

# Quanamic

**Dynamic Island Liquid Glass & Trung tâm Tiện ích thuần Rust cho Windows 10 / 11**

<p>
  <a href="README.md"><img src="https://img.shields.io/badge/English-Switch-1e293b?style=for-the-badge" alt="English" /></a>
  &nbsp;
  <a href="README.vi.md"><img src="https://img.shields.io/badge/Ti%E1%BA%BFng%20Vi%E1%BB%87t-%C4%90ang%20xem-34d399?style=for-the-badge" alt="Tiếng Việt" /></a>
</p>

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?style=flat-square&logo=windows)](https://github.com/tmq3007/quanamic)
[![Binary Size](https://img.shields.io/badge/Dung%20lượng-~996%20KB-34d399?style=flat-square)](#hiệu-năng--tài-nguyên)
[![Idle CPU](https://img.shields.io/badge/Idle%20CPU-0.0%25-38bdf8?style=flat-square)](#hiệu-năng--tài-nguyên)
[![RAM](https://img.shields.io/badge/RAM-~11--13%20MB-a78bfa?style=flat-square)](#hiệu-năng--tài-nguyên)
[![License](https://img.shields.io/badge/Giấy%20phép-GPL--3.0-blue?style=flat-square)](LICENSE)

*Không Electron. Không WebView2. Không chạy ngầm gây nặng máy — viết thuần 100% bằng Rust trên Direct3D 11, Direct2D 1.1, DirectWrite và Windows.UI.Composition.*

</div>

---

## Giao diện Tổng quan

<div align="center">
  <img src="assets/quanamic-hero.svg" alt="Quanamic — Thanh Idle Pill Liquid Glass, Ngăn tiện ích, Banner Thiết bị & Quanamic Studio" width="100%" />
</div>

---

## Tính năng Nổi bật

### 1. Dynamic Island Liquid Glass

<p align="center">
  <img src="assets/feature-island-hud.svg" alt="Dynamic Island Liquid Glass, Trộn Âm lượng từng App, HUD Phần cứng &amp; Caffeine" width="100%" />
</p>

- **Thanh Idle Pill gọn gàng (`38 DIP`, vừa khít Taskbar Windows 11):** Đồng hồ, đếm ngược Pomodoro `MM:SS`, Thời tiết Open-Meteo (`°C`), Pin & Sạc, RAM theo màu cảnh báo, chấm báo Caffeine, chấm Quyền riêng tư (Camera/Mic) và Lời bài hát đồng bộ 1 dòng không chồng chữ (`Fade`, `Slide`, `Wipe`, `None`).
- **Điều khiển Nhạc thông minh (SMTC) & Trộn Âm lượng từng App:** Hỗ trợ Spotify, YouTube, SoundCloud, VLC, trình duyệt (tự động lọc bỏ Facebook/Messenger Story & Reels để không phá thanh nhạc). Mở bộ chọn âm thanh để đổi thiết bị phát và **chỉnh âm lượng / tắt tiếng riêng từng ứng dụng** (`IAudioSessionManager2`) ngay lập tức.
- **HUD Phần cứng thông minh & Âm thanh hệ thống:** Tự trượt thông báo Liquid Glass kèm âm thanh `.wav` tinh tế (`sounds/`) khi cắm/rút sạc, pin yếu (`≤20%`), kết nối tai nghe Bluetooth/USB hoặc bật/tắt Caps Lock.
- **Chế độ Caffeine 1 chạm:** Giữ màn hình không tắt / không sleep (`SetThreadExecutionState`) với tùy chọn `Tắt / 30p / 1h / ∞`.
- **Tự ẩn khi Toàn màn hình & Ghost Mode:** Tự ẩn khi chơi game/xem phim fullscreen và hỗ trợ ẩn khỏi phần mềm quay/chụp màn hình (`WDA_EXCLUDEFROMCAPTURE`).

### 2. Ngăn Tiện ích 4 Tab (`Apps | Share | Timer | Notes`)

<p align="center">
  <img src="assets/feature-share-handoff.svg" alt="Tab Share hợp nhất — AirClip QR Handoff, Truyền Ảnh/Video/Clipboard 2 chiều, Chấm màu 9×9, Pomodoro &amp; Notes" width="100%" />
</p>

- **Mở nhanh (`Apps`):** Ghim ứng dụng desktop hoặc đường link web mở trong 1 chạm, kèm danh sách tự quét ứng dụng đã cài từ Start Menu.
- **Ghim File, Clipboard & AirClip Handoff (`Share`):**
  - **Kệ File (`Shelf`) + Kéo-thả ngược chuẩn OLE (`Dropover`):** Kéo-thả file vào Island (hoặc `Ctrl+C` trong Explorer) để ghim; giữ chuột **kéo ngược trực tiếp** (`DoDragDrop` + `CF_HDROP`) thả thẳng vào khung chat Zalo, Discord, trình duyệt hoặc thư mục khác.
  - **AirClip & Handoff qua mã QR (iPhone, iPad & Android):** Chỉ bật khi bạn bấm **Chia sẻ** — tự tạo **mã QR 29×29** (tự điền sẵn mã PIN 4 số) chạy hoàn toàn trong Wi-Fi nội bộ (không cần Apple ID, không đám mây, 0 crate ngoài). Hỗ trợ gửi nhận **2 chiều** giữa Windows ↔ Điện thoại: **Chữ Clipboard**, **Mở Link web trên PC (Handoff Web)** và **Ảnh / Video / File tới 250 MB** *(stream trực tiếp xuống ổ đĩa bằng buffer 8 KB, không tốn RAM)* kèm ảnh xem trước trên iOS Safari và hỗ trợ Phím tắt Chạm mặt lưng iPhone.
  - **Lịch sử Clipboard (chỉ lưu RAM) & Chấm mã màu màn hình 9×9:** Bắt chữ/link vừa copy bằng `WM_CLIPBOARDUPDATE` để chép lại 1 chạm, kèm kính lúp phóng đại 9×9 pixel vẽ bằng Direct2D tự copy mã `#HEX` / `rgb(...)`.
- **Đồng hồ Pomodoro (`Timer`):** Hẹn nhanh `15p / 25p / 45p` đếm ngược từng giây trên cả Idle Pill lẫn Expanded Island, đi kèm thanh chọn nhanh thời gian Caffeine.
- **Ghi chú nhanh (`Notes`):** Ghim tối đa 6 ghi chú ngắn, hỗ trợ gõ tiếng Việt **IMM32 trực tiếp tức thì** (không hiện hộp trắng IME cũ của Windows).

### 3. Quanamic Studio (`536 × 412 DIP`)

<p align="center">
  <img src="assets/feature-studio-glass.svg" alt="Quanamic Studio — 6 Tùy biến Kính Lỏng, Tải Font trực tuyến &amp; Dọn dẹp hệ thống an toàn" width="100%" />
</p>

- **Tùy biến Kính Lỏng toàn diện:** Chỉnh trực tiếp **Độ mờ kính (`0–36 px`)**, **Viền khúc xạ lăng kính (`0–100%`)**, **Ánh sáng lỏng theo con trỏ chuột**, **Tông màu kính (`Trong | Ảnh bìa | Xanh băng | Tím khói | Ấm`)**, **Chế độ Kính (`Tối | Sáng | Tự động theo Windows`)**, **Độ dày viền (`0.5–2.2 px`)** và **Độ bo góc (`50–135%`)**.
- **Tìm & Tải Font trực tuyến theo nhu cầu:** Tìm kiếm, lọc (*Tất cả / Tiếng Việt / Đã cài / Cloud*), tải font SIL OFL trực tiếp vào `%APPDATA%\Quanamic\fonts\` qua DirectWrite `IDWriteFactory5` và xóa font đệm bất cứ lúc nào.
- **PC Boost, Quản lý Tiến trình & Dọn dẹp Hệ thống an toàn:**
  - **PC Boost 1 chạm:** Giải phóng RAM working-set an toàn trên các tiến trình người dùng.
  - **Quản lý Tiến trình & Khởi động:** Xem top app ngốn RAM, giải phóng RAM từng app, **Kết thúc tiến trình** với xác nhận 2 bước + danh sách bảo vệ tiến trình hệ thống Windows, và bật/tắt ứng dụng khởi động cùng Windows (`HKCU\...\Run`).
  - **Dọn dẹp Hệ thống an toàn (11 nhóm):** Cache trình duyệt, User Temp (`>24h`), Thumbnail, Thùng rác, DirectX Shader Cache, Crash Dumps, Dev Caches, Prefetch và bàn giao an toàn cho Windows Settings — cho phép xem và bỏ chọn từng file, chặn tuyệt đối symlink/junction NTFS.
- **3 Ngôn ngữ tích hợp:** Tiếng Anh (`EN`), Tiếng Việt (`VI`) và Tiếng Trung (`中文`).

---

## Hiệu năng & Tài nguyên

| Chỉ số | Mục tiêu / Thực đo |
|---|---|
| **Dung lượng file chạy (`quanamic.exe`)** | `~996 KB` (`opt-level = "z"`, fat LTO, strip) |
| **CPU khi nhàn rỗi (Idle)** | `0.0%` (`MsgWaitForMultipleObjectsEx(INFINITE)`) |
| **RAM sử dụng (Working Set)** | `~11–13 MB` (không cấp phát Direct2D theo khung hình, tự dọn GPU/RAM khi nghỉ) |
| **Thư viện ngoài (`Cargo.toml`)** | Chỉ đúng `serde`, `serde_json`, `windows-core`, `windows` |

---

## Kiến trúc Dự án

```text
src-tauri/src/
├── main.rs               # Vòng lặp Win32, Raw Input, IMM32 IME, điều phối WM_APP_*
├── core/                 # AppConfig, đa ngôn ngữ EN/VI/ZH, tối ưu RAM/Hz, khay hệ thống
├── graphics/             # Direct3D 11 / Direct2D 1.1 / DirectWrite & hiệu ứng kính mờ Composition
├── services/             # SMTC, LRCLIB, CoreAudio + App Mixer, thời tiết Open-Meteo,
│                         # AirClip LAN Handoff + mã hóa QR thuần Rust, Font, Shelf/OLE, âm thanh
├── cleaner/              # Bộ kiểm định an toàn, quét 11 nhóm cache, PC Boost, End Task, Startup
└── ui/                   # Giao diện Direct2D thuần trạng thái, tooltip & bộ icon vector hình học
```

---

## Tự Build từ Mã nguồn

### Yêu cầu
- Windows 10 (1903+) hoặc Windows 11 (64-bit)
- [Rust stable toolchain](https://rustup.rs/) với MSVC (`x86_64-pc-windows-msvc`)

### Lệnh Build & Kiểm thử

```powershell
# Chạy toàn bộ 27 bài test (unit, integration & bảo mật)
cargo test --manifest-path src-tauri/Cargo.toml

# Build file thực thi release tối ưu dung lượng (~982 KB)
cargo build --release --manifest-path src-tauri/Cargo.toml

# File kết quả:
# src-tauri\target\release\quanamic.exe
```

---

## Quyền riêng tư & Bảo mật

Quanamic hoạt động **ưu tiên cục bộ (local-first)**, không thu thập dữ liệu, không telemetry, không yêu cầu tài khoản. Tính năng AirClip chỉ mở mạng LAN nội bộ khi bạn chủ động bấm **Chia sẻ** và bảo vệ bằng mã PIN 4 số riêng từng phiên. Xem chi tiết tại [PRIVACY.md](PRIVACY.md).

---

## Tác giả & Giấy phép

- **Tác giả:** **tmq3007** (`tmq3007@gmail.com`) — [github.com/tmq3007/quanamic](https://github.com/tmq3007/quanamic)
- **Giấy phép:** [GNU General Public License v3.0](LICENSE)

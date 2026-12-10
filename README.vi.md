<div align="center">

# Quanamic

**Dynamic Island Đa Phong Cách & Trung Tâm Tiện Ích Thuần Rust Cho Windows 10 / 11**

<p>
  <a href="README.md"><img src="https://img.shields.io/badge/English-Switch-1e293b?style=for-the-badge" alt="English" /></a>
  &nbsp;
  <a href="README.vi.md"><img src="https://img.shields.io/badge/Ti%E1%BA%BFng%20Vi%E1%BB%87t-%C4%90ang%20xem-34d399?style=for-the-badge" alt="Tiếng Việt" /></a>
</p>

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?style=flat-square&logo=windows)](https://github.com/tmq3007/quanamic)
[![UI Styles](https://img.shields.io/badge/Giao%20diện-4%20Phong%20cách-ec4899?style=flat-square)](#1-4-phong-cách-giao-diện--ghim-ứng-dụng-trực-tiếp-lên-thanh-dock)
[![Binary Size](https://img.shields.io/badge/Dung%20lượng-~1.15%20MB-34d399?style=flat-square)](#hiệu-năng--tài-nguyên)
[![Idle CPU](https://img.shields.io/badge/Idle%20CPU-0.0%25-38bdf8?style=flat-square)](#hiệu-năng--tài-nguyên)
[![RAM](https://img.shields.io/badge/RAM-~11--14%20MB-a78bfa?style=flat-square)](#hiệu-năng--tài-nguyên)
[![License](https://img.shields.io/badge/Giấy%20phép-GPL--3.0-blue?style=flat-square)](LICENSE)

*Không Electron. Không WebView2. Không chạy ngầm gây nặng máy — viết thuần 100% bằng Rust trên Direct3D 11, Direct2D 1.1, DirectWrite và Windows.UI.Composition.*

</div>

---

## Giao diện Tổng quan

<div align="center">
  <img src="assets/quanamic-hero.svg" alt="Quanamic — Thanh Idle Pill, Ngăn tiện ích mở rộng, Banner Thiết bị &amp; Quanamic Studio" width="100%" />
</div>

---

## Tính năng Nổi bật

### 1. 4 Phong cách Giao diện & Ghim Ứng dụng Trực tiếp lên Thanh Dock

<p align="center">
  <img src="assets/feature-styles-power.svg" alt="4 Phong cách Giao diện (Pearl Bento, TE Cơ khí, Velvet Rail, Dynamic), Alt+Space, Lịch Âm &amp; Quét OCR/QR" width="100%" />
</p>

- **4 Kiến trúc Giao diện Thuần Direct2D** *(chuyển đổi tức thì trong `Studio → Kính lỏng`)*:
  - **Pearl Bento:** Kính gốm mờ sáng không gian, bố cục Bento 2 cột cân xứng, viên nang thời gian tương phản cao và lưới ô công cụ tự động co giãn `3–4` cột.
  - **TE Cơ khí (`TE Industrial`):** Khung nhôm mờ cơ khí kết hợp màn hình `OLED // 48KHZ`, dải 24 đèn LED tiến độ, phím bấm keycap nổi và thanh trượt fader vật lý.
  - **Velvet Rail:** Kính nhung tím-hồng trầm ấm đi kèm **Thanh Dock dọc bên trái tự động mở rộng 1 hoặc 2 cột** — hiển thị đầy đủ 100% công cụ và app đã ghim ngay khi mở Island mà không bị cắt ẩn.
  - **Dynamic:** Kính lỏng khúc xạ lăng kính với **bảng màu chủ đạo tùy chỉnh riêng biệt**, tự đổi màu theo ảnh bìa nhạc, viền cầu vồng và ánh sáng theo con trỏ chuột.
- **Ghim Ứng dụng Máy tính Thẳng lên Thanh Nhanh / Dock Rail:** Khi bấm **`+ Ghim`** trong `Apps → Sửa` (hoặc bật **`Trên thanh`**), ứng dụng `.lnk` / `.exe` sẽ xuất hiện **trực tiếp trên thanh Dock bên trái / lưới Bento ngoài cùng** kèm **icon gốc thật của Windows (`SHGetFileInfoW` + WIC GPU cache)** để mở ngay 1 chạm.
- **Phím tắt Toàn cục Tùy chỉnh (`Alt + Space` / `Alt + Q` / Tự gán phím) — Bảng lệnh & Máy tính Tức thì:** Nhấn phím tắt ở bất kỳ đâu (hỗ trợ tự đổi tổ hợp phím bất kỳ trong `Studio → Island` để không trùng PowerToys/hệ thống) để tính toán biểu thức & phần trăm (`24500 * 18 + 15%`, `25k * 4`), gõ lệnh nhanh (`t 25`, `b 75`, `n <ghi chú>`, `qr <nội dung>`, `dns`) hoặc tìm mở mọi ứng dụng đã cài trên máy bằng phím `↑`/`↓` + `Enter`.

### 2. Dynamic Island, Độ sáng Màn hình Phần cứng & Thông báo Nhận diện Logo App

<p align="center">
  <img src="assets/feature-island-hud.svg" alt="Dynamic Island, Độ sáng Màn hình DDC/CI, Thông báo Logo App, Trộn Âm lượng từng App &amp; HUD Phần cứng" width="100%" />
</p>

- **Thanh Idle Pill Gọn gàng (`38 DIP`, vừa khít Taskbar Windows 11):** Đồng hồ *(bấm mở nhanh Lịch Âm)*, huy hiệu đếm ngược `D-Day`, **Tốc độ Mạng Tự động** *(chỉ tự hiện khi tải/up `≥ 20 KB/s`, ngủ 0% CPU khi mạng nghỉ)*, Pomodoro `MM:SS`, Thời tiết Open-Meteo (`°C`), Pin, RAM, chấm Caffeine, chấm Camera/Mic và Lời bài hát đồng bộ 1 dòng (`Fade`, `Slide`, `Wipe`, `None`).
- **Thanh trượt Độ sáng Màn hình Phần cứng (`1 chạm biểu tượng Mặt trời`):** Bấm nút Mặt trời cạnh thanh âm lượng để chỉnh trực tiếp độ sáng tấm nền Laptop (`\\.\LCD` IOCTL) lẫn **màn hình rời Desktop** (`dxva2.dll` DDC/CI chạy nền bất đồng bộ + Gamma dự phòng).
- **Thông báo Nhận diện Đúng Logo Từng Ứng dụng:** Tự động hiển thị icon thương hiệu sắc nét theo từng nguồn thông báo (Zalo, Messenger, Telegram, Discord, Slack, Teams, WhatsApp, Gmail, GitHub, VS Code, Cursor, Claude, ChatGPT, Windows Terminal và icon gốc của app trên máy).
- **Điều khiển Nhạc (SMTC) & Trộn Âm lượng Từng App:** Hỗ trợ Spotify, YouTube, SoundCloud, VLC, trình duyệt (tự lọc bỏ Facebook/Messenger Story & Reels). Mở bộ chọn âm thanh để đổi loa/tai nghe và **kéo âm lượng / tắt tiếng riêng từng ứng dụng** (`IAudioSessionManager2`).
- **HUD Phần cứng, Âm thanh `.wav` & Caffeine:** Tự bung thông báo kèm âm thanh hệ thống tinh tế (`sounds/`) khi cắm/rút sạc, pin yếu (`≤20%`), kết nối tai nghe, bật Caps Lock; hỗ trợ Caffeine chống tắt màn hình (`Tắt / 30p / 1h / ∞`), tự ẩn khi chơi game Fullscreen và Ghost Mode (`WDA_EXCLUDEFROMCAPTURE`).

### 3. Ngăn Tiện ích 5 Tab (`Apps | Share | Timer | Notes | Lịch Âm`)

<p align="center">
  <img src="assets/feature-share-handoff.svg" alt="Tab Share hợp nhất — AirClip QR Handoff, Quét OCR vùng màn hình, Đọc/Tạo QR Offline, Chấm màu, Pomodoro, Notes &amp; Lịch Âm" width="100%" />
</p>

- **Mở nhanh & Đưa lên Thanh (`Apps`):** Ghim ứng dụng cài sẵn từ Start Menu hoặc link web, bật/tắt nút **`Trên thanh`** để đưa các app hay dùng ra ngay thanh công cụ ngoài cùng.
- **Kệ File, AirClip, Quét OCR & Mã QR Offline (`Share`):**
  - **Kệ File (`Shelf`) + Kéo-thả ngược chuẩn OLE (`Dropover`):** Kéo file thả vào Island (hoặc `Ctrl+C` trong Explorer) để ghim tạm; giữ chuột **kéo ngược trực tiếp** (`DoDragDrop` + `CF_HDROP`) thả thẳng vào Zalo, Discord, trình duyệt hoặc thư mục bất kỳ.
  - **AirClip & Handoff 2 chiều qua QR (iPhone, iPad & Android):** Tạo mã QR Wi-Fi nội bộ kèm PIN 4 số để gửi nhận 2 chiều **Chữ Clipboard**, **Link Web** và **Ảnh / Video / File tới 250 MB** *(stream trực tiếp xuống ổ đĩa qua buffer 8 KB, không ngốn RAM)*.
  - **Quét Chữ Vùng Màn hình (`Screen OCR`):** Khoanh chọn vùng bất kỳ trên màn hình để trích xuất chữ Tiếng Việt, Tiếng Anh, Trung/Nhật/Hàn offline 100% bằng `Windows.Media.Ocr` và tự chép vào Clipboard.
  - **Quét Mã QR Màn hình (`V1–V10`) & Tạo Mã QR Tùy chỉnh Offline (`V1–V8`):** Khoanh vùng bất kỳ mã QR nào trên màn hình (hỗ trợ cả QR nền tối đảo màu) để giải mã tức thì, hoặc nhập link / mật khẩu Wi-Fi / văn bản ngay trong `Share` để tạo thẻ QR sắc nét (`tới 192 bytes`) không cần mạng.
  - **Lịch sử Clipboard (chỉ lưu RAM) & Chấm mã màu 9×9:** Lưu nhanh các đoạn văn bản vừa copy kèm kính lúp 9×9 pixel *(nhấn hoặc giữ chuột trái `~0.5 giây` để lấy mã `#HEX` / `rgb(...)`)*.
- **Đồng hồ Pomodoro (`Timer`) & Ghi chú Tiếng Việt Tức thì (`Notes`):** Hẹn giờ `15p / 25p / 45p` đếm ngược từng giây và ghim 6 ghi chú hỗ trợ gõ tiếng Việt **IMM32 trực tiếp** không bị hộp trắng IME che chữ.
- **Lịch Âm Việt Nam (`UTC+7`) & Đếm ngược `D-Day` (`Lịch`):** Thuật toán thiên văn Hồ Ngọc Đức thuần Rust 100% offline (đổi Dương ↔ Âm, Can Chi Ngày/Tháng/Năm, đánh dấu Mùng 1 & Rằm, lịch tháng 42 ô tương tác) tích hợp bộ đếm ngày mục tiêu `D-Day`.

### 4. Quanamic Studio, Mạng & Công cụ Lập trình viên (`536 × 412 DIP`)

<p align="center">
  <img src="assets/feature-studio-glass.svg" alt="Quanamic Studio — 4 Giao diện, Ma trận 10 Công cụ, Đóng cổng Localhost, Flush DNS, Tải Font &amp; Dọn rác 11 nhóm an toàn" width="100%" />
</p>

- **Bộ chuyển 4 Giao diện & Tùy biến Kính Lỏng `Dynamic`:** Đổi mượt giữa `Pearl Bento`, `TE Cơ khí`, `Velvet Rail` và `Dynamic` (bảng màu chủ đạo riêng cho `Dynamic`, độ mờ kính `0–36 px`, viền lăng kính, ánh sáng chuột, tông màu kính, chế độ Sáng/Tối/Tự động, độ dày viền và bo góc).
- **Bảng Công tắc 10 Nút Công cụ Nhanh:** Bật/tắt độc lập từng công cụ trên Island trong `Studio → Island` (`Caffeine`, `AirClip`, `Screen OCR`, `QR Scanner`, `Color Picker`, `Lịch`, `Alt+Space Cmd`, `Drawer`, `PC Boost`, `Audio Mixer`).
- **Quản lý Cổng Localhost Cho Dev & `Flush DNS · Ping` 1 Chạm:** Quét nhanh các cổng TCP đang lắng nghe (`3000`, `5173`, `8000`, `8080`... qua `GetExtendedTcpTable`) để đóng gọn server `node` / `vite` / `python` / `cargo` bị treo, hoặc xóa cache DNS Windows (`DnsFlushResolverCache`) kèm đo độ trễ mạng (`ms`) ngay tức thì.
- **Tải Font SIL OFL, PC Boost & Dọn Rác An toàn (11 Nhóm):** Tìm & tải Google Fonts hỗ trợ Tiếng Việt qua `IDWriteFactory5`, tối ưu RAM working-set 1 chạm, quản lý tiến trình & ứng dụng khởi động cùng Windows (`HKCU`), và quét dọn 11 nhóm file rác với danh sách kiểm tra/bỏ chọn từng file, chống tuyệt đối symlink/junction NTFS.
- **3 Ngôn ngữ tích hợp:** Tiếng Anh (`EN`), Tiếng Việt (`VI`) và Tiếng Trung (`中文`).

---

## Hiệu năng & Tài nguyên

| Chỉ số | Mục tiêu / Thực đo |
|---|---|
| **Dung lượng file chạy (`quanamic.exe`)** | `~1.15 MB` (`opt-level = "z"`, fat LTO, strip, 1 file `.exe` độc lập) |
| **CPU khi nhàn rỗi (Idle)** | `0.0%` (`MsgWaitForMultipleObjectsEx(INFINITE)`) |
| **RAM sử dụng (Working Set)** | `~11–14 MB` (cache GPU brush, 0 cấp phát mỗi khung hình, tự dọn GPU/RAM khi nghỉ) |
| **Thư viện ngoài (`Cargo.toml`)** | Chỉ đúng `serde`, `serde_json`, `windows-core`, `windows` |

---

## Kiến trúc Dự án

```text
src-tauri/src/
├── main.rs               # Vòng lặp Win32, Raw Input, IMM32 IME, phím nóng Alt+Space, điều phối WM_APP_*
├── core/                 # AppConfig, đa ngôn ngữ EN/VI/ZH, tối ưu RAM/Hz, khay hệ thống
├── graphics/             # Direct3D 11 / Direct2D 1.1 / DirectWrite, cache icon GPU & kính mờ Composition
├── services/             # SMTC, LRCLIB, CoreAudio + App Mixer, thời tiết Open-Meteo,
│   ├── airclip.rs        # Máy chủ HTTP LAN Handoff theo nhu cầu + xác thực PIN
│   ├── dev_ocr.rs        # Quét chữ vùng màn hình Windows.Media.Ocr & quản lý cổng TCP localhost
│   ├── power_suite.rs    # Lịch Âm UTC+7, D-Day, máy tính Alt+Space, giải mã/tạo QR V1-V10, độ sáng DDC/CI, HICON
│   └── ...               # Lắng nghe thông báo kèm logo thương hiệu, Font SIL OFL, Shelf/OLE, âm thanh
├── cleaner/              # Bộ kiểm định an toàn, quét 11 nhóm cache, PC Boost, End Task, Startup
└── ui/                   # Giao diện Direct2D 4 phong cách, thanh Dock/Bento tự mở rộng & icon vector hình học
```

---

## Tự Build từ Mã nguồn

### Yêu cầu
- Windows 10 (1903+) hoặc Windows 11 (64-bit)
- [Rust stable toolchain](https://rustup.rs/) với MSVC (`x86_64-pc-windows-msvc`)

### Lệnh Build & Kiểm thử

```powershell
# Chạy toàn bộ 35 bài test (unit, integration & bảo mật)
cargo test --manifest-path src-tauri/Cargo.toml

# Build file thực thi release tối ưu dung lượng (~1.15 MB)
cargo build --release --manifest-path src-tauri/Cargo.toml

# File kết quả:
# src-tauri\target\release\quanamic.exe
```

---

## Quyền riêng tư & Bảo mật

Quanamic hoạt động **ưu tiên cục bộ (local-first)**, không thu thập dữ liệu, không telemetry, không yêu cầu tài khoản. Các tính năng Quét OCR, Quét/Tạo mã QR, Lịch Âm, Độ sáng màn hình và Quản lý cổng Dev chạy **offline 100% ngay trên máy**. Tính năng AirClip chỉ mở mạng Wi-Fi nội bộ khi bạn chủ động bấm **Chia sẻ** và được bảo vệ bằng mã PIN 4 số riêng từng phiên. Xem chi tiết tại [PRIVACY.md](PRIVACY.md).

---

## Tác giả & Giấy phép

- **Tác giả:** **tmq3007** (`tmq3007@gmail.com`) — [github.com/tmq3007/quanamic](https://github.com/tmq3007/quanamic)
- **Giấy phép:** [GNU General Public License v3.0](LICENSE)

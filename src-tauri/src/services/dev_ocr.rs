// Quanamic — On-Demand Local Dev Port Scanner (Win32 IP Helper) & Native Screen OCR (Windows.Media.Ocr)
//
// Zero third-party crates, 0.00% idle CPU:
// - Dev Ports: queries `GetExtendedTcpTable` only when requested in Studio -> Processes.
// - Screen OCR: captures user-selected rectangle via GDI BitBlt and runs offline Windows 10/11 WinRT OCR.

use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Foundation::{CloseHandle, COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, EndPaint, FillRect, FrameRect, GetDC, GetDIBits, InvalidateRect, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows::Win32::Networking::WinSock::AF_INET;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::GetModuleBaseNameW;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetSystemMetrics, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW,
    SetForegroundWindow, SetLayeredWindowAttributes, ShowWindow, TranslateMessage, IDC_CROSS,
    LWA_ALPHA, LWA_COLORKEY, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_SHOW, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListeningPort {
    pub port: u16,
    pub pid: u32,
    pub process_name: String,
    pub local_addr: String,
}

fn process_name_by_pid(pid: u32) -> String {
    if pid == 0 || pid == 4 {
        return "System".to_string();
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) else {
            return format!("PID {pid}");
        };
        let mut buf = [0u16; 260];
        let len = GetModuleBaseNameW(h, None, &mut buf);
        let _ = CloseHandle(h);
        if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            format!("PID {pid}")
        }
    }
}

/// Scans active IPv4 TCP listening ports on demand via Win32 `GetExtendedTcpTable`.
/// Filters out System PIDs (0/4) and deduplicates by `(port, pid)`.
pub fn scan_listening_tcp_ports() -> Vec<ListeningPort> {
    let mut size: u32 = 0;
    unsafe {
        let _ = GetExtendedTcpTable(
            None,
            &mut size,
            true,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
    }
    if size == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; size as usize + 128];
    let mut buf_len = buf.len() as u32;
    let status = unsafe {
        GetExtendedTcpTable(
            Some(buf.as_mut_ptr() as *mut c_void),
            &mut buf_len,
            true,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    };
    if status != 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut seen: HashSet<(u16, u32)> = HashSet::new();

    unsafe {
        let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
        let count = table.dwNumEntries as usize;
        let rows_ptr = table.table.as_ptr();
        for i in 0..count {
            let row: MIB_TCPROW_OWNER_PID = *rows_ptr.add(i);
            let pid = row.dwOwningPid;
            if pid == 0 || pid == 4 {
                continue;
            }
            // Port is stored in network byte order in the low 16 bits
            let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
            if port < 80 || !seen.insert((port, pid)) {
                continue;
            }
            let ip_bytes = row.dwLocalAddr.to_ne_bytes();
            let local_addr = format!(
                "{}.{}.{}.{}",
                ip_bytes[0], ip_bytes[1], ip_bytes[2], ip_bytes[3]
            );
            let process_name = process_name_by_pid(pid);
            out.push(ListeningPort {
                port,
                pid,
                process_name,
                local_addr,
            });
        }
    }

    // Prioritize common dev ports first, then ascending port number
    out.sort_by_key(|p| {
        let dev_prio = matches!(
            p.port,
            80 | 443 | 3000..=3999 | 4000..=4999 | 5000..=5999 | 8000..=8999 | 9000..=9999 | 47821
        );
        (!dev_prio, p.port)
    });
    out.truncate(16);
    out
}

/// Captures a physical screen rectangle into tightly packed top-down BGRA8 pixels.
pub fn capture_screen_region_bgra(x1: i32, y1: i32, x2: i32, y2: i32) -> Option<(u32, u32, Vec<u8>)> {
    let left = x1.min(x2);
    let top = y1.min(y2);
    let w = (x1 - x2).abs().clamp(16, 2400) as u32;
    let h = (y1 - y2).abs().clamp(16, 1400) as u32;

    unsafe {
        let hdc_screen = GetDC(HWND(std::ptr::null_mut()));
        if hdc_screen.is_invalid() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(HWND(std::ptr::null_mut()), hdc_screen);
            return None;
        }
        let hbm = CreateCompatibleBitmap(hdc_screen, w as i32, h as i32);
        if hbm.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(HWND(std::ptr::null_mut()), hdc_screen);
            return None;
        }
        let old = SelectObject(hdc_mem, hbm);
        let blt_ok = BitBlt(
            hdc_mem,
            0,
            0,
            w as i32,
            h as i32,
            hdc_screen,
            left,
            top,
            SRCCOPY,
        )
        .is_ok();

        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let got = if blt_ok {
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                h,
                Some(pixels.as_mut_ptr() as *mut c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(HWND(std::ptr::null_mut()), hdc_screen);

        if got == 0 {
            return None;
        }
        // Force opaque alpha so Windows.Media.Ocr reads every pixel cleanly
        for px in pixels.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Some((w, h, pixels))
    }
}

/// Runs native offline Windows 10/11 OCR (`Windows.Media.Ocr`) on a BGRA8 image buffer.
pub fn run_windows_ocr_bgra(w: u32, h: u32, bgra: &[u8]) -> Result<String, String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|e| format!("Windows OCR unavailable: {e}"))?;

    let stream = InMemoryRandomAccessStream::new().map_err(|e| e.to_string())?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(|e| e.to_string())?;
    writer.WriteBytes(bgra).map_err(|e| e.to_string())?;
    let ibuf = writer.DetachBuffer().map_err(|e| e.to_string())?;

    let bmp = SoftwareBitmap::CreateCopyFromBuffer(
        &ibuf,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
    )
    .map_err(|e| format!("SoftwareBitmap failed: {e}"))?;

    let res = engine
        .RecognizeAsync(&bmp)
        .map_err(|e| format!("OCR start failed: {e}"))?
        .get()
        .map_err(|e| format!("OCR failed: {e}"))?;

    let text = res.Text().map_err(|e| e.to_string())?.to_string();
    Ok(text.trim().to_string())
}

#[derive(Default)]
struct SnipOverlayState {
    origin_x: i32,
    origin_y: i32,
    dragging: bool,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    selected: Option<(i32, i32, i32, i32)>,
}

thread_local! {
    static SNIP_STATE: std::cell::RefCell<SnipOverlayState> =
        std::cell::RefCell::new(SnipOverlayState::default());
}

unsafe extern "system" fn ocr_overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const CHROMA_KEY: u32 = 0x00FF_00FF; // Magenta -> 100% transparent hole over dragged text!
    match msg {
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            SNIP_STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.dragging = true;
                st.start_x = pt.x;
                st.start_y = pt.y;
                st.cur_x = pt.x;
                st.cur_y = pt.y;
            });
            SetCapture(hwnd);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut changed = false;
            SNIP_STATE.with(|s| {
                let mut st = s.borrow_mut();
                if st.dragging {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    if pt.x != st.cur_x || pt.y != st.cur_y {
                        st.cur_x = pt.x;
                        st.cur_y = pt.y;
                        changed = true;
                    }
                }
            });
            if changed {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            SNIP_STATE.with(|s| {
                let mut st = s.borrow_mut();
                if st.dragging {
                    st.dragging = false;
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    st.cur_x = pt.x;
                    st.cur_y = pt.y;
                    if (st.cur_x - st.start_x).abs() >= 12 && (st.cur_y - st.start_y).abs() >= 12 {
                        st.selected = Some((st.start_x, st.start_y, st.cur_x, st.cur_y));
                    }
                }
            });
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let _ = ReleaseCapture();
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                let _ = ReleaseCapture();
                let _ = DestroyWindow(hwnd);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let bg_brush = CreateSolidBrush(COLORREF(0x0016_0E0A)); // subtle dark scrim
            FillRect(hdc, &ps.rcPaint, bg_brush);
            let _ = DeleteObject(bg_brush);

            SNIP_STATE.with(|s| {
                let st = s.borrow();
                if st.dragging {
                    let l = st.start_x.min(st.cur_x) - st.origin_x;
                    let t = st.start_y.min(st.cur_y) - st.origin_y;
                    let r = st.start_x.max(st.cur_x) - st.origin_x;
                    let b = st.start_y.max(st.cur_y) - st.origin_y;
                    let sel = RECT {
                        left: l,
                        top: t,
                        right: r,
                        bottom: b,
                    };
                    // Transparent cutout so text under cursor is 100% crisp & undimmed
                    let hole = CreateSolidBrush(COLORREF(CHROMA_KEY));
                    FillRect(hdc, &sel, hole);
                    let _ = DeleteObject(hole);

                    // Crisp 2px cyan selection border (#38BDF8 -> BGR 0x00F8BD38)
                    let border = CreateSolidBrush(COLORREF(0x00F8_BD38));
                    FrameRect(hdc, &sel, border);
                    let inner = RECT {
                        left: l + 1,
                        top: t + 1,
                        right: (r - 1).max(l + 1),
                        bottom: (b - 1).max(t + 1),
                    };
                    FrameRect(hdc, &inner, border);
                    let _ = DeleteObject(border);
                }
            });

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn run_snip_overlay_dialog() -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cls_name = windows::core::w!("QuanamicOcrSnipOverlay");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(ocr_overlay_wnd_proc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: cls_name,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

        SNIP_STATE.with(|s| {
            *s.borrow_mut() = SnipOverlayState {
                origin_x: vx,
                origin_y: vy,
                ..Default::default()
            };
        });

        let ov_res = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            cls_name,
            windows::core::w!(""),
            WS_POPUP,
            vx,
            vy,
            vw,
            vh,
            None,
            None,
            hinst,
            None,
        );
        if let Ok(ov_hwnd) = ov_res {
            let _ = SetLayeredWindowAttributes(
                ov_hwnd,
                COLORREF(0x00FF_00FF),
                82,
                LWA_COLORKEY | LWA_ALPHA,
            );
            let _ = ShowWindow(ov_hwnd, SW_SHOW);
            let _ = SetForegroundWindow(ov_hwnd);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        SNIP_STATE.with(|s| s.borrow().selected)
    }
}

/// Launches a transient click-and-drag crosshair overlay on a 256 KB worker thread,
/// captures the dragged rectangle cleanly after closing the overlay, runs Windows OCR,
/// and notifies `hwnd` via `wm_notify`. Zero idle CPU / RAM after completion.
pub fn spawn_interactive_ocr_snip(
    result_slot: Arc<Mutex<Option<Result<String, String>>>>,
    hwnd: HWND,
    wm_notify: u32,
) {
    let hwnd_raw = hwnd.0 as isize;
    let _ = std::thread::Builder::new()
        .name("quanamic-ocr-snip".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            let selected = run_snip_overlay_dialog();

            let outcome = if let Some((x1, y1, x2, y2)) = selected {
                // Give DWM 35ms to remove the overlay completely before BitBlt capture
                std::thread::sleep(std::time::Duration::from_millis(35));
                match capture_screen_region_bgra(x1, y1, x2, y2) {
                    Some((w, h, pixels)) => Some(run_windows_ocr_bgra(w, h, &pixels)),
                    None => Some(Err("Screen capture failed".to_string())),
                }
            } else {
                None // User cancelled with Esc / Right-Click
            };

            if let Ok(mut g) = result_slot.lock() {
                *g = outcome;
            }
            if hwnd_raw != 0 {
                unsafe {
                    let _ = PostMessageW(HWND(hwnd_raw as *mut _), wm_notify, WPARAM(0), LPARAM(0));
                }
            }
        });
}

/// Launches the same click-and-drag region overlay to decode any QR code on screen offline!
pub fn spawn_interactive_qr_snip(
    result_slot: Arc<Mutex<Option<Result<String, String>>>>,
    hwnd: HWND,
    wm_notify: u32,
) {
    let hwnd_raw = hwnd.0 as isize;
    let _ = std::thread::Builder::new()
        .name("quanamic-qr-snip".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            let selected = run_snip_overlay_dialog();

            let outcome = if let Some((x1, y1, x2, y2)) = selected {
                std::thread::sleep(std::time::Duration::from_millis(35));
                match capture_screen_region_bgra(x1, y1, x2, y2) {
                    Some((w, h, pixels)) => {
                        Some(crate::services::power_suite::decode_qr_from_bgra(w, h, &pixels))
                    }
                    None => Some(Err("Screen capture failed".to_string())),
                }
            } else {
                None
            };

            if let Ok(mut g) = result_slot.lock() {
                *g = outcome;
            }
            if hwnd_raw != 0 {
                unsafe {
                    let _ = PostMessageW(HWND(hwnd_raw as *mut _), wm_notify, WPARAM(0), LPARAM(0));
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_scan_listening_tcp_ports_runs_safely_and_skips_system_pids() {
        let ports = scan_listening_tcp_ports();
        for p in &ports {
            assert!(p.pid != 0 && p.pid != 4);
            assert!(p.port >= 80);
            assert!(!p.process_name.is_empty());
        }
    }

    #[test]
    fn unit_ocr_blank_bitmap_does_not_crash() {
        // 32×32 solid white BGRA8 buffer — should return Ok("") cleanly on Windows 10/11
        let buf = vec![255u8; 32 * 32 * 4];
        let res = run_windows_ocr_bgra(32, 32, &buf);
        if let Ok(text) = res {
            assert!(text.is_empty());
        }
    }
}

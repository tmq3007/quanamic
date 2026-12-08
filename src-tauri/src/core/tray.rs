use crate::core::i18n::{self, Lang};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, GetSystemMetrics,
    LoadIconW, LoadImageW, PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON,
    IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, MF_SEPARATOR, MF_STRING, SM_CXSMICON,
    SM_CYSMICON, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_NULL,
};

pub const CMD_TOGGLE_VISIBLE: u32 = 1001;
pub const CMD_OPEN_STUDIO: u32 = 1002;
pub const CMD_OPEN_CLEANER: u32 = 1003;
pub const CMD_QUIT: u32 = 1004;

static MENU_OPEN: AtomicBool = AtomicBool::new(false);

/// Shows the system tray context menu OUTSIDE any `APP_CTX` RefCell borrow.
/// `TrackPopupMenu` runs a blocking Win32 modal loop that re-enters `wnd_proc` on
/// `WM_INPUT`, `WM_TIMER`, `EVENT_SYSTEM_FOREGROUND`, and outside clicks — holding a
/// `RefCell` borrow across it causes an instant `BorrowMutError` abort!
pub fn show_context_menu(hwnd: HWND, lang: Lang) {
    if MENU_OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    let s = i18n::tr(lang);
    let to_w = |txt: &str| -> Vec<u16> { txt.encode_utf16().chain(std::iter::once(0)).collect() };
    let w_toggle = to_w(s.tray_toggle);
    let w_studio = to_w(s.tray_studio);
    let w_cleaner = to_w(s.tray_cleaner);
    let w_quit = to_w(s.tray_quit);
    unsafe {
        if let Ok(menu) = CreatePopupMenu() {
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_TOGGLE_VISIBLE as usize,
                PCWSTR(w_toggle.as_ptr()),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_OPEN_STUDIO as usize,
                PCWSTR(w_studio.as_ptr()),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_OPEN_CLEANER as usize,
                PCWSTR(w_cleaner.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT as usize, PCWSTR(w_quit.as_ptr()));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                None,
            );
            // Microsoft KB135788: force task switch / clean dismiss on next tray interaction
            let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
        }
    }
    MENU_OPEN.store(false, Ordering::Release);
}

pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    owns_icon: bool,
    added: bool,
}

/// Loads the tray icon directly from Win32 PE resource ID 1 (embedded by build.rs),
/// eliminating a duplicate 74 KB `include_bytes!("../icons/icon.ico")` copy in the binary!
fn load_resource_icon() -> (HICON, bool) {
    unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            let cx = GetSystemMetrics(SM_CXSMICON).max(16);
            let cy = GetSystemMetrics(SM_CYSMICON).max(16);
            // MAKEINTRESOURCEW(1) intentionally passes integer resource ID 1 as a PCWSTR pointer
            #[allow(clippy::manual_dangling_ptr)]
            if let Ok(handle) = LoadImageW(
                hinst,
                PCWSTR(1usize as *const u16),
                IMAGE_ICON,
                cx,
                cy,
                LR_DEFAULTCOLOR,
            ) {
                let hicon = HICON(handle.0);
                if !hicon.is_invalid() {
                    return (hicon, true);
                }
            }
        }
        let fallback = LoadIconW(None, IDI_APPLICATION).unwrap_or_default();
        (fallback, false)
    }
}

impl TrayIcon {
    pub fn new(hwnd: HWND, callback_msg: u32) -> Self {
        let (hicon, owns_icon) = load_resource_icon();
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: callback_msg,
            hIcon: hicon,
            ..Default::default()
        };
        let tip = "Quanamic";
        for (i, ch) in tip.encode_utf16().take(127).enumerate() {
            nid.szTip[i] = ch;
        }
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        Self {
            hwnd,
            hicon,
            owns_icon,
            added,
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            if self.added {
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: 1,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            if self.owns_icon && !self.hicon.is_invalid() {
                let _ = DestroyIcon(self.hicon);
            }
        }
    }
}

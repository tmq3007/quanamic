use std::fs;
use std::path::Path;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, POINT};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, DROPFILES, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{ChangeWindowMessageFilterEx, MSGFLT_ALLOW};

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

pub const MAX_CLIPBOARD_ITEMS: usize = 8;
pub const MAX_SHELF_ITEMS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfItem {
    pub path: String,
    pub name: String,
    pub size_label: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Default)]
pub struct FileShelf {
    pub items: Vec<ShelfItem>,
}

impl FileShelf {
    pub fn add_path(&mut self, path: String) {
        let trimmed = path.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.items.retain(|it| !it.path.eq_ignore_ascii_case(&trimmed));
        let p = Path::new(&trimmed);
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| trimmed.clone());
        let meta = fs::metadata(p).ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size_label = if is_dir {
            "Folder".to_string()
        } else if let Some(m) = meta {
            format_bytes_short(m.len())
        } else {
            String::new()
        };
        self.items.insert(
            0,
            ShelfItem {
                path: trimmed,
                name,
                size_label,
                is_dir,
            },
        );
        self.items.truncate(MAX_SHELF_ITEMS);
    }

    pub fn remove_at(&mut self, idx: usize) {
        if idx < self.items.len() {
            self.items.remove(idx);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[derive(Debug, Clone, Default)]
pub struct ClipboardHistory {
    pub items: Vec<String>,
}

impl ClipboardHistory {
    pub fn push(&mut self, raw: String) -> bool {
        let cleaned = raw.replace('\r', "").trim().to_string();
        if cleaned.is_empty() {
            return false;
        }
        let capped: String = if cleaned.chars().count() > 240 {
            cleaned.chars().take(240).collect()
        } else {
            cleaned
        };
        if self.items.first().map(|s| s == &capped).unwrap_or(false) {
            return false;
        }
        self.items.retain(|s| s != &capped);
        self.items.insert(0, capped);
        self.items.truncate(MAX_CLIPBOARD_ITEMS);
        true
    }

    pub fn remove_at(&mut self, idx: usize) {
        if idx < self.items.len() {
            self.items.remove(idx);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

pub fn format_bytes_short(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", (bytes + 512) / 1024)
    } else {
        format!("{bytes} B")
    }
}

pub fn enable_file_drop(hwnd: HWND) {
    unsafe {
        DragAcceptFiles(hwnd, true);
        // Allow drag-and-drop messages across UIPI boundaries (WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA)
        let _ = ChangeWindowMessageFilterEx(hwnd, 0x0233, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(hwnd, 0x004A, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(hwnd, 0x0049, MSGFLT_ALLOW, None);
    }
}

pub fn read_clipboard_files() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return out;
        }
        if let Ok(handle) = GetClipboardData(CF_HDROP) {
            let hdrop = HDROP(handle.0);
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            let limit = (count as usize).min(MAX_SHELF_ITEMS);
            for i in 0..limit {
                let len = DragQueryFileW(hdrop, i as u32, None);
                if len == 0 || len > 1024 {
                    continue;
                }
                let mut buf = vec![0u16; len as usize + 1];
                let copied = DragQueryFileW(hdrop, i as u32, Some(&mut buf));
                if copied > 0 {
                    let path = String::from_utf16_lossy(&buf[..copied as usize]);
                    if !path.trim().is_empty() {
                        out.push(path);
                    }
                }
            }
        }
        let _ = CloseClipboard();
    }
    out
}

pub fn extract_dropped_paths(hdrop: HDROP) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
        let limit = (count as usize).min(MAX_SHELF_ITEMS);
        for i in 0..limit {
            let len = DragQueryFileW(hdrop, i as u32, None);
            if len == 0 || len > 1024 {
                continue;
            }
            let mut buf = vec![0u16; len as usize + 1];
            let copied = DragQueryFileW(hdrop, i as u32, Some(&mut buf));
            if copied > 0 {
                let path = String::from_utf16_lossy(&buf[..copied as usize]);
                if !path.trim().is_empty() {
                    out.push(path);
                }
            }
        }
        DragFinish(hdrop);
    }
    out
}

pub fn register_clipboard_listener(hwnd: HWND) {
    unsafe {
        let _ = AddClipboardFormatListener(hwnd);
    }
}

fn open_clipboard_retry(hwnd: HWND) -> bool {
    for _ in 0..4 {
        if unsafe { OpenClipboard(hwnd).is_ok() } {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    false
}

pub fn read_clipboard_text() -> Option<String> {
    if !open_clipboard_retry(HWND::default()) {
        return None;
    }
    unsafe {
        let mut result = None;
        if let Ok(handle) = GetClipboardData(CF_UNICODETEXT) {
            let hglobal = HGLOBAL(handle.0);
            let ptr = GlobalLock(hglobal) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while len < 1024 && *ptr.add(len) != 0 {
                    len += 1;
                }
                if len > 0 {
                    let slice = std::slice::from_raw_parts(ptr, len);
                    result = Some(String::from_utf16_lossy(slice));
                }
                let _ = GlobalUnlock(hglobal);
            }
        }
        let _ = CloseClipboard();
        result
    }
}

pub fn write_clipboard_text(hwnd: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    if !open_clipboard_retry(hwnd) {
        return false;
    }
    unsafe {
        let _ = EmptyClipboard();
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            let dst = GlobalLock(hmem) as *mut u16;
            if !dst.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
                let _ = GlobalUnlock(hmem);
                SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)).is_ok()
            } else {
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

/// Copies a file path as Windows `CF_HDROP` so pressing Ctrl+V in Explorer, Zalo,
/// Messenger, Discord, or Chrome pastes the actual file directly!
pub fn write_clipboard_file_drop(hwnd: HWND, path: &str) -> bool {
    let wide: Vec<u16> = path
        .encode_utf16()
        .chain([0u16, 0u16]) // double null terminator required by DROPFILES
        .collect();
    let header_sz = std::mem::size_of::<DROPFILES>();
    let total_bytes = header_sz + wide.len() * std::mem::size_of::<u16>();
    if !open_clipboard_retry(hwnd) {
        return false;
    }
    unsafe {
        let _ = EmptyClipboard();
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total_bytes) {
            let ptr = GlobalLock(hmem) as *mut u8;
            if !ptr.is_null() {
                let df = DROPFILES {
                    pFiles: header_sz as u32,
                    pt: POINT { x: 0, y: 0 },
                    fNC: false.into(),
                    fWide: true.into(),
                };
                std::ptr::write(ptr as *mut DROPFILES, df);
                std::ptr::copy_nonoverlapping(
                    wide.as_ptr(),
                    ptr.add(header_sz) as *mut u16,
                    wide.len(),
                );
                let _ = GlobalUnlock(hmem);
                SetClipboardData(CF_HDROP, HANDLE(hmem.0)).is_ok()
            } else {
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_clipboard_history_dedup_and_cap() {
        let mut h = ClipboardHistory::default();
        assert!(!h.push("   ".to_string()));
        for i in 0..12 {
            assert!(h.push(format!("clip-{i}")));
        }
        assert_eq!(h.items.len(), MAX_CLIPBOARD_ITEMS);
        assert_eq!(h.items[0], "clip-11");
        // Pushing existing item moves it to top without duplicate
        assert!(h.push("clip-5".to_string()));
        assert_eq!(h.items[0], "clip-5");
        assert_eq!(h.items.len(), MAX_CLIPBOARD_ITEMS);
        h.remove_at(0);
        assert_eq!(h.items[0], "clip-11");
        h.clear();
        assert!(h.items.is_empty());
    }

    #[test]
    fn unit_file_shelf_dedup_and_remove() {
        let mut shelf = FileShelf::default();
        shelf.add_path("C:\\Temp\\report.pdf".to_string());
        shelf.add_path("C:\\Temp\\photo.png".to_string());
        shelf.add_path("C:\\Temp\\report.pdf".to_string());
        assert_eq!(shelf.items.len(), 2);
        assert_eq!(shelf.items[0].name, "report.pdf");
        assert_eq!(shelf.items[1].name, "photo.png");
        shelf.remove_at(0);
        assert_eq!(shelf.items.len(), 1);
        assert_eq!(shelf.items[0].name, "photo.png");
    }
}

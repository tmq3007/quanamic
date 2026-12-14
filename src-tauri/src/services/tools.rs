use std::fs;
use std::path::Path;
use windows::core::{implement, Error, Result as WinResult};
use windows::Win32::Foundation::{
    BOOL, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, DV_E_FORMATETC,
    E_NOTIMPL, HANDLE, HGLOBAL, HWND, POINT, S_FALSE, S_OK,
};
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::System::Com::{
    IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, DVASPECT_CONTENT,
    FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK,
};
use windows::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, DROPFILES, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, GetCursorPos, MSGFLT_ALLOW,
};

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
                while len < 32_768 && *ptr.add(len) != 0 {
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

#[derive(Debug, Clone)]
pub struct ColorSample {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub hex: String,
    pub rgb: String,
    /// 9x9 screen pixels around cursor packed as 0xRRGGBB for Direct2D loupe preview.
    pub grid: [u32; 81],
}

pub fn format_hex_rgb(r: u8, g: u8, b: u8) -> (String, String) {
    (
        format!("#{r:02X}{g:02X}{b:02X}"),
        format!("rgb({r}, {g}, {b})"),
    )
}

/// Samples a 9x9 pixel neighborhood around the cursor and releases the screen HDC immediately.
pub fn sample_screen_color_at_cursor() -> Option<ColorSample> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_err() {
            return None;
        }
        let hdc = GetDC(HWND::default());
        if hdc.is_invalid() {
            return None;
        }
        let mut grid = [0u32; 81];
        for dy in -4..=4i32 {
            for dx in -4..=4i32 {
                let c = GetPixel(hdc, pt.x + dx, pt.y + dy).0;
                let r = (c & 0xFF) as u32;
                let g = ((c >> 8) & 0xFF) as u32;
                let b = ((c >> 16) & 0xFF) as u32;
                grid[((dy + 4) * 9 + (dx + 4)) as usize] = (r << 16) | (g << 8) | b;
            }
        }
        let _ = ReleaseDC(HWND::default(), hdc);
        let center = grid[40];
        let r = ((center >> 16) & 0xFF) as u8;
        let g = ((center >> 8) & 0xFF) as u8;
        let b = (center & 0xFF) as u8;
        let (hex, rgb) = format_hex_rgb(r, g, b);
        Some(ColorSample {
            r,
            g,
            b,
            hex,
            rgb,
            grid,
        })
    }
}

/// Toggles Windows Caffeine mode via a single kernel syscall (`SetThreadExecutionState`).
/// 0.00% CPU, 0 bytes RAM!
pub fn set_caffeine_mode(active: bool) {
    unsafe {
        let flags = if active {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        let _ = SetThreadExecutionState(flags);
    }
}

fn build_hdrop_global(paths: &[String]) -> Option<HGLOBAL> {
    if paths.is_empty() {
        return None;
    }
    let mut wide: Vec<u16> = Vec::new();
    for p in paths {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            wide.extend(trimmed.encode_utf16());
            wide.push(0);
        }
    }
    if wide.is_empty() {
        return None;
    }
    wide.push(0); // final double-null terminator
    let header_sz = std::mem::size_of::<DROPFILES>();
    let total_bytes = header_sz + wide.len() * std::mem::size_of::<u16>();
    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE, total_bytes).ok()?;
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            return None;
        }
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
        Some(hmem)
    }
}

#[implement(IDropSource)]
struct ShelfDropSource;

impl IDropSource_Impl for ShelfDropSource_Impl {
    fn QueryContinueDrag(&self, fescapepressed: BOOL, grfkeystate: MODIFIERKEYS_FLAGS) -> windows::core::HRESULT {
        if fescapepressed.as_bool() {
            DRAGDROP_S_CANCEL
        } else if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> windows::core::HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

#[implement(IDataObject)]
struct ShelfDataObject {
    paths: Vec<String>,
}

impl ShelfDataObject {
    fn matches_hdrop(fmt: *const FORMATETC) -> bool {
        if fmt.is_null() {
            return false;
        }
        unsafe {
            let f = &*fmt;
            f.cfFormat == CF_HDROP as u16
                && (f.tymed & (TYMED_HGLOBAL.0 as u32)) != 0
                && f.dwAspect == DVASPECT_CONTENT.0
        }
    }
}

impl IDataObject_Impl for ShelfDataObject_Impl {
    fn GetData(&self, pformatetcin: *const FORMATETC) -> WinResult<STGMEDIUM> {
        if !ShelfDataObject::matches_hdrop(pformatetcin) {
            return Err(Error::from(DV_E_FORMATETC));
        }
        let hmem = build_hdrop_global(&self.paths).ok_or_else(|| Error::from(DV_E_FORMATETC))?;
        Ok(STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: hmem },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        })
    }

    fn GetDataHere(&self, _pformatetcin: *const FORMATETC, _pmedium: *mut STGMEDIUM) -> WinResult<()> {
        Err(Error::from(E_NOTIMPL))
    }

    fn QueryGetData(&self, pformatetcin: *const FORMATETC) -> windows::core::HRESULT {
        if ShelfDataObject::matches_hdrop(pformatetcin) {
            S_OK
        } else {
            DV_E_FORMATETC
        }
    }

    fn GetCanonicalFormatEtc(
        &self,
        _pformatectin: *const FORMATETC,
        pformatetcout: *mut FORMATETC,
    ) -> windows::core::HRESULT {
        if !pformatetcout.is_null() {
            unsafe {
                (*pformatetcout).ptd = std::ptr::null_mut();
            }
        }
        S_FALSE
    }

    fn SetData(
        &self,
        _pformatetc: *const FORMATETC,
        _pmedium: *const STGMEDIUM,
        _frelease: BOOL,
    ) -> WinResult<()> {
        Err(Error::from(E_NOTIMPL))
    }

    fn EnumFormatEtc(&self, _dwdirection: u32) -> WinResult<IEnumFORMATETC> {
        Err(Error::from(E_NOTIMPL))
    }

    fn DAdvise(
        &self,
        _pformatetc: *const FORMATETC,
        _advf: u32,
        _padvsink: Option<&IAdviseSink>,
    ) -> WinResult<u32> {
        Err(Error::from(E_NOTIMPL))
    }

    fn DUnadvise(&self, _dwconnection: u32) -> WinResult<()> {
        Err(Error::from(E_NOTIMPL))
    }

    fn EnumDAdvise(&self) -> WinResult<IEnumSTATDATA> {
        Err(Error::from(E_NOTIMPL))
    }
}

/// Initiates native Windows OLE Drag-Out (`DoDragDrop` + `CF_HDROP`) for 1 or multiple files
/// so the user can drop directly into Zalo, Discord, Chrome, or Explorer.
pub fn start_file_drag_out(paths: &[String]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let data_obj: IDataObject = ShelfDataObject {
        paths: paths.to_vec(),
    }
    .into();
    let drop_src: IDropSource = ShelfDropSource.into();
    let mut effect = DROPEFFECT(0);
    unsafe {
        let hr = DoDragDrop(
            &data_obj,
            &drop_src,
            DROPEFFECT_COPY | DROPEFFECT_LINK,
            &mut effect,
        );
        hr == DRAGDROP_S_DROP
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

    #[test]
    fn unit_color_picker_hex_rgb_format() {
        let (hex, rgb) = format_hex_rgb(56, 189, 248);
        assert_eq!(hex, "#38BDF8");
        assert_eq!(rgb, "rgb(56, 189, 248)");
    }
}

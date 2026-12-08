use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Debug, Clone, Copy)]
pub struct FontSpec {
    pub id: &'static str,
    pub file_name: Option<&'static str>,
    pub raw_github_path: Option<&'static str>,
    pub size_kb: u32,
    pub vietnamese_ready: bool,
}

impl FontSpec {
    pub const fn is_system(&self) -> bool {
        self.raw_github_path.is_none()
    }
}

pub const FONT_CATALOG: &[FontSpec] = &[
    FontSpec {
        id: "Segoe UI Variable Text",
        file_name: None,
        raw_github_path: None,
        size_kb: 0,
        vietnamese_ready: true,
    },
    FontSpec {
        id: "Inter",
        file_name: Some("Inter.ttf"),
        raw_github_path: Some("/google/fonts/main/ofl/inter/Inter%5Bopsz%2Cwght%5D.ttf"),
        size_kb: 856,
        vietnamese_ready: true,
    },
    FontSpec {
        id: "Plus Jakarta Sans",
        file_name: Some("PlusJakartaSans.ttf"),
        raw_github_path: Some("/google/fonts/main/ofl/plusjakartasans/PlusJakartaSans%5Bwght%5D.ttf"),
        size_kb: 172,
        vietnamese_ready: true,
    },
    FontSpec {
        id: "Be Vietnam Pro",
        file_name: Some("BeVietnamPro.ttf"),
        raw_github_path: Some("/google/fonts/main/ofl/bevietnampro/BeVietnamPro-Medium.ttf"),
        size_kb: 133,
        vietnamese_ready: true,
    },
    FontSpec {
        id: "Manrope",
        file_name: Some("Manrope.ttf"),
        raw_github_path: Some("/google/fonts/main/ofl/manrope/Manrope%5Bwght%5D.ttf"),
        size_kb: 161,
        vietnamese_ready: true,
    },
    FontSpec {
        id: "Lexend",
        file_name: Some("Lexend.ttf"),
        raw_github_path: Some("/google/fonts/main/ofl/lexend/Lexend%5Bwght%5D.ttf"),
        size_kb: 172,
        vietnamese_ready: true,
    },
    FontSpec {
        id: "Outfit",
        file_name: Some("Outfit.ttf"),
        raw_github_path: Some("/google/fonts/main/ofl/outfit/Outfit%5Bwght%5D.ttf"),
        size_kb: 108,
        vietnamese_ready: false,
    },
    FontSpec {
        id: "Nunito",
        file_name: Some("Nunito.ttf"),
        raw_github_path: Some("/google/fonts/main/ofl/nunito/Nunito%5Bwght%5D.ttf"),
        size_kb: 270,
        vietnamese_ready: true,
    },
    FontSpec {
        id: "Space Grotesk",
        file_name: Some("SpaceGrotesk.ttf"),
        raw_github_path: Some("/google/fonts/main/ofl/spacegrotesk/SpaceGrotesk%5Bwght%5D.ttf"),
        size_kb: 133,
        vietnamese_ready: true,
    },
    FontSpec {
        id: "JetBrains Mono",
        file_name: Some("JetBrainsMono.ttf"),
        raw_github_path: Some("/google/fonts/main/ofl/jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf"),
        size_kb: 183,
        vietnamese_ready: true,
    },
    FontSpec {
        id: "Segoe UI",
        file_name: None,
        raw_github_path: None,
        size_kb: 0,
        vietnamese_ready: true,
    },
];

pub fn find_spec(font_id: &str) -> Option<&'static FontSpec> {
    FONT_CATALOG
        .iter()
        .find(|f| f.id.eq_ignore_ascii_case(font_id.trim()))
}

pub fn fonts_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Quanamic").join("fonts")
}

pub fn cached_font_path_in(dir: &Path, font_id: &str) -> Option<PathBuf> {
    let spec = find_spec(font_id)?;
    let fname = spec.file_name?;
    Some(dir.join(fname))
}

pub fn is_font_cached(font_id: &str) -> bool {
    let Some(path) = cached_font_path_in(&fonts_dir(), font_id) else {
        return false;
    };
    fs::metadata(&path).map(|m| m.len() >= 1024).unwrap_or(false)
}

pub fn total_cached_bytes() -> u64 {
    let dir = fonts_dir();
    let mut total = 0u64;
    for spec in FONT_CATALOG {
        if let Some(fname) = spec.file_name {
            if let Ok(meta) = fs::metadata(dir.join(fname)) {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

pub fn list_cached_ttf_paths() -> Vec<PathBuf> {
    let dir = fonts_dir();
    let mut out = Vec::new();
    for spec in FONT_CATALOG {
        if let Some(fname) = spec.file_name {
            let p = dir.join(fname);
            if fs::metadata(&p).map(|m| m.len() >= 1024).unwrap_or(false) {
                out.push(p);
            }
        }
    }
    out
}

pub fn delete_cached_font_in(dir: &Path, font_id: &str) -> bool {
    let Some(path) = cached_font_path_in(dir, font_id) else {
        return false;
    };
    fs::remove_file(path).is_ok()
}

pub fn delete_cached_font(font_id: &str) -> bool {
    delete_cached_font_in(&fonts_dir(), font_id)
}

pub fn is_valid_font_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 1024 {
        return false;
    }
    // TrueType (\0\1\0\0), OpenType CFF (OTTO), Apple TrueType (true), or TrueType Collection (ttcf)
    matches!(
        &bytes[..4],
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"ttcf"
    )
}

#[derive(Debug, Clone, Default)]
pub struct FontDownloadState {
    pub downloading_id: Option<String>,
    pub completed_id: Option<String>,
    pub failed_id: Option<String>,
}

pub struct FontController {
    pub state: Arc<Mutex<FontDownloadState>>,
    busy: Arc<AtomicBool>,
    hwnd_raw: isize,
    msg_id: u32,
}

impl FontController {
    pub fn new(hwnd_raw: isize, msg_id: u32) -> Self {
        Self {
            state: Arc::new(Mutex::new(FontDownloadState::default())),
            busy: Arc::new(AtomicBool::new(false)),
            hwnd_raw,
            msg_id,
        }
    }

    pub fn request_download(&self, font_id: &str) -> bool {
        let Some(spec) = find_spec(font_id) else {
            return false;
        };
        let (Some(fname), Some(raw_path)) = (spec.file_name, spec.raw_github_path) else {
            return false;
        };
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        if let Ok(mut st) = self.state.lock() {
            st.downloading_id = Some(spec.id.to_string());
            st.completed_id = None;
            st.failed_id = None;
        }

        let state = self.state.clone();
        let busy = self.busy.clone();
        let hwnd_raw = self.hwnd_raw;
        let msg_id = self.msg_id;
        let font_id_owned = spec.id.to_string();

        let spawned = std::thread::Builder::new()
            .name("font-download".to_string())
            .stack_size(256 * 1024)
            .spawn(move || {
                let ok = download_and_save_font(raw_path, fname);
                if let Ok(mut st) = state.lock() {
                    st.downloading_id = None;
                    if ok {
                        st.completed_id = Some(font_id_owned);
                        st.failed_id = None;
                    } else {
                        st.completed_id = None;
                        st.failed_id = Some(font_id_owned);
                    }
                }
                busy.store(false, Ordering::Release);
                unsafe {
                    let _ = PostMessageW(HWND(hwnd_raw as *mut _), msg_id, WPARAM(0), LPARAM(0));
                }
            });

        if spawned.is_err() {
            self.busy.store(false, Ordering::Release);
            if let Ok(mut st) = self.state.lock() {
                st.downloading_id = None;
            }
            return false;
        }
        true
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn winhttp_get_bytes(host: PCWSTR, path: &str, max_bytes: usize) -> Option<Vec<u8>> {
    unsafe {
        let session = WinHttpOpen(
            w!("Quanamic/1.0"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(session, 5000, 6000, 6000, 15000);

        let conn = WinHttpConnect(session, host, 443, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let wide_path = to_wide(path);
        let req = WinHttpOpenRequest(
            conn,
            w!("GET"),
            PCWSTR(wide_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let sent = WinHttpSendRequest(req, None, None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(req, std::ptr::null_mut()).is_ok();
        let mut result: Option<Vec<u8>> = None;

        if sent {
            let mut status: u32 = 0;
            let mut status_len = std::mem::size_of::<u32>() as u32;
            let _ = WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut _),
                &mut status_len,
                std::ptr::null_mut(),
            );
            if status == 200 {
                let mut bytes = Vec::with_capacity(200 * 1024);
                loop {
                    let mut avail: u32 = 0;
                    if WinHttpQueryDataAvailable(req, &mut avail).is_err() || avail == 0 {
                        break;
                    }
                    let chunk_len = (avail as usize).min(16384);
                    if bytes.len() + chunk_len > max_bytes {
                        bytes.clear();
                        break;
                    }
                    let start = bytes.len();
                    bytes.resize(start + chunk_len, 0);
                    let mut read: u32 = 0;
                    if WinHttpReadData(req, bytes[start..].as_mut_ptr() as *mut _, chunk_len as u32, &mut read)
                        .is_err()
                    {
                        bytes.clear();
                        break;
                    }
                    bytes.truncate(start + read as usize);
                }
                if !bytes.is_empty() {
                    result = Some(bytes);
                }
            }
        }

        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);
        result
    }
}

fn download_and_save_font(raw_path: &str, file_name: &str) -> bool {
    let Some(bytes) = winhttp_get_bytes(w!("raw.githubusercontent.com"), raw_path, 4 * 1024 * 1024)
    else {
        return false;
    };
    if !is_valid_font_bytes(&bytes) {
        return false;
    }
    let dir = fonts_dir();
    if fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let final_path = dir.join(file_name);
    let tmp_path = dir.join(format!("{file_name}.tmp"));
    if fs::write(&tmp_path, &bytes).is_err() {
        return false;
    }
    if fs::rename(&tmp_path, &final_path).is_err() {
        let _ = fs::remove_file(&final_path);
        if fs::rename(&tmp_path, &final_path).is_err() {
            let _ = fs::remove_file(&tmp_path);
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_font_catalog_lookup_and_validation() {
        assert!(find_spec("Inter").is_some());
        assert!(find_spec("be vietnam pro").is_some());
        assert!(find_spec("Segoe UI Variable Text").unwrap().is_system());
        assert!(!find_spec("Inter").unwrap().is_system());
        assert!(find_spec("NonExistentFont").is_none());

        let mut valid_ttf = vec![0u8; 2048];
        valid_ttf[..4].copy_from_slice(&[0x00, 0x01, 0x00, 0x00]);
        assert!(is_valid_font_bytes(&valid_ttf));

        let invalid = b"<html>404 Not Found</html>".to_vec();
        assert!(!is_valid_font_bytes(&invalid));
    }

    #[test]
    fn unit_font_cache_sandbox_write_and_delete() {
        let dir = std::env::temp_dir().join(format!("quanamic_font_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let p = cached_font_path_in(&dir, "Inter").unwrap();
        let mut fake = vec![0u8; 2048];
        fake[..4].copy_from_slice(b"OTTO");
        fs::write(&p, &fake).unwrap();
        assert!(p.exists());
        assert!(delete_cached_font_in(&dir, "Inter"));
        assert!(!p.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

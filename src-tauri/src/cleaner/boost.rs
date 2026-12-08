// Quanamic — System PC Boost, Process RAM Trim & Startup Manager
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Debug, Clone, Default)]
pub struct PcBoostResult {
    pub ram_before_pct: u8,
    pub ram_after_pct: u8,
    pub freed_ram_mb: u64,
    pub processes_trimmed: u32,
}

#[derive(Debug, Clone)]
pub struct ProcessRamEntry {
    pub pid: u32,
    pub name: String,
    pub ram_mb: f32,
    pub protected: bool,
}

/// Denylist of critical Windows OS & Quanamic processes that must NEVER be terminated.
pub fn is_protected_process(pid: u32, name: &str) -> bool {
    if pid <= 4 || pid == std::process::id() {
        return true;
    }
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "system"
            | "registry"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "winlogon.exe"
            | "services.exe"
            | "lsass.exe"
            | "svchost.exe"
            | "dwm.exe"
            | "explorer.exe"
            | "fontdrvhost.exe"
            | "sihost.exe"
            | "ctfmon.exe"
            | "taskhostw.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "searchhost.exe"
            | "audiodg.exe"
            | "msmpeng.exe"
            | "securityhealthservice.exe"
            | "quanamic.exe"
    )
}

#[derive(Debug, Clone)]
pub struct StartupAppEntry {
    pub name: String,
    pub command: String,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct InstalledAppEntry {
    pub name: String,
    pub target: String,
    pub icon: String,
    pub color: String,
}

/// Discovers installed Windows applications from Start Menu `.lnk` shortcuts (pure std::fs, zero crates).
pub fn list_installed_apps() -> Vec<InstalledAppEntry> {
    use std::collections::HashSet;
    use std::path::PathBuf;

    let mut roots = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        roots.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<InstalledAppEntry> = Vec::new();

    for root in roots {
        let mut stack = vec![(root, 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            if depth > 3 {
                continue;
            }
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let path = entry.path();
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if meta.file_type().is_symlink() {
                    continue;
                }
                if meta.is_dir() {
                    stack.push((path, depth + 1));
                    continue;
                }
                if !meta.is_file() {
                    continue;
                }
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .unwrap_or_default();
                if ext != "lnk" {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let name = stem.trim().to_string();
                let lower = name.to_ascii_lowercase();
                if name.is_empty()
                    || lower.contains("uninstall")
                    || lower.contains("readme")
                    || lower.contains("manual")
                    || lower.contains("help")
                    || lower.contains("documentation")
                    || lower.contains("website")
                    || lower.contains("release notes")
                {
                    continue;
                }
                if !seen.insert(lower.clone()) {
                    continue;
                }
                let (icon, color) = infer_app_icon(&lower);
                out.push(InstalledAppEntry {
                    name,
                    target: path.to_string_lossy().into_owned(),
                    icon: icon.to_string(),
                    color: color.to_string(),
                });
            }
        }
    }

    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out.truncate(80);
    out
}

fn infer_app_icon(lower: &str) -> (&'static str, &'static str) {
    if lower.contains("code") || lower.contains("studio") || lower.contains("idea") || lower.contains("git") {
        ("code", "#fb923c")
    } else if lower.contains("terminal") || lower.contains("powershell") || lower.contains("cmd") || lower.contains("bash") {
        ("terminal", "#a78bfa")
    } else if lower.contains("spotify") || lower.contains("music") || lower.contains("vlc") || lower.contains("video") || lower.contains("obs") {
        ("play", "#f472b6")
    } else if lower.contains("task") || lower.contains("monitor") || lower.contains("perf") {
        ("activity", "#34d399")
    } else if lower.contains("explorer") || lower.contains("file") || lower.contains("7-zip") || lower.contains("winrar") {
        ("folder", "#38bdf8")
    } else {
        ("link", "#60a5fa")
    }
}

/// Reads current system physical RAM usage percentage and available MB via `GlobalMemoryStatusEx`.
pub fn read_system_ram_status() -> (u8, u64, u64) {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        unsafe {
            let mut mem = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut mem).is_ok() && mem.ullTotalPhys > 0 {
                let pct = mem.dwMemoryLoad.min(100) as u8;
                let avail_mb = mem.ullAvailPhys / (1024 * 1024);
                let total_mb = mem.ullTotalPhys / (1024 * 1024);
                return (pct, avail_mb, total_mb);
            }
        }
    }
    (0, 0, 0)
}

/// Safely trims working sets across accessible user-mode processes (never kills any process).
pub fn run_system_ram_boost() -> PcBoostResult {
    let (before_pct, before_avail_mb, _) = read_system_ram_status();
    let mut trimmed = 0u32;

    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::ProcessStatus::{
            EnumProcesses, K32EmptyWorkingSet,
        };
        use windows::Win32::System::Threading::{
            GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
        };

        let mut pids = vec![0u32; 1024];
        let mut bytes_returned = 0u32;
        let ok = unsafe {
            EnumProcesses(
                pids.as_mut_ptr(),
                (pids.len() * std::mem::size_of::<u32>()) as u32,
                &mut bytes_returned,
            )
            .is_ok()
        };
        if ok {
            let count = (bytes_returned as usize / std::mem::size_of::<u32>()).min(pids.len());
            for &pid in &pids[..count] {
                if pid <= 4 {
                    continue;
                }
                unsafe {
                    if let Ok(h) = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                        false,
                        pid,
                    ) {
                        if K32EmptyWorkingSet(h).as_bool() {
                            trimmed += 1;
                        }
                        let _ = CloseHandle(h);
                    }
                }
            }
        }
        unsafe {
            let _ = K32EmptyWorkingSet(GetCurrentProcess());
        }
    }

    let (after_pct, after_avail_mb, _) = read_system_ram_status();
    PcBoostResult {
        ram_before_pct: before_pct,
        ram_after_pct: after_pct,
        freed_ram_mb: after_avail_mb.saturating_sub(before_avail_mb),
        processes_trimmed: trimmed,
    }
}

/// Lists top running user-accessible processes sorted by working-set RAM descending.
pub fn list_top_processes(limit: usize) -> Vec<ProcessRamEntry> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::ProcessStatus::{
            EnumProcesses, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };

        let mut pids = vec![0u32; 1024];
        let mut bytes_returned = 0u32;
        let ok = unsafe {
            EnumProcesses(
                pids.as_mut_ptr(),
                (pids.len() * std::mem::size_of::<u32>()) as u32,
                &mut bytes_returned,
            )
            .is_ok()
        };
        if !ok {
            return out;
        }
        let count = (bytes_returned as usize / std::mem::size_of::<u32>()).min(pids.len());
        let mut name_buf = [0u16; 260];

        for &pid in &pids[..count] {
            if pid <= 4 {
                continue;
            }
            unsafe {
                let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                    continue;
                };
                let mut pmc = PROCESS_MEMORY_COUNTERS {
                    cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                    ..Default::default()
                };
                let mem_ok = K32GetProcessMemoryInfo(
                    h,
                    &mut pmc,
                    std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                )
                .as_bool();

                let mut len = name_buf.len() as u32;
                let name_ok = QueryFullProcessImageNameW(
                    h,
                    PROCESS_NAME_WIN32,
                    PWSTR(name_buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok();
                let _ = CloseHandle(h);

                if mem_ok && name_ok && len > 0 {
                    let full = String::from_utf16_lossy(&name_buf[..len as usize]);
                    let base = full
                        .rsplit('\\')
                        .next()
                        .unwrap_or(&full)
                        .to_string();
                    let ram_mb = pmc.WorkingSetSize as f32 / (1024.0 * 1024.0);
                    if ram_mb >= 5.0 {
                        let protected = is_protected_process(pid, &base);
                        out.push(ProcessRamEntry {
                            pid,
                            name: base,
                            ram_mb,
                            protected,
                        });
                    }
                }
            }
        }
        out.sort_by(|a, b| b.ram_mb.total_cmp(&a.ram_mb));
        out.truncate(limit);
    }
    out
}

/// Safely trims working-set memory of a single process by PID.
pub fn trim_single_process(pid: u32) -> bool {
    if pid <= 4 {
        return false;
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
        };
        unsafe {
            if let Ok(h) = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                false,
                pid,
            ) {
                let ok = K32EmptyWorkingSet(h).as_bool();
                let _ = CloseHandle(h);
                return ok;
            }
        }
    }
    false
}

/// Safely terminates a single non-protected background/user process by PID with TOCTOU name re-verification.
pub fn terminate_single_process(pid: u32, expected_name: &str) -> bool {
    if is_protected_process(pid, expected_name) {
        return false;
    }
    #[cfg(windows)]
    {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
        };
        unsafe {
            let Ok(h) = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                false,
                pid,
            ) else {
                return false;
            };
            let mut buf = [0u16; 260];
            let mut len = buf.len() as u32;
            let name_ok = QueryFullProcessImageNameW(
                h,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok();
            let mut ok = false;
            if name_ok && len > 0 {
                let full = String::from_utf16_lossy(&buf[..len as usize]);
                let live_name = full.rsplit('\\').next().unwrap_or(&full);
                if !is_protected_process(pid, live_name)
                    && live_name.eq_ignore_ascii_case(expected_name.trim())
                {
                    ok = TerminateProcess(h, 1).is_ok();
                }
            }
            let _ = CloseHandle(h);
            return ok;
        }
    }
    #[allow(unreachable_code)]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_protected_processes_never_terminated() {
        assert!(is_protected_process(0, "Idle"));
        assert!(is_protected_process(4, "System"));
        assert!(is_protected_process(std::process::id(), "quanamic.exe"));
        assert!(is_protected_process(99999, "csrss.exe"));
        assert!(is_protected_process(99999, "LSASS.EXE"));
        assert!(is_protected_process(99999, "explorer.exe"));
        assert!(is_protected_process(99999, "svchost.exe"));
        assert!(!is_protected_process(99999, "notepad.exe"));
        assert!(!terminate_single_process(std::process::id(), "quanamic.exe"));
    }
}

// ---------------------------------------------------------------------------
// HKCU Startup Apps Manager (Safe Enable / Disable via backup key)
// ---------------------------------------------------------------------------

#[cfg(windows)]
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const DISABLED_SUBKEY: &str = r"Software\Quanamic\DisabledStartup";

/// Enumerates current-user startup items (`HKCU\...\Run`) plus disabled items backed up by Quanamic.
pub fn list_startup_apps() -> Vec<StartupAppEntry> {
    let mut items = Vec::new();
    #[cfg(windows)]
    {
        for (subkey, enabled) in [(RUN_SUBKEY, true), (DISABLED_SUBKEY, false)] {
            for (name, command) in enum_reg_sz_values(subkey) {
                if !items.iter().any(|x: &StartupAppEntry| x.name.eq_ignore_ascii_case(&name)) {
                    items.push(StartupAppEntry {
                        name,
                        command,
                        enabled,
                    });
                }
            }
        }
        items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    }
    items
}

/// Toggles an HKCU startup item cleanly by moving its REG_SZ value between `Run` and `DisabledStartup`.
pub fn toggle_startup_app(name: &str, enable: bool) -> bool {
    #[cfg(windows)]
    {
        let (src_key, dst_key) = if enable {
            (DISABLED_SUBKEY, RUN_SUBKEY)
        } else {
            (RUN_SUBKEY, DISABLED_SUBKEY)
        };
        let Some(cmd) = read_reg_sz_value(src_key, name) else {
            return false;
        };
        if write_reg_sz_value(dst_key, name, &cmd) {
            let _ = delete_reg_value(src_key, name);
            return true;
        }
    }
    let _ = (name, enable);
    false
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn enum_reg_sz_values(subkey: &str) -> Vec<(String, String)> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_EXPAND_SZ,
        REG_SZ,
    };

    let mut out = Vec::new();
    let w_sub = to_wide(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(w_sub.as_ptr()), 0, KEY_READ, &mut hkey) }
        .is_err()
    {
        return out;
    }

    let mut idx = 0u32;
    let mut name_buf = [0u16; 256];
    let mut data_buf = [0u8; 2048];
    loop {
        let mut name_len = name_buf.len() as u32;
        let mut data_len = data_buf.len() as u32;
        let mut val_type = 0u32;
        let res = unsafe {
            RegEnumValueW(
                hkey,
                idx,
                PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if res.is_err() {
            break;
        }
        idx += 1;
        if val_type == REG_SZ.0 || val_type == REG_EXPAND_SZ.0 {
            let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let u16_slice: Vec<u16> = data_buf[..data_len as usize]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&w| w != 0)
                .collect();
            let val = String::from_utf16_lossy(&u16_slice);
            if !name.is_empty() {
                out.push((name, val));
            }
        }
    }
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    out
}

#[cfg(windows)]
fn read_reg_sz_value(subkey: &str, name: &str) -> Option<String> {
    enum_reg_sz_values(subkey)
        .into_iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v)
}

#[cfg(windows)]
fn write_reg_sz_value(subkey: &str, name: &str, val: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    let w_sub = to_wide(subkey);
    let w_name = to_wide(name);
    let w_val = to_wide(val);
    let mut hkey = HKEY::default();
    if unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(w_sub.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
    }
    .is_err()
    {
        return false;
    }
    let bytes = unsafe {
        std::slice::from_raw_parts(w_val.as_ptr() as *const u8, w_val.len() * 2)
    };
    let ok = unsafe { RegSetValueExW(hkey, PCWSTR(w_name.as_ptr()), 0, REG_SZ, Some(bytes)) }.is_ok();
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    ok
}

#[cfg(windows)]
fn delete_reg_value(subkey: &str, name: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };
    let w_sub = to_wide(subkey);
    let w_name = to_wide(name);
    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(w_sub.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    }
    .is_err()
    {
        return false;
    }
    let ok = unsafe { RegDeleteValueW(hkey, PCWSTR(w_name.as_ptr())) }.is_ok();
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    ok
}

// Quanamic — Windows Permissions, Disk Telemetry & Safe Handoff
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

use crate::cleaner::models::StorageOverview;

/// Checks at runtime whether the current process holds an elevated Administrator token.
/// Quanamic stays `asInvoker` for Microsoft Store / MSIX compatibility and never forces global UAC.
pub fn is_process_elevated() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::Security::{
            GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION::default();
            let mut ret_len: u32 = 0;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut elevation as *mut _ as *mut _),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            )
            .is_ok();
            let _ = CloseHandle(token);
            ok && elevation.TokenIsElevated != 0
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Queries total / available / used storage on the system drive (e.g. `C:\`) via `GetDiskFreeSpaceExW`.
pub fn get_system_storage_overview() -> StorageOverview {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
        let root_str = if drive.ends_with('\\') {
            drive
        } else {
            format!("{}\\", drive)
        };
        let wide: Vec<u16> = root_str.encode_utf16().chain(std::iter::once(0)).collect();

        let mut free_caller: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                Some(&mut free_caller),
                Some(&mut total_bytes),
                Some(&mut total_free),
            )
            .is_ok()
        };
        if ok && total_bytes > 0 {
            let available = free_caller.min(total_bytes);
            let used = total_bytes.saturating_sub(available);
            return StorageOverview {
                total_bytes,
                available_bytes: available,
                used_bytes: used,
            };
        }
    }
    StorageOverview::default()
}

/// Safely hands off restricted OS cleanup (Windows Update / Windows.old) to Windows Settings
/// (`ms-settings:storagesense`), falling back to `cleanmgr.exe` if needed.
pub fn open_windows_storage_cleanup() -> bool {
    #[cfg(windows)]
    {
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        unsafe {
            let res = ShellExecuteW(
                HWND::default(),
                w!("open"),
                w!("ms-settings:storagesense"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            if res.0 as isize > 32 {
                return true;
            }
            let fallback = ShellExecuteW(
                HWND::default(),
                w!("open"),
                w!("cleanmgr.exe"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            fallback.0 as isize > 32
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

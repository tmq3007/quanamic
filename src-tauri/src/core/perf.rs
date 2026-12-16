use crate::core::config::AppConfig;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct HardwareProfile {
    pub detected_refresh_hz: u32,
    pub effective_fps_target: u32,
    #[allow(dead_code)]
    pub effective_hit_test_hz: u32,
    pub cpu_cores: u32,
    pub total_ram_gb: f32,
    pub app_ram_mb: f32,
}

pub struct PerfState {
    pub detected_refresh_hz: u32,
    pub hit_test_hz: Arc<AtomicU32>,
}

impl PerfState {
    pub fn new(cfg: &AppConfig) -> Self {
        let detected = detect_monitor_refresh_hz();
        let initial_hit_hz = resolve_hit_test_hz(detected, cfg.hit_test_hz, cfg.target_fps);
        Self {
            detected_refresh_hz: detected,
            hit_test_hz: Arc::new(AtomicU32::new(initial_hit_hz)),
        }
    }

    pub fn update_from_config(&self, cfg: &AppConfig) {
        let next_hz = resolve_hit_test_hz(self.detected_refresh_hz, cfg.hit_test_hz, cfg.target_fps);
        self.hit_test_hz.store(next_hz, Ordering::Relaxed);
    }

    pub fn profile(&self, cfg: &AppConfig) -> HardwareProfile {
        let (total_ram_gb, _) = read_system_memory_gb();
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(4);

        HardwareProfile {
            detected_refresh_hz: self.detected_refresh_hz,
            effective_fps_target: resolve_fps_target(self.detected_refresh_hz, cfg.target_fps),
            effective_hit_test_hz: self.hit_test_hz.load(Ordering::Relaxed),
            cpu_cores,
            total_ram_gb,
            app_ram_mb: read_app_ram_mb(),
        }
    }
}

pub fn resolve_fps_target(detected_hz: u32, configured_target: u32) -> u32 {
    if configured_target == 0 {
        detected_hz.clamp(60, 500)
    } else {
        configured_target.clamp(30, 500)
    }
}

pub fn resolve_hit_test_hz(detected_hz: u32, configured_hit_hz: u32, configured_fps: u32) -> u32 {
    if configured_hit_hz > 0 {
        return configured_hit_hz.clamp(30, 500);
    }
    resolve_fps_target(detected_hz, configured_fps).clamp(60, 360)
}

/// Detects the primary monitor's native refresh rate using DWM + GDI EnumDisplaySettingsW.
pub fn detect_monitor_refresh_hz() -> u32 {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS,
    };

    let mut gdi_hz: u32 = 0;
    unsafe {
        let mut dm = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut dm).as_bool()
            && (30..=1000).contains(&dm.dmDisplayFrequency)
        {
            gdi_hz = dm.dmDisplayFrequency;
        }
    }

    let mut dwm_hz: u32 = 0;
    unsafe {
        let mut info = DWM_TIMING_INFO {
            cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
            ..Default::default()
        };
        if DwmGetCompositionTimingInfo(HWND::default(), &mut info).is_ok()
            && info.rateRefresh.uiDenominator > 0
        {
            let hz = (info.rateRefresh.uiNumerator as f64
                / info.rateRefresh.uiDenominator as f64)
                .round() as u32;
            if (30..=1000).contains(&hz) {
                dwm_hz = hz;
            }
        }
    }

    let best = gdi_hz.max(dwm_hz);
    if best >= 30 {
        best
    } else {
        60
    }
}

/// Detects the native refresh rate of the specific monitor containing `hwnd` (multi-monitor aware).
pub fn detect_monitor_refresh_hz_for_window(hwnd: windows::Win32::Foundation::HWND) -> u32 {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromWindow, DEVMODEW, ENUM_CURRENT_SETTINGS,
        MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
    };

    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut _).as_bool() {
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut dm,
            )
            .as_bool()
                && (30..=1000).contains(&dm.dmDisplayFrequency)
            {
                return dm.dmDisplayFrequency;
            }
        }
    }
    detect_monitor_refresh_hz()
}

pub fn read_system_memory_gb() -> (f32, f32) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    unsafe {
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut mem).is_ok() && mem.ullTotalPhys > 0 {
            let gb = 1024.0 * 1024.0 * 1024.0;
            let total = ((mem.ullTotalPhys as f64 / gb) * 10.0).round() as f32 / 10.0;
            let used = (((mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys)) as f64 / gb) * 10.0)
                .round() as f32
                / 10.0;
            return (total, used);
        }
    }
    (0.0, 0.0)
}

/// Reads the TRUE Task Manager Active Private Working-Set RAM (MB) of Quanamic via `NtQueryInformationProcess`
/// (`ProcessVmCounters` -> `VM_COUNTERS_EX2::PrivateWorkingSetSize`), with `K32GetProcessMemoryInfo` fallback.
pub fn read_app_ram_mb() -> f32 {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use windows::core::{s, w};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    #[repr(C)]
    #[derive(Default)]
    struct VmCountersEx2 {
        peak_virtual_size: usize,
        virtual_size: usize,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
        private_working_set_size: usize,
        shared_commit_usage: u64,
    }

    type NtQueryInfoProcFn =
        unsafe extern "system" fn(HANDLE, u32, *mut c_void, u32, *mut u32) -> i32;

    static NT_QUERY_PROC: OnceLock<Option<NtQueryInfoProcFn>> = OnceLock::new();
    let func_opt = *NT_QUERY_PROC.get_or_init(|| unsafe {
        let ntdll = GetModuleHandleW(w!("ntdll.dll")).ok()?;
        let addr = GetProcAddress(ntdll, s!("NtQueryInformationProcess"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            NtQueryInfoProcFn,
        >(addr))
    });

    unsafe {
        if let Some(nt_query) = func_opt {
            let mut vmc = VmCountersEx2::default();
            let mut ret_len = 0u32;
            // ProcessVmCounters = 3
            let status = nt_query(
                GetCurrentProcess(),
                3,
                &mut vmc as *mut _ as *mut c_void,
                std::mem::size_of::<VmCountersEx2>() as u32,
                &mut ret_len,
            );
            if status >= 0 && vmc.private_working_set_size > 0 {
                let mb = vmc.private_working_set_size as f64 / (1024.0 * 1024.0);
                return ((mb * 10.0).round() as f32) / 10.0;
            }
        }

        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .as_bool()
        {
            let mb = pmc.WorkingSetSize as f64 / (1024.0 * 1024.0);
            return ((mb * 10.0).round() as f32) / 10.0;
        }
    }
    0.0
}

/// Switches Windows kernel page priority between `MEMORY_PRIORITY_VERY_LOW` (1) while collapsed/idle
/// and `MEMORY_PRIORITY_NORMAL` (5) while interactive so background wakeups never bloat Active Working Set.
pub fn set_process_memory_priority(low: bool) {
    use std::ffi::c_void;
    use std::sync::atomic::AtomicU8;
    use windows::Win32::System::Threading::{
        GetCurrentProcess, ProcessMemoryPriority, SetProcessInformation,
    };

    #[repr(C)]
    struct MemPriorityInfo {
        memory_priority: u32,
    }

    // 0 = unset, 1 = low, 2 = normal
    static LAST_STATE: AtomicU8 = AtomicU8::new(0);
    let target_state = if low { 1u8 } else { 2u8 };
    if LAST_STATE.swap(target_state, Ordering::Relaxed) == target_state {
        return;
    }
    let info = MemPriorityInfo {
        memory_priority: if low { 1 } else { 5 },
    };
    unsafe {
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessMemoryPriority,
            &info as *const _ as *const c_void,
            std::mem::size_of::<MemPriorityInfo>() as u32,
        );
    }
}

/// Unloads unused COM in-proc server DLLs (WIC codecs, Shell icon handlers, OCR), compacts all
/// Win32 process heaps to decommit free blocks, and flushes the process working set to Standby.
pub fn trim_process_working_set() {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Com::CoFreeUnusedLibrariesEx;
    use windows::Win32::System::Memory::{GetProcessHeaps, HeapCompact};
    use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};

    unsafe {
        CoFreeUnusedLibrariesEx(0, 0);

        let mut heaps = [HANDLE::default(); 32];
        let count = (GetProcessHeaps(&mut heaps) as usize).min(heaps.len());
        for &h in &heaps[..count] {
            if !h.is_invalid() && !h.0.is_null() {
                let _ = HeapCompact(h, windows::Win32::System::Memory::HEAP_FLAGS(0));
            }
        }

        let proc = GetCurrentProcess();
        let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
        let _ = K32EmptyWorkingSet(proc);
    }
}

/// Persistent Win32 high-resolution waitable timer (Windows 10 1803+) for sub-ms
/// 144Hz / 240Hz / 360Hz frame & hit-test pacing without global `timeBeginPeriod`.
pub struct HighResTimer {
    handle: Option<windows::Win32::Foundation::HANDLE>,
}

impl HighResTimer {
    pub fn new() -> Self {
        use windows::Win32::System::Threading::{
            CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
        };
        const TIMER_ALL_ACCESS: u32 = 0x001F_0003;
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
            .ok()
            .filter(|h| !h.is_invalid())
        };
        Self { handle }
    }

    pub fn raw_handle(&self) -> Option<windows::Win32::Foundation::HANDLE> {
        self.handle
    }

    pub fn arm_us(&self, us: u64) -> bool {
        use windows::Win32::System::Threading::SetWaitableTimer;
        if let Some(h) = self.handle {
            let due_time: i64 = -((us.max(500) as i64) * 10);
            unsafe {
                return SetWaitableTimer(h, &due_time, 0, None, None, false).is_ok();
            }
        }
        false
    }
}

impl Drop for HighResTimer {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
        }
    }
}

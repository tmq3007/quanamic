use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, BOOL, FILETIME, HANDLE, HWND, LPARAM, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Media::Audio::{
    eCapture, eMultimedia, AudioSessionStateActive, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegEnumKeyExW, RegNotifyChangeKeyValue, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY,
    KEY_READ, KEY_SET_VALUE, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, REG_QWORD,
    REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    CreateEventW, GetSystemTimes, OpenProcess, QueryFullProcessImageNameW, SetEvent,
    WaitForMultipleObjects, INFINITE, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextW, IsIconic, IsWindowVisible, PostMessageW, GWL_STYLE, WS_CAPTION, WS_THICKFRAME,
};

#[derive(Debug, Clone, PartialEq)]
pub struct SystemStats {
    pub has_battery: bool,
    pub battery_percent: u8,
    pub is_charging: bool,
    pub cpu_percent: u8,
    pub ram_percent: u8,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub camera_active: bool,
    pub mic_active: bool,
    pub net_down_kbps: u32,
    pub net_up_kbps: u32,
}

impl Default for SystemStats {
    fn default() -> Self {
        Self {
            has_battery: false,
            battery_percent: 100,
            is_charging: true,
            cpu_percent: 0,
            ram_percent: 0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            camera_active: false,
            mic_active: false,
            net_down_kbps: 0,
            net_up_kbps: 0,
        }
    }
}

/// Safe Send+Sync wrapper around a Win32 auto-reset Event handle for zero-overhead thread wakeups.
struct WakeEvent(isize);

impl WakeEvent {
    fn new() -> Option<Self> {
        unsafe { CreateEventW(None, false, false, None).ok().map(|h| Self(h.0 as isize)) }
    }

    fn signal(&self) {
        if self.0 != 0 {
            unsafe {
                let _ = SetEvent(HANDLE(self.0 as *mut _));
            }
        }
    }

    fn raw(&self) -> HANDLE {
        HANDLE(self.0 as *mut _)
    }
}

impl Drop for WakeEvent {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.0 as *mut _));
            }
            self.0 = 0;
        }
    }
}

pub struct SystemController {
    pub latest: Arc<Mutex<SystemStats>>,
    wake_event: Arc<WakeEvent>,
    pub active_flag: Arc<AtomicBool>,
    pub battery_flag: Arc<AtomicBool>,
    pub privacy_flag: Arc<AtomicBool>,
    pub net_flag: Arc<AtomicBool>,
}

impl SystemController {
    pub fn trigger_refresh(&self) {
        self.wake_event.signal();
    }
}

#[derive(Default)]
#[allow(dead_code)]
struct CpuSampler {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    initialized: bool,
}

#[allow(dead_code)]
impl CpuSampler {
    fn sample_percent(&mut self) -> u8 {
        fn ft_to_u64(ft: FILETIME) -> u64 {
            ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
        }
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        unsafe {
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_err() {
                return 0;
            }
        }
        let i = ft_to_u64(idle);
        let k = ft_to_u64(kernel);
        let u = ft_to_u64(user);

        if !self.initialized {
            self.prev_idle = i;
            self.prev_kernel = k;
            self.prev_user = u;
            self.initialized = true;
            return 0;
        }

        let d_idle = i.saturating_sub(self.prev_idle);
        let d_kernel = k.saturating_sub(self.prev_kernel);
        let d_user = u.saturating_sub(self.prev_user);
        self.prev_idle = i;
        self.prev_kernel = k;
        self.prev_user = u;

        let total = d_kernel.saturating_add(d_user);
        if total == 0 {
            return 0;
        }
        let busy = total.saturating_sub(d_idle);
        (((busy as f64 / total as f64) * 100.0).round().clamp(0.0, 100.0)) as u8
    }
}

fn read_memory() -> (u8, f32, f32) {
    unsafe {
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut mem).is_ok() && mem.ullTotalPhys > 0 {
            let gb = 1024.0 * 1024.0 * 1024.0;
            let total_gb = ((mem.ullTotalPhys as f64 / gb) * 10.0).round() as f32 / 10.0;
            let used_bytes = mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys);
            let used_gb = ((used_bytes as f64 / gb) * 10.0).round() as f32 / 10.0;
            let pct = mem.dwMemoryLoad.min(100) as u8;
            return (pct, used_gb, total_gb);
        }
    }
    (0, 0.0, 0.0)
}

pub fn read_power() -> (bool, u8, bool) {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe {
        if GetSystemPowerStatus(&mut status).is_ok() {
            let no_battery = (status.BatteryFlag & 128) != 0 || status.BatteryLifePercent == 255;
            let has_battery = !no_battery;
            let percent = if has_battery {
                status.BatteryLifePercent.min(100)
            } else {
                100
            };
            let is_charging = status.ACLineStatus == 1;
            return (has_battery, percent, is_charging);
        }
    }
    (false, 100, true)
}

fn read_reg_u64(hkey: HKEY, name: PCWSTR) -> Option<u64> {
    unsafe {
        let mut ty = REG_VALUE_TYPE::default();
        let mut val: u64 = 0;
        let mut size = std::mem::size_of::<u64>() as u32;
        if RegQueryValueExW(
            hkey,
            name,
            None,
            Some(&mut ty),
            Some(&mut val as *mut u64 as *mut u8),
            Some(&mut size),
        )
        .is_ok()
            && ty == REG_QWORD
        {
            Some(val)
        } else {
            None
        }
    }
}

fn collect_running_exe_paths() -> Vec<String> {
    let mut pids = [0u32; 1024];
    let mut bytes_returned = 0u32;
    unsafe {
        if EnumProcesses(
            pids.as_mut_ptr(),
            (pids.len() * std::mem::size_of::<u32>()) as u32,
            &mut bytes_returned,
        )
        .is_err()
        {
            return Vec::new();
        }
    }
    let count = (bytes_returned as usize / std::mem::size_of::<u32>()).min(pids.len());
    let mut paths = Vec::with_capacity(count);
    let mut buf = [0u16; 520];
    for &pid in &pids[..count] {
        if pid == 0 {
            continue;
        }
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    windows::core::PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok()
                    && len > 0
                {
                    paths.push(String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase());
                }
                let _ = CloseHandle(handle);
            }
        }
    }
    paths
}

/// Fast zero-OpenProcess check for a visible Windows Camera UWP window (`ApplicationFrameWindow`).
fn is_windows_camera_window_visible() -> bool {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = &mut *(lparam.0 as *mut bool);
        if *found || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut cls = [0u16; 48];
        let clen = GetClassNameW(hwnd, &mut cls);
        if clen <= 0 {
            return BOOL(1);
        }
        const UWP_CLS: [u16; 22] = [
            b'A' as u16, b'p' as u16, b'p' as u16, b'l' as u16, b'i' as u16, b'c' as u16,
            b'a' as u16, b't' as u16, b'i' as u16, b'o' as u16, b'n' as u16, b'F' as u16,
            b'r' as u16, b'a' as u16, b'm' as u16, b'e' as u16, b'W' as u16, b'i' as u16,
            b'n' as u16, b'd' as u16, b'o' as u16, b'w' as u16,
        ];
        if cls[..clen as usize] != UWP_CLS {
            return BOOL(1);
        }
        let mut cloaked: i32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut i32 as *mut c_void,
            std::mem::size_of::<i32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }
        let mut title_buf = [0u16; 64];
        let tlen = GetWindowTextW(hwnd, &mut title_buf);
        if tlen > 0 {
            let title = String::from_utf16_lossy(&title_buf[..tlen as usize]);
            if title.eq_ignore_ascii_case("Camera") || title == "Máy ảnh" || title == "相机" {
                *found = true;
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut found = false;
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

fn scan_consent_key_active(
    parent: HKEY,
    depth: u8,
    running_exes: &mut Option<Vec<String>>,
) -> bool {
    if depth > 2 {
        return false;
    }
    unsafe {
        let mut idx = 0u32;
        let mut name_buf = [0u16; 256];
        loop {
            let mut name_len = name_buf.len() as u32;
            if RegEnumKeyExW(
                parent,
                idx,
                windows::core::PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                windows::core::PWSTR::null(),
                None,
                None,
            )
            .is_err()
            {
                break;
            }
            idx += 1;
            if name_len == 0 {
                continue;
            }
            let n = (name_len as usize).min(name_buf.len() - 1);
            name_buf[n] = 0;

            let mut sub_key = HKEY::default();
            if RegOpenKeyExW(
                parent,
                PCWSTR(name_buf.as_ptr()),
                0,
                KEY_READ,
                &mut sub_key,
            )
            .is_ok()
            {
                let start = read_reg_u64(sub_key, w!("LastUsedTimeStart")).unwrap_or(0);
                // Missing LastUsedTimeStop on a newly started session means STILL ACTIVE (0)!
                let stop = read_reg_u64(sub_key, w!("LastUsedTimeStop")).unwrap_or(0);
                let mut active = start > 0 && stop == 0;

                // Lazily enumerate running processes ONLY when a NonPackaged key reports active!
                if active && depth == 1 {
                    let sub_name = String::from_utf16_lossy(&name_buf[..n]);
                    let decoded_path = sub_name.replace('#', "\\").to_ascii_lowercase();
                    let exes = running_exes.get_or_insert_with(collect_running_exe_paths);
                    active = exes.iter().any(|p| p == &decoded_path);
                }

                if !active && depth == 0 && n == 11 {
                    let sub_name = String::from_utf16_lossy(&name_buf[..n]);
                    if sub_name.eq_ignore_ascii_case("NonPackaged") {
                        active = scan_consent_key_active(sub_key, depth + 1, running_exes);
                    }
                }
                let _ = RegCloseKey(sub_key);
                if active {
                    return true;
                }
            }
        }
    }
    false
}

/// Checks Windows CapabilityAccessManager registry across BOTH HKCU and HKLM!
fn is_capability_in_use(path: PCWSTR, running_exes: &mut Option<Vec<String>>) -> bool {
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, path, 0, KEY_READ, &mut hkey).is_ok() {
                let active = scan_consent_key_active(hkey, 0, running_exes);
                let _ = RegCloseKey(hkey);
                if active {
                    return true;
                }
            }
        }
    }
    false
}

/// Real-time WASAPI CoreAudio capture session probe reusing a persistent `IMMDeviceEnumerator`
/// (ZERO per-poll `CoCreateInstance` COM churn!).
fn is_mic_session_active_coreaudio(enumerator: &Option<IMMDeviceEnumerator>) -> bool {
    let Some(enumerator) = enumerator else {
        return false;
    };
    unsafe {
        let Ok(device) = enumerator.GetDefaultAudioEndpoint(eCapture, eMultimedia) else {
            return false;
        };
        let Ok(mgr): Result<IAudioSessionManager2, _> = device.Activate(CLSCTX_ALL, None) else {
            return false;
        };
        let Ok(sessions) = mgr.GetSessionEnumerator() else {
            return false;
        };
        let count = sessions.GetCount().unwrap_or(0);
        for i in 0..count {
            if let Ok(ctrl) = sessions.GetSession(i) {
                if ctrl.GetState().ok() == Some(AudioSessionStateActive) {
                    return true;
                }
            }
        }
    }
    false
}

const WEBCAM_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\webcam");
const MIC_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone");

fn read_privacy_dots(enumerator: &Option<IMMDeviceEnumerator>) -> (bool, bool) {
    let mut running_exes: Option<Vec<String>> = None;
    let cam = is_capability_in_use(WEBCAM_KEY, &mut running_exes)
        || is_windows_camera_window_visible();
    let mic = is_capability_in_use(MIC_KEY, &mut running_exes)
        || is_mic_session_active_coreaudio(enumerator);
    (cam, mic)
}

/// Kernel event-driven watcher for Camera & Microphone CapabilityAccessManager registry keys.
/// Wakes the thread in <1ms with 0.00% idle CPU whenever any app activates/deactivates Cam or Mic!
struct ConsentRegWatcher {
    keys: Vec<HKEY>,
    event: HANDLE,
}

impl ConsentRegWatcher {
    fn new() -> Option<Self> {
        unsafe {
            let event = CreateEventW(None, false, false, None).ok()?;
            let mut keys = Vec::with_capacity(4);
            for (root, path) in [
                (HKEY_CURRENT_USER, WEBCAM_KEY),
                (HKEY_CURRENT_USER, MIC_KEY),
                (HKEY_LOCAL_MACHINE, WEBCAM_KEY),
                (HKEY_LOCAL_MACHINE, MIC_KEY),
            ] {
                let mut hkey = HKEY::default();
                if RegOpenKeyExW(root, path, 0, KEY_NOTIFY | KEY_READ, &mut hkey).is_ok() {
                    keys.push(hkey);
                }
            }
            if keys.is_empty() {
                let _ = CloseHandle(event);
                return None;
            }
            let w = Self { keys, event };
            w.rearm();
            Some(w)
        }
    }

    fn rearm(&self) {
        let filter = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
        for &hkey in &self.keys {
            unsafe {
                let _ = RegNotifyChangeKeyValue(hkey, true, filter, self.event, true);
            }
        }
    }

    fn event_handle(&self) -> HANDLE {
        self.event
    }
}

impl Drop for ConsentRegWatcher {
    fn drop(&mut self) {
        unsafe {
            for hkey in self.keys.drain(..) {
                let _ = RegCloseKey(hkey);
            }
            let _ = CloseHandle(self.event);
        }
    }
}

fn wide_eq_ascii(wide: &[u16], ascii: &str) -> bool {
    let b = ascii.as_bytes();
    if wide.len() != b.len() {
        return false;
    }
    wide.iter()
        .zip(b.iter())
        .all(|(&w, &c)| w == c as u16)
}

/// Detects whether a fullscreen game or video is currently covering the monitor where the Island lives.
/// Zero heap allocations!
pub fn is_fullscreen_app_active(self_hwnd: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == self_hwnd {
            return false;
        }
        if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
            return false;
        }

        // Ignore desktop, taskbar & shell host windows (0 heap allocs!)
        let mut cls_buf = [0u16; 64];
        let cls_len = GetClassNameW(fg, &mut cls_buf);
        if cls_len > 0 {
            let cls = &cls_buf[..cls_len as usize];
            if wide_eq_ascii(cls, "Progman")
                || wide_eq_ascii(cls, "WorkerW")
                || wide_eq_ascii(cls, "Shell_TrayWnd")
                || wide_eq_ascii(cls, "Shell_SecondaryTrayWnd")
                || wide_eq_ascii(cls, "NotifyIconOverflowWindow")
                || wide_eq_ascii(cls, "TaskListThumbnailWnd")
                || wide_eq_ascii(cls, "Windows.UI.Core.CoreWindow")
            {
                return false;
            }
        }

        // Ignore cloaked UWP background windows
        let mut cloaked: i32 = 0;
        if DwmGetWindowAttribute(
            fg,
            DWMWA_CLOAKED,
            &mut cloaked as *mut i32 as *mut c_void,
            std::mem::size_of::<i32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return false;
        }

        // Only hide if the fullscreen app is on the SAME monitor as Quanamic
        let self_mon = MonitorFromWindow(self_hwnd, MONITOR_DEFAULTTONEAREST);
        let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if self_mon != fg_mon {
            return false;
        }

        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(fg_mon, &mut mi).as_bool() {
            return false;
        }

        let mut rc = RECT::default();
        if DwmGetWindowAttribute(
            fg,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rc as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_err()
            && GetWindowRect(fg, &mut rc).is_err()
        {
            return false;
        }

        let mon = mi.rcMonitor;
        let covers_mon = rc.left <= mon.left + 2
            && rc.top <= mon.top + 2
            && rc.right >= mon.right - 2
            && rc.bottom >= mon.bottom - 2;
        if !covers_mon {
            return false;
        }

        let work = mi.rcWork;
        let has_visible_taskbar = work.left != mon.left
            || work.top != mon.top
            || work.right != mon.right
            || work.bottom != mon.bottom;
        if has_visible_taskbar {
            // Covering the taskbar area cleanly means true fullscreen (game / browser video / VLC)
            return true;
        }

        // If user has auto-hide taskbar enabled, distinguish true fullscreen from normal maximized window
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        (style & WS_CAPTION.0) == 0 || (style & WS_THICKFRAME.0) == 0
    }
}

const RUN_KEY_PATH: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE_NAME: PCWSTR = w!("Quanamic");

pub fn is_start_with_windows() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let exists = RegQueryValueExW(hkey, RUN_VALUE_NAME, None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn set_start_with_windows(enable: bool) -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, 0, KEY_SET_VALUE, &mut hkey).is_err() {
            return false;
        }
        let ok = if enable {
            if let Ok(exe) = std::env::current_exe() {
                let raw_path = exe.to_string_lossy();
                if raw_path.is_empty() || raw_path.contains('"') || raw_path.contains('\0') {
                    false
                } else {
                    let cmd = format!("\"{raw_path}\"");
                    let mut wide: Vec<u16> = cmd.encode_utf16().collect();
                    wide.push(0);
                    let bytes = std::slice::from_raw_parts(
                        wide.as_ptr() as *const u8,
                        wide.len() * std::mem::size_of::<u16>(),
                    );
                    RegSetValueExW(hkey, RUN_VALUE_NAME, 0, REG_SZ, Some(bytes)).is_ok()
                }
            } else {
                false
            }
        } else {
            let _ = RegDeleteValueW(hkey, RUN_VALUE_NAME);
            true
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn start_system_monitor(
    hwnd_raw: isize,
    msg_id: u32,
    initially_sys_stats: bool,
    initially_battery: bool,
    initially_privacy: bool,
    initially_net: bool,
) -> SystemController {
    let latest = Arc::new(Mutex::new(SystemStats::default()));
    let wake_event = Arc::new(WakeEvent::new().expect("CreateEventW failed"));
    let active_flag = Arc::new(AtomicBool::new(initially_sys_stats));
    let battery_flag = Arc::new(AtomicBool::new(initially_battery));
    let privacy_flag = Arc::new(AtomicBool::new(initially_privacy));
    let net_flag = Arc::new(AtomicBool::new(initially_net));

    let latest_ref = latest.clone();
    let wake_ref = wake_event.clone();
    let active_ref = active_flag.clone();
    let battery_ref = battery_flag.clone();
    let privacy_ref = privacy_flag.clone();
    let net_ref = net_flag.clone();

    let _ = std::thread::Builder::new()
        .name("sys-monitor".to_string())
        .stack_size(256 * 1024)
        .spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let mut sampler = CpuSampler::default();
            let _ = &mut sampler;
            let mut net_sampler = crate::services::power_suite::NetThroughputSampler::default();
            let mut audio_enum: Option<IMMDeviceEnumerator> = None;
            let mut audio_enum_tried = false;
            let mut reg_watcher: Option<ConsentRegWatcher> = None;
            let mut last: Option<SystemStats> = None;

            loop {
                let want_sys = active_ref.load(Ordering::Relaxed);
                let want_bat = battery_ref.load(Ordering::Relaxed);
                let want_priv = privacy_ref.load(Ordering::Relaxed);
                let want_net = net_ref.load(Ordering::Relaxed);

                if want_priv {
                    if !audio_enum_tried {
                        audio_enum_tried = true;
                        audio_enum = unsafe {
                            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
                        };
                    }
                    if reg_watcher.is_none() {
                        reg_watcher = ConsentRegWatcher::new();
                    }
                } else {
                    reg_watcher = None;
                }

                let mut active_download = false;
                if want_sys || want_bat || want_priv || want_net {
                    let (has_battery, battery_percent, is_charging) = if want_bat || want_sys {
                        read_power()
                    } else {
                        (false, 100, true)
                    };
                    let (cpu_percent, ram_percent, ram_used_gb, ram_total_gb) = if want_sys {
                        let (rp, ru, rt) = read_memory();
                        (0, rp, ru, rt)
                    } else {
                        (0, 0, 0.0, 0.0)
                    };
                    let (camera_active, mic_active) = if want_priv {
                        read_privacy_dots(&audio_enum)
                    } else {
                        (false, false)
                    };
                    let (net_down_kbps, net_up_kbps) = if want_net {
                        net_sampler.sample_kbps()
                    } else {
                        (0, 0)
                    };
                    active_download = net_down_kbps >= 20;

                    let stats = SystemStats {
                        has_battery,
                        battery_percent,
                        is_charging,
                        cpu_percent,
                        ram_percent,
                        ram_used_gb,
                        ram_total_gb,
                        camera_active,
                        mic_active,
                        net_down_kbps,
                        net_up_kbps,
                    };
                    if last.as_ref() != Some(&stats) {
                        last = Some(stats.clone());
                        if let Ok(mut g) = latest_ref.lock() {
                            *g = stats;
                        }
                        unsafe {
                            let _ = PostMessageW(
                                HWND(hwnd_raw as *mut _),
                                msg_id,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }

                // Event-driven kernel wait!
                // - Active download (>= 20 KB/s): 1.5s live speed update
                // - Quiet network / RAM telemetry ON: 3.5s..5s sparse check (0 UI wakeups while quiet!)
                let wait_ms: u32 = if active_download {
                    1_500
                } else if want_net {
                    3_500
                } else if want_sys {
                    5_000
                } else if want_priv {
                    if reg_watcher.is_some() { 15_000 } else { 3_000 }
                } else if want_bat {
                    60_000
                } else {
                    INFINITE
                };

                unsafe {
                    if let Some(ref watcher) = reg_watcher {
                        let handles = [wake_ref.raw(), watcher.event_handle()];
                        let res = WaitForMultipleObjects(&handles, false, wait_ms);
                        // WAIT_OBJECT_0 + 1 == 1 means Registry key changed; re-arm immediately!
                        if res.0 == 1 {
                            watcher.rearm();
                        }
                    } else {
                        let handles = [wake_ref.raw()];
                        let _ = WaitForMultipleObjects(&handles, false, wait_ms);
                    }
                }
            }
        });

    SystemController {
        latest,
        wake_event,
        active_flag,
        battery_flag,
        privacy_flag,
        net_flag,
    }
}

/// Reads Windows Apps Light/Dark theme from HKCU Personalize once (zero polling, 0% CPU).
pub fn is_windows_light_theme() -> bool {
    let mut hkey = HKEY::default();
    let sub = windows::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let open = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub, 0, KEY_READ, &mut hkey) };
    if open.is_err() {
        return false;
    }
    let mut val: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let mut kind = REG_VALUE_TYPE(0);
    let q = unsafe {
        RegQueryValueExW(
            hkey,
            windows::core::w!("AppsUseLightTheme"),
            None,
            Some(&mut kind),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    q.is_ok() && val != 0
}

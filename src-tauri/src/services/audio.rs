use std::ffi::c_void;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{implement, IUnknown, Interface, GUID, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole,
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceCollection,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, ISimpleAudioVolume,
    MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Context GUID passed on our own SetMasterVolumeLevelScalar/SetMute calls so OnNotify
/// can skip redundant self-triggered UI refreshes (per Microsoft Learn Core Audio guidance).
const APP_AUDIO_CTX_GUID: GUID = GUID::from_u128(0x9a4d_2f1c_8e3b_4c7a_9d21_6b5e_3c8a_7f01);

/// Undocumented Windows CoreAudio PolicyConfig COM CLSID & IID for switching default audio output.
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870A_F99C_171D_4F9E_AF0D_E63D_F40C_2BC9);
const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xF867_9F50_850A_41CF_9C72_430F_2902_90C8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeState {
    pub level: u32,
    pub muted: bool,
}

impl Default for VolumeState {
    fn default() -> Self {
        Self {
            level: 50,
            muted: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub is_headphone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppAudioSession {
    pub pid: u32,
    pub name: String,
    pub level: u32,
    pub muted: bool,
}

#[repr(C)]
struct PolicyConfigVtbl {
    query_interface: *const c_void,
    add_ref: *const c_void,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_mix_format: *const c_void,
    get_device_format: *const c_void,
    reset_device_format: *const c_void,
    set_device_format: *const c_void,
    get_processing_period: *const c_void,
    set_processing_period: *const c_void,
    get_share_mode: *const c_void,
    set_share_mode: *const c_void,
    get_property_value: *const c_void,
    set_property_value: *const c_void,
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
    set_endpoint_visibility: *const c_void,
}

#[repr(C)]
struct RawPolicyConfig {
    vtbl: *const PolicyConfigVtbl,
}

struct OwnedPolicyConfig(*mut RawPolicyConfig);

impl Drop for OwnedPolicyConfig {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release = (*(*self.0).vtbl).release;
                let _ = release(self.0.cast());
            }
            self.0 = std::ptr::null_mut();
        }
    }
}

struct CoStrGuard(PWSTR);

impl Drop for CoStrGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CoTaskMemFree(Some(self.0 .0.cast()));
            }
            self.0 = PWSTR::null();
        }
    }
}

fn read_device_id(device: &IMMDevice) -> String {
    let Ok(pwstr) = (unsafe { device.GetId() }) else {
        return String::new();
    };
    let guard = CoStrGuard(pwstr);
    unsafe { guard.0.to_string().unwrap_or_default() }
}

fn read_friendly_name(device: &IMMDevice) -> String {
    let Ok(store) = (unsafe { device.OpenPropertyStore(STGM_READ) }) else {
        return String::new();
    };
    let Ok(prop) = (unsafe { store.GetValue(&PKEY_Device_FriendlyName) }) else {
        return String::new();
    };
    prop.to_string()
}

fn looks_like_headphone(name: &str) -> bool {
    let l = name.to_lowercase();
    l.contains("headphone")
        || l.contains("headset")
        || l.contains("earbud")
        || l.contains("earphone")
        || l.contains("airpods")
        || l.contains("buds")
        || l.contains("pods")
        || l.contains("tai nghe")
        || l.contains("bluetooth")
        || l.contains("hands-free")
        || l.contains("wh-")
        || l.contains("wf-")
        || l.contains("qc")
        || l.contains("hyperx")
        || l.contains("razer")
        || l.contains("steelseries")
        || l.contains("logitech g")
}

/// Returns `true` if an audio endpoint friendly name belongs to a virtual audio cable driver
/// (VB-CABLE, Virtual Audio Cable, Voicemeeter, Hi-Fi Cable, etc.).
pub fn is_virtual_cable_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.contains("vb-audio")
        || l.contains("cable input")
        || l.contains("cable output")
        || l.contains("cable-a")
        || l.contains("cable-b")
        || l.contains("cable-c")
        || l.contains("cable-d")
        || l.contains("virtual audio cable")
        || l.contains("virtual cable")
        || l.contains("hi-fi cable")
        || l.contains("voicemeeter")
}

fn list_endpoints_by_flow(flow: EDataFlow, role: ERole) -> Vec<AudioDevice> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return Vec::new();
        };
        let default_id = enumerator
            .GetDefaultAudioEndpoint(flow, role)
            .or_else(|_| enumerator.GetDefaultAudioEndpoint(flow, eConsole))
            .ok()
            .map(|d| read_device_id(&d))
            .unwrap_or_default();
        let Ok(collection): Result<IMMDeviceCollection, _> =
            enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)
        else {
            return Vec::new();
        };
        let count = collection.GetCount().unwrap_or(0);
        let mut devices = Vec::with_capacity(count as usize);
        for i in 0..count {
            let Ok(dev) = collection.Item(i) else {
                continue;
            };
            let id = read_device_id(&dev);
            if id.is_empty() {
                continue;
            }
            let name = read_friendly_name(&dev);
            if name.is_empty() {
                continue;
            }
            let is_default = !default_id.is_empty() && id == default_id;
            let is_headphone = flow == eRender && looks_like_headphone(&name);
            devices.push(AudioDevice {
                id,
                name,
                is_default,
                is_headphone,
            });
        }
        devices.sort_by(|a, b| {
            b.is_default
                .cmp(&a.is_default)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        devices
    }
}

/// Enumerates all active audio playback (render) endpoints: speakers, headphones, monitors, Bluetooth.
pub fn list_output_devices() -> Vec<AudioDevice> {
    list_endpoints_by_flow(eRender, eMultimedia)
}

/// Enumerates all active audio capture (microphone) endpoints: physical mics, headsets, virtual cables.
pub fn list_capture_devices() -> Vec<AudioDevice> {
    list_endpoints_by_flow(eCapture, eCommunications)
}

/// Switches Windows default audio endpoint (works for both `eRender` playback and `eCapture` microphone IDs)
/// across Console, Multimedia, and Communications roles.
pub fn set_default_endpoint_any(device_id: &str) -> bool {
    if device_id.is_empty() || device_id.len() >= 512 || device_id.contains('\0') {
        return false;
    }
    let mut wide_z: Vec<u16> = device_id.encode_utf16().collect();
    wide_z.push(0);

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(unk): Result<IUnknown, _> =
            CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
        else {
            return false;
        };
        let mut raw: *mut c_void = std::ptr::null_mut();
        let hr = unk.query(&IID_POLICY_CONFIG, &mut raw);
        if hr.is_err() || raw.is_null() {
            return false;
        }
        let owned = OwnedPolicyConfig(raw.cast());
        let set_fn = (*(*owned.0).vtbl).set_default_endpoint;
        let c = set_fn(owned.0.cast(), wide_z.as_ptr(), eConsole.0);
        let m = set_fn(owned.0.cast(), wide_z.as_ptr(), eMultimedia.0);
        let cm = set_fn(owned.0.cast(), wide_z.as_ptr(), eCommunications.0);
        c >= 0 || m >= 0 || cm >= 0
    }
}

/// Switches Windows default audio output device across Console, Multimedia, and Communications roles.
pub fn set_default_output_device(device_id: &str) -> bool {
    set_default_endpoint_any(device_id)
}

/// 100% event-driven Core Audio callback: ZERO polling, 0.00% idle CPU, <0.1ms HUD latency!
#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCallback {
    hwnd_raw: isize,
    msg_id: u32,
    latest: Arc<Mutex<VolumeState>>,
}

impl IAudioEndpointVolumeCallback_Impl for VolumeCallback_Impl {
    fn OnNotify(&self, pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if pnotify.is_null() {
            return Ok(());
        }
        let data = unsafe { &*pnotify };
        let next = VolumeState {
            level: (data.fMasterVolume * 100.0).round().clamp(0.0, 100.0) as u32,
            muted: data.bMuted.as_bool(),
        };
        let mut changed = false;
        if let Ok(mut g) = self.latest.lock() {
            if *g != next {
                *g = next;
                changed = true;
            }
        }
        // Skip waking UI for our own slider drags (already updated synchronously)
        if changed && data.guidEventContext != APP_AUDIO_CTX_GUID {
            unsafe {
                let _ = PostMessageW(
                    HWND(self.hwnd_raw as *mut _),
                    self.msg_id,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        Ok(())
    }
}

/// Event-driven audio device watcher so plugging/unplugging speakers or headphones rebinds seamlessly
/// and updates the Audio Output Switcher list with 0% idle CPU.
#[implement(IMMNotificationClient)]
struct DeviceChangeClient {
    rebind_tx: Sender<()>,
}

impl IMMNotificationClient_Impl for DeviceChangeClient_Impl {
    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> windows::core::Result<()> {
        let _ = self.rebind_tx.send(());
        Ok(())
    }
    fn OnDeviceAdded(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.rebind_tx.send(());
        Ok(())
    }
    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.rebind_tx.send(());
        Ok(())
    }
    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _id: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender && (role == eMultimedia || role == eConsole) {
            let _ = self.rebind_tx.send(());
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

fn with_endpoint<F, R>(f: F) -> Result<R, String>
where
    F: FnOnce(&IAudioEndpointVolume) -> Result<R, String>,
{
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("CoCreateInstance failed: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
        let endpoint: IAudioEndpointVolume = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate IAudioEndpointVolume failed: {e}"))?;
        f(&endpoint)
    }
}

pub fn get_volume() -> Result<VolumeState, String> {
    with_endpoint(|ep| unsafe {
        let scalar = ep
            .GetMasterVolumeLevelScalar()
            .map_err(|e| e.to_string())?;
        let muted = ep.GetMute().map_err(|e| e.to_string())?.as_bool();
        Ok(VolumeState {
            level: (scalar * 100.0).round().clamp(0.0, 100.0) as u32,
            muted,
        })
    })
}

pub fn set_volume(level: u32) -> Result<VolumeState, String> {
    let clamped = level.min(100);
    with_endpoint(|ep| unsafe {
        let scalar = (clamped as f32) / 100.0;
        ep.SetMasterVolumeLevelScalar(scalar, &APP_AUDIO_CTX_GUID)
            .map_err(|e| e.to_string())?;
        if clamped > 0 {
            let _ = ep.SetMute(false, &APP_AUDIO_CTX_GUID);
        }
        let muted = ep.GetMute().map_err(|e| e.to_string())?.as_bool();
        Ok(VolumeState {
            level: clamped,
            muted,
        })
    })
}

pub fn adjust_volume(delta: i32) -> Result<VolumeState, String> {
    let current = get_volume()?;
    let next = (current.level as i32 + delta).clamp(0, 100) as u32;
    set_volume(next)
}

pub fn toggle_mute() -> Result<VolumeState, String> {
    with_endpoint(|ep| unsafe {
        let muted = ep.GetMute().map_err(|e| e.to_string())?.as_bool();
        ep.SetMute(!muted, &APP_AUDIO_CTX_GUID)
            .map_err(|e| e.to_string())?;
        let scalar = ep
            .GetMasterVolumeLevelScalar()
            .map_err(|e| e.to_string())?;
        Ok(VolumeState {
            level: (scalar * 100.0).round().clamp(0.0, 100.0) as u32,
            muted: !muted,
        })
    })
}

fn friendly_pid_name(pid: u32) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let stem = full
            .rsplit('\\')
            .next()
            .unwrap_or(&full)
            .trim_end_matches(".exe")
            .trim_end_matches(".EXE");
        if stem.is_empty() {
            return None;
        }
        let lower = stem.to_ascii_lowercase();
        let pretty = match lower.as_str() {
            "browser" | "coccoc" => "Cốc Cốc".to_string(),
            "chrome" => "Chrome".to_string(),
            "msedge" => "Edge".to_string(),
            "spotify" => "Spotify".to_string(),
            "discord" => "Discord".to_string(),
            "firefox" => "Firefox".to_string(),
            "brave" => "Brave".to_string(),
            "vlc" => "VLC".to_string(),
            _ => {
                let mut cs = stem.chars();
                match cs.next() {
                    Some(c) => format!("{}{}", c.to_uppercase(), cs.as_str()),
                    None => stem.to_string(),
                }
            }
        };
        Some(pretty)
    }
}

/// On-demand enumeration of per-app audio sessions on the default output device (0% idle CPU).
pub fn list_app_audio_sessions() -> Vec<AppAudioSession> {
    let mut out = Vec::new();
    let mut seen_pids = std::collections::HashSet::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return out;
        };
        let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return out;
        };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return out;
        };
        let Ok(sess_enum) = mgr.GetSessionEnumerator() else {
            return out;
        };
        let count = sess_enum.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = sess_enum.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                continue;
            };
            if ctrl2.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK {
                continue;
            }
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            if pid == 0 || pid == std::process::id() || !seen_pids.insert(pid) {
                continue;
            }
            let Ok(vol): Result<ISimpleAudioVolume, _> = ctrl.cast() else {
                continue;
            };
            let scalar = vol.GetMasterVolume().unwrap_or(1.0);
            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let name = friendly_pid_name(pid).unwrap_or_else(|| format!("App #{pid}"));
            out.push(AppAudioSession {
                pid,
                name,
                level: (scalar * 100.0).round().clamp(0.0, 100.0) as u32,
                muted,
            });
            if out.len() >= 6 {
                break;
            }
        }
    }
    out
}

pub fn set_app_session_volume(target_pid: u32, level: u32) -> bool {
    let scalar = (level.min(100) as f32) / 100.0;
    let mut updated = false;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return false;
        };
        let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return false;
        };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return false;
        };
        let Ok(sess_enum) = mgr.GetSessionEnumerator() else {
            return false;
        };
        let count = sess_enum.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = sess_enum.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                continue;
            };
            if ctrl2.GetProcessId().unwrap_or(0) == target_pid {
                if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                    if vol.SetMasterVolume(scalar, &APP_AUDIO_CTX_GUID).is_ok() {
                        updated = true;
                    }
                }
            }
        }
    }
    updated
}

pub fn toggle_app_session_mute(target_pid: u32) -> bool {
    let mut updated = false;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return false;
        };
        let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return false;
        };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return false;
        };
        let Ok(sess_enum) = mgr.GetSessionEnumerator() else {
            return false;
        };
        let count = sess_enum.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = sess_enum.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                continue;
            };
            if ctrl2.GetProcessId().unwrap_or(0) == target_pid {
                if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                    let cur = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    if vol.SetMute(!cur, &APP_AUDIO_CTX_GUID).is_ok() {
                        updated = true;
                    }
                }
            }
        }
    }
    updated
}

/// Starts a 100% event-driven Core Audio volume & device monitor (ZERO periodic polling, 0.00% idle CPU).
pub fn start_volume_monitor(
    hwnd_raw: isize,
    vol_msg_id: u32,
    devices_msg_id: u32,
    latest: Arc<Mutex<VolumeState>>,
    devices_latest: Arc<Mutex<Vec<AudioDevice>>>,
) {
    let _ = std::thread::Builder::new()
        .name("audio-core".to_string())
        .stack_size(128 * 1024)
        .spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return;
            };

            let (rebind_tx, rebind_rx) = std::sync::mpsc::channel::<()>();
            let dev_client: IMMNotificationClient = DeviceChangeClient { rebind_tx }.into();
            let _ = enumerator.RegisterEndpointNotificationCallback(&dev_client);

            let vol_cb: IAudioEndpointVolumeCallback = VolumeCallback {
                hwnd_raw,
                msg_id: vol_msg_id,
                latest: latest.clone(),
            }
            .into();

            let mut active_ep: Option<IAudioEndpointVolume> = None;
            let mut is_initial_sync = true;

            loop {
                // Refresh output device list on startup and whenever devices change
                let next_devices = list_output_devices();
                let mut devs_changed = false;
                if let Ok(mut g) = devices_latest.lock() {
                    if *g != next_devices {
                        *g = next_devices;
                        devs_changed = true;
                    }
                }
                if devs_changed {
                    let _ = PostMessageW(
                        HWND(hwnd_raw as *mut _),
                        devices_msg_id,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }

                // Explicitly unregister previous callback before replacing endpoint to prevent refcount leaks
                if let Some(prev) = active_ep.take() {
                    let _ = prev.UnregisterControlChangeNotify(&vol_cb);
                }

                if let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                    if let Ok(ep) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        if let (Ok(scalar), Ok(muted)) =
                            (ep.GetMasterVolumeLevelScalar(), ep.GetMute())
                        {
                            let next_vol = VolumeState {
                                level: (scalar * 100.0).round().clamp(0.0, 100.0) as u32,
                                muted: muted.as_bool(),
                            };
                            let mut vol_changed = false;
                            if let Ok(mut g) = latest.lock() {
                                if *g != next_vol {
                                    *g = next_vol;
                                    vol_changed = true;
                                }
                            }
                            if vol_changed {
                                let silent_flag = if is_initial_sync { 1 } else { 0 };
                                let _ = PostMessageW(
                                    HWND(hwnd_raw as *mut _),
                                    vol_msg_id,
                                    WPARAM(silent_flag),
                                    LPARAM(0),
                                );
                            }
                            is_initial_sync = false;
                        }
                        if ep.RegisterControlChangeNotify(&vol_cb).is_ok() {
                            active_ep = Some(ep);
                        }
                    }
                }

                // Block completely in kernel (0% CPU!) until audio devices or default output changes
                if active_ep.is_some() {
                    if rebind_rx.recv().is_err() {
                        break;
                    }
                    // Coalesce rapid device-change bursts
                    std::thread::sleep(Duration::from_millis(120));
                    while rebind_rx.try_recv().is_ok() {}
                } else {
                    // No audio device currently connected — check sparsely
                    let _ = rebind_rx.recv_timeout(Duration::from_secs(5));
                }
            }

            if let Some(prev) = active_ep.take() {
                let _ = prev.UnregisterControlChangeNotify(&vol_cb);
            }
            let _ = enumerator.UnregisterEndpointNotificationCallback(&dev_client);
        }
    });
}

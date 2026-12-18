use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickApp {
    pub id: String,
    pub name: String,
    pub target: String,
    pub icon: String,
    pub color: String,
    #[serde(default)]
    pub show_on_bar: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub ui_style: String,           // "vision" | "industrial" | "velvet" | "classic"
    pub glass_preset: String,       // "liquid" | "frosted" | "smoked" | "crystal"
    pub glass_theme: String,        // "dark" | "light" | "auto"
    pub glass_blur: f32,            // 0.0..36.0 px Gaussian blur radius
    pub glass_opacity: f32,         // 0.20..0.88
    pub specular_intensity: f32,    // 0.0..1.0
    pub glass_prismatic: f32,       // 0.0..1.0 chromatic prismatic rim light
    pub glass_cursor_sheen: bool,   // interactive cursor-tracking specular sheen
    pub glass_tint_mode: String,    // "clear" | "album" | "ice" | "violet" | "warm"
    pub glass_tint_strength: f32,   // 0.0..1.0 glass tint intensity
    pub glass_border_width: f32,    // 0.5..2.2 DIP rim stroke weight
    pub glass_corner_softness: f32, // 0.5..1.35 corner radius multiplier
    pub shadow_intensity: f32,      // 0.0..1.0 (0.0 = Off)
    pub accent_color: String,       // hex color
    pub dock_position: String,      // "taskbar-left" | "top-center" | "top-left" | "top-right" | "custom"
    pub top_offset: i32,            // 0..60
    pub horizontal_offset: i32,     // -300..300
    pub custom_x: i32,              // legacy primary-monitor DIP anchor X (-1 = unset)
    pub custom_y: i32,              // legacy primary-monitor DIP anchor Y (-1 = unset)
    pub custom_screen_x: Option<i32>, // multi-monitor virtual-screen physical anchor X (supports negative coords)
    pub custom_screen_y: Option<i32>, // multi-monitor virtual-screen physical anchor Y (supports negative coords)
    pub monitor_anchor_x: Option<i32>, // virtual-screen physical X identifying the target monitor for presets
    pub monitor_anchor_y: Option<i32>, // virtual-screen physical Y identifying the target monitor for presets
    pub scale: f32,                 // 0.85..1.25
    pub hover_to_open: bool,        // auto-expand on hover
    pub hover_open_delay_ms: u32,   // 0..1000
    pub instant_collapse: bool,     // collapse immediately when cursor leaves border
    pub auto_collapse_ms: u32,      // 0..12000 (used when instant_collapse is false)
    pub clock_24h: bool,
    pub show_clock: bool,
    pub show_weather: bool,
    pub show_battery: bool,
    pub show_sys_stats: bool,
    pub show_net_speed: bool,
    pub show_dday_badge: bool,
    pub enable_quick_cmd_hotkey: bool,
    pub quick_cmd_mods: u32,        // Win32 MOD_ALT=1, MOD_CONTROL=2, MOD_SHIFT=4, MOD_WIN=8
    pub quick_cmd_vk: u32,          // Win32 Virtual-Key code (default 0x20 = VK_SPACE)
    pub show_ram_pill: bool,
    pub show_media_in_idle: bool,
    pub show_lyrics: bool,          // synced lyrics in expanded Now Playing (Spotify/YouTube)
    pub show_lyrics_in_idle: bool,  // replace collapsed idle pill widgets with live lyric pill when playing
    pub lyrics_show_icon: bool,     // show album art circle on left of lyric pill (false = pure centered lyrics)
    pub lyrics_idle_lines: u8,      // 1..=3 lines visible in collapsed lyric pill
    pub lyrics_dynamic_width: bool,   // true = spring-stretch pill width to each sentence; false = fixed per-song width
    pub lyrics_align: String,         // "left" | "center" | "right"
    pub lyrics_transition: String,    // "fade" | "slide" | "wipe" | "none" (1-line compact mode only)
    pub lyrics_transition_speed: f32, // 0.3..2.5 (1.0 = normal ~320ms, <1 slower, >1 snappier)
    pub lyrics_offset_secs: f32,      // -2.0..2.0s manual sync fine-tune (+delays lyrics, -advances)
    pub show_volume_hud: bool,
    pub ambient_glow: bool,
    pub enable_island: bool,
    pub enable_dock: bool,
    pub dock_bottom_offset: i32,    // 4..64
    pub dock_icon_size: u32,        // 32..64
    pub dock_magnification: f32,    // 1.0..1.55
    pub dock_show_running_apps: bool,
    pub dock_show_dynamic_pill: bool,
    pub auto_hide_win_taskbar: bool,
    // Performance, Refresh Rate (60Hz-360Hz+), Memory & Crisp Typography
    pub target_fps: u32,            // 0 = Auto (monitor native Hz), or 30..500
    pub hit_test_hz: u32,           // 0 = Auto (monitor native Hz up to 360), or 30..500
    pub uncap_fps: bool,            // true = pass --disable-frame-rate-limit on launch
    pub animation_speed: f32,       // 0.3..2.0 (1.0 = normal, >1 = snappier)
    pub reduce_motion: bool,        // disable spring animations
    pub memory_mode: String,        // "ultra-low" | "balanced" | "performance"
    pub font_family: String,        // "Segoe UI Variable Text" | "Inter" | custom
    pub font_scale: f32,            // 0.85..1.35
    pub font_weight: u16,           // 400..700
    pub font_sharpness: String,     // "crisp" | "smooth" | "native"
    pub show_fps_overlay: bool,     // live FPS readout in Studio / idle
    pub fullscreen_auto_hide: bool, // auto-hide when a fullscreen game or video is active
    pub ghost_mode: bool,           // exclude Island from screenshots / screen capture
    pub show_privacy_dots: bool,    // show green (camera) / orange (mic) privacy dots
    pub show_notifications: bool,   // show Dynamic Island popups for IG/FB/Messenger/Windows toasts
    pub show_btn_caffeine: bool,     // show Caffeine icon beside Settings on Expanded Island
    pub show_btn_airclip: bool,      // show AirClip QR icon beside Settings on Expanded Island
    pub show_btn_ocr: bool,          // show Screen OCR icon beside Settings on Expanded Island
    pub show_btn_color_picker: bool, // show Color Picker icon beside Settings on Expanded Island
    pub show_btn_drawer: bool,       // show Productivity Drawer icon beside Settings on Expanded Island
    pub show_btn_boost: bool,        // show PC Boost icon beside Settings on Expanded Island
    pub show_btn_audio: bool,        // show Audio Mixer icon beside Settings on Expanded Island
    pub show_btn_qr_scan: bool,      // show Screen QR Scanner icon on Quick Bar / Rail
    pub show_btn_calendar: bool,     // show Lunar Calendar & D-Day icon on Quick Bar / Rail
    pub show_btn_quick_cmd: bool,    // show Quick Command (Alt+Space) icon on Quick Bar / Rail
    pub notif_duration_ms: u32,     // 2000..15000ms auto-dismiss delay for notifications
    pub start_with_windows: bool,   // launch automatically on Windows login
    pub language: String,           // "en" | "vi" | "zh"
    pub cleaner_temp_min_age_hours: u32, // minimum file age (hours) before deleting Temp files
    pub enabled_tabs: Vec<String>,
    pub quick_apps: Vec<QuickApp>,
    pub sticky_notes: Vec<String>,
    pub dday_events: Vec<crate::services::power_suite::DDayEvent>,
    pub airclip_device_id: String,
    pub airclip_device_name: String,
    pub airclip_discoverable: bool,
    pub airclip_auto_clip_sync: bool,
    pub airclip_trusted_peers: Vec<crate::services::airclip::TrustedPeer>,
    pub borderless_enabled: bool,
    pub borderless_security_key: String,
    pub borderless_remote_edge: u8, // 0=Left, 1=Right, 2=Top, 3=Bottom
    pub borderless_wrap_mouse: bool,
    pub borderless_share_clipboard: bool,
    #[serde(default)]
    pub borderless_last_peer: String,
    #[serde(default)]
    pub borderless_audio_speaker: bool,
    #[serde(default)]
    pub borderless_audio_mic: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            ui_style: "velvet".to_string(),
            glass_preset: "liquid".to_string(),
            glass_theme: "dark".to_string(),
            glass_blur: 10.0,
            glass_opacity: 0.52,
            specular_intensity: 0.88,
            glass_prismatic: 0.55,
            glass_cursor_sheen: true,
            glass_tint_mode: "album".to_string(),
            glass_tint_strength: 0.35,
            glass_border_width: 1.25,
            glass_corner_softness: 1.0,
            shadow_intensity: 0.48,
            accent_color: "#22d3ee".to_string(),
            dock_position: "top-center".to_string(),
            top_offset: 10,
            horizontal_offset: 0,
            custom_x: -1,
            custom_y: -1,
            custom_screen_x: None,
            custom_screen_y: None,
            monitor_anchor_x: None,
            monitor_anchor_y: None,
            scale: 1.0,
            hover_to_open: true,
            hover_open_delay_ms: 90,
            instant_collapse: true,
            auto_collapse_ms: 120,
            clock_24h: true,
            show_clock: true,
            show_weather: true,
            show_battery: true,
            show_sys_stats: true,
            show_net_speed: true,
            show_dday_badge: true,
            enable_quick_cmd_hotkey: true,
            quick_cmd_mods: 0x0001, // Alt
            quick_cmd_vk: 0x20,     // Space
            show_ram_pill: false,
            show_media_in_idle: true,
            show_lyrics: true,
            show_lyrics_in_idle: true,
            lyrics_show_icon: false,
            lyrics_idle_lines: 1,
            lyrics_dynamic_width: true,
            lyrics_align: "center".to_string(),
            lyrics_transition: "fade".to_string(),
            lyrics_transition_speed: 1.0,
            lyrics_offset_secs: 0.0,
            show_volume_hud: true,
            ambient_glow: true,
            enable_island: true,
            enable_dock: false,
            dock_bottom_offset: 10,
            dock_icon_size: 46,
            dock_magnification: 1.36,
            dock_show_running_apps: true,
            dock_show_dynamic_pill: true,
            auto_hide_win_taskbar: false,
            target_fps: 0,
            hit_test_hz: 0,
            uncap_fps: false,
            animation_speed: 1.0,
            reduce_motion: false,
            memory_mode: "ultra-low".to_string(),
            font_family: "Segoe UI Variable Text".to_string(),
            font_scale: 1.0,
            font_weight: 500,
            font_sharpness: "crisp".to_string(),
            show_fps_overlay: false,
            fullscreen_auto_hide: true,
            ghost_mode: false,
            show_privacy_dots: true,
            show_notifications: true,
            show_btn_caffeine: true,
            show_btn_airclip: true,
            show_btn_ocr: true,
            show_btn_color_picker: true,
            show_btn_drawer: true,
            show_btn_boost: true,
            show_btn_audio: true,
            show_btn_qr_scan: true,
            show_btn_calendar: true,
            show_btn_quick_cmd: true,
            notif_duration_ms: 5000,
            start_with_windows: false,
            language: "en".to_string(),
            cleaner_temp_min_age_hours: 24,
            enabled_tabs: vec![
                "media".to_string(),
                "timer".to_string(),
                "apps".to_string(),
                "clipboard".to_string(),
            ],
            quick_apps: vec![
                QuickApp {
                    id: "explorer".to_string(),
                    name: "Files".to_string(),
                    target: "explorer.exe".to_string(),
                    icon: "folder".to_string(),
                    color: "#38bdf8".to_string(),
                    show_on_bar: false,
                },
                QuickApp {
                    id: "terminal".to_string(),
                    name: "Terminal".to_string(),
                    target: "wt.exe".to_string(),
                    icon: "terminal".to_string(),
                    color: "#a78bfa".to_string(),
                    show_on_bar: false,
                },
                QuickApp {
                    id: "taskmgr".to_string(),
                    name: "Task Mgr".to_string(),
                    target: "taskmgr.exe".to_string(),
                    icon: "activity".to_string(),
                    color: "#34d399".to_string(),
                    show_on_bar: false,
                },
            ],
            sticky_notes: Vec::new(),
            dday_events: Vec::new(),
            airclip_device_id: crate::services::airclip::generate_device_id(),
            airclip_device_name: crate::services::airclip::default_device_name(),
            airclip_discoverable: true,
            airclip_auto_clip_sync: false,
            airclip_trusted_peers: Vec::new(),
            borderless_enabled: false,
            borderless_security_key: crate::services::borderless::generate_security_key(),
            borderless_remote_edge: crate::services::borderless::EDGE_RIGHT,
            borderless_wrap_mouse: false,
            borderless_share_clipboard: true,
            borderless_last_peer: String::new(),
            borderless_audio_speaker: false,
            borderless_audio_mic: false,
        }
    }
}

fn config_file_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("Quanamic").join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_file_path();
    // Guard against oversized/corrupted config files (max 256 KB)
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() <= 262_144 {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(mut parsed) = serde_json::from_str::<AppConfig>(&content) {
                    let mut patched = false;
                    if parsed.airclip_device_id.trim().is_empty() {
                        parsed.airclip_device_id = crate::services::airclip::generate_device_id();
                        patched = true;
                    }
                    if parsed.airclip_device_name.trim().is_empty() {
                        parsed.airclip_device_name =
                            crate::services::airclip::default_device_name();
                        patched = true;
                    }
                    if parsed.borderless_security_key.trim().is_empty() {
                        parsed.borderless_security_key =
                            crate::services::borderless::generate_security_key();
                        patched = true;
                    }
                    if patched {
                        let _ = save_config(&parsed);
                    }
                    return parsed;
                }
            }
        }
    }
    let default = AppConfig::default();
    let _ = save_config(&default);
    default
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

mod icons;

use icons::*;
use crate::cleaner::models::{
    format_bytes, CleanerPhase, CleanerSnapshot, CleanupCategoryId, CleanupRiskLevel,
    ExecutionStatus,
};
use crate::core::config::{AppConfig, QuickApp};
use crate::core::i18n::{self, Lang};
use crate::core::perf::HardwareProfile;
use crate::graphics::renderer::{DecodedArt, LiquidGlassExtras, NativeRenderer, Rgba, TextAlign};
use crate::services::airclip::{IncomingOfferInfo, NearbyPeer, QrMatrix, TransferProgressInfo};
use crate::services::audio::{AppAudioSession, AudioDevice, VolumeState};
use crate::services::borderless::{
    BorderlessPeer, EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP,
};
use crate::services::borderless_audio::BorderlessAudioDiagnostics;
use crate::services::dev_ocr::ListeningPort;
use crate::services::lyrics::{LyricStatus, TrackLyrics};
use crate::services::media::{MediaCommand, MediaInfo};
use crate::services::notifications::NotifBanner;
use crate::services::sounds::SystemSound;
use crate::services::system::SystemStats;
use crate::services::tools::{ClipboardHistory, ColorSample, FileShelf};
use crate::services::weather::{WeatherInfo, WeatherKind};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const CANVAS_W: f32 = 640.0;
pub const CANVAS_H: f32 = 460.0;

#[derive(Clone, Copy, Debug)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StudioTab {
    Engine,
    Glass,
    Island,
    Cleaner,
    Borderless,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiStyle {
    VisionPearl,
    IndustrialTe,
    AuroraVelvet,
    ClassicLiquid,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CleanerSubTab {
    Boost,
    DeepClean,
    Processes,
    Startup,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FieldId {
    AnimSpeed,
    LyricsTransSpeed,
    LyricsOffset,
    FontScale,
    FontWeight,
    GlassOpacity,
    GlassBlur,
    Specular,
    GlassPrismatic,
    GlassTintStrength,
    GlassBorderWidth,
    GlassCornerSoftness,
    Shadow,
    HoverDelay,
    AutoCollapse,
    NotifDuration,
    IslandScale,
    QuickAppName,
    QuickAppTarget,
    FontSearch,
    StickyNoteInput,
    QuickCommandInput,
    DDayInput,
    CustomQrInput,
    AirClipManualHost,
    BorderlessKey,
    BorderlessHost,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SliderId {
    Seek,
    Volume,
    Brightness,
    AppVolume(u32),
    AnimSpeed,
    LyricsTransSpeed,
    LyricsOffset,
    FontScale,
    FontWeight,
    GlassOpacity,
    GlassBlur,
    Specular,
    GlassPrismatic,
    GlassTintStrength,
    GlassBorderWidth,
    GlassCornerSoftness,
    Shadow,
    HoverDelay,
    AutoCollapse,
    NotifDuration,
    IslandScale,
}

#[derive(Clone, Debug)]
pub enum WidgetAction {
    MediaPrev,
    MediaToggle,
    MediaNext,
    MediaSwitch,
    ActivateMediaSource,
    ToggleMute,
    ToggleAudioPicker,
    ToggleQuickLauncher,
    SetDrawerTab(u8),
    ShelfCopyFile(String),
    ShelfDragFile(String),
    ShelfDragAll,
    ShelfOpenFile(String),
    ShelfRemove(usize),
    ShelfClear,
    ClipboardCopy(String),
    ClipboardRemove(usize),
    ToggleAppMute(u32),
    ToggleCaffeine,
    SetCaffeineMins(u32),
    TimerStartMins(u32),
    TimerTogglePause,
    TimerReset,
    StartColorPicker,
    CancelColorPicker,
    StartScreenOcr,
    CancelScreenOcr,
    StartScreenQrScan,
    CancelScreenQrScan,
    GenerateCustomQr,
    GenerateQrFromClipboard,
    ClearCustomQr,
    ToggleBrightnessMode,
    OpenCalendarDrawer,
    CalPrevMonth,
    CalNextMonth,
    CalPrevYear,
    CalNextYear,
    CalToday,
    CalSelectDay(u32),
    CalCopySelectedDate,
    CalJumpToEvent(usize),
    DDayAdd,
    DDayRemove(usize),
    ToggleQuickCommand,
    CloseQuickCommand,
    ExecQuickCommand,
    ExecQuickCommandAt(usize),
    FlushDnsAndPing,
    ToggleNetSpeed,
    ToggleDDayBadge,
    ToggleQuickCmdHotkey,
    SetQuickHotkeyPreset(u32, u32),
    StartRecordQuickHotkey,
    ToggleAirClip,
    AirClipScanPeers,
    AirClipToggleManual,
    AirClipPairManual,
    AirClipSendClipboard(String),
    AirClipSendShelf(String),
    AirClipRespondOffer {
        offer_id: String,
        accept: bool,
        trust: bool,
    },
    ToggleAirClipDiscoverable,
    ToggleAirClipAutoSync,
    BorderlessToggle,
    BorderlessNewKey,
    BorderlessCopyKey,
    BorderlessPasteKey,
    BorderlessSetEdge(u8),
    BorderlessToggleWrap,
    BorderlessToggleClip,
    BorderlessScanPeers,
    BorderlessConnectHost(String),
    BorderlessConnectManual,
    BorderlessSwitchRemote,
    BorderlessReturnLocal,
    BorderlessToggleAudioSpeaker,
    BorderlessToggleAudioMic,
    BorderlessToggleVoiceRec,
    BorderlessRefreshAudio,
    ToggleTopBtn(u8),
    NoteAdd,
    NoteRemove(usize),
    LaunchQuickApp(String),
    OpenQuickEditor,
    CloseQuickEditor,
    QuickSelectIcon(&'static str),
    QuickAddApp,
    QuickRemoveApp(usize),
    QuickToggleOnBar(usize),
    QuickPinInstalled(usize),
    QuickEditorTab(u8),
    SelectAudioDevice(String),
    OpenStudio,
    CloseStudio,
    CollapseAll,
    SelectTab(StudioTab),
    TrimRam,
    ResetConfig,
    SetMemoryMode(&'static str),
    SetFontSharpness(&'static str),
    SetFontFamily(&'static str),
    ToggleFontPicker,
    SetFontFilter(u8),
    ClearFontSearch,
    DownloadFont(&'static str),
    DeleteFont(&'static str),
    SetUiStyle(&'static str),
    SetGlassPreset(&'static str),
    SetGlassTheme(&'static str),
    SetGlassTintMode(&'static str),
    ToggleCursorSheen,
    ToggleAmbientGlow,
    SetAccent(&'static str),
    SetDockPosition(&'static str),
    ToggleHoverOpen,
    ToggleInstantCollapse,
    ToggleLyrics,
    ToggleLyricsInIdle,
    ToggleLyricsIcon,
    SetLyricsIdleLines(u8),
    ToggleLyricsDynamicWidth,
    SetLyricsAlign(&'static str),
    SetLyricsTransition(&'static str),
    ToggleClock,
    ToggleClock24h,
    ToggleWeather,
    ToggleSysStats,
    ToggleBattery,
    TogglePrivacyDots,
    ToggleNotifications,
    OpenNotif,
    DismissNotif,
    ToggleFullscreenHide,
    ToggleGhostMode,
    ToggleStartWithWindows,
    SetLanguage(&'static str),
    CleanerScan,
    CleanerCancel,
    CleanerToggleCat(CleanupCategoryId),
    CleanerToggleDetails(CleanupCategoryId),
    CleanerSelectSafe,
    CleanerSelectAll,
    CleanerDeselectAll,
    CleanerOpenConfirm,
    CleanerCancelConfirm,
    CleanerConfirmDelete,
    CleanerDismissReport,
    CleanerToggleHistory,
    CleanerOpenHandoff,
    PcBoost,
    CleanerSelectSub(CleanerSubTab),
    CleanerInspectCat(CleanupCategoryId),
    CleanerCloseInspect,
    CleanerToggleFile(PathBuf),
    CleanerRefreshProcs,
    CleanerTrimProcess(u32),
    CleanerEndProcess(u32, String),
    CleanerRefreshStartups,
    CleanerToggleStartup(String, bool),
    FocusField(FieldId),
    DragSlider {
        id: SliderId,
        min: f32,
        max: f32,
    },
}

struct HitItem {
    rect: RectF,
    action: WidgetAction,
}

pub enum UiEffect {
    SaveConfig,
    RepositionWindow,
    SetFocusable(bool),
    MediaCmd(MediaCommand),
    SetVolume(u32),
    AdjustVolume(i32),
    ToggleMute,
    RefreshAudioDevices,
    SetAudioOutputDevice(String),
    ApplyGhostMode(bool),
    ApplyStartWithWindows(bool),
    ActivateNotification {
        target_hwnd: isize,
        app_match_hint: String,
    },
    ActivateMediaSource,
    TrimRam,
    ResetConfig,
    CleanerScan,
    CleanerClean(Vec<CleanupCategoryId>, HashSet<PathBuf>),
    CleanerCancel,
    CleanerOpenHandoff,
    PcBoost,
    CleanerRefreshProcs,
    CleanerTrimProcess(u32),
    CleanerEndProcess(u32, String),
    CleanerRefreshStartups,
    CleanerToggleStartup(String, bool),
    LaunchQuickApp(String),
    RefreshInstalledApps,
    DownloadFont(String),
    DeleteFont(String),
    CopyTextToClipboard(String),
    CopyFileToClipboard(String),
    StartFileDragOut(Vec<String>),
    SetAppVolume(u32, u32),
    ToggleAppMute(u32),
    SetCaffeine(bool),
    PlaySound(SystemSound),
    SetColorPickerActive(bool),
    SetOcrActive(bool),
    SetQrScanActive(bool),
    SetBrightness(u8),
    FlushDnsAndPing,
    UpdateQuickCmdHotkey { enable: bool, mods: u32, vk: u32 },
    RestorePreviousWindow,
    ToggleAirClip(bool),
    SyncAirClipShelf,
    AirClipScanPeers,
    AirClipPairManual(String),
    AirClipSendClipboard(String),
    AirClipSendShelf(String),
    AirClipRespondOffer {
        offer_id: String,
        accept: bool,
        trust: bool,
    },
    AirClipSyncIdentity,
    BorderlessToggle(bool),
    BorderlessSyncConfig,
    BorderlessPushLayout,
    BorderlessScanPeers,
    BorderlessConnect(String),
    BorderlessPasteKey,
    BorderlessSwitchRemote,
    BorderlessReturnLocal,
    BorderlessSyncAudio { apply_defaults: bool },
    BorderlessToggleVoiceRec,
}

pub struct CleanerUiState {
    pub snapshot: CleanerSnapshot,
    pub sub_tab: CleanerSubTab,
    pub selected: HashSet<CleanupCategoryId>,
    pub excluded_files: HashSet<PathBuf>,
    pub inspect_cat: Option<CleanupCategoryId>,
    pub expanded_id: Option<CleanupCategoryId>,
    pub confirm_open: bool,
    pub confirm_end_pid: Option<u32>,
    pub history_open: bool,
    pub report_open: bool,
    last_report_id: String,
    last_scan_seen: u64,
}

impl CleanerUiState {
    pub fn new(snapshot: CleanerSnapshot) -> Self {
        Self {
            snapshot,
            sub_tab: CleanerSubTab::Boost,
            selected: HashSet::new(),
            excluded_files: HashSet::new(),
            inspect_cat: None,
            expanded_id: None,
            confirm_open: false,
            confirm_end_pid: None,
            history_open: false,
            report_open: false,
            last_report_id: String::new(),
            last_scan_seen: 0,
        }
    }

    pub fn sync_snapshot(&mut self, snap: CleanerSnapshot) {
        let scan_finished = snap.has_scanned
            && snap.last_scan_unix > 0
            && snap.last_scan_unix != self.last_scan_seen;
        if scan_finished {
            self.last_scan_seen = snap.last_scan_unix;
            self.excluded_files.clear();
            // Default policy: select ONLY Safe categories with reclaimable files.
            self.selected.clear();
            for r in &snap.scan_results {
                if r.risk_level == CleanupRiskLevel::Safe && !r.handoff_only && r.file_count > 0 {
                    self.selected.insert(r.category_id);
                }
            }
        }
        if let Some(ref rep) = snap.last_report {
            if rep.operation_id != self.last_report_id {
                self.last_report_id = rep.operation_id.clone();
                self.confirm_open = false;
                self.inspect_cat = None;
                self.report_open = true;
                for id in &rep.selected_categories {
                    self.selected.remove(id);
                }
            }
        }
        self.snapshot = snap;
    }

    pub fn is_eligible(&self, id: CleanupCategoryId) -> bool {
        self.snapshot
            .scan_results
            .iter()
            .find(|r| r.category_id == id)
            .map(|r| {
                !r.handoff_only
                    && r.file_count > 0
                    && (!r.requires_admin || self.snapshot.is_elevated)
            })
            .unwrap_or(false)
    }

    pub fn selected_ids_ordered(&self) -> Vec<CleanupCategoryId> {
        self.snapshot
            .scan_results
            .iter()
            .filter(|r| self.selected.contains(&r.category_id) && self.is_eligible(r.category_id))
            .map(|r| r.category_id)
            .collect()
    }
}

#[derive(Default)]
struct IdleTextMetrics {
    clk_str: Option<String>,
    clk_w: f32,
    dday_str: Option<String>,
    dday_w: f32,
    weather_str: Option<String>,
    weather_txt_w: f32,
    weather_w: f32,
    bat_str: Option<String>,
    bat_txt_w: f32,
    bat_w: f32,
    sys_str: Option<String>,
    sys_w: f32,
    sys_is_ram_icon: bool,
    net_str: Option<String>,
    net_w: f32,
    fps_str: Option<String>,
    fps_w: f32,
    priv_w: f32,
    right_total: f32,
}

#[derive(Clone, Default)]
struct WrappedBlock {
    lines: Vec<String>,
    widths: Vec<f32>,
    fit_sz: f32,
}

pub struct UiState {
    pub config: AppConfig,
    pub hardware: HardwareProfile,
    pub media: MediaInfo,
    pub lyrics: TrackLyrics,
    pub volume: VolumeState,
    pub audio_devices: Vec<AudioDevice>,
    pub app_audio_sessions: Vec<AppAudioSession>,
    pub stats: SystemStats,
    pub weather: WeatherInfo,
    pub cleaner: CleanerUiState,

    pub expanded: bool,
    pub settings_open: bool,
    pub audio_picker_open: bool,
    pub quick_launcher_open: bool,
    pub drawer_tab: u8, // 0 = Apps, 1 = Share (Shelf + Clip + QR), 2 = Timer, 3 = Notes
    pub shelf: FileShelf,
    pub clipboard: ClipboardHistory,
    pub clip_copied_flash: Option<(String, Instant)>,
    pub note_draft: String,
    pub caffeine_active: bool,
    pub caffeine_until: Option<Instant>,
    pub pomo_total_secs: u32,
    pub pomo_remaining_secs: u32,
    pub pomo_running: bool,
    pub pomo_last_tick: Instant,
    pub color_picker_active: bool,
    pub color_pick_hold_progress: f32,
    pub color_sample: Option<ColorSample>,
    pub airclip_running: bool,
    pub airclip_url: String,
    pub airclip_pin: String,
    pub airclip_qr: Option<QrMatrix>,
    pub airclip_peers: Vec<NearbyPeer>,
    pub airclip_manual_open: bool,
    pub airclip_manual_draft: String,
    pub airclip_offer: Option<IncomingOfferInfo>,
    pub airclip_transfer: Option<TransferProgressInfo>,
    pub borderless_peers: Vec<BorderlessPeer>,
    pub borderless_active_remote: Option<String>,
    pub borderless_host_draft: String,
    pub borderless_status: Option<(String, u8)>, // (message, 0=info, 1=ok, 2=error)
    pub borderless_audio_diag: BorderlessAudioDiagnostics,
    pub borderless_peer_mic_live: bool,
    pub borderless_peer_spk_live: bool,
    pub borderless_peer_audio_note: String,
    pub borderless_voice_recording: bool,
    pub dev_ports: Vec<ListeningPort>,
    pub ocr_stage: u8, // 0=idle, 1=selecting/scanning
    pub ocr_cur_size: (i32, i32),
    pub qr_scan_active: bool,
    pub custom_qr_draft: String,
    pub custom_qr_text: String,
    pub custom_qr_matrix: Option<QrMatrix>,
    pub brightness_mode: bool,
    pub brightness_level: u8,
    pub quick_cmd_open: bool,
    pub quick_cmd_draft: String,
    pub quick_cmd_sel: usize,
    pub quick_hotkey_ok: bool,
    pub recording_hotkey: bool,
    pub cal_view_year: i32,
    pub cal_view_month: u32,
    pub cal_sel_year: i32,
    pub cal_sel_month: u32,
    pub cal_sel_day: u32,
    pub cal_copied_until: Option<Instant>,
    pub dday_draft: String,
    pub windows_light_theme: bool,
    pub quick_editor_open: bool,
    pub quick_editor_tab: u8, // 0 = My Apps, 1 = Pick Installed App, 2 = Add Web Link
    pub qa_draft_name: String,
    pub qa_draft_target: String,
    pub qa_draft_icon: String,
    pub picker_scroll_y: f32,
    pub picker_max_scroll: f32,
    pub font_picker_open: bool,
    pub font_search: String,
    pub font_filter: u8,
    pub font_downloading: Option<String>,
    pub font_failed: Option<String>,
    pub studio_tab: StudioTab,
    pub hovered: bool,
    pub hover_open_at: Option<Instant>,
    pub collapse_at: Option<Instant>,
    pub volume_hud_until: Option<Instant>,
    pub active_notif: Option<NotifBanner>,
    pub notif_until: Option<Instant>,
    pub idle_trim_at: Option<Instant>,

    // Animated spring values (logical px)
    pub cur_w: f32,
    pub cur_h: f32,
    pub cur_r: f32,
    pub cur_x: f32,
    pub expand_up: bool,
    pub anchor_align: u8, // 0 = left, 1 = center, 2 = right
    pub eq_phase: f32,
    pub idle_measured_w: f32,
    idle_width_sig: u64,
    idle_metrics: IdleTextMetrics,

    // Playback position smooth ticker
    pub display_pos_secs: f64,
    pub last_pos_tick: Instant,
    pub seek_hold_until: Option<Instant>,

    // Live synced lyric pill animation & marquee state
    lyric_line_idx: Option<usize>,
    lyric_cur_text: String,
    lyric_prev_text: String,
    lyric_is_real: bool,
    lyric_anim: f32,
    lyric_line_started_at: Instant,
    lyric_cur_w: f32,
    lyric_prev_w: f32,
    lyric_prev_scroll_px: f32,
    lyric_overflow_px: f32,
    lyric_scroll_px: f32,
    lyric_pill_measured_w: f32,
    lyric_pill_w_sig: u64,
    lyric_prev_sublines: u8,
    lyric_active_sublines: u8,
    lyric_next_sublines: u8,
    lyric_cache_prev2: WrappedBlock,
    lyric_cache_prev: WrappedBlock,
    lyric_cache_cur: WrappedBlock,
    lyric_cache_next: WrappedBlock,
    lyric_cache_prev_anim: WrappedBlock,
    lyric_fixed_col_w: f32,
    lyric_fixed_h: f32,
    lyric_fixed_song_key: String,
    title_marquee_secs: f32,
    title_has_overflow: bool,

    // Interaction state
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub active_slider: Option<(SliderId, RectF, f32, f32)>,
    pub focused_field: Option<FieldId>,
    pub edit_buffer: String,
    pub ime_comp: String,
    pub scroll_y: f32,
    pub max_scroll: f32,

    // Live FPS measurement
    pub live_fps: u32,
    fps_frames: u32,
    fps_last_sample: Instant,

    // Decoded GPU album artwork & pinned-app shell icon cache
    pub art_id: u64,
    pub art: Option<DecodedArt>,
    pub notif_icon: Option<DecodedArt>,
    pub app_icon_raw: HashMap<String, Option<(u32, u32, Vec<u8>)>>,
    pub app_icon_gpu: HashMap<String, Option<DecodedArt>>,

    // Per-frame interactive hit widgets
    widgets: Vec<HitItem>,
    pub capsule_rect: RectF,
    pub dirty: bool,
}

const ACCENT_PALETTE: [&str; 8] = [
    "#38bdf8", "#60a5fa", "#a78bfa", "#f472b6", "#34d399", "#fb923c", "#facc15", "#ffffff",
];

impl UiState {
    pub fn new(
        config: AppConfig,
        hardware: HardwareProfile,
        cleaner_snapshot: CleanerSnapshot,
    ) -> Self {
        let init_bl_host = config.borderless_last_peer.clone();
        let mut s = Self {
            config,
            hardware,
            media: MediaInfo::default(),
            lyrics: TrackLyrics::default(),
            volume: VolumeState::default(),
            audio_devices: Vec::new(),
            app_audio_sessions: Vec::new(),
            stats: SystemStats::default(),
            weather: WeatherInfo::default(),
            cleaner: CleanerUiState::new(cleaner_snapshot),
            expanded: false,
            settings_open: false,
            audio_picker_open: false,
            quick_launcher_open: false,
            drawer_tab: 0,
            shelf: FileShelf::default(),
            clipboard: ClipboardHistory::default(),
            clip_copied_flash: None,
            note_draft: String::new(),
            caffeine_active: false,
            caffeine_until: None,
            pomo_total_secs: 0,
            pomo_remaining_secs: 0,
            pomo_running: false,
            pomo_last_tick: Instant::now(),
            color_picker_active: false,
            color_pick_hold_progress: 0.0,
            color_sample: None,
            airclip_running: false,
            airclip_url: String::new(),
            airclip_pin: String::new(),
            airclip_qr: None,
            airclip_peers: Vec::new(),
            airclip_manual_open: false,
            airclip_manual_draft: String::new(),
            airclip_offer: None,
            airclip_transfer: None,
            borderless_peers: Vec::new(),
            borderless_active_remote: None,
            borderless_host_draft: init_bl_host,
            borderless_status: None,
            borderless_audio_diag: BorderlessAudioDiagnostics::default(),
            borderless_peer_mic_live: false,
            borderless_peer_spk_live: false,
            borderless_peer_audio_note: String::new(),
            borderless_voice_recording: false,
            dev_ports: Vec::new(),
            ocr_stage: 0,
            ocr_cur_size: (0, 0),
            qr_scan_active: false,
            custom_qr_draft: String::new(),
            custom_qr_text: String::new(),
            custom_qr_matrix: None,
            brightness_mode: false,
            brightness_level: 80,
            quick_cmd_open: false,
            quick_cmd_draft: String::new(),
            quick_cmd_sel: 0,
            quick_hotkey_ok: false,
            recording_hotkey: false,
            cal_view_year: 0,
            cal_view_month: 0,
            cal_sel_year: 0,
            cal_sel_month: 0,
            cal_sel_day: 0,
            cal_copied_until: None,
            dday_draft: String::new(),
            windows_light_theme: crate::services::system::is_windows_light_theme(),
            quick_editor_open: false,
            quick_editor_tab: 1,
            qa_draft_name: String::new(),
            qa_draft_target: String::new(),
            qa_draft_icon: "link".to_string(),
            picker_scroll_y: 0.0,
            picker_max_scroll: 0.0,
            font_picker_open: false,
            font_search: String::new(),
            font_filter: 0,
            font_downloading: None,
            font_failed: None,
            studio_tab: StudioTab::Engine,
            hovered: false,
            hover_open_at: None,
            collapse_at: None,
            volume_hud_until: None,
            active_notif: None,
            notif_until: None,
            idle_trim_at: None,
            cur_w: 170.0,
            cur_h: 38.0,
            cur_r: 19.0,
            cur_x: (CANVAS_W - 170.0) * 0.5,
            expand_up: false,
            anchor_align: 1,
            eq_phase: 0.0,
            idle_measured_w: 170.0,
            idle_width_sig: 0,
            idle_metrics: IdleTextMetrics::default(),
            display_pos_secs: 0.0,
            last_pos_tick: Instant::now(),
            seek_hold_until: None,
            lyric_line_idx: None,
            lyric_cur_text: String::new(),
            lyric_prev_text: String::new(),
            lyric_is_real: false,
            lyric_anim: 1.0,
            lyric_line_started_at: Instant::now(),
            lyric_cur_w: 0.0,
            lyric_prev_w: 0.0,
            lyric_prev_scroll_px: 0.0,
            lyric_overflow_px: 0.0,
            lyric_scroll_px: 0.0,
            lyric_pill_measured_w: 280.0,
            lyric_pill_w_sig: 0,
            lyric_prev_sublines: 1,
            lyric_active_sublines: 1,
            lyric_next_sublines: 1,
            lyric_cache_prev2: WrappedBlock::default(),
            lyric_cache_prev: WrappedBlock::default(),
            lyric_cache_cur: WrappedBlock::default(),
            lyric_cache_next: WrappedBlock::default(),
            lyric_cache_prev_anim: WrappedBlock::default(),
            lyric_fixed_col_w: 0.0,
            lyric_fixed_h: 0.0,
            lyric_fixed_song_key: String::new(),
            title_marquee_secs: 0.0,
            title_has_overflow: false,
            mouse_x: -100.0,
            mouse_y: -100.0,
            active_slider: None,
            focused_field: None,
            edit_buffer: String::new(),
            ime_comp: String::new(),
            scroll_y: 0.0,
            max_scroll: 0.0,
            live_fps: 0,
            fps_frames: 0,
            fps_last_sample: Instant::now(),
            art_id: 0,
            art: None,
            notif_icon: None,
            app_icon_raw: HashMap::new(),
            app_icon_gpu: HashMap::new(),
            widgets: Vec::with_capacity(64),
            capsule_rect: RectF {
                x: (CANVAS_W - 170.0) * 0.5,
                y: 12.0,
                w: 170.0,
                h: 38.0,
            },
            dirty: true,
        };
        s.cur_x = s.target_x(s.cur_w);
        s.capsule_rect.x = s.cur_x;
        s.capsule_rect.y = s.capsule_y(s.cur_h);
        s
    }

    pub fn capsule_y(&self, h: f32) -> f32 {
        if self.expand_up {
            (CANVAS_H - 14.0 - h).max(12.0)
        } else {
            12.0
        }
    }

    pub fn set_anchor(&mut self, expand_up: bool, anchor_align: u8) {
        self.expand_up = expand_up;
        self.anchor_align = anchor_align;
        self.cur_x = self.target_x(self.cur_w);
        self.capsule_rect = RectF {
            x: self.cur_x,
            y: self.capsule_y(self.cur_h),
            w: self.cur_w,
            h: self.cur_h,
        };
        self.dirty = true;
    }

    pub fn on_pill_click(&mut self) {
        if !self.expanded {
            self.volume_hud_until = None;
            self.expanded = true;
            self.dirty = true;
        }
    }

    pub fn show_vol_hud(&self) -> bool {
        !self.expanded
            && self
                .volume_hud_until
                .map(|t| Instant::now() < t)
                .unwrap_or(false)
    }

    pub fn show_airclip_offer_banner(&self) -> bool {
        !self.expanded && !self.show_vol_hud() && self.airclip_offer.is_some()
    }

    pub fn show_notif_banner(&self) -> bool {
        !self.expanded
            && !self.show_vol_hud()
            && !self.show_airclip_offer_banner()
            && self.active_notif.is_some()
            && self
                .notif_until
                .map(|t| Instant::now() < t || self.hovered)
                .unwrap_or(false)
    }

    pub fn on_notification(&mut self, banner: NotifBanner) {
        if !self.config.show_notifications {
            return;
        }
        let dur_ms = self.config.notif_duration_ms.clamp(2000, 15000) as u64;
        self.notif_icon = None;
        self.active_notif = Some(banner);
        self.notif_until = Some(Instant::now() + std::time::Duration::from_millis(dur_ms));
        self.dirty = true;
    }

    pub fn show_now_playing(&self) -> bool {
        self.expanded && !self.settings_open
    }

    pub fn show_studio(&self) -> bool {
        self.expanded && self.settings_open
    }

    /// True ONLY when synced lyrics are actually available for the playing track — if no lyrics
    /// are found (e.g. non-music YouTube video, podcast, or 90s preview), automatically hides lyrics
    /// and reverts to the original compact Dynamic Island pill (album art + EQ + clock/widgets)!
    pub fn is_lyric_pill_active(&self) -> bool {
        self.config.show_media_in_idle
            && self.config.show_lyrics_in_idle
            && self.media.is_playing
            && self.has_expanded_lyrics()
    }

    /// True when the expanded Now Playing card should show the centered 3-line Live Lyrics stage.
    pub fn has_expanded_lyrics(&self) -> bool {
        if !self.config.show_lyrics
            || !self.media.has_session
            || self.media.is_apple_music
            || self.media.title.trim().is_empty()
        {
            return false;
        }
        let expected_key = format!("{}|{}", self.media.title.trim(), self.media.artist.trim());
        self.lyrics.status == LyricStatus::Ready
            && self.lyrics.track_key == expected_key
            && !self.lyrics.lines.is_empty()
    }

    pub fn on_files_dropped(&mut self, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        for p in paths {
            self.shelf.add_path(p);
        }
        self.expanded = true;
        self.settings_open = false;
        self.audio_picker_open = false;
        self.quick_launcher_open = true;
        self.drawer_tab = 1;
        self.collapse_at = None;
        self.dirty = true;
    }

    pub fn on_clipboard_text(&mut self, text: String) {
        if self.clipboard.push(text) && self.quick_launcher_open && self.drawer_tab == 1 {
            self.dirty = true;
        }
    }

    pub fn push_device_banner(
        &mut self,
        app_name: &str,
        title: &str,
        body: &str,
        accent_hex: &'static str,
    ) {
        if self.show_studio() {
            return;
        }
        self.notif_icon = None;
        self.active_notif = Some(NotifBanner {
            id: 0,
            app_name: app_name.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            accent_hex,
            badge_text: "Q",
            unread_count: 1,
            target_hwnd: 0,
            app_match_hint: String::new(),
            icon_bytes: None,
        });
        self.notif_until = Some(Instant::now() + std::time::Duration::from_millis(3500));
        self.dirty = true;
    }

    pub fn on_lyrics_update(&mut self, lyrics: TrackLyrics) {
        self.lyrics = lyrics;
        self.sync_active_lyric(Instant::now(), 0.0);
        self.dirty = true;
    }

    fn lyric_fallback_text(&self) -> String {
        let title = self.media.title.trim();
        format!("\u{266A}  {title}")
    }

    fn lyric_text_align(&self) -> TextAlign {
        match self.config.lyrics_align.as_str() {
            "left" => TextAlign::Left,
            "right" => TextAlign::Right,
            _ => TextAlign::Center,
        }
    }

    fn sync_active_lyric(&mut self, now: Instant, dt: f32) {
        let want_lyrics =
            self.is_lyric_pill_active() || (self.show_now_playing() && self.has_expanded_lyrics());
        if !want_lyrics {
            return;
        }
        let offset = self.config.lyrics_offset_secs as f64;
        let expected_key = format!("{}|{}", self.media.title.trim(), self.media.artist.trim());
        let (next_idx, next_text, is_real) =
            if self.lyrics.status == LyricStatus::Ready && self.lyrics.track_key == expected_key {
                match self.lyrics.line_at(self.display_pos_secs, offset).0 {
                    Some((idx, line)) => (Some(idx), line.to_string(), true),
                    None => (None, self.lyric_fallback_text(), false),
                }
            } else {
                (None, self.lyric_fallback_text(), false)
            };

        if next_idx != self.lyric_line_idx
            || next_text != self.lyric_cur_text
            || is_real != self.lyric_is_real
        {
            if !self.lyric_cur_text.is_empty() && next_text != self.lyric_cur_text {
                self.lyric_prev_text = std::mem::take(&mut self.lyric_cur_text);
                self.lyric_prev_w = self.lyric_cur_w;
                self.lyric_prev_scroll_px = self.lyric_scroll_px;
            }
            self.lyric_line_idx = next_idx;
            self.lyric_cur_text = next_text;
            self.lyric_is_real = is_real;
            let instant_1line = !self.expanded
                && self.config.lyrics_idle_lines.clamp(1, 3) == 1
                && self.config.lyrics_transition == "none";
            self.lyric_anim =
                if self.config.reduce_motion || instant_1line || self.lyric_prev_text.is_empty() {
                    1.0
                } else {
                    0.0
                };
            self.lyric_line_started_at = now;
            self.lyric_cur_w = 0.0;
            self.lyric_prev_w = 0.0;
            self.lyric_prev_scroll_px = 0.0;
            self.lyric_overflow_px = 0.0;
            self.lyric_scroll_px = 0.0;
            self.dirty = true;
        } else if dt > 0.0 && now.duration_since(self.lyric_line_started_at).as_micros() > 500 {
            if self.lyric_anim < 1.0 {
                if self.config.reduce_motion {
                    self.lyric_anim = 1.0;
                } else {
                    let speed = 3.1 * self.config.lyrics_transition_speed.clamp(0.3, 2.5);
                    self.lyric_anim = (self.lyric_anim + dt * speed).min(1.0);
                }
                self.dirty = true;
            }
            if self.lyric_overflow_px > 0.5
                && now.duration_since(self.lyric_line_started_at).as_secs_f32() > 0.65
                && self.lyric_scroll_px < self.lyric_overflow_px
            {
                let s = self.config.scale.clamp(0.85, 1.25);
                self.lyric_scroll_px =
                    (self.lyric_scroll_px + dt * 32.0 * s).min(self.lyric_overflow_px);
                self.dirty = true;
            }
        }
    }

    pub fn ui_style(&self) -> UiStyle {
        match self.config.ui_style.as_str() {
            "vision" => UiStyle::VisionPearl,
            "industrial" => UiStyle::IndustrialTe,
            "dynamic" | "classic" => UiStyle::ClassicLiquid,
            _ => UiStyle::AuroraVelvet,
        }
    }

    fn is_style_id_active(&self, sid: &str) -> bool {
        match sid {
            "dynamic" => matches!(self.config.ui_style.as_str(), "dynamic" | "classic"),
            "velvet" => self.config.ui_style == "velvet" || self.config.ui_style.is_empty(),
            _ => self.config.ui_style == sid,
        }
    }

    pub fn style_accent(&self) -> Rgba {
        match self.ui_style() {
            UiStyle::VisionPearl => Rgba::u8(79, 70, 229, 1.0),    // Ocean-Indigo #4F46E5
            UiStyle::IndustrialTe => Rgba::u8(255, 77, 0, 1.0),    // Signal Vermilion #FF4D00
            UiStyle::AuroraVelvet => Rgba::u8(251, 113, 133, 1.0), // Rose-Coral #FB7185
            UiStyle::ClassicLiquid => Rgba::from_hex(&self.config.accent_color, 1.0),
        }
    }

    pub fn active_bar_item_count(&self) -> usize {
        let builtin = (self.config.show_btn_caffeine as usize)
            + (self.config.show_btn_airclip as usize)
            + (self.config.show_btn_ocr as usize)
            + (self.config.show_btn_qr_scan as usize)
            + (self.config.show_btn_color_picker as usize)
            + (self.config.show_btn_calendar as usize)
            + (self.config.show_btn_quick_cmd as usize)
            + (self.config.show_btn_drawer as usize)
            + (self.config.show_btn_boost as usize)
            + (self.config.show_btn_audio as usize);
        let pinned_apps = self
            .config
            .quick_apps
            .iter()
            .filter(|a| a.show_on_bar)
            .count();
        builtin + pinned_apps
    }

    pub fn expanded_base_card_h(&self, style: UiStyle) -> f32 {
        match style {
            UiStyle::VisionPearl | UiStyle::IndustrialTe => 170.0,
            UiStyle::ClassicLiquid => 164.0,
            UiStyle::AuroraVelvet => {
                let n = self.active_bar_item_count();
                let rows = if n <= 6 { n } else { (n + 1) / 2 };
                (rows as f32 * 23.5 + 48.0).clamp(164.0, 320.0)
            }
        }
    }

    pub fn target_size(&self) -> (f32, f32, f32) {
        let scale = self.config.scale.clamp(0.85, 1.25);
        let style = self.ui_style();
        if self.show_studio() {
            // Keep Studio at crisp 1.0x so controls never shrink or clip
            let sr = if style == UiStyle::IndustrialTe {
                8.0
            } else {
                (26.0 * self.config.glass_corner_softness.clamp(0.5, 1.35)).clamp(12.0, 34.0)
            };
            (536.0, 412.0, sr)
        } else if self.show_now_playing() {
            let lyrics_extra = if self.has_expanded_lyrics() {
                92.0 * scale
            } else {
                0.0
            };
            let base_card_h = self.expanded_base_card_h(style);
            let base_h = base_card_h * scale + lyrics_extra;
            let picker_extra = if self.quick_cmd_open {
                let n_sug = self.current_quick_suggestions().len().clamp(1, 4) as f32;
                42.0 + n_sug * 26.0
            } else if self.audio_picker_open {
                let dev_cnt = self.audio_devices.len().clamp(1, 3) as f32;
                let app_cnt = self.app_audio_sessions.len().min(4) as f32;
                let mixer_h = if app_cnt > 0.0 {
                    24.0 + app_cnt * 28.0
                } else {
                    0.0
                };
                34.0 + dev_cnt * 34.0 + mixer_h + 10.0
            } else if self.quick_launcher_open {
                match self.drawer_tab {
                    1 => {
                        let picker_h = if self.color_picker_active { 78.0 } else { 0.0 };
                        let ocr_h = if self.ocr_stage > 0 || self.qr_scan_active { 34.0 } else { 0.0 };
                        let gen_bar_h = 30.0;
                        let custom_qr_h = if self.custom_qr_matrix.is_some() { 88.0 } else { 0.0 };
                        let f_rows = self.shelf.items.len().min(3) as f32;
                        let c_rows = self.clipboard.items.len().min(4) as f32;
                        let p2p_h = self.airclip_p2p_panel_height();
                        if style == UiStyle::AuroraVelvet && self.airclip_running {
                            let right_rows_h = if f_rows == 0.0 && c_rows == 0.0 {
                                44.0
                            } else {
                                f_rows * 44.0 + c_rows.min(2.0) * 30.0 + if c_rows > 0.0 { 22.0 } else { 0.0 }
                            };
                            let right_h = picker_h + ocr_h + custom_qr_h + right_rows_h;
                            34.0 + gen_bar_h + p2p_h + right_h.max(156.0) + 12.0
                        } else {
                            let air_h = if self.airclip_running { 90.0 } else { 0.0 };
                            let body_h = if f_rows == 0.0 && c_rows == 0.0 {
                                28.0
                            } else {
                                let sep = if f_rows > 0.0 && c_rows > 0.0 { 8.0 } else { 0.0 };
                                f_rows * 32.0 + sep + c_rows * 28.0
                            };
                            34.0 + gen_bar_h + p2p_h + custom_qr_h + air_h + picker_h + ocr_h + body_h + 10.0
                        }
                    }
                    2 => 136.0,
                    3 => {
                        let rows = self.config.sticky_notes.len().clamp(1, 4) as f32;
                        68.0 + rows * 26.0 + 10.0
                    }
                    4 => 214.0,
                    _ => {
                        let rows = ((self.config.quick_apps.len().max(1) + 2) / 3).clamp(1, 3) as f32;
                        34.0 + rows * 44.0 + 8.0
                    }
                }
            } else {
                0.0
            };
            let base_w = match style {
                UiStyle::VisionPearl => 490.0,
                UiStyle::IndustrialTe => 494.0,
                UiStyle::AuroraVelvet => {
                    if self.active_bar_item_count() > 6 {
                        520.0
                    } else {
                        496.0
                    }
                }
                UiStyle::ClassicLiquid => 444.0,
            };
            let rad = if style == UiStyle::IndustrialTe {
                8.0
            } else {
                (26.0 * scale * self.config.glass_corner_softness.clamp(0.5, 1.35)).clamp(10.0, 38.0)
            };
            (
                (base_w * scale).min(CANVAS_W - 16.0),
                (base_h + picker_extra).min(CANVAS_H - 16.0),
                rad,
            )
        } else if self.show_vol_hud() {
            (
                (288.0 * scale).min(CANVAS_W - 16.0),
                (46.0 * scale).min(CANVAS_H - 16.0),
                23.0 * scale,
            )
        } else if self.show_airclip_offer_banner() {
            (
                (416.0 * scale).min(CANVAS_W - 16.0),
                (82.0 * scale).min(CANVAS_H - 16.0),
                24.0 * scale,
            )
        } else if self.show_notif_banner() {
            (
                (376.0 * scale).min(CANVAS_W - 16.0),
                (72.0 * scale).min(CANVAS_H - 16.0),
                24.0 * scale,
            )
        } else if self.is_lyric_pill_active() {
            // Uniform Spotify-style compact column width: normal/long lyric sentences wrap into
            // 1, 2, or 3 balanced sub-lines with generous breathing room between sentences 1 / 2 / 3!
            let eff_fscale = self.config.font_scale.clamp(0.85, 1.35) * scale;
            let active_lh = (12.8 * eff_fscale * 1.15).max(14.0 * scale);
            let sub_lh = (11.0 * eff_fscale * 1.15).max(12.5 * scale);
            let sentence_gap = 7.5 * scale;

            let lines = if self.has_expanded_lyrics() && self.lyric_is_real {
                self.config.lyrics_idle_lines.clamp(1, 3)
            } else {
                1
            };
            let (h, r) = if self.has_expanded_lyrics() && self.lyric_is_real && lines >= 2 {
                if !self.config.lyrics_dynamic_width && self.lyric_fixed_h > 20.0 {
                    (self.lyric_fixed_h.round(), 16.0 * scale)
                } else {
                    let a_n = self.lyric_active_sublines.clamp(1, 4) as f32;
                    let n_n = self.lyric_next_sublines.clamp(1, 4) as f32;
                    let p_n = self.lyric_prev_sublines.clamp(1, 4) as f32;
                    let active_h = (active_lh * a_n).max(16.5 * scale);
                    let next_h = (sub_lh * n_n).max(14.0 * scale);
                    let prev_h = (sub_lh * p_n).max(14.0 * scale);
                    match lines {
                        3 => (
                            (prev_h
                                + sentence_gap
                                + active_h
                                + sentence_gap
                                + next_h
                                + 28.0 * scale)
                                .round(),
                            16.0 * scale,
                        ),
                        _ => (
                            (active_h + sentence_gap + next_h + 26.0 * scale).round(),
                            16.0 * scale,
                        ),
                    }
                }
            } else {
                // Strict single-row 38 DIP capsule height (fits cleanly inside the 48 DIP Windows 11 Taskbar!)
                ((38.0 * scale).round(), 19.0 * scale)
            };
            let cap_w = if self.idle_metrics.right_total > 0.0 {
                CANVAS_W - 24.0
            } else {
                (if self.config.lyrics_show_icon {
                    480.0 * scale
                } else {
                    460.0 * scale
                })
                .min(CANVAS_W - 24.0)
            };
            (
                self.lyric_pill_measured_w
                    .clamp(150.0 * scale, cap_w),
                h.min(CANVAS_H - 20.0),
                if style == UiStyle::IndustrialTe { 7.0 * scale } else { r },
            )
        } else {
            // idle_measured_w already includes exact `scale`!
            (
                self.idle_measured_w.clamp(92.0, 420.0),
                (38.0 * scale).round(),
                if style == UiStyle::IndustrialTe { 7.0 * scale } else { 19.0 * scale },
            )
        }
    }

    pub fn target_x(&self, w: f32) -> f32 {
        match self.anchor_align {
            0 => 12.0,
            2 => (CANVAS_W - w - 12.0).max(10.0),
            _ => (CANVAS_W - w) * 0.5,
        }
    }

    pub fn is_spring_moving(&self) -> bool {
        let (tw, th, tr) = self.target_size();
        let tx = self.target_x(tw);
        (self.cur_w - tw).abs() > 0.35
            || (self.cur_h - th).abs() > 0.35
            || (self.cur_r - tr).abs() > 0.25
            || (self.cur_x - tx).abs() > 0.35
    }

    /// Returns true ONLY when pixels actually change every frame (springs, live EQ, lyric transitions, FPS overlay, blinking caret).
    /// Static deadline timers (Volume HUD, notification banner, hover/collapse delay, steady lyric lines, idle trim) do NOT spin the GPU!
    pub fn is_animating(&self) -> bool {
        let lyric_mode = !self.expanded && self.is_lyric_pill_active();
        let eq_active = self.media.has_session
            && self.media.is_playing
            && (self.show_now_playing()
                || (!self.expanded && self.config.show_media_in_idle && !lyric_mode));

        let lyric_animating = (lyric_mode
            && (self.lyric_anim < 0.999
                || (self.lyric_overflow_px > 0.5
                    && self.lyric_scroll_px + 0.25 < self.lyric_overflow_px
                    && Instant::now()
                        .duration_since(self.lyric_line_started_at)
                        .as_secs_f32()
                        >= 0.65)))
            || (self.show_now_playing() && self.has_expanded_lyrics() && self.lyric_anim < 0.999);

        let title_marquee_active = (self.show_now_playing() && self.title_has_overflow)
            || (lyric_mode && !self.lyric_is_real && self.lyric_overflow_px > 0.5);

        let fps_live = self.config.show_fps_overlay;

        self.is_spring_moving()
            || eq_active
            || lyric_animating
            || title_marquee_active
            || fps_live
            || self.focused_field.is_some()
    }

    /// Returns the exact microseconds until the earliest one-shot UI deadline expires so the main loop
    /// can sleep completely in kernel (0 GPU frames, 0% CPU) instead of redrawing static frames!
    pub fn next_deadline_us(&self) -> Option<u64> {
        let now = Instant::now();
        let mut soonest: Option<Instant> = None;
        let mut consider = |opt: Option<Instant>| {
            if let Some(t) = opt {
                soonest = Some(match soonest {
                    Some(cur) => cur.min(t),
                    None => t,
                });
            }
        };
        consider(self.hover_open_at);
        consider(self.collapse_at);
        consider(self.volume_hud_until);
        if !self.hovered {
            consider(self.notif_until);
        }
        consider(self.idle_trim_at);
        consider(self.caffeine_until);
        consider(self.clip_copied_flash.as_ref().map(|(_, t)| *t));
        if self.pomo_running && self.pomo_remaining_secs > 0 {
            consider(Some(self.pomo_last_tick + std::time::Duration::from_secs(1)));
        }

        // Schedule exact zero-CPU wakeup for the next synced lyric sentence (or marquee start)!
        if !self.expanded && self.is_lyric_pill_active() {
            let expected_key = format!("{}|{}", self.media.title.trim(), self.media.artist.trim());
            if self.lyrics.status == LyricStatus::Ready && self.lyrics.track_key == expected_key {
                let offset = self.config.lyrics_offset_secs as f64;
                let elapsed = now.duration_since(self.last_pos_tick).as_secs_f64();
                let est_pos = self.display_pos_secs + elapsed;
                let (cur_at_est, next_t) = self.lyrics.line_at(est_pos, offset);
                let est_idx = cur_at_est.map(|(i, _)| i);
                if est_idx != self.lyric_line_idx {
                    // Line boundary already crossed -> trigger immediate deadline_due wakeup!
                    consider(Some(now));
                } else if let Some(nt) = next_t {
                    let delta = nt - est_pos;
                    if delta <= 0.002 {
                        consider(Some(now));
                    } else {
                        consider(Some(
                            now + std::time::Duration::from_micros((delta * 1_000_000.0) as u64),
                        ));
                    }
                }
            }
            if self.lyric_overflow_px > 0.5 && self.lyric_scroll_px < 0.1 {
                consider(Some(
                    self.lyric_line_started_at + std::time::Duration::from_millis(650),
                ));
            }
        }

        soonest.map(|t| {
            if t <= now {
                500
            } else {
                (t.duration_since(now).as_micros() as u64).max(500)
            }
        })
    }

    /// Returns desired frame interval in microseconds for continuous animations only:
    /// - Caps collapsed lyric transitions to 60Hz (4x less GPU vs 240Hz!) and Auto springs to 120Hz
    ///   unless the user explicitly selects higher `target_fps`, `uncap_fps`, or `show_fps_overlay`
    /// - 20Hz/30Hz when ONLY tiny EQ bars are moving, 4Hz for blinking caret (near-0% GPU/CPU!)
    pub fn desired_frame_us(&self, effective_hz: u32) -> u64 {
        let explicit_high_hz =
            self.config.target_fps > 0 || self.config.uncap_fps || self.config.show_fps_overlay;
        let full_us = (1_000_000 / effective_hz.clamp(30, 500) as u64).max(1800);
        let auto_spring_us = if explicit_high_hz {
            full_us
        } else {
            full_us.max(8_333) // Cap Auto springs at 120Hz (half GPU frames on 240Hz panels!)
        };
        let lyric_trans_us = if explicit_high_hz {
            full_us
        } else {
            full_us.max(8_333) // 120Hz exact 1/2 VSync lock on 240Hz monitors -> zero beat judder, half GPU!
        };

        if self.active_slider.is_some() || self.config.show_fps_overlay {
            full_us
        } else if !self.expanded
            && self.is_lyric_pill_active()
            && (self.lyric_anim < 0.999 || self.is_spring_moving())
        {
            lyric_trans_us
        } else if self.is_spring_moving() {
            auto_spring_us
        } else if self.show_now_playing() && self.has_expanded_lyrics() && self.lyric_anim < 0.999
        {
            lyric_trans_us
        } else if (!self.expanded
            && self.is_lyric_pill_active()
            && self.lyric_overflow_px > 0.5)
            || (self.show_now_playing() && self.title_has_overflow)
        {
            16_666 // 60Hz silky horizontal marquee scroll (long titles/artists or fallback title)
        } else if self.media.has_session && self.media.is_playing {
            if self.expanded {
                33_333 // 30Hz smooth EQ when expanded
            } else {
                50_000 // 20Hz ultra-low-GPU EQ when collapsed pill
            }
        } else {
            // Caret blink only
            250_000
        }
    }

    /// Advances frame-rate-independent damped springs & timers. Returns any side effects.
    pub fn tick(&mut self, dt: f32) -> Vec<UiEffect> {
        let mut effects = Vec::new();
        let now = Instant::now();

        // Count live FPS ONLY during continuous animation bursts (demand-driven idle sleep = 0% GPU, not "1 FPS"!)
        let fps_elapsed = now.duration_since(self.fps_last_sample).as_secs_f32();
        if fps_elapsed > 0.85 {
            self.live_fps = 0;
            self.fps_frames = 1;
            self.fps_last_sample = now;
        } else {
            self.fps_frames += 1;
            if fps_elapsed >= 0.45 {
                if self.fps_frames >= 4 {
                    self.live_fps = ((self.fps_frames as f32) / fps_elapsed).round() as u32;
                } else {
                    self.live_fps = 0;
                }
                self.fps_frames = 0;
                self.fps_last_sample = now;
            }
        }

        // Hover-to-open timer
        if let Some(open_at) = self.hover_open_at {
            if now >= open_at {
                self.hover_open_at = None;
                if self.hovered && !self.expanded {
                    self.volume_hud_until = None;
                    self.expanded = true;
                    self.dirty = true;
                }
            }
        }

        // Delayed collapse timer (when instantCollapse is OFF)
        if let Some(col_at) = self.collapse_at {
            if now >= col_at {
                self.collapse_at = None;
                if !self.hovered && !self.settings_open && self.active_slider.is_none() {
                    self.expanded = false;
                    self.audio_picker_open = false;
                    self.app_audio_sessions.clear();
                    self.app_audio_sessions.shrink_to_fit();
                    self.color_sample = None;
                    self.idle_trim_at = Some(now + std::time::Duration::from_millis(800));
                    self.dirty = true;
                }
            }
        }

        // Volume HUD auto-dismiss
        if let Some(until) = self.volume_hud_until {
            if now >= until {
                self.volume_hud_until = None;
                self.dirty = true;
            }
        }

        // Notification banner auto-dismiss (pauses while hovered so user can read/click!)
        if let Some(until) = self.notif_until {
            if !self.hovered && now >= until {
                self.notif_until = None;
                self.active_notif = None;
                self.notif_icon = None;
                self.dirty = true;
            }
        }

        // Idle RAM & GPU working-set trim (runs in both ultra-low and balanced modes!)
        if let Some(trim_at) = self.idle_trim_at {
            if now >= trim_at {
                self.idle_trim_at = None;
                if !self.expanded && self.config.memory_mode != "performance" {
                    effects.push(UiEffect::TrimRam);
                }
            }
        }

        // Caffeine timed auto-off (0% CPU kernel deadline)
        if let Some((_, until)) = self.clip_copied_flash {
            if now >= until {
                self.clip_copied_flash = None;
                self.dirty = true;
            }
        }
        if let Some(until) = self.caffeine_until {
            if now >= until {
                self.caffeine_until = None;
                self.caffeine_active = false;
                effects.push(UiEffect::SetCaffeine(false));
                self.dirty = true;
            }
        }

        // Minimalist Pomodoro countdown (live MM:SS on both Idle Pill and Expanded Island!)
        if self.pomo_running && self.pomo_remaining_secs > 0 {
            let elapsed_ms = now.duration_since(self.pomo_last_tick).as_millis();
            if elapsed_ms >= 995 {
                let elapsed = ((elapsed_ms + 5) / 1000).max(1) as u32;
                self.pomo_last_tick = now;
                self.pomo_remaining_secs = self.pomo_remaining_secs.saturating_sub(elapsed);
                if self.pomo_remaining_secs == 0 {
                    self.pomo_running = false;
                    let tr = i18n::tr(Lang::from_code(&self.config.language));
                    self.push_device_banner(
                        "Quanamic",
                        tr.timer_done_title,
                        tr.timer_done_body,
                        "#34d399",
                    );
                    effects.push(UiEffect::PlaySound(SystemSound::TimerDone));
                }
                self.dirty = true;
            }
        } else {
            self.pomo_last_tick = now;
        }

        // Smooth sub-10ms playback timeline ticker (drives exact Spotify/YouTube lyric sync!)
        if self.media.is_playing
            && self.active_slider.map(|s| s.0) != Some(SliderId::Seek)
            && self.seek_hold_until.map(|t| now > t).unwrap_or(true)
        {
            let elapsed = now.duration_since(self.last_pos_tick).as_secs_f64();
            if elapsed > 0.0 {
                self.last_pos_tick = now;
                if self.media.duration_secs > 0.0 {
                    self.display_pos_secs =
                        (self.display_pos_secs + elapsed).min(self.media.duration_secs);
                } else {
                    self.display_pos_secs += elapsed;
                }
            }
        } else {
            self.last_pos_tick = now;
        }

        self.sync_active_lyric(now, dt);

        // Ping-pong marquee clock for long song titles/artists (Now Playing or fallback lyric pill)
        if self.show_now_playing() || (self.is_lyric_pill_active() && !self.lyric_is_real) {
            self.title_marquee_secs = (self.title_marquee_secs + dt) % 3600.0;
        } else {
            self.title_marquee_secs = 0.0;
        }

        // Equalizer phase
        if self.media.has_session && self.media.is_playing {
            self.eq_phase = (self.eq_phase + dt * 6.5) % (std::f32::consts::TAU * 100.0);
        }

        // Critically-damped exponential spring interpolation (identically silky at 60Hz..360Hz!)
        let (tw, th, tr) = self.target_size();
        let tx = self.target_x(tw);
        if self.config.reduce_motion {
            self.cur_w = tw;
            self.cur_h = th;
            self.cur_r = tr;
            self.cur_x = tx;
        } else {
            let speed = 18.0 * self.config.animation_speed.clamp(0.3, 2.0);
            let alpha = 1.0 - (-speed * dt.clamp(0.001, 0.05)).exp();
            self.cur_w += (tw - self.cur_w) * alpha;
            self.cur_h += (th - self.cur_h) * alpha;
            self.cur_r += (tr - self.cur_r) * alpha;
            self.cur_x += (tx - self.cur_x) * alpha;
            if (self.cur_w - tw).abs() < 0.35 {
                self.cur_w = tw;
            }
            if (self.cur_h - th).abs() < 0.35 {
                self.cur_h = th;
            }
            if (self.cur_r - tr).abs() < 0.25 {
                self.cur_r = tr;
            }
            if (self.cur_x - tx).abs() < 0.35 {
                self.cur_x = tx;
            }
        }

        self.capsule_rect = RectF {
            x: self.cur_x,
            y: self.capsule_y(self.cur_h),
            w: self.cur_w,
            h: self.cur_h,
        };
        effects
    }

    pub fn on_hover_enter(&mut self) {
        self.hovered = true;
        self.collapse_at = None;
        self.idle_trim_at = None;
        // When a notification banner is showing, hovering keeps it open for reading/clicking
        // instead of immediately replacing it with the media player!
        if self.show_notif_banner() {
            self.dirty = true;
            return;
        }
        if !self.expanded && self.config.hover_to_open {
            let delay_ms = self.config.hover_open_delay_ms as u64;
            if delay_ms == 0 {
                self.volume_hud_until = None;
                self.expanded = true;
            } else {
                self.hover_open_at =
                    Some(Instant::now() + std::time::Duration::from_millis(delay_ms));
            }
        }
        self.dirty = true;
    }

    pub fn on_hover_leave(&mut self) {
        self.hovered = false;
        self.hover_open_at = None;

        // While Settings Studio is open, typing, or picking a screen color, NEVER auto-collapse on cursor leave!
        if self.settings_open
            || self.active_slider.is_some()
            || self.focused_field.is_some()
            || self.color_picker_active
            || self.quick_cmd_open
            || self.recording_hotkey
        {
            return;
        }

        if self.active_notif.is_some() && !self.expanded {
            // Give a short grace period after cursor leaves notification banner
            self.notif_until = Some(Instant::now() + std::time::Duration::from_millis(1200));
            self.dirty = true;
        }

        if self.expanded {
            if self.config.instant_collapse {
                // Instant 0ms collapse the exact moment cursor exits Dynamic Island border!
                self.expanded = false;
                self.audio_picker_open = false;
                self.app_audio_sessions.clear();
                self.app_audio_sessions.shrink_to_fit();
                self.color_sample = None;
                self.idle_trim_at = Some(Instant::now() + std::time::Duration::from_millis(800));
            } else if self.config.auto_collapse_ms > 0 {
                self.collapse_at = Some(
                    Instant::now()
                        + std::time::Duration::from_millis(self.config.auto_collapse_ms as u64),
                );
            }
            self.dirty = true;
        }
    }

    pub fn on_volume_external(&mut self, vol: VolumeState) {
        self.volume = vol;
        if self.config.show_volume_hud && !self.expanded {
            self.volume_hud_until = Some(Instant::now() + std::time::Duration::from_millis(1600));
        }
        self.dirty = true;
    }

    pub fn on_media_update(&mut self, media: MediaInfo) {
        let track_changed =
            media.title.trim() != self.media.title.trim()
                || media.artist.trim() != self.media.artist.trim();
        let seek_locked = self
            .seek_hold_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);
        let now = Instant::now();
        if self.active_slider.map(|s| s.0) != Some(SliderId::Seek)
            && !seek_locked
            && (track_changed || media.has_valid_position)
        {
            if track_changed && !media.has_valid_position {
                self.display_pos_secs = 0.0;
                self.last_pos_tick = now;
            } else {
                let hop = if media.is_playing {
                    media
                        .position_updated_at
                        .map(|t| now.saturating_duration_since(t).as_secs_f64())
                        .unwrap_or(0.0)
                        .min(1.0)
                } else {
                    0.0
                };
                let pos = if media.duration_secs > 0.0 {
                    (media.position_secs + hop).min(media.duration_secs)
                } else {
                    media.position_secs + hop
                };
                // Keep timeline strictly monotonic during normal playback so minor SMTC timestamp jitter
                // (-0.85s..0.0s) NEVER snaps backwards across a lyric boundary and double-triggers a line!
                let diff = pos - self.display_pos_secs;
                let accept_pos = track_changed
                    || !media.is_playing
                    || !self.media.is_playing
                    || !(-0.85..0.0).contains(&diff);
                if accept_pos {
                    self.display_pos_secs = pos;
                    self.last_pos_tick = now;
                }
            }
        }
        if track_changed {
            self.lyric_line_idx = None;
            self.lyric_cur_text.clear();
            self.lyric_prev_text.clear();
            self.title_marquee_secs = 0.0;
            self.title_has_overflow = false;
            self.lyric_is_real = false;
            self.lyric_anim = 1.0;
            self.lyric_cur_w = 0.0;
            self.lyric_prev_w = 0.0;
            self.lyric_prev_scroll_px = 0.0;
            self.lyric_overflow_px = 0.0;
            self.lyric_scroll_px = 0.0;
        }
        self.media = media;
        self.sync_active_lyric(now, 0.0);
        self.dirty = true;
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) -> Vec<UiEffect> {
        let prev_hov = if self.expanded && self.active_slider.is_none() {
            self.widgets
                .iter()
                .rposition(|w| w.rect.contains(self.mouse_x, self.mouse_y))
        } else {
            None
        };
        self.mouse_x = x;
        self.mouse_y = y;
        let mut effects = Vec::new();
        if let Some((sid, rect, min, max)) = self.active_slider {
            self.apply_slider_pos(sid, rect, min, max, x, &mut effects, false);
            self.dirty = true;
        } else if self.expanded {
            let next_hov = self
                .widgets
                .iter()
                .rposition(|w| w.rect.contains(x, y));
            if next_hov != prev_hov {
                self.dirty = true;
            }
        }
        effects
    }

    /// Returns true if the interactive widget under `(x, y)` is a keyboard text input field.
    pub fn is_focus_field_at(&self, x: f32, y: f32) -> bool {
        self.widgets
            .iter()
            .rev()
            .find(|w| w.rect.contains(x, y))
            .map(|w| {
                matches!(
                    w.action,
                    WidgetAction::FocusField(_) | WidgetAction::StartRecordQuickHotkey
                )
            })
            .unwrap_or(false)
    }

    /// Returns `(effects, can_start_drag)`.
    pub fn on_mouse_down(&mut self, x: f32, y: f32) -> (Vec<UiEffect>, bool) {
        self.mouse_x = x;
        self.mouse_y = y;
        let mut effects = Vec::new();

        let clicked_widget = self
            .widgets
            .iter()
            .rev()
            .find(|w| w.rect.contains(x, y))
            .map(|w| (w.rect, w.action.clone()));

        if self.recording_hotkey
            && !matches!(
                clicked_widget,
                Some((_, WidgetAction::StartRecordQuickHotkey))
            )
        {
            self.recording_hotkey = false;
            effects.push(UiEffect::SetFocusable(false));
        }

        if let Some(prev_field) = self.focused_field {
            let same_field = matches!(
                clicked_widget,
                Some((_, WidgetAction::FocusField(f))) if f == prev_field
            );
            if !same_field {
                self.commit_focused_field(&mut effects);
                effects.push(UiEffect::SetFocusable(false));
            }
        }

        if let Some((rect, action)) = clicked_widget {
            match action {
                WidgetAction::MediaPrev => effects.push(UiEffect::MediaCmd(MediaCommand::Previous)),
                WidgetAction::MediaToggle => {
                    effects.push(UiEffect::MediaCmd(MediaCommand::TogglePlay))
                }
                WidgetAction::MediaNext => effects.push(UiEffect::MediaCmd(MediaCommand::Next)),
                WidgetAction::MediaSwitch => {
                    effects.push(UiEffect::MediaCmd(MediaCommand::SwitchSession(1)))
                }
                WidgetAction::ActivateMediaSource => {
                    effects.push(UiEffect::ActivateMediaSource);
                }
                WidgetAction::ToggleMute => effects.push(UiEffect::ToggleMute),
                WidgetAction::ToggleAudioPicker => {
                    self.audio_picker_open = !self.audio_picker_open;
                    if self.audio_picker_open {
                        self.quick_launcher_open = false;
                        self.quick_cmd_open = false;
                        self.picker_scroll_y = 0.0;
                        effects.push(UiEffect::RefreshAudioDevices);
                    }
                }
                WidgetAction::ToggleQuickLauncher => {
                    self.quick_launcher_open = !self.quick_launcher_open;
                    if self.quick_launcher_open {
                        self.audio_picker_open = false;
                        self.quick_cmd_open = false;
                    }
                }
                WidgetAction::SetDrawerTab(tab) => {
                    self.drawer_tab = tab.min(4);
                    self.quick_cmd_open = false;
                    if self.drawer_tab == 1
                        && (self.airclip_running || self.config.airclip_discoverable)
                    {
                        effects.push(UiEffect::AirClipScanPeers);
                    }
                    if self.drawer_tab == 4 {
                        self.ensure_calendar_initialized();
                    }
                    if matches!(
                        self.focused_field,
                        Some(
                            FieldId::StickyNoteInput
                                | FieldId::DDayInput
                                | FieldId::CustomQrInput
                                | FieldId::AirClipManualHost
                        )
                    ) {
                        self.focused_field = None;
                        effects.push(UiEffect::SetFocusable(false));
                    }
                    if self.drawer_tab != 1 && self.color_picker_active {
                        self.color_picker_active = false;
                        self.color_sample = None;
                        effects.push(UiEffect::SetColorPickerActive(false));
                    }
                }
                WidgetAction::ShelfCopyFile(path) => {
                    effects.push(UiEffect::CopyFileToClipboard(path));
                    effects.push(UiEffect::PlaySound(SystemSound::Pick));
                }
                WidgetAction::ShelfDragFile(path) => {
                    effects.push(UiEffect::StartFileDragOut(vec![path]));
                }
                WidgetAction::ShelfDragAll => {
                    let paths: Vec<String> = self.shelf.items.iter().map(|i| i.path.clone()).collect();
                    if !paths.is_empty() {
                        effects.push(UiEffect::StartFileDragOut(paths));
                    }
                }
                WidgetAction::ShelfOpenFile(path) => {
                    effects.push(UiEffect::LaunchQuickApp(path));
                }
                WidgetAction::ShelfRemove(idx) => {
                    self.shelf.remove_at(idx);
                    effects.push(UiEffect::SyncAirClipShelf);
                }
                WidgetAction::ShelfClear => {
                    self.shelf.clear();
                    self.clipboard.clear();
                    effects.push(UiEffect::SyncAirClipShelf);
                }
                WidgetAction::ClipboardCopy(text) => {
                    self.clip_copied_flash = Some((
                        text.clone(),
                        Instant::now() + std::time::Duration::from_millis(1200),
                    ));
                    effects.push(UiEffect::CopyTextToClipboard(text));
                    effects.push(UiEffect::PlaySound(SystemSound::Pick));
                }
                WidgetAction::ClipboardRemove(idx) => {
                    self.clipboard.remove_at(idx);
                }
                WidgetAction::ToggleAppMute(pid) => {
                    if let Some(s) = self.app_audio_sessions.iter_mut().find(|a| a.pid == pid) {
                        s.muted = !s.muted;
                    }
                    effects.push(UiEffect::ToggleAppMute(pid));
                }
                WidgetAction::ToggleCaffeine => {
                    self.caffeine_active = !self.caffeine_active;
                    self.caffeine_until = None;
                    effects.push(UiEffect::SetCaffeine(self.caffeine_active));
                }
                WidgetAction::SetCaffeineMins(mins) => {
                    if mins == 0 {
                        self.caffeine_active = false;
                        self.caffeine_until = None;
                    } else if mins == u32::MAX {
                        self.caffeine_active = true;
                        self.caffeine_until = None;
                    } else {
                        self.caffeine_active = true;
                        self.caffeine_until =
                            Some(Instant::now() + std::time::Duration::from_secs(mins as u64 * 60));
                    }
                    effects.push(UiEffect::SetCaffeine(self.caffeine_active));
                }
                WidgetAction::TimerStartMins(mins) => {
                    self.pomo_total_secs = mins * 60;
                    self.pomo_remaining_secs = mins * 60;
                    self.pomo_running = true;
                    self.pomo_last_tick = Instant::now();
                }
                WidgetAction::TimerTogglePause => {
                    if self.pomo_remaining_secs > 0 {
                        self.pomo_running = !self.pomo_running;
                        self.pomo_last_tick = Instant::now();
                    }
                }
                WidgetAction::TimerReset => {
                    self.pomo_running = false;
                    self.pomo_remaining_secs = 0;
                    self.pomo_total_secs = 0;
                }
                WidgetAction::StartColorPicker => {
                    self.quick_launcher_open = true;
                    self.audio_picker_open = false;
                    self.drawer_tab = 1;
                    self.ocr_stage = 0;
                    self.color_picker_active = true;
                    effects.push(UiEffect::SetColorPickerActive(true));
                }
                WidgetAction::CancelColorPicker => {
                    self.color_picker_active = false;
                    self.color_sample = None;
                    effects.push(UiEffect::SetColorPickerActive(false));
                }
                WidgetAction::StartScreenOcr => {
                    self.quick_launcher_open = true;
                    self.audio_picker_open = false;
                    self.quick_cmd_open = false;
                    self.drawer_tab = 1;
                    self.color_picker_active = false;
                    self.color_sample = None;
                    self.qr_scan_active = false;
                    self.ocr_stage = 1;
                    self.ocr_cur_size = (0, 0);
                    effects.push(UiEffect::SetOcrActive(true));
                }
                WidgetAction::CancelScreenOcr => {
                    self.ocr_stage = 0;
                    effects.push(UiEffect::SetOcrActive(false));
                }
                WidgetAction::StartScreenQrScan => {
                    self.quick_launcher_open = true;
                    self.audio_picker_open = false;
                    self.quick_cmd_open = false;
                    self.drawer_tab = 1;
                    self.color_picker_active = false;
                    self.color_sample = None;
                    self.ocr_stage = 0;
                    self.qr_scan_active = true;
                    effects.push(UiEffect::SetQrScanActive(true));
                }
                WidgetAction::CancelScreenQrScan => {
                    self.qr_scan_active = false;
                    effects.push(UiEffect::SetQrScanActive(false));
                }
                WidgetAction::GenerateCustomQr => {
                    if self.focused_field == Some(FieldId::CustomQrInput) {
                        self.custom_qr_draft = format!("{}{}", self.edit_buffer, self.ime_comp)
                            .trim()
                            .to_string();
                        self.edit_buffer.clear();
                        self.ime_comp.clear();
                        self.focused_field = None;
                        effects.push(UiEffect::SetFocusable(false));
                    }
                    let txt = self.custom_qr_draft.trim().to_string();
                    if let Some(mat) = crate::services::power_suite::encode_qr_auto(&txt) {
                        self.custom_qr_text = txt;
                        self.custom_qr_matrix = Some(mat);
                    }
                }
                WidgetAction::GenerateQrFromClipboard => {
                    if let Some(first) = self.clipboard.items.first().cloned() {
                        let trimmed: String = first.trim().chars().take(180).collect();
                        if let Some(mat) = crate::services::power_suite::encode_qr_auto(&trimmed) {
                            self.custom_qr_draft = trimmed.clone();
                            self.custom_qr_text = trimmed;
                            self.custom_qr_matrix = Some(mat);
                        }
                    }
                }
                WidgetAction::ClearCustomQr => {
                    self.custom_qr_matrix = None;
                    self.custom_qr_text.clear();
                }
                WidgetAction::ToggleBrightnessMode => {
                    self.brightness_mode = !self.brightness_mode;
                }
                WidgetAction::OpenCalendarDrawer => {
                    self.ensure_calendar_initialized();
                    self.expanded = true;
                    self.settings_open = false;
                    self.audio_picker_open = false;
                    self.quick_cmd_open = false;
                    self.quick_launcher_open = true;
                    self.drawer_tab = 4;
                }
                WidgetAction::CalPrevMonth => {
                    self.step_calendar_month(-1);
                }
                WidgetAction::CalNextMonth => {
                    self.step_calendar_month(1);
                }
                WidgetAction::CalPrevYear => {
                    self.ensure_calendar_initialized();
                    self.cal_view_year = (self.cal_view_year - 1).max(1901);
                    let max_d = crate::services::power_suite::days_in_solar_month(
                        self.cal_view_year,
                        self.cal_view_month,
                    );
                    self.cal_sel_year = self.cal_view_year;
                    self.cal_sel_month = self.cal_view_month;
                    self.cal_sel_day = self.cal_sel_day.clamp(1, max_d);
                }
                WidgetAction::CalNextYear => {
                    self.ensure_calendar_initialized();
                    self.cal_view_year = (self.cal_view_year + 1).min(2100);
                    let max_d = crate::services::power_suite::days_in_solar_month(
                        self.cal_view_year,
                        self.cal_view_month,
                    );
                    self.cal_sel_year = self.cal_view_year;
                    self.cal_sel_month = self.cal_view_month;
                    self.cal_sel_day = self.cal_sel_day.clamp(1, max_d);
                }
                WidgetAction::CalToday => {
                    let (ty, tm, td) = local_today_ymd();
                    self.cal_view_year = ty;
                    self.cal_view_month = tm;
                    self.cal_sel_year = ty;
                    self.cal_sel_month = tm;
                    self.cal_sel_day = td;
                }
                WidgetAction::CalSelectDay(day) => {
                    self.ensure_calendar_initialized();
                    let max_d = crate::services::power_suite::days_in_solar_month(
                        self.cal_view_year,
                        self.cal_view_month,
                    );
                    self.cal_sel_year = self.cal_view_year;
                    self.cal_sel_month = self.cal_view_month;
                    self.cal_sel_day = day.clamp(1, max_d);
                }
                WidgetAction::CalCopySelectedDate => {
                    let formatted = self.format_selected_calendar_date_clipboard();
                    effects.push(UiEffect::CopyTextToClipboard(formatted));
                    effects.push(UiEffect::PlaySound(SystemSound::Pick));
                    self.cal_copied_until =
                        Some(Instant::now() + std::time::Duration::from_millis(1400));
                }
                WidgetAction::CalJumpToEvent(idx) => {
                    if let Some(ev) = self.config.dday_events.get(idx) {
                        let (ty, _, _) = local_today_ymd();
                        let ey = if ev.year > 0 { ev.year } else { ty };
                        let em = ev.month.clamp(1, 12);
                        let ed = ev
                            .day
                            .clamp(1, crate::services::power_suite::days_in_solar_month(ey, em));
                        self.cal_view_year = ey;
                        self.cal_view_month = em;
                        self.cal_sel_year = ey;
                        self.cal_sel_month = em;
                        self.cal_sel_day = ed;
                    }
                }
                WidgetAction::DDayAdd => {
                    self.submit_dday_draft(&mut effects);
                }
                WidgetAction::DDayRemove(idx) => {
                    if idx < self.config.dday_events.len() {
                        self.config.dday_events.remove(idx);
                        effects.push(UiEffect::SaveConfig);
                    }
                }
                WidgetAction::ToggleQuickCommand => {
                    let next = !self.quick_cmd_open;
                    self.toggle_quick_command_bar(next, &mut effects);
                }
                WidgetAction::CloseQuickCommand => {
                    self.toggle_quick_command_bar(false, &mut effects);
                }
                WidgetAction::ExecQuickCommand => {
                    self.execute_selected_quick_command(&mut effects);
                }
                WidgetAction::ExecQuickCommandAt(idx) => {
                    self.quick_cmd_sel = idx;
                    self.execute_selected_quick_command(&mut effects);
                }
                WidgetAction::FlushDnsAndPing => {
                    effects.push(UiEffect::FlushDnsAndPing);
                }
                WidgetAction::ToggleNetSpeed => {
                    self.config.show_net_speed = !self.config.show_net_speed;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleDDayBadge => {
                    self.config.show_dday_badge = !self.config.show_dday_badge;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleQuickCmdHotkey => {
                    self.config.enable_quick_cmd_hotkey = !self.config.enable_quick_cmd_hotkey;
                    self.recording_hotkey = false;
                    effects.push(UiEffect::UpdateQuickCmdHotkey {
                        enable: self.config.enable_quick_cmd_hotkey,
                        mods: self.config.quick_cmd_mods,
                        vk: self.config.quick_cmd_vk,
                    });
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetQuickHotkeyPreset(mods, vk) => {
                    self.recording_hotkey = false;
                    self.config.enable_quick_cmd_hotkey = true;
                    self.config.quick_cmd_mods = mods;
                    self.config.quick_cmd_vk = vk;
                    effects.push(UiEffect::UpdateQuickCmdHotkey {
                        enable: true,
                        mods,
                        vk,
                    });
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::StartRecordQuickHotkey => {
                    self.recording_hotkey = !self.recording_hotkey;
                    effects.push(UiEffect::SetFocusable(self.recording_hotkey));
                }
                WidgetAction::ToggleAirClip => {
                    let next = !self.airclip_running;
                    if next {
                        self.quick_launcher_open = true;
                        self.audio_picker_open = false;
                        self.drawer_tab = 1;
                    }
                    effects.push(UiEffect::ToggleAirClip(next));
                }
                WidgetAction::AirClipScanPeers => {
                    effects.push(UiEffect::AirClipScanPeers);
                }
                WidgetAction::AirClipToggleManual => {
                    self.airclip_manual_open = !self.airclip_manual_open;
                    if self.airclip_manual_open {
                        self.focused_field = Some(FieldId::AirClipManualHost);
                        self.edit_buffer = self.airclip_manual_draft.clone();
                        self.ime_comp.clear();
                        effects.push(UiEffect::SetFocusable(true));
                    } else if self.focused_field == Some(FieldId::AirClipManualHost) {
                        self.focused_field = None;
                        effects.push(UiEffect::SetFocusable(false));
                    }
                }
                WidgetAction::AirClipPairManual => {
                    if self.focused_field == Some(FieldId::AirClipManualHost) {
                        self.airclip_manual_draft =
                            format!("{}{}", self.edit_buffer, self.ime_comp)
                                .trim()
                                .to_string();
                        self.focused_field = None;
                        self.edit_buffer.clear();
                        self.ime_comp.clear();
                        effects.push(UiEffect::SetFocusable(false));
                    }
                    let raw = self.airclip_manual_draft.trim().to_string();
                    if !raw.is_empty() {
                        effects.push(UiEffect::AirClipPairManual(raw));
                        self.airclip_manual_draft.clear();
                        self.airclip_manual_open = false;
                    }
                }
                WidgetAction::AirClipSendClipboard(peer_id) => {
                    effects.push(UiEffect::AirClipSendClipboard(peer_id));
                }
                WidgetAction::AirClipSendShelf(peer_id) => {
                    effects.push(UiEffect::AirClipSendShelf(peer_id));
                }
                WidgetAction::AirClipRespondOffer {
                    offer_id,
                    accept,
                    trust,
                } => {
                    effects.push(UiEffect::AirClipRespondOffer {
                        offer_id,
                        accept,
                        trust,
                    });
                }
                WidgetAction::ToggleAirClipDiscoverable => {
                    self.config.airclip_discoverable = !self.config.airclip_discoverable;
                    effects.push(UiEffect::AirClipSyncIdentity);
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleAirClipAutoSync => {
                    self.config.airclip_auto_clip_sync = !self.config.airclip_auto_clip_sync;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::BorderlessToggle => {
                    self.config.borderless_enabled = !self.config.borderless_enabled;
                    effects.push(UiEffect::BorderlessToggle(self.config.borderless_enabled));
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::BorderlessNewKey => {
                    self.config.borderless_security_key =
                        crate::services::borderless::generate_security_key();
                    if self.focused_field == Some(FieldId::BorderlessKey) {
                        self.edit_buffer = self.config.borderless_security_key.clone();
                    }
                    effects.push(UiEffect::BorderlessSyncConfig);
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::BorderlessCopyKey => {
                    let key = self.config.borderless_security_key.clone();
                    self.clip_copied_flash = Some((
                        key.clone(),
                        Instant::now() + std::time::Duration::from_millis(1200),
                    ));
                    effects.push(UiEffect::CopyTextToClipboard(key));
                    effects.push(UiEffect::PlaySound(SystemSound::Pick));
                }
                WidgetAction::BorderlessPasteKey => {
                    effects.push(UiEffect::BorderlessPasteKey);
                }
                WidgetAction::BorderlessSetEdge(edge) => {
                    self.config.borderless_remote_edge = edge.min(3);
                    effects.push(UiEffect::BorderlessPushLayout);
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::BorderlessToggleWrap => {
                    self.config.borderless_wrap_mouse = !self.config.borderless_wrap_mouse;
                    effects.push(UiEffect::BorderlessPushLayout);
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::BorderlessToggleClip => {
                    self.config.borderless_share_clipboard = !self.config.borderless_share_clipboard;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::BorderlessScanPeers => {
                    effects.push(UiEffect::BorderlessScanPeers);
                }
                WidgetAction::BorderlessConnectHost(host) => {
                    effects.push(UiEffect::BorderlessConnect(host));
                }
                WidgetAction::BorderlessConnectManual => {
                    if self.focused_field == Some(FieldId::BorderlessHost) {
                        self.borderless_host_draft =
                            format!("{}{}", self.edit_buffer, self.ime_comp)
                                .trim()
                                .to_string();
                        self.focused_field = None;
                        self.edit_buffer.clear();
                        self.ime_comp.clear();
                        effects.push(UiEffect::SetFocusable(false));
                    }
                    let host = self.borderless_host_draft.trim().to_string();
                    if !host.is_empty() {
                        self.borderless_host_draft = host.clone();
                        effects.push(UiEffect::BorderlessConnect(host));
                    }
                }
                WidgetAction::BorderlessSwitchRemote => {
                    effects.push(UiEffect::BorderlessSwitchRemote);
                }
                WidgetAction::BorderlessReturnLocal => {
                    effects.push(UiEffect::BorderlessReturnLocal);
                }
                WidgetAction::BorderlessToggleAudioSpeaker => {
                    self.config.borderless_audio_speaker = !self.config.borderless_audio_speaker;
                    effects.push(UiEffect::BorderlessSyncAudio {
                        apply_defaults: true,
                    });
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::BorderlessToggleAudioMic => {
                    self.config.borderless_audio_mic = !self.config.borderless_audio_mic;
                    effects.push(UiEffect::BorderlessSyncAudio {
                        apply_defaults: true,
                    });
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::BorderlessRefreshAudio => {
                    effects.push(UiEffect::BorderlessSyncAudio {
                        apply_defaults: true,
                    });
                }
                WidgetAction::BorderlessToggleVoiceRec => {
                    effects.push(UiEffect::BorderlessToggleVoiceRec);
                }
                WidgetAction::ToggleTopBtn(id) => {
                    match id {
                        0 => self.config.show_btn_caffeine = !self.config.show_btn_caffeine,
                        1 => self.config.show_btn_airclip = !self.config.show_btn_airclip,
                        2 => self.config.show_btn_drawer = !self.config.show_btn_drawer,
                        3 => self.config.show_btn_boost = !self.config.show_btn_boost,
                        4 => self.config.show_btn_audio = !self.config.show_btn_audio,
                        5 => self.config.show_btn_ocr = !self.config.show_btn_ocr,
                        6 => {
                            self.config.show_btn_color_picker = !self.config.show_btn_color_picker
                        }
                        7 => self.config.show_btn_qr_scan = !self.config.show_btn_qr_scan,
                        8 => self.config.show_btn_calendar = !self.config.show_btn_calendar,
                        9 => self.config.show_btn_quick_cmd = !self.config.show_btn_quick_cmd,
                        _ => {}
                    }
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::NoteAdd => {
                    if self.focused_field == Some(FieldId::StickyNoteInput) {
                        self.note_draft = format!("{}{}", self.edit_buffer, self.ime_comp)
                            .trim()
                            .to_string();
                        self.edit_buffer.clear();
                        self.ime_comp.clear();
                        self.focused_field = None;
                        effects.push(UiEffect::SetFocusable(false));
                    }
                    let txt = self.note_draft.trim().to_string();
                    if !txt.is_empty() {
                        self.config.sticky_notes.insert(0, txt);
                        self.config.sticky_notes.truncate(6);
                        self.note_draft.clear();
                        effects.push(UiEffect::SaveConfig);
                    }
                }
                WidgetAction::NoteRemove(idx) => {
                    if idx < self.config.sticky_notes.len() {
                        self.config.sticky_notes.remove(idx);
                        effects.push(UiEffect::SaveConfig);
                    }
                }
                WidgetAction::LaunchQuickApp(target) => {
                    effects.push(UiEffect::LaunchQuickApp(target));
                }
                WidgetAction::OpenQuickEditor => {
                    self.expanded = true;
                    self.settings_open = true;
                    self.audio_picker_open = false;
                    self.quick_launcher_open = false;
                    self.quick_editor_open = true;
                    self.quick_editor_tab = 1; // Open directly to Pick Installed App!
                    self.scroll_y = 0.0;
                    effects.push(UiEffect::RefreshInstalledApps);
                }
                WidgetAction::CloseQuickEditor => {
                    self.quick_editor_open = false;
                    self.scroll_y = 0.0;
                }
                WidgetAction::QuickEditorTab(t) => {
                    self.quick_editor_tab = t;
                    self.scroll_y = 0.0;
                    if t == 1 && self.cleaner.snapshot.installed_apps.is_empty() {
                        effects.push(UiEffect::RefreshInstalledApps);
                    }
                }
                WidgetAction::QuickPinInstalled(idx) => {
                    if let Some(app) = self.cleaner.snapshot.installed_apps.get(idx).cloned() {
                        if let Some(existing) = self
                            .config
                            .quick_apps
                            .iter_mut()
                            .find(|q| q.target.eq_ignore_ascii_case(&app.target))
                        {
                            existing.show_on_bar = !existing.show_on_bar;
                            effects.push(UiEffect::SaveConfig);
                        } else {
                            let id = format!(
                                "app_{}",
                                SystemTime::now()
                                    .duration_since(UNIX_EPOCH)
                                    .map(|d| d.as_millis())
                                    .unwrap_or(0)
                            );
                            self.config.quick_apps.push(QuickApp {
                                id,
                                name: app.name,
                                target: app.target,
                                icon: app.icon,
                                color: app.color,
                                show_on_bar: true, // Pin straight onto the Quick Bar / Velvet Dock Rail!
                            });
                            effects.push(UiEffect::SaveConfig);
                        }
                    }
                }
                WidgetAction::QuickToggleOnBar(idx) => {
                    if let Some(q) = self.config.quick_apps.get_mut(idx) {
                        q.show_on_bar = !q.show_on_bar;
                        effects.push(UiEffect::SaveConfig);
                    }
                }
                WidgetAction::QuickSelectIcon(ic) => {
                    self.qa_draft_icon = ic.to_string();
                }
                WidgetAction::QuickAddApp => {
                    // Commit any currently focused draft field first
                    if matches!(
                        self.focused_field,
                        Some(FieldId::QuickAppName | FieldId::QuickAppTarget)
                    ) {
                        self.commit_focused_field(&mut effects);
                        effects.push(UiEffect::SetFocusable(false));
                    }
                    let name = self.qa_draft_name.trim().to_string();
                    let target = self.qa_draft_target.trim().to_string();
                    if !name.is_empty() && !target.is_empty() {
                        let color = match self.qa_draft_icon.as_str() {
                            "folder" => "#38bdf8",
                            "terminal" => "#a78bfa",
                            "activity" => "#34d399",
                            "code" => "#fb923c",
                            "play" => "#f472b6",
                            _ => "#60a5fa",
                        };
                        let id = format!(
                            "qa_{}",
                            SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_millis())
                                .unwrap_or(0)
                        );
                        self.config.quick_apps.push(QuickApp {
                            id,
                            name,
                            target,
                            icon: self.qa_draft_icon.clone(),
                            color: color.to_string(),
                            show_on_bar: true, // Pin straight onto the Quick Bar / Velvet Dock Rail!
                        });
                        self.qa_draft_name.clear();
                        self.qa_draft_target.clear();
                        effects.push(UiEffect::SaveConfig);
                    }
                }
                WidgetAction::QuickRemoveApp(idx) => {
                    if idx < self.config.quick_apps.len() {
                        self.config.quick_apps.remove(idx);
                        effects.push(UiEffect::SaveConfig);
                    }
                }
                WidgetAction::SelectAudioDevice(id) => {
                    for d in &mut self.audio_devices {
                        d.is_default = d.id == id;
                    }
                    effects.push(UiEffect::SetAudioOutputDevice(id));
                }
                WidgetAction::OpenStudio => {
                    self.expanded = true;
                    self.settings_open = true;
                    self.audio_picker_open = false;
                    self.quick_launcher_open = false;
                    self.scroll_y = 0.0;
                    if self.studio_tab == StudioTab::Borderless {
                        effects.push(UiEffect::BorderlessSyncAudio {
                            apply_defaults: false,
                        });
                        if self.config.borderless_enabled {
                            effects.push(UiEffect::BorderlessScanPeers);
                        }
                    }
                }
                WidgetAction::CloseStudio => {
                    self.settings_open = false;
                    self.focused_field = None;
                    effects.push(UiEffect::SetFocusable(false));
                }
                WidgetAction::CollapseAll => {
                    self.settings_open = false;
                    self.expanded = false;
                    self.audio_picker_open = false;
                    self.quick_launcher_open = false;
                    self.quick_cmd_open = false;
                    self.focused_field = None;
                    self.idle_trim_at = Some(Instant::now() + std::time::Duration::from_millis(1200));
                    effects.push(UiEffect::SetFocusable(false));
                }
                WidgetAction::SelectTab(tab) => {
                    self.studio_tab = tab;
                    self.quick_editor_open = false;
                    self.scroll_y = 0.0;
                    if tab == StudioTab::Borderless {
                        effects.push(UiEffect::BorderlessSyncAudio {
                            apply_defaults: false,
                        });
                        if self.config.borderless_enabled {
                            effects.push(UiEffect::BorderlessScanPeers);
                        }
                    }
                }
                WidgetAction::TrimRam => effects.push(UiEffect::TrimRam),
                WidgetAction::ResetConfig => effects.push(UiEffect::ResetConfig),
                WidgetAction::CleanerScan => {
                    self.cleaner.confirm_open = false;
                    self.cleaner.report_open = false;
                    self.cleaner.history_open = false;
                    effects.push(UiEffect::CleanerScan);
                }
                WidgetAction::CleanerCancel => {
                    effects.push(UiEffect::CleanerCancel);
                }
                WidgetAction::CleanerToggleCat(id) => {
                    if self.cleaner.is_eligible(id) {
                        if !self.cleaner.selected.remove(&id) {
                            self.cleaner.selected.insert(id);
                        }
                    }
                }
                WidgetAction::CleanerToggleDetails(id) => {
                    if self.cleaner.expanded_id == Some(id) {
                        self.cleaner.expanded_id = None;
                    } else {
                        self.cleaner.expanded_id = Some(id);
                    }
                }
                WidgetAction::CleanerSelectSafe => {
                    self.cleaner.selected.clear();
                    for r in &self.cleaner.snapshot.scan_results {
                        if r.risk_level == CleanupRiskLevel::Safe
                            && !r.handoff_only
                            && r.file_count > 0
                        {
                            self.cleaner.selected.insert(r.category_id);
                        }
                    }
                }
                WidgetAction::CleanerSelectAll => {
                    let eligible: Vec<CleanupCategoryId> = self
                        .cleaner
                        .snapshot
                        .scan_results
                        .iter()
                        .filter(|r| {
                            !r.handoff_only
                                && r.file_count > 0
                                && (!r.requires_admin || self.cleaner.snapshot.is_elevated)
                        })
                        .map(|r| r.category_id)
                        .collect();
                    for id in eligible {
                        self.cleaner.selected.insert(id);
                    }
                }
                WidgetAction::CleanerDeselectAll => {
                    self.cleaner.selected.clear();
                }
                WidgetAction::CleanerOpenConfirm => {
                    if !self.cleaner.selected_ids_ordered().is_empty() {
                        self.cleaner.confirm_open = true;
                        self.scroll_y = 0.0;
                    }
                }
                WidgetAction::CleanerCancelConfirm => {
                    self.cleaner.confirm_open = false;
                }
                WidgetAction::CleanerConfirmDelete => {
                    let ids = self.cleaner.selected_ids_ordered();
                    if !ids.is_empty() {
                        self.cleaner.confirm_open = false;
                        self.cleaner.report_open = false;
                        let excl = self.cleaner.excluded_files.clone();
                        effects.push(UiEffect::CleanerClean(ids, excl));
                    }
                }
                WidgetAction::CleanerDismissReport => {
                    self.cleaner.report_open = false;
                }
                WidgetAction::CleanerToggleHistory => {
                    self.cleaner.history_open = !self.cleaner.history_open;
                    self.cleaner.confirm_open = false;
                    self.cleaner.inspect_cat = None;
                    self.scroll_y = 0.0;
                }
                WidgetAction::CleanerOpenHandoff => {
                    effects.push(UiEffect::CleanerOpenHandoff);
                }
                WidgetAction::PcBoost => {
                    effects.push(UiEffect::PcBoost);
                }
                WidgetAction::CleanerSelectSub(sub) => {
                    self.cleaner.sub_tab = sub;
                    self.cleaner.confirm_open = false;
                    self.cleaner.inspect_cat = None;
                    self.cleaner.history_open = false;
                    self.scroll_y = 0.0;
                    match sub {
                        CleanerSubTab::Processes => effects.push(UiEffect::CleanerRefreshProcs),
                        CleanerSubTab::Startup => effects.push(UiEffect::CleanerRefreshStartups),
                        _ => {}
                    }
                }
                WidgetAction::CleanerInspectCat(id) => {
                    self.cleaner.inspect_cat = Some(id);
                    self.cleaner.confirm_open = false;
                    self.scroll_y = 0.0;
                }
                WidgetAction::CleanerCloseInspect => {
                    self.cleaner.inspect_cat = None;
                    self.scroll_y = 0.0;
                }
                WidgetAction::CleanerToggleFile(path) => {
                    if !self.cleaner.excluded_files.remove(&path) {
                        self.cleaner.excluded_files.insert(path);
                    }
                }
                WidgetAction::CleanerRefreshProcs => {
                    effects.push(UiEffect::CleanerRefreshProcs);
                }
                WidgetAction::CleanerTrimProcess(pid) => {
                    self.cleaner.confirm_end_pid = None;
                    effects.push(UiEffect::CleanerTrimProcess(pid));
                }
                WidgetAction::CleanerEndProcess(pid, name) => {
                    if self.cleaner.confirm_end_pid == Some(pid) {
                        self.cleaner.confirm_end_pid = None;
                        effects.push(UiEffect::CleanerEndProcess(pid, name));
                    } else {
                        self.cleaner.confirm_end_pid = Some(pid);
                    }
                }
                WidgetAction::CleanerRefreshStartups => {
                    effects.push(UiEffect::CleanerRefreshStartups);
                }
                WidgetAction::CleanerToggleStartup(name, enable) => {
                    effects.push(UiEffect::CleanerToggleStartup(name, enable));
                }
                WidgetAction::SetMemoryMode(m) => {
                    self.config.memory_mode = m.to_string();
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetFontSharpness(m) => {
                    self.config.font_sharpness = m.to_string();
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetFontFamily(f) => {
                    self.config.font_family = f.to_string();
                    self.font_failed = None;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleFontPicker => {
                    self.font_picker_open = !self.font_picker_open;
                    if !self.font_picker_open && self.focused_field == Some(FieldId::FontSearch) {
                        self.focused_field = None;
                        effects.push(UiEffect::SetFocusable(false));
                    }
                }
                WidgetAction::SetFontFilter(f) => {
                    self.font_filter = f.min(3);
                }
                WidgetAction::ClearFontSearch => {
                    self.font_search.clear();
                    if self.focused_field == Some(FieldId::FontSearch) {
                        self.edit_buffer.clear();
                    }
                }
                WidgetAction::DownloadFont(f) => {
                    if self.font_downloading.is_none() {
                        self.font_downloading = Some(f.to_string());
                        self.font_failed = None;
                        effects.push(UiEffect::DownloadFont(f.to_string()));
                    }
                }
                WidgetAction::DeleteFont(f) => {
                    self.font_failed = None;
                    effects.push(UiEffect::DeleteFont(f.to_string()));
                }
                WidgetAction::SetUiStyle(st) => {
                    self.config.ui_style = st.to_string();
                    if self.studio_tab == StudioTab::Glass {
                        self.scroll_y = 0.0;
                    }
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetGlassPreset(p) => {
                    self.config.glass_preset = p.to_string();
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetGlassTheme(t) => {
                    self.config.glass_theme = t.to_string();
                    if t == "auto" {
                        self.windows_light_theme = crate::services::system::is_windows_light_theme();
                    }
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetGlassTintMode(m) => {
                    self.config.glass_tint_mode = m.to_string();
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleCursorSheen => {
                    self.config.glass_cursor_sheen = !self.config.glass_cursor_sheen;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleAmbientGlow => {
                    self.config.ambient_glow = !self.config.ambient_glow;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetAccent(hex) => {
                    self.config.accent_color = hex.to_string();
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetDockPosition(pos) => {
                    self.config.dock_position = pos.to_string();
                    effects.push(UiEffect::SaveConfig);
                    effects.push(UiEffect::RepositionWindow);
                }
                WidgetAction::ToggleHoverOpen => {
                    self.config.hover_to_open = !self.config.hover_to_open;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleInstantCollapse => {
                    self.config.instant_collapse = !self.config.instant_collapse;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleLyrics => {
                    self.config.show_lyrics = !self.config.show_lyrics;
                    if self.config.show_lyrics {
                        self.sync_active_lyric(Instant::now(), 0.0);
                    }
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleLyricsInIdle => {
                    self.config.show_lyrics_in_idle = !self.config.show_lyrics_in_idle;
                    self.lyric_cur_w = 0.0;
                    self.lyric_scroll_px = 0.0;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleLyricsIcon => {
                    self.config.lyrics_show_icon = !self.config.lyrics_show_icon;
                    self.lyric_cur_w = 0.0;
                    self.lyric_scroll_px = 0.0;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetLyricsIdleLines(n) => {
                    self.config.lyrics_idle_lines = n.clamp(1, 3);
                    self.lyric_cur_w = 0.0;
                    self.lyric_scroll_px = 0.0;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleLyricsDynamicWidth => {
                    self.config.lyrics_dynamic_width = !self.config.lyrics_dynamic_width;
                    self.lyric_cur_w = 0.0;
                    self.lyric_scroll_px = 0.0;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetLyricsAlign(align) => {
                    self.config.lyrics_align = align.to_string();
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetLyricsTransition(mode) => {
                    self.config.lyrics_transition = mode.to_string();
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleClock => {
                    self.config.show_clock = !self.config.show_clock;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleClock24h => {
                    self.config.clock_24h = !self.config.clock_24h;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleWeather => {
                    self.config.show_weather = !self.config.show_weather;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleSysStats => {
                    self.config.show_sys_stats = !self.config.show_sys_stats;
                    self.config.show_ram_pill = false;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleBattery => {
                    self.config.show_battery = !self.config.show_battery;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::TogglePrivacyDots => {
                    self.config.show_privacy_dots = !self.config.show_privacy_dots;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleNotifications => {
                    self.config.show_notifications = !self.config.show_notifications;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::OpenNotif => {
                    if let Some(n) = self.active_notif.take() {
                        self.notif_until = None;
                        effects.push(UiEffect::ActivateNotification {
                            target_hwnd: n.target_hwnd,
                            app_match_hint: n.app_match_hint,
                        });
                    }
                }
                WidgetAction::DismissNotif => {
                    self.active_notif = None;
                    self.notif_icon = None;
                    self.notif_until = None;
                }
                WidgetAction::ToggleFullscreenHide => {
                    self.config.fullscreen_auto_hide = !self.config.fullscreen_auto_hide;
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleGhostMode => {
                    self.config.ghost_mode = !self.config.ghost_mode;
                    effects.push(UiEffect::ApplyGhostMode(self.config.ghost_mode));
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::ToggleStartWithWindows => {
                    self.config.start_with_windows = !self.config.start_with_windows;
                    effects.push(UiEffect::ApplyStartWithWindows(self.config.start_with_windows));
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::SetLanguage(code) => {
                    self.config.language = code.to_string();
                    effects.push(UiEffect::SaveConfig);
                }
                WidgetAction::FocusField(field) => {
                    self.focused_field = Some(field);
                    self.edit_buffer = self.read_field_text(field);
                    self.ime_comp.clear();
                    effects.push(UiEffect::SetFocusable(true));
                }
                WidgetAction::DragSlider { id, min, max } => {
                    self.active_slider = Some((id, rect, min, max));
                    self.apply_slider_pos(id, rect, min, max, x, &mut effects, false);
                }
            }
            self.dirty = true;
            return (effects, false);
        }

        // Clicking empty surface inside capsule arms free drag-anywhere
        // (short click without drag expands collapsed pill via on_pill_click on mouse-up!)
        let in_capsule = self.capsule_rect.contains(x, y);
        if !in_capsule && self.quick_cmd_open {
            self.toggle_quick_command_bar(false, &mut effects);
            return (effects, false);
        }
        let drag_ok = in_capsule
            && (!self.expanded
                || self.show_now_playing()
                || (self.show_studio() && y <= self.capsule_rect.y + 48.0));
        (effects, drag_ok)
    }

    pub fn on_mouse_up(&mut self, x: f32) -> Vec<UiEffect> {
        let mut effects = Vec::new();
        if let Some((sid, rect, min, max)) = self.active_slider.take() {
            self.apply_slider_pos(sid, rect, min, max, x, &mut effects, true);
            if matches!(
                sid,
                SliderId::AnimSpeed
                    | SliderId::LyricsTransSpeed
                    | SliderId::LyricsOffset
                    | SliderId::FontScale
                    | SliderId::FontWeight
                    | SliderId::GlassOpacity
                    | SliderId::GlassBlur
                    | SliderId::Specular
                    | SliderId::GlassPrismatic
                    | SliderId::GlassTintStrength
                    | SliderId::GlassBorderWidth
                    | SliderId::GlassCornerSoftness
                    | SliderId::Shadow
                    | SliderId::HoverDelay
                    | SliderId::AutoCollapse
                    | SliderId::NotifDuration
                    | SliderId::IslandScale
            ) {
                effects.push(UiEffect::SaveConfig);
            }
            if !self.hovered && !self.settings_open && self.config.instant_collapse {
                self.expanded = false;
            }
            self.dirty = true;
        }
        effects
    }

    pub fn on_wheel(&mut self, delta: i32) -> Vec<UiEffect> {
        let mut effects = Vec::new();
        if self.show_studio() {
            self.scroll_y = (self.scroll_y - (delta as f32) * 0.35).clamp(0.0, self.max_scroll);
            self.dirty = true;
        } else if self.show_now_playing() && self.audio_picker_open && self.picker_max_scroll > 0.0
        {
            self.picker_scroll_y =
                (self.picker_scroll_y - (delta as f32) * 0.35).clamp(0.0, self.picker_max_scroll);
            self.dirty = true;
        } else if self.show_now_playing() && self.quick_launcher_open && self.drawer_tab == 4 {
            self.step_calendar_month(if delta > 0 { -1 } else { 1 });
            self.dirty = true;
        } else if self.expanded && self.brightness_mode {
            let step: i32 = if delta > 0 { 5 } else { -5 };
            self.brightness_level = (self.brightness_level as i32 + step).clamp(5, 100) as u8;
            effects.push(UiEffect::SetBrightness(self.brightness_level));
            self.dirty = true;
        } else {
            let step = if delta > 0 { 4 } else { -4 };
            effects.push(UiEffect::AdjustVolume(step));
        }
        effects
    }

    pub fn on_char(&mut self, ch: char) -> Vec<UiEffect> {
        let mut effects = Vec::new();
        let Some(field) = self.focused_field else {
            return effects;
        };
        if ch == '\r' || ch == '\n' {
            if field == FieldId::QuickCommandInput {
                self.execute_selected_quick_command(&mut effects);
            } else if field == FieldId::DDayInput {
                self.submit_dday_draft(&mut effects);
            } else if field == FieldId::BorderlessHost {
                let host = format!("{}{}", self.edit_buffer, self.ime_comp)
                    .trim()
                    .to_string();
                self.focused_field = None;
                self.edit_buffer.clear();
                self.ime_comp.clear();
                effects.push(UiEffect::SetFocusable(false));
                if !host.is_empty() {
                    self.borderless_host_draft = host.clone();
                    effects.push(UiEffect::BorderlessConnect(host));
                }
            } else {
                self.commit_focused_field(&mut effects);
                effects.push(UiEffect::SetFocusable(false));
            }
            self.dirty = true;
            return effects;
        }
        if ch == '\x1b' {
            if field == FieldId::QuickCommandInput {
                self.toggle_quick_command_bar(false, &mut effects);
            } else {
                self.focused_field = None;
                self.ime_comp.clear();
                effects.push(UiEffect::SetFocusable(false));
            }
            self.dirty = true;
            return effects;
        }
        if ch == '\x01' {
            // Ctrl+A: clear edit buffer so user can immediately type/paste replacement
            self.edit_buffer.clear();
            self.ime_comp.clear();
            self.sync_live_field_draft(field);
            self.dirty = true;
            return effects;
        }
        if ch == '\x08' {
            self.edit_buffer.pop();
            self.sync_live_field_draft(field);
            self.dirty = true;
            return effects;
        }
        if ch.is_control() {
            return effects;
        }
        let allowed = match field {
            FieldId::AnimSpeed | FieldId::LyricsTransSpeed | FieldId::GlassBorderWidth => {
                (ch.is_ascii_digit() || ch == '.') && self.edit_buffer.len() < 6
            }
            FieldId::LyricsOffset => {
                (ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+')
                    && self.edit_buffer.len() < 6
            }
            FieldId::QuickAppName => self.edit_buffer.chars().count() < 28,
            FieldId::QuickAppTarget => self.edit_buffer.chars().count() < 200,
            FieldId::FontSearch => self.edit_buffer.chars().count() < 36,
            FieldId::StickyNoteInput => self.edit_buffer.chars().count() < 72,
            FieldId::QuickCommandInput => self.edit_buffer.chars().count() < 120,
            FieldId::DDayInput => self.edit_buffer.chars().count() < 48,
            FieldId::CustomQrInput => self.edit_buffer.chars().count() < 180,
            FieldId::AirClipManualHost => self.edit_buffer.chars().count() < 120,
            FieldId::BorderlessKey => self.edit_buffer.chars().count() < 32,
            FieldId::BorderlessHost => self.edit_buffer.chars().count() < 48,
            _ => ch.is_ascii_digit() && self.edit_buffer.len() < 5,
        };
        if allowed {
            self.edit_buffer.push(ch);
            self.sync_live_field_draft(field);
            self.dirty = true;
        }
        effects
    }

    pub fn current_focused_field_text(&self) -> Option<String> {
        self.focused_field
            .map(|_| format!("{}{}", self.edit_buffer, self.ime_comp))
    }

    pub fn on_paste_text(&mut self, raw: &str) {
        if self.focused_field.is_none() && self.quick_cmd_open {
            self.focused_field = Some(FieldId::QuickCommandInput);
            self.edit_buffer = self.quick_cmd_draft.clone();
        }
        let Some(field) = self.focused_field else {
            return;
        };
        let cleaned: String = raw
            .trim()
            .chars()
            .map(|c| if c == '\r' || c == '\n' || c == '\t' { ' ' } else { c })
            .filter(|c| !c.is_control())
            .collect();
        if cleaned.is_empty() {
            return;
        }
        let max_len = match field {
            FieldId::AnimSpeed | FieldId::LyricsTransSpeed | FieldId::GlassBorderWidth | FieldId::LyricsOffset => 6,
            FieldId::QuickAppName => 28,
            FieldId::QuickAppTarget => 200,
            FieldId::FontSearch => 36,
            FieldId::StickyNoteInput => 72,
            FieldId::QuickCommandInput => 120,
            FieldId::DDayInput => 48,
            FieldId::CustomQrInput => 180,
            FieldId::AirClipManualHost => 120,
            FieldId::BorderlessKey => 32,
            FieldId::BorderlessHost => 48,
            _ => 5,
        };
        if matches!(
            field,
            FieldId::BorderlessKey | FieldId::BorderlessHost | FieldId::AirClipManualHost
        ) {
            self.edit_buffer.clear();
            self.ime_comp.clear();
        }
        for ch in cleaned.chars() {
            if self.edit_buffer.chars().count() >= max_len {
                break;
            }
            let ok = match field {
                FieldId::AnimSpeed | FieldId::LyricsTransSpeed | FieldId::GlassBorderWidth => {
                    ch.is_ascii_digit() || ch == '.'
                }
                FieldId::LyricsOffset => {
                    ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+'
                }
                FieldId::BorderlessKey => !ch.is_whitespace(),
                FieldId::QuickAppName
                | FieldId::QuickAppTarget
                | FieldId::FontSearch
                | FieldId::StickyNoteInput
                | FieldId::QuickCommandInput
                | FieldId::DDayInput
                | FieldId::CustomQrInput
                | FieldId::AirClipManualHost
                | FieldId::BorderlessHost => true,
                _ => ch.is_ascii_digit(),
            };
            if ok {
                self.edit_buffer.push(if field == FieldId::BorderlessKey {
                    ch.to_ascii_uppercase()
                } else {
                    ch
                });
            }
        }
        self.sync_live_field_draft(field);
        self.dirty = true;
    }

    fn sync_live_field_draft(&mut self, field: FieldId) {
        let combined = format!("{}{}", self.edit_buffer, self.ime_comp);
        match field {
            FieldId::FontSearch => self.font_search = combined,
            FieldId::QuickCommandInput => {
                if self.quick_cmd_draft != combined {
                    self.quick_cmd_draft = combined;
                    self.quick_cmd_sel = 0;
                }
            }
            FieldId::DDayInput => self.dday_draft = combined,
            FieldId::CustomQrInput => self.custom_qr_draft = combined,
            FieldId::AirClipManualHost => self.airclip_manual_draft = combined,
            FieldId::BorderlessHost => self.borderless_host_draft = combined,
            _ => {}
        }
    }

    pub fn on_window_deactivated(&mut self) -> Vec<UiEffect> {
        let mut effects = Vec::new();
        if self.recording_hotkey {
            self.recording_hotkey = false;
            self.dirty = true;
        }
        if self.quick_cmd_open {
            self.quick_cmd_open = false;
            if self.focused_field == Some(FieldId::QuickCommandInput) {
                self.quick_cmd_draft = format!("{}{}", self.edit_buffer, self.ime_comp)
                    .trim()
                    .to_string();
                self.focused_field = None;
                self.ime_comp.clear();
            }
            if !self.hovered && !self.settings_open {
                self.expanded = false;
            }
            self.dirty = true;
        }
        effects.push(UiEffect::SetFocusable(false));
        effects
    }

    /// Handles special virtual keys (`Esc`, `Enter`, `Up`/`Down`/`Tab`, `Ctrl+Backspace`, `Ctrl+A`/`U`,
    /// and live shortcut recording). Returns `(handled_suppress_char, effects)`.
    pub fn on_key_down(
        &mut self,
        vk: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
    ) -> (bool, Vec<UiEffect>) {
        let mut effects = Vec::new();

        // 1. Live Hotkey Recorder in Studio
        if self.recording_hotkey {
            if vk == 0x1B {
                self.recording_hotkey = false;
                effects.push(UiEffect::SetFocusable(false));
                self.dirty = true;
                return (true, effects);
            }
            let mut mods = 0u32;
            if alt {
                mods |= crate::services::power_suite::MOD_ALT_FLAG;
            }
            if ctrl {
                mods |= crate::services::power_suite::MOD_CTRL_FLAG;
            }
            if shift {
                mods |= crate::services::power_suite::MOD_SHIFT_FLAG;
            }
            if win {
                mods |= crate::services::power_suite::MOD_WIN_FLAG;
            }
            if let Some((m, k)) = crate::services::power_suite::normalize_recorded_hotkey(mods, vk)
            {
                self.recording_hotkey = false;
                self.config.enable_quick_cmd_hotkey = true;
                self.config.quick_cmd_mods = m;
                self.config.quick_cmd_vk = k;
                effects.push(UiEffect::UpdateQuickCmdHotkey {
                    enable: true,
                    mods: m,
                    vk: k,
                });
                effects.push(UiEffect::SaveConfig);
                effects.push(UiEffect::SetFocusable(false));
                self.dirty = true;
            }
            return (true, effects);
        }

        // 2. Quick Command navigation & global Esc/Enter even if input clicked out
        if self.quick_cmd_open {
            if vk == 0x1B {
                self.toggle_quick_command_bar(false, &mut effects);
                return (true, effects);
            }
            if vk == 0x26 {
                // VK_UP
                let len = self.current_quick_suggestions().len();
                if len > 0 {
                    self.quick_cmd_sel = if self.quick_cmd_sel == 0 {
                        len - 1
                    } else {
                        self.quick_cmd_sel - 1
                    };
                    self.dirty = true;
                }
                return (true, effects);
            }
            if vk == 0x28 || (vk == 0x09 && !ctrl && !alt) {
                // VK_DOWN or Tab
                let len = self.current_quick_suggestions().len();
                if len > 0 {
                    self.quick_cmd_sel = if shift && vk == 0x09 {
                        if self.quick_cmd_sel == 0 {
                            len - 1
                        } else {
                            self.quick_cmd_sel - 1
                        }
                    } else {
                        (self.quick_cmd_sel + 1) % len
                    };
                    self.dirty = true;
                }
                return (true, effects);
            }
            if vk == 0x0D && self.ime_comp.is_empty() {
                self.execute_selected_quick_command(&mut effects);
                return (true, effects);
            }
        }

        // 3. Convenient editing shortcuts inside any focused text field
        if let Some(field) = self.focused_field {
            if ctrl && vk == 0x08 {
                // Ctrl + Backspace: delete previous word
                let trimmed = self.edit_buffer.trim_end_matches(' ');
                let next_len = trimmed
                    .rfind(|c: char| c.is_whitespace() || matches!(c, '/' | '\\' | '+' | '-' | '*' | '('))
                    .map(|idx| idx + 1)
                    .unwrap_or(0);
                self.edit_buffer.truncate(next_len);
                self.sync_live_field_draft(field);
                self.dirty = true;
                return (true, effects);
            }
            if (ctrl && (vk == 0x55 || vk == 0x4C || vk == 0x2E))
                || (ctrl && vk == 0x41 && shift)
            {
                // Ctrl+U / Ctrl+L / Ctrl+Delete / Ctrl+Shift+A -> clear field
                self.edit_buffer.clear();
                self.ime_comp.clear();
                self.sync_live_field_draft(field);
                self.dirty = true;
                return (true, effects);
            }
        }

        (false, effects)
    }

    pub fn set_ime_comp(&mut self, comp: String) {
        if self.ime_comp != comp {
            self.ime_comp = comp;
            if let Some(f) = self.focused_field {
                self.sync_live_field_draft(f);
            }
            self.dirty = true;
        }
    }

    pub fn on_ime_commit(&mut self, text: &str) {
        self.ime_comp.clear();
        let Some(field) = self.focused_field else {
            self.dirty = true;
            return;
        };
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            let allowed = match field {
                FieldId::AnimSpeed | FieldId::LyricsTransSpeed | FieldId::GlassBorderWidth => {
                    (ch.is_ascii_digit() || ch == '.') && self.edit_buffer.len() < 6
                }
                FieldId::LyricsOffset => {
                    (ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+')
                        && self.edit_buffer.len() < 6
                }
                FieldId::QuickAppName => self.edit_buffer.chars().count() < 28,
                FieldId::QuickAppTarget => self.edit_buffer.chars().count() < 200,
                FieldId::FontSearch => self.edit_buffer.chars().count() < 36,
                FieldId::StickyNoteInput => self.edit_buffer.chars().count() < 72,
                FieldId::QuickCommandInput => self.edit_buffer.chars().count() < 120,
                FieldId::DDayInput => self.edit_buffer.chars().count() < 48,
                FieldId::CustomQrInput => self.edit_buffer.chars().count() < 180,
                FieldId::AirClipManualHost => self.edit_buffer.chars().count() < 120,
                FieldId::BorderlessKey => self.edit_buffer.chars().count() < 32,
                FieldId::BorderlessHost => self.edit_buffer.chars().count() < 48,
                _ => ch.is_ascii_digit() && self.edit_buffer.len() < 5,
            };
            if allowed {
                self.edit_buffer.push(ch);
            }
        }
        self.sync_live_field_draft(field);
        self.dirty = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_slider_pos(
        &mut self,
        id: SliderId,
        rect: RectF,
        min: f32,
        max: f32,
        mouse_x: f32,
        effects: &mut Vec<UiEffect>,
        is_release: bool,
    ) {
        let ratio = ((mouse_x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
        let val = min + ratio * (max - min);
        match id {
            SliderId::Seek => {
                let eff_dur = if self.media.duration_secs > 0.0 {
                    self.media.duration_secs
                } else if self.has_expanded_lyrics() {
                    self.lyrics.duration_secs.unwrap_or(0.0)
                } else {
                    0.0
                };
                if eff_dur > 0.0 {
                    let target = (ratio as f64 * eff_dur).round();
                    self.display_pos_secs = target;
                    if is_release {
                        self.seek_hold_until =
                            Some(Instant::now() + std::time::Duration::from_millis(1200));
                        effects.push(UiEffect::MediaCmd(MediaCommand::Seek(target)));
                    }
                }
            }
            SliderId::Volume => {
                let lvl = val.round().clamp(0.0, 100.0) as u32;
                self.volume = VolumeState {
                    level: lvl,
                    muted: lvl == 0,
                };
                effects.push(UiEffect::SetVolume(lvl));
                if !self.expanded {
                    self.volume_hud_until =
                        Some(Instant::now() + std::time::Duration::from_millis(1600));
                }
            }
            SliderId::Brightness => {
                let lvl = val.round().clamp(5.0, 100.0) as u8;
                self.brightness_level = lvl;
                effects.push(UiEffect::SetBrightness(lvl));
            }
            SliderId::AppVolume(pid) => {
                let lvl = val.round().clamp(0.0, 100.0) as u32;
                if let Some(s) = self.app_audio_sessions.iter_mut().find(|a| a.pid == pid) {
                    s.level = lvl;
                    s.muted = lvl == 0;
                }
                effects.push(UiEffect::SetAppVolume(pid, lvl));
            }
            SliderId::AnimSpeed => {
                self.config.animation_speed = ((val * 20.0).round() / 20.0).clamp(0.3, 2.0);
            }
            SliderId::LyricsTransSpeed => {
                self.config.lyrics_transition_speed = ((val * 20.0).round() / 20.0).clamp(0.3, 2.5);
            }
            SliderId::LyricsOffset => {
                self.config.lyrics_offset_secs = ((val * 10.0).round() / 10.0).clamp(-2.0, 2.0);
                self.sync_active_lyric(Instant::now(), 0.0);
            }
            SliderId::FontScale => {
                self.config.font_scale = (val.round() / 100.0).clamp(0.85, 1.35);
            }
            SliderId::FontWeight => {
                self.config.font_weight = (((val / 50.0).round() * 50.0).clamp(400.0, 700.0)) as u16;
            }
            SliderId::GlassOpacity => {
                self.config.glass_opacity = (val.round() / 100.0).clamp(0.20, 0.88);
            }
            SliderId::GlassBlur => {
                self.config.glass_blur = val.round().clamp(0.0, 36.0);
            }
            SliderId::Specular => {
                self.config.specular_intensity = (val.round() / 100.0).clamp(0.0, 1.0);
            }
            SliderId::GlassPrismatic => {
                self.config.glass_prismatic = (val.round() / 100.0).clamp(0.0, 1.0);
            }
            SliderId::GlassTintStrength => {
                self.config.glass_tint_strength = (val.round() / 100.0).clamp(0.0, 1.0);
            }
            SliderId::GlassBorderWidth => {
                self.config.glass_border_width = ((val * 10.0).round() / 10.0).clamp(0.5, 2.2);
            }
            SliderId::GlassCornerSoftness => {
                self.config.glass_corner_softness = (val.round() / 100.0).clamp(0.50, 1.35);
            }
            SliderId::Shadow => {
                self.config.shadow_intensity = (val.round() / 100.0).clamp(0.0, 1.0);
            }
            SliderId::HoverDelay => {
                self.config.hover_open_delay_ms =
                    (((val / 10.0).round() * 10.0).clamp(0.0, 800.0)) as u32;
            }
            SliderId::AutoCollapse => {
                self.config.auto_collapse_ms =
                    (((val / 50.0).round() * 50.0).clamp(0.0, 6000.0)) as u32;
            }
            SliderId::NotifDuration => {
                let secs = val.round().clamp(2.0, 15.0) as u32;
                self.config.notif_duration_ms = secs * 1000;
            }
            SliderId::IslandScale => {
                self.config.scale = (val.round() / 100.0).clamp(0.85, 1.25);
            }
        }
    }

    fn read_field_text(&self, field: FieldId) -> String {
        match field {
            FieldId::AnimSpeed => format!("{:.2}", self.config.animation_speed),
            FieldId::LyricsTransSpeed => format!("{:.2}", self.config.lyrics_transition_speed),
            FieldId::LyricsOffset => format!("{:.1}", self.config.lyrics_offset_secs),
            FieldId::FontScale => format!("{}", (self.config.font_scale * 100.0).round() as u32),
            FieldId::FontWeight => self.config.font_weight.to_string(),
            FieldId::GlassOpacity => {
                format!("{}", (self.config.glass_opacity * 100.0).round() as u32)
            }
            FieldId::GlassBlur => format!("{}", self.config.glass_blur.round() as u32),
            FieldId::Specular => {
                format!("{}", (self.config.specular_intensity * 100.0).round() as u32)
            }
            FieldId::GlassPrismatic => {
                format!("{}", (self.config.glass_prismatic * 100.0).round() as u32)
            }
            FieldId::GlassTintStrength => {
                format!("{}", (self.config.glass_tint_strength * 100.0).round() as u32)
            }
            FieldId::GlassBorderWidth => format!("{:.1}", self.config.glass_border_width),
            FieldId::GlassCornerSoftness => {
                format!("{}", (self.config.glass_corner_softness * 100.0).round() as u32)
            }
            FieldId::Shadow => {
                format!("{}", (self.config.shadow_intensity * 100.0).round() as u32)
            }
            FieldId::HoverDelay => self.config.hover_open_delay_ms.to_string(),
            FieldId::AutoCollapse => self.config.auto_collapse_ms.to_string(),
            FieldId::NotifDuration => ((self.config.notif_duration_ms + 500) / 1000)
                .clamp(2, 15)
                .to_string(),
            FieldId::IslandScale => format!("{}", (self.config.scale * 100.0).round() as u32),
            FieldId::QuickAppName => self.qa_draft_name.clone(),
            FieldId::QuickAppTarget => self.qa_draft_target.clone(),
            FieldId::FontSearch => self.font_search.clone(),
            FieldId::StickyNoteInput => self.note_draft.clone(),
            FieldId::QuickCommandInput => self.quick_cmd_draft.clone(),
            FieldId::DDayInput => self.dday_draft.clone(),
            FieldId::CustomQrInput => self.custom_qr_draft.clone(),
            FieldId::AirClipManualHost => self.airclip_manual_draft.clone(),
            FieldId::BorderlessKey => self.config.borderless_security_key.clone(),
            FieldId::BorderlessHost => self.borderless_host_draft.clone(),
        }
    }

    fn commit_focused_field(&mut self, effects: &mut Vec<UiEffect>) {
        let Some(field) = self.focused_field.take() else {
            return;
        };
        let raw = format!("{}{}", self.edit_buffer, self.ime_comp)
            .trim()
            .to_string();
        self.ime_comp.clear();
        let mut changed = true;

        match field {
            FieldId::AnimSpeed => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.animation_speed = v.clamp(0.3, 2.0);
                } else {
                    changed = false;
                }
            }
            FieldId::LyricsTransSpeed => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.lyrics_transition_speed = v.clamp(0.3, 2.5);
                } else {
                    changed = false;
                }
            }
            FieldId::LyricsOffset => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.lyrics_offset_secs = ((v * 10.0).round() / 10.0).clamp(-2.0, 2.0);
                    self.sync_active_lyric(Instant::now(), 0.0);
                } else {
                    changed = false;
                }
            }
            FieldId::FontScale => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.font_scale = (v / 100.0).clamp(0.85, 1.35);
                } else {
                    changed = false;
                }
            }
            FieldId::FontWeight => {
                if let Ok(v) = raw.parse::<u16>() {
                    self.config.font_weight = v.clamp(400, 700);
                } else {
                    changed = false;
                }
            }
            FieldId::GlassOpacity => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.glass_opacity = (v / 100.0).clamp(0.20, 0.88);
                } else {
                    changed = false;
                }
            }
            FieldId::GlassBlur => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.glass_blur = v.clamp(0.0, 36.0);
                } else {
                    changed = false;
                }
            }
            FieldId::Specular => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.specular_intensity = (v / 100.0).clamp(0.0, 1.0);
                } else {
                    changed = false;
                }
            }
            FieldId::GlassPrismatic => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.glass_prismatic = (v / 100.0).clamp(0.0, 1.0);
                } else {
                    changed = false;
                }
            }
            FieldId::GlassTintStrength => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.glass_tint_strength = (v / 100.0).clamp(0.0, 1.0);
                } else {
                    changed = false;
                }
            }
            FieldId::GlassBorderWidth => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.glass_border_width = v.clamp(0.5, 2.2);
                } else {
                    changed = false;
                }
            }
            FieldId::GlassCornerSoftness => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.glass_corner_softness = (v / 100.0).clamp(0.50, 1.35);
                } else {
                    changed = false;
                }
            }
            FieldId::Shadow => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.shadow_intensity = (v / 100.0).clamp(0.0, 1.0);
                } else {
                    changed = false;
                }
            }
            FieldId::HoverDelay => {
                if let Ok(v) = raw.parse::<u32>() {
                    self.config.hover_open_delay_ms = v.clamp(0, 1000);
                } else {
                    changed = false;
                }
            }
            FieldId::AutoCollapse => {
                if let Ok(v) = raw.parse::<u32>() {
                    self.config.auto_collapse_ms = v.clamp(0, 12000);
                } else {
                    changed = false;
                }
            }
            FieldId::NotifDuration => {
                if let Ok(v) = raw.parse::<u32>() {
                    self.config.notif_duration_ms = v.clamp(2, 15) * 1000;
                } else {
                    changed = false;
                }
            }
            FieldId::IslandScale => {
                if let Ok(v) = raw.parse::<f32>() {
                    self.config.scale = (v / 100.0).clamp(0.85, 1.25);
                } else {
                    changed = false;
                }
            }
            FieldId::QuickAppName => {
                self.qa_draft_name = raw;
                changed = false;
            }
            FieldId::QuickAppTarget => {
                self.qa_draft_target = raw;
                changed = false;
            }
            FieldId::FontSearch => {
                self.font_search = raw;
                changed = false;
            }
            FieldId::StickyNoteInput => {
                if !raw.is_empty() {
                    self.config.sticky_notes.insert(0, raw);
                    self.config.sticky_notes.truncate(6);
                    self.note_draft.clear();
                    changed = true;
                } else {
                    self.note_draft.clear();
                    changed = false;
                }
            }
            FieldId::QuickCommandInput => {
                // Never auto-execute on blur (otherwise clicking Close '✕' would execute the draft!).
                self.quick_cmd_draft = raw;
                changed = false;
            }
            FieldId::DDayInput => {
                // Keep typed draft intact when clicking calendar days so user can pick date after typing!
                self.dday_draft = raw;
                changed = false;
            }
            FieldId::CustomQrInput => {
                if let Some(mat) = crate::services::power_suite::encode_qr_auto(&raw) {
                    self.custom_qr_text = raw.clone();
                    self.custom_qr_draft = raw;
                    self.custom_qr_matrix = Some(mat);
                } else {
                    self.custom_qr_draft = raw;
                }
                changed = false;
            }
            FieldId::AirClipManualHost => {
                if !raw.is_empty() {
                    effects.push(UiEffect::AirClipPairManual(raw));
                    self.airclip_manual_draft.clear();
                    self.airclip_manual_open = false;
                }
                changed = false;
            }
            FieldId::BorderlessKey => {
                let norm = raw.trim().to_ascii_uppercase();
                if !norm.is_empty() {
                    self.config.borderless_security_key = norm;
                    effects.push(UiEffect::BorderlessSyncConfig);
                    changed = true;
                } else {
                    changed = false;
                }
            }
            FieldId::BorderlessHost => {
                // Only preserve draft on blur — never auto-connect unless Enter or Connect button is pressed!
                self.borderless_host_draft = raw;
                changed = false;
            }
        }
        if changed {
            effects.push(UiEffect::SaveConfig);
        }
    }

    fn current_quick_query(&self) -> String {
        if self.focused_field == Some(FieldId::QuickCommandInput) {
            format!("{}{}", self.edit_buffer, self.ime_comp)
        } else {
            self.quick_cmd_draft.clone()
        }
    }

    fn current_quick_suggestions(&self) -> Vec<crate::services::power_suite::QuickCommandIntent> {
        let q = self.current_quick_query();
        let quick_pairs: Vec<(String, String)> = self
            .config
            .quick_apps
            .iter()
            .map(|a| (a.name.clone(), a.target.clone()))
            .collect();
        let inst_pairs: Vec<(String, String)> = self
            .cleaner
            .snapshot
            .installed_apps
            .iter()
            .map(|a| (a.name.clone(), a.target.clone()))
            .collect();
        crate::services::power_suite::rank_quick_commands(&q, &quick_pairs, &inst_pairs)
    }

    pub fn toggle_quick_command_bar(&mut self, open: bool, effects: &mut Vec<UiEffect>) {
        self.quick_cmd_open = open;
        self.recording_hotkey = false;
        if open {
            self.expanded = true;
            self.settings_open = false;
            self.audio_picker_open = false;
            self.quick_launcher_open = false;
            self.quick_cmd_sel = 0;
            self.focused_field = Some(FieldId::QuickCommandInput);
            self.edit_buffer = self.quick_cmd_draft.clone();
            self.ime_comp.clear();
            if self.cleaner.snapshot.installed_apps.is_empty() {
                effects.push(UiEffect::RefreshInstalledApps);
            }
            effects.push(UiEffect::SetFocusable(true));
        } else {
            if self.focused_field == Some(FieldId::QuickCommandInput) {
                self.quick_cmd_draft = format!("{}{}", self.edit_buffer, self.ime_comp)
                    .trim()
                    .to_string();
                self.focused_field = None;
                self.ime_comp.clear();
            }
            if !self.hovered && !self.settings_open {
                self.expanded = false;
            }
            effects.push(UiEffect::SetFocusable(false));
            effects.push(UiEffect::RestorePreviousWindow);
        }
        self.dirty = true;
    }

    fn execute_selected_quick_command(&mut self, effects: &mut Vec<UiEffect>) {
        use crate::services::power_suite::QuickCommandIntent;
        let suggestions = self.current_quick_suggestions();
        let chosen = suggestions
            .get(self.quick_cmd_sel)
            .or_else(|| suggestions.first())
            .cloned()
            .unwrap_or(QuickCommandIntent::Empty);

        if matches!(chosen, QuickCommandIntent::Empty) {
            return;
        }

        let clear_and_close = |s: &mut Self, eff: &mut Vec<UiEffect>, keep_open_panel: bool, restore_prev_win: bool| {
            s.quick_cmd_draft.clear();
            s.edit_buffer.clear();
            s.ime_comp.clear();
            s.quick_cmd_sel = 0;
            if s.focused_field == Some(FieldId::QuickCommandInput) {
                s.focused_field = None;
            }
            s.quick_cmd_open = false;
            if !keep_open_panel && !s.hovered && !s.settings_open {
                s.expanded = false;
            }
            eff.push(UiEffect::SetFocusable(false));
            if restore_prev_win {
                eff.push(UiEffect::RestorePreviousWindow);
            }
            s.dirty = true;
        };

        match chosen {
            QuickCommandIntent::Empty => {}
            QuickCommandIntent::MathResult { raw_value, .. } => {
                if !raw_value.is_empty() {
                    self.clip_copied_flash = Some((
                        raw_value.clone(),
                        Instant::now() + std::time::Duration::from_millis(1400),
                    ));
                    effects.push(UiEffect::CopyTextToClipboard(raw_value));
                    effects.push(UiEffect::PlaySound(SystemSound::Pick));
                    clear_and_close(self, effects, false, true);
                }
            }
            QuickCommandIntent::StartTimer { mins } => {
                self.pomo_total_secs = mins * 60;
                self.pomo_remaining_secs = mins * 60;
                self.pomo_running = true;
                self.pomo_last_tick = Instant::now();
                clear_and_close(self, effects, true, false);
                self.expanded = true;
                self.quick_launcher_open = true;
                self.drawer_tab = 2;
            }
            QuickCommandIntent::AddNote { text } => {
                self.config.sticky_notes.insert(0, text);
                self.config.sticky_notes.truncate(6);
                effects.push(UiEffect::SaveConfig);
                clear_and_close(self, effects, true, false);
                self.expanded = true;
                self.quick_launcher_open = true;
                self.drawer_tab = 3;
            }
            QuickCommandIntent::MakeQr { text } => {
                if let Some(mat) = crate::services::power_suite::encode_qr_auto(&text) {
                    self.custom_qr_draft = text.clone();
                    self.custom_qr_text = text;
                    self.custom_qr_matrix = Some(mat);
                    clear_and_close(self, effects, true, false);
                    self.expanded = true;
                    self.quick_launcher_open = true;
                    self.drawer_tab = 1;
                }
            }
            QuickCommandIntent::SetBrightness { level } => {
                self.brightness_level = level.clamp(5, 100);
                self.brightness_mode = true;
                effects.push(UiEffect::SetBrightness(self.brightness_level));
                clear_and_close(self, effects, false, true);
            }
            QuickCommandIntent::FlushDnsAndPing => {
                effects.push(UiEffect::FlushDnsAndPing);
                clear_and_close(self, effects, false, true);
            }
            QuickCommandIntent::OpenStudio => {
                clear_and_close(self, effects, true, false);
                self.settings_open = true;
                self.expanded = true;
            }
            QuickCommandIntent::RunBoost => {
                effects.push(UiEffect::PcBoost);
                clear_and_close(self, effects, false, true);
            }
            QuickCommandIntent::ToggleCaffeine => {
                self.caffeine_active = !self.caffeine_active;
                self.caffeine_until = None;
                effects.push(UiEffect::SetCaffeine(self.caffeine_active));
                clear_and_close(self, effects, false, true);
            }
            QuickCommandIntent::SendAirClip { target_query } => {
                let qlo = target_query.to_ascii_lowercase();
                let peer_id = if qlo.is_empty() {
                    self.airclip_peers.first().map(|p| p.device_id.clone())
                } else {
                    self.airclip_peers
                        .iter()
                        .find(|p| p.name.to_ascii_lowercase().contains(&qlo) || p.ip.contains(&qlo))
                        .map(|p| p.device_id.clone())
                };
                if let Some(pid) = peer_id {
                    effects.push(UiEffect::AirClipSendClipboard(pid));
                    clear_and_close(self, effects, false, true);
                } else {
                    clear_and_close(self, effects, true, false);
                    self.expanded = true;
                    self.quick_launcher_open = true;
                    self.drawer_tab = 1;
                    effects.push(UiEffect::AirClipScanPeers);
                }
            }
            QuickCommandIntent::LaunchApp { target, .. } => {
                effects.push(UiEffect::LaunchQuickApp(target));
                clear_and_close(self, effects, false, false);
            }
        }
    }

    /// Renders a complete GPU Direct2D frame!
    pub fn render(&mut self, r: &mut NativeRenderer) {
        self.widgets.clear();

        // Lazily upload extracted 32x32 native Windows app icons into GPU brushes (zero I/O in ui.rs!)
        if !self.app_icon_raw.is_empty() {
            let pending: Vec<(String, Option<(u32, u32, Vec<u8>)>)> =
                self.app_icon_raw.drain().collect();
            for (target, raw_opt) in pending {
                let art = raw_opt.and_then(|(w, h, bytes)| r.create_icon_art_bgra(w, h, &bytes));
                self.app_icon_gpu.insert(target, art);
            }
        }

        // Decode updated album art lazily on GPU only when thumbnail_id changes,
        // filtering out temporary transparent-corner browser icons (Chrome/Edge logo flash!)
        // and holding the previous artwork cleanly until real artwork arrives!
        if self.media.thumbnail_id != self.art_id {
            self.art_id = self.media.thumbnail_id;
            if let Some(bytes) = self.media.thumbnail_bytes.take() {
                if let Some(decoded) = r.decode_art(&bytes) {
                    let is_browser = matches!(
                        self.media.app_name.as_str(),
                        "Chrome"
                            | "Edge"
                            | "Cốc Cốc"
                            | "Brave"
                            | "Opera"
                            | "Vivaldi"
                            | "Firefox"
                            | "Zen"
                    );
                    if !(is_browser && decoded.is_placeholder_icon) {
                        self.art = Some(decoded);
                    }
                }
            } else if self.media.thumbnail_id == 0 {
                self.art = None;
            }
        } else if self.media.thumbnail_bytes.is_some() {
            self.media.thumbnail_bytes = None;
        }

        // Measure dynamic idle pill width only when collapsed/idle inputs change (zero per-frame DirectWrite allocs!)
        if !self.show_studio() {
            let minute = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
                / 60;
            let sig = ((self.media.has_session as u64) << 63)
                ^ ((self.config.show_media_in_idle as u64) << 62)
                ^ ((self.config.show_clock as u64) << 61)
                ^ ((self.config.clock_24h as u64) << 60)
                ^ ((self.config.show_sys_stats as u64) << 59)
                ^ ((self.config.show_fps_overlay as u64) << 58)
                ^ ((self.config.show_battery as u64) << 57)
                ^ ((self.stats.has_battery as u64) << 56)
                ^ ((self.stats.is_charging as u64) << 55)
                ^ ((self.config.show_privacy_dots as u64) << 54)
                ^ ((self.stats.camera_active as u64) << 53)
                ^ ((self.stats.mic_active as u64) << 52)
                ^ ((self.stats.battery_percent as u64) << 44)
                ^ ((self.stats.cpu_percent as u64) << 36)
                ^ ((self.stats.ram_percent as u64) << 28)
                ^ ((self.live_fps as u64) << 20)
                ^ (((self.config.scale * 100.0).round() as u64) << 12)
                ^ (((self.config.font_scale * 100.0).round() as u64) << 4)
                ^ (self.config.font_family.len() as u64)
                ^ minute.wrapping_mul(2654435761)
                ^ ((self.config.show_weather as u64) << 54)
                ^ ((self.weather.ready as u64) << 53)
                ^ ((self.weather.temp_c as u64).wrapping_mul(131))
                ^ ((self.weather.kind as u64) << 49)
                ^ ((self.caffeine_active as u64) << 48)
                ^ ((self.pomo_remaining_secs as u64).wrapping_mul(97))
                ^ ((self.config.show_net_speed as u64) << 47)
                ^ ((self.stats.net_down_kbps as u64).wrapping_mul(193))
                ^ ((self.config.show_dday_badge as u64) << 46)
                ^ ((self.config.dday_events.len() as u64).wrapping_mul(257));
            if sig != self.idle_width_sig {
                self.idle_width_sig = sig;
                self.update_idle_width(r);
            }

            // Compute Lyric Pill width: dynamic per-sentence spring OR fixed per-song longest line!
            if self.is_lyric_pill_active() {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                self.config.lyrics_show_icon.hash(&mut h);
                self.config.lyrics_idle_lines.hash(&mut h);
                self.config.lyrics_dynamic_width.hash(&mut h);
                self.config.lyrics_align.hash(&mut h);
                (self.lyrics.status as u8).hash(&mut h);
                self.lyrics.lines.len().hash(&mut h);
                self.lyrics.track_key.hash(&mut h);
                self.media.title.hash(&mut h);
                self.media.artist.hash(&mut h);
                // Always re-evaluate width & wrap state when active sentence changes!
                self.lyric_line_idx.hash(&mut h);
                self.lyric_is_real.hash(&mut h);
                self.lyric_cur_text.hash(&mut h);
                (self.config.scale * 100.0).round().to_bits().hash(&mut h);
                (self.config.font_scale * 100.0)
                    .round()
                    .to_bits()
                    .hash(&mut h);
                self.config.font_family.hash(&mut h);
                self.idle_metrics
                    .right_total
                    .round()
                    .to_bits()
                    .hash(&mut h);
                let lyr_sig = h.finish();
                if lyr_sig != self.lyric_pill_w_sig {
                    self.lyric_pill_w_sig = lyr_sig;
                    self.update_lyric_pill_width(r);
                }
            }
        }

        let style = self.ui_style();
        let accent = self.style_accent();
        let crisp = self.config.font_sharpness == "crisp";
        let family = self.config.font_family.clone();
        let fscale = self.config.font_scale.clamp(0.85, 1.35);
        let base_w = self.config.font_weight.clamp(400, 700);

        let cx = self.capsule_rect.x;
        let cy = self.capsule_rect.y;
        let cw = self.capsule_rect.w;
        let ch = self.capsule_rect.h;
        let cr = self.cur_r;

        if self.expanded
            || self.quick_cmd_open
            || self.is_spring_moving()
            || self.show_airclip_offer_banner()
            || self.show_notif_banner()
            || self.show_vol_hud()
        {
            r.ensure_full_viewport();
        } else if self.is_lyric_pill_active() {
            r.ensure_dip_viewport(0.0, cy - 18.0, CANVAS_W, ch + 40.0);
        } else {
            r.ensure_dip_viewport(cx - 24.0, cy - 18.0, cw + 48.0, ch + 40.0);
        }

        r.begin_frame(&self.config.font_sharpness);

        let (ambient_art, ambient_opacity) =
            if self.config.ambient_glow
                && self.media.has_session
                && !self.show_studio()
                && style == UiStyle::ClassicLiquid
            {
                let op = if self.show_now_playing() { 0.50 } else { 0.32 };
                (self.art.as_ref(), op)
            } else {
                (None, 0.0)
            };

        let eff_preset: &str = match style {
            UiStyle::VisionPearl => "vision",
            UiStyle::IndustrialTe => {
                if self.show_studio() || self.show_now_playing() {
                    "industrial"
                } else {
                    "industrial-oled"
                }
            }
            UiStyle::AuroraVelvet => "velvet",
            UiStyle::ClassicLiquid => self.config.glass_preset.as_str(),
        };

        // Sync real-time DWM GPU Gaussian-blurred backdrop strictly to our morphing capsule!
        r.sync_backdrop(
            cx,
            cy,
            cw,
            ch,
            cr,
            eff_preset,
            if style == UiStyle::IndustrialTe {
                0.0
            } else {
                self.config.glass_blur
            },
            1.0,
        );

        let tint_color = match style {
            UiStyle::AuroraVelvet => Some(Rgba::u8(244, 114, 182, 1.0)),
            UiStyle::VisionPearl | UiStyle::IndustrialTe => None,
            UiStyle::ClassicLiquid => match self.config.glass_tint_mode.as_str() {
                "clear" => None,
                "ice" => Some(Rgba::u8(56, 189, 248, 1.0)),
                "violet" => Some(Rgba::u8(167, 139, 250, 1.0)),
                "warm" => Some(Rgba::u8(251, 191, 36, 1.0)),
                _ => ambient_art.map(|a| a.tint),
            },
        };
        let light_glass = match style {
            UiStyle::VisionPearl => true,
            UiStyle::IndustrialTe => self.show_studio() || self.show_now_playing(),
            UiStyle::AuroraVelvet => false,
            UiStyle::ClassicLiquid => match self.config.glass_theme.as_str() {
                "light" => true,
                "auto" => self.windows_light_theme,
                _ => false,
            },
        };
        let glass_extras = LiquidGlassExtras {
            prismatic: match style {
                UiStyle::IndustrialTe => 0.0,
                UiStyle::VisionPearl => 0.12,
                _ => self.config.glass_prismatic,
            },
            cursor_sheen: if self.config.glass_cursor_sheen
                && self.hovered
                && style != UiStyle::IndustrialTe
            {
                Some((self.mouse_x, self.mouse_y))
            } else {
                None
            },
            tint_color,
            tint_strength: match style {
                UiStyle::AuroraVelvet => 0.36,
                UiStyle::ClassicLiquid if self.config.glass_tint_mode == "clear" => 0.0,
                UiStyle::ClassicLiquid => self.config.glass_tint_strength,
                _ => 0.0,
            },
            light_glass,
            border_width: self.config.glass_border_width,
        };

        r.draw_liquid_capsule(
            cx,
            cy,
            cw,
            ch,
            cr,
            eff_preset,
            self.config.glass_opacity,
            if style == UiStyle::IndustrialTe {
                0.0
            } else {
                self.config.specular_intensity
            },
            self.config.shadow_intensity,
            self.show_studio(),
            ambient_art,
            ambient_opacity,
            glass_extras,
        );

        let adapt_mode = match style {
            UiStyle::VisionPearl => 1,
            UiStyle::IndustrialTe => {
                if self.show_studio() || self.show_now_playing() {
                    2
                } else {
                    0
                }
            }
            UiStyle::AuroraVelvet => 0,
            UiStyle::ClassicLiquid => {
                if light_glass {
                    1
                } else {
                    0
                }
            }
        };
        r.set_light_adapt(adapt_mode);

        // Clip interior cleanly inside capsule bounds
        r.push_rect_clip(cx + 2.0, cy + 2.0, (cw - 4.0).max(1.0), (ch - 4.0).max(1.0));

        if self.show_studio() && ch > 230.0 {
            self.render_studio(r, cx, cy, cw, ch, accent, &family, fscale, base_w, crisp);
        } else if self.show_now_playing() && ch > 110.0 {
            self.render_now_playing(r, cx, cy, cw, ch, accent, &family, fscale, base_w, crisp);
        } else if self.show_vol_hud() && cw > 210.0 {
            self.render_volume_hud(r, cx, cy, cw, ch, accent, &family, fscale, crisp);
        } else if self.show_airclip_offer_banner() && ch > 54.0 {
            self.render_airclip_offer_banner(r, cx, cy, cw, ch, &family, fscale, crisp);
        } else if self.show_notif_banner() && ch > 54.0 {
            self.render_notif_banner(r, cx, cy, cw, ch, &family, fscale, base_w, crisp);
        } else {
            self.render_idle_pill(r, cx, cy, cw, ch, accent, &family, fscale, base_w, crisp);
            if style == UiStyle::IndustrialTe {
                // Signature Teenage Engineering active Vermilion LED indicator dot on Idle Telemetry Module
                let prev = r.set_light_adapt(0);
                r.fill_circle(cx + 8.0, cy + 8.0, 2.5, Rgba::u8(255, 77, 0, 0.98));
                r.draw_rounded_rect(
                    cx + 0.6,
                    cy + 0.6,
                    (cw - 1.2).max(2.0),
                    (ch - 1.2).max(2.0),
                    (cr - 0.5).max(2.0),
                    1.0,
                    Rgba::new(1.0, 1.0, 1.0, 0.16),
                );
                r.set_light_adapt(prev);
            }
        }

        r.pop_rect_clip();
        r.set_light_adapt(0);
        r.end_frame_dirty(true, cx, cy, cw, ch);
        self.dirty = false;
    }

    /// Resolves `(prev2, prev, cur, next)` non-empty lyric texts around active playback time (0 allocs!).
    fn resolve_lyric_window(&self) -> (&str, &str, &str, &str) {
        let lines = &self.lyrics.lines;
        let find_prev_ne = |from: usize, skip: usize| -> &str {
            let mut rem = skip;
            for i in (0..from).rev() {
                let txt = lines[i].text.trim();
                if !txt.is_empty() {
                    if rem == 0 {
                        return txt;
                    }
                    rem -= 1;
                }
            }
            ""
        };
        let find_next_ne = |from_inclusive: usize, skip: usize| -> &str {
            let mut rem = skip;
            for l in lines.iter().skip(from_inclusive) {
                let txt = l.text.trim();
                if !txt.is_empty() {
                    if rem == 0 {
                        return txt;
                    }
                    rem -= 1;
                }
            }
            ""
        };

        if let Some(idx) = self.lyric_line_idx {
            let cur = lines.get(idx).map(|l| l.text.trim()).unwrap_or("");
            (
                find_prev_ne(idx, 1),
                find_prev_ne(idx, 0),
                cur,
                find_next_ne(idx + 1, 0),
            )
        } else {
            let total_delay = 0.35 + self.config.lyrics_offset_secs as f64;
            let next_start = lines
                .partition_point(|l| l.time_secs <= (self.display_pos_secs - total_delay).max(0.0));
            let intro_label = if !self.lyric_cur_text.is_empty() {
                self.lyric_cur_text.as_str()
            } else {
                self.media.title.trim()
            };
            (
                find_prev_ne(next_start, 1),
                find_prev_ne(next_start, 0),
                intro_label,
                find_next_ne(next_start, 0),
            )
        }
    }

    fn update_lyric_pill_width(&mut self, r: &mut NativeRenderer) {
        let s = self.config.scale.clamp(0.85, 1.25);
        let family = self.config.font_family.clone();
        let eff_fscale = self.config.font_scale.clamp(0.85, 1.35) * s;
        let active_sz = 12.8 * eff_fscale;
        let sub_sz = 11.0 * eff_fscale;

        let right_total = self.idle_metrics.right_total;
        let extra = if right_total > 0.0 {
            right_total + if self.config.lyrics_show_icon { 94.0 * s } else { 84.0 * s }
        } else if self.config.lyrics_show_icon {
            78.0 * s
        } else {
            70.0 * s
        };
        let min_w = (if self.config.lyrics_show_icon {
            170.0 * s
        } else {
            145.0 * s
        } + if right_total > 0.0 {
            right_total + 24.0 * s
        } else {
            0.0
        })
        .min(CANVAS_W - 24.0);
        let max_w = if right_total > 0.0 {
            CANVAS_W - 24.0
        } else {
            (if self.config.lyrics_show_icon {
                480.0 * s
            } else {
                460.0 * s
            })
            .min(CANVAS_W - 24.0)
        };
        let max_text_w = (max_w - extra).max(120.0);
        let has_ready = self.has_expanded_lyrics();
        let cfg_lines = self.config.lyrics_idle_lines.clamp(1, 3);
        let vis_lines = if has_ready && self.lyric_is_real {
            cfg_lines
        } else {
            1
        };
        // Sleek horizontal column (`280 * eff_fscale` in 1-line mode, `258 * eff_fscale` in 2/3-line mode)
        // so medium 45-85 char lyrics ALWAYS stay on 2 balanced lines instead of splitting into 3!
        let base_col_w = (if cfg_lines == 1 {
            280.0 * eff_fscale
        } else {
            258.0 * eff_fscale
        })
        .min(max_text_w);

        // In Fixed Width mode, compute BOTH column width (preserving 2-line wraps & full font size!)
        // AND fixed box height ONCE per song so the card stays rock-solid!
        let col_w = if !self.config.lyrics_dynamic_width && has_ready {
            let song_sig = format!(
                "{}|{}|{}|{:.2}|{:.2}",
                self.lyrics.track_key, family, cfg_lines, eff_fscale, base_col_w
            );
            if self.lyric_fixed_song_key != song_sig || self.lyric_fixed_col_w < 10.0 {
                let non_empty: Vec<&str> = self
                    .lyrics
                    .lines
                    .iter()
                    .map(|l| l.text.trim())
                    .filter(|t| !t.is_empty())
                    .collect();
                let active_wt = if cfg_lines == 1 { 600 } else { 700 };
                let mut widths: Vec<f32> = Vec::with_capacity(non_empty.len());
                let mut min_preserve_wrap_w = 0.0f32;
                for &txt in &non_empty {
                    let blk = score_wrap_lyric_dp(
                        r, txt, base_col_w, max_text_w, &family, active_sz, active_wt,
                    );
                    let w = blk.widths.iter().copied().fold(0.0f32, f32::max);
                    if w > 1.0 {
                        widths.push(w);
                        // Preserve enough column width so sentences that fit on 2 balanced lines
                        // NEVER get squeezed into 3 short lines inside Fixed mode!
                        if blk.lines.len() >= 2 && w > min_preserve_wrap_w {
                            min_preserve_wrap_w = w;
                        }
                    }
                }
                let compact_w = if widths.is_empty() {
                    base_col_w
                } else {
                    widths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    let p90_idx = ((widths.len() - 1) * 9) / 10;
                    widths[p90_idx]
                        .max(min_preserve_wrap_w + 2.0)
                        .clamp(185.0 * eff_fscale, base_col_w)
                };

                // Precompute exact fixed height across every real 1/2/3-sentence window of the song
                let active_lh = (12.8 * eff_fscale * 1.15).max(14.0 * s);
                let sub_lh = (11.0 * eff_fscale * 1.15).max(12.5 * s);
                let sentence_gap = 7.5 * s;
                let fit_lim = compact_w.max(150.0 * s);
                let mut act_counts: Vec<u8> = Vec::with_capacity(non_empty.len());
                let mut sub_counts: Vec<u8> = Vec::with_capacity(non_empty.len());
                for &txt in &non_empty {
                    let ba = score_wrap_lyric_dp(
                        r, txt, compact_w, fit_lim, &family, active_sz, active_wt,
                    );
                    act_counts.push(ba.lines.len().clamp(1, 4) as u8);
                    if cfg_lines >= 2 {
                        let bs =
                            score_wrap_lyric_dp(r, txt, compact_w, fit_lim, &family, sub_sz, 500);
                        sub_counts.push(bs.lines.len().clamp(1, 4) as u8);
                    }
                }
                let mut win_heights: Vec<f32> = Vec::with_capacity(non_empty.len());
                for i in 0..non_empty.len() {
                    let ah = (active_lh * act_counts[i] as f32).max(16.5 * s);
                    let wh = match cfg_lines {
                        3 => {
                            let ph = if i > 0 {
                                (sub_lh * sub_counts[i - 1] as f32).max(14.0 * s)
                            } else {
                                14.0 * s
                            };
                            let nh = if i + 1 < non_empty.len() {
                                (sub_lh * sub_counts[i + 1] as f32).max(14.0 * s)
                            } else {
                                14.0 * s
                            };
                            ph + sentence_gap + ah + sentence_gap + nh + 24.0 * s
                        }
                        2 => {
                            let nh = if i + 1 < non_empty.len() {
                                (sub_lh * sub_counts[i + 1] as f32).max(14.0 * s)
                            } else {
                                14.0 * s
                            };
                            ah + sentence_gap + nh + 24.0 * s
                        }
                        _ => (ah + 26.0 * s).max(40.0 * s),
                    };
                    win_heights.push(wh);
                }
                let fixed_h = if win_heights.is_empty() {
                    40.0 * s
                } else {
                    win_heights
                        .sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    // For 1-line mode use P95 + generous 86 DIP cap so 3-4 line rap bars NEVER crowd the border!
                    // For 2/3-line mode keep P80 so normal windows stay snug without tall voids.
                    let idx = if cfg_lines == 1 {
                        ((win_heights.len() - 1) * 19) / 20
                    } else {
                        ((win_heights.len() - 1) * 4) / 5
                    };
                    let max_cap = match cfg_lines {
                        3 => 132.0 * eff_fscale,
                        2 => 96.0 * eff_fscale,
                        _ => 86.0 * eff_fscale,
                    };
                    win_heights[idx].clamp(40.0 * s, max_cap)
                };
                self.lyric_fixed_col_w = compact_w;
                self.lyric_fixed_h = fixed_h.min(CANVAS_H - 20.0).ceil();
                self.lyric_fixed_song_key = song_sig;
            }
            self.lyric_fixed_col_w
        } else {
            base_col_w
        };

        let mut max_line_w = 0.0f32;
        let mut prev_sub: u8 = 1;
        let mut active_sub: u8 = 1;
        let mut next_sub: u8 = 1;
        let active_wt = if vis_lines == 1 { 600 } else { 700 };

        if has_ready && self.lyric_is_real {
            let (prev2_txt, prev_txt, cur_txt, next_txt) = self.resolve_lyric_window();
            let prev2_s = prev2_txt.to_string();
            let prev_s = prev_txt.to_string();
            let cur_s = cur_txt.to_string();
            let next_s = next_txt.to_string();
            let prev_anim_s = self.lyric_prev_text.clone();

            let fit_lim = if self.config.lyrics_dynamic_width {
                max_text_w
            } else {
                col_w.max(140.0 * s)
            };

            let blk_cur =
                score_wrap_lyric_dp(r, &cur_s, col_w, fit_lim, &family, active_sz, active_wt);
            let cur_w = blk_cur.widths.iter().copied().fold(0.0f32, f32::max);
            active_sub = blk_cur.lines.len().clamp(1, 4) as u8;

            let blk_next = if vis_lines >= 2 && !next_s.is_empty() {
                score_wrap_lyric_dp(r, &next_s, col_w, fit_lim, &family, sub_sz, 500)
            } else {
                WrappedBlock::default()
            };
            let next_w = blk_next.widths.iter().copied().fold(0.0f32, f32::max);
            next_sub = blk_next.lines.len().clamp(1, 4) as u8;

            let blk_prev = if vis_lines >= 2 && !prev_s.is_empty() {
                let (psz, pwt) = if vis_lines == 2 {
                    (12.4 * eff_fscale, 700)
                } else {
                    (sub_sz, 500)
                };
                score_wrap_lyric_dp(r, &prev_s, col_w, fit_lim, &family, psz, pwt)
            } else {
                WrappedBlock::default()
            };
            let prev_w = if vis_lines >= 3 {
                blk_prev.widths.iter().copied().fold(0.0f32, f32::max)
            } else {
                0.0
            };
            prev_sub = blk_prev.lines.len().clamp(1, 4) as u8;

            let blk_prev2 = if vis_lines >= 3 && !prev2_s.is_empty() {
                score_wrap_lyric_dp(r, &prev2_s, col_w, fit_lim, &family, sub_sz, 500)
            } else {
                WrappedBlock::default()
            };

            let blk_prev_anim = if vis_lines == 1 && !prev_anim_s.is_empty() {
                score_wrap_lyric_dp(r, &prev_anim_s, col_w, fit_lim, &family, active_sz, 600)
            } else {
                WrappedBlock::default()
            };

            self.lyric_cache_prev2 = blk_prev2;
            self.lyric_cache_prev = blk_prev;
            self.lyric_cache_cur = blk_cur;
            self.lyric_cache_next = blk_next;
            self.lyric_cache_prev_anim = blk_prev_anim;

            // Chromium Step C: shrink-wrap container tightly to `max(line_widths)` (zero empty right/left space!)
            if self.config.lyrics_dynamic_width {
                max_line_w = (cur_w.max(next_w).max(prev_w) + 2.0 * s).min(max_text_w);
            } else {
                max_line_w = (col_w.max(cur_w).max(next_w).max(prev_w) + 2.0 * s).min(max_text_w);
            }
        } else {
            self.lyric_cache_prev2 = WrappedBlock::default();
            self.lyric_cache_prev = WrappedBlock::default();
            self.lyric_cache_cur = WrappedBlock::default();
            self.lyric_cache_next = WrappedBlock::default();
            self.lyric_cache_prev_anim = WrappedBlock::default();
        }
        if max_line_w < 10.0 {
            // Fallback song title: NEVER 2-line wrap, NEVER truncate — expands cleanly or ping-pong scrolls!
            let fb = self.lyric_fallback_text();
            let w = r.measure_text_width(&fb, &family, active_sz, 600).ceil();
            max_line_w = (w + 10.0 * s).min(max_text_w);
            prev_sub = 1;
            active_sub = 1;
            next_sub = 1;
        }

        self.lyric_prev_sublines = prev_sub;
        self.lyric_active_sublines = active_sub;
        self.lyric_next_sublines = next_sub;
        self.lyric_pill_measured_w = (max_line_w + extra).clamp(min_w, max_w).ceil();
        self.lyric_cur_w = 0.0;
        self.lyric_scroll_px = 0.0;
    }

    fn update_idle_width(&mut self, r: &mut NativeRenderer) {
        let s = self.config.scale.clamp(0.85, 1.25);
        let family = self.config.font_family.clone();
        let fscale = self.config.font_scale.clamp(0.85, 1.35) * s;

        let has_media = self.config.show_media_in_idle && self.media.has_session;
        let has_bat = self.config.show_battery && self.stats.has_battery;
        let has_priv = (self.config.show_privacy_dots
            && (self.stats.camera_active || self.stats.mic_active))
            || self.caffeine_active;
        let has_weather = self.config.show_weather && self.weather.ready;
        let has_net = self.config.show_net_speed && self.stats.net_down_kbps >= 20;
        let has_right = self.config.show_clock
            || has_weather
            || has_bat
            || (self.config.show_sys_stats && self.stats.ram_percent > 0)
            || has_net
            || self.config.show_fps_overlay
            || has_priv;

        // Compact minimal media group: album art + equalizer bars (song title hidden!)
        let thumb_sz = 22.0 * s;
        let eq_w = 16.5 * s;
        let media_gap = 8.0 * s;
        let left_w = if has_media {
            thumb_sz + media_gap + eq_w
        } else {
            0.0
        };

        let clk_str = if self.config.show_clock {
            let base = format_clock_now(self.config.clock_24h);
            if self.pomo_remaining_secs > 0 {
                let mm = self.pomo_remaining_secs / 60;
                let ss = self.pomo_remaining_secs % 60;
                Some(format!("{base} · {mm:02}:{ss:02}"))
            } else {
                Some(base)
            }
        } else if self.pomo_remaining_secs > 0 {
            let mm = self.pomo_remaining_secs / 60;
            let ss = self.pomo_remaining_secs % 60;
            Some(format!("{mm:02}:{ss:02}"))
        } else {
            None
        };
        let clk_w = clk_str
            .as_ref()
            .map(|t| r.measure_text_width(t, &family, 13.0 * fscale, 600).ceil() + 2.0 * s)
            .unwrap_or(0.0);

        let dday_str = if self.config.show_dday_badge && !self.config.dday_events.is_empty() {
            let (ty, tm, td) = local_today_ymd();
            crate::services::power_suite::nearest_upcoming_dday(&self.config.dday_events, ty, tm, td)
                .and_then(|(_, diff, badge)| if diff <= 60 { Some(badge) } else { None })
        } else {
            None
        };
        let dday_w = dday_str
            .as_ref()
            .map(|t| (r.measure_text_width(t, &family, 10.0 * fscale, 700).ceil() + 11.0 * s).max(28.0 * s))
            .unwrap_or(0.0);

        let weather_str = if has_weather {
            Some(format!("{}°", self.weather.temp_c))
        } else {
            None
        };
        let weather_txt_w = weather_str
            .as_ref()
            .map(|t| r.measure_text_width(t, &family, 12.0 * fscale, 600).ceil())
            .unwrap_or(0.0);
        let weather_w = if has_weather {
            16.5 * s + weather_txt_w
        } else {
            0.0
        };

        let bat_str = if has_bat {
            Some(format!("{}%", self.stats.battery_percent))
        } else {
            None
        };
        let bat_txt_w = bat_str
            .as_ref()
            .map(|t| r.measure_text_width(t, &family, 12.0 * fscale, 600).ceil())
            .unwrap_or(0.0);
        let bat_w = if has_bat { 24.5 * s + bat_txt_w } else { 0.0 };

        let (sys_str, sys_is_ram_icon) =
            if self.config.show_sys_stats && self.stats.ram_percent > 0 {
                (Some(format!("{}%", self.stats.ram_percent)), true)
            } else {
                (None, false)
            };
        let sys_txt_w = sys_str
            .as_ref()
            .map(|t| r.measure_text_width(t, &family, 11.5 * fscale, 600).ceil() + 2.0 * s)
            .unwrap_or(0.0);
        let sys_w = if sys_is_ram_icon {
            15.5 * s + sys_txt_w
        } else {
            sys_txt_w
        };

        let net_str = if self.config.show_net_speed {
            crate::services::power_suite::format_net_speed_compact(self.stats.net_down_kbps)
        } else {
            None
        };
        let net_w = net_str
            .as_ref()
            .map(|t| r.measure_text_width(t, &family, 11.2 * fscale, 700).ceil() + 2.0 * s)
            .unwrap_or(0.0);

        let fps_str = if self.config.show_fps_overlay {
            let fps_val = if self.live_fps > 0 {
                self.live_fps
            } else {
                self.hardware.effective_fps_target
            };
            Some(format!("{fps_val}Hz"))
        } else {
            None
        };
        let fps_w = fps_str
            .as_ref()
            .map(|t| r.measure_text_width(t, &family, 11.5 * fscale, 700).ceil() + 2.0 * s)
            .unwrap_or(0.0);

        let priv_w = if has_priv {
            let dots = (self.config.show_privacy_dots && self.stats.camera_active) as usize
                + (self.config.show_privacy_dots && self.stats.mic_active) as usize
                + (self.caffeine_active as usize);
            dots as f32 * 8.0 * s + (dots.saturating_sub(1) as f32) * 4.0 * s
        } else {
            0.0
        };

        let mut right_w = 0.0f32;
        let mut r_items = 0;
        if clk_w > 0.0 {
            right_w += clk_w;
            r_items += 1;
        }
        if dday_w > 0.0 {
            if r_items > 0 {
                right_w += 6.0 * s;
            }
            right_w += dday_w;
            r_items += 1;
        }
        if weather_w > 0.0 {
            if r_items > 0 {
                right_w += 8.0 * s;
            }
            right_w += weather_w;
            r_items += 1;
        }
        if bat_w > 0.0 {
            if r_items > 0 {
                right_w += 9.0 * s;
            }
            right_w += bat_w;
            r_items += 1;
        }
        if sys_w > 0.0 {
            if r_items > 0 {
                right_w += 8.0 * s;
            }
            right_w += sys_w;
            r_items += 1;
        }
        if net_w > 0.0 {
            if r_items > 0 {
                right_w += 8.0 * s;
            }
            right_w += net_w;
            r_items += 1;
        }
        if fps_w > 0.0 {
            if r_items > 0 {
                right_w += 8.0 * s;
            }
            right_w += fps_w;
            r_items += 1;
        }
        if priv_w > 0.0 {
            if r_items > 0 {
                right_w += 8.0 * s;
            }
            right_w += priv_w;
        }

        self.idle_metrics = IdleTextMetrics {
            clk_str,
            clk_w,
            dday_str,
            dday_w,
            weather_str,
            weather_txt_w,
            weather_w,
            bat_str,
            bat_txt_w,
            bat_w,
            sys_str,
            sys_w,
            sys_is_ram_icon,
            net_str,
            net_w,
            fps_str,
            fps_w,
            priv_w,
            right_total: right_w,
        };

        let left_pad = if has_media { 9.0 * s } else { 14.0 * s };
        let right_pad = if has_priv { 11.0 * s } else { 14.0 * s };
        let group_gap = 12.0 * s;

        let total = if has_media && has_right {
            (left_pad + left_w + group_gap + right_w + right_pad).ceil()
        } else if has_media {
            (left_w + 18.0 * s).ceil()
        } else if has_right {
            (right_w + 28.0 * s).ceil()
        } else {
            (120.0 * s).ceil()
        };

        self.idle_measured_w = total.clamp(84.0, 410.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_idle_right_group(
        &mut self,
        r: &mut NativeRenderer,
        mut rx: f32,
        cy: f32,
        ch: f32,
        mid_y: f32,
        s: f32,
        eff_fscale: f32,
        accent: Rgba,
        family: &str,
        crisp: bool,
        has_priv: bool,
    ) {
        let mut cal_hit: Option<RectF> = None;
        {
            let m = &self.idle_metrics;
            if let Some(ref clk) = m.clk_str {
                r.draw_text(
                    clk,
                    rx,
                    cy,
                    m.clk_w + 4.0,
                    ch,
                    family,
                    13.0 * eff_fscale,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, 0.96),
                    TextAlign::Left,
                    crisp,
                );
                let hit_w = m.clk_w + if m.dday_w > 0.0 { 6.0 * s + m.dday_w } else { 0.0 };
                cal_hit = Some(RectF {
                    x: rx,
                    y: cy,
                    w: hit_w,
                    h: ch,
                });
                rx += m.clk_w + if m.dday_w > 0.0 { 6.0 * s } else { 8.0 * s };
            }
            if let Some(ref dd) = m.dday_str {
                let bh = 16.5 * s;
                let by = mid_y - bh * 0.5;
                r.fill_rounded_rect(rx, by, m.dday_w, bh, bh * 0.5, accent.with_alpha(0.24));
                r.draw_rounded_rect(rx, by, m.dday_w, bh, bh * 0.5, 1.0, accent.with_alpha(0.75));
                r.draw_text(
                    dd,
                    rx,
                    by,
                    m.dday_w,
                    bh,
                    family,
                    10.0 * eff_fscale,
                    700,
                    accent,
                    TextAlign::Center,
                    crisp,
                );
                if cal_hit.is_none() {
                    cal_hit = Some(RectF {
                        x: rx,
                        y: cy,
                        w: m.dday_w,
                        h: ch,
                    });
                }
                rx += m.dday_w + 8.0 * s;
            }
            if let Some(ref wtxt) = m.weather_str {
                let w_col = match self.weather.kind {
                    WeatherKind::Clear => Rgba::u8(250, 204, 21, 0.96),
                    WeatherKind::Rain | WeatherKind::Storm => Rgba::u8(96, 165, 250, 0.96),
                    WeatherKind::Snow => Rgba::u8(186, 230, 253, 0.96),
                    WeatherKind::Cloudy => Rgba::new(1.0, 1.0, 1.0, 0.88),
                };
                draw_weather_icon(r, rx + 6.5 * s, mid_y, s, self.weather.kind, w_col);
                r.draw_text(
                    wtxt,
                    (rx + 16.0 * s).round(),
                    cy - 0.3 * s,
                    m.weather_txt_w + 4.0,
                    ch,
                    family,
                    12.0 * eff_fscale,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, 0.92),
                    TextAlign::Left,
                    crisp,
                );
                rx += m.weather_w + 9.0 * s;
            }
            if let Some(ref bat) = m.bat_str {
                draw_battery_icon(
                    r,
                    rx,
                    mid_y + 0.5 * s,
                    s,
                    self.stats.battery_percent,
                    self.stats.is_charging,
                );
                let bat_col = if self.stats.is_charging {
                    Rgba::u8(52, 211, 153, 0.96)
                } else if self.stats.battery_percent <= 20 {
                    Rgba::u8(248, 113, 113, 0.96)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.90)
                };
                r.draw_text(
                    bat,
                    (rx + 24.5 * s).round(),
                    cy - 0.5 * s,
                    m.bat_txt_w + 4.0,
                    ch,
                    family,
                    12.0 * eff_fscale,
                    600,
                    bat_col,
                    TextAlign::Left,
                    crisp,
                );
                rx += m.bat_w + 9.0 * s;
            }
            if let Some(ref sys) = m.sys_str {
                let ram_col = if self.stats.ram_percent >= 85 {
                    Rgba::u8(248, 113, 113, 0.98)
                } else if self.stats.ram_percent >= 70 {
                    Rgba::u8(251, 191, 36, 0.96)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.86)
                };
                if m.sys_is_ram_icon {
                    draw_ram_icon(r, rx + 6.0 * s, mid_y, s, ram_col);
                    r.draw_text(
                        sys,
                        (rx + 15.0 * s).round(),
                        cy,
                        m.sys_w - 13.0 * s + 4.0,
                        ch,
                        family,
                        11.5 * eff_fscale,
                        600,
                        ram_col,
                        TextAlign::Left,
                        crisp,
                    );
                } else {
                    r.draw_text(
                        sys,
                        rx,
                        cy,
                        m.sys_w + 4.0,
                        ch,
                        family,
                        11.5 * eff_fscale,
                        600,
                        ram_col,
                        TextAlign::Left,
                        crisp,
                    );
                }
                rx += m.sys_w + 8.0 * s;
            }
            if let Some(ref net) = m.net_str {
                r.draw_text(
                    net,
                    rx,
                    cy,
                    m.net_w + 4.0,
                    ch,
                    family,
                    11.2 * eff_fscale,
                    700,
                    Rgba::u8(52, 211, 153, 0.96),
                    TextAlign::Left,
                    crisp,
                );
                rx += m.net_w + 8.0 * s;
            }
            if let Some(ref fps) = m.fps_str {
                r.draw_text(
                    fps,
                    rx,
                    cy,
                    m.fps_w + 4.0,
                    ch,
                    family,
                    11.5 * eff_fscale,
                    700,
                    accent,
                    TextAlign::Left,
                    crisp,
                );
                rx += m.fps_w + 8.0 * s;
            }
            if has_priv && m.priv_w > 0.0 {
                let mut dx = rx + 4.0 * s;
                if self.caffeine_active {
                    r.fill_circle(dx, mid_y, 5.0 * s, Rgba::u8(251, 191, 36, 0.28));
                    r.fill_circle(dx, mid_y, 3.0 * s, Rgba::u8(251, 191, 36, 1.0));
                    dx += 12.0 * s;
                }
                if self.config.show_privacy_dots && self.stats.camera_active {
                    r.fill_circle(dx, mid_y, 5.2 * s, Rgba::u8(34, 197, 94, 0.28));
                    r.fill_circle(dx, mid_y, 3.1 * s, Rgba::u8(34, 197, 94, 1.0));
                    dx += 12.0 * s;
                }
                if self.config.show_privacy_dots && self.stats.mic_active {
                    r.fill_circle(dx, mid_y, 5.2 * s, Rgba::u8(251, 146, 60, 0.28));
                    r.fill_circle(dx, mid_y, 3.1 * s, Rgba::u8(251, 146, 60, 1.0));
                }
            }
        }
        if let Some(hr) = cal_hit {
            if self.config.show_dday_badge {
                self.widgets.push(HitItem {
                    rect: hr,
                    action: WidgetAction::OpenCalendarDrawer,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_idle_pill(
        &mut self,
        r: &mut NativeRenderer,
        cx: f32,
        cy: f32,
        cw: f32,
        ch: f32,
        accent: Rgba,
        family: &str,
        fscale: f32,
        _base_w: u16,
        crisp: bool,
    ) {
        let s = self.config.scale.clamp(0.85, 1.25);
        let eff_fscale = fscale * s;
        let mid_y = cy + ch * 0.5;
        let mid_x = cx + cw * 0.5;

        let has_media = self.config.show_media_in_idle && self.media.has_session;
        let has_bat = self.config.show_battery && self.stats.has_battery;
        let has_priv = (self.config.show_privacy_dots
            && (self.stats.camera_active || self.stats.mic_active))
            || self.caffeine_active;
        let has_weather = self.config.show_weather && self.weather.ready;
        let has_net = self.config.show_net_speed && self.stats.net_down_kbps >= 20;
        let has_right = self.config.show_clock
            || has_weather
            || has_bat
            || (self.config.show_sys_stats && self.stats.ram_percent > 0)
            || has_net
            || self.config.show_fps_overlay
            || has_priv;

        let thumb_sz = 22.0 * s;
        let thumb_r = 10.0 * s;
        let media_gap = 8.0 * s;
        let eq_w = 16.5 * s;
        let left_w = thumb_sz + media_gap + eq_w;
        let left_pad = 9.0 * s;
        let group_gap = 12.0 * s;

        // Dedicated Fixed-Width Compact Live Synced Lyrics Pill with Liquid Glass Decorations:
        // Subtle accent rim, mini animated waveform / album art ring, live pulse dot & hairline progress bar.
        if self.is_lyric_pill_active() {
            // 1. Subtle ambient accent rim & delicate top Liquid Glass specular sheen
            let cr = self.cur_r.min(ch * 0.5);
            r.draw_rounded_rect(
                cx + 1.0,
                cy + 1.0,
                (cw - 2.0).max(2.0),
                (ch - 2.0).max(2.0),
                (cr - 1.0).max(2.0),
                1.0,
                accent.with_alpha(if self.media.is_playing { 0.30 } else { 0.14 }),
            );
            let sheen_pad = (cr * 0.9).max(16.0 * s);
            if cw > sheen_pad * 2.0 + 12.0 {
                r.draw_line(
                    cx + sheen_pad,
                    cy + 1.6,
                    cx + cw - sheen_pad,
                    cy + 1.6,
                    1.0,
                    Rgba::new(1.0, 1.0, 1.0, 0.16),
                );
            }

            // 2. Hairline bottom playback progress bar (glowing softly along bottom edge)
            if self.media.duration_secs > 1.0 {
                let prog_pad = (cr * 0.95).max(22.0 * s);
                let prog_w = (cw - prog_pad * 2.0).max(24.0);
                let prog_y = cy + ch - 3.6 * s;
                let ratio = (self.display_pos_secs / self.media.duration_secs).clamp(0.0, 1.0) as f32;
                r.fill_rounded_rect(
                    cx + prog_pad,
                    prog_y,
                    prog_w,
                    1.6 * s,
                    0.8 * s,
                    Rgba::new(1.0, 1.0, 1.0, 0.10),
                );
                if ratio > 0.005 {
                    r.fill_rounded_rect(
                        cx + prog_pad,
                        prog_y,
                        (prog_w * ratio).max(3.0 * s),
                        1.6 * s,
                        0.8 * s,
                        accent.with_alpha(0.84),
                    );
                }
            }

            // 3. Left-side status cluster (Clock / Weather / Battery / RAM) + divider, Lyrics on the right
            let right_total = self.idle_metrics.right_total;
            let lyric_origin = if has_right && right_total > 0.0 {
                let status_x = cx + 14.0 * s;
                self.draw_idle_right_group(
                    r, status_x, cy, ch, mid_y, s, eff_fscale, accent, family, crisp, has_priv,
                );
                let div_x = (status_x + right_total + 10.0 * s).round() + 0.5;
                let div_h = (ch * 0.42).clamp(14.0 * s, 22.0 * s);
                r.draw_line(
                    div_x,
                    mid_y - div_h * 0.5,
                    div_x,
                    mid_y + div_h * 0.5,
                    1.0,
                    Rgba::new(1.0, 1.0, 1.0, 0.16),
                );
                status_x + right_total + 20.0 * s
            } else {
                cx + left_pad
            };

            // Right-side subtle rhythmic pulse dot (generously inset from text)
            let dot_x = cx + cw - 14.0 * s;
            let pulse = if self.media.is_playing {
                0.55 + 0.45 * (self.eq_phase * 1.4).sin()
            } else {
                0.35
            };
            r.fill_circle(
                dot_x,
                mid_y,
                (4.2 + 1.0 * pulse) * s,
                accent.with_alpha(0.20 * pulse),
            );
            r.fill_circle(
                dot_x,
                mid_y,
                2.0 * s,
                accent.with_alpha(0.78 + 0.22 * pulse),
            );
            let right_reserved = 28.0 * s;

            let (tx, tw) = if self.config.lyrics_show_icon {
                let art_x = lyric_origin;
                let ty = mid_y - thumb_sz * 0.5;
                if let Some(ref art) = self.art {
                    r.draw_art_cover(art, art_x, ty, thumb_sz, thumb_sz, thumb_r);
                } else {
                    r.fill_rounded_rect(
                        art_x,
                        ty,
                        thumb_sz,
                        thumb_sz,
                        thumb_r,
                        Rgba::new(1.0, 1.0, 1.0, 0.14),
                    );
                    draw_music_icon(r, art_x + thumb_sz * 0.5, mid_y, 5.5 * s, accent);
                }
                r.draw_rounded_rect(
                    art_x,
                    ty,
                    thumb_sz,
                    thumb_sz,
                    thumb_r,
                    1.0,
                    accent.with_alpha(0.42),
                );
                let start = art_x + thumb_sz + 10.0 * s;
                (start, (cx + cw - right_reserved - start).max(24.0))
            } else {
                // Crisp mini animated waveform bars before lyric text
                let eq_x = if has_right && right_total > 0.0 {
                    lyric_origin + 2.0 * s
                } else {
                    cx + 12.5 * s
                };
                draw_eq_bars_scaled(
                    r,
                    eq_x,
                    mid_y,
                    s * 0.80,
                    self.media.is_playing,
                    self.eq_phase,
                    accent,
                );
                let start = if has_right && right_total > 0.0 {
                    lyric_origin + 22.0 * s
                } else {
                    cx + 34.0 * s
                };
                (start, (cx + cw - right_reserved - start).max(24.0))
            };
            let font_sz = 12.8 * eff_fscale;
            let lyr_align = self.lyric_text_align();
            let vis_lines = if self.has_expanded_lyrics() && self.lyric_is_real {
                self.config.lyrics_idle_lines.clamp(1, 3)
            } else {
                1
            };

            // Multi-line compact mode (2 or 3 rolling lines inside the collapsed pill — ZERO per-frame DirectWrite measuring!)
            if vis_lines >= 2 {
                let t = self.lyric_anim.clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - t).powi(3);
                // Clip strictly inside the flat vertical region so scrolling lines NEVER poke into rounded corner arcs!
                r.push_rect_clip(tx, cy + 10.0 * s, tw, (ch - 20.0 * s).max(1.0));

                let active_lh = (12.8 * eff_fscale * 1.15).max(14.0 * s);
                let sub_lh = (11.0 * eff_fscale * 1.15).max(12.5 * s);
                let sentence_gap = 7.5 * s;

                if vis_lines == 2 {
                    let active_h = (active_lh * self.lyric_active_sublines.clamp(1, 4) as f32)
                        .max(16.5 * s);
                    let next_h =
                        (sub_lh * self.lyric_next_sublines.clamp(1, 4) as f32).max(14.0 * s);
                    let avail_h = (ch - 20.0 * s).max(24.0);
                    let gap = if active_h + sentence_gap + next_h > avail_h {
                        (avail_h - active_h - next_h).clamp(2.5 * s, sentence_gap)
                    } else {
                        sentence_gap
                    };
                    let total_h = active_h + gap + next_h;
                    let top_y = cy + (ch - total_h) * 0.5;
                    let shift = (18.0 * s) * (1.0 - ease);
                    if t < 0.999 && !self.lyric_cache_prev.lines.is_empty() {
                        let a = 0.96 * (1.0 - ease);
                        if a > 0.02 {
                            draw_wrapped_block(
                                r,
                                &self.lyric_cache_prev,
                                tx,
                                top_y - active_lh - gap + shift,
                                tw,
                                active_lh,
                                family,
                                700,
                                Rgba::new(1.0, 1.0, 1.0, a),
                                lyr_align,
                                crisp,
                            );
                        }
                    }
                    if !self.lyric_cache_cur.lines.is_empty() {
                        let a = 0.46 + (0.98 - 0.46) * ease;
                        draw_wrapped_block(
                            r,
                            &self.lyric_cache_cur,
                            tx,
                            top_y + shift,
                            tw,
                            active_h,
                            family,
                            700,
                            Rgba::new(1.0, 1.0, 1.0, a),
                            lyr_align,
                            crisp,
                        );
                    }
                    if !self.lyric_cache_next.lines.is_empty() {
                        let a = 0.46 * ease;
                        if a > 0.02 {
                            draw_wrapped_block(
                                r,
                                &self.lyric_cache_next,
                                tx,
                                top_y + active_h + gap + shift,
                                tw,
                                next_h,
                                family,
                                500,
                                Rgba::new(1.0, 1.0, 1.0, a),
                                lyr_align,
                                crisp,
                            );
                        }
                    }
                } else {
                    let prev_h =
                        (sub_lh * self.lyric_prev_sublines.clamp(1, 4) as f32).max(14.0 * s);
                    let active_h = (active_lh * self.lyric_active_sublines.clamp(1, 4) as f32)
                        .max(16.5 * s);
                    let next_h =
                        (sub_lh * self.lyric_next_sublines.clamp(1, 4) as f32).max(14.0 * s);
                    let avail_h = (ch - 20.0 * s).max(36.0);
                    let content_h = prev_h + active_h + next_h;
                    let gap = if content_h + sentence_gap * 2.0 > avail_h {
                        ((avail_h - content_h) * 0.5).clamp(2.5 * s, sentence_gap)
                    } else {
                        sentence_gap
                    };
                    let total_h = content_h + gap * 2.0;
                    let top_y = cy + (ch - total_h) * 0.5;
                    let prev_y = top_y;
                    let active_y = prev_y + prev_h + gap;
                    let next_y = active_y + active_h + gap;
                    let shift = (18.0 * s) * (1.0 - ease);
                    if t < 0.999 && !self.lyric_cache_prev2.lines.is_empty() {
                        let a = 0.34 * (1.0 - ease).powi(3);
                        if a > 0.02 {
                            draw_wrapped_block(
                                r,
                                &self.lyric_cache_prev2,
                                tx,
                                prev_y - sub_lh - gap + shift,
                                tw,
                                sub_lh,
                                family,
                                500,
                                Rgba::new(1.0, 1.0, 1.0, a),
                                lyr_align,
                                crisp,
                            );
                        }
                    }
                    if !self.lyric_cache_prev.lines.is_empty() {
                        let a = 0.38 + (0.96 - 0.38) * (1.0 - ease);
                        draw_wrapped_block(
                            r,
                            &self.lyric_cache_prev,
                            tx,
                            prev_y + shift,
                            tw,
                            prev_h,
                            family,
                            500,
                            Rgba::new(1.0, 1.0, 1.0, a),
                            lyr_align,
                            crisp,
                        );
                    }
                    if !self.lyric_cache_cur.lines.is_empty() {
                        let a = 0.44 + (0.98 - 0.44) * ease;
                        draw_wrapped_block(
                            r,
                            &self.lyric_cache_cur,
                            tx,
                            active_y + shift,
                            tw,
                            active_h,
                            family,
                            700,
                            Rgba::new(1.0, 1.0, 1.0, a),
                            lyr_align,
                            crisp,
                        );
                    }
                    if !self.lyric_cache_next.lines.is_empty() {
                        let a = 0.44 * ease;
                        if a > 0.02 {
                            draw_wrapped_block(
                                r,
                                &self.lyric_cache_next,
                                tx,
                                next_y + shift,
                                tw,
                                next_h,
                                family,
                                500,
                                Rgba::new(1.0, 1.0, 1.0, a),
                                lyr_align,
                                crisp,
                            );
                        }
                    }
                }
                r.pop_rect_clip();
                return;
            }

            // Fallback song title (intro / instrumental break in 1-line mode):
            // NEVER 2-line wrap, NEVER truncate with "..."! Full width or smooth ping-pong scroll!
            if !self.lyric_is_real {
                let fb = if self.lyric_cur_text.is_empty() {
                    self.lyric_fallback_text()
                } else {
                    self.lyric_cur_text.clone()
                };
                let fb_w = r.measure_text_width(&fb, family, font_sz, 600).ceil();
                let ov = (fb_w - tw + 8.0).max(0.0);
                self.lyric_overflow_px = ov;
                r.push_rect_clip(tx, cy + 2.0, tw, (ch - 4.0).max(1.0));
                if ov > 0.5 {
                    let off = ping_pong_offset(self.title_marquee_secs, ov, 26.0 * s);
                    r.draw_text(
                        &fb,
                        tx - off,
                        cy,
                        fb_w + 24.0,
                        ch,
                        family,
                        font_sz,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, 0.78),
                        TextAlign::Left,
                        crisp,
                    );
                } else {
                    let box_w = tw.max(fb_w + 16.0);
                    let draw_x = match lyr_align {
                        TextAlign::Left => tx,
                        TextAlign::Right => tx + tw - box_w,
                        TextAlign::Center => tx - (box_w - tw) * 0.5,
                    };
                    r.draw_text(
                        &fb,
                        draw_x,
                        cy,
                        box_w,
                        ch,
                        family,
                        font_sz,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, 0.78),
                        lyr_align,
                        crisp,
                    );
                }
                r.pop_rect_clip();
                return;
            }

            // Compact 1-line mode: strict single-row 38 DIP height (fits cleanly on Windows Taskbar!)
            // with smooth horizontal scroll when a lyric sentence is wider than `tw`.
            let cur_txt = self.lyric_cur_text.clone();
            let prev_txt = self.lyric_prev_text.clone();
            if self.lyric_cur_w <= 0.5 && !cur_txt.is_empty() {
                self.lyric_cur_w = r.measure_text_width(&cur_txt, family, font_sz, 600).ceil();
            }
            if self.lyric_prev_w <= 0.5 && !prev_txt.is_empty() {
                self.lyric_prev_w = r.measure_text_width(&prev_txt, family, font_sz, 600).ceil();
            }
            let cur_w = self.lyric_cur_w;
            let ov = (cur_w - tw + 6.0).max(0.0);
            self.lyric_overflow_px = ov;
            if ov <= 0.5 {
                self.lyric_scroll_px = 0.0;
            }
            let scroll = self.lyric_scroll_px.min(ov);
            let prev_scroll = self.lyric_prev_scroll_px;

            let t = self.lyric_anim.clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(4);
            let trans = self.config.lyrics_transition.as_str();
            let base_alpha = if self.lyric_is_real { 0.96 } else { 0.72 };

            let draw_one_line = |r: &mut NativeRenderer,
                                 txt: &str,
                                 txt_w: f32,
                                 sc: f32,
                                 y_off: f32,
                                 alpha: f32| {
                if txt.is_empty() || alpha <= 0.02 {
                    return;
                }
                if txt_w > tw + 0.5 {
                    r.draw_text(
                        txt,
                        tx - sc,
                        cy + y_off,
                        txt_w + 24.0,
                        ch,
                        family,
                        font_sz,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, alpha),
                        TextAlign::Left,
                        crisp,
                    );
                } else {
                    r.draw_text(
                        txt,
                        tx,
                        cy + y_off,
                        tw,
                        ch,
                        family,
                        font_sz,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, alpha),
                        lyr_align,
                        crisp,
                    );
                }
            };

            r.push_rect_clip(tx, cy + 2.0, tw, (ch - 4.0).max(1.0));
            match trans {
                "none" => {
                    draw_one_line(r, &cur_txt, cur_w, scroll, 0.0, base_alpha);
                }
                "slide" => {
                    // Clean full-height vertical slot push (18 DIP) — zero text overlap!
                    let slide_dist = 18.0 * s;
                    if t < 0.999 {
                        let out_alpha = 0.92 * (1.0 - ease).powf(1.6);
                        draw_one_line(
                            r,
                            &prev_txt,
                            self.lyric_prev_w,
                            prev_scroll,
                            -slide_dist * ease,
                            out_alpha,
                        );
                    }
                    draw_one_line(
                        r,
                        &cur_txt,
                        cur_w,
                        scroll,
                        slide_dist * (1.0 - ease),
                        base_alpha * ease,
                    );
                }
                "wipe" => {
                    // Disjoint left/right horizontal wipe — zero overlapping pixels!
                    let reveal_w = (tw * ease).clamp(0.0, tw);
                    if t < 0.999 && tw - reveal_w > 1.0 {
                        let out_alpha = 0.88 * (1.0 - ease).powf(1.2);
                        r.push_rect_clip(tx + reveal_w, cy + 2.0, tw - reveal_w, (ch - 4.0).max(1.0));
                        draw_one_line(r, &prev_txt, self.lyric_prev_w, prev_scroll, 0.0, out_alpha);
                        r.pop_rect_clip();
                    }
                    if reveal_w > 1.0 {
                        r.push_rect_clip(tx, cy + 2.0, reveal_w, (ch - 4.0).max(1.0));
                        draw_one_line(r, &cur_txt, cur_w, scroll, 0.0, base_alpha);
                        r.pop_rect_clip();
                    }
                }
                _ => {
                    // Default "fade": sequential fade-out (0..0.40) -> fade-in (0.40..1.0), ZERO overlap!
                    if t < 0.40 && !prev_txt.is_empty() {
                        let p = (t / 0.40).clamp(0.0, 1.0);
                        let pe = 1.0 - (1.0 - p).powi(2);
                        draw_one_line(
                            r,
                            &prev_txt,
                            self.lyric_prev_w,
                            prev_scroll,
                            -3.5 * s * pe,
                            0.92 * (1.0 - pe),
                        );
                    } else {
                        let p = ((t - 0.40) / 0.60).clamp(0.0, 1.0);
                        let pe = 1.0 - (1.0 - p).powi(3);
                        draw_one_line(
                            r,
                            &cur_txt,
                            cur_w,
                            scroll,
                            3.5 * s * (1.0 - pe),
                            base_alpha * pe,
                        );
                    }
                }
            }
            r.pop_rect_clip();
            return;
        }

        let draw_media_group = |r: &mut NativeRenderer,
                                start_x: f32,
                                art: Option<&DecodedArt>,
                                is_playing: bool,
                                eq_phase: f32| {
            let ty = mid_y - thumb_sz * 0.5;
            if let Some(art) = art {
                r.draw_art_cover(art, start_x, ty, thumb_sz, thumb_sz, thumb_r);
            } else {
                r.fill_rounded_rect(
                    start_x,
                    ty,
                    thumb_sz,
                    thumb_sz,
                    thumb_r,
                    Rgba::new(1.0, 1.0, 1.0, 0.14),
                );
                draw_music_icon(r, start_x + thumb_sz * 0.5, mid_y, 5.5 * s, accent);
            }
            draw_eq_bars_scaled(
                r,
                start_x + thumb_sz + media_gap,
                mid_y,
                s,
                is_playing,
                eq_phase,
                accent,
            );
        };

        // Reuse pre-measured strings & widths from `update_idle_width` (ZERO DirectWrite layout allocs/frame!)
        let right_total = self.idle_metrics.right_total;

        if has_media && has_right {
            // Clean tight Dynamic Island layout: concentric album art on left, status on right, no divider!
            let content_w = left_w + group_gap + right_total;
            let start_x = if cw >= content_w + left_pad + 10.0 * s {
                cx + left_pad
            } else {
                (mid_x - content_w * 0.5).max(cx + 6.0 * s)
            };
            draw_media_group(
                r,
                start_x,
                self.art.as_ref(),
                self.media.is_playing,
                self.eq_phase,
            );
            self.draw_idle_right_group(
                r,
                start_x + left_w + group_gap,
                cy,
                ch,
                mid_y,
                s,
                eff_fscale,
                accent,
                family,
                crisp,
                has_priv,
            );
        } else if has_media {
            draw_media_group(
                r,
                mid_x - left_w * 0.5,
                self.art.as_ref(),
                self.media.is_playing,
                self.eq_phase,
            );
        } else if has_right {
            self.draw_idle_right_group(
                r,
                mid_x - right_total * 0.5,
                cy,
                ch,
                mid_y,
                s,
                eff_fscale,
                accent,
                family,
                crisp,
                has_priv,
            );
        } else {
            let s_tr = i18n::tr(Lang::from_code(&self.config.language));
            r.draw_text(
                s_tr.app_name,
                cx,
                cy,
                cw,
                ch,
                family,
                13.0 * eff_fscale,
                600,
                accent,
                TextAlign::Center,
                crisp,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_volume_hud(
        &mut self,
        r: &mut NativeRenderer,
        cx: f32,
        cy: f32,
        cw: f32,
        ch: f32,
        accent: Rgba,
        family: &str,
        fscale: f32,
        crisp: bool,
    ) {
        let mid_y = cy + ch * 0.5;
        let btn = RectF {
            x: cx + 12.0,
            y: mid_y - 14.0,
            w: 28.0,
            h: 28.0,
        };
        let hovered = btn.contains(self.mouse_x, self.mouse_y);
        r.draw_glass_circle_btn(btn.x + 14.0, mid_y, 14.0, hovered, false, false, accent);
        draw_volume_icon(
            r,
            btn.x + 14.0,
            mid_y,
            self.volume.muted || self.volume.level == 0,
            Rgba::new(1.0, 1.0, 1.0, 0.96),
        );
        self.widgets.push(HitItem {
            rect: btn,
            action: WidgetAction::ToggleMute,
        });

        let track_x = cx + 52.0;
        let track_w = (cw - 110.0).max(40.0);
        let track_rect = RectF {
            x: track_x,
            y: mid_y - 10.0,
            w: track_w,
            h: 20.0,
        };
        let pct = if self.volume.muted {
            0.0
        } else {
            self.volume.level as f32 / 100.0
        };
        draw_slider(r, track_rect, pct, accent);
        self.widgets.push(HitItem {
            rect: track_rect,
            action: WidgetAction::DragSlider {
                id: SliderId::Volume,
                min: 0.0,
                max: 100.0,
            },
        });

        let tr = i18n::tr(Lang::from_code(&self.config.language));
        let lbl = if self.volume.muted {
            tr.mute.to_string()
        } else {
            format!("{}%", self.volume.level)
        };
        r.draw_text(
            &lbl,
            cx + cw - 62.0,
            cy,
            50.0,
            ch,
            family,
            12.0 * fscale,
            600,
            Rgba::new(1.0, 1.0, 1.0, 0.96),
            TextAlign::Right,
            crisp,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_airclip_offer_banner(
        &mut self,
        r: &mut NativeRenderer,
        cx: f32,
        cy: f32,
        cw: f32,
        ch: f32,
        family: &str,
        fscale: f32,
        crisp: bool,
    ) {
        let Some(offer) = self.airclip_offer.clone() else {
            return;
        };
        let lang = Lang::from_code(&self.config.language);
        let tr = i18n::tr(lang);

        let icon_sz = 42.0;
        let ix = cx + 14.0;
        let iy = cy + (ch - icon_sz) * 0.5;
        let emerald = Rgba::u8(52, 211, 153, 0.94);
        r.fill_rounded_rect(ix, iy, icon_sz, icon_sz, 13.0, emerald);
        r.draw_rounded_rect(
            ix,
            iy,
            icon_sz,
            icon_sz,
            13.0,
            1.0,
            Rgba::new(1.0, 1.0, 1.0, 0.30),
        );
        draw_airclip_icon(
            r,
            ix + icon_sz * 0.5,
            iy + icon_sz * 0.5,
            Rgba::u8(5, 32, 22, 0.98),
        );

        let tx = ix + icon_sz + 10.0;
        let btn_decl_w = 24.0;
        let btn_trust_w = (r.measure_text_width(tr.airclip_trust_accept, family, 8.8 * fscale, 700) + 12.0).max(46.0);
        let btn_acc_w = (r.measure_text_width(tr.airclip_accept, family, 8.8 * fscale, 700) + 14.0).max(48.0);
        let right_btns_w = btn_acc_w + btn_trust_w + btn_decl_w + 16.0;
        let tw = (cw - (tx - cx) - right_btns_w - 8.0).max(80.0);

        let title = format!("AirClip · {}", offer.sender_name);
        r.draw_text(
            &title,
            tx,
            cy + 14.0,
            tw,
            18.0,
            family,
            11.4 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.98),
            TextAlign::Left,
            crisp,
        );
        r.draw_text(
            &offer.summary,
            tx,
            cy + 34.0,
            tw,
            18.0,
            family,
            9.8 * fscale,
            500,
            Rgba::new(1.0, 1.0, 1.0, 0.72),
            TextAlign::Left,
            crisp,
        );
        r.draw_text(
            &offer.sender_ip,
            tx,
            cy + 52.0,
            tw,
            14.0,
            family,
            8.6 * fscale,
            500,
            Rgba::u8(167, 243, 208, 0.80),
            TextAlign::Left,
            crisp,
        );

        let by = cy + (ch - 26.0) * 0.5;
        let mut bx = cx + cw - right_btns_w - 6.0;

        let acc_r = RectF { x: bx, y: by, w: btn_acc_w, h: 26.0 };
        let ahov = acc_r.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            acc_r.x,
            acc_r.y,
            acc_r.w,
            acc_r.h,
            9.0,
            Rgba::u8(52, 211, 153, if ahov { 1.0 } else { 0.88 }),
        );
        r.draw_text(
            tr.airclip_accept,
            acc_r.x,
            acc_r.y,
            acc_r.w,
            acc_r.h,
            family,
            9.0 * fscale,
            700,
            Rgba::u8(5, 32, 22, 0.98),
            TextAlign::Center,
            crisp,
        );
        self.widgets.push(HitItem {
            rect: acc_r,
            action: WidgetAction::AirClipRespondOffer {
                offer_id: offer.offer_id.clone(),
                accept: true,
                trust: false,
            },
        });
        bx += btn_acc_w + 5.0;

        let tr_r = RectF { x: bx, y: by, w: btn_trust_w, h: 26.0 };
        let thov = tr_r.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            tr_r.x,
            tr_r.y,
            tr_r.w,
            tr_r.h,
            9.0,
            Rgba::u8(56, 189, 248, if thov { 0.36 } else { 0.24 }),
        );
        r.draw_text(
            tr.airclip_trust_accept,
            tr_r.x,
            tr_r.y,
            tr_r.w,
            tr_r.h,
            family,
            8.8 * fscale,
            700,
            Rgba::u8(186, 230, 253, 0.98),
            TextAlign::Center,
            crisp,
        );
        self.widgets.push(HitItem {
            rect: tr_r,
            action: WidgetAction::AirClipRespondOffer {
                offer_id: offer.offer_id.clone(),
                accept: true,
                trust: true,
            },
        });
        bx += btn_trust_w + 5.0;

        let dec_r = RectF { x: bx, y: by, w: btn_decl_w, h: 26.0 };
        let dhov = dec_r.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            dec_r.x,
            dec_r.y,
            dec_r.w,
            dec_r.h,
            9.0,
            Rgba::new(1.0, 1.0, 1.0, if dhov { 0.22 } else { 0.10 }),
        );
        draw_close_icon(
            r,
            dec_r.x + dec_r.w * 0.5,
            dec_r.y + dec_r.h * 0.5,
            Rgba::new(1.0, 1.0, 1.0, 0.86),
        );
        self.widgets.push(HitItem {
            rect: dec_r,
            action: WidgetAction::AirClipRespondOffer {
                offer_id: offer.offer_id,
                accept: false,
                trust: false,
            },
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_notif_banner(
        &mut self,
        r: &mut NativeRenderer,
        cx: f32,
        cy: f32,
        cw: f32,
        ch: f32,
        family: &str,
        fscale: f32,
        base_w: u16,
        crisp: bool,
    ) {
        let Some(notif) = self.active_notif.clone() else {
            return;
        };
        let lang = Lang::from_code(&self.config.language);
        let brand_col = Rgba::from_hex(notif.accent_hex, 1.0);

        // Whole banner body is clickable to focus the notification's app/browser tab
        let open_rect = RectF {
            x: cx + 4.0,
            y: cy + 4.0,
            w: (cw - 40.0).max(40.0),
            h: (ch - 8.0).max(20.0),
        };
        self.widgets.push(HitItem {
            rect: open_rect,
            action: WidgetAction::OpenNotif,
        });

        // Lazily decode real Windows publisher logo (from AppInfo.DisplayInfo.GetLogo()) once per banner
        if let Some(bytes) = self.active_notif.as_mut().and_then(|n| n.icon_bytes.take()) {
            self.notif_icon = r.decode_art(&bytes);
        }

        // Brand badge squircle on left:
        // 1. Real installed publisher app logo from Windows (`GetLogo()`), if available
        // 2. Dedicated Direct2D vector icon for Quanamic internal HUDs (AirClip, OCR, Audio, Power, Timer)
        // 3. Minimalist Bell vector for generic notifications, or brand monogram for browser-tab fallback
        let icon_sz = 42.0;
        let ix = cx + 14.0;
        let iy = cy + (ch - icon_sz) * 0.5;
        if let Some(ref icon_art) = self.notif_icon {
            r.draw_art_cover(icon_art, ix, iy, icon_sz, icon_sz, 13.0);
            r.draw_rounded_rect(
                ix,
                iy,
                icon_sz,
                icon_sz,
                13.0,
                1.0,
                Rgba::new(1.0, 1.0, 1.0, 0.28),
            );
        } else {
            r.fill_rounded_rect(ix, iy, icon_sz, icon_sz, 13.0, brand_col.with_alpha(0.92));
            r.draw_rounded_rect(
                ix,
                iy,
                icon_sz,
                icon_sz,
                13.0,
                1.0,
                Rgba::new(1.0, 1.0, 1.0, 0.30),
            );
            let badge_txt_col = if notif.accent_hex == "#E2E8F0" {
                Rgba::u8(15, 23, 42, 0.96)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.98)
            };
            let icx = ix + icon_sz * 0.5;
            let icy = iy + icon_sz * 0.5;
            let app_lo = notif.app_name.to_ascii_lowercase();
            let title_lo = notif.title.to_ascii_lowercase();
            if app_lo.contains("borderless") || app_lo.contains("kvm") {
                draw_borderless_icon(r, icx, icy, badge_txt_col);
            } else if app_lo.contains("airclip") || app_lo.contains("handoff") || app_lo.contains("接力") {
                draw_airclip_icon(r, icx, icy, badge_txt_col);
            } else if app_lo.contains("qr") {
                draw_qr_icon(r, icx, icy, badge_txt_col);
            } else if app_lo.contains("dns") || app_lo.contains("ping") || app_lo.contains("net") {
                draw_net_pulse_icon(r, icx, icy, badge_txt_col);
            } else if app_lo.contains("ocr") {
                draw_ocr_icon(r, icx, icy, badge_txt_col);
            } else if app_lo.contains("audio") || title_lo.contains("tai nghe") || title_lo.contains("headphone") || title_lo.contains("speaker") || title_lo.contains("audio") {
                draw_headphone_icon(r, icx, icy, badge_txt_col);
            } else if title_lo.contains("sạc") || title_lo.contains("pin") || title_lo.contains("charg") || title_lo.contains("battery") || title_lo.contains("电") {
                draw_boost_icon(r, icx, icy, badge_txt_col);
            } else if title_lo.contains("timer") || title_lo.contains("pomodoro") || title_lo.contains("hết giờ") || title_lo.contains("计时") {
                draw_timer_icon(r, icx, icy, badge_txt_col);
            } else if title_lo.contains("caffeine") {
                draw_caffeine_icon(r, icx, icy, badge_txt_col);
            } else if notif.badge_text == "Q" || notif.badge_text == "N" || notif.badge_text.is_empty() {
                draw_bell_icon(r, icx, icy, badge_txt_col);
            } else {
                r.draw_text(
                    notif.badge_text,
                    ix,
                    iy,
                    icon_sz,
                    icon_sz,
                    family,
                    if notif.badge_text.len() > 1 {
                        13.5 * fscale
                    } else {
                        17.0 * fscale
                    },
                    700,
                    badge_txt_col,
                    TextAlign::Center,
                    crisp,
                );
            }
        }

        let tx = ix + icon_sz + 12.0;
        let tw = (cw - (tx - cx) - 38.0).max(80.0);

        let now_lbl = match lang {
            Lang::Vi => "vừa xong",
            Lang::Zh => "刚刚",
            Lang::En => "now",
        };
        let header_txt = format!("{}  \u{00B7}  {}", notif.app_name.to_uppercase(), now_lbl);
        r.draw_text(
            &header_txt,
            tx,
            cy + 9.0,
            tw,
            14.0,
            family,
            10.0 * fscale,
            700,
            brand_col.with_alpha(0.95),
            TextAlign::Left,
            crisp,
        );

        let (line1, line2) = if notif.unread_count > 0 {
            let msg = match lang {
                Lang::Vi => format!("{} thông báo mới", notif.unread_count),
                Lang::Zh => format!("{} 条新通知", notif.unread_count),
                Lang::En => {
                    if notif.unread_count == 1 {
                        "1 new notification".to_string()
                    } else {
                        format!("{} new notifications", notif.unread_count)
                    }
                }
            };
            (msg, notif.title.clone())
        } else if notif.body.is_empty() {
            (notif.title.clone(), notif.app_name.clone())
        } else {
            (notif.title.clone(), notif.body.clone())
        };

        r.draw_text(
            &line1,
            tx,
            cy + 25.0,
            tw,
            19.0,
            family,
            13.0 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.98),
            TextAlign::Left,
            crisp,
        );
        r.draw_text(
            &line2,
            tx,
            cy + 45.0,
            tw,
            17.0,
            family,
            11.5 * fscale,
            base_w,
            Rgba::new(1.0, 1.0, 1.0, 0.74),
            TextAlign::Left,
            crisp,
        );

        // Dismiss button on right (Liquid Glass)
        let close_rect = RectF {
            x: cx + cw - 32.0,
            y: cy + (ch - 22.0) * 0.5,
            w: 22.0,
            h: 22.0,
        };
        let hov = close_rect.contains(self.mouse_x, self.mouse_y);
        r.draw_glass_circle_btn(
            close_rect.x + 11.0,
            close_rect.y + 11.0,
            11.0,
            hov,
            false,
            false,
            brand_col,
        );
        draw_close_icon(
            r,
            close_rect.x + 11.0,
            close_rect.y + 11.0,
            Rgba::new(1.0, 1.0, 1.0, 0.90),
        );
        self.widgets.push(HitItem {
            rect: close_rect,
            action: WidgetAction::DismissNotif,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_color_picker_loupe(
        &self,
        r: &mut NativeRenderer,
        box_r: RectF,
        accent: Rgba,
        family: &str,
        fscale: f32,
        crisp: bool,
        lang: Lang,
        tr: &i18n::Strings,
    ) {
        r.fill_rounded_rect(
            box_r.x,
            box_r.y,
            box_r.w,
            box_r.h,
            10.0,
            Rgba::u8(8, 12, 22, 0.54),
        );
        r.draw_rounded_rect(
            box_r.x,
            box_r.y,
            box_r.w,
            box_r.h,
            10.0,
            1.0,
            accent.with_alpha(0.55),
        );
        // 9x9 Magnified Pixel Loupe (54x54 DIP) — always drawn in raw true RGB!
        let lx = box_r.x + 7.0;
        let ly = box_r.y + 8.0;
        let cell = 6.0;
        if let Some(ref sample) = self.color_sample {
            let prev = r.set_light_adapt(0);
            for gy in 0..9 {
                for gx in 0..9 {
                    let px = sample.grid[gy * 9 + gx];
                    let pr = ((px >> 16) & 0xFF) as u8;
                    let pg = ((px >> 8) & 0xFF) as u8;
                    let pb = (px & 0xFF) as u8;
                    r.fill_rounded_rect(
                        lx + gx as f32 * cell,
                        ly + gy as f32 * cell,
                        cell,
                        cell,
                        0.0,
                        Rgba::u8(pr, pg, pb, 1.0),
                    );
                }
            }
            r.draw_rounded_rect(
                lx + 4.0 * cell,
                ly + 4.0 * cell,
                cell,
                cell,
                1.0,
                1.2,
                Rgba::new(1.0, 1.0, 1.0, 0.95),
            );
            let sw_x = lx + 62.0;
            r.fill_rounded_rect(
                sw_x,
                ly + 2.0,
                22.0,
                22.0,
                6.0,
                Rgba::u8(sample.r, sample.g, sample.b, 1.0),
            );
            r.draw_rounded_rect(
                sw_x,
                ly + 2.0,
                22.0,
                22.0,
                6.0,
                1.0,
                Rgba::u8(148, 163, 184, 0.55),
            );
            r.set_light_adapt(prev);

            r.draw_text(
                &sample.hex,
                sw_x + 28.0,
                ly,
                (box_r.w - 104.0).max(40.0),
                15.0,
                family,
                12.0 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 0.97),
                TextAlign::Left,
                crisp,
            );
            r.draw_text(
                &sample.rgb,
                sw_x + 28.0,
                ly + 14.0,
                (box_r.w - 104.0).max(40.0),
                13.0,
                family,
                9.6 * fscale,
                500,
                Rgba::new(1.0, 1.0, 1.0, 0.68),
                TextAlign::Left,
                crisp,
            );
        }

        let prog = self.color_pick_hold_progress.clamp(0.0, 1.0);
        if prog > 0.01 {
            let held_txt = i18n::color_pick_holding(lang, prog * 0.5);
            r.draw_text(
                &held_txt,
                lx + 62.0,
                ly + 30.0,
                (box_r.w - 72.0).max(40.0),
                15.0,
                family,
                9.4 * fscale,
                700,
                accent,
                TextAlign::Left,
                crisp,
            );
        } else {
            r.draw_text(
                tr.color_pick_hint,
                lx + 62.0,
                ly + 30.0,
                (box_r.w - 72.0).max(40.0),
                15.0,
                family,
                9.1 * fscale,
                600,
                accent.with_alpha(0.95),
                TextAlign::Left,
                crisp,
            );
        }
        // 0.5-Second Left-Click Hold Visual Progress Bar
        let bar_x = lx + 62.0;
        let bar_y = ly + 48.0;
        let bar_w = (box_r.w - 74.0).max(40.0);
        r.fill_rounded_rect(bar_x, bar_y, bar_w, 5.0, 2.5, Rgba::new(1.0, 1.0, 1.0, 0.14));
        if prog > 0.01 {
            let prev = r.set_light_adapt(0);
            r.fill_rounded_rect(bar_x, bar_y, (bar_w * prog).max(5.0), 5.0, 2.5, accent);
            r.set_light_adapt(prev);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_now_playing(
        &mut self,
        r: &mut NativeRenderer,
        mut cx: f32,
        cy: f32,
        mut cw: f32,
        ch: f32,
        accent: Rgba,
        family: &str,
        fscale: f32,
        base_w: u16,
        crisp: bool,
    ) {
        let style = self.ui_style();
        let lang = Lang::from_code(&self.config.language);
        let tr = i18n::tr(lang);
        let s = self.config.scale.clamp(0.85, 1.0);
        let scale_full = self.config.scale.clamp(0.85, 1.25);
        let mut hover_tip: Option<(&str, RectF)> = None;
        let mut hover_tip_owned: Option<(String, RectF)> = None;

        let active_is_hp = self
            .audio_devices
            .iter()
            .find(|d| d.is_default)
            .map(|d| d.is_headphone)
            .unwrap_or(false);
        let ram_high = self.stats.ram_percent >= 80;
        let boost_active = self.cleaner.snapshot.boosting || ram_high;

        // STYLE C (Aurora Velvet): Vertical Left Floating Icon Dock Rail (1-col or 2-col — ZERO hidden icons!)
        if style == UiStyle::AuroraVelvet {
            enum RailEntry<'t, 'a> {
                Tool(u8, bool, &'t str, WidgetAction),
                App(&'a QuickApp),
            }
            let mut entries: Vec<RailEntry<'_, '_>> = Vec::with_capacity(16);
            if self.config.show_btn_caffeine {
                entries.push(RailEntry::Tool(0, self.caffeine_active, tr.tip_caffeine, WidgetAction::ToggleCaffeine));
            }
            if self.config.show_btn_airclip {
                entries.push(RailEntry::Tool(1, self.airclip_running, tr.tip_airclip, WidgetAction::ToggleAirClip));
            }
            if self.config.show_btn_ocr {
                entries.push(RailEntry::Tool(
                    2,
                    self.ocr_stage > 0,
                    tr.tip_ocr,
                    if self.ocr_stage > 0 { WidgetAction::CancelScreenOcr } else { WidgetAction::StartScreenOcr },
                ));
            }
            if self.config.show_btn_qr_scan {
                entries.push(RailEntry::Tool(
                    7,
                    self.qr_scan_active,
                    tr.tip_qr_scan,
                    if self.qr_scan_active { WidgetAction::CancelScreenQrScan } else { WidgetAction::StartScreenQrScan },
                ));
            }
            if self.config.show_btn_color_picker {
                entries.push(RailEntry::Tool(
                    3,
                    self.color_picker_active,
                    tr.tip_color_picker,
                    if self.color_picker_active { WidgetAction::CancelColorPicker } else { WidgetAction::StartColorPicker },
                ));
            }
            if self.config.show_btn_calendar {
                entries.push(RailEntry::Tool(
                    8,
                    self.quick_launcher_open && self.drawer_tab == 4,
                    tr.dday_badge_title,
                    WidgetAction::OpenCalendarDrawer,
                ));
            }
            if self.config.show_btn_quick_cmd {
                entries.push(RailEntry::Tool(
                    9,
                    self.quick_cmd_open,
                    tr.tip_quick_cmd,
                    WidgetAction::ToggleQuickCommand,
                ));
            }
            if self.config.show_btn_drawer {
                entries.push(RailEntry::Tool(4, self.quick_launcher_open, tr.tip_drawer, WidgetAction::ToggleQuickLauncher));
            }
            if self.config.show_btn_boost {
                entries.push(RailEntry::Tool(5, boost_active, tr.tip_boost, WidgetAction::PcBoost));
            }
            if self.config.show_btn_audio {
                entries.push(RailEntry::Tool(6, self.audio_picker_open, tr.tip_audio, WidgetAction::ToggleAudioPicker));
            }
            for app in &self.config.quick_apps {
                if app.show_on_bar {
                    entries.push(RailEntry::App(app));
                }
            }

            let two_col = entries.len() > 6;
            let rail_x = cx + 8.0;
            let rail_y = cy + 10.0;
            let rail_w = if two_col { 58.0 } else { 34.0 };
            let rail_h = (ch - 20.0).max(120.0);
            r.fill_rounded_rect(rail_x, rail_y, rail_w, rail_h, 17.0, Rgba::u8(15, 11, 24, 0.62));
            r.draw_rounded_rect(rail_x, rail_y, rail_w, rail_h, 17.0, 1.0, Rgba::u8(244, 114, 182, 0.20));

            let gear_r = RectF {
                x: rail_x + (rail_w - 26.0) * 0.5,
                y: rail_y + rail_h - 29.0,
                w: 26.0,
                h: 26.0,
            };
            let ghov = gear_r.contains(self.mouse_x, self.mouse_y);
            if ghov {
                hover_tip = Some((tr.tip_studio, gear_r));
                r.fill_circle(gear_r.x + 13.0, gear_r.y + 13.0, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.12));
            }
            draw_gear_icon(r, gear_r.x + 13.0, gear_r.y + 13.0, Rgba::u8(233, 213, 255, 0.88));
            self.widgets.push(HitItem { rect: gear_r, action: WidgetAction::OpenStudio });

            let rows = if two_col { (entries.len() + 1) / 2 } else { entries.len() };
            let avail_rail = (gear_r.y - (rail_y + 5.0)).max(24.0);
            let step = if rows == 0 {
                24.0
            } else {
                (avail_rail / rows as f32).clamp(16.0, 26.0)
            };
            let mut pending_hits: Vec<HitItem> = Vec::with_capacity(entries.len());
            for (i, entry) in entries.into_iter().enumerate() {
                let (col_i, row_i) = if two_col { (i % 2, i / 2) } else { (0, i) };
                let bx = if two_col {
                    rail_x + 3.0 + col_i as f32 * 26.0
                } else {
                    rail_x + 4.0
                };
                let by = rail_y + 4.0 + row_i as f32 * step;
                let br = RectF { x: bx, y: by, w: 26.0, h: step.min(25.0) };
                let hov = br.contains(self.mouse_x, self.mouse_y);
                let bcx = br.x + 13.0;
                let bcy = br.y + br.h * 0.5;
                match entry {
                    RailEntry::Tool(kind, act, tip, action) => {
                        if hov {
                            hover_tip = Some((tip, br));
                        }
                        if act {
                            r.fill_circle(bcx, bcy, 10.8, accent.with_alpha(0.26));
                            r.draw_circle(bcx, bcy, 10.8, 1.1, accent.with_alpha(0.85));
                        } else if hov {
                            r.fill_circle(bcx, bcy, 10.5, Rgba::new(1.0, 1.0, 1.0, 0.12));
                        }
                        let ic_col = if act {
                            Rgba::u8(253, 164, 175, 1.0)
                        } else {
                            Rgba::u8(243, 232, 255, 0.86)
                        };
                        match kind {
                            0 => draw_caffeine_icon(r, bcx, bcy, ic_col),
                            1 => draw_airclip_icon(r, bcx, bcy, ic_col),
                            2 => draw_ocr_icon(r, bcx, bcy, ic_col),
                            3 => draw_eyedropper_icon(r, bcx, bcy, ic_col),
                            4 => {
                                draw_apps_icon(r, bcx, bcy, ic_col);
                                if !self.shelf.items.is_empty() {
                                    r.fill_circle(bcx + 7.5, bcy - 7.5, 2.5, accent);
                                }
                            }
                            5 => draw_boost_icon(r, bcx, bcy, ic_col),
                            7 => draw_qr_icon(r, bcx, bcy, ic_col),
                            8 => draw_calendar_icon(r, bcx, bcy, ic_col),
                            9 => draw_command_icon(r, bcx, bcy, ic_col),
                            _ => {
                                if active_is_hp {
                                    draw_headphone_icon(r, bcx, bcy, ic_col);
                                } else {
                                    draw_speaker_output_icon(r, bcx, bcy, ic_col);
                                }
                            }
                        }
                        pending_hits.push(HitItem { rect: br, action });
                    }
                    RailEntry::App(app) => {
                        if hov {
                            hover_tip_owned = Some((app.name.clone(), br));
                        }
                        let app_col = Rgba::from_hex(&app.color, 1.0);
                        let sq = 18.0f32;
                        let sx = (bcx - sq * 0.5).round();
                        let sy = (bcy - sq * 0.5).round();
                        if hov {
                            r.fill_rounded_rect(sx - 2.0, sy - 2.0, sq + 4.0, sq + 4.0, 6.5, app_col.with_alpha(0.26));
                        }
                        if let Some(Some(ref icon_art)) = self.app_icon_gpu.get(&app.target) {
                            r.draw_art_cover(icon_art, sx, sy, sq, sq, 5.0);
                        } else {
                            r.fill_rounded_rect(sx, sy, sq, sq, 5.0, app_col.with_alpha(0.24));
                            r.draw_rounded_rect(sx, sy, sq, sq, 5.0, 1.0, app_col.with_alpha(0.72));
                            draw_quick_item_icon(r, &app.icon, bcx, bcy, app_col);
                        }
                        pending_hits.push(HitItem {
                            rect: br,
                            action: WidgetAction::LaunchQuickApp(app.target.clone()),
                        });
                    }
                }
            }
            self.widgets.extend(pending_hits);

            let rail_advance = if two_col { 68.0 } else { 44.0 };
            cx += rail_advance;
            cw -= rail_advance;
        }

        let pad_x = 12.0 * s;
        let pad_y = 11.0 * s;
        let source_txt = if self.media.has_session {
            if self.media.app_name.is_empty() {
                tr.source_media.to_string()
            } else {
                self.media.app_name.to_uppercase()
            }
        } else {
            tr.source_fallback.to_string()
        };
        let title_str = if self.media.has_session {
            if self.media.title.is_empty() {
                tr.now_playing.to_string()
            } else {
                self.media.title.clone()
            }
        } else {
            tr.ready_title.to_string()
        };
        let artist_str = if self.media.has_session {
            if !self.media.artist.is_empty() {
                self.media.artist.clone()
            } else if !self.media.album.is_empty() {
                self.media.album.clone()
            } else {
                tr.playing_windows.to_string()
            }
        } else {
            tr.ready_sub.to_string()
        };

        let eff_dur = if self.media.duration_secs > 0.0 {
            self.media.duration_secs
        } else if self.has_expanded_lyrics() {
            self.lyrics.duration_secs.unwrap_or(0.0)
        } else {
            0.0
        };
        let pos_txt = format_duration(self.display_pos_secs);
        let dur_txt = format_duration(eff_dur);
        let pct = if eff_dur > 0.0 {
            (self.display_pos_secs / eff_dur).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let vol_pct = if self.volume.muted {
            0.0
        } else {
            self.volume.level as f32 / 100.0
        };
        let show_lyr = self.has_expanded_lyrics();

        match style {
            UiStyle::VisionPearl => {
                let deck_y = cy + pad_y;
                let deck_h = 148.0 * s;
                let left_w = ((cw - pad_x * 2.0 - 10.0) * 0.53).round();
                let right_x = cx + pad_x + left_w + 10.0;
                let right_w = (cw - pad_x * 2.0 - left_w - 10.0).max(120.0);

                let mc = RectF { x: cx + pad_x, y: deck_y, w: left_w, h: deck_h };
                let prev = r.set_light_adapt(0);
                r.fill_rounded_rect(mc.x, mc.y, mc.w, mc.h, 16.0, Rgba::new(1.0, 1.0, 1.0, 0.90));
                r.draw_rounded_rect(mc.x, mc.y, mc.w, mc.h, 16.0, 1.0, Rgba::u8(203, 213, 225, 0.70));

                let art_sz = (46.0 * s).round();
                let art_x = mc.x + 10.0;
                let art_y = mc.y + 10.0;
                if let Some(ref art) = self.art {
                    r.draw_art_cover(art, art_x, art_y, art_sz, art_sz, 11.0);
                } else {
                    r.fill_rounded_rect(art_x, art_y, art_sz, art_sz, 11.0, Rgba::u8(238, 242, 255, 1.0));
                    draw_music_icon(r, art_x + art_sz * 0.5, art_y + art_sz * 0.5, 11.0, accent);
                }
                if self.media.has_session {
                    self.widgets.push(HitItem { rect: RectF { x: art_x, y: art_y, w: art_sz, h: art_sz }, action: WidgetAction::ActivateMediaSource });
                }

                let mx = art_x + art_sz + 9.0;
                let mw = (mc.x + mc.w - mx - 10.0).max(60.0);
                let bw = (r.measure_text_width(&source_txt, family, 8.8 * fscale, 700) + 14.0).clamp(42.0, 110.0);
                r.fill_rounded_rect(mx, art_y, bw, 16.0, 8.0, Rgba::u8(238, 242, 255, 1.0));
                r.draw_text(&source_txt, mx, art_y, bw, 16.0, family, 8.8 * fscale, 700, accent, TextAlign::Center, false);
                if self.media.has_session {
                    self.widgets.push(HitItem { rect: RectF { x: mx, y: art_y, w: bw, h: 16.0 }, action: WidgetAction::ActivateMediaSource });
                }
                if self.media.session_count > 1 {
                    let sw_txt = format!("{}/{}", self.media.session_index + 1, self.media.session_count);
                    let sw_r = RectF { x: mx + bw + 4.0, y: art_y, w: 28.0, h: 16.0 };
                    r.fill_rounded_rect(sw_r.x, sw_r.y, sw_r.w, sw_r.h, 8.0, Rgba::u8(226, 232, 240, 0.9));
                    r.draw_text(&sw_txt, sw_r.x, sw_r.y, sw_r.w, sw_r.h, family, 8.5 * fscale, 700, Rgba::u8(51, 65, 85, 0.9), TextAlign::Center, false);
                    self.widgets.push(HitItem { rect: sw_r, action: WidgetAction::MediaSwitch });
                }

                let t_sz = 12.2 * fscale;
                let t_w = r.measure_text_width(&title_str, family, t_sz, 700).ceil();
                let t_over = (t_w - mw + 6.0).max(0.0);
                r.push_rect_clip(mx, art_y + 17.0, mw, 18.0);
                let t_off = if t_over > 0.5 { ping_pong_offset(self.title_marquee_secs, t_over, 24.0 * s) } else { 0.0 };
                r.draw_text(&title_str, mx - t_off, art_y + 17.0, t_w.max(mw) + 16.0, 18.0, family, t_sz, 700, Rgba::u8(15, 23, 42, 0.98), TextAlign::Left, false);
                r.pop_rect_clip();

                let a_sz = 10.2 * fscale;
                let a_w = r.measure_text_width(&artist_str, family, a_sz, base_w).ceil();
                let a_over = (a_w - mw + 6.0).max(0.0);
                r.push_rect_clip(mx, art_y + 34.0, mw, 15.0);
                let a_off = if a_over > 0.5 { ping_pong_offset(self.title_marquee_secs, a_over, 22.0 * s) } else { 0.0 };
                r.draw_text(&artist_str, mx - a_off, art_y + 34.0, a_w.max(mw) + 16.0, 15.0, family, a_sz, base_w, Rgba::u8(100, 116, 139, 0.92), TextAlign::Left, false);
                r.pop_rect_clip();
                self.title_has_overflow = t_over > 0.5 || a_over > 0.5;

                let cy_ctrl = mc.y + 84.0 * s;
                let mid_mc = mc.x + mc.w * 0.5;
                let prev_r = RectF { x: mid_mc - 56.0, y: cy_ctrl - 14.0, w: 28.0, h: 28.0 };
                let play_r = RectF { x: mid_mc - 17.0, y: cy_ctrl - 17.0, w: 34.0, h: 34.0 };
                let next_r = RectF { x: mid_mc + 28.0, y: cy_ctrl - 14.0, w: 28.0, h: 28.0 };
                if prev_r.contains(self.mouse_x, self.mouse_y) {
                    r.fill_circle(prev_r.x + 14.0, cy_ctrl, 13.0, Rgba::u8(226, 232, 240, 0.8));
                }
                draw_skip_icon(r, prev_r.x + 14.0, cy_ctrl, false, Rgba::u8(30, 41, 59, 0.90));
                self.widgets.push(HitItem { rect: prev_r, action: WidgetAction::MediaPrev });

                let phov = play_r.contains(self.mouse_x, self.mouse_y);
                r.fill_circle(mid_mc, cy_ctrl, if phov { 17.5 } else { 16.5 }, accent);
                draw_play_pause_icon(r, mid_mc, cy_ctrl, self.media.is_playing, Rgba::new(1.0, 1.0, 1.0, 0.99));
                self.widgets.push(HitItem { rect: play_r, action: WidgetAction::MediaToggle });

                if next_r.contains(self.mouse_x, self.mouse_y) {
                    r.fill_circle(next_r.x + 14.0, cy_ctrl, 13.0, Rgba::u8(226, 232, 240, 0.8));
                }
                draw_skip_icon(r, next_r.x + 14.0, cy_ctrl, true, Rgba::u8(30, 41, 59, 0.90));
                self.widgets.push(HitItem { rect: next_r, action: WidgetAction::MediaNext });

                let pill_s = RectF { x: mc.x + 10.0, y: mc.y + mc.h - 31.0, w: mc.w - 20.0, h: 21.0 };
                r.fill_rounded_rect(pill_s.x, pill_s.y, pill_s.w, pill_s.h, 10.5, Rgba::u8(226, 232, 240, 0.95));
                if pct > 0.01 {
                    let fw = (pill_s.w * pct).max(21.0).min(pill_s.w);
                    r.fill_rounded_rect(pill_s.x, pill_s.y, fw, pill_s.h, 10.5, accent.with_alpha(0.88));
                }
                // High-contrast frosted micro-capsules around timestamps so text is 100% readable at every slider position
                r.fill_rounded_rect(pill_s.x + 4.0, pill_s.y + 3.0, 38.0, 15.0, 7.5, Rgba::new(1.0, 1.0, 1.0, 0.88));
                r.draw_text(&pos_txt, pill_s.x + 4.0, pill_s.y + 3.0, 38.0, 15.0, family, 8.8 * fscale, 700, Rgba::u8(15, 23, 42, 0.96), TextAlign::Center, false);
                r.fill_rounded_rect(pill_s.x + pill_s.w - 42.0, pill_s.y + 3.0, 38.0, 15.0, 7.5, Rgba::new(1.0, 1.0, 1.0, 0.88));
                r.draw_text(&dur_txt, pill_s.x + pill_s.w - 42.0, pill_s.y + 3.0, 38.0, 15.0, family, 8.8 * fscale, 700, Rgba::u8(15, 23, 42, 0.92), TextAlign::Center, false);
                if self.media.has_session && eff_dur > 0.0 {
                    self.widgets.push(HitItem { rect: pill_s, action: WidgetAction::DragSlider { id: SliderId::Seek, min: 0.0, max: self.media.duration_secs as f32 } });
                }

                // Dynamic Bento Grid: fits ALL enabled quick tools & pinned apps (auto-scales 3..4 cols, zero cut-off!)
                let mut tiles: Vec<(u8, String, bool, String, Option<String>, WidgetAction)> = Vec::with_capacity(14);
                if self.config.show_btn_caffeine {
                    tiles.push((0, "Caffeine".into(), self.caffeine_active, tr.tip_caffeine.into(), None, WidgetAction::ToggleCaffeine));
                }
                if self.config.show_btn_airclip {
                    tiles.push((1, "AirClip".into(), self.airclip_running, tr.tip_airclip.into(), None, WidgetAction::ToggleAirClip));
                }
                if self.config.show_btn_ocr {
                    tiles.push((2, "OCR".into(), self.ocr_stage > 0, tr.tip_ocr.into(), None, if self.ocr_stage > 0 { WidgetAction::CancelScreenOcr } else { WidgetAction::StartScreenOcr }));
                }
                if self.config.show_btn_qr_scan {
                    tiles.push((8, "QR".into(), self.qr_scan_active, tr.tip_qr_scan.into(), None, if self.qr_scan_active { WidgetAction::CancelScreenQrScan } else { WidgetAction::StartScreenQrScan }));
                }
                if self.config.show_btn_color_picker {
                    tiles.push((3, "Picker".into(), self.color_picker_active, tr.tip_color_picker.into(), None, if self.color_picker_active { WidgetAction::CancelColorPicker } else { WidgetAction::StartColorPicker }));
                }
                if self.config.show_btn_calendar {
                    tiles.push((9, tr.tab_calendar.into(), self.quick_launcher_open && self.drawer_tab == 4, tr.dday_badge_title.into(), None, WidgetAction::OpenCalendarDrawer));
                }
                if self.config.show_btn_quick_cmd {
                    tiles.push((10, "Cmd".into(), self.quick_cmd_open, tr.tip_quick_cmd.into(), None, WidgetAction::ToggleQuickCommand));
                }
                if self.config.show_btn_drawer {
                    tiles.push((4, "Drawer".into(), self.quick_launcher_open, tr.tip_drawer.into(), None, WidgetAction::ToggleQuickLauncher));
                }
                if self.config.show_btn_boost {
                    tiles.push((5, "Boost".into(), boost_active, tr.tip_boost.into(), None, WidgetAction::PcBoost));
                }
                for app in &self.config.quick_apps {
                    if app.show_on_bar {
                        tiles.push((11, app.name.clone(), false, app.name.clone(), Some(app.target.clone()), WidgetAction::LaunchQuickApp(app.target.clone())));
                    }
                }
                tiles.push((7, "Studio".into(), false, tr.tip_studio.into(), None, WidgetAction::OpenStudio));

                let n_tiles = tiles.len().max(1);
                let cols = if n_tiles <= 6 { 3 } else { 4 };
                let rows_t = (n_tiles + cols - 1) / cols;
                let tg = if cols == 4 { 4.5f32 } else { 6.0f32 };
                let tw_tile = ((right_w - tg * (cols as f32 - 1.0)) / cols as f32).max(34.0);
                let avail_th = (deck_h - 33.0).max(56.0);
                let gap_y = if rows_t >= 3 { 4.0f32 } else { 6.0f32 };
                let th_tile = ((avail_th - gap_y * (rows_t.saturating_sub(1) as f32)) / rows_t as f32).clamp(22.0, 52.0 * s);
                let compact_tile = th_tile < 36.0;
                for (idx, (kind, lbl, act, tip, app_target, action)) in tiles.into_iter().enumerate() {
                    let c = idx % cols;
                    let rw = idx / cols;
                    let tr_b = RectF {
                        x: right_x + c as f32 * (tw_tile + tg),
                        y: deck_y + rw as f32 * (th_tile + gap_y),
                        w: tw_tile,
                        h: th_tile,
                    };
                    let hov = tr_b.contains(self.mouse_x, self.mouse_y);
                    if hov {
                        hover_tip_owned = Some((tip, tr_b));
                    }
                    r.fill_rounded_rect(tr_b.x, tr_b.y, tr_b.w, tr_b.h, if compact_tile { 9.0 } else { 12.0 }, if act { accent } else if hov { Rgba::new(1.0, 1.0, 1.0, 0.98) } else { Rgba::new(1.0, 1.0, 1.0, 0.88) });
                    if !act {
                        r.draw_rounded_rect(tr_b.x, tr_b.y, tr_b.w, tr_b.h, if compact_tile { 9.0 } else { 12.0 }, 1.0, Rgba::u8(203, 213, 225, 0.70));
                    }
                    let fg = if act { Rgba::new(1.0, 1.0, 1.0, 0.99) } else { Rgba::u8(15, 23, 42, 0.92) };
                    let icx = tr_b.x + tr_b.w * 0.5;
                    let icy = if compact_tile { tr_b.y + tr_b.h * 0.5 } else { tr_b.y + 17.0 * s };
                    if let Some(ref tgt) = app_target {
                        if let Some(Some(ref icon_art)) = self.app_icon_gpu.get(tgt) {
                            let isz = if compact_tile { 16.0 } else { 18.0 };
                            r.draw_art_cover(icon_art, (icx - isz * 0.5).round(), (icy - isz * 0.5).round(), isz, isz, 4.5);
                        } else {
                            draw_apps_icon(r, icx, icy, accent);
                        }
                    } else {
                        match kind {
                            0 => draw_caffeine_icon(r, icx, icy, fg),
                            1 => draw_airclip_icon(r, icx, icy, fg),
                            2 => draw_ocr_icon(r, icx, icy, fg),
                            3 => draw_eyedropper_icon(r, icx, icy, fg),
                            4 => draw_apps_icon(r, icx, icy, fg),
                            5 => draw_boost_icon(r, icx, icy, fg),
                            8 => draw_qr_icon(r, icx, icy, fg),
                            9 => draw_calendar_icon(r, icx, icy, fg),
                            10 => draw_command_icon(r, icx, icy, fg),
                            _ => draw_gear_icon(r, icx, icy, fg),
                        }
                    }
                    if !compact_tile {
                        r.draw_text(&lbl, tr_b.x + 2.0, tr_b.y + tr_b.h - 19.0, tr_b.w - 4.0, 15.0, family, 8.4 * fscale, 600, fg, TextAlign::Center, false);
                    }
                    self.widgets.push(HitItem { rect: tr_b, action });
                }

                let aud_w = if self.config.show_btn_audio { 25.0 } else { 0.0 };
                let bri_btn_w = 25.0;
                let extra_btns = bri_btn_w + 5.0 + if aud_w > 0.0 { aud_w + 5.0 } else { 0.0 };
                let vol_cap = RectF {
                    x: right_x,
                    y: deck_y + deck_h - 27.0,
                    w: (right_w - extra_btns).max(74.0),
                    h: 25.0,
                };
                let bar_pct = if self.brightness_mode {
                    (self.brightness_level as f32 / 100.0).clamp(0.05, 1.0)
                } else {
                    vol_pct
                };
                let sun_amber = Rgba::u8(245, 158, 11, 1.0);
                r.fill_rounded_rect(vol_cap.x, vol_cap.y, vol_cap.w, vol_cap.h, 12.5, Rgba::u8(226, 232, 240, 0.95));
                if bar_pct > 0.01 {
                    let vfw = (vol_cap.w * bar_pct).max(25.0).min(vol_cap.w);
                    r.fill_rounded_rect(
                        vol_cap.x,
                        vol_cap.y,
                        vfw,
                        vol_cap.h,
                        12.5,
                        if self.brightness_mode {
                            Rgba::u8(254, 243, 199, 0.98)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.98)
                        },
                    );
                }
                r.draw_rounded_rect(
                    vol_cap.x,
                    vol_cap.y,
                    vol_cap.w,
                    vol_cap.h,
                    12.5,
                    1.0,
                    if self.brightness_mode {
                        sun_amber.with_alpha(0.65)
                    } else {
                        Rgba::u8(203, 213, 225, 0.80)
                    },
                );
                if self.brightness_mode {
                    draw_sun_brightness_icon(r, vol_cap.x + 14.0, vol_cap.y + 12.5, sun_amber);
                    self.widgets.push(HitItem {
                        rect: RectF { x: vol_cap.x, y: vol_cap.y, w: 28.0, h: vol_cap.h },
                        action: WidgetAction::ToggleBrightnessMode,
                    });
                    self.widgets.push(HitItem {
                        rect: RectF { x: vol_cap.x + 28.0, y: vol_cap.y, w: (vol_cap.w - 28.0).max(20.0), h: vol_cap.h },
                        action: WidgetAction::DragSlider { id: SliderId::Brightness, min: 5.0, max: 100.0 },
                    });
                } else {
                    draw_volume_icon(r, vol_cap.x + 14.0, vol_cap.y + 12.5, self.volume.muted || self.volume.level == 0, Rgba::u8(15, 23, 42, 0.90));
                    self.widgets.push(HitItem { rect: RectF { x: vol_cap.x, y: vol_cap.y, w: 28.0, h: vol_cap.h }, action: WidgetAction::ToggleMute });
                    self.widgets.push(HitItem { rect: RectF { x: vol_cap.x + 28.0, y: vol_cap.y, w: (vol_cap.w - 28.0).max(20.0), h: vol_cap.h }, action: WidgetAction::DragSlider { id: SliderId::Volume, min: 0.0, max: 100.0 } });
                }

                let br_btn = RectF { x: vol_cap.x + vol_cap.w + 5.0, y: vol_cap.y, w: 25.0, h: 25.0 };
                if br_btn.contains(self.mouse_x, self.mouse_y) {
                    hover_tip = Some((tr.tip_brightness, br_btn));
                }
                r.fill_rounded_rect(
                    br_btn.x,
                    br_btn.y,
                    25.0,
                    25.0,
                    12.5,
                    if self.brightness_mode { sun_amber } else { Rgba::new(1.0, 1.0, 1.0, 0.90) },
                );
                draw_sun_brightness_icon(
                    r,
                    br_btn.x + 12.5,
                    br_btn.y + 12.5,
                    if self.brightness_mode { Rgba::new(1.0, 1.0, 1.0, 1.0) } else { Rgba::u8(15, 23, 42, 0.88) },
                );
                self.widgets.push(HitItem { rect: br_btn, action: WidgetAction::ToggleBrightnessMode });

                if self.config.show_btn_audio {
                    let ar = RectF { x: br_btn.x + 30.0, y: vol_cap.y, w: 25.0, h: 25.0 };
                    if ar.contains(self.mouse_x, self.mouse_y) {
                        hover_tip = Some((tr.tip_audio, ar));
                    }
                    r.fill_rounded_rect(ar.x, ar.y, 25.0, 25.0, 12.5, if self.audio_picker_open { accent } else { Rgba::new(1.0, 1.0, 1.0, 0.90) });
                    let aic = if self.audio_picker_open { Rgba::new(1.0, 1.0, 1.0, 1.0) } else { Rgba::u8(15, 23, 42, 0.90) };
                    if active_is_hp { draw_headphone_icon(r, ar.x + 12.5, ar.y + 12.5, aic); } else { draw_speaker_output_icon(r, ar.x + 12.5, ar.y + 12.5, aic); }
                    self.widgets.push(HitItem { rect: ar, action: WidgetAction::ToggleAudioPicker });
                }
                r.set_light_adapt(prev);
            }

            UiStyle::IndustrialTe => {
                let prev = r.set_light_adapt(0);
                let deck_y = cy + pad_y;
                let deck_h = 148.0 * s;
                let oled_w = ((cw - pad_x * 2.0 - 10.0) * 0.54).round();
                let key_x = cx + pad_x + oled_w + 10.0;
                let key_w = (cw - pad_x * 2.0 - oled_w - 10.0).max(120.0);

                let oled = RectF { x: cx + pad_x, y: deck_y, w: oled_w, h: deck_h };
                r.fill_rounded_rect(oled.x, oled.y, oled.w, oled.h, 5.0, Rgba::u8(21, 22, 25, 0.98));
                r.draw_rounded_rect(oled.x, oled.y, oled.w, oled.h, 5.0, 1.0, Rgba::u8(21, 22, 25, 1.0));

                let art_sz = (44.0 * s).round();
                let art_x = oled.x + 10.0;
                let art_y = oled.y + 10.0;
                if let Some(ref art) = self.art {
                    r.draw_art_cover(art, art_x, art_y, art_sz, art_sz, 3.0);
                } else {
                    r.fill_rounded_rect(art_x, art_y, art_sz, art_sz, 3.0, Rgba::u8(36, 38, 44, 1.0));
                    draw_music_icon(r, art_x + art_sz * 0.5, art_y + art_sz * 0.5, 11.0, accent);
                }
                r.draw_rounded_rect(art_x, art_y, art_sz, art_sz, 3.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.22));
                if self.media.has_session {
                    self.widgets.push(HitItem { rect: RectF { x: art_x, y: art_y, w: art_sz, h: art_sz }, action: WidgetAction::ActivateMediaSource });
                }

                let mx = art_x + art_sz + 10.0;
                let mw = (oled.x + oled.w - mx - 10.0).max(60.0);
                let bw = (r.measure_text_width(&source_txt, "Consolas", 8.8 * fscale, 700) + 20.0).clamp(48.0, 112.0);
                r.fill_rounded_rect(mx, art_y, bw, 15.0, 2.5, Rgba::u8(38, 40, 46, 1.0));
                r.fill_circle(mx + 6.5, art_y + 7.5, 2.3, accent);
                r.draw_text(&source_txt, mx + 12.0, art_y, bw - 14.0, 15.0, "Consolas", 8.6 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.92), TextAlign::Left, false);
                if self.media.has_session {
                    self.widgets.push(HitItem { rect: RectF { x: mx, y: art_y, w: bw, h: 15.0 }, action: WidgetAction::ActivateMediaSource });
                }
                let ch_lbl = if self.media.session_count > 1 {
                    format!("CH-0{}/{}", self.media.session_index + 1, self.media.session_count)
                } else {
                    "CH-01".to_string()
                };
                let ch_r = RectF { x: oled.x + oled.w - 48.0, y: art_y, w: 38.0, h: 15.0 };
                r.draw_text(&ch_lbl, ch_r.x, ch_r.y, ch_r.w, ch_r.h, "Consolas", 8.5 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.45), TextAlign::Right, false);
                if self.media.session_count > 1 {
                    self.widgets.push(HitItem { rect: ch_r, action: WidgetAction::MediaSwitch });
                }

                let t_sz = 12.4 * fscale;
                let t_w = r.measure_text_width(&title_str, family, t_sz, 700).ceil();
                let t_over = (t_w - mw + 6.0).max(0.0);
                r.push_rect_clip(mx, art_y + 18.0, mw, 18.0);
                let t_off = if t_over > 0.5 { ping_pong_offset(self.title_marquee_secs, t_over, 24.0 * s) } else { 0.0 };
                r.draw_text(&title_str, mx - t_off, art_y + 18.0, t_w.max(mw) + 16.0, 18.0, family, t_sz, 700, Rgba::new(1.0, 1.0, 1.0, 0.98), TextAlign::Left, false);
                r.pop_rect_clip();

                let a_sz = 10.2 * fscale;
                let a_w = r.measure_text_width(&artist_str, family, a_sz, base_w).ceil();
                let a_over = (a_w - mw + 6.0).max(0.0);
                r.push_rect_clip(mx, art_y + 36.0, mw, 15.0);
                let a_off = if a_over > 0.5 { ping_pong_offset(self.title_marquee_secs, a_over, 22.0 * s) } else { 0.0 };
                r.draw_text(&artist_str, mx - a_off, art_y + 36.0, a_w.max(mw) + 16.0, 15.0, family, a_sz, base_w, Rgba::new(1.0, 1.0, 1.0, 0.62), TextAlign::Left, false);
                r.pop_rect_clip();
                self.title_has_overflow = t_over > 0.5 || a_over > 0.5;

                let seg_area = RectF { x: oled.x + 10.0, y: oled.y + oled.h - 38.0, w: oled.w - 20.0, h: 12.0 };
                let n_seg = 24usize;
                let s_gap = 2.0f32;
                let s_w = ((seg_area.w - s_gap * (n_seg as f32 - 1.0)) / n_seg as f32).max(2.0);
                let lit_n = (pct * n_seg as f32).round() as usize;
                for i in 0..n_seg {
                    let sx = seg_area.x + i as f32 * (s_w + s_gap);
                    r.fill_rounded_rect(sx, seg_area.y + 2.0, s_w, 7.5, 1.0, if i < lit_n { accent } else { Rgba::u8(52, 34, 28, 0.85) });
                }
                if self.media.has_session && eff_dur > 0.0 {
                    self.widgets.push(HitItem { rect: seg_area, action: WidgetAction::DragSlider { id: SliderId::Seek, min: 0.0, max: self.media.duration_secs as f32 } });
                }
                r.draw_text("OLED // 48KHZ", oled.x + 10.0, oled.y + oled.h - 21.0, 96.0, 14.0, "Consolas", 8.6 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.50), TextAlign::Left, false);
                let tc_str = format!("{pos_txt} / {dur_txt}");
                r.draw_text(&tc_str, oled.x + oled.w - 110.0, oled.y + oled.h - 21.0, 100.0, 14.0, "Consolas", 9.0 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.88), TextAlign::Right, false);

                let kw3 = ((key_w - 8.0) / 3.0).max(36.0);
                let kh_tr = 31.0 * s;
                for (i, act_tr) in [WidgetAction::MediaPrev, WidgetAction::MediaToggle, WidgetAction::MediaNext].into_iter().enumerate() {
                    let kr = RectF { x: key_x + i as f32 * (kw3 + 4.0), y: deck_y, w: kw3, h: kh_tr };
                    let hov = kr.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(kr.x, kr.y, kr.w, kr.h, 3.5, if hov { Rgba::new(1.0, 1.0, 1.0, 1.0) } else { Rgba::u8(252, 250, 245, 0.98) });
                    r.draw_rounded_rect(kr.x, kr.y, kr.w, kr.h, 3.5, 1.0, Rgba::u8(21, 22, 25, 0.25));
                    let kcx = kr.x + kr.w * 0.5;
                    let kcy = kr.y + kr.h * 0.5;
                    match i {
                        0 => draw_skip_icon(r, kcx, kcy, false, Rgba::u8(21, 22, 25, 0.94)),
                        1 => {
                            draw_play_pause_icon(r, kcx, kcy, self.media.is_playing, Rgba::u8(21, 22, 25, 0.96));
                            r.fill_circle(kr.x + kr.w - 5.5, kr.y + 5.5, 2.0, if self.media.is_playing { accent } else { Rgba::u8(180, 176, 168, 1.0) });
                        }
                        _ => draw_skip_icon(r, kcx, kcy, true, Rgba::u8(21, 22, 25, 0.94)),
                    }
                    self.widgets.push(HitItem { rect: kr, action: act_tr });
                }

                let mut te_keys: Vec<(String, bool, String, WidgetAction)> = Vec::with_capacity(14);
                if self.config.show_btn_caffeine {
                    te_keys.push(("CAFFEINE".into(), self.caffeine_active, tr.tip_caffeine.into(), WidgetAction::ToggleCaffeine));
                }
                if self.config.show_btn_airclip {
                    te_keys.push(("AIRCLIP".into(), self.airclip_running, tr.tip_airclip.into(), WidgetAction::ToggleAirClip));
                }
                if self.config.show_btn_ocr {
                    te_keys.push(("OCR".into(), self.ocr_stage > 0, tr.tip_ocr.into(), if self.ocr_stage > 0 { WidgetAction::CancelScreenOcr } else { WidgetAction::StartScreenOcr }));
                }
                if self.config.show_btn_qr_scan {
                    te_keys.push(("QR".into(), self.qr_scan_active, tr.tip_qr_scan.into(), if self.qr_scan_active { WidgetAction::CancelScreenQrScan } else { WidgetAction::StartScreenQrScan }));
                }
                if self.config.show_btn_color_picker {
                    te_keys.push(("PICKER".into(), self.color_picker_active, tr.tip_color_picker.into(), if self.color_picker_active { WidgetAction::CancelColorPicker } else { WidgetAction::StartColorPicker }));
                }
                if self.config.show_btn_calendar {
                    te_keys.push(("CAL".into(), self.quick_launcher_open && self.drawer_tab == 4, tr.dday_badge_title.into(), WidgetAction::OpenCalendarDrawer));
                }
                if self.config.show_btn_quick_cmd {
                    te_keys.push(("CMD".into(), self.quick_cmd_open, tr.tip_quick_cmd.into(), WidgetAction::ToggleQuickCommand));
                }
                if self.config.show_btn_drawer {
                    te_keys.push(("DRAWER".into(), self.quick_launcher_open, tr.tip_drawer.into(), WidgetAction::ToggleQuickLauncher));
                }
                if self.config.show_btn_boost {
                    te_keys.push(("BOOST".into(), boost_active, tr.tip_boost.into(), WidgetAction::PcBoost));
                }
                if self.config.show_btn_audio {
                    te_keys.push(("AUDIO".into(), self.audio_picker_open, tr.tip_audio.into(), WidgetAction::ToggleAudioPicker));
                }
                for app in &self.config.quick_apps {
                    if app.show_on_bar {
                        let up: String = app.name.to_uppercase().chars().take(7).collect();
                        te_keys.push((up, false, app.name.clone(), WidgetAction::LaunchQuickApp(app.target.clone())));
                    }
                }
                te_keys.push(("STUDIO".into(), false, tr.tip_studio.into(), WidgetAction::OpenStudio));

                let n_te = te_keys.len().max(1);
                let te_cols = if n_te <= 6 { 3 } else { 4 };
                let te_rows = (n_te + te_cols - 1) / te_cols;
                let te_gx = if te_cols == 4 { 3.0f32 } else { 4.0f32 };
                let kw_c = ((key_w - te_gx * (te_cols as f32 - 1.0)) / te_cols as f32).max(28.0);
                let sw_top = deck_y + kh_tr + 5.0;
                let avail_kh = (deck_y + deck_h - 28.0 - sw_top).max(36.0);
                let te_gy = if te_rows >= 3 { 3.0f32 } else { 5.0f32 };
                let kh_sw = ((avail_kh - te_gy * (te_rows.saturating_sub(1) as f32)) / te_rows as f32).clamp(15.0, 25.0 * s);
                for (idx, (klbl, kact, ktip, kaction)) in te_keys.into_iter().enumerate() {
                    let c = idx % te_cols;
                    let rw = idx / te_cols;
                    let kr = RectF { x: key_x + c as f32 * (kw_c + te_gx), y: sw_top + rw as f32 * (kh_sw + te_gy), w: kw_c, h: kh_sw };
                    let hov = kr.contains(self.mouse_x, self.mouse_y);
                    if hov { hover_tip_owned = Some((ktip, kr)); }
                    r.fill_rounded_rect(kr.x, kr.y, kr.w, kr.h, 3.0, if hov { Rgba::new(1.0, 1.0, 1.0, 1.0) } else { Rgba::u8(250, 248, 242, 0.96) });
                    r.draw_rounded_rect(kr.x, kr.y, kr.w, kr.h, 3.0, 1.0, if kact { accent.with_alpha(0.75) } else { Rgba::u8(21, 22, 25, 0.22) });
                    let k_avail = (kr.w - 11.0).max(16.0);
                    let mut k_sz = (if te_cols == 4 { 7.4 } else { 8.2 }) * fscale;
                    let kw_txt = r.measure_text_width(&klbl, "Consolas", k_sz, 700);
                    if kw_txt > k_avail {
                        k_sz = (k_sz * (k_avail / kw_txt)).max(6.2);
                    }
                    r.draw_text(&klbl, kr.x + 3.5, kr.y, k_avail + 2.0, kr.h, "Consolas", k_sz, 700, Rgba::u8(21, 22, 25, 0.92), TextAlign::Left, false);
                    r.fill_circle(kr.x + kr.w - 4.5, kr.y + kr.h * 0.5, 2.0, if kact { accent } else { Rgba::u8(196, 192, 182, 1.0) });
                    self.widgets.push(HitItem { rect: kr, action: kaction });
                }

                let vf_r = RectF { x: key_x, y: deck_y + deck_h - 24.0, w: key_w, h: 24.0 };
                r.fill_rounded_rect(vf_r.x, vf_r.y, vf_r.w, vf_r.h, 3.0, Rgba::u8(250, 248, 242, 0.96));
                r.draw_rounded_rect(vf_r.x, vf_r.y, vf_r.w, vf_r.h, 3.0, 1.0, Rgba::u8(21, 22, 25, 0.22));
                let vol_lbl = if self.brightness_mode {
                    format!("BRI {}%", self.brightness_level)
                } else if self.volume.muted {
                    "MUTE".to_string()
                } else {
                    format!("VOL {}%", self.volume.level)
                };
                r.draw_text(
                    &vol_lbl,
                    vf_r.x + 5.0,
                    vf_r.y,
                    50.0,
                    vf_r.h,
                    "Consolas",
                    8.3 * fscale,
                    700,
                    if self.brightness_mode || self.volume.muted { accent } else { Rgba::u8(21, 22, 25, 0.92) },
                    TextAlign::Left,
                    false,
                );
                self.widgets.push(HitItem {
                    rect: RectF { x: vf_r.x, y: vf_r.y, w: 53.0, h: vf_r.h },
                    action: if self.brightness_mode { WidgetAction::ToggleBrightnessMode } else { WidgetAction::ToggleMute },
                });

                let sw_br = RectF { x: vf_r.x + vf_r.w - 23.0, y: vf_r.y + 2.0, w: 21.0, h: 20.0 };
                if sw_br.contains(self.mouse_x, self.mouse_y) {
                    hover_tip = Some((tr.tip_brightness, sw_br));
                }
                r.fill_rounded_rect(
                    sw_br.x,
                    sw_br.y,
                    sw_br.w,
                    sw_br.h,
                    2.5,
                    if self.brightness_mode { accent } else { Rgba::u8(232, 228, 220, 0.95) },
                );
                draw_sun_brightness_icon(
                    r,
                    sw_br.x + 10.5,
                    sw_br.y + 10.0,
                    if self.brightness_mode { Rgba::new(1.0, 1.0, 1.0, 1.0) } else { Rgba::u8(21, 22, 25, 0.85) },
                );
                self.widgets.push(HitItem { rect: sw_br, action: WidgetAction::ToggleBrightnessMode });

                let vbar = RectF { x: vf_r.x + 55.0, y: vf_r.y + 4.0, w: (vf_r.w - 82.0).max(30.0), h: vf_r.h - 8.0 };
                let vsegs = 10usize;
                let vgap = 2.0f32;
                let vsw = ((vbar.w - vgap * (vsegs as f32 - 1.0)) / vsegs as f32).max(2.0);
                let te_pct = if self.brightness_mode {
                    (self.brightness_level as f32 / 100.0).clamp(0.05, 1.0)
                } else {
                    vol_pct
                };
                let vlit = (te_pct * vsegs as f32).round() as usize;
                for i in 0..vsegs {
                    let sx = vbar.x + i as f32 * (vsw + vgap);
                    let col = if i < vlit {
                        if self.brightness_mode || (i + 2 >= vlit && vlit > 0) { accent } else { Rgba::u8(21, 22, 25, 0.95) }
                    } else {
                        Rgba::u8(218, 214, 204, 0.95)
                    };
                    r.fill_rounded_rect(sx, vbar.y + 3.5, vsw, 8.5, 1.0, col);
                }
                self.widgets.push(HitItem {
                    rect: vbar,
                    action: WidgetAction::DragSlider {
                        id: if self.brightness_mode { SliderId::Brightness } else { SliderId::Volume },
                        min: if self.brightness_mode { 5.0 } else { 0.0 },
                        max: 100.0,
                    },
                });
                r.set_light_adapt(prev);
            }

            UiStyle::AuroraVelvet => {
                let velvet_h = (self.expanded_base_card_h(style) - 22.0) * s;
                let card = RectF { x: cx + 4.0, y: cy + 10.0, w: cw - 14.0, h: velvet_h.max(142.0 * s) };
                r.fill_rounded_rect(card.x, card.y, card.w, card.h, 18.0, Rgba::u8(33, 26, 49, 0.72));
                r.draw_rounded_rect(card.x, card.y, card.w, card.h, 18.0, 1.0, Rgba::u8(244, 114, 182, 0.22));

                let art_sz = (56.0 * s).round();
                let art_x = card.x + 12.0;
                let art_y = card.y + 12.0;
                if let Some(ref art) = self.art {
                    r.draw_art_cover(art, art_x, art_y, art_sz, art_sz, 13.0);
                    r.draw_rounded_rect(art_x, art_y, art_sz, art_sz, 13.0, 1.0, Rgba::u8(244, 114, 182, 0.35));
                } else {
                    r.fill_rounded_rect(art_x, art_y, art_sz, art_sz, 13.0, Rgba::u8(48, 38, 70, 0.85));
                    draw_music_icon(r, art_x + art_sz * 0.5, art_y + art_sz * 0.5, 13.0, accent);
                }
                if self.media.has_session {
                    self.widgets.push(HitItem { rect: RectF { x: art_x, y: art_y, w: art_sz, h: art_sz }, action: WidgetAction::ActivateMediaSource });
                }

                let tr_cap = RectF { x: card.x + card.w - 106.0, y: art_y + 8.0, w: 94.0, h: 36.0 };
                r.fill_rounded_rect(tr_cap.x, tr_cap.y, tr_cap.w, tr_cap.h, 18.0, Rgba::u8(19, 15, 30, 0.72));
                r.draw_rounded_rect(tr_cap.x, tr_cap.y, tr_cap.w, tr_cap.h, 18.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.12));
                let pv_r = RectF { x: tr_cap.x + 4.0, y: tr_cap.y + 4.0, w: 26.0, h: 28.0 };
                let pl_r = RectF { x: tr_cap.x + 32.0, y: tr_cap.y + 3.0, w: 30.0, h: 30.0 };
                let nx_r = RectF { x: tr_cap.x + 64.0, y: tr_cap.y + 4.0, w: 26.0, h: 28.0 };
                draw_skip_icon(r, pv_r.x + 13.0, tr_cap.y + 18.0, false, Rgba::u8(243, 232, 255, 0.88));
                self.widgets.push(HitItem { rect: pv_r, action: WidgetAction::MediaPrev });
                r.fill_hgradient_rounded_rect(pl_r.x, pl_r.y, 30.0, 30.0, 15.0, Rgba::u8(251, 113, 133, 0.98), Rgba::u8(192, 132, 252, 0.98));
                draw_play_pause_icon(r, pl_r.x + 15.0, pl_r.y + 15.0, self.media.is_playing, Rgba::u8(23, 19, 33, 0.98));
                self.widgets.push(HitItem { rect: pl_r, action: WidgetAction::MediaToggle });
                draw_skip_icon(r, nx_r.x + 13.0, tr_cap.y + 18.0, true, Rgba::u8(243, 232, 255, 0.88));
                self.widgets.push(HitItem { rect: nx_r, action: WidgetAction::MediaNext });

                let mx = art_x + art_sz + 12.0;
                let mw = (tr_cap.x - mx - 10.0).max(70.0);
                let bw = (r.measure_text_width(&source_txt, family, 9.2 * fscale, 700) + 16.0).clamp(46.0, 120.0);
                r.fill_rounded_rect(mx, art_y, bw, 17.0, 8.5, Rgba::u8(251, 113, 133, 0.22));
                r.draw_rounded_rect(mx, art_y, bw, 17.0, 8.5, 1.0, Rgba::u8(251, 113, 133, 0.48));
                r.draw_text(&source_txt, mx, art_y, bw, 17.0, family, 9.2 * fscale, 700, Rgba::u8(253, 164, 175, 1.0), TextAlign::Center, false);
                if self.media.has_session {
                    self.widgets.push(HitItem { rect: RectF { x: mx, y: art_y, w: bw, h: 17.0 }, action: WidgetAction::ActivateMediaSource });
                }
                if self.media.session_count > 1 {
                    let sw_txt = format!("{}/{}", self.media.session_index + 1, self.media.session_count);
                    let sw_r = RectF { x: mx + bw + 5.0, y: art_y, w: 30.0, h: 17.0 };
                    r.fill_rounded_rect(sw_r.x, sw_r.y, sw_r.w, sw_r.h, 8.5, Rgba::new(1.0, 1.0, 1.0, 0.10));
                    r.draw_text(&sw_txt, sw_r.x, sw_r.y, sw_r.w, sw_r.h, family, 8.8 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.85), TextAlign::Center, false);
                    self.widgets.push(HitItem { rect: sw_r, action: WidgetAction::MediaSwitch });
                }

                let t_sz = 13.4 * fscale;
                let t_w = r.measure_text_width(&title_str, family, t_sz, 700).ceil();
                let t_over = (t_w - mw + 6.0).max(0.0);
                r.push_rect_clip(mx, art_y + 19.0, mw, 20.0);
                let t_off = if t_over > 0.5 { ping_pong_offset(self.title_marquee_secs, t_over, 24.0 * s) } else { 0.0 };
                r.draw_text(&title_str, mx - t_off, art_y + 19.0, t_w.max(mw) + 16.0, 20.0, family, t_sz, 700, Rgba::u8(250, 245, 255, 0.98), TextAlign::Left, crisp);
                r.pop_rect_clip();

                let a_sz = 11.0 * fscale;
                let a_w = r.measure_text_width(&artist_str, family, a_sz, base_w).ceil();
                let a_over = (a_w - mw + 6.0).max(0.0);
                r.push_rect_clip(mx, art_y + 39.0, mw, 17.0);
                let a_off = if a_over > 0.5 { ping_pong_offset(self.title_marquee_secs, a_over, 22.0 * s) } else { 0.0 };
                r.draw_text(&artist_str, mx - a_off, art_y + 39.0, a_w.max(mw) + 16.0, 17.0, family, a_sz, base_w, Rgba::u8(216, 180, 254, 0.78), TextAlign::Left, crisp);
                r.pop_rect_clip();
                self.title_has_overflow = t_over > 0.5 || a_over > 0.5;

                let sc_y = card.y + card.h - 32.0;
                r.draw_text(&pos_txt, card.x + 12.0, sc_y, 34.0, 20.0, family, 10.2 * fscale, 600, Rgba::u8(233, 213, 255, 0.78), TextAlign::Left, false);
                let vol_zone_w = 108.0;
                let seek_r = RectF {
                    x: card.x + 48.0,
                    y: sc_y,
                    w: (card.w - 60.0 - 38.0 - vol_zone_w - 14.0).max(50.0),
                    h: 20.0,
                };
                let sy_mid = sc_y + 10.0;
                r.fill_rounded_rect(seek_r.x, sy_mid - 3.2, seek_r.w, 6.4, 3.2, Rgba::u8(16, 12, 26, 0.85));
                if pct > 0.01 {
                    r.fill_hgradient_rounded_rect(seek_r.x, sy_mid - 3.2, (seek_r.w * pct).max(6.4), 6.4, 3.2, Rgba::u8(251, 113, 133, 0.98), Rgba::u8(192, 132, 252, 0.98));
                }
                r.fill_circle(seek_r.x + seek_r.w * pct, sy_mid, 5.5, Rgba::u8(255, 241, 242, 0.98));
                if self.media.has_session && eff_dur > 0.0 {
                    self.widgets.push(HitItem { rect: seek_r, action: WidgetAction::DragSlider { id: SliderId::Seek, min: 0.0, max: self.media.duration_secs as f32 } });
                }
                r.draw_text(&dur_txt, seek_r.x + seek_r.w + 4.0, sc_y, 34.0, 20.0, family, 10.2 * fscale, 600, Rgba::u8(233, 213, 255, 0.78), TextAlign::Right, false);

                let vx = card.x + card.w - vol_zone_w - 10.0;
                r.fill_rounded_rect(vx, sc_y + 1.0, vol_zone_w, 18.0, 9.0, Rgba::u8(19, 15, 30, 0.76));
                let sun_r = RectF { x: vx + vol_zone_w - 20.0, y: sc_y, w: 20.0, h: 20.0 };
                if sun_r.contains(self.mouse_x, self.mouse_y) {
                    hover_tip = Some((tr.tip_brightness, sun_r));
                }
                let sun_amber = Rgba::u8(251, 191, 36, 1.0);
                if self.brightness_mode {
                    draw_sun_brightness_icon(r, vx + 11.0, sy_mid, sun_amber);
                    self.widgets.push(HitItem { rect: RectF { x: vx, y: sc_y, w: 22.0, h: 20.0 }, action: WidgetAction::ToggleBrightnessMode });
                    draw_volume_icon(r, sun_r.x + 9.5, sy_mid, self.volume.muted || self.volume.level == 0, Rgba::u8(243, 232, 255, 0.52));
                } else {
                    draw_volume_icon(r, vx + 11.0, sy_mid, self.volume.muted || self.volume.level == 0, Rgba::u8(243, 232, 255, 0.90));
                    self.widgets.push(HitItem { rect: RectF { x: vx, y: sc_y, w: 22.0, h: 20.0 }, action: WidgetAction::ToggleMute });
                    draw_sun_brightness_icon(r, sun_r.x + 9.5, sy_mid, Rgba::u8(243, 232, 255, 0.65));
                }
                self.widgets.push(HitItem { rect: sun_r, action: WidgetAction::ToggleBrightnessMode });

                let vt_r = RectF { x: vx + 23.0, y: sc_y, w: vol_zone_w - 46.0, h: 20.0 };
                let vel_pct = if self.brightness_mode {
                    (self.brightness_level as f32 / 100.0).clamp(0.05, 1.0)
                } else {
                    vol_pct
                };
                r.fill_rounded_rect(vt_r.x, sy_mid - 2.6, vt_r.w, 5.2, 2.6, Rgba::new(1.0, 1.0, 1.0, 0.14));
                if vel_pct > 0.01 {
                    if self.brightness_mode {
                        r.fill_hgradient_rounded_rect(vt_r.x, sy_mid - 2.6, (vt_r.w * vel_pct).max(5.0), 5.2, 2.6, sun_amber, Rgba::u8(251, 113, 133, 0.96));
                    } else {
                        r.fill_hgradient_rounded_rect(vt_r.x, sy_mid - 2.6, (vt_r.w * vel_pct).max(5.0), 5.2, 2.6, Rgba::u8(251, 113, 133, 0.96), Rgba::u8(192, 132, 252, 0.96));
                    }
                }
                r.fill_circle(vt_r.x + vt_r.w * vel_pct, sy_mid, 4.2, Rgba::new(1.0, 1.0, 1.0, 0.98));
                self.widgets.push(HitItem {
                    rect: vt_r,
                    action: WidgetAction::DragSlider {
                        id: if self.brightness_mode { SliderId::Brightness } else { SliderId::Volume },
                        min: if self.brightness_mode { 5.0 } else { 0.0 },
                        max: 100.0,
                    },
                });
            }

            UiStyle::ClassicLiquid => {
                let pad_c = 16.0 * s;
                let art_sz = (60.0 * s).round();
                let art_x = cx + pad_c;
                let art_y = cy + 14.0 * s;
                let art_r = 14.0 * s;
                let art_rect = RectF { x: art_x, y: art_y, w: art_sz, h: art_sz };
                let art_hov = self.media.has_session && art_rect.contains(self.mouse_x, self.mouse_y);
                if let Some(ref art) = self.art {
                    r.draw_art_cover(art, art_x, art_y, art_sz, art_sz, art_r);
                    r.draw_rounded_rect(art_x, art_y, art_sz, art_sz, art_r, if art_hov { 1.5 } else { 1.0 }, if art_hov { accent.with_alpha(0.75) } else { Rgba::new(1.0, 1.0, 1.0, 0.28) });
                } else {
                    r.draw_glass_pill_btn(art_x, art_y, art_sz, art_sz, art_r, art_hov, false, accent);
                    draw_music_icon(r, art_x + art_sz * 0.5, art_y + art_sz * 0.5, 13.0 * s, accent);
                }
                if self.media.has_session {
                    self.widgets.push(HitItem { rect: art_rect, action: WidgetAction::ActivateMediaSource });
                }
                let meta_x = art_x + art_sz + 13.0;
                let meta_w = (cw - pad_c * 2.0 - art_sz - 13.0).max(120.0);
                let badge_w = (r.measure_text_width(&source_txt, family, 10.0 * fscale, 700).ceil() + 18.0).clamp(48.0, 156.0);
                r.draw_glass_pill_btn(meta_x, art_y, badge_w, 19.0, 9.5, false, false, accent);
                r.draw_text(&source_txt, meta_x, art_y, badge_w, 19.0, family, 10.0 * fscale, 700, accent, TextAlign::Center, crisp);
                if self.media.has_session {
                    self.widgets.push(HitItem { rect: RectF { x: meta_x, y: art_y, w: badge_w, h: 19.0 }, action: WidgetAction::ActivateMediaSource });
                }
                if self.media.session_count > 1 {
                    let sw_txt = format!("{}/{}", self.media.session_index + 1, self.media.session_count);
                    let sw_r = RectF { x: meta_x + badge_w + 6.0, y: art_y, w: 34.0, h: 19.0 };
                    r.draw_glass_pill_btn(sw_r.x, sw_r.y, sw_r.w, sw_r.h, 9.5, sw_r.contains(self.mouse_x, self.mouse_y), false, accent);
                    r.draw_text(&sw_txt, sw_r.x, sw_r.y, sw_r.w, sw_r.h, family, 10.0 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Center, crisp);
                    self.widgets.push(HitItem { rect: sw_r, action: WidgetAction::MediaSwitch });
                }
                let min_bx = meta_x + badge_w + if self.media.session_count > 1 { 46.0 } else { 8.0 };
                let start_bx = cx + cw - pad_c - 22.0;
                let mut bx = start_bx;
                let mut by = art_y - 2.0;
                let step_x = 24.0f32;
                let mut push_top_circle = |show: bool, act: bool, col: Rgba, tip: String, kind: u8, app_tgt: Option<String>, action: WidgetAction| {
                    if !show { return; }
                    if bx < min_bx && (by - (art_y - 2.0)).abs() < 1.0 {
                        bx = start_bx;
                        by = art_y + 23.0;
                    }
                    let br = RectF { x: bx, y: by, w: 22.0, h: 22.0 };
                    bx -= step_x;
                    let hov = br.contains(self.mouse_x, self.mouse_y);
                    if hov { hover_tip_owned = Some((tip, br)); }
                    let bcx = br.x + 11.0;
                    let bcy = br.y + 11.0;
                    r.draw_glass_circle_btn(bcx, bcy, 11.0, hov, act, false, col);
                    if let Some(ref tgt) = app_tgt {
                        if let Some(Some(ref icon_art)) = self.app_icon_gpu.get(tgt) {
                            r.draw_art_cover(icon_art, (bcx - 7.5).round(), (bcy - 7.5).round(), 15.0, 15.0, 4.0);
                        } else {
                            draw_apps_icon(r, bcx, bcy, col);
                        }
                    } else {
                        let ic = if act { col } else { Rgba::new(1.0, 1.0, 1.0, 0.94) };
                        match kind {
                            0 => draw_gear_icon(r, bcx, bcy, ic),
                            1 => if active_is_hp { draw_headphone_icon(r, bcx, bcy, ic) } else { draw_speaker_output_icon(r, bcx, bcy, ic) },
                            2 => draw_boost_icon(r, bcx, bcy, ic),
                            3 => draw_apps_icon(r, bcx, bcy, ic),
                            4 => draw_eyedropper_icon(r, bcx, bcy, ic),
                            5 => draw_ocr_icon(r, bcx, bcy, ic),
                            6 => draw_airclip_icon(r, bcx, bcy, ic),
                            8 => draw_qr_icon(r, bcx, bcy, ic),
                            9 => draw_calendar_icon(r, bcx, bcy, ic),
                            10 => draw_command_icon(r, bcx, bcy, ic),
                            _ => draw_caffeine_icon(r, bcx, bcy, ic),
                        }
                    }
                    self.widgets.push(HitItem { rect: br, action });
                };
                push_top_circle(true, false, accent, tr.tip_studio.into(), 0, None, WidgetAction::OpenStudio);
                push_top_circle(self.config.show_btn_audio, self.audio_picker_open, accent, tr.tip_audio.into(), 1, None, WidgetAction::ToggleAudioPicker);
                push_top_circle(self.config.show_btn_boost, boost_active, accent, tr.tip_boost.into(), 2, None, WidgetAction::PcBoost);
                push_top_circle(self.config.show_btn_drawer, self.quick_launcher_open, accent, tr.tip_drawer.into(), 3, None, WidgetAction::ToggleQuickLauncher);
                push_top_circle(self.config.show_btn_quick_cmd, self.quick_cmd_open, accent, tr.tip_quick_cmd.into(), 10, None, WidgetAction::ToggleQuickCommand);
                push_top_circle(self.config.show_btn_calendar, self.quick_launcher_open && self.drawer_tab == 4, accent, tr.dday_badge_title.into(), 9, None, WidgetAction::OpenCalendarDrawer);
                push_top_circle(self.config.show_btn_color_picker, self.color_picker_active, accent, tr.tip_color_picker.into(), 4, None, if self.color_picker_active { WidgetAction::CancelColorPicker } else { WidgetAction::StartColorPicker });
                push_top_circle(self.config.show_btn_qr_scan, self.qr_scan_active, accent, tr.tip_qr_scan.into(), 8, None, if self.qr_scan_active { WidgetAction::CancelScreenQrScan } else { WidgetAction::StartScreenQrScan });
                push_top_circle(self.config.show_btn_ocr, self.ocr_stage > 0, Rgba::u8(56, 189, 248, 1.0), tr.tip_ocr.into(), 5, None, if self.ocr_stage > 0 { WidgetAction::CancelScreenOcr } else { WidgetAction::StartScreenOcr });
                push_top_circle(self.config.show_btn_airclip, self.airclip_running, Rgba::u8(52, 211, 153, 1.0), tr.tip_airclip.into(), 6, None, WidgetAction::ToggleAirClip);
                push_top_circle(self.config.show_btn_caffeine, self.caffeine_active, Rgba::u8(251, 191, 36, 1.0), tr.tip_caffeine.into(), 7, None, WidgetAction::ToggleCaffeine);
                let pinned_dyn: Vec<QuickApp> = self.config.quick_apps.iter().filter(|a| a.show_on_bar).cloned().collect();
                for app in pinned_dyn {
                    let col = Rgba::from_hex(&app.color, 1.0);
                    push_top_circle(true, false, col, app.name, 99, Some(app.target.clone()), WidgetAction::LaunchQuickApp(app.target));
                }

                let two_top_rows = (by - (art_y - 2.0)).abs() > 1.0;
                let title_w_dyn = if two_top_rows {
                    (bx - meta_x + 18.0).max(80.0)
                } else {
                    (meta_w - 8.0).max(80.0)
                };
                r.draw_text(&title_str, meta_x, art_y + 22.0, title_w_dyn, 21.0, family, 14.0 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.98), TextAlign::Left, crisp);
                r.draw_text(&artist_str, meta_x, art_y + 43.0, meta_w, 17.0, family, 11.8 * fscale, base_w, Rgba::new(1.0, 1.0, 1.0, 0.74), TextAlign::Left, crisp);

                let lyr_off = if show_lyr { 92.0 * s } else { 0.0 };
                let seek_y = cy + 86.0 * s + lyr_off;
                r.draw_text(&pos_txt, cx + pad_c, seek_y, 36.0, 20.0, family, 11.0 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.76), TextAlign::Left, crisp);
                let trk = RectF { x: cx + pad_c + 42.0, y: seek_y, w: (cw - pad_c * 2.0 - 84.0).max(40.0), h: 20.0 };
                draw_slider(r, trk, pct, accent);
                if self.media.has_session && eff_dur > 0.0 {
                    self.widgets.push(HitItem { rect: trk, action: WidgetAction::DragSlider { id: SliderId::Seek, min: 0.0, max: self.media.duration_secs as f32 } });
                }
                r.draw_text(&dur_txt, cx + cw - pad_c - 36.0, seek_y, 36.0, 20.0, family, 11.0 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.76), TextAlign::Right, crisp);

                let ctrl_y = cy + 131.0 * s + lyr_off;
                let pv = RectF { x: cx + pad_c, y: ctrl_y - 16.0, w: 32.0, h: 32.0 };
                let pl = RectF { x: cx + pad_c + 40.0, y: ctrl_y - 18.0, w: 36.0, h: 36.0 };
                let nx = RectF { x: cx + pad_c + 84.0, y: ctrl_y - 16.0, w: 32.0, h: 32.0 };
                r.draw_glass_circle_btn(pv.x + 16.0, ctrl_y, 16.0, pv.contains(self.mouse_x, self.mouse_y), false, false, accent);
                draw_skip_icon(r, pv.x + 16.0, ctrl_y, false, Rgba::new(1.0, 1.0, 1.0, 0.96));
                self.widgets.push(HitItem { rect: pv, action: WidgetAction::MediaPrev });
                r.draw_glass_circle_btn(pl.x + 18.0, ctrl_y, 18.0, pl.contains(self.mouse_x, self.mouse_y), false, true, accent);
                draw_play_pause_icon(r, pl.x + 18.0, ctrl_y, self.media.is_playing, Rgba::new(1.0, 1.0, 1.0, 0.98));
                self.widgets.push(HitItem { rect: pl, action: WidgetAction::MediaToggle });
                r.draw_glass_circle_btn(nx.x + 16.0, ctrl_y, 16.0, nx.contains(self.mouse_x, self.mouse_y), false, false, accent);
                draw_skip_icon(r, nx.x + 16.0, ctrl_y, true, Rgba::new(1.0, 1.0, 1.0, 0.96));
                self.widgets.push(HitItem { rect: nx, action: WidgetAction::MediaNext });
                draw_eq_bars(r, cx + pad_c + 128.0, ctrl_y, self.media.is_playing, self.eq_phase, accent);

                let sun_amber = Rgba::u8(251, 191, 36, 1.0);
                let sb = RectF { x: cx + cw - pad_c - 160.0, y: ctrl_y - 13.5, w: 27.0, h: 27.0 };
                if sb.contains(self.mouse_x, self.mouse_y) {
                    hover_tip = Some((tr.tip_brightness, sb));
                }
                r.draw_glass_circle_btn(sb.x + 13.5, ctrl_y, 13.5, sb.contains(self.mouse_x, self.mouse_y), self.brightness_mode, false, sun_amber);
                draw_sun_brightness_icon(
                    r,
                    sb.x + 13.5,
                    ctrl_y,
                    if self.brightness_mode { sun_amber } else { Rgba::new(1.0, 1.0, 1.0, 0.88) },
                );
                self.widgets.push(HitItem { rect: sb, action: WidgetAction::ToggleBrightnessMode });

                let vb = RectF { x: cx + cw - pad_c - 129.0, y: ctrl_y - 13.5, w: 27.0, h: 27.0 };
                r.draw_glass_circle_btn(vb.x + 13.5, ctrl_y, 13.5, vb.contains(self.mouse_x, self.mouse_y), self.volume.muted && !self.brightness_mode, false, Rgba::u8(248, 113, 113, 1.0));
                draw_volume_icon(r, vb.x + 13.5, ctrl_y, self.volume.muted || self.volume.level == 0, Rgba::new(1.0, 1.0, 1.0, 0.96));
                self.widgets.push(HitItem {
                    rect: vb,
                    action: if self.brightness_mode { WidgetAction::ToggleBrightnessMode } else { WidgetAction::ToggleMute },
                });
                let vt = RectF { x: vb.x + 33.0, y: ctrl_y - 10.0, w: 96.0, h: 20.0 };
                let dyn_pct = if self.brightness_mode {
                    (self.brightness_level as f32 / 100.0).clamp(0.05, 1.0)
                } else {
                    vol_pct
                };
                draw_slider(r, vt, dyn_pct, if self.brightness_mode { sun_amber } else { accent });
                self.widgets.push(HitItem {
                    rect: vt,
                    action: WidgetAction::DragSlider {
                        id: if self.brightness_mode { SliderId::Brightness } else { SliderId::Volume },
                        min: if self.brightness_mode { 5.0 } else { 0.0 },
                        max: 100.0,
                    },
                });
            }
        }

        let base_card_h = self.expanded_base_card_h(style);
        if show_lyr {
            let stage_x = cx + pad_x;
            let stage_y = if style == UiStyle::ClassicLiquid {
                cy + 82.0 * s
            } else {
                cy + (base_card_h - 8.0) * s
            };
            let stage_w = (cw - pad_x * 2.0).max(80.0);
            let stage_h = 84.0 * s;
            let panel_tint = self.art.as_ref().map(|a| a.tint).unwrap_or(accent);
            if style == UiStyle::IndustrialTe {
                let prev = r.set_light_adapt(0);
                r.fill_rounded_rect(stage_x, stage_y, stage_w, stage_h, 4.0, Rgba::u8(21, 22, 25, 0.96));
                r.set_light_adapt(prev);
            } else {
                r.draw_liquid_glass_panel(stage_x, stage_y, stage_w, stage_h, 15.0 * s, panel_tint, self.config.specular_intensity);
            }
            let prev_lyr = if style == UiStyle::IndustrialTe { r.set_light_adapt(0) } else { r.light_adapt_mode() };
            let (prev2_txt, prev_txt, cur_txt, next_txt) = self.resolve_lyric_window();
            let tx = stage_x + 12.0 * s;
            let tw = (stage_w - 24.0 * s).max(40.0);
            let cur_sz = 13.0 * fscale;
            let sub_sz = 11.0 * fscale;
            let prev_wraps = !prev_txt.is_empty() && r.measure_text_width(prev_txt, family, sub_sz, 500) > tw + 1.0;
            let cur_wraps = !cur_txt.is_empty() && r.measure_text_width(cur_txt, family, cur_sz, 700) > tw + 1.0;
            let next_wraps = !next_txt.is_empty() && r.measure_text_width(next_txt, family, sub_sz, 500) > tw + 1.0;
            let row_h = 16.5 * s;
            let prev_h = if prev_wraps { 25.5 * s } else { row_h };
            let active_h = if cur_wraps { 29.0 * s } else { 19.0 * s };
            let next_h = if next_wraps { 25.5 * s } else { row_h };
            let exp_gap = if prev_wraps || cur_wraps || next_wraps { 3.5 * s } else { 5.5 * s };
            let total_h = prev_h + active_h + next_h + exp_gap * 2.0;
            let top_y = stage_y + (stage_h - total_h) * 0.5;
            let active_y = top_y + prev_h + exp_gap;
            let next_y = active_y + active_h + exp_gap;
            let t = self.lyric_anim.clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            let shift = row_h * (1.0 - ease);
            let lyr_align = self.lyric_text_align();
            r.push_rect_clip(tx, stage_y + 2.0 * s, tw, (stage_h - 4.0 * s).max(1.0));
            if !self.lyric_is_real {
                let intro_title = if !self.lyric_cur_text.is_empty() { self.lyric_cur_text.as_str() } else { self.media.title.trim() };
                draw_lyric_wrapped(r, intro_title, tx, stage_y + 6.0 * s, tw, tw, tw, (stage_h - 12.0 * s).max(20.0), family, cur_sz, 700, Rgba::new(1.0, 1.0, 1.0, 0.92), lyr_align, crisp);
            } else {
                if t < 0.999 && !prev2_txt.is_empty() {
                    let a = 0.36 * (1.0 - ease);
                    if a > 0.02 { draw_lyric_wrapped(r, prev2_txt, tx, top_y - row_h + shift, tw, tw, tw, row_h, family, sub_sz, 500, Rgba::new(1.0, 1.0, 1.0, a), lyr_align, crisp); }
                }
                if !prev_txt.is_empty() {
                    let a = 0.38 + (0.96 - 0.38) * (1.0 - ease);
                    draw_lyric_wrapped(r, prev_txt, tx, top_y + shift, tw, tw, tw, prev_h, family, sub_sz, 500, Rgba::new(1.0, 1.0, 1.0, a), lyr_align, crisp);
                }
                if !cur_txt.is_empty() {
                    let a = 0.44 + (0.98 - 0.44) * ease;
                    draw_lyric_wrapped(r, cur_txt, tx, active_y + shift, tw, tw, tw, active_h, family, cur_sz, 700, Rgba::new(1.0, 1.0, 1.0, a), lyr_align, crisp);
                }
                if !next_txt.is_empty() {
                    let a = 0.44 * ease;
                    if a > 0.02 { draw_lyric_wrapped(r, next_txt, tx, next_y + shift, tw, tw, tw, next_h, family, sub_sz, 500, Rgba::new(1.0, 1.0, 1.0, a), lyr_align, crisp); }
                }
            }
            r.pop_rect_clip();
            if style == UiStyle::IndustrialTe {
                r.set_light_adapt(prev_lyr);
            }
        }

        let media_base_h = ((base_card_h + if show_lyr { 92.0 } else { 0.0 }) * scale_full).min(ch);

        // Inline Quick Command (`Alt + Space`), Productivity Drawer, OR Audio Output Switcher
        let picker_top = cy + media_base_h + 2.0;
        let picker_avail = (cy + ch - 10.0) - picker_top;
        if self.quick_cmd_open && picker_avail > 28.0 {
            self.render_quick_command_bar(
                r,
                cx + pad_x,
                picker_top,
                cw - pad_x * 2.0,
                accent,
                family,
                fscale,
                crisp,
                lang,
                tr,
            );
        } else if self.quick_launcher_open && picker_avail > 28.0 {
            r.fill_rounded_rect(cx + pad_x, picker_top, cw - pad_x * 2.0, 1.0, 0.5, accent.with_alpha(0.22));

            let tab_y = picker_top + 5.0;
            let mut tx_tab = cx + pad_x + 2.0;
            let is_te = style == UiStyle::IndustrialTe;
            let is_pearl = style == UiStyle::VisionPearl;
            let is_velvet = style == UiStyle::AuroraVelvet;
            let tab_defs: [(u8, &str, &str); 5] = [
                (0, "Apps", "01 APPS"),
                (1, "Share", "02 SHARE"),
                (2, "Timer", "03 TIMER"),
                (3, "Notes", "04 NOTES"),
                (4, tr.tab_calendar, "05 CAL"),
            ];
            if !is_te {
                let mut rail_w = 4.0f32;
                for (_, tlbl, _) in tab_defs {
                    rail_w += (r.measure_text_width(tlbl, family, 9.0 * fscale, 600) + 21.0).max(45.0) + 2.5;
                }
                let prev = r.set_light_adapt(0);
                r.fill_rounded_rect(
                    cx + pad_x,
                    tab_y - 1.5,
                    rail_w - 2.5,
                    23.0,
                    11.5,
                    if is_pearl { Rgba::u8(226, 232, 240, 0.92) } else if is_velvet { Rgba::u8(16, 12, 26, 0.72) } else { Rgba::u8(6, 10, 18, 0.56) },
                );
                r.set_light_adapt(prev);
            }
            for (tid, tlbl, te_lbl) in tab_defs {
                let disp = if is_te { te_lbl } else { tlbl };
                let tfont = if is_te { "Consolas" } else { family };
                let tw = if is_te {
                    (r.measure_text_width(disp, tfont, 8.8 * fscale, 700) + 14.0).max(50.0)
                } else {
                    (r.measure_text_width(disp, family, 9.0 * fscale, 600) + 21.0).max(45.0)
                };
                let tr_tab = RectF { x: tx_tab, y: tab_y, w: tw, h: 20.0 };
                let act = self.drawer_tab == tid;
                let hov = tr_tab.contains(self.mouse_x, self.mouse_y);
                let prev = r.set_light_adapt(0);
                if is_te {
                    if act {
                        r.fill_rounded_rect(tr_tab.x, tr_tab.y + 18.0, tr_tab.w, 2.0, 1.0, accent);
                        r.fill_circle(tr_tab.x + tr_tab.w - 4.5, tr_tab.y + 10.0, 2.1, accent);
                    }
                    r.draw_text(disp, tr_tab.x, tr_tab.y, tr_tab.w - if act { 7.0 } else { 0.0 }, tr_tab.h, "Consolas", 8.8 * fscale, if act { 700 } else { 600 }, Rgba::u8(21, 22, 25, if act { 0.98 } else { 0.62 }), TextAlign::Left, false);
                } else {
                    if act && is_velvet {
                        r.fill_hgradient_rounded_rect(tr_tab.x, tr_tab.y, tr_tab.w, tr_tab.h, 10.0, Rgba::u8(251, 113, 133, 0.95), Rgba::u8(192, 132, 252, 0.95));
                    } else if act && is_pearl {
                        r.fill_rounded_rect(tr_tab.x, tr_tab.y, tr_tab.w, tr_tab.h, 10.0, accent);
                    } else if act || hov {
                        r.fill_rounded_rect(tr_tab.x, tr_tab.y, tr_tab.w, tr_tab.h, 10.0, if act { accent.with_alpha(0.26) } else if is_pearl { Rgba::u8(15, 23, 42, 0.08) } else { Rgba::new(1.0, 1.0, 1.0, 0.10) });
                    }
                    let fg = if act && is_velvet { Rgba::u8(23, 19, 33, 0.98) } else if act && is_pearl { Rgba::new(1.0, 1.0, 1.0, 0.99) } else if is_pearl { Rgba::u8(51, 65, 85, 0.85) } else { Rgba::new(1.0, 1.0, 1.0, if act { 0.98 } else { 0.72 }) };
                    let ic_x = tr_tab.x + 9.5;
                    let ic_y = tr_tab.y + 10.0;
                    match tid {
                        0 => draw_apps_icon(r, ic_x, ic_y, fg),
                        1 => draw_shelf_icon(r, ic_x, ic_y, fg),
                        2 => draw_timer_icon(r, ic_x, ic_y, fg),
                        3 => draw_note_icon(r, ic_x, ic_y, fg),
                        _ => draw_calendar_icon(r, ic_x, ic_y, fg),
                    }
                    r.draw_text(disp, tr_tab.x + 16.5, tr_tab.y, tr_tab.w - 18.5, tr_tab.h, family, 9.0 * fscale, if act { 700 } else { 600 }, fg, TextAlign::Center, false);
                }
                r.set_light_adapt(prev);
                self.widgets.push(HitItem { rect: tr_tab, action: WidgetAction::SetDrawerTab(tid) });
                tx_tab += tw + if is_te { 7.0 } else { 2.5 };
            }

            // Always-accessible `>_` Quick Command button on far right of Drawer bar
            let qcmd_btn = RectF {
                x: cx + cw - pad_x - 20.0,
                y: tab_y + 1.0,
                w: 20.0,
                h: 18.0,
            };
            if qcmd_btn.x >= tx_tab + 4.0 {
                let qhov = qcmd_btn.contains(self.mouse_x, self.mouse_y);
                if qhov {
                    hover_tip = Some((tr.tip_quick_cmd, qcmd_btn));
                }
                r.fill_rounded_rect(
                    qcmd_btn.x,
                    qcmd_btn.y,
                    qcmd_btn.w,
                    qcmd_btn.h,
                    6.5,
                    Rgba::new(1.0, 1.0, 1.0, if qhov { 0.22 } else { 0.10 }),
                );
                draw_command_icon(
                    r,
                    qcmd_btn.x + 10.0,
                    qcmd_btn.y + 9.0,
                    Rgba::new(1.0, 1.0, 1.0, 0.90),
                );
                self.widgets.push(HitItem {
                    rect: qcmd_btn,
                    action: WidgetAction::ToggleQuickCommand,
                });
            }

            // Right-side contextual action button
            let right_edge_x = if qcmd_btn.x >= tx_tab + 4.0 {
                qcmd_btn.x - 4.0
            } else {
                cx + cw - pad_x
            };
            if self.drawer_tab == 0 && right_edge_x - 40.0 >= tx_tab + 4.0 {
                let edit_btn = RectF {
                    x: right_edge_x - 40.0,
                    y: tab_y + 1.0,
                    w: 40.0,
                    h: 18.0,
                };
                let ehov = edit_btn.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    edit_btn.x,
                    edit_btn.y,
                    edit_btn.w,
                    edit_btn.h,
                    7.0,
                    Rgba::new(1.0, 1.0, 1.0, if ehov { 0.20 } else { 0.10 }),
                );
                r.draw_text(
                    tr.quick_launch_edit,
                    edit_btn.x,
                    edit_btn.y,
                    edit_btn.w,
                    edit_btn.h,
                    family,
                    9.3 * fscale,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, 0.88),
                    TextAlign::Center,
                    crisp,
                );
                self.widgets.push(HitItem {
                    rect: edit_btn,
                    action: WidgetAction::OpenQuickEditor,
                });
            } else if self.drawer_tab == 1 {
                let min_rx = tx_tab + 4.0;
                let mut right_x = right_edge_x;
                // 1-Click Screen QR Reader button (decodes ANY QR code on screen offline!)
                if right_x - 20.0 >= min_rx {
                    right_x -= 20.0;
                    let qr_btn = RectF {
                        x: right_x,
                        y: tab_y + 1.0,
                        w: 20.0,
                        h: 18.0,
                    };
                    let qrhov = qr_btn.contains(self.mouse_x, self.mouse_y);
                    if qrhov {
                        hover_tip = Some((tr.tip_qr_scan, qr_btn));
                    }
                    r.fill_rounded_rect(
                        qr_btn.x,
                        qr_btn.y,
                        qr_btn.w,
                        qr_btn.h,
                        6.5,
                        if self.qr_scan_active {
                            accent.with_alpha(0.36)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, if qrhov { 0.22 } else { 0.11 })
                        },
                    );
                    draw_qr_icon(
                        r,
                        qr_btn.x + 10.0,
                        qr_btn.y + 9.0,
                        if self.qr_scan_active {
                            accent
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.90)
                        },
                    );
                    self.widgets.push(HitItem {
                        rect: qr_btn,
                        action: if self.qr_scan_active {
                            WidgetAction::CancelScreenQrScan
                        } else {
                            WidgetAction::StartScreenQrScan
                        },
                    });
                    right_x -= 4.0;
                }
                if (!self.shelf.items.is_empty() || !self.clipboard.items.is_empty()) && right_x - 42.0 >= min_rx {
                    let clr_w = 42.0;
                    right_x -= clr_w;
                    let clr_btn = RectF {
                        x: right_x,
                        y: tab_y + 1.0,
                        w: clr_w,
                        h: 18.0,
                    };
                    let chov = clr_btn.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(
                        clr_btn.x,
                        clr_btn.y,
                        clr_btn.w,
                        clr_btn.h,
                        7.0,
                        Rgba::u8(248, 113, 113, if chov { 0.28 } else { 0.14 }),
                    );
                    r.draw_text(
                        tr.shelf_clear,
                        clr_btn.x,
                        clr_btn.y,
                        clr_btn.w,
                        clr_btn.h,
                        family,
                        9.0 * fscale,
                        600,
                        Rgba::u8(252, 165, 165, 0.96),
                        TextAlign::Center,
                        crisp,
                    );
                    self.widgets.push(HitItem {
                        rect: clr_btn,
                        action: WidgetAction::ShelfClear,
                    });
                    right_x -= 4.0;
                }
                if !self.shelf.items.is_empty() && right_x - 48.0 >= min_rx {
                    let drag_all_w = 48.0;
                    right_x -= drag_all_w;
                    let da_btn = RectF {
                        x: right_x,
                        y: tab_y + 1.0,
                        w: drag_all_w,
                        h: 18.0,
                    };
                    let dhov = da_btn.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(
                        da_btn.x,
                        da_btn.y,
                        da_btn.w,
                        da_btn.h,
                        7.0,
                        accent.with_alpha(if dhov { 0.32 } else { 0.20 }),
                    );
                    r.draw_text(
                        tr.shelf_drag_all,
                        da_btn.x,
                        da_btn.y,
                        da_btn.w,
                        da_btn.h,
                        family,
                        8.8 * fscale,
                        600,
                        Rgba::new(0.88, 0.96, 1.0, 0.96),
                        TextAlign::Center,
                        crisp,
                    );
                    self.widgets.push(HitItem {
                        rect: da_btn,
                        action: WidgetAction::ShelfDragAll,
                    });
                    right_x -= 4.0;
                }

                // Instant Pixel Color Picker button (only show here if hidden from top-right bar)
                if !self.config.show_btn_color_picker && right_x - 20.0 >= min_rx {
                    let cp_w = 20.0;
                    right_x -= cp_w;
                    let cp_btn = RectF {
                        x: right_x,
                        y: tab_y + 1.0,
                        w: cp_w,
                        h: 18.0,
                    };
                    let cphov = cp_btn.contains(self.mouse_x, self.mouse_y);
                    if cphov {
                        hover_tip = Some((tr.tip_color_picker, cp_btn));
                    }
                    r.fill_rounded_rect(
                        cp_btn.x,
                        cp_btn.y,
                        cp_btn.w,
                        cp_btn.h,
                        7.0,
                        if self.color_picker_active {
                            accent.with_alpha(0.36)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, if cphov { 0.20 } else { 0.10 })
                        },
                    );
                    draw_eyedropper_icon(
                        r,
                        cp_btn.x + cp_btn.w * 0.5,
                        cp_btn.y + cp_btn.h * 0.5,
                        if self.color_picker_active {
                            accent
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.88)
                        },
                    );
                    self.widgets.push(HitItem {
                        rect: cp_btn,
                        action: if self.color_picker_active {
                            WidgetAction::CancelColorPicker
                        } else {
                            WidgetAction::StartColorPicker
                        },
                    });
                    right_x -= 4.0;
                }

                // Instant Screen OCR button (only show here if hidden from top-right bar)
                if !self.config.show_btn_ocr && right_x - 20.0 >= min_rx {
                    let ocr_w = 20.0;
                    right_x -= ocr_w;
                    let ocr_btn = RectF {
                        x: right_x,
                        y: tab_y + 1.0,
                        w: ocr_w,
                        h: 18.0,
                    };
                    let ocr_hov = ocr_btn.contains(self.mouse_x, self.mouse_y);
                    if ocr_hov {
                        hover_tip = Some((tr.tip_ocr, ocr_btn));
                    }
                    r.fill_rounded_rect(
                        ocr_btn.x,
                        ocr_btn.y,
                        ocr_btn.w,
                        ocr_btn.h,
                        7.0,
                        if self.ocr_stage > 0 {
                            Rgba::u8(56, 189, 248, 0.34)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, if ocr_hov { 0.20 } else { 0.10 })
                        },
                    );
                    draw_ocr_icon(
                        r,
                        ocr_btn.x + ocr_btn.w * 0.5,
                        ocr_btn.y + ocr_btn.h * 0.5,
                        if self.ocr_stage > 0 {
                            Rgba::u8(125, 211, 252, 1.0)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.88)
                        },
                    );
                    self.widgets.push(HitItem {
                        rect: ocr_btn,
                        action: if self.ocr_stage > 0 {
                            WidgetAction::CancelScreenOcr
                        } else {
                            WidgetAction::StartScreenOcr
                        },
                    });
                    right_x -= 4.0;
                }

                // Explicit Share toggle pill (only show here if hidden from top-right bar)
                if !self.config.show_btn_airclip && right_x - 56.0 >= min_rx {
                    let sh_lbl = if self.airclip_running {
                        tr.shelf_sharing
                    } else {
                        tr.shelf_share
                    };
                    let sh_w = (r.measure_text_width(sh_lbl, family, 8.8 * fscale, 600) + 22.0)
                        .clamp(54.0, 86.0);
                    right_x -= sh_w;
                    let sh_btn = RectF {
                        x: right_x,
                        y: tab_y + 1.0,
                        w: sh_w,
                        h: 18.0,
                    };
                    let shov = sh_btn.contains(self.mouse_x, self.mouse_y);
                    if shov {
                        hover_tip = Some((tr.tip_airclip, sh_btn));
                    }
                    r.fill_rounded_rect(
                        sh_btn.x,
                        sh_btn.y,
                        sh_btn.w,
                        sh_btn.h,
                        7.0,
                        if self.airclip_running {
                            Rgba::u8(52, 211, 153, if shov { 0.38 } else { 0.26 })
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, if shov { 0.20 } else { 0.11 })
                        },
                    );
                    draw_airclip_icon(
                        r,
                        sh_btn.x + 10.0,
                        sh_btn.y + sh_btn.h * 0.5,
                        if self.airclip_running {
                            Rgba::u8(167, 243, 208, 1.0)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.88)
                        },
                    );
                    r.draw_text(
                        sh_lbl,
                        sh_btn.x + 17.0,
                        sh_btn.y,
                        sh_btn.w - 20.0,
                        sh_btn.h,
                        family,
                        8.8 * fscale,
                        600,
                        if self.airclip_running {
                            Rgba::u8(167, 243, 208, 1.0)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.92)
                        },
                        TextAlign::Center,
                        crisp,
                    );
                    self.widgets.push(HitItem {
                        rect: sh_btn,
                        action: WidgetAction::ToggleAirClip,
                    });
                }
            }

            let body_y = picker_top + 28.0;
            let row_w = cw - pad_x * 2.0;

            match self.drawer_tab {
                1 => {
                    // Instant Offline QR Generator Bar (create QR for ANY URL, Wi-Fi or text without LAN server!)
                    let body_y = self.render_custom_qr_generator_bar(
                        r,
                        cx + pad_x,
                        body_y,
                        row_w,
                        style,
                        accent,
                        family,
                        fscale,
                        crisp,
                        tr,
                    );
                    let body_y = self.render_airclip_p2p_panel(
                        r,
                        cx + pad_x,
                        body_y,
                        row_w,
                        style,
                        accent,
                        family,
                        fscale,
                        crisp,
                        tr,
                    );
                    if style == UiStyle::AuroraVelvet && self.airclip_running {
                        // STYLE C: 2-Column Parallel QR + Shelf/Clipboard Bento (Stitch Style C!)
                        let qr_card = RectF {
                            x: cx + pad_x,
                            y: body_y,
                            w: 152.0,
                            h: 154.0,
                        };
                        r.fill_rounded_rect(qr_card.x, qr_card.y, qr_card.w, qr_card.h, 16.0, Rgba::u8(33, 26, 49, 0.76));
                        r.draw_rounded_rect(qr_card.x, qr_card.y, qr_card.w, qr_card.h, 16.0, 1.0, Rgba::u8(244, 114, 182, 0.22));

                        let qr_box = 76.0;
                        let qr_x = (qr_card.x + (qr_card.w - qr_box) * 0.5).round();
                        let qr_y = (qr_card.y + 8.0).round();
                        r.fill_rounded_rect(qr_x, qr_y, qr_box, qr_box, 10.0, Rgba::new(1.0, 1.0, 1.0, 1.0));
                        if let Some(ref qr) = self.airclip_qr {
                            let pad_q = 6.0;
                            let cell = (qr_box - pad_q * 2.0) / (qr.size as f32);
                            let black = Rgba::u8(23, 19, 33, 1.0);
                            for row in 0..qr.size {
                                for col in 0..qr.size {
                                    if qr.is_dark(row, col) {
                                        r.fill_rounded_rect(qr_x + pad_q + col as f32 * cell, qr_y + pad_q + row as f32 * cell, cell + 0.15, cell + 0.15, 0.0, black);
                                    }
                                }
                            }
                        }

                        let pin_str = format!("PIN {}", self.airclip_pin);
                        r.fill_rounded_rect(qr_card.x + 40.0, qr_y + qr_box + 5.0, 72.0, 16.0, 8.0, Rgba::u8(19, 15, 30, 0.85));
                        r.draw_text(&pin_str, qr_card.x + 40.0, qr_y + qr_box + 5.0, 72.0, 16.0, family, 9.0 * fscale, 700, Rgba::u8(253, 164, 175, 1.0), TextAlign::Center, false);

                        let short_host = self.airclip_url.trim_start_matches("http://");
                        r.draw_text(short_host, qr_card.x + 6.0, qr_y + qr_box + 22.0, qr_card.w - 12.0, 14.0, family, 8.8 * fscale, 500, Rgba::u8(233, 213, 255, 0.76), TextAlign::Center, false);

                        let full_url = format!("{}/?pin={}", self.airclip_url, self.airclip_pin);
                        let is_url_copied = self.clip_copied_flash.as_ref().map(|(s, _)| s == &full_url).unwrap_or(false);
                        let cu_lbl = if is_url_copied { tr.clip_copied } else { tr.airclip_copy_url };
                        let cu_r = RectF { x: qr_card.x + 10.0, y: qr_card.y + qr_card.h - 28.0, w: qr_card.w - 20.0, h: 22.0 };
                        r.fill_hgradient_rounded_rect(cu_r.x, cu_r.y, cu_r.w, cu_r.h, 11.0, Rgba::u8(251, 113, 133, 0.96), Rgba::u8(192, 132, 252, 0.96));
                        r.draw_text(cu_lbl, cu_r.x, cu_r.y, cu_r.w, cu_r.h, family, 9.4 * fscale, 700, Rgba::u8(23, 19, 33, 0.98), TextAlign::Center, false);
                        self.widgets.push(HitItem { rect: cu_r, action: WidgetAction::ClipboardCopy(full_url) });

                        let rx_col = qr_card.x + qr_card.w + 8.0;
                        let rw_col = (cx + pad_x + row_w - rx_col).max(120.0);
                        let mut ry_col = body_y;

                        if self.ocr_stage > 0 || self.qr_scan_active {
                            let ocr_r = RectF { x: rx_col, y: ry_col, w: rw_col, h: 28.0 };
                            r.fill_rounded_rect(ocr_r.x, ocr_r.y, ocr_r.w, ocr_r.h, 10.0, Rgba::u8(56, 189, 248, 0.18));
                            r.draw_text(tr.ocr_step1, ocr_r.x + 8.0, ocr_r.y, ocr_r.w - 12.0, ocr_r.h, family, 9.0 * fscale, 600, Rgba::u8(224, 242, 254, 0.98), TextAlign::Left, false);
                            ry_col += 32.0;
                        }
                        if self.custom_qr_matrix.is_some() {
                            ry_col = self.render_custom_qr_card(
                                r, rx_col, ry_col, rw_col, style, accent, family, fscale, crisp, tr,
                            );
                        }
                        if self.color_picker_active {
                            let box_r = RectF { x: rx_col, y: ry_col, w: rw_col, h: 70.0 };
                            self.render_color_picker_loupe(r, box_r, accent, family, fscale, crisp, lang, tr);
                            ry_col += 74.0;
                        }
                        for (idx, item) in self.shelf.items.iter().take(2).enumerate() {
                            if ry_col + 40.0 > cy + ch - 4.0 { break; }
                            let fr = RectF { x: rx_col, y: ry_col, w: rw_col, h: 42.0 };
                            r.fill_rounded_rect(fr.x, fr.y, fr.w, fr.h, 12.0, Rgba::u8(33, 26, 49, 0.76));
                            r.draw_rounded_rect(fr.x, fr.y, fr.w, fr.h, 12.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.08));
                            draw_file_icon(r, fr.x + 12.0, fr.y + 13.0, accent);
                            r.draw_text(&item.name, fr.x + 24.0, fr.y + 4.0, fr.w - 46.0, 15.0, family, 9.8 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Left, false);
                            let del_r = RectF { x: fr.x + fr.w - 20.0, y: fr.y + 3.0, w: 16.0, h: 16.0 };
                            draw_close_icon(r, del_r.x + 8.0, del_r.y + 8.0, Rgba::new(1.0, 1.0, 1.0, 0.48));
                            self.widgets.push(HitItem { rect: del_r, action: WidgetAction::ShelfRemove(idx) });

                            let bw_half = (fr.w - 22.0) * 0.5;
                            let dr_b = RectF { x: fr.x + 8.0, y: fr.y + 21.0, w: bw_half, h: 17.0 };
                            let cp_b = RectF { x: fr.x + 14.0 + bw_half, y: fr.y + 21.0, w: bw_half, h: 17.0 };
                            r.fill_rounded_rect(dr_b.x, dr_b.y, dr_b.w, dr_b.h, 8.5, Rgba::new(1.0, 1.0, 1.0, 0.09));
                            r.draw_text(tr.shelf_drag, dr_b.x, dr_b.y, dr_b.w, dr_b.h, family, 8.8 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.90), TextAlign::Center, false);
                            self.widgets.push(HitItem { rect: dr_b, action: WidgetAction::ShelfDragFile(item.path.clone()) });

                            r.fill_rounded_rect(cp_b.x, cp_b.y, cp_b.w, cp_b.h, 8.5, accent.with_alpha(0.24));
                            r.draw_text(tr.shelf_copy_file, cp_b.x, cp_b.y, cp_b.w, cp_b.h, family, 8.8 * fscale, 600, Rgba::u8(253, 164, 175, 1.0), TextAlign::Center, false);
                            self.widgets.push(HitItem { rect: cp_b, action: WidgetAction::ShelfCopyFile(item.path.clone()) });
                            ry_col += 46.0;
                        }

                        if !self.clipboard.items.is_empty() && ry_col + 44.0 <= cy + ch - 2.0 {
                            let rem_h = (cy + ch - 8.0 - ry_col).clamp(44.0, 96.0);
                            let cb = RectF { x: rx_col, y: ry_col, w: rw_col, h: rem_h };
                            r.fill_rounded_rect(cb.x, cb.y, cb.w, cb.h, 12.0, Rgba::u8(33, 26, 49, 0.76));
                            r.draw_rounded_rect(cb.x, cb.y, cb.w, cb.h, 12.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.08));
                            r.draw_text("CLIPBOARD", cb.x + 10.0, cb.y + 4.0, cb.w - 20.0, 13.0, family, 8.2 * fscale, 700, Rgba::u8(216, 180, 254, 0.72), TextAlign::Left, false);
                            for (idx, txt) in self.clipboard.items.iter().take(2).enumerate() {
                                let cy_i = cb.y + 19.0 + idx as f32 * 24.0;
                                if cy_i + 20.0 > cb.y + cb.h { break; }
                                let is_copied = self.clip_copied_flash.as_ref().map(|(s, _)| s == txt).unwrap_or(false);
                                let cr_i = RectF { x: cb.x + 6.0, y: cy_i, w: cb.w - 12.0, h: 21.0 };
                                r.fill_rounded_rect(cr_i.x, cr_i.y, cr_i.w, cr_i.h, 7.0, Rgba::u8(19, 15, 30, 0.78));
                                let cp_lbl = if is_copied { tr.clip_copied } else { tr.clip_copy };
                                let cp_r = RectF { x: cr_i.x + cr_i.w - 42.0, y: cr_i.y + 2.0, w: 39.0, h: 17.0 };
                                r.fill_rounded_rect(cp_r.x, cp_r.y, cp_r.w, cp_r.h, 6.0, accent.with_alpha(0.28));
                                r.draw_text(cp_lbl, cp_r.x, cp_r.y, cp_r.w, cp_r.h, family, 8.5 * fscale, 600, Rgba::u8(253, 164, 175, 1.0), TextAlign::Center, false);
                                let prev_txt = txt.replace('\n', " ");
                                r.draw_text(&prev_txt, cr_i.x + 7.0, cr_i.y, (cp_r.x - cr_i.x - 10.0).max(30.0), cr_i.h, family, 9.5 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, 0.90), TextAlign::Left, false);
                                self.widgets.push(HitItem { rect: cr_i, action: WidgetAction::ClipboardCopy(txt.clone()) });
                            }
                        } else if self.shelf.items.is_empty() && self.clipboard.items.is_empty() && !self.color_picker_active && self.ocr_stage == 0 {
                            let emp = RectF { x: rx_col, y: ry_col, w: rw_col, h: 154.0 };
                            r.fill_rounded_rect(emp.x, emp.y, emp.w, emp.h, 16.0, Rgba::u8(33, 26, 49, 0.56));
                            r.draw_rounded_rect(emp.x, emp.y, emp.w, emp.h, 16.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.08));
                            r.draw_text(tr.shelf_empty, emp.x + 10.0, emp.y + 62.0, emp.w - 20.0, 30.0, family, 9.8 * fscale, 500, Rgba::u8(216, 180, 254, 0.65), TextAlign::Center, false);
                        }
                    } else {
                        let mut shelf_top = body_y;
                        if self.airclip_running {
                            let ac_r = RectF { x: cx + pad_x, y: shelf_top, w: row_w, h: 84.0 };
                            let prev = r.set_light_adapt(0);
                            if style == UiStyle::IndustrialTe {
                                r.fill_rounded_rect(ac_r.x, ac_r.y, ac_r.w, ac_r.h, 4.0, Rgba::u8(252, 250, 245, 0.98));
                                r.draw_rounded_rect(ac_r.x, ac_r.y, ac_r.w, ac_r.h, 4.0, 1.0, Rgba::u8(21, 22, 25, 0.25));
                            } else if style == UiStyle::VisionPearl {
                                r.fill_rounded_rect(ac_r.x, ac_r.y, ac_r.w, ac_r.h, 14.0, Rgba::new(1.0, 1.0, 1.0, 0.92));
                                r.draw_rounded_rect(ac_r.x, ac_r.y, ac_r.w, ac_r.h, 14.0, 1.0, Rgba::u8(203, 213, 225, 0.75));
                            } else {
                                r.fill_rounded_rect(ac_r.x, ac_r.y, ac_r.w, ac_r.h, 10.0, Rgba::u8(52, 211, 153, 0.11));
                                r.draw_rounded_rect(ac_r.x, ac_r.y, ac_r.w, ac_r.h, 10.0, 1.0, Rgba::u8(52, 211, 153, 0.32));
                            }

                            let qr_box = 72.0;
                            let qr_x = (ac_r.x + 6.0).round();
                            let qr_y = (ac_r.y + 6.0).round();
                            r.fill_rounded_rect(qr_x, qr_y, qr_box, qr_box, if style == UiStyle::IndustrialTe { 2.0 } else { 6.0 }, Rgba::new(1.0, 1.0, 1.0, 1.0));
                            if style == UiStyle::IndustrialTe {
                                let rc = Rgba::u8(21, 22, 25, 0.85);
                                let rl = 7.0;
                                r.draw_line(qr_x, qr_y, qr_x + rl, qr_y, 1.3, rc);
                                r.draw_line(qr_x, qr_y, qr_x, qr_y + rl, 1.3, rc);
                                r.draw_line(qr_x + qr_box - rl, qr_y, qr_x + qr_box, qr_y, 1.3, rc);
                                r.draw_line(qr_x + qr_box, qr_y, qr_x + qr_box, qr_y + rl, 1.3, rc);
                                r.draw_line(qr_x, qr_y + qr_box - rl, qr_x, qr_y + qr_box, 1.3, rc);
                                r.draw_line(qr_x, qr_y + qr_box, qr_x + rl, qr_y + qr_box, 1.3, rc);
                                r.draw_line(qr_x + qr_box - rl, qr_y + qr_box, qr_x + qr_box, qr_y + qr_box, 1.3, rc);
                                r.draw_line(qr_x + qr_box, qr_y + qr_box - rl, qr_x + qr_box, qr_y + qr_box, 1.3, rc);
                            }
                            if let Some(ref qr) = self.airclip_qr {
                                let pad_q = 5.0;
                                let cell = (qr_box - pad_q * 2.0) / (qr.size as f32);
                                let black = Rgba::new(0.04, 0.05, 0.07, 1.0);
                                for row in 0..qr.size {
                                    for col in 0..qr.size {
                                        if qr.is_dark(row, col) {
                                            r.fill_rounded_rect(qr_x + pad_q + col as f32 * cell, qr_y + pad_q + row as f32 * cell, cell + 0.15, cell + 0.15, 0.0, black);
                                        }
                                    }
                                }
                            }

                            let tx = qr_x + qr_box + 12.0;
                            let tw = (ac_r.x + ac_r.w - tx - 86.0).max(80.0);
                            let full_url = format!("{}/?pin={}", self.airclip_url, self.airclip_pin);
                            let is_url_copied = self.clip_copied_flash.as_ref().map(|(s, _)| s == &full_url).unwrap_or(false);
                            let cu_lbl = if is_url_copied { tr.clip_copied } else { tr.airclip_copy_url };

                            if style == UiStyle::IndustrialTe {
                                r.draw_text("AIRCLIP // LAN HANDOFF", tx, ac_r.y + 10.0, tw + 70.0, 14.0, "Consolas", 9.0 * fscale, 700, Rgba::u8(100, 100, 105, 0.95), TextAlign::Left, false);
                                let host_only = self.airclip_url.trim_start_matches("http://");
                                r.draw_text(host_only, tx, ac_r.y + 26.0, tw + 20.0, 18.0, "Consolas", 12.0 * fscale, 700, Rgba::u8(21, 22, 25, 0.98), TextAlign::Left, false);
                                let pin_b = format!("PIN {}", self.airclip_pin);
                                r.fill_rounded_rect(tx, ac_r.y + 49.0, 58.0, 17.0, 2.5, accent);
                                r.draw_text(&pin_b, tx, ac_r.y + 49.0, 58.0, 17.0, "Consolas", 8.8 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.99), TextAlign::Center, false);
                                r.draw_text("LOCAL MESH", tx + 65.0, ac_r.y + 49.0, 80.0, 17.0, "Consolas", 8.5 * fscale, 600, Rgba::u8(110, 110, 115, 0.9), TextAlign::Left, false);

                                let cu_r = RectF { x: ac_r.x + ac_r.w - 84.0, y: ac_r.y + 29.0, w: 74.0, h: 26.0 };
                                r.fill_rounded_rect(cu_r.x, cu_r.y, cu_r.w, cu_r.h, 3.0, Rgba::u8(21, 22, 25, 0.98));
                                let up_cu = cu_lbl.to_uppercase();
                                r.draw_text(&up_cu, cu_r.x, cu_r.y, cu_r.w, cu_r.h, "Consolas", 8.8 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.99), TextAlign::Center, false);
                                self.widgets.push(HitItem { rect: cu_r, action: WidgetAction::ClipboardCopy(full_url) });
                            } else if style == UiStyle::VisionPearl {
                                r.draw_text("AirClip · Handoff", tx, ac_r.y + 12.0, tw, 16.0, family, 11.0 * fscale, 700, Rgba::u8(15, 23, 42, 0.98), TextAlign::Left, false);
                                r.draw_text(tr.airclip_scan_hint, tx, ac_r.y + 30.0, tw + 10.0, 15.0, family, 9.6 * fscale, 500, Rgba::u8(100, 116, 139, 0.95), TextAlign::Left, false);
                                let info_line = format!("{} · PIN {}", self.airclip_url, self.airclip_pin);
                                r.draw_text(&info_line, tx, ac_r.y + 48.0, tw + 20.0, 15.0, family, 9.6 * fscale, 700, accent, TextAlign::Left, false);

                                let cu_r = RectF { x: ac_r.x + ac_r.w - 82.0, y: ac_r.y + 29.0, w: 72.0, h: 26.0 };
                                r.fill_rounded_rect(cu_r.x, cu_r.y, cu_r.w, cu_r.h, 13.0, accent);
                                r.draw_text(cu_lbl, cu_r.x, cu_r.y, cu_r.w, cu_r.h, family, 9.4 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.99), TextAlign::Center, false);
                                self.widgets.push(HitItem { rect: cu_r, action: WidgetAction::ClipboardCopy(full_url) });
                            } else {
                                draw_airclip_icon(r, tx + 5.0, ac_r.y + 14.0, Rgba::u8(52, 211, 153, 0.98));
                                r.draw_text("AirClip · Handoff", tx + 15.0, ac_r.y + 6.0, tw + 50.0, 16.0, family, 10.6 * fscale, 700, Rgba::u8(167, 243, 208, 1.0), TextAlign::Left, crisp);
                                r.draw_text(tr.airclip_scan_hint, tx, ac_r.y + 23.0, tw + 60.0, 15.0, family, 9.6 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, 0.72), TextAlign::Left, crisp);
                                let info_line = format!("{}  •  PIN {}", self.airclip_url, self.airclip_pin);
                                r.draw_text(&info_line, tx, ac_r.y + 39.0, tw + 60.0, 15.0, family, 9.6 * fscale, 600, Rgba::new(0.92, 1.0, 0.96, 0.96), TextAlign::Left, crisp);
                                let cu_w = (r.measure_text_width(cu_lbl, family, 9.2 * fscale, 600) + 16.0).max(66.0);
                                let cu_r = RectF { x: tx, y: ac_r.y + 58.0, w: cu_w, h: 20.0 };
                                r.fill_rounded_rect(cu_r.x, cu_r.y, cu_r.w, cu_r.h, 6.0, Rgba::u8(52, 211, 153, if is_url_copied { 0.38 } else { 0.22 }));
                                r.draw_text(cu_lbl, cu_r.x, cu_r.y, cu_r.w, cu_r.h, family, 9.2 * fscale, 600, Rgba::u8(167, 243, 208, 1.0), TextAlign::Center, crisp);
                                self.widgets.push(HitItem { rect: cu_r, action: WidgetAction::ClipboardCopy(full_url) });
                            }
                            r.set_light_adapt(prev);
                            shelf_top += 90.0;
                        }

                        if self.custom_qr_matrix.is_some() {
                            shelf_top = self.render_custom_qr_card(
                                r, cx + pad_x, shelf_top, row_w, style, accent, family, fscale, crisp, tr,
                            );
                        }

                        if self.shelf.items.is_empty()
                            && self.clipboard.items.is_empty()
                            && !self.color_picker_active
                            && self.ocr_stage == 0
                            && !self.qr_scan_active
                            && self.custom_qr_matrix.is_none()
                        {
                            r.draw_text(tr.shelf_empty, cx + pad_x, shelf_top + 4.0, row_w, 24.0, family, 10.5 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, 0.56), TextAlign::Center, crisp);
                        }

                        let mut list_top = shelf_top;
                        if self.ocr_stage > 0 || self.qr_scan_active {
                            let ocr_r = RectF { x: cx + pad_x, y: list_top, w: row_w, h: 28.0 };
                            r.fill_rounded_rect(ocr_r.x, ocr_r.y, ocr_r.w, ocr_r.h, 8.0, Rgba::u8(56, 189, 248, 0.16));
                            r.draw_rounded_rect(ocr_r.x, ocr_r.y, ocr_r.w, ocr_r.h, 8.0, 1.0, Rgba::u8(56, 189, 248, 0.42));
                            if self.qr_scan_active {
                                draw_qr_icon(r, ocr_r.x + 14.0, ocr_r.y + ocr_r.h * 0.5, Rgba::u8(56, 189, 248, 1.0));
                            } else {
                                draw_ocr_icon(r, ocr_r.x + 14.0, ocr_r.y + ocr_r.h * 0.5, Rgba::u8(56, 189, 248, 1.0));
                            }
                            let msg = if self.qr_scan_active || self.ocr_stage == 1 {
                                tr.ocr_step1.to_string()
                            } else if self.ocr_stage == 2 {
                                format!("{} ({}×{} px)", tr.ocr_step2, self.ocr_cur_size.0, self.ocr_cur_size.1)
                            } else {
                                tr.ocr_working.to_string()
                            };
                            r.draw_text(&msg, ocr_r.x + 26.0, ocr_r.y, ocr_r.w - 34.0, ocr_r.h, family, 9.8 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Left, crisp);
                            list_top += 34.0;
                        }

                        if !self.shelf.items.is_empty() {
                            let rr_rad = if style == UiStyle::IndustrialTe { 3.5 } else { 9.0 };
                            for (idx, item) in self.shelf.items.iter().take(3).enumerate() {
                                let ry = list_top + idx as f32 * 32.0;
                                if ry + 28.0 > cy + ch - 4.0 { break; }
                                let rr = RectF { x: cx + pad_x, y: ry, w: row_w, h: 28.0 };
                                r.fill_rounded_rect(rr.x, rr.y, rr.w, rr.h, rr_rad, Rgba::new(1.0, 1.0, 1.0, 0.07));
                                r.draw_rounded_rect(rr.x, rr.y, rr.w, rr.h, rr_rad, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.12));
                                draw_file_icon(r, rr.x + 13.0, rr.y + 14.0, accent);

                                let del_r = RectF { x: rr.x + rr.w - 24.0, y: rr.y + 4.0, w: 20.0, h: 20.0 };
                                draw_close_icon(r, del_r.x + 10.0, del_r.y + 10.0, Rgba::new(1.0, 1.0, 1.0, 0.55));
                                self.widgets.push(HitItem { rect: del_r, action: WidgetAction::ShelfRemove(idx) });

                                let open_w = (r.measure_text_width(tr.shelf_open, family, 9.2 * fscale, 600) + 12.0).max(34.0);
                                let open_r = RectF { x: del_r.x - open_w - 4.0, y: rr.y + 4.0, w: open_w, h: 20.0 };
                                let ohov = open_r.contains(self.mouse_x, self.mouse_y);
                                r.fill_rounded_rect(open_r.x, open_r.y, open_r.w, open_r.h, rr_rad.min(7.0), Rgba::new(1.0, 1.0, 1.0, if ohov { 0.18 } else { 0.10 }));
                                r.draw_text(tr.shelf_open, open_r.x, open_r.y, open_r.w, open_r.h, family, 9.2 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.90), TextAlign::Center, crisp);
                                self.widgets.push(HitItem { rect: open_r, action: WidgetAction::ShelfOpenFile(item.path.clone()) });

                                let cp_w = (r.measure_text_width(tr.shelf_copy_file, family, 9.2 * fscale, 600) + 14.0).max(54.0);
                                let cp_r = RectF { x: open_r.x - cp_w - 4.0, y: rr.y + 4.0, w: cp_w, h: 20.0 };
                                let cphov = cp_r.contains(self.mouse_x, self.mouse_y);
                                r.fill_rounded_rect(cp_r.x, cp_r.y, cp_r.w, cp_r.h, rr_rad.min(7.0), accent.with_alpha(if cphov { 0.28 } else { 0.16 }));
                                r.draw_text(tr.shelf_copy_file, cp_r.x, cp_r.y, cp_r.w, cp_r.h, family, 9.2 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Center, crisp);
                                self.widgets.push(HitItem { rect: cp_r, action: WidgetAction::ShelfCopyFile(item.path.clone()) });

                                let drag_w = (r.measure_text_width(tr.shelf_drag, family, 9.0 * fscale, 600) + 12.0).max(34.0);
                                let drag_r = RectF { x: cp_r.x - drag_w - 4.0, y: rr.y + 4.0, w: drag_w, h: 20.0 };
                                let dhov = drag_r.contains(self.mouse_x, self.mouse_y);
                                r.fill_rounded_rect(drag_r.x, drag_r.y, drag_r.w, drag_r.h, rr_rad.min(7.0), Rgba::new(1.0, 1.0, 1.0, if dhov { 0.18 } else { 0.10 }));
                                r.draw_text(tr.shelf_drag, drag_r.x, drag_r.y, drag_r.w, drag_r.h, family, 9.0 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.92), TextAlign::Center, crisp);
                                self.widgets.push(HitItem { rect: drag_r, action: WidgetAction::ShelfDragFile(item.path.clone()) });

                                let name_w = (drag_r.x - (rr.x + 26.0) - 6.0).max(40.0);
                                let label = if item.size_label.is_empty() { item.name.clone() } else { format!("{} · {}", item.name, item.size_label) };
                                r.draw_text(&label, rr.x + 26.0, rr.y, name_w, rr.h, family, 10.5 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Left, crisp);
                            }
                            list_top += self.shelf.items.len().min(3) as f32 * 32.0;
                            if !self.clipboard.items.is_empty() {
                                r.fill_rounded_rect(cx + pad_x, list_top + 3.0, row_w, 1.0, 0.5, Rgba::new(1.0, 1.0, 1.0, 0.12));
                                list_top += 8.0;
                            }
                        }

                        if self.color_picker_active {
                            let box_r = RectF { x: cx + pad_x, y: list_top, w: row_w, h: 70.0 };
                            self.render_color_picker_loupe(r, box_r, accent, family, fscale, crisp, lang, tr);
                            list_top += 76.0;
                        }

                        if !self.clipboard.items.is_empty() {
                            let rr_rad = if style == UiStyle::IndustrialTe { 3.5 } else { 8.0 };
                            for (idx, txt) in self.clipboard.items.iter().take(4).enumerate() {
                                let ry = list_top + idx as f32 * 28.0;
                                if ry + 24.0 > cy + ch - 4.0 { break; }
                                let rr = RectF { x: cx + pad_x, y: ry, w: row_w, h: 24.0 };
                                let is_copied = self.clip_copied_flash.as_ref().map(|(s, _)| s == txt).unwrap_or(false);
                                let hov = rr.contains(self.mouse_x, self.mouse_y);
                                r.fill_rounded_rect(rr.x, rr.y, rr.w, rr.h, rr_rad, if is_copied { Rgba::u8(52, 211, 153, 0.20) } else { Rgba::new(1.0, 1.0, 1.0, if hov { 0.14 } else { 0.07 }) });
                                r.draw_rounded_rect(rr.x, rr.y, rr.w, rr.h, rr_rad, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.12));
                                let del_r = RectF { x: rr.x + rr.w - 22.0, y: rr.y + 2.0, w: 20.0, h: 20.0 };
                                draw_close_icon(r, del_r.x + 10.0, del_r.y + 10.0, Rgba::new(1.0, 1.0, 1.0, 0.52));
                                self.widgets.push(HitItem { rect: del_r, action: WidgetAction::ClipboardRemove(idx) });

                                let cp_lbl = if is_copied { tr.clip_copied } else { tr.clip_copy };
                                let cp_w = (r.measure_text_width(cp_lbl, family, 9.0 * fscale, 600) + 12.0).max(42.0);
                                let cp_r = RectF { x: del_r.x - cp_w - 4.0, y: rr.y + 3.0, w: cp_w, h: 18.0 };
                                r.fill_rounded_rect(cp_r.x, cp_r.y, cp_r.w, cp_r.h, rr_rad.min(6.0), if is_copied { Rgba::u8(52, 211, 153, 0.30) } else { accent.with_alpha(if hov { 0.26 } else { 0.16 }) });
                                r.draw_text(cp_lbl, cp_r.x, cp_r.y, cp_r.w, cp_r.h, family, 9.0 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Center, crisp);
                                let preview = txt.replace('\n', " ");
                                r.draw_text(&preview, rr.x + 10.0, rr.y, (cp_r.x - rr.x - 14.0).max(50.0), rr.h, family, 10.4 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, 0.92), TextAlign::Left, crisp);
                                self.widgets.push(HitItem {
                                    rect: RectF { x: rr.x, y: rr.y, w: (del_r.x - rr.x - 2.0).max(40.0), h: rr.h },
                                    action: WidgetAction::ClipboardCopy(txt.clone()),
                                });
                            }
                        }
                    }
                }
                2 => {
                    // Tab 2: Minimalist Pomodoro Focus Timer + Caffeine Duration Controls
                    let mm = self.pomo_remaining_secs / 60;
                    let ss = self.pomo_remaining_secs % 60;
                    let time_str = if self.pomo_total_secs > 0 {
                        format!("{mm:02}:{ss:02}")
                    } else {
                        "25:00".to_string()
                    };
                    r.fill_rounded_rect(
                        cx + pad_x,
                        body_y,
                        row_w,
                        56.0,
                        12.0,
                        Rgba::new(1.0, 1.0, 1.0, 0.07),
                    );
                    r.draw_text(
                        &time_str,
                        cx + pad_x + 12.0,
                        body_y + 6.0,
                        88.0,
                        28.0,
                        family,
                        20.0 * fscale,
                        700,
                        if self.pomo_running {
                            accent
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.92)
                        },
                        TextAlign::Left,
                        crisp,
                    );
                    // Preset pills: 15m | 25m | 45m
                    let mut px = cx + pad_x + 104.0;
                    for (mins, lbl) in [(15u32, "15m"), (25, "25m"), (45, "45m")] {
                        let pr = RectF {
                            x: px,
                            y: body_y + 9.0,
                            w: 44.0,
                            h: 22.0,
                        };
                        let phov = pr.contains(self.mouse_x, self.mouse_y);
                        let is_cur = self.pomo_total_secs == mins * 60 && self.pomo_remaining_secs > 0;
                        r.fill_rounded_rect(
                            pr.x,
                            pr.y,
                            pr.w,
                            pr.h,
                            8.0,
                            if is_cur {
                                accent.with_alpha(0.28)
                            } else {
                                Rgba::new(1.0, 1.0, 1.0, if phov { 0.18 } else { 0.09 })
                            },
                        );
                        r.draw_text(
                            lbl,
                            pr.x,
                            pr.y,
                            pr.w,
                            pr.h,
                            family,
                            10.2 * fscale,
                            600,
                            Rgba::new(1.0, 1.0, 1.0, 0.94),
                            TextAlign::Center,
                            crisp,
                        );
                        self.widgets.push(HitItem {
                            rect: pr,
                            action: WidgetAction::TimerStartMins(mins),
                        });
                        px += 49.0;
                    }
                    // Pause/Resume + Reset buttons on right
                    if self.pomo_remaining_secs > 0 {
                        let rst_r = RectF {
                            x: cx + pad_x + row_w - 54.0,
                            y: body_y + 9.0,
                            w: 46.0,
                            h: 22.0,
                        };
                        let rhov = rst_r.contains(self.mouse_x, self.mouse_y);
                        r.fill_rounded_rect(
                            rst_r.x,
                            rst_r.y,
                            rst_r.w,
                            rst_r.h,
                            8.0,
                            Rgba::u8(248, 113, 113, if rhov { 0.30 } else { 0.16 }),
                        );
                        r.draw_text(
                            tr.timer_reset,
                            rst_r.x,
                            rst_r.y,
                            rst_r.w,
                            rst_r.h,
                            family,
                            9.2 * fscale,
                            600,
                            Rgba::u8(252, 165, 165, 0.96),
                            TextAlign::Center,
                            crisp,
                        );
                        self.widgets.push(HitItem {
                            rect: rst_r,
                            action: WidgetAction::TimerReset,
                        });

                        let pause_r = RectF {
                            x: rst_r.x - 62.0,
                            y: body_y + 9.0,
                            w: 58.0,
                            h: 22.0,
                        };
                        let phov = pause_r.contains(self.mouse_x, self.mouse_y);
                        r.fill_rounded_rect(
                            pause_r.x,
                            pause_r.y,
                            pause_r.w,
                            pause_r.h,
                            8.0,
                            accent.with_alpha(if phov { 0.32 } else { 0.20 }),
                        );
                        r.draw_text(
                            if self.pomo_running {
                                tr.timer_pause
                            } else {
                                tr.timer_resume
                            },
                            pause_r.x,
                            pause_r.y,
                            pause_r.w,
                            pause_r.h,
                            family,
                            9.2 * fscale,
                            600,
                            Rgba::new(0.90, 0.97, 1.0, 0.98),
                            TextAlign::Center,
                            crisp,
                        );
                        self.widgets.push(HitItem {
                            rect: pause_r,
                            action: WidgetAction::TimerTogglePause,
                        });
                    }
                    // Progress hairline inside timer card
                    let ratio = if self.pomo_total_secs > 0 {
                        1.0 - (self.pomo_remaining_secs as f32 / self.pomo_total_secs as f32)
                    } else {
                        0.0
                    };
                    r.fill_rounded_rect(
                        cx + pad_x + 12.0,
                        body_y + 42.0,
                        row_w - 24.0,
                        4.0,
                        2.0,
                        Rgba::new(1.0, 1.0, 1.0, 0.12),
                    );
                    if ratio > 0.005 {
                        r.fill_rounded_rect(
                            cx + pad_x + 12.0,
                            body_y + 42.0,
                            (row_w - 24.0) * ratio.clamp(0.0, 1.0),
                            4.0,
                            2.0,
                            accent,
                        );
                    }

                    // Caffeine quick duration bar below Pomodoro
                    let cy_caf = body_y + 64.0;
                    r.fill_rounded_rect(
                        cx + pad_x,
                        cy_caf,
                        row_w,
                        34.0,
                        10.0,
                        Rgba::new(1.0, 1.0, 1.0, 0.06),
                    );
                    let caf_amber = Rgba::u8(251, 191, 36, 1.0);
                    draw_caffeine_icon(
                        r,
                        cx + pad_x + 15.0,
                        cy_caf + 17.0,
                        if self.caffeine_active {
                            caf_amber
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.72)
                        },
                    );
                    r.draw_text(
                        tr.caffeine_label,
                        cx + pad_x + 28.0,
                        cy_caf,
                        120.0,
                        34.0,
                        family,
                        10.8 * fscale,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, 0.90),
                        TextAlign::Left,
                        crisp,
                    );
                    let opts: [(u32, &str); 4] = [
                        (0, tr.caffeine_off),
                        (30, "30m"),
                        (60, "1h"),
                        (u32::MAX, "∞"),
                    ];
                    let mut ox = cx + pad_x + row_w - 196.0;
                    for (mins, olbl) in opts {
                        let or = RectF {
                            x: ox,
                            y: cy_caf + 6.0,
                            w: 44.0,
                            h: 22.0,
                        };
                        let ohov = or.contains(self.mouse_x, self.mouse_y);
                        let is_on = if mins == 0 {
                            !self.caffeine_active
                        } else if mins == u32::MAX {
                            self.caffeine_active && self.caffeine_until.is_none()
                        } else {
                            self.caffeine_active && self.caffeine_until.is_some()
                        };
                        r.fill_rounded_rect(
                            or.x,
                            or.y,
                            or.w,
                            or.h,
                            8.0,
                            if is_on && mins > 0 {
                                caf_amber.with_alpha(0.28)
                            } else if is_on {
                                Rgba::new(1.0, 1.0, 1.0, 0.16)
                            } else {
                                Rgba::new(1.0, 1.0, 1.0, if ohov { 0.14 } else { 0.06 })
                            },
                        );
                        r.draw_text(
                            olbl,
                            or.x,
                            or.y,
                            or.w,
                            or.h,
                            family,
                            9.8 * fscale,
                            600,
                            if is_on && mins > 0 {
                                caf_amber
                            } else {
                                Rgba::new(1.0, 1.0, 1.0, 0.88)
                            },
                            TextAlign::Center,
                            crisp,
                        );
                        self.widgets.push(HitItem {
                            rect: or,
                            action: WidgetAction::SetCaffeineMins(mins),
                        });
                        ox += 48.0;
                    }
                }
                3 => {
                    // Tab 3: Quick Sticky Notes
                    let add_w = 48.0;
                    let inp_r = RectF {
                        x: cx + pad_x,
                        y: body_y,
                        w: row_w - add_w - 6.0,
                        h: 26.0,
                    };
                    let foc = self.focused_field == Some(FieldId::StickyNoteInput);
                    r.fill_rounded_rect(
                        inp_r.x,
                        inp_r.y,
                        inp_r.w,
                        inp_r.h,
                        8.0,
                        Rgba::new(0.0, 0.0, 0.0, if foc { 0.40 } else { 0.24 }),
                    );
                    r.draw_rounded_rect(
                        inp_r.x,
                        inp_r.y,
                        inp_r.w,
                        inp_r.h,
                        8.0,
                        1.0,
                        if foc {
                            accent.with_alpha(0.75)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.14)
                        },
                    );
                    let inp_txt = if foc {
                        format!("{}{}|", self.edit_buffer, self.ime_comp)
                    } else if self.note_draft.is_empty() {
                        tr.notes_ph.to_string()
                    } else {
                        self.note_draft.clone()
                    };
                    let inp_col = if !foc && self.note_draft.is_empty() {
                        Rgba::new(1.0, 1.0, 1.0, 0.42)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, 0.95)
                    };
                    r.draw_text(
                        &inp_txt,
                        inp_r.x + 9.0,
                        inp_r.y,
                        inp_r.w - 16.0,
                        inp_r.h,
                        family,
                        10.4 * fscale,
                        500,
                        inp_col,
                        TextAlign::Left,
                        crisp,
                    );
                    self.widgets.push(HitItem {
                        rect: inp_r,
                        action: WidgetAction::FocusField(FieldId::StickyNoteInput),
                    });

                    let add_r = RectF {
                        x: inp_r.x + inp_r.w + 6.0,
                        y: body_y,
                        w: add_w,
                        h: 26.0,
                    };
                    let ahov = add_r.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(
                        add_r.x,
                        add_r.y,
                        add_r.w,
                        add_r.h,
                        8.0,
                        accent.with_alpha(if ahov { 0.34 } else { 0.22 }),
                    );
                    r.draw_text(
                        tr.notes_add,
                        add_r.x,
                        add_r.y,
                        add_r.w,
                        add_r.h,
                        family,
                        10.2 * fscale,
                        600,
                        Rgba::new(0.90, 0.97, 1.0, 0.98),
                        TextAlign::Center,
                        crisp,
                    );
                    self.widgets.push(HitItem {
                        rect: add_r,
                        action: WidgetAction::NoteAdd,
                    });

                    let list_y = body_y + 32.0;
                    if self.config.sticky_notes.is_empty() {
                        r.draw_text(
                            tr.notes_empty,
                            cx + pad_x,
                            list_y,
                            row_w,
                            22.0,
                            family,
                            10.2 * fscale,
                            500,
                            Rgba::new(1.0, 1.0, 1.0, 0.50),
                            TextAlign::Center,
                            crisp,
                        );
                    } else {
                        for (idx, note) in self.config.sticky_notes.iter().take(4).enumerate() {
                            let ry = list_y + idx as f32 * 26.0;
                            if ry + 22.0 > cy + ch - 4.0 {
                                break;
                            }
                            let rr = RectF {
                                x: cx + pad_x,
                                y: ry,
                                w: row_w,
                                h: 22.0,
                            };
                            r.fill_rounded_rect(
                                rr.x,
                                rr.y,
                                rr.w,
                                rr.h,
                                7.0,
                                Rgba::new(1.0, 1.0, 1.0, 0.065),
                            );
                            r.fill_circle(rr.x + 10.0, rr.y + 11.0, 2.5, accent);
                            let del_r = RectF {
                                x: rr.x + rr.w - 22.0,
                                y: rr.y + 1.0,
                                w: 20.0,
                                h: 20.0,
                            };
                            draw_close_icon(
                                r,
                                del_r.x + 10.0,
                                del_r.y + 10.0,
                                Rgba::new(1.0, 1.0, 1.0, 0.55),
                            );
                            self.widgets.push(HitItem {
                                rect: del_r,
                                action: WidgetAction::NoteRemove(idx),
                            });
                            r.draw_text(
                                note,
                                rr.x + 20.0,
                                rr.y,
                                (del_r.x - rr.x - 24.0).max(60.0),
                                rr.h,
                                family,
                                10.4 * fscale,
                                500,
                                Rgba::new(1.0, 1.0, 1.0, 0.92),
                                TextAlign::Left,
                                crisp,
                            );
                        }
                    }
                }
                4 => {
                    self.render_lunar_calendar_drawer(
                        r,
                        cx + pad_x,
                        body_y,
                        row_w,
                        (cy + ch - 8.0 - body_y).max(120.0),
                        style,
                        accent,
                        family,
                        fscale,
                        crisp,
                        lang,
                        tr,
                    );
                }
                _ => {
                    // Tab 0: Quick Launch Apps & Links
                    let gap = 6.0;
                    let tile_w = (row_w - gap * 2.0) / 3.0;
                    let tile_h = 38.0;
                    for (i, app) in self.config.quick_apps.iter().take(9).enumerate() {
                        let col = (i % 3) as f32;
                        let row = (i / 3) as f32;
                        let tx = cx + pad_x + col * (tile_w + gap);
                        let ty = body_y + row * (tile_h + gap);
                        if ty + tile_h > cy + ch - 4.0 {
                            break;
                        }
                        let tr_rect = RectF {
                            x: tx,
                            y: ty,
                            w: tile_w,
                            h: tile_h,
                        };
                        let hov = tr_rect.contains(self.mouse_x, self.mouse_y);
                        r.fill_rounded_rect(
                            tr_rect.x,
                            tr_rect.y,
                            tr_rect.w,
                            tr_rect.h,
                            11.0,
                            Rgba::new(1.0, 1.0, 1.0, if hov { 0.16 } else { 0.08 }),
                        );
                        if let Some(Some(ref icon_art)) = self.app_icon_gpu.get(&app.target) {
                            r.draw_art_cover(icon_art, tr_rect.x + 6.0, tr_rect.y + 10.0, 18.0, 18.0, 4.5);
                        } else {
                            let ic_col = Rgba::from_hex(&app.color, 0.96);
                            draw_quick_item_icon(r, &app.icon, tr_rect.x + 15.0, tr_rect.y + 19.0, ic_col);
                        }
                        r.draw_text(
                            &app.name,
                            tr_rect.x + 28.0,
                            tr_rect.y + 5.0,
                            tr_rect.w - 34.0,
                            15.0,
                            family,
                            11.0 * fscale,
                            600,
                            Rgba::new(1.0, 1.0, 1.0, 0.95),
                            TextAlign::Left,
                            crisp,
                        );
                        let short_target = app
                            .target
                            .trim_start_matches("https://")
                            .trim_start_matches("http://");
                        r.draw_text(
                            short_target,
                            tr_rect.x + 28.0,
                            tr_rect.y + 20.0,
                            tr_rect.w - 34.0,
                            13.0,
                            family,
                            9.2 * fscale,
                            400,
                            Rgba::new(1.0, 1.0, 1.0, 0.52),
                            TextAlign::Left,
                            crisp,
                        );
                        self.widgets.push(HitItem {
                            rect: tr_rect,
                            action: WidgetAction::LaunchQuickApp(app.target.clone()),
                        });
                    }
                }
            }
        } else if self.audio_picker_open && picker_avail > 28.0 {
            r.fill_rounded_rect(
                cx + pad_x,
                picker_top,
                cw - pad_x * 2.0,
                1.0,
                0.5,
                Rgba::new(1.0, 1.0, 1.0, 0.16),
            );
            r.draw_text(
                &tr.audio_output_title.to_uppercase(),
                cx + pad_x,
                picker_top + 6.0,
                cw - pad_x * 2.0,
                16.0,
                family,
                10.0 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 0.56),
                TextAlign::Left,
                crisp,
            );

            let list_y = picker_top + 26.0;
            let list_h = (cy + ch - 10.0 - list_y).max(1.0);
            let row_w = cw - pad_x * 2.0;
            let row_h = 30.0;
            let row_gap = 4.0;

            let mixer_h = if !self.app_audio_sessions.is_empty() {
                24.0 + self.app_audio_sessions.len() as f32 * 28.0
            } else {
                0.0
            };
            let total_h =
                (self.audio_devices.len().max(1) as f32) * (row_h + row_gap) - row_gap + mixer_h;
            self.picker_max_scroll = (total_h - list_h).max(0.0);
            self.picker_scroll_y = self.picker_scroll_y.clamp(0.0, self.picker_max_scroll);

            r.push_rect_clip(cx + pad_x - 2.0, list_y, row_w + 4.0, list_h);
            if self.audio_devices.is_empty() {
                r.draw_text(
                    tr.audio_no_devices,
                    cx + pad_x,
                    list_y,
                    row_w,
                    row_h,
                    family,
                    11.5 * fscale,
                    base_w,
                    Rgba::new(1.0, 1.0, 1.0, 0.62),
                    TextAlign::Center,
                    crisp,
                );
            } else {
                let mut ry = list_y - self.picker_scroll_y;
                for i in 0..self.audio_devices.len() {
                    let row_rect = RectF {
                        x: cx + pad_x,
                        y: ry,
                        w: row_w,
                        h: row_h,
                    };
                    if row_rect.y + row_rect.h > list_y && row_rect.y < list_y + list_h {
                        let hov = row_rect.contains(self.mouse_x, self.mouse_y);
                        let is_def = self.audio_devices[i].is_default;
                        let is_hp = self.audio_devices[i].is_headphone;
                        r.draw_glass_pill_btn(
                            row_rect.x,
                            row_rect.y,
                            row_rect.w,
                            row_rect.h,
                            10.0,
                            hov,
                            is_def,
                            accent,
                        );
                        let icon_col = if is_def {
                            accent
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.80)
                        };
                        if is_hp {
                            draw_headphone_icon(
                                r,
                                row_rect.x + 15.0,
                                row_rect.y + row_rect.h * 0.5,
                                icon_col,
                            );
                        } else {
                            draw_speaker_output_icon(
                                r,
                                row_rect.x + 15.0,
                                row_rect.y + row_rect.h * 0.5,
                                icon_col,
                            );
                        }
                        r.draw_text(
                            &self.audio_devices[i].name,
                            row_rect.x + 30.0,
                            row_rect.y,
                            (row_rect.w - 56.0).max(40.0),
                            row_rect.h,
                            family,
                            11.5 * fscale,
                            if is_def { 600 } else { base_w },
                            Rgba::new(1.0, 1.0, 1.0, if is_def { 0.98 } else { 0.86 }),
                            TextAlign::Left,
                            crisp,
                        );
                        if is_def {
                            draw_check_icon(
                                r,
                                row_rect.x + row_rect.w - 15.0,
                                row_rect.y + row_rect.h * 0.5,
                                accent,
                            );
                        }
                        self.widgets.push(HitItem {
                            rect: row_rect,
                            action: WidgetAction::SelectAudioDevice(
                                self.audio_devices[i].id.clone(),
                            ),
                        });
                    }
                    ry += row_h + row_gap;
                }
                // Per-App Volume Mixer (IAudioSessionManager2 + ISimpleAudioVolume)
                if !self.app_audio_sessions.is_empty() {
                    ry += 4.0;
                    if ry + 16.0 > list_y && ry < list_y + list_h {
                        r.draw_text(
                            tr.mixer_title,
                            cx + pad_x + 2.0,
                            ry,
                            row_w,
                            16.0,
                            family,
                            9.4 * fscale,
                            700,
                            Rgba::new(1.0, 1.0, 1.0, 0.54),
                            TextAlign::Left,
                            crisp,
                        );
                    }
                    ry += 20.0;
                    let apps = self.app_audio_sessions.clone();
                    for app in apps {
                        let arow = RectF {
                            x: cx + pad_x,
                            y: ry,
                            w: row_w,
                            h: 24.0,
                        };
                        if arow.y + arow.h > list_y && arow.y < list_y + list_h {
                            r.fill_rounded_rect(
                                arow.x,
                                arow.y,
                                arow.w,
                                arow.h,
                                8.0,
                                Rgba::new(1.0, 1.0, 1.0, 0.065),
                            );
                            let m_btn = RectF {
                                x: arow.x + 2.0,
                                y: arow.y + 2.0,
                                w: 22.0,
                                h: 20.0,
                            };
                            draw_volume_icon(
                                r,
                                m_btn.x + 11.0,
                                m_btn.y + 10.0,
                                app.muted || app.level == 0,
                                if app.muted {
                                    Rgba::u8(248, 113, 113, 0.92)
                                } else {
                                    accent
                                },
                            );
                            self.widgets.push(HitItem {
                                rect: m_btn,
                                action: WidgetAction::ToggleAppMute(app.pid),
                            });
                            r.draw_text(
                                &app.name,
                                arow.x + 26.0,
                                arow.y,
                                108.0,
                                arow.h,
                                family,
                                10.4 * fscale,
                                600,
                                Rgba::new(1.0, 1.0, 1.0, 0.92),
                                TextAlign::Left,
                                crisp,
                            );
                            let sl_r = RectF {
                                x: arow.x + 140.0,
                                y: arow.y + 4.0,
                                w: (arow.w - 184.0).max(60.0),
                                h: 16.0,
                            };
                            let fill_ratio = if app.muted {
                                0.0
                            } else {
                                (app.level as f32 / 100.0).clamp(0.0, 1.0)
                            };
                            r.fill_rounded_rect(
                                sl_r.x,
                                sl_r.y + 6.0,
                                sl_r.w,
                                4.0,
                                2.0,
                                Rgba::new(1.0, 1.0, 1.0, 0.16),
                            );
                            if fill_ratio > 0.01 {
                                r.fill_rounded_rect(
                                    sl_r.x,
                                    sl_r.y + 6.0,
                                    sl_r.w * fill_ratio,
                                    4.0,
                                    2.0,
                                    accent,
                                );
                            }
                            r.fill_circle(
                                sl_r.x + sl_r.w * fill_ratio,
                                sl_r.y + 8.0,
                                4.5,
                                Rgba::new(1.0, 1.0, 1.0, 0.96),
                            );
                            self.widgets.push(HitItem {
                                rect: sl_r,
                                action: WidgetAction::DragSlider {
                                    id: SliderId::AppVolume(app.pid),
                                    min: 0.0,
                                    max: 100.0,
                                },
                            });
                            let pct = format!("{}%", if app.muted { 0 } else { app.level });
                            r.draw_text(
                                &pct,
                                sl_r.x + sl_r.w + 6.0,
                                arow.y,
                                34.0,
                                arow.h,
                                family,
                                9.8 * fscale,
                                600,
                                Rgba::new(1.0, 1.0, 1.0, 0.72),
                                TextAlign::Right,
                                crisp,
                            );
                        }
                        ry += 28.0;
                    }
                }
            }
            r.pop_rect_clip();
        }

        // Floating Liquid Glass hover tooltip rendered cleanly on top of Expanded Island
        let resolved_tip: Option<(&str, RectF)> = hover_tip_owned
            .as_ref()
            .map(|(s, rc)| (s.as_str(), *rc))
            .or(hover_tip);
        if let Some((tip_text, anchor)) = resolved_tip {
            let prev_tip = r.set_light_adapt(0);
            let tip_h = 20.0;
            let tip_w = (r.measure_text_width(tip_text, family, 9.4 * fscale, 600) + 14.0)
                .clamp(48.0, cw - 16.0);
            let mut tip_x = (anchor.x + anchor.w * 0.5 - tip_w * 0.5).round();
            tip_x = tip_x.clamp(cx + 8.0, cx + cw - tip_w - 8.0);
            let mut tip_y = (anchor.y + anchor.h + 5.0).round();
            if tip_y + tip_h > cy + ch - 4.0 {
                tip_y = (anchor.y - tip_h - 5.0).max(cy + 4.0).round();
            }
            r.fill_rounded_rect(
                tip_x,
                tip_y,
                tip_w,
                tip_h,
                7.0,
                Rgba::new(0.06, 0.08, 0.11, 0.94),
            );
            r.draw_rounded_rect(
                tip_x,
                tip_y,
                tip_w,
                tip_h,
                7.0,
                1.0,
                Rgba::new(1.0, 1.0, 1.0, 0.22),
            );
            r.draw_text(
                tip_text,
                tip_x,
                tip_y,
                tip_w,
                tip_h,
                family,
                9.4 * fscale,
                600,
                Rgba::new(0.96, 0.98, 1.0, 0.98),
                TextAlign::Center,
                false,
            );
            r.set_light_adapt(prev_tip);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_quick_command_bar(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: f32,
        w: f32,
        accent: Rgba,
        family: &str,
        fscale: f32,
        crisp: bool,
        lang: Lang,
        tr: &i18n::Strings,
    ) {
        use crate::services::power_suite::{format_hotkey_label, QuickCommandIntent};
        let style = self.ui_style();
        let prev_la = r.set_light_adapt(0);
        let rad: f32 = if style == UiStyle::IndustrialTe { 4.5 } else { 11.0 };
        let suggestions = self.current_quick_suggestions();
        let n_rows = suggestions.len().clamp(1, 4);
        let panel_h = 36.0 + (n_rows as f32) * 26.0;

        // High-contrast dark obsidian command deck so text is 100% legible on Pearl Bento & TE Industrial too
        r.fill_rounded_rect(x, y + 2.0, w, panel_h, rad + 2.0, Rgba::u8(11, 16, 28, 0.92));
        r.draw_rounded_rect(
            x,
            y + 2.0,
            w,
            panel_h,
            rad + 2.0,
            1.1,
            accent.with_alpha(0.42),
        );

        let top_y = y + 7.0;
        let close_r = RectF {
            x: x + w - 28.0,
            y: top_y + 1.0,
            w: 22.0,
            h: 22.0,
        };
        let run_r = RectF {
            x: close_r.x - 54.0,
            y: top_y,
            w: 50.0,
            h: 24.0,
        };
        let inp_r = RectF {
            x: x + 6.0,
            y: top_y - 1.0,
            w: (run_r.x - (x + 6.0) - 6.0).max(120.0),
            h: 26.0,
        };
        let foc = self.focused_field == Some(FieldId::QuickCommandInput);
        r.fill_rounded_rect(
            inp_r.x,
            inp_r.y,
            inp_r.w,
            inp_r.h,
            rad.min(9.0),
            Rgba::u8(5, 9, 18, if foc { 0.85 } else { 0.62 }),
        );
        r.draw_rounded_rect(
            inp_r.x,
            inp_r.y,
            inp_r.w,
            inp_r.h,
            rad.min(9.0),
            1.1,
            if foc {
                accent.with_alpha(0.92)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.18)
            },
        );
        draw_command_icon(r, inp_r.x + 13.0, inp_r.y + 13.0, accent);

        let hk_txt = format_hotkey_label(self.config.quick_cmd_mods, self.config.quick_cmd_vk);
        let hk_w = (r.measure_text_width(&hk_txt, "Consolas", 8.5 * fscale, 700) + 12.0).clamp(44.0, 92.0);
        let hk_r = RectF {
            x: inp_r.x + inp_r.w - hk_w - 4.0,
            y: inp_r.y + 4.0,
            w: hk_w,
            h: 18.0,
        };
        r.fill_rounded_rect(hk_r.x, hk_r.y, hk_r.w, hk_r.h, 5.5, Rgba::new(1.0, 1.0, 1.0, 0.08));
        r.draw_text(
            &hk_txt,
            hk_r.x,
            hk_r.y,
            hk_r.w,
            hk_r.h,
            "Consolas",
            8.4 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.62),
            TextAlign::Center,
            false,
        );

        let cur_query = self.current_quick_query();
        let disp_txt = if foc {
            if cur_query.is_empty() {
                format!("|  {}", tr.qcmd_ph)
            } else {
                format!("{cur_query}|")
            }
        } else if cur_query.is_empty() {
            tr.qcmd_ph.to_string()
        } else {
            cur_query.clone()
        };
        r.draw_text(
            &disp_txt,
            inp_r.x + 25.0,
            inp_r.y,
            (inp_r.w - hk_w - 34.0).max(60.0),
            inp_r.h,
            family,
            10.5 * fscale,
            if cur_query.is_empty() { 500 } else { 600 },
            if cur_query.is_empty() {
                Rgba::new(1.0, 1.0, 1.0, 0.52)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.98)
            },
            TextAlign::Left,
            crisp,
        );
        self.widgets.push(HitItem {
            rect: inp_r,
            action: WidgetAction::FocusField(FieldId::QuickCommandInput),
        });

        let rhov = run_r.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            run_r.x,
            run_r.y,
            run_r.w,
            run_r.h,
            rad.min(8.0),
            accent.with_alpha(if rhov { 0.85 } else { 0.35 }),
        );
        r.draw_text(
            "Enter",
            run_r.x,
            run_r.y,
            run_r.w,
            run_r.h,
            family,
            9.5 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.98),
            TextAlign::Center,
            crisp,
        );
        self.widgets.push(HitItem {
            rect: run_r,
            action: WidgetAction::ExecQuickCommand,
        });

        let chov = close_r.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            close_r.x,
            close_r.y,
            close_r.w,
            close_r.h,
            rad.min(8.0),
            Rgba::new(1.0, 1.0, 1.0, if chov { 0.22 } else { 0.10 }),
        );
        draw_close_icon(
            r,
            close_r.x + 11.0,
            close_r.y + 11.0,
            Rgba::new(1.0, 1.0, 1.0, 0.88),
        );
        self.widgets.push(HitItem {
            rect: close_r,
            action: WidgetAction::CloseQuickCommand,
        });

        let sel_idx = self.quick_cmd_sel.min(suggestions.len().saturating_sub(1));
        if suggestions.is_empty() {
            let res_r = RectF {
                x: x + 6.0,
                y: top_y + 28.0,
                w: w - 12.0,
                h: 24.0,
            };
            r.draw_text(
                tr.qcmd_hint_idle,
                res_r.x + 8.0,
                res_r.y,
                res_r.w - 16.0,
                res_r.h,
                family,
                9.6 * fscale,
                500,
                Rgba::new(1.0, 1.0, 1.0, 0.60),
                TextAlign::Left,
                crisp,
            );
        } else {
            for (idx, intent) in suggestions.into_iter().take(4).enumerate() {
                let row_r = RectF {
                    x: x + 6.0,
                    y: top_y + 28.0 + (idx as f32) * 26.0,
                    w: w - 12.0,
                    h: 24.0,
                };
                let is_sel = idx == sel_idx;
                let hov = row_r.contains(self.mouse_x, self.mouse_y);
                if is_sel || hov {
                    r.fill_rounded_rect(
                        row_r.x,
                        row_r.y,
                        row_r.w,
                        row_r.h,
                        rad.min(7.5),
                        if is_sel {
                            accent.with_alpha(0.24)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.09)
                        },
                    );
                    if is_sel {
                        r.draw_rounded_rect(
                            row_r.x,
                            row_r.y,
                            row_r.w,
                            row_r.h,
                            rad.min(7.5),
                            1.0,
                            accent.with_alpha(0.65),
                        );
                    }
                }

                let icx = row_r.x + 13.0;
                let icy = row_r.y + 12.0;
                let ic_col = if is_sel {
                    accent
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.78)
                };

                let (preview_txt, action_badge) = match intent {
                    QuickCommandIntent::Empty => (tr.qcmd_hint_idle.to_string(), ""),
                    QuickCommandIntent::MathResult { formatted, .. } => {
                        draw_command_icon(r, icx, icy, accent);
                        (format!("=  {formatted}"), tr.qcmd_enter_copy)
                    }
                    QuickCommandIntent::StartTimer { mins } => {
                        draw_timer_icon(r, icx, icy, ic_col);
                        let lbl = match lang {
                            Lang::Vi => format!("Pomodoro · Bắt đầu {mins} phút"),
                            Lang::Zh => format!("番茄钟 · 开始 {mins} 分钟"),
                            Lang::En => format!("Pomodoro · Start {mins} min"),
                        };
                        (lbl, tr.qcmd_enter_run)
                    }
                    QuickCommandIntent::AddNote { text } => {
                        draw_note_icon(r, icx, icy, ic_col);
                        (format!("Note · {text}"), tr.qcmd_enter_run)
                    }
                    QuickCommandIntent::MakeQr { text } => {
                        draw_qr_icon(r, icx, icy, ic_col);
                        (format!("QR · {text}"), tr.qcmd_enter_run)
                    }
                    QuickCommandIntent::SetBrightness { level } => {
                        draw_sun_brightness_icon(r, icx, icy, ic_col);
                        let lbl = match lang {
                            Lang::Vi => format!("Độ sáng màn hình · {level}%"),
                            Lang::Zh => format!("屏幕亮度 · {level}%"),
                            Lang::En => format!("Monitor Brightness · {level}%"),
                        };
                        (lbl, tr.qcmd_enter_run)
                    }
                    QuickCommandIntent::FlushDnsAndPing => {
                        draw_net_pulse_icon(r, icx, icy, ic_col);
                        (tr.flush_dns_btn.to_string(), tr.qcmd_enter_run)
                    }
                    QuickCommandIntent::OpenStudio => {
                        draw_gear_icon(r, icx, icy, ic_col);
                        (tr.studio_title.to_string(), tr.qcmd_enter_run)
                    }
                    QuickCommandIntent::RunBoost => {
                        draw_boost_icon(r, icx, icy, ic_col);
                        (tr.cleaner_sub_boost.to_string(), tr.qcmd_enter_run)
                    }
                    QuickCommandIntent::ToggleCaffeine => {
                        draw_caffeine_icon(r, icx, icy, ic_col);
                        (tr.caffeine_label.to_string(), tr.qcmd_enter_run)
                    }
                    QuickCommandIntent::SendAirClip { target_query } => {
                        draw_airclip_icon(r, icx, icy, ic_col);
                        let lbl = if target_query.is_empty() {
                            if let Some(p) = self.airclip_peers.first() {
                                format!("AirClip -> {} ({})", p.name, p.ip)
                            } else {
                                format!("AirClip · {}", tr.airclip_nearby_title)
                            }
                        } else {
                            format!("AirClip -> {target_query}")
                        };
                        (lbl, tr.qcmd_enter_run)
                    }
                    QuickCommandIntent::LaunchApp { name, target } => {
                        if let Some(Some(ref icon_art)) = self.app_icon_gpu.get(&target) {
                            r.draw_art_cover(icon_art, icx - 7.5, icy - 7.5, 15.0, 15.0, 4.0);
                        } else {
                            draw_apps_icon(r, icx, icy, ic_col);
                        }
                        let short_t = std::path::Path::new(&target)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or(&target);
                        if short_t.eq_ignore_ascii_case(&name) || target.starts_with("http") {
                            (name, tr.qcmd_enter_run)
                        } else {
                            (format!("{name}  ·  {short_t}"), tr.qcmd_enter_run)
                        }
                    }
                };

                let show_badge = (is_sel || hov) && !action_badge.is_empty();
                let badge_w = if show_badge {
                    (r.measure_text_width(action_badge, family, 8.6 * fscale, 700) + 12.0).max(58.0)
                } else {
                    0.0
                };
                r.draw_text(
                    &preview_txt,
                    row_r.x + 26.0,
                    row_r.y,
                    (row_r.w - badge_w - 34.0).max(80.0),
                    row_r.h,
                    family,
                    (if is_sel { 10.6 } else { 10.0 }) * fscale,
                    if is_sel { 700 } else { 600 },
                    if is_sel {
                        Rgba::new(1.0, 1.0, 1.0, 0.99)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, 0.84)
                    },
                    TextAlign::Left,
                    crisp,
                );
                if show_badge {
                    let br = RectF {
                        x: row_r.x + row_r.w - badge_w - 5.0,
                        y: row_r.y + 3.0,
                        w: badge_w,
                        h: 18.0,
                    };
                    r.fill_rounded_rect(br.x, br.y, br.w, br.h, 5.5, accent.with_alpha(0.32));
                    r.draw_text(
                        action_badge,
                        br.x,
                        br.y,
                        br.w,
                        br.h,
                        family,
                        8.6 * fscale,
                        700,
                        Rgba::new(1.0, 1.0, 1.0, 0.98),
                        TextAlign::Center,
                        crisp,
                    );
                }
                self.widgets.push(HitItem {
                    rect: row_r,
                    action: WidgetAction::ExecQuickCommandAt(idx),
                });
            }
        }
        r.set_light_adapt(prev_la);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_custom_qr_generator_bar(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: f32,
        w: f32,
        style: UiStyle,
        accent: Rgba,
        family: &str,
        fscale: f32,
        crisp: bool,
        tr: &i18n::Strings,
    ) -> f32 {
        let rad: f32 = if style == UiStyle::IndustrialTe { 3.5 } else { 8.0 };
        let clip_w = if !self.clipboard.items.is_empty() {
            (r.measure_text_width(tr.qr_from_clip, family, 8.8 * fscale, 600) + 12.0).max(52.0)
        } else {
            0.0
        };
        let gen_w = (r.measure_text_width(tr.qr_gen_btn, family, 9.0 * fscale, 700) + 14.0).max(54.0);
        let right_btns = gen_w + if clip_w > 0.0 { clip_w + 4.0 } else { 0.0 };
        let inp_r = RectF {
            x,
            y,
            w: (w - right_btns - 5.0).max(100.0),
            h: 24.0,
        };
        let foc = self.focused_field == Some(FieldId::CustomQrInput);
        r.fill_rounded_rect(
            inp_r.x,
            inp_r.y,
            inp_r.w,
            inp_r.h,
            rad,
            Rgba::new(0.0, 0.0, 0.0, if foc { 0.36 } else { 0.20 }),
        );
        r.draw_rounded_rect(
            inp_r.x,
            inp_r.y,
            inp_r.w,
            inp_r.h,
            rad,
            1.0,
            if foc { accent.with_alpha(0.80) } else { Rgba::new(1.0, 1.0, 1.0, 0.14) },
        );
        draw_qr_icon(r, inp_r.x + 11.0, inp_r.y + 12.0, accent.with_alpha(0.90));
        let txt = if foc {
            format!("{}{}|", self.edit_buffer, self.ime_comp)
        } else if self.custom_qr_draft.is_empty() {
            tr.qr_gen_ph.to_string()
        } else {
            self.custom_qr_draft.clone()
        };
        r.draw_text(
            &txt,
            inp_r.x + 21.0,
            inp_r.y,
            inp_r.w - 26.0,
            inp_r.h,
            family,
            9.5 * fscale,
            500,
            if !foc && self.custom_qr_draft.is_empty() {
                Rgba::new(1.0, 1.0, 1.0, 0.42)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.94)
            },
            TextAlign::Left,
            crisp,
        );
        self.widgets.push(HitItem {
            rect: inp_r,
            action: WidgetAction::FocusField(FieldId::CustomQrInput),
        });

        let mut bx = inp_r.x + inp_r.w + 5.0;
        let gen_r = RectF { x: bx, y, w: gen_w, h: 24.0 };
        let ghov = gen_r.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(gen_r.x, gen_r.y, gen_r.w, gen_r.h, rad, accent.with_alpha(if ghov { 0.34 } else { 0.22 }));
        r.draw_text(tr.qr_gen_btn, gen_r.x, gen_r.y, gen_r.w, gen_r.h, family, 9.0 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.96), TextAlign::Center, crisp);
        self.widgets.push(HitItem {
            rect: gen_r,
            action: WidgetAction::GenerateCustomQr,
        });
        bx += gen_w + 4.0;

        if clip_w > 0.0 {
            let cl_r = RectF { x: bx, y, w: clip_w, h: 24.0 };
            let chov = cl_r.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(cl_r.x, cl_r.y, cl_r.w, cl_r.h, rad, Rgba::new(1.0, 1.0, 1.0, if chov { 0.18 } else { 0.09 }));
            r.draw_text(tr.qr_from_clip, cl_r.x, cl_r.y, cl_r.w, cl_r.h, family, 8.8 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.88), TextAlign::Center, crisp);
            self.widgets.push(HitItem {
                rect: cl_r,
                action: WidgetAction::GenerateQrFromClipboard,
            });
        }
        y + 30.0
    }

    fn airclip_p2p_panel_height(&self) -> f32 {
        let mut h = 0.0;
        if self.airclip_offer.is_some() {
            h += 44.0;
        }
        if self.airclip_transfer.is_some() {
            h += 32.0;
        }
        if self.airclip_running
            || self.config.airclip_discoverable
            || !self.airclip_peers.is_empty()
            || self.airclip_manual_open
        {
            let peer_rows = self.airclip_peers.len().min(2) as f32;
            let list_h = if peer_rows > 0.0 {
                peer_rows * 27.0
            } else {
                18.0
            };
            let manual_h = if self.airclip_manual_open { 28.0 } else { 0.0 };
            h += 24.0 + list_h + manual_h + 8.0;
        }
        h
    }

    #[allow(clippy::too_many_arguments)]
    fn render_airclip_p2p_panel(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        mut y: f32,
        w: f32,
        style: UiStyle,
        accent: Rgba,
        family: &str,
        fscale: f32,
        crisp: bool,
        tr: &i18n::Strings,
    ) -> f32 {
        let rad: f32 = if style == UiStyle::IndustrialTe { 3.5 } else { 9.0 };
        let prev_adapt = r.set_light_adapt(0);
        let (card_bg, card_bd, fg_hi, fg_sub) = match style {
            UiStyle::VisionPearl => (
                Rgba::new(1.0, 1.0, 1.0, 0.90),
                Rgba::u8(203, 213, 225, 0.80),
                Rgba::u8(15, 23, 42, 0.96),
                Rgba::u8(100, 116, 139, 0.92),
            ),
            UiStyle::IndustrialTe => (
                Rgba::u8(252, 250, 245, 0.96),
                Rgba::u8(21, 22, 25, 0.28),
                Rgba::u8(21, 22, 25, 0.96),
                Rgba::u8(100, 100, 105, 0.92),
            ),
            UiStyle::AuroraVelvet => (
                Rgba::u8(33, 26, 49, 0.78),
                Rgba::u8(244, 114, 182, 0.24),
                Rgba::new(1.0, 1.0, 1.0, 0.95),
                Rgba::u8(233, 213, 255, 0.72),
            ),
            UiStyle::ClassicLiquid => (
                Rgba::u8(52, 211, 153, 0.09),
                Rgba::u8(52, 211, 153, 0.26),
                Rgba::new(1.0, 1.0, 1.0, 0.95),
                Rgba::new(1.0, 1.0, 1.0, 0.68),
            ),
        };

        // 1. Inline Incoming Offer Strip (when Island is already expanded)
        if let Some(offer) = self.airclip_offer.clone() {
            let of_r = RectF { x, y, w, h: 38.0 };
            r.fill_rounded_rect(of_r.x, of_r.y, of_r.w, of_r.h, rad, Rgba::u8(16, 185, 129, 0.22));
            r.draw_rounded_rect(of_r.x, of_r.y, of_r.w, of_r.h, rad, 1.0, Rgba::u8(52, 211, 153, 0.55));

            let b_dec = 22.0;
            let b_tr = (r.measure_text_width(tr.airclip_trust_accept, family, 8.4 * fscale, 700) + 10.0).max(42.0);
            let b_ac = (r.measure_text_width(tr.airclip_accept, family, 8.4 * fscale, 700) + 12.0).max(42.0);
            let bw_all = b_ac + b_tr + b_dec + 12.0;
            let tw = (w - bw_all - 16.0).max(80.0);

            let head = format!("{} · {}", offer.sender_name, offer.summary);
            r.draw_text(&head, of_r.x + 8.0, of_r.y + 4.0, tw, 15.0, family, 9.4 * fscale, 700, fg_hi, TextAlign::Left, crisp);
            r.draw_text(&offer.sender_ip, of_r.x + 8.0, of_r.y + 19.0, tw, 14.0, family, 8.4 * fscale, 500, fg_sub, TextAlign::Left, crisp);

            let mut bx = of_r.x + of_r.w - bw_all - 4.0;
            let by = of_r.y + 8.0;
            let ar = RectF { x: bx, y: by, w: b_ac, h: 22.0 };
            r.fill_rounded_rect(ar.x, ar.y, ar.w, ar.h, 6.0, Rgba::u8(52, 211, 153, 0.94));
            r.draw_text(tr.airclip_accept, ar.x, ar.y, ar.w, ar.h, family, 8.4 * fscale, 700, Rgba::u8(5, 32, 22, 0.98), TextAlign::Center, crisp);
            self.widgets.push(HitItem {
                rect: ar,
                action: WidgetAction::AirClipRespondOffer {
                    offer_id: offer.offer_id.clone(),
                    accept: true,
                    trust: false,
                },
            });
            bx += b_ac + 4.0;

            let tr_r = RectF { x: bx, y: by, w: b_tr, h: 22.0 };
            r.fill_rounded_rect(tr_r.x, tr_r.y, tr_r.w, tr_r.h, 6.0, accent.with_alpha(0.28));
            r.draw_text(tr.airclip_trust_accept, tr_r.x, tr_r.y, tr_r.w, tr_r.h, family, 8.4 * fscale, 700, fg_hi, TextAlign::Center, crisp);
            self.widgets.push(HitItem {
                rect: tr_r,
                action: WidgetAction::AirClipRespondOffer {
                    offer_id: offer.offer_id.clone(),
                    accept: true,
                    trust: true,
                },
            });
            bx += b_tr + 4.0;

            let dr = RectF { x: bx, y: by, w: b_dec, h: 22.0 };
            r.fill_rounded_rect(dr.x, dr.y, dr.w, dr.h, 6.0, Rgba::new(1.0, 1.0, 1.0, 0.14));
            draw_close_icon(r, dr.x + dr.w * 0.5, dr.y + dr.h * 0.5, fg_hi);
            self.widgets.push(HitItem {
                rect: dr,
                action: WidgetAction::AirClipRespondOffer {
                    offer_id: offer.offer_id,
                    accept: false,
                    trust: false,
                },
            });
            y += 44.0;
        }

        // 2. Active File Streaming Progress Strip
        if let Some(ref prog) = self.airclip_transfer {
            let pr = RectF { x, y, w, h: 26.0 };
            r.fill_rounded_rect(pr.x, pr.y, pr.w, pr.h, rad, card_bg);
            r.draw_rounded_rect(pr.x, pr.y, pr.w, pr.h, rad, 1.0, card_bd);
            let frac = if prog.total_bytes > 0 {
                (prog.sent_bytes as f32 / prog.total_bytes as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let pct = (frac * 100.0).round() as u32;
            let lbl = format!("{} -> {} ({pct}%)", prog.label, prog.peer_name);
            r.draw_text(&lbl, pr.x + 8.0, pr.y + 2.0, pr.w - 16.0, 14.0, family, 8.6 * fscale, 600, fg_hi, TextAlign::Left, crisp);
            let bar_x = pr.x + 8.0;
            let bar_w = (pr.w - 16.0).max(20.0);
            r.fill_rounded_rect(bar_x, pr.y + 18.0, bar_w, 4.0, 2.0, Rgba::new(0.5, 0.5, 0.5, 0.25));
            r.fill_rounded_rect(bar_x, pr.y + 18.0, (bar_w * frac).max(4.0), 4.0, 2.0, Rgba::u8(52, 211, 153, 0.96));
            y += 32.0;
        }

        // 3. Nearby PCs Card
        if self.airclip_running
            || self.config.airclip_discoverable
            || !self.airclip_peers.is_empty()
            || self.airclip_manual_open
        {
            let peer_count = self.airclip_peers.len().min(2);
            let list_h = if peer_count > 0 { peer_count as f32 * 27.0 } else { 18.0 };
            let manual_h = if self.airclip_manual_open { 28.0 } else { 0.0 };
            let box_h = 24.0 + list_h + manual_h + 2.0;
            let box_r = RectF { x, y, w, h: box_h };
            r.fill_rounded_rect(box_r.x, box_r.y, box_r.w, box_r.h, rad, card_bg);
            r.draw_rounded_rect(box_r.x, box_r.y, box_r.w, box_r.h, rad, 1.0, card_bd);

            // Header row: Nearby PCs title + [Sync] + [Scan] + [+ IP]
            let ip_w = (r.measure_text_width(tr.airclip_add_ip, family, 8.4 * fscale, 700) + 12.0).max(38.0);
            let sc_w = (r.measure_text_width(tr.airclip_scan_peers, family, 8.4 * fscale, 700) + 12.0).max(40.0);
            let sy_w = (r.measure_text_width(tr.airclip_sync_clip, family, 8.4 * fscale, 700) + 12.0).max(44.0);
            r.fill_circle(box_r.x + 11.0, box_r.y + 12.0, 3.0, Rgba::u8(52, 211, 153, 0.95));
            r.draw_text(
                tr.airclip_nearby_title,
                box_r.x + 19.0,
                box_r.y + 4.0,
                (box_r.w - ip_w - sc_w - sy_w - 38.0).max(60.0),
                16.0,
                family,
                9.2 * fscale,
                700,
                fg_hi,
                TextAlign::Left,
                crisp,
            );

            let sy_r = RectF {
                x: box_r.x + box_r.w - ip_w - sc_w - sy_w - 14.0,
                y: box_r.y + 4.0,
                w: sy_w,
                h: 16.0,
            };
            let sy_on = self.config.airclip_auto_clip_sync;
            let syhov = sy_r.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                sy_r.x,
                sy_r.y,
                sy_r.w,
                sy_r.h,
                5.0,
                if sy_on {
                    Rgba::u8(52, 211, 153, if syhov { 0.96 } else { 0.84 })
                } else {
                    Rgba::new(0.5, 0.5, 0.5, if syhov { 0.28 } else { 0.14 })
                },
            );
            r.draw_text(
                tr.airclip_sync_clip,
                sy_r.x,
                sy_r.y,
                sy_r.w,
                sy_r.h,
                family,
                8.3 * fscale,
                700,
                if sy_on { Rgba::u8(5, 32, 22, 0.98) } else { fg_sub },
                TextAlign::Center,
                crisp,
            );
            self.widgets.push(HitItem { rect: sy_r, action: WidgetAction::ToggleAirClipAutoSync });

            let sc_r = RectF {
                x: box_r.x + box_r.w - ip_w - sc_w - 10.0,
                y: box_r.y + 4.0,
                w: sc_w,
                h: 16.0,
            };
            let schov = sc_r.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(sc_r.x, sc_r.y, sc_r.w, sc_r.h, 5.0, accent.with_alpha(if schov { 0.30 } else { 0.18 }));
            r.draw_text(tr.airclip_scan_peers, sc_r.x, sc_r.y, sc_r.w, sc_r.h, family, 8.4 * fscale, 700, fg_hi, TextAlign::Center, crisp);
            self.widgets.push(HitItem { rect: sc_r, action: WidgetAction::AirClipScanPeers });

            let ip_r = RectF {
                x: box_r.x + box_r.w - ip_w - 6.0,
                y: box_r.y + 4.0,
                w: ip_w,
                h: 16.0,
            };
            let iphov = ip_r.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                ip_r.x,
                ip_r.y,
                ip_r.w,
                ip_r.h,
                5.0,
                if self.airclip_manual_open {
                    Rgba::u8(52, 211, 153, 0.36)
                } else {
                    Rgba::new(0.5, 0.5, 0.5, if iphov { 0.28 } else { 0.16 })
                },
            );
            r.draw_text(tr.airclip_add_ip, ip_r.x, ip_r.y, ip_r.w, ip_r.h, family, 8.4 * fscale, 700, fg_hi, TextAlign::Center, crisp);
            self.widgets.push(HitItem { rect: ip_r, action: WidgetAction::AirClipToggleManual });

            let mut cur_y = box_r.y + 23.0;
            if self.airclip_manual_open {
                let pair_w = (r.measure_text_width(tr.airclip_pair_btn, family, 8.5 * fscale, 700) + 12.0).max(48.0);
                let inp_r = RectF {
                    x: box_r.x + 6.0,
                    y: cur_y,
                    w: (box_r.w - pair_w - 17.0).max(80.0),
                    h: 22.0,
                };
                let foc = self.focused_field == Some(FieldId::AirClipManualHost);
                r.fill_rounded_rect(inp_r.x, inp_r.y, inp_r.w, inp_r.h, 6.0, Rgba::new(0.0, 0.0, 0.0, if foc { 0.34 } else { 0.18 }));
                r.draw_rounded_rect(inp_r.x, inp_r.y, inp_r.w, inp_r.h, 6.0, 1.0, if foc { accent.with_alpha(0.82) } else { card_bd });
                let txt = if foc {
                    format!("{}{}|", self.edit_buffer, self.ime_comp)
                } else if self.airclip_manual_draft.is_empty() {
                    tr.airclip_manual_ph.to_string()
                } else {
                    self.airclip_manual_draft.clone()
                };
                r.draw_text(
                    &txt,
                    inp_r.x + 7.0,
                    inp_r.y,
                    inp_r.w - 12.0,
                    inp_r.h,
                    family,
                    8.6 * fscale,
                    500,
                    if !foc && self.airclip_manual_draft.is_empty() { fg_sub } else { fg_hi },
                    TextAlign::Left,
                    crisp,
                );
                self.widgets.push(HitItem {
                    rect: inp_r,
                    action: WidgetAction::FocusField(FieldId::AirClipManualHost),
                });

                let pr = RectF {
                    x: inp_r.x + inp_r.w + 5.0,
                    y: cur_y,
                    w: pair_w,
                    h: 22.0,
                };
                r.fill_rounded_rect(pr.x, pr.y, pr.w, pr.h, 6.0, Rgba::u8(52, 211, 153, 0.90));
                r.draw_text(tr.airclip_pair_btn, pr.x, pr.y, pr.w, pr.h, family, 8.5 * fscale, 700, Rgba::u8(5, 32, 22, 0.98), TextAlign::Center, crisp);
                self.widgets.push(HitItem { rect: pr, action: WidgetAction::AirClipPairManual });
                cur_y += 27.0;
            }

            if peer_count == 0 {
                r.draw_text(
                    tr.airclip_nearby_empty,
                    box_r.x + 8.0,
                    cur_y,
                    box_r.w - 16.0,
                    16.0,
                    family,
                    8.6 * fscale,
                    500,
                    fg_sub,
                    TextAlign::Left,
                    crisp,
                );
            } else {
                let shelf_cnt = self.shelf.items.len();
                let peers_snap: Vec<NearbyPeer> = self.airclip_peers.iter().take(2).cloned().collect();
                for peer in peers_snap {
                    let row_r = RectF {
                        x: box_r.x + 6.0,
                        y: cur_y,
                        w: box_r.w - 12.0,
                        h: 23.0,
                    };
                    r.fill_rounded_rect(row_r.x, row_r.y, row_r.w, row_r.h, 6.5, Rgba::new(0.5, 0.5, 0.5, 0.12));

                    let file_lbl = if shelf_cnt > 0 {
                        format!("{} ({shelf_cnt})", tr.airclip_send_shelf)
                    } else {
                        tr.airclip_send_shelf.to_string()
                    };
                    let clip_w = (r.measure_text_width(tr.airclip_send_clip, family, 8.4 * fscale, 700) + 12.0).max(40.0);
                    let file_w = (r.measure_text_width(&file_lbl, family, 8.4 * fscale, 700) + 12.0).max(46.0);

                    let dot_col = if peer.trusted {
                        Rgba::u8(250, 204, 21, 0.98)
                    } else {
                        Rgba::u8(52, 211, 153, 0.96)
                    };
                    r.fill_circle(row_r.x + 9.0, row_r.y + 11.5, 3.0, dot_col);
                    let p_txt = format!("{}  ·  {}", peer.name, peer.ip);
                    r.draw_text(
                        &p_txt,
                        row_r.x + 17.0,
                        row_r.y,
                        (row_r.w - clip_w - file_w - 28.0).max(60.0),
                        row_r.h,
                        family,
                        8.8 * fscale,
                        600,
                        fg_hi,
                        TextAlign::Left,
                        crisp,
                    );

                    let cl_r = RectF {
                        x: row_r.x + row_r.w - clip_w - file_w - 8.0,
                        y: row_r.y + 3.0,
                        w: clip_w,
                        h: 17.0,
                    };
                    let chov = cl_r.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(cl_r.x, cl_r.y, cl_r.w, cl_r.h, 5.0, Rgba::u8(52, 211, 153, if chov { 0.95 } else { 0.80 }));
                    r.draw_text(tr.airclip_send_clip, cl_r.x, cl_r.y, cl_r.w, cl_r.h, family, 8.3 * fscale, 700, Rgba::u8(5, 32, 22, 0.98), TextAlign::Center, crisp);
                    self.widgets.push(HitItem {
                        rect: cl_r,
                        action: WidgetAction::AirClipSendClipboard(peer.device_id.clone()),
                    });

                    let fl_r = RectF {
                        x: row_r.x + row_r.w - file_w - 4.0,
                        y: row_r.y + 3.0,
                        w: file_w,
                        h: 17.0,
                    };
                    let fhov = fl_r.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(
                        fl_r.x,
                        fl_r.y,
                        fl_r.w,
                        fl_r.h,
                        5.0,
                        if shelf_cnt > 0 {
                            accent.with_alpha(if fhov { 0.42 } else { 0.28 })
                        } else {
                            Rgba::new(0.5, 0.5, 0.5, 0.14)
                        },
                    );
                    r.draw_text(
                        &file_lbl,
                        fl_r.x,
                        fl_r.y,
                        fl_r.w,
                        fl_r.h,
                        family,
                        8.3 * fscale,
                        700,
                        if shelf_cnt > 0 { fg_hi } else { fg_sub },
                        TextAlign::Center,
                        crisp,
                    );
                    if shelf_cnt > 0 {
                        self.widgets.push(HitItem {
                            rect: fl_r,
                            action: WidgetAction::AirClipSendShelf(peer.device_id),
                        });
                    }
                    cur_y += 27.0;
                }
            }
            y += box_h + 6.0;
        }

        r.set_light_adapt(prev_adapt);
        y
    }

    #[allow(clippy::too_many_arguments)]
    fn render_custom_qr_card(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: f32,
        w: f32,
        style: UiStyle,
        accent: Rgba,
        family: &str,
        fscale: f32,
        crisp: bool,
        tr: &i18n::Strings,
    ) -> f32 {
        let Some(ref qr) = self.custom_qr_matrix else {
            return y;
        };
        let card_h = 82.0;
        let rad: f32 = if style == UiStyle::IndustrialTe { 4.0 } else { 11.0 };
        r.fill_rounded_rect(x, y, w, card_h, rad, accent.with_alpha(0.11));
        r.draw_rounded_rect(x, y, w, card_h, rad, 1.0, accent.with_alpha(0.35));

        let prev = r.set_light_adapt(0);
        let qr_box = 70.0;
        let qr_x = (x + 6.0).round();
        let qr_y = (y + 6.0).round();
        r.fill_rounded_rect(qr_x, qr_y, qr_box, qr_box, 5.0, Rgba::new(1.0, 1.0, 1.0, 1.0));
        let pad_q = 4.5;
        let cell = (qr_box - pad_q * 2.0) / (qr.size as f32);
        let dark_col = Rgba::u8(15, 23, 42, 1.0);
        for row in 0..qr.size {
            for col in 0..qr.size {
                if qr.is_dark(row, col) {
                    r.fill_rounded_rect(
                        qr_x + pad_q + col as f32 * cell,
                        qr_y + pad_q + row as f32 * cell,
                        cell + 0.15,
                        cell + 0.15,
                        0.0,
                        dark_col,
                    );
                }
            }
        }
        r.set_light_adapt(prev);

        let tx = qr_x + qr_box + 10.0;
        let close_r = RectF {
            x: x + w - 24.0,
            y: y + 5.0,
            w: 19.0,
            h: 19.0,
        };
        draw_close_icon(r, close_r.x + 9.5, close_r.y + 9.5, Rgba::new(1.0, 1.0, 1.0, 0.68));
        self.widgets.push(HitItem {
            rect: close_r,
            action: WidgetAction::ClearCustomQr,
        });

        let tw = (close_r.x - tx - 6.0).max(60.0);
        r.draw_text(tr.qr_custom_title, tx, y + 7.0, tw, 15.0, family, 10.2 * fscale, 700, accent, TextAlign::Left, crisp);
        let clean_txt = self.custom_qr_text.replace('\n', " ");
        r.draw_text(&clean_txt, tx, y + 25.0, tw + 18.0, 16.0, family, 9.6 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, 0.90), TextAlign::Left, crisp);

        let is_copied = self.clip_copied_flash.as_ref().map(|(s, _)| s == &self.custom_qr_text).unwrap_or(false);
        let cp_lbl = if is_copied { tr.clip_copied } else { tr.clip_copy };
        let cp_r = RectF { x: tx, y: y + 52.0, w: 66.0, h: 20.0 };
        r.fill_rounded_rect(cp_r.x, cp_r.y, cp_r.w, cp_r.h, 6.0, accent.with_alpha(0.24));
        r.draw_text(cp_lbl, cp_r.x, cp_r.y, cp_r.w, cp_r.h, family, 9.0 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Center, crisp);
        self.widgets.push(HitItem {
            rect: cp_r,
            action: WidgetAction::ClipboardCopy(self.custom_qr_text.clone()),
        });

        y + card_h + 6.0
    }

    fn ensure_calendar_initialized(&mut self) {
        let (ty, tm, td) = local_today_ymd();
        if self.cal_view_year <= 0 || !(1..=12).contains(&self.cal_view_month) {
            self.cal_view_year = ty;
            self.cal_view_month = tm;
        }
        if self.cal_sel_year <= 0
            || !(1..=12).contains(&self.cal_sel_month)
            || self.cal_sel_day == 0
        {
            self.cal_sel_year = ty;
            self.cal_sel_month = tm;
            self.cal_sel_day = td;
        }
    }

    fn step_calendar_month(&mut self, delta_months: i32) {
        self.ensure_calendar_initialized();
        let total = self.cal_view_year * 12 + (self.cal_view_month as i32 - 1) + delta_months;
        let ny = total.div_euclid(12).clamp(1901, 2100);
        let nm = (total.rem_euclid(12) + 1) as u32;
        self.cal_view_year = ny;
        self.cal_view_month = nm;
        let max_d = crate::services::power_suite::days_in_solar_month(ny, nm);
        self.cal_sel_year = ny;
        self.cal_sel_month = nm;
        self.cal_sel_day = self.cal_sel_day.clamp(1, max_d);
    }

    fn submit_dday_draft(&mut self, effects: &mut Vec<UiEffect>) {
        self.ensure_calendar_initialized();
        if self.focused_field == Some(FieldId::DDayInput) {
            self.dday_draft = format!("{}{}", self.edit_buffer, self.ime_comp)
                .trim()
                .to_string();
            self.edit_buffer.clear();
            self.ime_comp.clear();
            self.focused_field = None;
            effects.push(UiEffect::SetFocusable(false));
        }
        let (ty, tm, td) = local_today_ymd();
        let mut draft = self.dday_draft.trim().to_string();
        // Convenience: if input is empty and the selected day is a holiday, 1-click `+` pins that holiday!
        if draft.is_empty() {
            let lun = crate::services::power_suite::solar_to_lunar_vn(
                self.cal_sel_day,
                self.cal_sel_month,
                self.cal_sel_year,
            );
            if let Some(hol) = crate::services::power_suite::calendar_holiday_label(
                self.cal_sel_day,
                self.cal_sel_month,
                lun.day,
                lun.month,
                &self.config.language,
            ) {
                draft = hol.to_string();
            }
        }
        if let Some(ev) = crate::services::power_suite::parse_dday_for_selected_date(
            &draft,
            self.cal_sel_year,
            self.cal_sel_month,
            self.cal_sel_day,
            ty,
            tm,
            td,
        ) {
            // Update view & selection to the newly added event's date so user sees the amber dot immediately!
            self.cal_view_year = ev.year;
            self.cal_view_month = ev.month;
            self.cal_sel_year = ev.year;
            self.cal_sel_month = ev.month;
            self.cal_sel_day = ev.day;
            self.config.dday_events.insert(0, ev);
            self.config.dday_events.truncate(8);
            self.dday_draft.clear();
            effects.push(UiEffect::PlaySound(SystemSound::Pick));
            effects.push(UiEffect::SaveConfig);
            self.dirty = true;
        }
    }

    fn format_selected_calendar_date_clipboard(&mut self) -> String {
        use crate::services::power_suite::{
            calendar_holiday_label, solar_to_lunar_vn, vietnamese_can_chi_day,
            vietnamese_can_chi_month, vietnamese_can_chi_year, weekday_mon0,
        };
        self.ensure_calendar_initialized();
        let (sy, sm, sd) = (self.cal_sel_year, self.cal_sel_month, self.cal_sel_day);
        let lun = solar_to_lunar_vn(sd, sm, sy);
        let cc_d = vietnamese_can_chi_day(sd, sm, sy);
        let cc_m = vietnamese_can_chi_month(lun.month, lun.year);
        let cc_y = vietnamese_can_chi_year(lun.year);
        let wd = weekday_mon0(sd, sm, sy);
        let lang = Lang::from_code(&self.config.language);
        let mut s = match lang {
            Lang::Vi => {
                let w_vi = ["Thứ Hai", "Thứ Ba", "Thứ Tư", "Thứ Năm", "Thứ Sáu", "Thứ Bảy", "Chủ Nhật"][wd.min(6)];
                format!(
                    "{w_vi}, {sd:02}/{sm:02}/{sy} (Âm lịch: {:02}/{:02}{} năm {cc_y} · Ngày {cc_d} · Tháng {cc_m})",
                    lun.day,
                    lun.month,
                    if lun.leap { " nhuận" } else { "" }
                )
            }
            Lang::Zh => {
                let w_zh = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"][wd.min(6)];
                format!(
                    "{sy}-{sm:02}-{sd:02} {w_zh} (农历 {:02}/{:02}{} · {cc_y}年)",
                    lun.day,
                    lun.month,
                    if lun.leap { "闰" } else { "" }
                )
            }
            Lang::En => {
                let w_en = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][wd.min(6)];
                format!(
                    "{w_en}, {sd:02}/{sm:02}/{sy} (Lunar {:02}/{:02}{} · {cc_y} · Day {cc_d})",
                    lun.day,
                    lun.month,
                    if lun.leap { "+" } else { "" }
                )
            }
        };
        if let Some(hol) = calendar_holiday_label(sd, sm, lun.day, lun.month, &self.config.language) {
            s.push_str(" — ");
            s.push_str(hol);
        }
        s
    }

    #[allow(clippy::too_many_arguments)]
    fn render_lunar_calendar_drawer(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        style: UiStyle,
        accent: Rgba,
        family: &str,
        fscale: f32,
        crisp: bool,
        lang: Lang,
        tr: &i18n::Strings,
    ) {
        use crate::services::power_suite::{
            build_month_grid, calendar_holiday_label, days_in_solar_month, jd_from_date,
            solar_to_lunar_vn, vietnamese_can_chi_day, vietnamese_can_chi_month,
            vietnamese_can_chi_year, weekday_mon0,
        };
        self.ensure_calendar_initialized();
        let (ty, tm, td) = local_today_ymd();
        let vy = self.cal_view_year;
        let vm = self.cal_view_month;
        let sy = self.cal_sel_year;
        let sm = self.cal_sel_month;
        let sd = self.cal_sel_day.clamp(1, days_in_solar_month(sy, sm));

        let is_light_shell = matches!(style, UiStyle::VisionPearl | UiStyle::IndustrialTe);
        let prev_la = r.set_light_adapt(0);
        let rad: f32 = if style == UiStyle::IndustrialTe { 4.0 } else { 10.0 };

        // On light ceramic/aluminum shells, wrap calendar & D-Day columns in dark obsidian cards for 100% contrast!
        let left_w = (w * 0.56).round();
        let right_x = x + left_w + 8.0;
        let right_w = (w - left_w - 8.0).max(120.0);
        if is_light_shell {
            r.fill_rounded_rect(x - 3.0, y - 2.0, left_w + 6.0, 172.0, rad + 2.0, Rgba::u8(15, 22, 34, 0.92));
            r.fill_rounded_rect(right_x - 3.0, y - 2.0, right_w + 6.0, 172.0, rad + 2.0, Rgba::u8(15, 22, 34, 0.92));
        }

        // Left Header: `«` `<` `MM / YYYY` `>` `»` `[Today]`
        let py_b = RectF { x, y, w: 18.0, h: 19.0 };
        let pm_b = RectF { x: x + 20.0, y, w: 18.0, h: 19.0 };
        let nm_b = RectF { x: x + 106.0, y, w: 18.0, h: 19.0 };
        let ny_b = RectF { x: x + 126.0, y, w: 18.0, h: 19.0 };

        for (btn, lbl, act) in [
            (py_b, "«", WidgetAction::CalPrevYear),
            (pm_b, "‹", WidgetAction::CalPrevMonth),
            (nm_b, "›", WidgetAction::CalNextMonth),
            (ny_b, "»", WidgetAction::CalNextYear),
        ] {
            let hov = btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                btn.x,
                btn.y,
                btn.w,
                btn.h,
                5.0,
                Rgba::new(1.0, 1.0, 1.0, if hov { 0.20 } else { 0.10 }),
            );
            r.draw_text(
                lbl,
                btn.x,
                btn.y - 0.5,
                btn.w,
                btn.h,
                family,
                10.4 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 0.92),
                TextAlign::Center,
                crisp,
            );
            self.widgets.push(HitItem { rect: btn, action: act });
        }

        let ym_lbl = match lang {
            Lang::Vi => format!("T{vm:02}/{vy}"),
            Lang::Zh => format!("{vy}.{vm:02}"),
            Lang::En => format!("{vm:02}/{vy}"),
        };
        r.draw_text(
            &ym_lbl,
            x + 39.0,
            y,
            66.0,
            19.0,
            family,
            9.8 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.97),
            TextAlign::Center,
            crisp,
        );

        let tod_w = (left_w - 148.0).clamp(42.0, 66.0);
        let tod_b = RectF {
            x: x + left_w - tod_w,
            y,
            w: tod_w,
            h: 19.0,
        };
        let thov = tod_b.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            tod_b.x,
            tod_b.y,
            tod_b.w,
            tod_b.h,
            5.5,
            accent.with_alpha(if thov { 0.34 } else { 0.20 }),
        );
        r.draw_text(
            tr.cal_today_btn,
            tod_b.x,
            tod_b.y,
            tod_b.w,
            tod_b.h,
            family,
            8.4 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.96),
            TextAlign::Center,
            crisp,
        );
        self.widgets.push(HitItem {
            rect: tod_b,
            action: WidgetAction::CalToday,
        });

        // Weekday header + clickable 6x7 day grid
        let wdays: [&str; 7] = match lang {
            Lang::Vi => ["T2", "T3", "T4", "T5", "T6", "T7", "CN"],
            Lang::Zh => ["一", "二", "三", "四", "五", "六", "日"],
            Lang::En => ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
        };
        let gy = y + 22.0;
        let cw_cell = left_w / 7.0;
        for (i, wd) in wdays.iter().enumerate() {
            let is_sun = i == 6;
            r.draw_text(
                wd,
                x + i as f32 * cw_cell,
                gy,
                cw_cell,
                13.0,
                family,
                8.2 * fscale,
                700,
                if is_sun {
                    Rgba::u8(251, 113, 133, 0.94)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.56)
                },
                TextAlign::Center,
                crisp,
            );
        }

        let grid = build_month_grid(vy, vm, ty, tm, td, &self.config.dday_events);
        let rows_needed = if grid[35].solar_day > 0 { 6 } else { 5 };
        let ch_cell = if rows_needed == 6 { 21.5 } else { 25.0 };
        let cells_top = gy + 14.0;
        for idx in 0..(rows_needed * 7) {
            let cell = grid[idx];
            if cell.solar_day == 0 {
                continue;
            }
            let col = (idx % 7) as f32;
            let row = (idx / 7) as f32;
            let cr = RectF {
                x: x + col * cw_cell + 1.0,
                y: cells_top + row * ch_cell + 0.5,
                w: cw_cell - 2.0,
                h: ch_cell - 1.0,
            };
            let is_sel = vy == sy && vm == sm && cell.solar_day == sd;
            let hov = cr.contains(self.mouse_x, self.mouse_y);

            if is_sel {
                r.fill_rounded_rect(cr.x, cr.y, cr.w, cr.h, 5.5, accent.with_alpha(0.38));
                r.draw_rounded_rect(cr.x, cr.y, cr.w, cr.h, 5.5, 1.3, Rgba::new(1.0, 1.0, 1.0, 0.92));
            } else if cell.is_today {
                r.fill_rounded_rect(cr.x, cr.y, cr.w, cr.h, 5.5, accent.with_alpha(0.18));
                r.draw_rounded_rect(cr.x, cr.y, cr.w, cr.h, 5.5, 1.0, accent.with_alpha(0.80));
            } else if cell.is_dday {
                r.fill_rounded_rect(cr.x, cr.y, cr.w, cr.h, 5.5, Rgba::u8(251, 191, 36, 0.22));
                r.draw_rounded_rect(cr.x, cr.y, cr.w, cr.h, 5.5, 0.9, Rgba::u8(251, 191, 36, 0.65));
            } else if hov {
                r.fill_rounded_rect(cr.x, cr.y, cr.w, cr.h, 5.5, Rgba::new(1.0, 1.0, 1.0, 0.12));
            }

            if cell.is_dday {
                r.fill_circle(cr.x + cr.w - 4.0, cr.y + 4.0, 1.8, Rgba::u8(251, 191, 36, 0.98));
            }

            let s_txt = format!("{}", cell.solar_day);
            r.draw_text(
                &s_txt,
                cr.x + 2.5,
                cr.y + 0.5,
                cr.w - 4.0,
                11.5,
                family,
                8.8 * fscale,
                if is_sel || cell.is_today { 700 } else { 600 },
                if is_sel {
                    Rgba::new(1.0, 1.0, 1.0, 1.0)
                } else if idx % 7 == 6 && !cell.is_today {
                    Rgba::u8(251, 113, 133, 0.96)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.94)
                },
                TextAlign::Left,
                crisp,
            );
            let is_special_lunar = cell.lunar_day == 1 || cell.lunar_day == 15;
            let l_txt = if cell.lunar_day == 1 || cell.solar_day == 1 {
                format!("{}/{}", cell.lunar_day, cell.lunar_month)
            } else {
                format!("{}", cell.lunar_day)
            };
            r.draw_text(
                &l_txt,
                cr.x + 1.0,
                cr.y + cr.h - 9.5,
                cr.w - 2.5,
                9.0,
                family,
                6.9 * fscale,
                if is_special_lunar { 700 } else { 500 },
                if is_sel {
                    Rgba::new(1.0, 1.0, 1.0, 0.92)
                } else if cell.lunar_day == 1 {
                    accent
                } else if cell.lunar_day == 15 {
                    Rgba::u8(251, 191, 36, 0.95)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.52)
                },
                TextAlign::Right,
                false,
            );
            self.widgets.push(HitItem {
                rect: cr,
                action: WidgetAction::CalSelectDay(cell.solar_day),
            });
        }

        // Right Column Top: Selected-Day Inspection Card (Solar + Lunar + Can Chi Day/Month/Year + Holiday + Copy)
        let sel_lun = solar_to_lunar_vn(sd, sm, sy);
        let cc_year = vietnamese_can_chi_year(sel_lun.year);
        let cc_day = vietnamese_can_chi_day(sd, sm, sy);
        let cc_month = vietnamese_can_chi_month(sel_lun.month, sel_lun.year);
        let sel_wd = weekday_mon0(sd, sm, sy);
        let today_jd = jd_from_date(td, tm, ty);
        let sel_diff = jd_from_date(sd, sm, sy) - today_jd;

        let rel_txt = if sel_diff == 0 {
            tr.cal_today_btn.to_string()
        } else if sel_diff > 0 {
            match lang {
                Lang::Vi => format!("Còn {sel_diff}n"),
                Lang::Zh => format!("{sel_diff}天后"),
                Lang::En => format!("In {sel_diff}d"),
            }
        } else {
            let past = -sel_diff;
            match lang {
                Lang::Vi => format!("{past}n trước"),
                Lang::Zh => format!("{past}天前"),
                Lang::En => format!("{past}d ago"),
            }
        };

        let day_matching_ev = self
            .config
            .dday_events
            .iter()
            .find(|ev| ev.day == sd && ev.month == sm && (ev.year == 0 || ev.year == sy))
            .map(|ev| ev.title.as_str());
        let holiday_opt =
            calendar_holiday_label(sd, sm, sel_lun.day, sel_lun.month, &self.config.language);
        let note_line = day_matching_ev.or(holiday_opt);

        let info_h = if note_line.is_some() { 50.0 } else { 38.0 };
        let info_r = RectF {
            x: right_x,
            y,
            w: right_w,
            h: info_h,
        };
        r.fill_rounded_rect(
            info_r.x,
            info_r.y,
            info_r.w,
            info_r.h,
            rad.min(8.0),
            Rgba::new(1.0, 1.0, 1.0, 0.08),
        );
        r.draw_rounded_rect(
            info_r.x,
            info_r.y,
            info_r.w,
            info_r.h,
            rad.min(8.0),
            1.0,
            accent.with_alpha(0.34),
        );

        let copied_flash = self
            .cal_copied_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);
        let cp_lbl = if copied_flash {
            tr.cal_copied_date
        } else {
            tr.cal_copy_date
        };
        let cp_w = (r.measure_text_width(cp_lbl, family, 8.0 * fscale, 700) + 10.0).max(34.0);
        let cp_r = RectF {
            x: info_r.x + info_r.w - cp_w - 4.0,
            y: info_r.y + 3.0,
            w: cp_w,
            h: 16.0,
        };
        let cphov = cp_r.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            cp_r.x,
            cp_r.y,
            cp_r.w,
            cp_r.h,
            5.0,
            if copied_flash {
                Rgba::u8(52, 211, 153, 0.36)
            } else {
                Rgba::new(1.0, 1.0, 1.0, if cphov { 0.22 } else { 0.11 })
            },
        );
        r.draw_text(
            cp_lbl,
            cp_r.x,
            cp_r.y,
            cp_r.w,
            cp_r.h,
            family,
            7.9 * fscale,
            700,
            if copied_flash {
                Rgba::u8(110, 231, 183, 1.0)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.92)
            },
            TextAlign::Center,
            crisp,
        );
        self.widgets.push(HitItem {
            rect: cp_r,
            action: WidgetAction::CalCopySelectedDate,
        });

        let wd_short = wdays[sel_wd.min(6)];
        let sol_line = format!("{wd_short} · {sd:02}/{sm:02}/{sy} ({rel_txt})");
        r.draw_text(
            &sol_line,
            info_r.x + 6.0,
            info_r.y + 2.0,
            (cp_r.x - info_r.x - 8.0).max(40.0),
            17.0,
            family,
            8.9 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.98),
            TextAlign::Left,
            crisp,
        );

        let lun_line = match lang {
            Lang::Vi => format!(
                "ÂL {:02}/{:02}{} {cc_year} · Ng.{cc_day} · Th.{cc_month}",
                sel_lun.day,
                sel_lun.month,
                if sel_lun.leap { "+" } else { "" }
            ),
            _ => format!(
                "{}: {:02}/{:02}{} · {cc_year} · {cc_day}",
                tr.cal_lunar_prefix,
                sel_lun.day,
                sel_lun.month,
                if sel_lun.leap { "+" } else { "" }
            ),
        };
        r.draw_text(
            &lun_line,
            info_r.x + 6.0,
            info_r.y + 19.0,
            info_r.w - 12.0,
            16.0,
            family,
            7.9 * fscale,
            600,
            accent,
            TextAlign::Left,
            crisp,
        );

        if let Some(note) = note_line {
            r.draw_text(
                note,
                info_r.x + 6.0,
                info_r.y + 34.0,
                info_r.w - 12.0,
                14.0,
                family,
                7.8 * fscale,
                700,
                Rgba::u8(251, 191, 36, 0.96),
                TextAlign::Left,
                crisp,
            );
        }

        // Right Column Middle: D-Day Quick Creator targeting the Selected Calendar Day (`[DD/MM] [Title...] [+]`)
        let creator_y = info_r.y + info_r.h + 5.0;
        let add_b = RectF {
            x: right_x + right_w - 23.0,
            y: creator_y,
            w: 23.0,
            h: 22.0,
        };
        let inp_r = RectF {
            x: right_x,
            y: creator_y,
            w: (right_w - 27.0).max(60.0),
            h: 22.0,
        };
        let foc = self.focused_field == Some(FieldId::DDayInput);
        r.fill_rounded_rect(
            inp_r.x,
            inp_r.y,
            inp_r.w,
            inp_r.h,
            rad.min(7.0),
            Rgba::new(0.0, 0.0, 0.0, if foc { 0.48 } else { 0.28 }),
        );
        r.draw_rounded_rect(
            inp_r.x,
            inp_r.y,
            inp_r.w,
            inp_r.h,
            rad.min(7.0),
            1.0,
            if foc {
                accent.with_alpha(0.85)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.16)
            },
        );

        let date_chip = format!("{sd:02}/{sm:02}");
        let chip_w = 32.0;
        r.fill_rounded_rect(
            inp_r.x + 2.5,
            inp_r.y + 2.5,
            chip_w,
            inp_r.h - 5.0,
            4.5,
            accent.with_alpha(0.24),
        );
        r.draw_text(
            &date_chip,
            inp_r.x + 2.5,
            inp_r.y + 2.5,
            chip_w,
            inp_r.h - 5.0,
            "Consolas",
            7.8 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.95),
            TextAlign::Center,
            false,
        );

        let d_txt = if foc {
            format!("{}{}|", self.edit_buffer, self.ime_comp)
        } else if self.dday_draft.is_empty() {
            if let Some(hol) = holiday_opt {
                format!("+ {hol}")
            } else {
                tr.cal_dday_ph.to_string()
            }
        } else {
            self.dday_draft.clone()
        };
        r.draw_text(
            &d_txt,
            inp_r.x + chip_w + 7.0,
            inp_r.y,
            (inp_r.w - chip_w - 10.0).max(30.0),
            inp_r.h,
            family,
            8.2 * fscale,
            500,
            if !foc && self.dday_draft.is_empty() {
                Rgba::new(1.0, 1.0, 1.0, 0.50)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.96)
            },
            TextAlign::Left,
            crisp,
        );
        self.widgets.push(HitItem {
            rect: inp_r,
            action: WidgetAction::FocusField(FieldId::DDayInput),
        });

        let ahov = add_b.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            add_b.x,
            add_b.y,
            add_b.w,
            add_b.h,
            rad.min(7.0),
            accent.with_alpha(if ahov { 0.45 } else { 0.28 }),
        );
        r.draw_text(
            "+",
            add_b.x,
            add_b.y,
            add_b.w,
            add_b.h,
            family,
            11.5 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.98),
            TextAlign::Center,
            crisp,
        );
        self.widgets.push(HitItem {
            rect: add_b,
            action: WidgetAction::DDayAdd,
        });

        // Right Column Bottom: Interactive D-Day Countdown List (click row to jump to date on calendar!)
        let list_y = creator_y + 25.0;
        let max_rows = if note_line.is_some() { 3 } else { 4 };
        if self.config.dday_events.is_empty() {
            let empty_h = (168.0 - (list_y - y)).max(44.0);
            r.fill_rounded_rect(
                right_x,
                list_y,
                right_w,
                empty_h,
                rad,
                Rgba::new(1.0, 1.0, 1.0, 0.05),
            );
            r.draw_text(
                tr.cal_dday_empty,
                right_x + 6.0,
                list_y + (empty_h - 24.0) * 0.5,
                right_w - 12.0,
                24.0,
                family,
                8.3 * fscale,
                500,
                Rgba::new(1.0, 1.0, 1.0, 0.54),
                TextAlign::Center,
                crisp,
            );
        } else {
            for (idx, ev) in self.config.dday_events.iter().take(max_rows).enumerate() {
                let ry = list_y + idx as f32 * 24.5;
                let er = RectF {
                    x: right_x,
                    y: ry,
                    w: right_w,
                    h: 22.5,
                };
                let is_ev_sel =
                    ev.day == sd && ev.month == sm && (ev.year == 0 || ev.year == sy);
                let ehov = er.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    er.x,
                    er.y,
                    er.w,
                    er.h,
                    rad.min(6.5),
                    if is_ev_sel {
                        accent.with_alpha(0.20)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, if ehov { 0.13 } else { 0.07 })
                    },
                );
                let ev_y = if ev.year > 0 { ev.year } else { ty };
                let diff = jd_from_date(ev.day, ev.month, ev_y) - today_jd;
                let badge = if diff == 0 {
                    "D-Day".to_string()
                } else if diff > 0 {
                    format!("D-{diff}")
                } else {
                    format!("D+{}", -diff)
                };
                let del_r = RectF {
                    x: er.x + er.w - 19.0,
                    y: er.y + 1.5,
                    w: 17.0,
                    h: 19.0,
                };
                let jump_r = RectF {
                    x: er.x,
                    y: er.y,
                    w: (er.w - 20.0).max(40.0),
                    h: er.h,
                };
                self.widgets.push(HitItem {
                    rect: jump_r,
                    action: WidgetAction::CalJumpToEvent(idx),
                });
                draw_close_icon(
                    r,
                    del_r.x + 8.5,
                    del_r.y + 9.5,
                    Rgba::new(1.0, 1.0, 1.0, if del_r.contains(self.mouse_x, self.mouse_y) { 0.90 } else { 0.52 }),
                );
                self.widgets.push(HitItem {
                    rect: del_r,
                    action: WidgetAction::DDayRemove(idx),
                });

                let bw = (r.measure_text_width(&badge, family, 8.0 * fscale, 700) + 10.0).max(33.0);
                let br = RectF {
                    x: del_r.x - bw - 2.0,
                    y: er.y + 3.0,
                    w: bw,
                    h: 16.5,
                };
                r.fill_rounded_rect(br.x, br.y, br.w, br.h, 5.0, accent.with_alpha(0.24));
                r.draw_text(
                    &badge,
                    br.x,
                    br.y,
                    br.w,
                    br.h,
                    family,
                    8.0 * fscale,
                    700,
                    accent,
                    TextAlign::Center,
                    crisp,
                );

                let ev_lbl = format!("{:02}/{:02} {}", ev.day, ev.month, ev.title);
                r.draw_text(
                    &ev_lbl,
                    er.x + 6.0,
                    er.y,
                    (br.x - er.x - 8.0).max(28.0),
                    er.h,
                    family,
                    8.5 * fscale,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, 0.94),
                    TextAlign::Left,
                    crisp,
                );
            }
        }
        r.set_light_adapt(prev_la);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_studio(
        &mut self,
        r: &mut NativeRenderer,
        cx: f32,
        cy: f32,
        cw: f32,
        ch: f32,
        accent: Rgba,
        family: &str,
        fscale: f32,
        base_w: u16,
        crisp: bool,
    ) {
        let style = self.ui_style();
        let lang = Lang::from_code(&self.config.language);
        let tr = i18n::tr(lang);
        let tabs = [
            (StudioTab::Engine, tr.tab_engine),
            (StudioTab::Glass, tr.tab_glass),
            (StudioTab::Island, tr.tab_island),
            (StudioTab::Cleaner, tr.tab_cleaner),
            (StudioTab::Borderless, tr.tab_borderless),
        ];
        let lang_items = [("EN", "en", Lang::En), ("VI", "vi", Lang::Vi), ("中文", "zh", Lang::Zh)];

        let (inner_x, inner_w, view_y, view_h) = if style == UiStyle::AuroraVelvet {
            // STYLE C: Nordic Aurora Velvet — Compact 118px Left Sidebar Navigation Rail
            let sb_x = cx + 10.0;
            let sb_w = 118.0;
            r.fill_rounded_rect(
                sb_x - 2.0,
                cy + 10.0,
                sb_w + 4.0,
                ch - 20.0,
                18.0,
                Rgba::u8(16, 12, 24, 0.52),
            );
            r.draw_line(
                sb_x + sb_w + 8.0,
                cy + 16.0,
                sb_x + sb_w + 8.0,
                cy + ch - 16.0,
                1.0,
                Rgba::u8(244, 114, 182, 0.16),
            );

            // Top-left Title + Back circle button
            r.draw_text(
                "Quanamic",
                sb_x + 8.0,
                cy + 18.0,
                sb_w - 36.0,
                24.0,
                family,
                13.8 * fscale,
                700,
                Rgba::u8(250, 245, 255, 0.98),
                TextAlign::Left,
                crisp,
            );
            let back_rect = RectF {
                x: sb_x + sb_w - 26.0,
                y: cy + 18.0,
                w: 24.0,
                h: 24.0,
            };
            let back_hov = back_rect.contains(self.mouse_x, self.mouse_y);
            r.draw_glass_circle_btn(
                back_rect.x + 12.0,
                back_rect.y + 12.0,
                12.0,
                back_hov,
                false,
                false,
                accent,
            );
            draw_back_icon(r, back_rect.x + 12.0, back_rect.y + 12.0, Rgba::new(1.0, 1.0, 1.0, 0.92));
            self.widgets.push(HitItem {
                rect: back_rect,
                action: WidgetAction::CloseStudio,
            });

            // Vertical Navigation Stack with Geometric Icons + Rose->Lavender Gradient Active Pill
            let mut ny = cy + 58.0;
            for (tab, label) in tabs.iter() {
                let nav_r = RectF {
                    x: sb_x + 4.0,
                    y: ny,
                    w: sb_w - 8.0,
                    h: 32.0,
                };
                let active = self.studio_tab == *tab;
                let hov = nav_r.contains(self.mouse_x, self.mouse_y);
                if active {
                    r.fill_hgradient_rounded_rect(
                        nav_r.x,
                        nav_r.y,
                        nav_r.w,
                        nav_r.h,
                        16.0,
                        Rgba::u8(251, 113, 133, 0.94),
                        Rgba::u8(192, 132, 252, 0.94),
                    );
                } else if hov {
                    r.fill_rounded_rect(
                        nav_r.x,
                        nav_r.y,
                        nav_r.w,
                        nav_r.h,
                        16.0,
                        Rgba::new(1.0, 1.0, 1.0, 0.08),
                    );
                }
                let ic_col = if active {
                    Rgba::u8(23, 19, 33, 0.98)
                } else {
                    Rgba::u8(233, 213, 255, 0.78)
                };
                let ic_x = nav_r.x + 13.0;
                let ic_y = nav_r.y + 16.0;
                match tab {
                    StudioTab::Engine => draw_boost_icon(r, ic_x, ic_y, ic_col),
                    StudioTab::Glass => draw_prism_glass_icon(r, ic_x, ic_y, ic_col),
                    StudioTab::Island => draw_island_pill_icon(r, ic_x, ic_y, ic_col),
                    StudioTab::Cleaner => draw_trash_icon(r, ic_x, ic_y, ic_col),
                    StudioTab::Borderless => draw_borderless_icon(r, ic_x, ic_y, ic_col),
                }
                r.draw_text(
                    label,
                    nav_r.x + 25.0,
                    nav_r.y,
                    nav_r.w - 28.0,
                    nav_r.h,
                    family,
                    11.0 * fscale,
                    if active { 700 } else { 600 },
                    if active {
                        Rgba::u8(23, 19, 33, 0.98)
                    } else {
                        Rgba::u8(245, 240, 255, 0.80)
                    },
                    TextAlign::Left,
                    false,
                );
                self.widgets.push(HitItem {
                    rect: nav_r,
                    action: WidgetAction::SelectTab(*tab),
                });
                ny += 38.0;
            }

            // Bottom-left Language Switcher [EN | VI | 中文] inside Sidebar
            let lb_x = sb_x + 4.0;
            let lb_y = cy + ch - 42.0;
            let lb_w = sb_w - 8.0;
            let lb_h = 24.0;
            r.fill_rounded_rect(lb_x, lb_y, lb_w, lb_h, 12.0, Rgba::u8(10, 8, 16, 0.65));
            r.draw_rounded_rect(lb_x, lb_y, lb_w, lb_h, 12.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.12));
            let seg_w = (lb_w - 4.0) / 3.0;
            for (i, (lbl, code, l)) in lang_items.iter().enumerate() {
                let lr = RectF {
                    x: lb_x + 2.0 + i as f32 * seg_w,
                    y: lb_y + 2.0,
                    w: seg_w,
                    h: lb_h - 4.0,
                };
                let active = lang == *l;
                let hov = lr.contains(self.mouse_x, self.mouse_y);
                if active {
                    r.fill_rounded_rect(lr.x, lr.y, lr.w, lr.h, 10.0, accent.with_alpha(0.36));
                } else if hov {
                    r.fill_rounded_rect(lr.x, lr.y, lr.w, lr.h, 10.0, Rgba::new(1.0, 1.0, 1.0, 0.10));
                }
                r.draw_text(
                    lbl,
                    lr.x,
                    lr.y,
                    lr.w,
                    lr.h,
                    family,
                    9.8 * fscale,
                    if active { 700 } else { 600 },
                    Rgba::new(1.0, 1.0, 1.0, if active { 0.98 } else { 0.68 }),
                    TextAlign::Center,
                    false,
                );
                self.widgets.push(HitItem {
                    rect: lr,
                    action: WidgetAction::SetLanguage(code),
                });
            }

            // Top-right Close X button
            let close_rect = RectF {
                x: cx + cw - 38.0,
                y: cy + 12.0,
                w: 24.0,
                h: 24.0,
            };
            let close_hov = close_rect.contains(self.mouse_x, self.mouse_y);
            r.draw_glass_circle_btn(
                close_rect.x + 12.0,
                close_rect.y + 12.0,
                12.0,
                close_hov,
                false,
                false,
                Rgba::u8(248, 113, 113, 1.0),
            );
            draw_close_icon(r, close_rect.x + 12.0, close_rect.y + 12.0, Rgba::new(1.0, 1.0, 1.0, 0.92));
            self.widgets.push(HitItem {
                rect: close_rect,
                action: WidgetAction::CollapseAll,
            });

            let vx = sb_x + sb_w + 18.0;
            let vw = (cx + cw - vx - 14.0).max(200.0);
            let vy = cy + 42.0;
            let vh = (cy + ch - vy - 12.0).max(60.0);
            (vx, vw, vy, vh)
        } else {
            // STYLE A (visionOS Pearl), STYLE B (Teenage Engineering Console), or CLASSIC
            let pad = 16.0;
            let ix = cx + pad;
            let iw = cw - pad * 2.0;
            let is_te = style == UiStyle::IndustrialTe;
            let is_pearl = style == UiStyle::VisionPearl;

            let back_rect = RectF {
                x: ix,
                y: cy + 14.0,
                w: 28.0,
                h: 28.0,
            };
            let back_hov = back_rect.contains(self.mouse_x, self.mouse_y);
            if is_te {
                let prev = r.set_light_adapt(0);
                r.fill_rounded_rect(
                    back_rect.x,
                    back_rect.y,
                    28.0,
                    28.0,
                    4.0,
                    Rgba::u8(253, 251, 247, if back_hov { 1.0 } else { 0.92 }),
                );
                r.draw_rounded_rect(back_rect.x, back_rect.y, 28.0, 28.0, 4.0, 1.0, Rgba::u8(21, 22, 25, 0.28));
                draw_back_icon(r, back_rect.x + 14.0, back_rect.y + 14.0, Rgba::u8(21, 22, 25, 0.95));
                r.set_light_adapt(prev);
            } else {
                r.draw_glass_circle_btn(
                    back_rect.x + 14.0,
                    back_rect.y + 14.0,
                    14.0,
                    back_hov,
                    false,
                    false,
                    accent,
                );
                draw_back_icon(r, back_rect.x + 14.0, back_rect.y + 14.0, Rgba::new(1.0, 1.0, 1.0, 0.94));
            }
            self.widgets.push(HitItem {
                rect: back_rect,
                action: WidgetAction::CloseStudio,
            });

            if is_te {
                let prev = r.set_light_adapt(0);
                r.draw_text(
                    "QUANAMIC STUDIO // SYS.CFG",
                    ix + 38.0,
                    cy + 14.0,
                    iw - 195.0,
                    28.0,
                    "Consolas",
                    12.2 * fscale,
                    700,
                    Rgba::u8(21, 22, 25, 0.96),
                    TextAlign::Left,
                    false,
                );
                r.set_light_adapt(prev);
            } else {
                if !is_pearl {
                    r.fill_circle(ix + 41.0, cy + 28.0, 4.5, accent.with_alpha(0.28));
                    r.fill_circle(ix + 41.0, cy + 28.0, 2.3, accent);
                }
                r.draw_text(
                    tr.studio_title,
                    ix + if is_pearl { 38.0 } else { 51.0 },
                    cy + 14.0,
                    iw - 205.0,
                    28.0,
                    family,
                    13.8 * fscale,
                    700,
                    Rgba::new(0.96, 0.99, 1.0, 0.98),
                    TextAlign::Left,
                    crisp,
                );
            }

            // Language switcher (EN | VI | 中文)
            let lang_box_w = 114.0;
            let lang_box_h = 24.0;
            let lang_box_x = ix + iw - 28.0 - 8.0 - lang_box_w;
            let lang_box_y = cy + 16.0;
            let prev_la = r.set_light_adapt(0);
            let lb_rad = if is_te { 4.0 } else { 12.0 };
            r.fill_rounded_rect(
                lang_box_x,
                lang_box_y,
                lang_box_w,
                lang_box_h,
                lb_rad,
                if is_te {
                    Rgba::u8(253, 251, 247, 0.95)
                } else if is_pearl {
                    Rgba::u8(226, 232, 240, 0.88)
                } else {
                    Rgba::u8(6, 10, 18, 0.62)
                },
            );
            r.draw_rounded_rect(
                lang_box_x,
                lang_box_y,
                lang_box_w,
                lang_box_h,
                lb_rad,
                1.0,
                if is_te {
                    Rgba::u8(21, 22, 25, 0.26)
                } else if is_pearl {
                    Rgba::u8(148, 163, 184, 0.30)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.12)
                },
            );
            let seg_w = (lang_box_w - 4.0) / 3.0;
            for (i, (lbl, code, l)) in lang_items.iter().enumerate() {
                let lr = RectF {
                    x: lang_box_x + 2.0 + i as f32 * seg_w,
                    y: lang_box_y + 2.0,
                    w: seg_w,
                    h: lang_box_h - 4.0,
                };
                let active = lang == *l;
                let hov = lr.contains(self.mouse_x, self.mouse_y);
                let sr = if is_te { 3.0 } else { 10.0 };
                if active {
                    r.fill_rounded_rect(
                        lr.x,
                        lr.y,
                        lr.w,
                        lr.h,
                        sr,
                        if is_te || is_pearl { accent } else { accent.with_alpha(0.26) },
                    );
                } else if hov {
                    r.fill_rounded_rect(
                        lr.x,
                        lr.y,
                        lr.w,
                        lr.h,
                        sr,
                        if is_te || is_pearl {
                            Rgba::u8(15, 23, 42, 0.08)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.10)
                        },
                    );
                }
                let txt_col = if active && (is_te || is_pearl) {
                    Rgba::new(1.0, 1.0, 1.0, 0.99)
                } else if is_te || is_pearl {
                    Rgba::u8(30, 41, 59, 0.78)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, if active { 1.0 } else { 0.72 })
                };
                r.draw_text(
                    lbl,
                    lr.x,
                    lr.y,
                    lr.w,
                    lr.h,
                    family,
                    10.2 * fscale,
                    if active { 700 } else { 600 },
                    txt_col,
                    TextAlign::Center,
                    false,
                );
                self.widgets.push(HitItem {
                    rect: lr,
                    action: WidgetAction::SetLanguage(code),
                });
            }

            let close_rect = RectF {
                x: ix + iw - 28.0,
                y: cy + 14.0,
                w: 28.0,
                h: 28.0,
            };
            let close_hov = close_rect.contains(self.mouse_x, self.mouse_y);
            if is_te {
                r.fill_rounded_rect(
                    close_rect.x,
                    close_rect.y,
                    28.0,
                    28.0,
                    4.0,
                    if close_hov {
                        Rgba::u8(255, 77, 0, 0.16)
                    } else {
                        Rgba::u8(253, 251, 247, 0.92)
                    },
                );
                r.draw_rounded_rect(close_rect.x, close_rect.y, 28.0, 28.0, 4.0, 1.0, Rgba::u8(21, 22, 25, 0.28));
                draw_close_icon(r, close_rect.x + 14.0, close_rect.y + 14.0, Rgba::u8(21, 22, 25, 0.95));
            } else {
                r.set_light_adapt(prev_la);
                r.draw_glass_circle_btn(
                    close_rect.x + 14.0,
                    close_rect.y + 14.0,
                    14.0,
                    close_hov,
                    false,
                    false,
                    Rgba::u8(248, 113, 113, 1.0),
                );
                draw_close_icon(r, close_rect.x + 14.0, close_rect.y + 14.0, Rgba::new(1.0, 1.0, 1.0, 0.94));
            }
            self.widgets.push(HitItem {
                rect: close_rect,
                action: WidgetAction::CollapseAll,
            });

            // Row 2: 4 Tabs (Engine / Glass / Island / Cleaner)
            let nav_y = cy + 50.0;
            let nav_h = 30.0;
            r.set_light_adapt(0);
            let nav_rad = if is_te { 5.0 } else { 15.0 };
            r.fill_rounded_rect(
                ix,
                nav_y,
                iw,
                nav_h,
                nav_rad,
                if is_te {
                    Rgba::u8(235, 231, 221, 0.95)
                } else if is_pearl {
                    Rgba::u8(226, 232, 240, 0.85)
                } else {
                    Rgba::u8(6, 10, 18, 0.60)
                },
            );
            r.draw_rounded_rect(
                ix,
                nav_y,
                iw,
                nav_h,
                nav_rad,
                1.0,
                if is_te {
                    Rgba::u8(21, 22, 25, 0.22)
                } else if is_pearl {
                    Rgba::u8(148, 163, 184, 0.25)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.11)
                },
            );
            let tab_w = (iw - 8.0) / (tabs.len() as f32);
            for (i, (tab, label)) in tabs.iter().enumerate() {
                let tab_r = RectF {
                    x: ix + 4.0 + i as f32 * tab_w,
                    y: nav_y + 3.0,
                    w: tab_w - 2.0,
                    h: nav_h - 6.0,
                };
                let active = self.studio_tab == *tab;
                let hov = tab_r.contains(self.mouse_x, self.mouse_y);
                let tr_rad = if is_te { 4.0 } else { 12.0 };
                if active {
                    r.fill_rounded_rect(
                        tab_r.x,
                        tab_r.y,
                        tab_r.w,
                        tab_r.h,
                        tr_rad,
                        if is_te {
                            Rgba::u8(21, 22, 25, 0.98)
                        } else if is_pearl {
                            accent
                        } else {
                            accent.with_alpha(0.24)
                        },
                    );
                } else if hov {
                    r.fill_rounded_rect(
                        tab_r.x,
                        tab_r.y,
                        tab_r.w,
                        tab_r.h,
                        tr_rad,
                        if is_te || is_pearl {
                            Rgba::u8(15, 23, 42, 0.08)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.08)
                        },
                    );
                }
                if active && is_te {
                    r.fill_circle(tab_r.x + 14.0, tab_r.y + tab_r.h * 0.5, 2.6, accent);
                } else if active && !is_pearl {
                    r.draw_rounded_rect(tab_r.x, tab_r.y, tab_r.w, tab_r.h, tr_rad, 1.0, accent.with_alpha(0.78));
                }
                let tab_txt = if is_te {
                    label.to_uppercase()
                } else {
                    (*label).to_string()
                };
                let fg = if active {
                    Rgba::new(1.0, 1.0, 1.0, 0.99)
                } else if is_te || is_pearl {
                    Rgba::u8(51, 65, 85, 0.82)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.72)
                };
                r.draw_text(
                    &tab_txt,
                    tab_r.x + if active && is_te { 8.0 } else { 0.0 },
                    tab_r.y,
                    tab_r.w - if active && is_te { 8.0 } else { 0.0 },
                    tab_r.h,
                    family,
                    if is_te { 10.6 } else { 11.8 } * fscale,
                    if active { 700 } else { 600 },
                    fg,
                    TextAlign::Center,
                    false,
                );
                self.widgets.push(HitItem {
                    rect: tab_r,
                    action: WidgetAction::SelectTab(*tab),
                });
            }
            r.set_light_adapt(prev_la);

            let vy = nav_y + nav_h + 10.0;
            let vh = (cy + ch - vy - 12.0).max(60.0);
            (ix, iw, vy, vh)
        };

        // Always-accessible 1-click compact Style Switcher Pill in Studio top-right (when in Velvet Sidebar mode)
        let dyn_col = Rgba::from_hex(&self.config.accent_color, 1.0);
        if style == UiStyle::AuroraVelvet {
            let st_items: [(&str, &str, Rgba); 4] = [
                ("vision", tr.style_vision, Rgba::u8(79, 70, 229, 1.0)),
                ("industrial", tr.style_industrial, Rgba::u8(255, 77, 0, 1.0)),
                ("velvet", tr.style_velvet, Rgba::u8(251, 113, 133, 1.0)),
                ("dynamic", tr.style_classic, dyn_col),
            ];
            let bar_w = (inner_w - 30.0).min(344.0);
            let seg = bar_w / 4.0;
            for (idx, (sid, slbl, scol)) in st_items.iter().enumerate() {
                let sr = RectF {
                    x: inner_x + idx as f32 * seg,
                    y: cy + 13.0,
                    w: seg - 4.0,
                    h: 22.0,
                };
                let act = self.is_style_id_active(sid);
                let hov = sr.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    sr.x,
                    sr.y,
                    sr.w,
                    sr.h,
                    11.0,
                    if act {
                        scol.with_alpha(0.32)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, if hov { 0.14 } else { 0.06 })
                    },
                );
                if act {
                    r.draw_rounded_rect(sr.x, sr.y, sr.w, sr.h, 11.0, 1.0, scol.with_alpha(0.85));
                }
                r.fill_circle(sr.x + 7.5, sr.y + 11.0, 2.5, *scol);
                let avail_s = (sr.w - 14.0).max(28.0);
                let mut sz_s = 9.2 * fscale;
                let w_s = r.measure_text_width(slbl, family, sz_s, 700);
                if w_s > avail_s {
                    sz_s = (sz_s * (avail_s / w_s)).max(7.8);
                }
                r.draw_text(
                    slbl,
                    sr.x + 12.0,
                    sr.y,
                    avail_s,
                    sr.h,
                    family,
                    sz_s,
                    if act { 700 } else { 600 },
                    Rgba::new(1.0, 1.0, 1.0, if act { 0.98 } else { 0.74 }),
                    TextAlign::Center,
                    false,
                );
                self.widgets.push(HitItem {
                    rect: sr,
                    action: WidgetAction::SetUiStyle(sid),
                });
            }
        }

        // Scrollable content viewport
        r.push_rect_clip(inner_x, view_y, inner_w, view_h);

        let mut y = view_y - self.scroll_y;
        let start_y = y;
        let row_w = inner_w;

        if self.quick_editor_open {
            self.render_quick_editor(
                r,
                inner_x,
                &mut y,
                row_w,
                view_y,
                view_h,
                family,
                fscale,
                crisp,
                accent,
                lang,
                tr,
            );
        } else {
        if style != UiStyle::AuroraVelvet
            && matches!(self.studio_tab, StudioTab::Engine | StudioTab::Cleaner)
        {
            let st_quick: [(&str, &str, Rgba); 4] = [
                ("vision", tr.style_vision, Rgba::u8(79, 70, 229, 1.0)),
                ("industrial", tr.style_industrial, Rgba::u8(255, 77, 0, 1.0)),
                ("velvet", tr.style_velvet, Rgba::u8(251, 113, 133, 1.0)),
                ("dynamic", tr.style_classic, dyn_col),
            ];
            let qw = (row_w - 18.0) / 4.0;
            let qrad = if style == UiStyle::IndustrialTe { 4.0 } else { 10.0 };
            for (i, (sid, slbl, scol)) in st_quick.iter().enumerate() {
                let qr = RectF {
                    x: inner_x + i as f32 * (qw + 6.0),
                    y,
                    w: qw,
                    h: 26.0,
                };
                let act = self.is_style_id_active(sid);
                let hov = qr.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    qr.x,
                    qr.y,
                    qr.w,
                    qr.h,
                    qrad,
                    if act {
                        scol.with_alpha(0.24)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, if hov { 0.14 } else { 0.07 })
                    },
                );
                r.draw_rounded_rect(
                    qr.x,
                    qr.y,
                    qr.w,
                    qr.h,
                    qrad,
                    1.0,
                    if act {
                        scol.with_alpha(0.88)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, 0.14)
                    },
                );
                r.fill_circle(qr.x + 10.0, qr.y + 13.0, 2.8, *scol);
                r.draw_text(
                    slbl,
                    qr.x + 15.0,
                    qr.y,
                    qr.w - 17.0,
                    qr.h,
                    family,
                    9.8 * fscale,
                    if act { 700 } else { 600 },
                    Rgba::new(1.0, 1.0, 1.0, 0.95),
                    TextAlign::Center,
                    crisp,
                );
                if qr.y + qr.h > view_y && qr.y < view_y + view_h {
                    self.widgets.push(HitItem {
                        rect: qr,
                        action: WidgetAction::SetUiStyle(sid),
                    });
                }
            }
            y += 33.0;
        }
        match self.studio_tab {
            StudioTab::Engine => {
                // Hardware Telemetry Strip (auto-fits width cleanly in both 380px Sidebar and 504px Console!)
                let strip_h = 38.0;
                r.fill_rounded_rect(inner_x, y, row_w, strip_h, 12.0, accent.with_alpha(0.14));
                r.draw_rounded_rect(inner_x, y, row_w, strip_h, 12.0, 1.0, accent.with_alpha(0.32));
                let fps_label = if self.live_fps > 0 {
                    format!("{} FPS", self.live_fps)
                } else {
                    match lang {
                        Lang::Vi => "Nghỉ (0% GPU)".to_string(),
                        Lang::Zh => "休眠 (0% GPU)".to_string(),
                        Lang::En => "Idle (0% GPU)".to_string(),
                    }
                };
                let hw_txt = format!(
                    "{}Hz · {}  |  RAM: {:.1} MB  |  {}C · {:.0}GB",
                    self.hardware.detected_refresh_hz,
                    fps_label,
                    self.hardware.app_ram_mb,
                    self.hardware.cpu_cores,
                    self.hardware.total_ram_gb,
                );
                let hw_avail = (row_w - 96.0).max(120.0);
                let mut hw_sz = 11.2 * fscale;
                let hw_w = r.measure_text_width(&hw_txt, family, hw_sz, 600);
                if hw_w > hw_avail {
                    hw_sz = (hw_sz * (hw_avail / hw_w)).max(9.0);
                }
                r.draw_text(
                    &hw_txt,
                    inner_x + 12.0,
                    y,
                    hw_avail + 4.0,
                    strip_h,
                    family,
                    hw_sz,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, 0.95),
                    TextAlign::Left,
                    crisp,
                );
                let trim_btn = RectF {
                    x: inner_x + row_w - 78.0,
                    y: y + 6.0,
                    w: 70.0,
                    h: 24.0,
                };
                let hov = trim_btn.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    trim_btn.x,
                    trim_btn.y,
                    trim_btn.w,
                    trim_btn.h,
                    12.0,
                    Rgba::u8(52, 211, 153, if hov { 0.36 } else { 0.22 }),
                );
                r.draw_rounded_rect(
                    trim_btn.x,
                    trim_btn.y,
                    trim_btn.w,
                    trim_btn.h,
                    12.0,
                    1.0,
                    Rgba::u8(52, 211, 153, 0.5),
                );
                r.draw_text(
                    tr.trim_ram,
                    trim_btn.x,
                    trim_btn.y,
                    trim_btn.w,
                    trim_btn.h,
                    family,
                    11.0 * fscale,
                    700,
                    Rgba::u8(167, 243, 208, 1.0),
                    TextAlign::Center,
                    crisp,
                );
                if trim_btn.y + trim_btn.h > view_y && trim_btn.y < view_y + view_h {
                    self.widgets.push(HitItem {
                        rect: trim_btn,
                        action: WidgetAction::TrimRam,
                    });
                }
                y += strip_h + 6.0;

                // Quick Network Flush DNS + Ping & Quick Command (Alt+Space) Action Bar
                let half_btn_w = (row_w - 8.0) * 0.5;
                let dns_btn = RectF {
                    x: inner_x,
                    y,
                    w: half_btn_w,
                    h: 28.0,
                };
                let qcmd_b = RectF {
                    x: inner_x + half_btn_w + 8.0,
                    y,
                    w: half_btn_w,
                    h: 28.0,
                };
                let dhov = dns_btn.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(dns_btn.x, dns_btn.y, dns_btn.w, dns_btn.h, 10.0, Rgba::new(1.0, 1.0, 1.0, if dhov { 0.14 } else { 0.08 }));
                r.draw_rounded_rect(dns_btn.x, dns_btn.y, dns_btn.w, dns_btn.h, 10.0, 1.0, accent.with_alpha(0.32));
                draw_net_pulse_icon(r, dns_btn.x + 15.0, dns_btn.y + 14.0, accent);
                r.draw_text(tr.flush_dns_btn, dns_btn.x + 26.0, dns_btn.y, dns_btn.w - 32.0, dns_btn.h, family, 10.2 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Left, crisp);
                if dns_btn.y + dns_btn.h > view_y && dns_btn.y < view_y + view_h {
                    self.widgets.push(HitItem {
                        rect: dns_btn,
                        action: WidgetAction::FlushDnsAndPing,
                    });
                }

                let qhov = qcmd_b.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(qcmd_b.x, qcmd_b.y, qcmd_b.w, qcmd_b.h, 10.0, Rgba::new(1.0, 1.0, 1.0, if qhov { 0.14 } else { 0.08 }));
                r.draw_rounded_rect(qcmd_b.x, qcmd_b.y, qcmd_b.w, qcmd_b.h, 10.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.16));
                draw_command_icon(r, qcmd_b.x + 15.0, qcmd_b.y + 14.0, accent);
                r.draw_text(tr.hotkey_qcmd_title, qcmd_b.x + 26.0, qcmd_b.y, qcmd_b.w - 32.0, qcmd_b.h, family, 10.0 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.92), TextAlign::Left, crisp);
                if qcmd_b.y + qcmd_b.h > view_y && qcmd_b.y < view_y + view_h {
                    self.widgets.push(HitItem {
                        rect: qcmd_b,
                        action: WidgetAction::ToggleQuickCommand,
                    });
                }
                y += 36.0;

                // RAM Mode (1 clean row!)
                let mem_mode = self.config.memory_mode.clone();
                y = self.draw_pills_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.ram_mode_title,
                    tr.ram_mode_sub,
                    &[
                        (tr.ram_ultra, mem_mode == "ultra-low", WidgetAction::SetMemoryMode("ultra-low")),
                        (tr.ram_balanced, mem_mode == "balanced", WidgetAction::SetMemoryMode("balanced")),
                        (tr.ram_perf, mem_mode == "performance", WidgetAction::SetMemoryMode("performance")),
                    ],
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                // Animation Speed
                let anim_sub = i18n::anim_speed_sub(lang, self.config.animation_speed);
                let anim_val = self.config.animation_speed;
                y = self.draw_slider_num_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.anim_speed_title,
                    &anim_sub,
                    SliderId::AnimSpeed,
                    anim_val,
                    0.3,
                    2.0,
                    FieldId::AnimSpeed,
                    "x",
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                // Font Rendering Sharpness
                let sharp = self.config.font_sharpness.clone();
                y = self.draw_pills_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.font_render_title,
                    tr.font_render_sub,
                    &[
                        (tr.sharp_crisp, sharp == "crisp", WidgetAction::SetFontSharpness("crisp")),
                        (tr.sharp_smooth, sharp == "smooth", WidgetAction::SetFontSharpness("smooth")),
                        (tr.sharp_native, sharp == "native", WidgetAction::SetFontSharpness("native")),
                    ],
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                // Font Family (2-row clean card: 4 presets on row 1 + editable font box on row 2)
                let cur_font = self.config.font_family.clone();
                y = self.draw_font_family_card(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.font_family_title,
                    tr.font_family_sub,
                    &cur_font,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                // Font Scale
                let fs_pct = (self.config.font_scale * 100.0).round();
                let fs_sub = i18n::font_scale_sub(lang, fs_pct);
                y = self.draw_slider_num_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.font_scale_title,
                    &fs_sub,
                    SliderId::FontScale,
                    fs_pct,
                    85.0,
                    135.0,
                    FieldId::FontScale,
                    "%",
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                // Font Weight
                let fw = self.config.font_weight as f32;
                let fw_sub = i18n::font_weight_sub(lang, self.config.font_weight);
                y = self.draw_slider_num_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.font_weight_title,
                    &fw_sub,
                    SliderId::FontWeight,
                    fw,
                    400.0,
                    700.0,
                    FieldId::FontWeight,
                    "",
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );
            }

            StudioTab::Glass => {
                // Featured 4-Style Design Architecture Switcher (Style A / Style B / Style C / Classic)
                r.draw_text(
                    tr.ui_style_title,
                    inner_x + 2.0,
                    y,
                    row_w,
                    17.0,
                    family,
                    11.8 * fscale,
                    700,
                    accent,
                    TextAlign::Left,
                    crisp,
                );
                r.draw_text(
                    tr.ui_style_sub,
                    inner_x + 2.0,
                    y + 17.0,
                    row_w,
                    15.0,
                    family,
                    10.2 * fscale,
                    500,
                    Rgba::new(1.0, 1.0, 1.0, 0.64),
                    TextAlign::Left,
                    crisp,
                );
                y += 36.0;

                let style_cards: [(&str, &str, Rgba); 4] = [
                    ("vision", tr.style_vision, Rgba::u8(79, 70, 229, 1.0)),
                    ("industrial", tr.style_industrial, Rgba::u8(255, 77, 0, 1.0)),
                    ("velvet", tr.style_velvet, Rgba::u8(251, 113, 133, 1.0)),
                    ("dynamic", tr.style_classic, dyn_col),
                ];
                let sc_w = (row_w - 18.0) / 4.0;
                for (i, (sid, slbl, scol)) in style_cards.iter().enumerate() {
                    let sr = RectF {
                        x: inner_x + i as f32 * (sc_w + 6.0),
                        y,
                        w: sc_w,
                        h: 38.0,
                    };
                    let act = self.is_style_id_active(sid);
                    let hov = sr.contains(self.mouse_x, self.mouse_y);
                    let crad = if style == UiStyle::IndustrialTe { 5.0 } else { 12.0 };
                    r.fill_rounded_rect(
                        sr.x,
                        sr.y,
                        sr.w,
                        sr.h,
                        crad,
                        if act {
                            scol.with_alpha(0.24)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, if hov { 0.16 } else { 0.08 })
                        },
                    );
                    r.draw_rounded_rect(
                        sr.x,
                        sr.y,
                        sr.w,
                        sr.h,
                        crad,
                        if act { 1.4 } else { 1.0 },
                        if act {
                            scol.with_alpha(0.92)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.16)
                        },
                    );
                    r.fill_circle(sr.x + 9.0, sr.y + 19.0, 3.0, *scol);
                    let sc_avail = (sr.w - 16.0).max(28.0);
                    let mut sc_sz = 10.4 * fscale;
                    let sc_tw = r.measure_text_width(slbl, family, sc_sz, 700);
                    if sc_tw > sc_avail {
                        sc_sz = (sc_sz * (sc_avail / sc_tw)).max(8.2);
                    }
                    r.draw_text(
                        slbl,
                        sr.x + 14.0,
                        sr.y,
                        sc_avail,
                        sr.h,
                        family,
                        sc_sz,
                        if act { 700 } else { 600 },
                        Rgba::new(1.0, 1.0, 1.0, 0.96),
                        TextAlign::Center,
                        crisp,
                    );
                    if sr.y + sr.h > view_y && sr.y < view_y + view_h {
                        self.widgets.push(HitItem {
                            rect: sr,
                            action: WidgetAction::SetUiStyle(sid),
                        });
                    }
                }
                y += 46.0;

                // Color, Preset & Theme controls apply exclusively to Dynamic (UiStyle::ClassicLiquid)
                if style == UiStyle::ClassicLiquid {
                    // 4 Glass Preset Cards
                    let presets = [
                        ("liquid", tr.preset_liquid),
                        ("crystal", tr.preset_crystal),
                        ("frosted", tr.preset_frosted),
                        ("smoked", tr.preset_smoked),
                    ];
                    let pw = (row_w - 18.0) / 4.0;
                    for (i, (id, lbl)) in presets.iter().enumerate() {
                        let pr = RectF {
                            x: inner_x + i as f32 * (pw + 6.0),
                            y,
                            w: pw,
                            h: 34.0,
                        };
                        let active = self.config.glass_preset == *id;
                        let hov = pr.contains(self.mouse_x, self.mouse_y);
                        r.fill_rounded_rect(
                            pr.x,
                            pr.y,
                            pr.w,
                            pr.h,
                            12.0,
                            if active {
                                accent.with_alpha(0.28)
                            } else {
                                Rgba::new(1.0, 1.0, 1.0, if hov { 0.16 } else { 0.08 })
                            },
                        );
                        r.draw_rounded_rect(
                            pr.x,
                            pr.y,
                            pr.w,
                            pr.h,
                            12.0,
                            1.0,
                            if active {
                                accent.with_alpha(0.85)
                            } else {
                                Rgba::new(1.0, 1.0, 1.0, 0.16)
                            },
                        );
                        r.draw_text(
                            lbl,
                            pr.x,
                            pr.y,
                            pr.w,
                            pr.h,
                            family,
                            12.0 * fscale,
                            600,
                            Rgba::new(1.0, 1.0, 1.0, 0.96),
                            TextAlign::Center,
                            crisp,
                        );
                        if pr.y + pr.h > view_y && pr.y < view_y + view_h {
                            self.widgets.push(HitItem {
                                rect: pr,
                                action: WidgetAction::SetGlassPreset(id),
                            });
                        }
                    }
                    y += 42.0;

                    // Accent Color Row (shown exclusively for Dynamic style!)
                    let dots_w = ACCENT_PALETTE.len() as f32 * 25.0;
                    let stack_acc = row_w - dots_w - 24.0 < 150.0;
                    let rh = if stack_acc { 68.0 } else { 48.0 };
                    r.fill_rounded_rect(inner_x, y, row_w, rh, 14.0, Rgba::new(1.0, 1.0, 1.0, 0.08));
                    let acc_lbl_w = if stack_acc {
                        row_w - 24.0
                    } else {
                        (row_w - dots_w - 28.0).max(110.0)
                    };
                    r.draw_text(
                        tr.accent_title,
                        inner_x + 12.0,
                        y + 7.0,
                        acc_lbl_w,
                        17.0,
                        family,
                        12.0 * fscale,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, 0.96),
                        TextAlign::Left,
                        crisp,
                    );
                    r.draw_text(
                        tr.accent_sub,
                        inner_x + 12.0,
                        y + 23.0,
                        acc_lbl_w,
                        16.0,
                        family,
                        10.6 * fscale,
                        base_w,
                        Rgba::new(1.0, 1.0, 1.0, 0.65),
                        TextAlign::Left,
                        crisp,
                    );
                    let dots_start = if stack_acc {
                        inner_x + 12.0
                    } else {
                        inner_x + row_w - dots_w - 8.0
                    };
                    let dots_y = if stack_acc { y + 43.0 } else { y + 14.0 };
                    for (i, hex) in ACCENT_PALETTE.iter().enumerate() {
                        let dr = RectF {
                            x: dots_start + i as f32 * 25.0,
                            y: dots_y,
                            w: 20.0,
                            h: 20.0,
                        };
                        let col = Rgba::from_hex(hex, 1.0);
                        let active = self.config.accent_color.eq_ignore_ascii_case(hex);
                        r.fill_circle(dr.x + 10.0, dr.y + 10.0, if active { 10.0 } else { 8.5 }, col);
                        if active {
                            r.draw_circle(
                                dr.x + 10.0,
                                dr.y + 10.0,
                                10.0,
                                2.0,
                                Rgba::new(1.0, 1.0, 1.0, 0.95),
                            );
                        }
                        if dr.y + dr.h > view_y && dr.y < view_y + view_h {
                            self.widgets.push(HitItem {
                                rect: dr,
                                action: WidgetAction::SetAccent(hex),
                            });
                        }
                    }
                    y += rh + 8.0;

                    // Glass Mode (Dark | Light | Auto Windows Theme)
                    r.draw_text(
                        tr.glass_theme_title,
                        inner_x,
                        y,
                        row_w,
                        18.0,
                        family,
                        11.5 * fscale,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, 0.88),
                        TextAlign::Left,
                        crisp,
                    );
                    y += 22.0;
                    let themes = [
                        ("dark", tr.glass_theme_dark),
                        ("light", tr.glass_theme_light),
                        ("auto", tr.glass_theme_auto),
                    ];
                    let th_w = (row_w - 16.0) / 3.0;
                    for (i, (tid, tlbl)) in themes.iter().enumerate() {
                        let tr_r = RectF {
                            x: inner_x + i as f32 * (th_w + 8.0),
                            y,
                            w: th_w,
                            h: 28.0,
                        };
                        let active = self.config.glass_theme == *tid;
                        let hov = tr_r.contains(self.mouse_x, self.mouse_y);
                        r.fill_rounded_rect(
                            tr_r.x,
                            tr_r.y,
                            tr_r.w,
                            tr_r.h,
                            10.0,
                            if active {
                                accent.with_alpha(0.28)
                            } else {
                                Rgba::new(1.0, 1.0, 1.0, if hov { 0.14 } else { 0.06 })
                            },
                        );
                        r.draw_rounded_rect(
                            tr_r.x,
                            tr_r.y,
                            tr_r.w,
                            tr_r.h,
                            10.0,
                            1.0,
                            if active {
                                accent.with_alpha(0.85)
                            } else {
                                Rgba::new(1.0, 1.0, 1.0, 0.14)
                            },
                        );
                        r.draw_text(
                            tlbl,
                            tr_r.x,
                            tr_r.y,
                            tr_r.w,
                            tr_r.h,
                            family,
                            11.2 * fscale,
                            600,
                            Rgba::new(1.0, 1.0, 1.0, 0.96),
                            TextAlign::Center,
                            crisp,
                        );
                        if tr_r.y + tr_r.h > view_y && tr_r.y < view_y + view_h {
                            self.widgets.push(HitItem {
                                rect: tr_r,
                                action: WidgetAction::SetGlassTheme(tid),
                            });
                        }
                    }
                    y += 38.0;

                    // Glass Tint Mode (Clear | Album | Ice | Violet | Warm) + Tint Strength
                    r.draw_text(
                        tr.glass_tint_title,
                        inner_x,
                        y,
                        row_w,
                        18.0,
                        family,
                        11.5 * fscale,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, 0.88),
                        TextAlign::Left,
                        crisp,
                    );
                    y += 22.0;
                    let tints = [
                        ("clear", tr.glass_tint_clear),
                        ("album", tr.glass_tint_album),
                        ("ice", tr.glass_tint_ice),
                        ("violet", tr.glass_tint_violet),
                        ("warm", tr.glass_tint_warm),
                    ];
                    let tm_w = (row_w - 24.0) / 5.0;
                    for (i, (mid, mlbl)) in tints.iter().enumerate() {
                        let mr = RectF {
                            x: inner_x + i as f32 * (tm_w + 6.0),
                            y,
                            w: tm_w,
                            h: 26.0,
                        };
                        let active = self.config.glass_tint_mode == *mid;
                        let hov = mr.contains(self.mouse_x, self.mouse_y);
                        r.fill_rounded_rect(
                            mr.x,
                            mr.y,
                            mr.w,
                            mr.h,
                            9.0,
                            if active {
                                accent.with_alpha(0.28)
                            } else {
                                Rgba::new(1.0, 1.0, 1.0, if hov { 0.14 } else { 0.06 })
                            },
                        );
                        r.draw_rounded_rect(
                            mr.x,
                            mr.y,
                            mr.w,
                            mr.h,
                            9.0,
                            1.0,
                            if active {
                                accent.with_alpha(0.85)
                            } else {
                                Rgba::new(1.0, 1.0, 1.0, 0.14)
                            },
                        );
                        r.draw_text(
                            mlbl,
                            mr.x,
                            mr.y,
                            mr.w,
                            mr.h,
                            family,
                            10.2 * fscale,
                            600,
                            Rgba::new(1.0, 1.0, 1.0, 0.96),
                            TextAlign::Center,
                            crisp,
                        );
                        if mr.y + mr.h > view_y && mr.y < view_y + view_h {
                            self.widgets.push(HitItem {
                                rect: mr,
                                action: WidgetAction::SetGlassTintMode(mid),
                            });
                        }
                    }
                    y += 36.0;

                    let ts_pct = (self.config.glass_tint_strength * 100.0).round();
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.glass_tint_str_title,
                        tr.glass_tint_str_sub,
                        SliderId::GlassTintStrength,
                        ts_pct,
                        0.0,
                        100.0,
                        FieldId::GlassTintStrength,
                        "%",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );

                    let amb = self.config.ambient_glow;
                    y = self.draw_toggle_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.ambient_title,
                        tr.ambient_sub,
                        amb,
                        WidgetAction::ToggleAmbientGlow,
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );
                }

                // Physical Glass Controls (applicable to translucent glass styles; omitted on opaque TE console)
                if style != UiStyle::IndustrialTe {
                    let op_pct = (self.config.glass_opacity * 100.0).round();
                    let op_sub = i18n::glass_opacity_sub(lang, op_pct);
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.glass_opacity_title,
                        &op_sub,
                        SliderId::GlassOpacity,
                        op_pct,
                        20.0,
                        88.0,
                        FieldId::GlassOpacity,
                        "%",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );

                    let sp_pct = (self.config.specular_intensity * 100.0).round();
                    let sp_sub = i18n::specular_sub(lang, sp_pct);
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.specular_title,
                        &sp_sub,
                        SliderId::Specular,
                        sp_pct,
                        0.0,
                        100.0,
                        FieldId::Specular,
                        "%",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );

                    // Backdrop Blur Radius (0..36 px)
                    let blur_v = self.config.glass_blur.round();
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.glass_blur_title,
                        tr.glass_blur_sub,
                        SliderId::GlassBlur,
                        blur_v,
                        0.0,
                        36.0,
                        FieldId::GlassBlur,
                        "px",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );

                    if matches!(style, UiStyle::ClassicLiquid | UiStyle::AuroraVelvet) {
                        // Prismatic Chromatic Rim (0..100%)
                        let pr_pct = (self.config.glass_prismatic * 100.0).round();
                        y = self.draw_slider_num_row(
                            r,
                            inner_x,
                            y,
                            row_w,
                            view_y,
                            view_h,
                            tr.glass_prismatic_title,
                            tr.glass_prismatic_sub,
                            SliderId::GlassPrismatic,
                            pr_pct,
                            0.0,
                            100.0,
                            FieldId::GlassPrismatic,
                            "%",
                            accent,
                            family,
                            fscale,
                            base_w,
                            crisp,
                        );
                    }

                    // Interactive Cursor Liquid Sheen toggle
                    let cs_on = self.config.glass_cursor_sheen;
                    y = self.draw_toggle_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.glass_cursor_sheen_title,
                        tr.glass_cursor_sheen_sub,
                        cs_on,
                        WidgetAction::ToggleCursorSheen,
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );

                    // Border Weight (0.5..2.2 px) & Corner Softness (50..135%)
                    let bw_v = self.config.glass_border_width;
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.glass_border_title,
                        tr.glass_border_sub,
                        SliderId::GlassBorderWidth,
                        bw_v,
                        0.5,
                        2.2,
                        FieldId::GlassBorderWidth,
                        "px",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );

                    let cs_pct = (self.config.glass_corner_softness * 100.0).round();
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.glass_corner_title,
                        tr.glass_corner_sub,
                        SliderId::GlassCornerSoftness,
                        cs_pct,
                        50.0,
                        135.0,
                        FieldId::GlassCornerSoftness,
                        "%",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );
                }

                let sh_pct = (self.config.shadow_intensity * 100.0).round();
                let sh_sub = i18n::shadow_sub(lang, sh_pct);
                y = self.draw_slider_num_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.shadow_title,
                    &sh_sub,
                    SliderId::Shadow,
                    sh_pct,
                    0.0,
                    100.0,
                    FieldId::Shadow,
                    "%",
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );
            }

            StudioTab::Island => {
                // Quick Style Switcher strip right inside Island tab too for effortless 1-click testing!
                let st_quick: [(&str, &str, Rgba); 4] = [
                    ("vision", tr.style_vision, Rgba::u8(79, 70, 229, 1.0)),
                    ("industrial", tr.style_industrial, Rgba::u8(255, 77, 0, 1.0)),
                    ("velvet", tr.style_velvet, Rgba::u8(251, 113, 133, 1.0)),
                    ("dynamic", tr.style_classic, dyn_col),
                ];
                let qw = (row_w - 18.0) / 4.0;
                for (i, (sid, slbl, scol)) in st_quick.iter().enumerate() {
                    let qr = RectF {
                        x: inner_x + i as f32 * (qw + 6.0),
                        y,
                        w: qw,
                        h: 28.0,
                    };
                    let act = self.is_style_id_active(sid);
                    let hov = qr.contains(self.mouse_x, self.mouse_y);
                    let qrad = if style == UiStyle::IndustrialTe { 4.0 } else { 10.0 };
                    r.fill_rounded_rect(
                        qr.x,
                        qr.y,
                        qr.w,
                        qr.h,
                        qrad,
                        if act {
                            scol.with_alpha(0.24)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, if hov { 0.14 } else { 0.07 })
                        },
                    );
                    r.draw_rounded_rect(
                        qr.x,
                        qr.y,
                        qr.w,
                        qr.h,
                        qrad,
                        1.0,
                        if act {
                            scol.with_alpha(0.88)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.14)
                        },
                    );
                    r.fill_circle(qr.x + 8.0, qr.y + 14.0, 2.8, *scol);
                    let q_avail = (qr.w - 14.0).max(28.0);
                    let mut q_sz = 9.8 * fscale;
                    let q_tw = r.measure_text_width(slbl, family, q_sz, 700);
                    if q_tw > q_avail {
                        q_sz = (q_sz * (q_avail / q_tw)).max(8.0);
                    }
                    r.draw_text(
                        slbl,
                        qr.x + 12.5,
                        qr.y,
                        q_avail,
                        qr.h,
                        family,
                        q_sz,
                        if act { 700 } else { 600 },
                        Rgba::new(1.0, 1.0, 1.0, 0.95),
                        TextAlign::Center,
                        crisp,
                    );
                    if qr.y + qr.h > view_y && qr.y < view_y + view_h {
                        self.widgets.push(HitItem {
                            rect: qr,
                            action: WidgetAction::SetUiStyle(sid),
                        });
                    }
                }
                y += 36.0;

                // 2-Column Bento Toggle Grid for all 7 Action Buttons (clean Bento cards with real Toggle Switches!)
                r.draw_text(
                    tr.top_btns_title,
                    inner_x + 2.0,
                    y,
                    row_w,
                    18.0,
                    family,
                    11.5 * fscale,
                    700,
                    accent.with_alpha(0.95),
                    TextAlign::Left,
                    crisp,
                );
                y += 22.0;

                let hk_matrix_lbl = format!(
                    "{} Cmd",
                    crate::services::power_suite::format_hotkey_label(
                        self.config.quick_cmd_mods,
                        self.config.quick_cmd_vk,
                    )
                );
                let top_toggles: [(&str, bool, u8); 10] = [
                    ("Caffeine", self.config.show_btn_caffeine, 0),
                    ("AirClip · LAN", self.config.show_btn_airclip, 1),
                    ("Screen OCR", self.config.show_btn_ocr, 5),
                    ("QR Scanner", self.config.show_btn_qr_scan, 7),
                    ("Color Picker", self.config.show_btn_color_picker, 6),
                    (tr.tab_calendar, self.config.show_btn_calendar, 8),
                    (&hk_matrix_lbl, self.config.show_btn_quick_cmd, 9),
                    ("Drawer (Apps)", self.config.show_btn_drawer, 2),
                    ("PC Boost", self.config.show_btn_boost, 3),
                    ("Audio Mixer", self.config.show_btn_audio, 4),
                ];
                let col_w = (row_w - 8.0) * 0.5;
                let card_r = if style == UiStyle::IndustrialTe { 5.0 } else { 12.0 };
                for (idx, (short_lbl, val, tid)) in top_toggles.iter().enumerate() {
                    let col = idx % 2;
                    let row = idx / 2;
                    let cx_t = inner_x + col as f32 * (col_w + 8.0);
                    let cy_t = y + row as f32 * 40.0;
                    let bw = col_w;
                    let br = RectF {
                        x: cx_t,
                        y: cy_t,
                        w: bw,
                        h: 34.0,
                    };
                    let hov = br.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(
                        br.x,
                        br.y,
                        br.w,
                        br.h,
                        card_r,
                        if hov {
                            Rgba::u8(18, 26, 42, 0.72)
                        } else {
                            Rgba::u8(13, 20, 34, 0.56)
                        },
                    );
                    r.draw_rounded_rect(
                        br.x,
                        br.y,
                        br.w,
                        br.h,
                        card_r,
                        1.0,
                        if *val {
                            accent.with_alpha(0.45)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, 0.11)
                        },
                    );
                    let ic_col = if *val {
                        accent
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, 0.65)
                    };
                    match *tid {
                        0 => draw_caffeine_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                        1 => draw_airclip_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                        5 => draw_ocr_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                        6 => draw_eyedropper_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                        7 => draw_qr_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                        8 => draw_calendar_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                        9 => draw_command_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                        2 => draw_apps_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                        3 => draw_boost_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                        _ => draw_speaker_output_icon(r, br.x + 15.0, br.y + 17.0, ic_col),
                    }
                    r.draw_text(
                        short_lbl,
                        br.x + 28.0,
                        br.y,
                        br.w - 72.0,
                        br.h,
                        family,
                        11.2 * fscale,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, 0.95),
                        TextAlign::Left,
                        crisp,
                    );
                    // Native Toggle Switch on right of Bento Tile
                    let sw = RectF {
                        x: br.x + br.w - 42.0,
                        y: br.y + 8.0,
                        w: 32.0,
                        h: 18.0,
                    };
                    let prev = r.set_light_adapt(0);
                    r.fill_rounded_rect(
                        sw.x,
                        sw.y,
                        sw.w,
                        sw.h,
                        9.0,
                        if *val {
                            accent.with_alpha(0.92)
                        } else if style == UiStyle::VisionPearl || style == UiStyle::IndustrialTe {
                            Rgba::u8(203, 213, 225, 0.95)
                        } else {
                            Rgba::u8(6, 10, 18, 0.72)
                        },
                    );
                    let kx = if *val { sw.x + 23.0 } else { sw.x + 9.0 };
                    r.fill_circle(kx, sw.y + 9.0, 6.8, Rgba::new(1.0, 1.0, 1.0, 0.99));
                    r.set_light_adapt(prev);

                    if br.y + br.h > view_y && br.y < view_y + view_h {
                        self.widgets.push(HitItem {
                            rect: br,
                            action: WidgetAction::ToggleTopBtn(*tid),
                        });
                    }
                }
                y += 5.0 * 40.0 + 4.0;

                let pos = self.config.dock_position.clone();
                y = self.draw_pills_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.align_title,
                    tr.align_sub,
                    &[
                        (
                            tr.align_taskbar,
                            pos == "taskbar-left",
                            WidgetAction::SetDockPosition("taskbar-left"),
                        ),
                        (
                            tr.align_center,
                            pos == "top-center",
                            WidgetAction::SetDockPosition("top-center"),
                        ),
                        (
                            tr.align_left,
                            pos == "top-left",
                            WidgetAction::SetDockPosition("top-left"),
                        ),
                        (
                            tr.align_right,
                            pos == "top-right",
                            WidgetAction::SetDockPosition("top-right"),
                        ),
                    ],
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let hover_open = self.config.hover_to_open;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.hover_open_title,
                    tr.hover_open_sub,
                    hover_open,
                    WidgetAction::ToggleHoverOpen,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                if hover_open {
                    let hd = self.config.hover_open_delay_ms as f32;
                    let hd_sub = i18n::hover_delay_sub(lang, self.config.hover_open_delay_ms);
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.hover_delay_title,
                        &hd_sub,
                        SliderId::HoverDelay,
                        hd,
                        0.0,
                        800.0,
                        FieldId::HoverDelay,
                        "ms",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );
                }

                let inst = self.config.instant_collapse;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.instant_collapse_title,
                    tr.instant_collapse_sub,
                    inst,
                    WidgetAction::ToggleInstantCollapse,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                if !inst {
                    let ac = self.config.auto_collapse_ms as f32;
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.auto_collapse_title,
                        if self.config.auto_collapse_ms == 0 {
                            tr.auto_collapse_manual
                        } else {
                            tr.auto_collapse_sub
                        },
                        SliderId::AutoCollapse,
                        ac,
                        0.0,
                        6000.0,
                        FieldId::AutoCollapse,
                        "ms",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );
                }

                let sc_pct = (self.config.scale * 100.0).round();
                let sc_sub = i18n::island_scale_sub(lang, sc_pct);
                y = self.draw_slider_num_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.scale_title,
                    &sc_sub,
                    SliderId::IslandScale,
                    sc_pct,
                    85.0,
                    125.0,
                    FieldId::IslandScale,
                    "%",
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                // Live Synced Lyrics + optional Idle Pill toggle
                let lyrics_on = self.config.show_lyrics;
                let lyrics_idle = self.config.show_lyrics_in_idle;
                let lyrics_icon = self.config.lyrics_show_icon;
                y = self.draw_pills_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.lyrics_title,
                    tr.lyrics_sub,
                    &[
                        (
                            if lyrics_on { tr.clock_shown } else { tr.clock_hidden },
                            lyrics_on,
                            WidgetAction::ToggleLyrics,
                        ),
                    ],
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                if lyrics_on {
                    y = self.draw_pills_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.lyrics_idle_title,
                        tr.lyrics_idle_sub,
                        &[
                            (tr.lyrics_icon, lyrics_icon, WidgetAction::ToggleLyricsIcon),
                            (
                                if lyrics_idle { tr.clock_shown } else { tr.clock_hidden },
                                lyrics_idle,
                                WidgetAction::ToggleLyricsInIdle,
                            ),
                        ],
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );

                    if lyrics_idle {
                        let idle_lines = self.config.lyrics_idle_lines.clamp(1, 3);
                        let dyn_w = self.config.lyrics_dynamic_width;
                        y = self.draw_pills_row(
                            r,
                            inner_x,
                            y,
                            row_w,
                            view_y,
                            view_h,
                            tr.lyrics_style_title,
                            tr.lyrics_style_sub,
                            &[
                                ("1", idle_lines == 1, WidgetAction::SetLyricsIdleLines(1)),
                                ("2", idle_lines == 2, WidgetAction::SetLyricsIdleLines(2)),
                                ("3", idle_lines == 3, WidgetAction::SetLyricsIdleLines(3)),
                                (
                                    if dyn_w {
                                        tr.lyrics_width_dyn
                                    } else {
                                        tr.lyrics_width_fixed
                                    },
                                    dyn_w,
                                    WidgetAction::ToggleLyricsDynamicWidth,
                                ),
                            ],
                            accent,
                            family,
                            fscale,
                            base_w,
                            crisp,
                        );

                        // 1-line transition style selector (ONLY shown & applied for 1-line mode; 2-3 lines use default!)
                        if idle_lines == 1 {
                            let lt = self.config.lyrics_transition.clone();
                            y = self.draw_pills_row(
                                r,
                                inner_x,
                                y,
                                row_w,
                                view_y,
                                view_h,
                                tr.lyrics_trans_title,
                                tr.lyrics_trans_sub,
                                &[
                                    (
                                        tr.trans_fade,
                                        lt == "fade",
                                        WidgetAction::SetLyricsTransition("fade"),
                                    ),
                                    (
                                        tr.trans_slide,
                                        lt == "slide",
                                        WidgetAction::SetLyricsTransition("slide"),
                                    ),
                                    (
                                        tr.trans_wipe,
                                        lt == "wipe",
                                        WidgetAction::SetLyricsTransition("wipe"),
                                    ),
                                    (
                                        tr.trans_none,
                                        lt == "none",
                                        WidgetAction::SetLyricsTransition("none"),
                                    ),
                                ],
                                accent,
                                family,
                                fscale,
                                base_w,
                                crisp,
                            );
                        }

                        // Lyric text alignment selector (Left | Center | Right)
                        let la = self.config.lyrics_align.clone();
                        y = self.draw_pills_row(
                            r,
                            inner_x,
                            y,
                            row_w,
                            view_y,
                            view_h,
                            tr.lyrics_align_title,
                            tr.lyrics_align_sub,
                            &[
                                (
                                    tr.lyrics_align_left,
                                    la == "left",
                                    WidgetAction::SetLyricsAlign("left"),
                                ),
                                (
                                    tr.lyrics_align_center,
                                    la != "left" && la != "right",
                                    WidgetAction::SetLyricsAlign("center"),
                                ),
                                (
                                    tr.lyrics_align_right,
                                    la == "right",
                                    WidgetAction::SetLyricsAlign("right"),
                                ),
                            ],
                            accent,
                            family,
                            fscale,
                            base_w,
                            crisp,
                        );
                    }

                    // Lyric transition speed slider + exact numeric input
                    let lspd = self.config.lyrics_transition_speed.clamp(0.3, 2.5);
                    let lspd_sub = i18n::lyrics_speed_sub(lang, lspd);
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.lyrics_speed_title,
                        &lspd_sub,
                        SliderId::LyricsTransSpeed,
                        lspd,
                        0.3,
                        2.5,
                        FieldId::LyricsTransSpeed,
                        "x",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );
                    // Lyric sync offset fine-tuner (-2.0s .. +2.0s)
                    let loff = self.config.lyrics_offset_secs.clamp(-2.0, 2.0);
                    let loff_sub = i18n::lyrics_offset_sub(lang, loff);
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.lyrics_offset_title,
                        &loff_sub,
                        SliderId::LyricsOffset,
                        loff,
                        -2.0,
                        2.0,
                        FieldId::LyricsOffset,
                        "s",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );
                }

                // Clock + 24h row
                let show_clk = self.config.show_clock;
                let c24 = self.config.clock_24h;
                y = self.draw_pills_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.clock_title,
                    tr.clock_sub,
                    &[
                        (
                            if c24 { "24h" } else { "12h" },
                            c24,
                            WidgetAction::ToggleClock24h,
                        ),
                        (
                            if show_clk { tr.clock_shown } else { tr.clock_hidden },
                            show_clk,
                            WidgetAction::ToggleClock,
                        ),
                    ],
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let weather_on = self.config.show_weather;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.weather_title,
                    tr.weather_sub,
                    weather_on,
                    WidgetAction::ToggleWeather,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );
                let sys_on = self.config.show_sys_stats;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.sys_stats_title,
                    tr.sys_stats_sub,
                    sys_on,
                    WidgetAction::ToggleSysStats,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let net_on = self.config.show_net_speed;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.net_speed_title,
                    tr.net_speed_sub,
                    net_on,
                    WidgetAction::ToggleNetSpeed,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let dday_on = self.config.show_dday_badge;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.dday_badge_title,
                    tr.dday_badge_sub,
                    dday_on,
                    WidgetAction::ToggleDDayBadge,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let qcmd_hk_on = self.config.enable_quick_cmd_hotkey;
                let cur_hk_lbl = crate::services::power_suite::format_hotkey_label(
                    self.config.quick_cmd_mods,
                    self.config.quick_cmd_vk,
                );
                let hk_status = if !qcmd_hk_on {
                    tr.hotkey_status_off
                } else if self.quick_hotkey_ok {
                    tr.hotkey_status_ok
                } else {
                    tr.hotkey_status_conflict
                };
                let hk_title_dyn =
                    format!("{}  [{} · {}]", tr.hotkey_qcmd_title, cur_hk_lbl, hk_status);
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    &hk_title_dyn,
                    tr.hotkey_qcmd_sub,
                    qcmd_hk_on,
                    WidgetAction::ToggleQuickCmdHotkey,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );
                if qcmd_hk_on {
                    use crate::services::power_suite::{MOD_ALT_FLAG, MOD_CTRL_FLAG, VK_SPACE_KEY};
                    let cur_pair = (self.config.quick_cmd_mods & 0x0F, self.config.quick_cmd_vk);
                    let is_preset = matches!(
                        cur_pair,
                        (MOD_ALT_FLAG, VK_SPACE_KEY)
                            | (MOD_ALT_FLAG, 0x51)
                            | (MOD_CTRL_FLAG, VK_SPACE_KEY)
                    );
                    let rec_lbl = if self.recording_hotkey {
                        tr.hotkey_recording.to_string()
                    } else if !is_preset {
                        format!("{} ({})", cur_hk_lbl, tr.hotkey_record_btn)
                    } else {
                        tr.hotkey_record_btn.to_string()
                    };
                    y = self.draw_pills_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.hotkey_bind_title,
                        tr.hotkey_bind_sub,
                        &[
                            (
                                "Alt+Space",
                                !self.recording_hotkey && cur_pair == (MOD_ALT_FLAG, VK_SPACE_KEY),
                                WidgetAction::SetQuickHotkeyPreset(MOD_ALT_FLAG, VK_SPACE_KEY),
                            ),
                            (
                                "Alt+Q",
                                !self.recording_hotkey && cur_pair == (MOD_ALT_FLAG, 0x51),
                                WidgetAction::SetQuickHotkeyPreset(MOD_ALT_FLAG, 0x51),
                            ),
                            (
                                "Ctrl+Space",
                                !self.recording_hotkey && cur_pair == (MOD_CTRL_FLAG, VK_SPACE_KEY),
                                WidgetAction::SetQuickHotkeyPreset(MOD_CTRL_FLAG, VK_SPACE_KEY),
                            ),
                            (
                                &rec_lbl,
                                self.recording_hotkey || !is_preset,
                                WidgetAction::StartRecordQuickHotkey,
                            ),
                        ],
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );
                }

                let air_disc_on = self.config.airclip_discoverable;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.airclip_discover_title,
                    tr.airclip_discover_sub,
                    air_disc_on,
                    WidgetAction::ToggleAirClipDiscoverable,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let air_sync_on = self.config.airclip_auto_clip_sync;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.airclip_sync_title,
                    tr.airclip_sync_sub,
                    air_sync_on,
                    WidgetAction::ToggleAirClipAutoSync,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let bat_on = self.config.show_battery;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.battery_title,
                    tr.battery_sub,
                    bat_on,
                    WidgetAction::ToggleBattery,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let priv_on = self.config.show_privacy_dots;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.privacy_dots_title,
                    tr.privacy_dots_sub,
                    priv_on,
                    WidgetAction::TogglePrivacyDots,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let notif_on = self.config.show_notifications;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.notif_title,
                    tr.notif_sub,
                    notif_on,
                    WidgetAction::ToggleNotifications,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                if notif_on {
                    let secs = ((self.config.notif_duration_ms + 500) / 1000).clamp(2, 15);
                    let nd_sub = i18n::notif_duration_sub(lang, secs);
                    y = self.draw_slider_num_row(
                        r,
                        inner_x,
                        y,
                        row_w,
                        view_y,
                        view_h,
                        tr.notif_duration_title,
                        &nd_sub,
                        SliderId::NotifDuration,
                        secs as f32,
                        2.0,
                        15.0,
                        FieldId::NotifDuration,
                        "s",
                        accent,
                        family,
                        fscale,
                        base_w,
                        crisp,
                    );
                }

                let fs_hide = self.config.fullscreen_auto_hide;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.fullscreen_hide_title,
                    tr.fullscreen_hide_sub,
                    fs_hide,
                    WidgetAction::ToggleFullscreenHide,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let ghost_on = self.config.ghost_mode;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.ghost_mode_title,
                    tr.ghost_mode_sub,
                    ghost_on,
                    WidgetAction::ToggleGhostMode,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                let startup_on = self.config.start_with_windows;
                y = self.draw_toggle_row(
                    r,
                    inner_x,
                    y,
                    row_w,
                    view_y,
                    view_h,
                    tr.startup_title,
                    tr.startup_sub,
                    startup_on,
                    WidgetAction::ToggleStartWithWindows,
                    accent,
                    family,
                    fscale,
                    base_w,
                    crisp,
                );

                // Reset row
                let rrow_h = 46.0;
                let rst_txt_w = (row_w - 94.0).max(120.0);
                r.fill_rounded_rect(inner_x, y, row_w, rrow_h, 14.0, Rgba::new(1.0, 1.0, 1.0, 0.08));
                r.draw_text(
                    tr.reset_title,
                    inner_x + 12.0,
                    y + 7.0,
                    rst_txt_w,
                    17.0,
                    family,
                    12.0 * fscale,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, 0.96),
                    TextAlign::Left,
                    crisp,
                );
                r.draw_text(
                    tr.reset_sub,
                    inner_x + 12.0,
                    y + 23.0,
                    rst_txt_w,
                    16.0,
                    family,
                    10.6 * fscale,
                    base_w,
                    Rgba::new(1.0, 1.0, 1.0, 0.65),
                    TextAlign::Left,
                    crisp,
                );
                let reset_btn = RectF {
                    x: inner_x + row_w - 76.0,
                    y: y + 10.0,
                    w: 66.0,
                    h: 26.0,
                };
                let rhov = reset_btn.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    reset_btn.x,
                    reset_btn.y,
                    reset_btn.w,
                    reset_btn.h,
                    10.0,
                    Rgba::u8(248, 113, 113, if rhov { 0.34 } else { 0.22 }),
                );
                r.draw_text(
                    tr.reset_btn,
                    reset_btn.x,
                    reset_btn.y,
                    reset_btn.w,
                    reset_btn.h,
                    family,
                    11.5 * fscale,
                    700,
                    Rgba::u8(254, 202, 202, 1.0),
                    TextAlign::Center,
                    crisp,
                );
                if reset_btn.y + reset_btn.h > view_y && reset_btn.y < view_y + view_h {
                    self.widgets.push(HitItem {
                        rect: reset_btn,
                        action: WidgetAction::ResetConfig,
                    });
                }
                y += rrow_h + 6.0;
            }
            StudioTab::Cleaner => {
                self.render_cleaner_tab(
                    r,
                    inner_x,
                    &mut y,
                    row_w,
                    view_y,
                    view_h,
                    family,
                    fscale,
                    crisp,
                    accent,
                    lang,
                    tr,
                );
            }
            StudioTab::Borderless => {
                self.render_borderless_tab(
                    r,
                    inner_x,
                    &mut y,
                    row_w,
                    view_y,
                    view_h,
                    family,
                    fscale,
                    base_w,
                    crisp,
                    accent,
                    tr,
                );
            }
        }
        }

        let content_h = y - start_y;
        self.max_scroll = (content_h - view_h).max(0.0);
        if self.scroll_y > self.max_scroll {
            self.scroll_y = self.max_scroll;
        }

        r.pop_rect_clip();
    }

    #[allow(clippy::too_many_arguments)]
    fn render_borderless_tab(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: &mut f32,
        w: f32,
        view_y: f32,
        view_h: f32,
        family: &str,
        fscale: f32,
        base_w: u16,
        crisp: bool,
        accent: Rgba,
        tr: &i18n::Strings,
    ) {
        let style = self.ui_style();
        let rad: f32 = if style == UiStyle::IndustrialTe { 4.0 } else { 11.0 };
        let hit_vis = |rr: RectF| rr.y + rr.h > view_y && rr.y < view_y + view_h;

        // 1. Master Toggle: Enable / Disable Mouse & Keyboard Without Borders
        let bl_on = self.config.borderless_enabled;
        *y = self.draw_toggle_row(
            r,
            x,
            *y,
            w,
            view_y,
            view_h,
            tr.bl_enable_title,
            tr.bl_enable_sub,
            bl_on,
            WidgetAction::BorderlessToggle,
            accent,
            family,
            fscale,
            base_w,
            crisp,
        );

        // Live Connection Status / Error Banner right inside Borderless tab!
        if let Some((ref st_msg, level)) = self.borderless_status {
            let (bg, bd, fg) = match level {
                1 => (
                    Rgba::u8(52, 211, 153, 0.18),
                    Rgba::u8(52, 211, 153, 0.50),
                    Rgba::u8(167, 243, 208, 0.98),
                ),
                2 => (
                    Rgba::u8(248, 113, 113, 0.20),
                    Rgba::u8(248, 113, 113, 0.56),
                    Rgba::u8(254, 202, 202, 0.98),
                ),
                _ => (
                    Rgba::u8(251, 191, 36, 0.16),
                    Rgba::u8(251, 191, 36, 0.45),
                    Rgba::u8(254, 240, 138, 0.98),
                ),
            };
            let sr = RectF { x, y: *y, w, h: 26.0 };
            r.fill_rounded_rect(sr.x, sr.y, sr.w, sr.h, rad, bg);
            r.draw_rounded_rect(sr.x, sr.y, sr.w, sr.h, rad, 1.0, bd);
            r.draw_text(
                st_msg,
                sr.x + 10.0,
                sr.y,
                sr.w - 20.0,
                sr.h,
                family,
                9.2 * fscale,
                700,
                fg,
                TextAlign::Left,
                crisp,
            );
            *y += 32.0;
        }

        // Emergency Escape Banner (Always visible for safety!)
        let esc_r = RectF { x, y: *y, w, h: 26.0 };
        r.fill_rounded_rect(esc_r.x, esc_r.y, esc_r.w, esc_r.h, rad, Rgba::u8(56, 189, 248, 0.14));
        r.draw_rounded_rect(esc_r.x, esc_r.y, esc_r.w, esc_r.h, rad, 1.0, Rgba::u8(56, 189, 248, 0.34));
        r.draw_text(
            tr.bl_escape_hint,
            esc_r.x + 10.0,
            esc_r.y,
            esc_r.w - 20.0,
            esc_r.h,
            family,
            9.2 * fscale,
            600,
            Rgba::new(0.88, 0.96, 1.0, 0.95),
            TextAlign::Left,
            crisp,
        );
        *y += 32.0;

        // 2. Security Key Card (HMAC-SHA256 Authenticated Encryption)
        let key_card = RectF { x, y: *y, w, h: 64.0 };
        r.fill_rounded_rect(key_card.x, key_card.y, key_card.w, key_card.h, rad, Rgba::new(1.0, 1.0, 1.0, 0.06));
        r.draw_rounded_rect(key_card.x, key_card.y, key_card.w, key_card.h, rad, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.12));
        r.draw_text(
            tr.bl_key_title,
            key_card.x + 10.0,
            key_card.y + 6.0,
            key_card.w - 20.0,
            16.0,
            family,
            9.8 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.94),
            TextAlign::Left,
            crisp,
        );

        let new_w = (r.measure_text_width(tr.bl_key_new, family, 8.8 * fscale, 700) + 12.0).max(54.0);
        let paste_w = (r.measure_text_width(tr.bl_key_paste, family, 8.8 * fscale, 700) + 12.0).max(40.0);
        let copy_w = (r.measure_text_width(tr.bl_key_copy, family, 8.8 * fscale, 700) + 12.0).max(42.0);
        let key_inp = RectF {
            x: key_card.x + 10.0,
            y: key_card.y + 28.0,
            w: (key_card.w - new_w - paste_w - copy_w - 32.0).max(96.0),
            h: 26.0,
        };
        let key_foc = self.focused_field == Some(FieldId::BorderlessKey);
        r.fill_rounded_rect(
            key_inp.x,
            key_inp.y,
            key_inp.w,
            key_inp.h,
            7.0,
            Rgba::new(0.0, 0.0, 0.0, if key_foc { 0.42 } else { 0.24 }),
        );
        r.draw_rounded_rect(
            key_inp.x,
            key_inp.y,
            key_inp.w,
            key_inp.h,
            7.0,
            1.0,
            if key_foc { accent } else { Rgba::new(1.0, 1.0, 1.0, 0.16) },
        );
        let key_disp = if key_foc {
            format!("{}{}|", self.edit_buffer, self.ime_comp)
        } else {
            self.config.borderless_security_key.clone()
        };
        r.draw_text(
            &key_disp,
            key_inp.x + 8.0,
            key_inp.y,
            key_inp.w - 16.0,
            key_inp.h,
            "Consolas",
            10.2 * fscale,
            700,
            Rgba::u8(167, 243, 208, 0.98),
            TextAlign::Left,
            crisp,
        );
        if hit_vis(key_inp) {
            self.widgets.push(HitItem {
                rect: key_inp,
                action: WidgetAction::FocusField(FieldId::BorderlessKey),
            });
        }

        let copy_r = RectF {
            x: key_inp.x + key_inp.w + 5.0,
            y: key_inp.y,
            w: copy_w,
            h: 26.0,
        };
        let key_copied = self
            .clip_copied_flash
            .as_ref()
            .map(|(s, _)| s == &self.config.borderless_security_key)
            .unwrap_or(false);
        r.fill_rounded_rect(
            copy_r.x,
            copy_r.y,
            copy_r.w,
            copy_r.h,
            7.0,
            Rgba::u8(52, 211, 153, if key_copied { 0.42 } else { 0.22 }),
        );
        r.draw_text(
            if key_copied { tr.clip_copied } else { tr.bl_key_copy },
            copy_r.x,
            copy_r.y,
            copy_r.w,
            copy_r.h,
            family,
            9.0 * fscale,
            700,
            Rgba::u8(167, 243, 208, 1.0),
            TextAlign::Center,
            crisp,
        );
        if hit_vis(copy_r) {
            self.widgets.push(HitItem {
                rect: copy_r,
                action: WidgetAction::BorderlessCopyKey,
            });
        }

        let paste_r = RectF {
            x: copy_r.x + copy_r.w + 4.0,
            y: key_inp.y,
            w: paste_w,
            h: 26.0,
        };
        r.fill_rounded_rect(paste_r.x, paste_r.y, paste_r.w, paste_r.h, 7.0, Rgba::u8(56, 189, 248, 0.24));
        r.draw_text(
            tr.bl_key_paste,
            paste_r.x,
            paste_r.y,
            paste_r.w,
            paste_r.h,
            family,
            8.8 * fscale,
            700,
            Rgba::u8(186, 230, 253, 0.98),
            TextAlign::Center,
            crisp,
        );
        if hit_vis(paste_r) {
            self.widgets.push(HitItem {
                rect: paste_r,
                action: WidgetAction::BorderlessPasteKey,
            });
        }

        let new_r = RectF {
            x: paste_r.x + paste_r.w + 4.0,
            y: key_inp.y,
            w: new_w,
            h: 26.0,
        };
        r.fill_rounded_rect(new_r.x, new_r.y, new_r.w, new_r.h, 7.0, accent.with_alpha(0.26));
        r.draw_text(
            tr.bl_key_new,
            new_r.x,
            new_r.y,
            new_r.w,
            new_r.h,
            family,
            9.0 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.96),
            TextAlign::Center,
            crisp,
        );
        if hit_vis(new_r) {
            self.widgets.push(HitItem {
                rect: new_r,
                action: WidgetAction::BorderlessNewKey,
            });
        }
        *y += 72.0;

        // 3. Visual Dual-Screen Placement Matrix (PowerToys MWB Signature Layout)
        let lay_card = RectF { x, y: *y, w, h: 102.0 };
        r.fill_rounded_rect(lay_card.x, lay_card.y, lay_card.w, lay_card.h, rad, Rgba::new(1.0, 1.0, 1.0, 0.06));
        r.draw_rounded_rect(lay_card.x, lay_card.y, lay_card.w, lay_card.h, rad, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.12));
        r.draw_text(
            tr.bl_layout_title,
            lay_card.x + 10.0,
            lay_card.y + 6.0,
            lay_card.w - 20.0,
            16.0,
            family,
            9.8 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.94),
            TextAlign::Left,
            crisp,
        );

        // Edge direction pills: [Left | Right | Top | Bottom]
        let edges = [
            (EDGE_LEFT, tr.bl_edge_left),
            (EDGE_RIGHT, tr.bl_edge_right),
            (EDGE_TOP, tr.bl_edge_top),
            (EDGE_BOTTOM, tr.bl_edge_bottom),
        ];
        let ew = (lay_card.w - 20.0 - 15.0) / 4.0;
        for (idx, (eid, elbl)) in edges.iter().enumerate() {
            let er = RectF {
                x: lay_card.x + 10.0 + idx as f32 * (ew + 5.0),
                y: lay_card.y + 26.0,
                w: ew,
                h: 22.0,
            };
            let active = self.config.borderless_remote_edge == *eid;
            r.fill_rounded_rect(
                er.x,
                er.y,
                er.w,
                er.h,
                6.0,
                if active { accent.with_alpha(0.90) } else { Rgba::new(1.0, 1.0, 1.0, 0.09) },
            );
            r.draw_text(
                elbl,
                er.x,
                er.y,
                er.w,
                er.h,
                family,
                9.0 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, if active { 0.99 } else { 0.78 }),
                TextAlign::Center,
                crisp,
            );
            if hit_vis(er) {
                self.widgets.push(HitItem {
                    rect: er,
                    action: WidgetAction::BorderlessSetEdge(*eid),
                });
            }
        }

        // Visual Monitor Preview Box (adapts to Horizontal Left/Right and Vertical Top/Bottom)
        let mon_y = lay_card.y + 54.0;
        let mon_h = 38.0;
        let cx_mid = lay_card.x + lay_card.w * 0.5;
        if matches!(self.config.borderless_remote_edge, EDGE_TOP | EDGE_BOTTOM) {
            let v_w = 136.0;
            let v_h = 16.0;
            let v_gap = 6.0;
            let (top_lbl, bot_lbl, top_is_local) = if self.config.borderless_remote_edge == EDGE_TOP {
                (tr.bl_remote_pc, tr.bl_this_pc, false)
            } else {
                (tr.bl_this_pc, tr.bl_remote_pc, true)
            };
            let mt = RectF { x: cx_mid - v_w * 0.5, y: mon_y, w: v_w, h: v_h };
            let mb = RectF { x: cx_mid - v_w * 0.5, y: mon_y + v_h + v_gap, w: v_w, h: v_h };
            r.fill_rounded_rect(
                mt.x,
                mt.y,
                mt.w,
                mt.h,
                5.0,
                if top_is_local { accent.with_alpha(0.24) } else { Rgba::u8(52, 211, 153, 0.18) },
            );
            r.draw_rounded_rect(
                mt.x,
                mt.y,
                mt.w,
                mt.h,
                5.0,
                1.2,
                if top_is_local { accent.with_alpha(0.75) } else { Rgba::u8(52, 211, 153, 0.55) },
            );
            r.draw_text(top_lbl, mt.x, mt.y, mt.w, mt.h, family, 8.4 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Center, crisp);

            r.fill_rounded_rect(
                mb.x,
                mb.y,
                mb.w,
                mb.h,
                5.0,
                if !top_is_local { accent.with_alpha(0.24) } else { Rgba::u8(52, 211, 153, 0.18) },
            );
            r.draw_rounded_rect(
                mb.x,
                mb.y,
                mb.w,
                mb.h,
                5.0,
                1.2,
                if !top_is_local { accent.with_alpha(0.75) } else { Rgba::u8(52, 211, 153, 0.55) },
            );
            r.draw_text(bot_lbl, mb.x, mb.y, mb.w, mb.h, family, 8.4 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Center, crisp);
            r.fill_circle(cx_mid, mon_y + v_h + v_gap * 0.5, 2.3, Rgba::u8(52, 211, 153, 1.0));
        } else {
            let mon_w = 112.0;
            let gap = 26.0;
            let (left_lbl, right_lbl, left_is_local) = if self.config.borderless_remote_edge == EDGE_LEFT {
                (tr.bl_remote_pc, tr.bl_this_pc, false)
            } else {
                (tr.bl_this_pc, tr.bl_remote_pc, true)
            };
            let ml = RectF { x: cx_mid - gap * 0.5 - mon_w, y: mon_y, w: mon_w, h: mon_h };
            let mr = RectF { x: cx_mid + gap * 0.5, y: mon_y, w: mon_w, h: mon_h };
            r.fill_rounded_rect(
                ml.x,
                ml.y,
                ml.w,
                ml.h,
                8.0,
                if left_is_local { accent.with_alpha(0.24) } else { Rgba::u8(52, 211, 153, 0.18) },
            );
            r.draw_rounded_rect(
                ml.x,
                ml.y,
                ml.w,
                ml.h,
                8.0,
                1.2,
                if left_is_local { accent.with_alpha(0.75) } else { Rgba::u8(52, 211, 153, 0.55) },
            );
            r.draw_text(left_lbl, ml.x, ml.y, ml.w, ml.h, family, 9.2 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Center, crisp);

            r.fill_rounded_rect(
                mr.x,
                mr.y,
                mr.w,
                mr.h,
                8.0,
                if !left_is_local { accent.with_alpha(0.24) } else { Rgba::u8(52, 211, 153, 0.18) },
            );
            r.draw_rounded_rect(
                mr.x,
                mr.y,
                mr.w,
                mr.h,
                8.0,
                1.2,
                if !left_is_local { accent.with_alpha(0.75) } else { Rgba::u8(52, 211, 153, 0.55) },
            );
            r.draw_text(right_lbl, mr.x, mr.y, mr.w, mr.h, family, 9.2 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Center, crisp);

            // Crossing arrow between screens
            let ay = mon_y + mon_h * 0.5;
            r.draw_line(ml.x + ml.w + 4.0, ay, mr.x - 4.0, ay, 1.6, Rgba::u8(52, 211, 153, 0.95));
            r.fill_circle(cx_mid, ay, 2.8, Rgba::u8(52, 211, 153, 1.0));
        }
        *y += 110.0;

        // 4. LAN Borderless PCs + Manual IP Connect
        let peer_cnt = self.borderless_peers.len().min(4);
        let list_h = if peer_cnt == 0 { 22.0 } else { peer_cnt as f32 * 30.0 };
        let peers_card_h = 30.0 + 30.0 + list_h + 8.0;
        let pc_card = RectF { x, y: *y, w, h: peers_card_h };
        r.fill_rounded_rect(pc_card.x, pc_card.y, pc_card.w, pc_card.h, rad, Rgba::new(1.0, 1.0, 1.0, 0.06));
        r.draw_rounded_rect(pc_card.x, pc_card.y, pc_card.w, pc_card.h, rad, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.12));

        let scan_w = (r.measure_text_width(tr.airclip_scan_peers, family, 8.8 * fscale, 700) + 14.0).max(46.0);
        r.draw_text(
            tr.bl_peers_title,
            pc_card.x + 10.0,
            pc_card.y + 6.0,
            pc_card.w - scan_w - 28.0,
            18.0,
            family,
            9.8 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.94),
            TextAlign::Left,
            crisp,
        );
        let sc_r = RectF {
            x: pc_card.x + pc_card.w - scan_w - 10.0,
            y: pc_card.y + 5.0,
            w: scan_w,
            h: 20.0,
        };
        r.fill_rounded_rect(sc_r.x, sc_r.y, sc_r.w, sc_r.h, 6.0, accent.with_alpha(0.24));
        r.draw_text(tr.airclip_scan_peers, sc_r.x, sc_r.y, sc_r.w, sc_r.h, family, 8.8 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.96), TextAlign::Center, crisp);
        if hit_vis(sc_r) {
            self.widgets.push(HitItem {
                rect: sc_r,
                action: WidgetAction::BorderlessScanPeers,
            });
        }

        // Manual IP input + Connect button
        let conn_w = (r.measure_text_width(tr.bl_connect, family, 9.0 * fscale, 700) + 14.0).max(58.0);
        let h_inp = RectF {
            x: pc_card.x + 10.0,
            y: pc_card.y + 30.0,
            w: (pc_card.w - conn_w - 26.0).max(110.0),
            h: 24.0,
        };
        let hfoc = self.focused_field == Some(FieldId::BorderlessHost);
        r.fill_rounded_rect(h_inp.x, h_inp.y, h_inp.w, h_inp.h, 7.0, Rgba::new(0.0, 0.0, 0.0, if hfoc { 0.40 } else { 0.22 }));
        r.draw_rounded_rect(h_inp.x, h_inp.y, h_inp.w, h_inp.h, 7.0, 1.0, if hfoc { accent } else { Rgba::new(1.0, 1.0, 1.0, 0.14) });
        let h_txt = if hfoc {
            format!("{}{}|", self.edit_buffer, self.ime_comp)
        } else if self.borderless_host_draft.is_empty() {
            tr.bl_host_ph.to_string()
        } else {
            self.borderless_host_draft.clone()
        };
        r.draw_text(
            &h_txt,
            h_inp.x + 8.0,
            h_inp.y,
            h_inp.w - 14.0,
            h_inp.h,
            family,
            9.0 * fscale,
            500,
            if !hfoc && self.borderless_host_draft.is_empty() {
                Rgba::new(1.0, 1.0, 1.0, 0.42)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.95)
            },
            TextAlign::Left,
            crisp,
        );
        if hit_vis(h_inp) {
            self.widgets.push(HitItem {
                rect: h_inp,
                action: WidgetAction::FocusField(FieldId::BorderlessHost),
            });
        }
        let cb_r = RectF {
            x: h_inp.x + h_inp.w + 6.0,
            y: h_inp.y,
            w: conn_w,
            h: 24.0,
        };
        r.fill_rounded_rect(cb_r.x, cb_r.y, cb_r.w, cb_r.h, 7.0, Rgba::u8(52, 211, 153, 0.90));
        r.draw_text(tr.bl_connect, cb_r.x, cb_r.y, cb_r.w, cb_r.h, family, 9.0 * fscale, 700, Rgba::u8(5, 32, 22, 0.98), TextAlign::Center, crisp);
        if hit_vis(cb_r) {
            self.widgets.push(HitItem {
                rect: cb_r,
                action: WidgetAction::BorderlessConnectManual,
            });
        }

        let mut py = pc_card.y + 60.0;
        if peer_cnt == 0 {
            r.draw_text(
                tr.bl_peers_empty,
                pc_card.x + 10.0,
                py,
                pc_card.w - 20.0,
                18.0,
                family,
                8.8 * fscale,
                500,
                Rgba::new(1.0, 1.0, 1.0, 0.56),
                TextAlign::Left,
                crisp,
            );
        } else {
            let peers_snap: Vec<BorderlessPeer> = self.borderless_peers.iter().take(4).cloned().collect();
            for p in peers_snap {
                let pr = RectF { x: pc_card.x + 10.0, y: py, w: pc_card.w - 20.0, h: 25.0 };
                r.fill_rounded_rect(pr.x, pr.y, pr.w, pr.h, 7.0, Rgba::new(1.0, 1.0, 1.0, 0.06));
                let dot_c = if p.connected {
                    Rgba::u8(52, 211, 153, 1.0)
                } else {
                    Rgba::u8(251, 191, 36, 0.95)
                };
                r.fill_circle(pr.x + 10.0, pr.y + 12.5, 3.2, dot_c);
                let act_lbl = if p.connected {
                    if self.borderless_active_remote.is_some() {
                        tr.bl_return_local
                    } else {
                        tr.bl_control_now
                    }
                } else {
                    tr.bl_connect
                };
                let act_w = (r.measure_text_width(act_lbl, family, 8.6 * fscale, 700) + 14.0).max(58.0);
                let pline = format!("{}  ·  {}:{}", p.name, p.ip, p.port);
                r.draw_text(
                    &pline,
                    pr.x + 20.0,
                    pr.y,
                    (pr.w - act_w - 28.0).max(60.0),
                    pr.h,
                    family,
                    9.0 * fscale,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, 0.94),
                    TextAlign::Left,
                    crisp,
                );
                let ab = RectF {
                    x: pr.x + pr.w - act_w - 4.0,
                    y: pr.y + 3.0,
                    w: act_w,
                    h: 19.0,
                };
                r.fill_rounded_rect(
                    ab.x,
                    ab.y,
                    ab.w,
                    ab.h,
                    6.0,
                    if p.connected { Rgba::u8(52, 211, 153, 0.88) } else { accent.with_alpha(0.30) },
                );
                r.draw_text(
                    act_lbl,
                    ab.x,
                    ab.y,
                    ab.w,
                    ab.h,
                    family,
                    8.6 * fscale,
                    700,
                    if p.connected { Rgba::u8(5, 32, 22, 0.98) } else { Rgba::new(1.0, 1.0, 1.0, 0.96) },
                    TextAlign::Center,
                    crisp,
                );
                if hit_vis(ab) {
                    let action = if p.connected {
                        if self.borderless_active_remote.is_some() {
                            WidgetAction::BorderlessReturnLocal
                        } else {
                            WidgetAction::BorderlessSwitchRemote
                        }
                    } else {
                        WidgetAction::BorderlessConnectHost(format!("{}:{}", p.ip, p.port))
                    };
                    self.widgets.push(HitItem { rect: ab, action });
                }
                py += 30.0;
            }
        }
        *y += peers_card_h + 8.0;

        // 5. Borderless Audio Bridge (Real-Time Encrypted LAN Speaker & Virtual Mic for Headless/Speakerless PCs)
        let aud_hdr = RectF { x, y: *y, w, h: 24.0 };
        let rescan_w = (r.measure_text_width(tr.airclip_scan_peers, family, 8.6 * fscale, 700) + 14.0).max(46.0);
        r.draw_text(
            tr.bl_audio_title,
            aud_hdr.x + 2.0,
            aud_hdr.y,
            aud_hdr.w - rescan_w - 10.0,
            aud_hdr.h,
            family,
            10.2 * fscale,
            700,
            Rgba::u8(167, 243, 208, 0.96),
            TextAlign::Left,
            crisp,
        );
        let aud_sc_r = RectF {
            x: aud_hdr.x + aud_hdr.w - rescan_w,
            y: aud_hdr.y + 2.0,
            w: rescan_w,
            h: 20.0,
        };
        r.fill_rounded_rect(
            aud_sc_r.x,
            aud_sc_r.y,
            aud_sc_r.w,
            aud_sc_r.h,
            6.0,
            accent.with_alpha(0.24),
        );
        r.draw_text(
            tr.airclip_scan_peers,
            aud_sc_r.x,
            aud_sc_r.y,
            aud_sc_r.w,
            aud_sc_r.h,
            family,
            8.6 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.95),
            TextAlign::Center,
            crisp,
        );
        if hit_vis(aud_sc_r) {
            self.widgets.push(HitItem {
                rect: aud_sc_r,
                action: WidgetAction::BorderlessRefreshAudio,
            });
        }
        *y += 26.0;

        let spk_on = self.config.borderless_audio_speaker;
        *y = self.draw_toggle_row(
            r,
            x,
            *y,
            w,
            view_y,
            view_h,
            tr.bl_spk_title,
            tr.bl_spk_sub,
            spk_on,
            WidgetAction::BorderlessToggleAudioSpeaker,
            accent,
            family,
            fscale,
            base_w,
            crisp,
        );

        if spk_on {
            let spk_bar = RectF { x, y: *y - 2.0, w, h: 24.0 };
            if !self.borderless_audio_diag.has_any_render {
                r.fill_rounded_rect(spk_bar.x, spk_bar.y, spk_bar.w, spk_bar.h, rad, Rgba::u8(251, 191, 36, 0.16));
                r.draw_rounded_rect(spk_bar.x, spk_bar.y, spk_bar.w, spk_bar.h, rad, 1.0, Rgba::u8(251, 191, 36, 0.45));
                r.draw_text(
                    tr.bl_spk_no_dev,
                    spk_bar.x + 10.0,
                    spk_bar.y,
                    spk_bar.w - 20.0,
                    spk_bar.h,
                    family,
                    8.8 * fscale,
                    600,
                    Rgba::u8(254, 240, 138, 0.98),
                    TextAlign::Left,
                    crisp,
                );
            } else if self.borderless_audio_diag.single_cable_conflict {
                r.fill_rounded_rect(spk_bar.x, spk_bar.y, spk_bar.w, spk_bar.h, rad, Rgba::u8(251, 191, 36, 0.16));
                r.draw_rounded_rect(spk_bar.x, spk_bar.y, spk_bar.w, spk_bar.h, rad, 1.0, Rgba::u8(251, 191, 36, 0.45));
                r.draw_text(
                    tr.bl_cable_conflict,
                    spk_bar.x + 10.0,
                    spk_bar.y,
                    spk_bar.w - 20.0,
                    spk_bar.h,
                    family,
                    8.7 * fscale,
                    600,
                    Rgba::u8(254, 240, 138, 0.98),
                    TextAlign::Left,
                    crisp,
                );
            } else {
                r.fill_rounded_rect(spk_bar.x, spk_bar.y, spk_bar.w, spk_bar.h, rad, Rgba::u8(52, 211, 153, 0.15));
                r.draw_rounded_rect(spk_bar.x, spk_bar.y, spk_bar.w, spk_bar.h, rad, 1.0, Rgba::u8(52, 211, 153, 0.44));
                let live_tag = if self.borderless_peer_spk_live {
                    "  ·  12ms LIVE"
                } else {
                    ""
                };
                let spk_msg = format!(
                    "✓ {} {}{}",
                    tr.bl_spk_ready, self.borderless_audio_diag.speaker_source_name, live_tag
                );
                r.draw_text(
                    &spk_msg,
                    spk_bar.x + 10.0,
                    spk_bar.y,
                    spk_bar.w - 20.0,
                    spk_bar.h,
                    family,
                    8.8 * fscale,
                    600,
                    Rgba::u8(167, 243, 208, 0.98),
                    TextAlign::Left,
                    crisp,
                );
            }
            *y += 29.0;
        }

        // Zero-Download 1-Click Remote Mic Voice Clip -> Clipboard (`Ctrl+V` in Zalo/Messenger/Discord!)
        let rec_btn = RectF { x, y: *y, w, h: 30.0 };
        let is_rec = self.borderless_voice_recording;
        let (rec_bg, rec_bd, rec_fg, rec_lbl) = if is_rec {
            (
                Rgba::u8(239, 68, 68, 0.28),
                Rgba::u8(248, 113, 113, 0.80),
                Rgba::u8(254, 226, 226, 1.0),
                tr.bl_voice_rec_stop,
            )
        } else {
            (
                Rgba::u8(52, 211, 153, 0.18),
                Rgba::u8(52, 211, 153, 0.48),
                Rgba::u8(167, 243, 208, 0.99),
                tr.bl_voice_rec_start,
            )
        };
        r.fill_rounded_rect(rec_btn.x, rec_btn.y, rec_btn.w, rec_btn.h, rad, rec_bg);
        r.draw_rounded_rect(rec_btn.x, rec_btn.y, rec_btn.w, rec_btn.h, rad, 1.1, rec_bd);
        r.fill_circle(
            rec_btn.x + 14.0,
            rec_btn.y + 15.0,
            4.0,
            if is_rec {
                Rgba::u8(248, 113, 113, 1.0)
            } else {
                Rgba::u8(52, 211, 153, 1.0)
            },
        );
        r.draw_text(
            rec_lbl,
            rec_btn.x + 24.0,
            rec_btn.y,
            rec_btn.w - 32.0,
            rec_btn.h,
            family,
            9.5 * fscale,
            700,
            rec_fg,
            TextAlign::Left,
            crisp,
        );
        if hit_vis(rec_btn) {
            self.widgets.push(HitItem {
                rect: rec_btn,
                action: WidgetAction::BorderlessToggleVoiceRec,
            });
        }
        *y += 36.0;

        let mic_on = self.config.borderless_audio_mic;
        *y = self.draw_toggle_row(
            r,
            x,
            *y,
            w,
            view_y,
            view_h,
            tr.bl_mic_title,
            tr.bl_mic_sub,
            mic_on,
            WidgetAction::BorderlessToggleAudioMic,
            accent,
            family,
            fscale,
            base_w,
            crisp,
        );

        if mic_on && (self.borderless_peer_mic_live || self.borderless_audio_diag.has_virtual_mic_cable) {
            let mic_bar = RectF { x, y: *y - 2.0, w, h: 24.0 };
            r.fill_rounded_rect(mic_bar.x, mic_bar.y, mic_bar.w, mic_bar.h, rad, Rgba::u8(52, 211, 153, 0.15));
            r.draw_rounded_rect(mic_bar.x, mic_bar.y, mic_bar.w, mic_bar.h, rad, 1.0, Rgba::u8(52, 211, 153, 0.44));
            let src_label = if !self.borderless_peer_audio_note.is_empty() {
                self.borderless_peer_audio_note.as_str()
            } else {
                self.borderless_audio_diag.virtual_mic_output_name.as_str()
            };
            let mic_msg = format!("✓ {} {}", tr.bl_mic_ready, src_label);
            r.draw_text(
                &mic_msg,
                mic_bar.x + 10.0,
                mic_bar.y,
                mic_bar.w - 20.0,
                mic_bar.h,
                family,
                8.8 * fscale,
                600,
                Rgba::u8(167, 243, 208, 0.98),
                TextAlign::Left,
                crisp,
            );
            *y += 29.0;
        }

        // 6. Options: Wrap Mouse & Clipboard Sync
        let wrap_on = self.config.borderless_wrap_mouse;
        *y = self.draw_toggle_row(
            r,
            x,
            *y,
            w,
            view_y,
            view_h,
            tr.bl_wrap_title,
            tr.bl_wrap_sub,
            wrap_on,
            WidgetAction::BorderlessToggleWrap,
            accent,
            family,
            fscale,
            base_w,
            crisp,
        );

        let clip_on = self.config.borderless_share_clipboard;
        *y = self.draw_toggle_row(
            r,
            x,
            *y,
            w,
            view_y,
            view_h,
            tr.bl_clip_title,
            tr.bl_clip_sub,
            clip_on,
            WidgetAction::BorderlessToggleClip,
            accent,
            family,
            fscale,
            base_w,
            crisp,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_quick_editor(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: &mut f32,
        w: f32,
        view_y: f32,
        view_h: f32,
        family: &str,
        fscale: f32,
        crisp: bool,
        accent: Rgba,
        lang: Lang,
        tr: &'static i18n::Strings,
    ) {
        let push_hit = |widgets: &mut Vec<HitItem>, rect: RectF, action: WidgetAction| {
            if rect.y + rect.h > view_y && rect.y < view_y + view_h {
                widgets.push(HitItem { rect, action });
            }
        };

        // Top header row: Back + Title (no JSON button — pure native in-app picker!)
        let back_btn = RectF { x, y: *y, w: 72.0, h: 24.0 };
        let bhov = back_btn.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(back_btn.x, back_btn.y, back_btn.w, back_btn.h, 10.0, Rgba::new(1.0, 1.0, 1.0, if bhov { 0.20 } else { 0.12 }));
        r.draw_text(tr.cleaner_back, back_btn.x, back_btn.y, back_btn.w, back_btn.h, family, 10.6 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Center, crisp);
        push_hit(&mut self.widgets, back_btn, WidgetAction::CloseQuickEditor);

        r.draw_text(tr.quick_launch_title, x + 80.0, *y, w - 84.0, 24.0, family, 12.0 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.96), TextAlign::Left, crisp);
        *y += 30.0;

        // 3-pill mode switcher: Pick Installed App | My Pinned | + Web Link
        let (lbl_pick, lbl_mine, lbl_link, pin_lbl) = match lang {
            Lang::Vi => ("Chọn App trên máy", "Đã ghim", "+ Thêm Link", "+ Ghim"),
            Lang::Zh => ("选择已装应用", "已固定", "+ 添加网址", "+ 固定"),
            Lang::En => ("Installed Apps", "Pinned", "+ Web Link", "+ Pin"),
        };
        let sub_h = 26.0;
        r.fill_rounded_rect(x, *y, w, sub_h, 11.0, Rgba::new(1.0, 1.0, 1.0, 0.06));
        let tabs = [(1u8, lbl_pick), (0u8, lbl_mine), (2u8, lbl_link)];
        let tw = (w - 6.0) / 3.0;
        for (i, (tid, tlbl)) in tabs.iter().enumerate() {
            let sr = RectF {
                x: x + 3.0 + i as f32 * tw,
                y: *y + 2.5,
                w: tw - 2.0,
                h: sub_h - 5.0,
            };
            let active = self.quick_editor_tab == *tid;
            let hov = sr.contains(self.mouse_x, self.mouse_y);
            if active || hov {
                r.fill_rounded_rect(sr.x, sr.y, sr.w, sr.h, 8.5, if active { accent.with_alpha(0.28) } else { Rgba::new(1.0, 1.0, 1.0, 0.09) });
            }
            r.draw_text(tlbl, sr.x, sr.y, sr.w, sr.h, family, 10.6 * fscale, if active { 700 } else { 500 }, Rgba::new(1.0, 1.0, 1.0, if active { 0.98 } else { 0.72 }), TextAlign::Center, crisp);
            push_hit(&mut self.widgets, sr, WidgetAction::QuickEditorTab(*tid));
        }
        *y += sub_h + 8.0;

        // TAB 1: INSTALLED APPS PICKER (1-click Pin directly onto Quick Bar / Velvet Dock Rail!)
        let on_bar_lbl = match lang {
            Lang::Vi => "Trên thanh",
            Lang::Zh => "在快捷栏",
            Lang::En => "On Bar",
        };
        let pin_bar_lbl = match lang {
            Lang::Vi => "+ Lên thanh",
            Lang::Zh => "+ 上快捷栏",
            Lang::En => "+ Pin Bar",
        };
        if self.quick_editor_tab == 1 {
            let installed = self.cleaner.snapshot.installed_apps.clone();
            if installed.is_empty() {
                r.fill_rounded_rect(x, *y, w, 46.0, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.06));
                r.draw_text("Scanning Start Menu apps...", x + 12.0, *y, w - 24.0, 46.0, family, 11.0 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, 0.62), TextAlign::Center, crisp);
                *y += 52.0;
            } else {
                for (idx, app) in installed.iter().enumerate() {
                    let rh = 38.0;
                    let existing = self
                        .config
                        .quick_apps
                        .iter()
                        .find(|q| q.target.eq_ignore_ascii_case(&app.target));
                    let is_pinned = existing.is_some();
                    let is_on_bar = existing.map(|q| q.show_on_bar).unwrap_or(false);
                    r.fill_rounded_rect(x, *y, w, rh, 11.0, Rgba::new(1.0, 1.0, 1.0, 0.07));
                    draw_quick_item_icon(r, &app.icon, x + 18.0, *y + 19.0, Rgba::from_hex(&app.color, 0.96));
                    r.draw_text(&app.name, x + 34.0, *y + 10.0, w - 122.0, 18.0, family, 11.4 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Left, crisp);

                    let pbtn = RectF { x: x + w - 82.0, y: *y + 8.0, w: 72.0, h: 22.0 };
                    let phov = pbtn.contains(self.mouse_x, self.mouse_y);
                    let btn_txt = if !is_pinned {
                        pin_lbl
                    } else if is_on_bar {
                        on_bar_lbl
                    } else {
                        pin_bar_lbl
                    };
                    r.fill_rounded_rect(
                        pbtn.x,
                        pbtn.y,
                        pbtn.w,
                        pbtn.h,
                        8.5,
                        if is_on_bar {
                            Rgba::u8(52, 211, 153, if phov { 0.34 } else { 0.24 })
                        } else {
                            accent.with_alpha(if phov { 0.94 } else { 0.78 })
                        },
                    );
                    r.draw_text(
                        btn_txt,
                        pbtn.x,
                        pbtn.y,
                        pbtn.w,
                        pbtn.h,
                        family,
                        9.6 * fscale,
                        700,
                        if is_on_bar {
                            Rgba::u8(167, 243, 208, 0.98)
                        } else {
                            Rgba::u8(15, 23, 42, 1.0)
                        },
                        TextAlign::Center,
                        crisp,
                    );
                    push_hit(&mut self.widgets, pbtn, WidgetAction::QuickPinInstalled(idx));
                    *y += rh + 4.0;
                }
            }
            return;
        }

        // TAB 2: ADD WEB LINK FORM
        if self.quick_editor_tab == 2 {
        let form_h = 104.0;
        r.fill_rounded_rect(x, *y, w, form_h, 14.0, accent.with_alpha(0.11));
        r.draw_rounded_rect(x, *y, w, form_h, 14.0, 1.0, accent.with_alpha(0.28));

        let (ph_name, ph_target, add_lbl) = match lang {
            Lang::Vi => ("Tên (vd: GitHub, YouTube)", "URL (vd: https://github.com)", "+ Thêm"),
            Lang::Zh => ("名称 (如: GitHub, YouTube)", "网址 (如: https://github.com)", "+ 添加"),
            Lang::En => ("Name (e.g. GitHub, YouTube)", "URL (e.g. https://github.com)", "+ Add"),
        };

        // Field 1: Name + Field 2: Target / URL (proportional widths so they fit narrow Sidebar too!)
        let f1_w = ((w - 26.0) * 0.40).max(110.0);
        let f1 = RectF { x: x + 10.0, y: *y + 10.0, w: f1_w, h: 26.0 };
        let f1_foc = self.focused_field == Some(FieldId::QuickAppName);
        r.fill_rounded_rect(f1.x, f1.y, f1.w, f1.h, 8.0, Rgba::new(0.0, 0.0, 0.0, if f1_foc { 0.42 } else { 0.28 }));
        r.draw_rounded_rect(f1.x, f1.y, f1.w, f1.h, 8.0, 1.0, if f1_foc { accent } else { Rgba::new(1.0, 1.0, 1.0, 0.16) });
        let f1_val = if f1_foc {
            format!("{}{}|", self.edit_buffer, self.ime_comp)
        } else if self.qa_draft_name.is_empty() {
            ph_name.to_string()
        } else {
            self.qa_draft_name.clone()
        };
        let f1_dim = !f1_foc && self.qa_draft_name.is_empty();
        r.draw_text(&f1_val, f1.x + 8.0, f1.y, f1.w - 16.0, f1.h, family, 10.2 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, if f1_dim { 0.42 } else { 0.96 }), TextAlign::Left, crisp);
        push_hit(&mut self.widgets, f1, WidgetAction::FocusField(FieldId::QuickAppName));

        // Field 2: Target / URL
        let f2_x = f1.x + f1.w + 6.0;
        let f2 = RectF { x: f2_x, y: *y + 10.0, w: (x + w - 10.0 - f2_x).max(110.0), h: 26.0 };
        let f2_foc = self.focused_field == Some(FieldId::QuickAppTarget);
        r.fill_rounded_rect(f2.x, f2.y, f2.w, f2.h, 8.0, Rgba::new(0.0, 0.0, 0.0, if f2_foc { 0.42 } else { 0.28 }));
        r.draw_rounded_rect(f2.x, f2.y, f2.w, f2.h, 8.0, 1.0, if f2_foc { accent } else { Rgba::new(1.0, 1.0, 1.0, 0.16) });
        let f2_val = if f2_foc {
            format!("{}{}|", self.edit_buffer, self.ime_comp)
        } else if self.qa_draft_target.is_empty() {
            ph_target.to_string()
        } else {
            self.qa_draft_target.clone()
        };
        let f2_dim = !f2_foc && self.qa_draft_target.is_empty();
        r.draw_text(&f2_val, f2.x + 8.0, f2.y, f2.w - 16.0, f2.h, family, 10.4 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, if f2_dim { 0.42 } else { 0.96 }), TextAlign::Left, crisp);
        push_hit(&mut self.widgets, f2, WidgetAction::FocusField(FieldId::QuickAppTarget));

        // Row 2 of form: 6 Direct2D Vector Icon pickers + Add button
        let icons = [
            ("folder", "#38bdf8"),
            ("terminal", "#a78bfa"),
            ("activity", "#34d399"),
            ("link", "#60a5fa"),
            ("code", "#fb923c"),
            ("play", "#f472b6"),
        ];
        for (i, (ic, hex)) in icons.iter().enumerate() {
            let ir = RectF {
                x: x + 10.0 + i as f32 * 32.0,
                y: *y + 44.0,
                w: 26.0,
                h: 26.0,
            };
            let sel = self.qa_draft_icon == *ic;
            let ihov = ir.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(ir.x, ir.y, ir.w, ir.h, 8.0, if sel { accent.with_alpha(0.30) } else { Rgba::new(1.0, 1.0, 1.0, if ihov { 0.16 } else { 0.08 }) });
            if sel {
                r.draw_rounded_rect(ir.x, ir.y, ir.w, ir.h, 8.0, 1.0, accent.with_alpha(0.85));
            }
            draw_quick_item_icon(r, ic, ir.x + 13.0, ir.y + 13.0, Rgba::from_hex(hex, 0.96));
            push_hit(&mut self.widgets, ir, WidgetAction::QuickSelectIcon(ic));
        }

        let add_btn = RectF { x: x + w - 92.0, y: *y + 44.0, w: 82.0, h: 26.0 };
        let ahov = add_btn.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(add_btn.x, add_btn.y, add_btn.w, add_btn.h, 9.0, accent.with_alpha(if ahov { 0.96 } else { 0.82 }));
        r.draw_text(add_lbl, add_btn.x, add_btn.y, add_btn.w, add_btn.h, family, 11.0 * fscale, 700, Rgba::u8(15, 23, 42, 1.0), TextAlign::Center, crisp);
        push_hit(&mut self.widgets, add_btn, WidgetAction::QuickAddApp);

        let hint = match lang {
            Lang::Vi => "Bấm ô nhập rồi gõ tên & URL web, chọn icon rồi bấm + Thêm.",
            Lang::Zh => "点击输入框键入名称与网址，选择图标后点击 + 添加。",
            Lang::En => "Click fields to type Name & Web URL, pick an icon, then click + Add.",
        };
        r.draw_text(hint, x + 10.0, *y + 77.0, w - 20.0, 18.0, family, 9.6 * fscale, 400, Rgba::new(1.0, 1.0, 1.0, 0.56), TextAlign::Left, crisp);
        *y += form_h + 8.0;
        return;
        }

        // TAB 0: MY PINNED APPS & LINKS (On-Bar Toggle + Launch + Remove)
        let apps = self.config.quick_apps.clone();
        for (idx, app) in apps.iter().enumerate() {
            let rh = 40.0;
            r.fill_rounded_rect(x, *y, w, rh, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.07));
            if let Some(Some(ref icon_art)) = self.app_icon_gpu.get(&app.target) {
                r.draw_art_cover(icon_art, x + 9.0, *y + 11.0, 18.0, 18.0, 4.5);
            } else {
                draw_quick_item_icon(r, &app.icon, x + 18.0, *y + 20.0, Rgba::from_hex(&app.color, 0.96));
            }
            r.draw_text(&app.name, x + 34.0, *y + 4.0, (w - 202.0).max(70.0), 16.0, family, 11.4 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Left, crisp);
            r.draw_text(&app.target, x + 34.0, *y + 21.0, (w - 202.0).max(70.0), 14.0, family, 9.4 * fscale, 400, Rgba::new(1.0, 1.0, 1.0, 0.52), TextAlign::Left, crisp);

            let bar_btn = RectF { x: x + w - 156.0, y: *y + 9.0, w: 68.0, h: 22.0 };
            let bhov = bar_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                bar_btn.x,
                bar_btn.y,
                bar_btn.w,
                bar_btn.h,
                8.0,
                if app.show_on_bar {
                    accent.with_alpha(if bhov { 0.36 } else { 0.24 })
                } else {
                    Rgba::new(1.0, 1.0, 1.0, if bhov { 0.16 } else { 0.07 })
                },
            );
            if app.show_on_bar {
                r.draw_rounded_rect(bar_btn.x, bar_btn.y, bar_btn.w, bar_btn.h, 8.0, 1.0, accent.with_alpha(0.75));
            }
            r.draw_text(
                if app.show_on_bar { on_bar_lbl } else { pin_bar_lbl },
                bar_btn.x,
                bar_btn.y,
                bar_btn.w,
                bar_btn.h,
                family,
                9.2 * fscale,
                if app.show_on_bar { 700 } else { 600 },
                if app.show_on_bar { accent } else { Rgba::new(1.0, 1.0, 1.0, 0.72) },
                TextAlign::Center,
                crisp,
            );
            push_hit(&mut self.widgets, bar_btn, WidgetAction::QuickToggleOnBar(idx));

            let open_btn = RectF { x: x + w - 84.0, y: *y + 9.0, w: 48.0, h: 22.0 };
            let ohov = open_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(open_btn.x, open_btn.y, open_btn.w, open_btn.h, 8.0, Rgba::new(1.0, 1.0, 1.0, if ohov { 0.20 } else { 0.10 }));
            r.draw_text("Open", open_btn.x, open_btn.y, open_btn.w, open_btn.h, family, 9.8 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.90), TextAlign::Center, crisp);
            push_hit(&mut self.widgets, open_btn, WidgetAction::LaunchQuickApp(app.target.clone()));

            let del_btn = RectF { x: x + w - 30.0, y: *y + 9.0, w: 22.0, h: 22.0 };
            let dhov = del_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(del_btn.x, del_btn.y, del_btn.w, del_btn.h, 8.0, Rgba::u8(248, 113, 113, if dhov { 0.36 } else { 0.18 }));
            draw_close_icon(r, del_btn.x + 11.0, del_btn.y + 11.0, Rgba::u8(254, 202, 202, 0.95));
            push_hit(&mut self.widgets, del_btn, WidgetAction::QuickRemoveApp(idx));

            *y += rh + 5.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_cleaner_tab(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: &mut f32,
        w: f32,
        view_y: f32,
        view_h: f32,
        family: &str,
        fscale: f32,
        crisp: bool,
        accent: Rgba,
        lang: Lang,
        tr: &'static i18n::Strings,
    ) {
        let push_hit = |widgets: &mut Vec<HitItem>, rect: RectF, action: WidgetAction| {
            if rect.y + rect.h > view_y && rect.y < view_y + view_h {
                widgets.push(HitItem { rect, action });
            }
        };

        let snap = self.cleaner.snapshot.clone();
        let is_busy = snap.phase != CleanerPhase::Idle;

        // Native 4-pill sub-navigation inside StudioTab::Cleaner (zero foreign sidebars!)
        let sub_h = 26.0;
        r.fill_rounded_rect(x, *y, w, sub_h, 11.0, Rgba::new(1.0, 1.0, 1.0, 0.06));
        let sub_tabs = [
            (CleanerSubTab::Boost, tr.cleaner_sub_boost),
            (CleanerSubTab::DeepClean, tr.cleaner_sub_deep),
            (CleanerSubTab::Processes, tr.cleaner_sub_procs),
            (CleanerSubTab::Startup, tr.cleaner_sub_startup),
        ];
        let sub_w = (w - 6.0) / 4.0;
        for (i, (st, lbl)) in sub_tabs.iter().enumerate() {
            let sr = RectF {
                x: x + 3.0 + i as f32 * sub_w,
                y: *y + 2.5,
                w: sub_w - 2.0,
                h: sub_h - 5.0,
            };
            let active = self.cleaner.sub_tab == *st;
            let hov = sr.contains(self.mouse_x, self.mouse_y);
            if active || hov {
                r.fill_rounded_rect(
                    sr.x,
                    sr.y,
                    sr.w,
                    sr.h,
                    8.5,
                    if active {
                        accent.with_alpha(0.26)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, 0.09)
                    },
                );
            }
            r.draw_text(
                lbl,
                sr.x,
                sr.y,
                sr.w,
                sr.h,
                family,
                10.6 * fscale,
                if active { 700 } else { 500 },
                if active {
                    Rgba::new(1.0, 1.0, 1.0, 0.98)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, 0.72)
                },
                TextAlign::Center,
                crisp,
            );
            push_hit(&mut self.widgets, sr, WidgetAction::CleanerSelectSub(*st));
        }
        *y += sub_h + 7.0;

        // SUB-TAB 1: PC BOOST (System RAM Trim + Vertical Gauges)
        if self.cleaner.sub_tab == CleanerSubTab::Boost {
            let total_junk: u64 = snap.scan_results.iter().map(|r| r.reclaimable_bytes).sum();
            let ram_pct = self.stats.ram_percent;
            let card_h = 152.0;
            r.fill_rounded_rect(x, *y, w, card_h, 14.0, accent.with_alpha(0.13));
            r.draw_rounded_rect(x, *y, w, card_h, 14.0, 1.0, accent.with_alpha(0.30));

            r.draw_text(
                tr.cleaner_boost_title,
                x + 14.0,
                *y + 10.0,
                w - 28.0,
                18.0,
                family,
                12.2 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 0.96),
                TextAlign::Left,
                crisp,
            );
            r.draw_text(
                tr.cleaner_boost_sub,
                x + 14.0,
                *y + 28.0,
                w - 28.0,
                15.0,
                family,
                10.4 * fscale,
                400,
                Rgba::new(1.0, 1.0, 1.0, 0.66),
                TextAlign::Left,
                crisp,
            );

            // Two vertical progress gauges (Memory usage % | Detected junk)
            let g_y = *y + 50.0;
            let g_h = 46.0;
            let g_w = (w - 38.0) * 0.5;
            // Left gauge: System RAM %
            r.fill_rounded_rect(x + 14.0, g_y, g_w, g_h, 11.0, Rgba::new(1.0, 1.0, 1.0, 0.07));
            r.fill_rounded_rect(x + 24.0, g_y + 7.0, 6.0, 32.0, 3.0, Rgba::new(1.0, 1.0, 1.0, 0.14));
            let ram_fill_h = (32.0 * (ram_pct as f32 / 100.0)).clamp(4.0, 32.0);
            let ram_col = if ram_pct >= 85 {
                Rgba::u8(248, 113, 113, 0.96)
            } else if ram_pct >= 70 {
                Rgba::u8(251, 191, 36, 0.96)
            } else {
                accent.with_alpha(0.95)
            };
            r.fill_rounded_rect(
                x + 24.0,
                g_y + 7.0 + (32.0 - ram_fill_h),
                6.0,
                ram_fill_h,
                3.0,
                ram_col,
            );
            let ram_big = format!("{}%", ram_pct);
            r.draw_text(
                &ram_big,
                x + 38.0,
                g_y + 6.0,
                g_w - 46.0,
                20.0,
                family,
                15.0 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 0.98),
                TextAlign::Left,
                crisp,
            );
            r.draw_text(
                tr.cleaner_mem_usage,
                x + 38.0,
                g_y + 26.0,
                g_w - 46.0,
                14.0,
                family,
                10.0 * fscale,
                400,
                Rgba::new(1.0, 1.0, 1.0, 0.62),
                TextAlign::Left,
                crisp,
            );

            // Right gauge: Detected Junk / Temp
            let rx = x + 14.0 + g_w + 10.0;
            r.fill_rounded_rect(rx, g_y, g_w, g_h, 11.0, Rgba::new(1.0, 1.0, 1.0, 0.07));
            r.fill_rounded_rect(rx + 10.0, g_y + 7.0, 6.0, 32.0, 3.0, Rgba::new(1.0, 1.0, 1.0, 0.14));
            let junk_ratio = (total_junk as f64 / (1024.0 * 1024.0 * 1024.0)).clamp(0.12, 1.0) as f32;
            let junk_fill_h = (32.0 * junk_ratio).clamp(4.0, 32.0);
            r.fill_rounded_rect(
                rx + 10.0,
                g_y + 7.0 + (32.0 - junk_fill_h),
                6.0,
                junk_fill_h,
                3.0,
                accent.with_alpha(0.92),
            );
            let junk_big = if snap.has_scanned {
                format_bytes(total_junk)
            } else {
                "--".to_string()
            };
            r.draw_text(
                &junk_big,
                rx + 24.0,
                g_y + 6.0,
                g_w - 32.0,
                20.0,
                family,
                15.0 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 0.98),
                TextAlign::Left,
                crisp,
            );
            r.draw_text(
                tr.cleaner_temp_junk,
                rx + 24.0,
                g_y + 26.0,
                g_w - 32.0,
                14.0,
                family,
                10.0 * fscale,
                400,
                Rgba::new(1.0, 1.0, 1.0, 0.62),
                TextAlign::Left,
                crisp,
            );

            // Boost Now primary button (with Direct2D draw_boost_icon vector!)
            let btn = RectF {
                x: x + 14.0,
                y: *y + 108.0,
                w: w - 28.0,
                h: 32.0,
            };
            let bhov = btn.contains(self.mouse_x, self.mouse_y) && !snap.boosting;
            r.fill_rounded_rect(
                btn.x,
                btn.y,
                btn.w,
                btn.h,
                11.0,
                accent.with_alpha(if snap.boosting { 0.35 } else if bhov { 0.98 } else { 0.84 }),
            );
            let btn_fg = Rgba::u8(15, 23, 42, 1.0);
            draw_boost_icon(r, btn.x + btn.w * 0.5 - 46.0, btn.y + btn.h * 0.5, btn_fg);
            r.draw_text(
                if snap.boosting { tr.cleaner_boosting } else { tr.cleaner_boost_btn },
                btn.x + 12.0,
                btn.y,
                btn.w - 12.0,
                btn.h,
                family,
                12.0 * fscale,
                700,
                btn_fg,
                TextAlign::Center,
                crisp,
            );
            if !snap.boosting {
                push_hit(&mut self.widgets, btn, WidgetAction::PcBoost);
            }
            *y += card_h + 8.0;

            // Last Boost result summary card
            if let Some(ref b) = snap.last_boost {
                let bh = 38.0;
                r.fill_rounded_rect(x, *y, w, bh, 12.0, Rgba::u8(16, 185, 129, 0.14));
                r.draw_rounded_rect(x, *y, w, bh, 12.0, 1.0, Rgba::u8(52, 211, 153, 0.35));
                let msg = format!(
                    "RAM {}% -> {}%   ·   +{} MB   ·   {} apps",
                    b.ram_before_pct, b.ram_after_pct, b.freed_ram_mb, b.processes_trimmed
                );
                r.draw_text(
                    &msg,
                    x + 12.0,
                    *y,
                    w - 24.0,
                    bh,
                    family,
                    11.0 * fscale,
                    600,
                    Rgba::u8(167, 243, 208, 0.98),
                    TextAlign::Center,
                    crisp,
                );
                *y += bh + 8.0;
            }

            // Quick jump cards (Deep Clean | Processes)
            let qw = (w - 8.0) * 0.5;
            let qh = 48.0;
            let q1 = RectF { x, y: *y, w: qw, h: qh };
            let q1h = q1.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(q1.x, q1.y, q1.w, q1.h, 13.0, Rgba::new(1.0, 1.0, 1.0, if q1h { 0.11 } else { 0.07 }));
            r.draw_text(tr.cleaner_sub_deep, q1.x + 12.0, q1.y + 8.0, q1.w - 24.0, 16.0, family, 11.5 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Left, crisp);
            let disk_sub = format!("{} / {}", format_bytes(snap.storage.used_bytes), format_bytes(snap.storage.total_bytes));
            r.draw_text(&disk_sub, q1.x + 12.0, q1.y + 25.0, q1.w - 24.0, 15.0, family, 10.0 * fscale, 500, accent.with_alpha(0.92), TextAlign::Left, crisp);
            push_hit(&mut self.widgets, q1, WidgetAction::CleanerSelectSub(CleanerSubTab::DeepClean));

            let q2 = RectF { x: x + qw + 8.0, y: *y, w: qw, h: qh };
            let q2h = q2.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(q2.x, q2.y, q2.w, q2.h, 13.0, Rgba::new(1.0, 1.0, 1.0, if q2h { 0.11 } else { 0.07 }));
            r.draw_text(tr.cleaner_sub_procs, q2.x + 12.0, q2.y + 8.0, q2.w - 24.0, 16.0, family, 11.5 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Left, crisp);
            r.draw_text(tr.trim_ram, q2.x + 12.0, q2.y + 25.0, q2.w - 24.0, 15.0, family, 10.0 * fscale, 500, Rgba::u8(167, 243, 208, 0.90), TextAlign::Left, crisp);
            push_hit(&mut self.widgets, q2, WidgetAction::CleanerSelectSub(CleanerSubTab::Processes));
            *y += qh + 6.0;
            return;
        }

        // SUB-TAB 3: PROCESSES (Local Dev Ports + Top RAM consumers + Trim/End Task)
        if self.cleaner.sub_tab == CleanerSubTab::Processes {
            let hdr_h = 26.0;
            let ref_btn = RectF { x: x + w - 76.0, y: *y, w: 76.0, h: 22.0 };
            let rhov = ref_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(ref_btn.x, ref_btn.y, ref_btn.w, ref_btn.h, 9.0, Rgba::new(1.0, 1.0, 1.0, if rhov { 0.20 } else { 0.11 }));
            r.draw_text(tr.cleaner_refresh, ref_btn.x, ref_btn.y, ref_btn.w, ref_btn.h, family, 10.3 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.92), TextAlign::Center, crisp);
            push_hit(&mut self.widgets, ref_btn, WidgetAction::CleanerRefreshProcs);

            // Local Dev Ports section (localhost listening ports -> Open or Safe Kill)
            let dptitle = format!("{} ({})", tr.dev_ports_title, self.dev_ports.len());
            r.draw_text(&dptitle, x + 2.0, *y, w - 84.0, 22.0, family, 11.4 * fscale, 700, Rgba::u8(125, 211, 252, 0.96), TextAlign::Left, crisp);
            *y += hdr_h;

            if self.dev_ports.is_empty() {
                r.draw_text(tr.dev_ports_empty, x + 6.0, *y, w - 12.0, 20.0, family, 10.2 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, 0.48), TextAlign::Left, crisp);
                *y += 24.0;
            } else {
                let ports = self.dev_ports.clone();
                for dp in ports.iter().take(6) {
                    let pr = RectF { x, y: *y, w, h: 30.0 };
                    r.fill_rounded_rect(pr.x, pr.y, pr.w, pr.h, 10.0, Rgba::u8(56, 189, 248, 0.08));
                    let lbl = format!(":{}  ·  {}  (PID {})", dp.port, dp.process_name, dp.pid);
                    r.draw_text(&lbl, pr.x + 10.0, pr.y, pr.w - 134.0, pr.h, family, 10.5 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.92), TextAlign::Left, crisp);

                    let open_r = RectF { x: pr.x + pr.w - 120.0, y: pr.y + 4.0, w: 52.0, h: 22.0 };
                    let ohov = open_r.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(open_r.x, open_r.y, open_r.w, open_r.h, 7.0, Rgba::u8(52, 211, 153, if ohov { 0.34 } else { 0.20 }));
                    r.draw_text(tr.dev_ports_open, open_r.x, open_r.y, open_r.w, open_r.h, family, 9.6 * fscale, 600, Rgba::u8(167, 243, 208, 1.0), TextAlign::Center, crisp);
                    push_hit(&mut self.widgets, open_r, WidgetAction::LaunchQuickApp(format!("http://localhost:{}", dp.port)));

                    let confirming = self.cleaner.confirm_end_pid == Some(dp.pid);
                    let kill_r = RectF { x: pr.x + pr.w - 62.0, y: pr.y + 4.0, w: 56.0, h: 22.0 };
                    let khov = kill_r.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(kill_r.x, kill_r.y, kill_r.w, kill_r.h, 7.0, Rgba::u8(248, 113, 113, if confirming { 0.44 } else if khov { 0.30 } else { 0.16 }));
                    r.draw_text(if confirming { tr.end_task_confirm } else { tr.end_task }, kill_r.x, kill_r.y, kill_r.w, kill_r.h, family, 9.4 * fscale, 600, Rgba::u8(254, 202, 202, 1.0), TextAlign::Center, crisp);
                    push_hit(&mut self.widgets, kill_r, WidgetAction::CleanerEndProcess(dp.pid, dp.process_name.clone()));
                    *y += 34.0;
                }
                *y += 6.0;
            }

            let ptitle = format!("{} ({})", tr.cleaner_sub_procs, snap.processes.len());
            r.draw_text(&ptitle, x + 4.0, *y, w - 84.0, 22.0, family, 11.5 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.88), TextAlign::Left, crisp);
            *y += hdr_h + 4.0;

            for proc_item in &snap.processes {
                let rh = 40.0;
                r.fill_rounded_rect(x, *y, w, rh, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.07));
                let right_space = if proc_item.protected { 94.0 } else { 166.0 };
                r.draw_text(&proc_item.name, x + 12.0, *y + 5.0, (w - right_space).max(80.0), 16.0, family, 11.4 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Left, crisp);
                let sub = format!("PID {}   ·   {:.1} MB", proc_item.pid, proc_item.ram_mb);
                r.draw_text(&sub, x + 12.0, *y + 21.0, (w - right_space).max(80.0), 14.0, family, 10.0 * fscale, 400, accent.with_alpha(0.88), TextAlign::Left, crisp);

                if !proc_item.protected {
                    let is_confirm = self.cleaner.confirm_end_pid == Some(proc_item.pid);
                    let ebtn = RectF { x: x + w - 76.0, y: *y + 9.0, w: 66.0, h: 22.0 };
                    let ehov = ebtn.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(
                        ebtn.x,
                        ebtn.y,
                        ebtn.w,
                        ebtn.h,
                        9.0,
                        Rgba::u8(
                            248,
                            113,
                            113,
                            if is_confirm {
                                0.48
                            } else if ehov {
                                0.34
                            } else {
                                0.20
                            },
                        ),
                    );
                    if is_confirm {
                        r.draw_rounded_rect(ebtn.x, ebtn.y, ebtn.w, ebtn.h, 9.0, 1.0, Rgba::u8(248, 113, 113, 0.85));
                    }
                    r.draw_text(
                        if is_confirm { tr.end_task_confirm } else { tr.end_task },
                        ebtn.x,
                        ebtn.y,
                        ebtn.w,
                        ebtn.h,
                        family,
                        9.8 * fscale,
                        700,
                        Rgba::u8(254, 202, 202, 1.0),
                        TextAlign::Center,
                        crisp,
                    );
                    push_hit(
                        &mut self.widgets,
                        ebtn,
                        WidgetAction::CleanerEndProcess(proc_item.pid, proc_item.name.clone()),
                    );
                }

                let tbtn_x = if proc_item.protected { x + w - 82.0 } else { x + w - 152.0 };
                let tbtn = RectF { x: tbtn_x, y: *y + 9.0, w: 70.0, h: 22.0 };
                let thov = tbtn.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(tbtn.x, tbtn.y, tbtn.w, tbtn.h, 9.0, Rgba::u8(52, 211, 153, if thov { 0.34 } else { 0.20 }));
                r.draw_text(tr.trim_ram, tbtn.x, tbtn.y, tbtn.w, tbtn.h, family, 10.0 * fscale, 700, Rgba::u8(167, 243, 208, 1.0), TextAlign::Center, crisp);
                push_hit(&mut self.widgets, tbtn, WidgetAction::CleanerTrimProcess(proc_item.pid));
                *y += rh + 5.0;
            }
            return;
        }

        // SUB-TAB 4: STARTUP APPS (HKCU Run toggles)
        if self.cleaner.sub_tab == CleanerSubTab::Startup {
            let hdr_h = 26.0;
            let ref_btn = RectF { x: x + w - 76.0, y: *y, w: 76.0, h: 22.0 };
            let rhov = ref_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(ref_btn.x, ref_btn.y, ref_btn.w, ref_btn.h, 9.0, Rgba::new(1.0, 1.0, 1.0, if rhov { 0.20 } else { 0.11 }));
            r.draw_text(tr.cleaner_refresh, ref_btn.x, ref_btn.y, ref_btn.w, ref_btn.h, family, 10.3 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.92), TextAlign::Center, crisp);
            push_hit(&mut self.widgets, ref_btn, WidgetAction::CleanerRefreshStartups);

            let stitle = format!("{} ({})", tr.cleaner_sub_startup, snap.startups.len());
            r.draw_text(&stitle, x + 4.0, *y, w - 84.0, 22.0, family, 11.5 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.88), TextAlign::Left, crisp);
            *y += hdr_h + 4.0;

            if snap.startups.is_empty() {
                r.fill_rounded_rect(x, *y, w, 44.0, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.06));
                r.draw_text(tr.cleaner_no_startups, x + 12.0, *y, w - 24.0, 44.0, family, 11.0 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, 0.60), TextAlign::Center, crisp);
                *y += 50.0;
            } else {
                for app in &snap.startups {
                    let rh = 42.0;
                    r.fill_rounded_rect(x, *y, w, rh, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.07));
                    r.draw_text(&app.name, x + 12.0, *y + 5.0, w - 74.0, 16.0, family, 11.4 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.95), TextAlign::Left, crisp);
                    r.draw_text(&app.command, x + 12.0, *y + 22.0, w - 74.0, 14.0, family, 9.6 * fscale, 400, Rgba::new(1.0, 1.0, 1.0, 0.50), TextAlign::Left, crisp);

                    let tog = RectF { x: x + w - 48.0, y: *y + 11.0, w: 36.0, h: 20.0 };
                    r.fill_rounded_rect(tog.x, tog.y, tog.w, tog.h, 10.0, if app.enabled { accent.with_alpha(0.88) } else { Rgba::new(1.0, 1.0, 1.0, 0.16) });
                    let knob_x = if app.enabled { tog.x + tog.w - 10.0 } else { tog.x + 10.0 };
                    r.fill_circle(knob_x, tog.y + 10.0, 7.5, Rgba::new(1.0, 1.0, 1.0, 0.98));
                    push_hit(&mut self.widgets, tog, WidgetAction::CleanerToggleStartup(app.name.clone(), !app.enabled));
                    *y += rh + 5.0;
                }
            }
            return;
        }

        // SUB-TAB 2: DEEP CLEANUP — Per-Category File Inspector
        if let Some(insp_id) = self.cleaner.inspect_cat {
            let back_btn = RectF { x, y: *y, w: 78.0, h: 24.0 };
            let bhov = back_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(back_btn.x, back_btn.y, back_btn.w, back_btn.h, 10.0, Rgba::new(1.0, 1.0, 1.0, if bhov { 0.20 } else { 0.12 }));
            r.draw_text(tr.cleaner_back, back_btn.x, back_btn.y, back_btn.w, back_btn.h, family, 10.8 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Center, crisp);
            push_hit(&mut self.widgets, back_btn, WidgetAction::CleanerCloseInspect);

            r.draw_text(i18n::cleaner_cat_name(lang, insp_id), x + 86.0, *y, w - 86.0, 24.0, family, 11.8 * fscale, 700, Rgba::new(1.0, 1.0, 1.0, 0.96), TextAlign::Right, crisp);
            *y += 30.0;

            if let Some(cat) = snap.scan_results.iter().find(|r| r.category_id == insp_id) {
                if cat.files.is_empty() {
                    r.fill_rounded_rect(x, *y, w, 44.0, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.06));
                    r.draw_text(tr.cleaner_no_files, x + 12.0, *y, w - 24.0, 44.0, family, 10.8 * fscale, 500, Rgba::new(1.0, 1.0, 1.0, 0.62), TextAlign::Center, crisp);
                    *y += 50.0;
                } else {
                    for f in &cat.files {
                        let fh = 38.0;
                        let checked = !self.cleaner.excluded_files.contains(&f.path);
                        r.fill_rounded_rect(x, *y, w, fh, 11.0, Rgba::new(1.0, 1.0, 1.0, 0.07));
                        let cb = RectF { x: x + 10.0, y: *y + 11.0, w: 16.0, h: 16.0 };
                        r.fill_rounded_rect(cb.x, cb.y, cb.w, cb.h, 4.5, if checked { accent.with_alpha(0.92) } else { Rgba::new(1.0, 1.0, 1.0, 0.12) });
                        if checked {
                            draw_check_icon(r, cb.x + 8.0, cb.y + 8.0, Rgba::u8(15, 23, 42, 1.0));
                        }
                        if !cat.handoff_only {
                            push_hit(&mut self.widgets, cb, WidgetAction::CleanerToggleFile(f.path.clone()));
                        }
                        draw_file_icon(r, x + 36.0, *y + 19.0, Rgba::new(1.0, 1.0, 1.0, 0.55));
                        r.draw_text(&f.file_name, x + 48.0, *y + 4.0, w - 126.0, 16.0, family, 11.0 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, if checked { 0.95 } else { 0.50 }), TextAlign::Left, crisp);
                        let pstr = f.path.to_string_lossy();
                        r.draw_text(&pstr, x + 48.0, *y + 20.0, w - 126.0, 14.0, family, 9.4 * fscale, 400, Rgba::new(1.0, 1.0, 1.0, 0.48), TextAlign::Left, crisp);
                        let sz = format_bytes(f.size_bytes);
                        r.draw_text(&sz, x + w - 74.0, *y + 10.0, 64.0, 18.0, family, 10.8 * fscale, 700, accent.with_alpha(if checked { 0.95 } else { 0.45 }), TextAlign::Right, crisp);
                        *y += fh + 4.0;
                    }
                }
            }
            return;
        }

        // History View
        if self.cleaner.history_open {
            let hdr_h = 30.0;
            let back_btn = RectF {
                x,
                y: *y,
                w: 84.0,
                h: 26.0,
            };
            let bhov = back_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                back_btn.x,
                back_btn.y,
                back_btn.w,
                back_btn.h,
                11.0,
                Rgba::new(1.0, 1.0, 1.0, if bhov { 0.20 } else { 0.12 }),
            );
            r.draw_text(
                tr.cleaner_back,
                back_btn.x,
                back_btn.y,
                back_btn.w,
                back_btn.h,
                family,
                11.5 * fscale,
                600,
                Rgba::new(1.0, 1.0, 1.0, 0.94),
                TextAlign::Center,
                crisp,
            );
            push_hit(&mut self.widgets, back_btn, WidgetAction::CleanerToggleHistory);

            r.draw_text(
                tr.cleaner_history,
                x + 94.0,
                *y,
                w - 94.0,
                26.0,
                family,
                12.5 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 0.96),
                TextAlign::Right,
                crisp,
            );
            *y += hdr_h + 4.0;

            if snap.history.is_empty() {
                let eh = 48.0;
                r.fill_rounded_rect(x, *y, w, eh, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.06));
                r.draw_text(
                    tr.cleaner_history_empty,
                    x + 12.0,
                    *y,
                    w - 24.0,
                    eh,
                    family,
                    11.5 * fscale,
                    500,
                    Rgba::new(1.0, 1.0, 1.0, 0.65),
                    TextAlign::Center,
                    crisp,
                );
                *y += eh + 6.0;
            } else {
                for rec in &snap.history {
                    let rh = 44.0;
                    r.fill_rounded_rect(x, *y, w, rh, 12.0, Rgba::new(1.0, 1.0, 1.0, 0.07));
                    let left = format!(
                        "{}  ·  {}: {}  ·  {}: {}",
                        rec.operation_id,
                        tr.cleaner_deleted,
                        rec.deleted_files,
                        tr.cleaner_skipped,
                        rec.skipped_files
                    );
                    let right = format!("+{}", format_bytes(rec.actual_freed_bytes));
                    r.draw_text(
                        &left,
                        x + 12.0,
                        *y + 6.0,
                        w - 110.0,
                        18.0,
                        family,
                        11.0 * fscale,
                        600,
                        Rgba::new(1.0, 1.0, 1.0, 0.92),
                        TextAlign::Left,
                        crisp,
                    );
                    r.draw_text(
                        &right,
                        x + w - 96.0,
                        *y + 6.0,
                        84.0,
                        18.0,
                        family,
                        11.5 * fscale,
                        700,
                        Rgba::u8(52, 211, 153, 1.0),
                        TextAlign::Right,
                        crisp,
                    );
                    let status_str = match rec.status {
                        ExecutionStatus::Completed => tr.cleaner_done_title,
                        ExecutionStatus::CompletedWithWarnings => tr.cleaner_done_title,
                        ExecutionStatus::Cancelled => tr.cleaner_cancelled_title,
                        ExecutionStatus::Failed => tr.cleaner_failed,
                    };
                    let sub = format!(
                        "{}  ·  {}: {}  ·  {}",
                        status_str,
                        tr.cleaner_failed,
                        rec.failed_files,
                        rec.selected_categories.len()
                    );
                    r.draw_text(
                        &sub,
                        x + 12.0,
                        *y + 23.0,
                        w - 24.0,
                        16.0,
                        family,
                        10.2 * fscale,
                        400,
                        Rgba::new(1.0, 1.0, 1.0, 0.58),
                        TextAlign::Left,
                        crisp,
                    );
                    *y += rh + 6.0;
                }
            }
            return;
        }

        // View A — Storage & Summary Strip
        let total_junk: u64 = snap.scan_results.iter().map(|r| r.reclaimable_bytes).sum();
        let total_files: u64 = snap.scan_results.iter().map(|r| r.file_count).sum();
        let strip_h = 66.0;
        r.fill_rounded_rect(x, *y, w, strip_h, 14.0, accent.with_alpha(0.14));
        r.draw_rounded_rect(x, *y, w, strip_h, 14.0, 1.0, accent.with_alpha(0.32));

        let storage_line = if snap.storage.total_bytes > 0 {
            format!(
                "{} · {} / {} ({} free)",
                tr.cleaner_storage,
                format_bytes(snap.storage.used_bytes),
                format_bytes(snap.storage.total_bytes),
                format_bytes(snap.storage.available_bytes),
            )
        } else {
            tr.cleaner_storage.to_string()
        };
        let st_avail = (w - 172.0).max(110.0);
        let mut st_sz = 11.4 * fscale;
        let st_tw = r.measure_text_width(&storage_line, family, st_sz, 700);
        if st_tw > st_avail {
            st_sz = (st_sz * (st_avail / st_tw)).max(9.0);
        }
        r.draw_text(
            &storage_line,
            x + 12.0,
            *y + 7.0,
            st_avail + 4.0,
            18.0,
            family,
            st_sz,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.96),
            TextAlign::Left,
            crisp,
        );

        let junk_line = if snap.has_scanned {
            format!(
                "{}  ({} files)",
                format_bytes(total_junk),
                total_files
            )
        } else {
            tr.cleaner_not_scanned.to_string()
        };
        r.draw_text(
            &junk_line,
            x + 12.0,
            *y + 25.0,
            w - 178.0,
            16.0,
            family,
            10.5 * fscale,
            500,
            Rgba::u8(167, 243, 208, 0.95),
            TextAlign::Left,
            crisp,
        );

        // History button
        let hist_btn = RectF {
            x: x + w - 160.0,
            y: *y + 9.0,
            w: 64.0,
            h: 24.0,
        };
        let hhov = hist_btn.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            hist_btn.x,
            hist_btn.y,
            hist_btn.w,
            hist_btn.h,
            10.0,
            Rgba::new(1.0, 1.0, 1.0, if hhov { 0.22 } else { 0.12 }),
        );
        r.draw_text(
            tr.cleaner_history,
            hist_btn.x,
            hist_btn.y,
            hist_btn.w,
            hist_btn.h,
            family,
            10.5 * fscale,
            600,
            Rgba::new(1.0, 1.0, 1.0, 0.92),
            TextAlign::Center,
            crisp,
        );
        push_hit(&mut self.widgets, hist_btn, WidgetAction::CleanerToggleHistory);

        // Scan Now button
        let scan_btn = RectF {
            x: x + w - 90.0,
            y: *y + 9.0,
            w: 80.0,
            h: 24.0,
        };
        let shov = scan_btn.contains(self.mouse_x, self.mouse_y) && !is_busy;
        r.fill_rounded_rect(
            scan_btn.x,
            scan_btn.y,
            scan_btn.w,
            scan_btn.h,
            10.0,
            accent.with_alpha(if is_busy { 0.20 } else if shov { 0.95 } else { 0.78 }),
        );
        r.draw_text(
            tr.cleaner_scan,
            scan_btn.x,
            scan_btn.y,
            scan_btn.w,
            scan_btn.h,
            family,
            10.8 * fscale,
            700,
            Rgba::u8(15, 23, 42, if is_busy { 0.55 } else { 1.0 }),
            TextAlign::Center,
            crisp,
        );
        if !is_busy {
            push_hit(&mut self.widgets, scan_btn, WidgetAction::CleanerScan);
        }

        // Storage usage bar
        let bar_x = x + 12.0;
        let bar_y = *y + 49.0;
        let bar_w = w - 24.0;
        r.fill_rounded_rect(bar_x, bar_y, bar_w, 6.0, 3.0, Rgba::new(1.0, 1.0, 1.0, 0.12));
        let fill_w = (bar_w * snap.storage.used_ratio()).max(4.0);
        r.fill_rounded_rect(bar_x, bar_y, fill_w, 6.0, 3.0, accent.with_alpha(0.88));
        *y += strip_h + 8.0;

        // View C — Active Scanning or Cleaning Progress
        if is_busy {
            let ph = 96.0;
            r.fill_rounded_rect(x, *y, w, ph, 14.0, Rgba::new(1.0, 1.0, 1.0, 0.08));
            let title = if snap.phase == CleanerPhase::Cleaning {
                tr.cleaner_cleaning
            } else {
                tr.cleaner_scanning
            };
            r.draw_text(
                title,
                x + 12.0,
                *y + 10.0,
                w - 90.0,
                18.0,
                family,
                12.0 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 0.96),
                TextAlign::Left,
                crisp,
            );
            let pct_txt = format!("{:.0}%", snap.progress.fraction() * 100.0);
            r.draw_text(
                &pct_txt,
                x + w - 70.0,
                *y + 10.0,
                58.0,
                18.0,
                family,
                12.0 * fscale,
                700,
                accent.with_alpha(1.0),
                TextAlign::Right,
                crisp,
            );
            if let Some(active_id) = snap.progress.active_category {
                r.draw_text(
                    i18n::cleaner_cat_name(lang, active_id),
                    x + 12.0,
                    *y + 29.0,
                    w - 24.0,
                    16.0,
                    family,
                    10.8 * fscale,
                    500,
                    Rgba::new(1.0, 1.0, 1.0, 0.72),
                    TextAlign::Left,
                    crisp,
                );
            }
            let pb_y = *y + 50.0;
            r.fill_rounded_rect(x + 12.0, pb_y, w - 24.0, 7.0, 3.5, Rgba::new(1.0, 1.0, 1.0, 0.12));
            let pb_fill = ((w - 24.0) * snap.progress.fraction()).max(8.0);
            r.fill_rounded_rect(
                x + 12.0,
                pb_y,
                pb_fill,
                7.0,
                3.5,
                if snap.phase == CleanerPhase::Cleaning {
                    Rgba::u8(52, 211, 153, 0.95)
                } else {
                    accent.with_alpha(0.95)
                },
            );
            let stats_txt = format!(
                "{}: {}  ·  {}: {}  ·  {}: {}  ·  {}: {}",
                tr.cleaner_deleted,
                snap.progress.deleted_files,
                tr.cleaner_skipped,
                snap.progress.skipped_files,
                tr.cleaner_failed,
                snap.progress.failed_files,
                tr.cleaner_freed,
                format_bytes(snap.progress.actual_freed_bytes),
            );
            r.draw_text(
                &stats_txt,
                x + 12.0,
                *y + 66.0,
                w - 96.0,
                18.0,
                family,
                10.2 * fscale,
                500,
                Rgba::new(1.0, 1.0, 1.0, 0.78),
                TextAlign::Left,
                crisp,
            );

            let cancel_btn = RectF {
                x: x + w - 76.0,
                y: *y + 63.0,
                w: 64.0,
                h: 24.0,
            };
            let chov = cancel_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                cancel_btn.x,
                cancel_btn.y,
                cancel_btn.w,
                cancel_btn.h,
                10.0,
                Rgba::u8(248, 113, 113, if chov { 0.38 } else { 0.24 }),
            );
            r.draw_text(
                tr.cleaner_cancel,
                cancel_btn.x,
                cancel_btn.y,
                cancel_btn.w,
                cancel_btn.h,
                family,
                10.8 * fscale,
                700,
                Rgba::u8(254, 202, 202, 1.0),
                TextAlign::Center,
                crisp,
            );
            push_hit(&mut self.widgets, cancel_btn, WidgetAction::CleanerCancel);
            *y += ph + 8.0;
            return;
        }

        // View C — Completion Report Banner
        if self.cleaner.report_open {
            if let Some(ref rep) = snap.last_report {
                let rh = 78.0;
                r.fill_rounded_rect(x, *y, w, rh, 14.0, Rgba::u8(16, 185, 129, 0.16));
                r.draw_rounded_rect(x, *y, w, rh, 14.0, 1.0, Rgba::u8(52, 211, 153, 0.42));
                let rtitle = if rep.status == ExecutionStatus::Cancelled {
                    tr.cleaner_cancelled_title
                } else {
                    tr.cleaner_done_title
                };
                r.draw_text(
                    rtitle,
                    x + 12.0,
                    *y + 9.0,
                    w - 130.0,
                    18.0,
                    family,
                    12.0 * fscale,
                    700,
                    Rgba::u8(167, 243, 208, 1.0),
                    TextAlign::Left,
                    crisp,
                );
                let freed_txt = format!("+{}", format_bytes(rep.actual_freed_bytes));
                r.draw_text(
                    &freed_txt,
                    x + w - 116.0,
                    *y + 9.0,
                    104.0,
                    18.0,
                    family,
                    12.5 * fscale,
                    700,
                    Rgba::u8(52, 211, 153, 1.0),
                    TextAlign::Right,
                    crisp,
                );
                let detail_txt = format!(
                    "{}: {}   ·   {}: {}   ·   {}: {}",
                    tr.cleaner_deleted,
                    rep.deleted_files,
                    tr.cleaner_skipped,
                    rep.skipped_files,
                    tr.cleaner_failed,
                    rep.failed_files,
                );
                r.draw_text(
                    &detail_txt,
                    x + 12.0,
                    *y + 30.0,
                    w - 24.0,
                    16.0,
                    family,
                    10.8 * fscale,
                    500,
                    Rgba::new(1.0, 1.0, 1.0, 0.88),
                    TextAlign::Left,
                    crisp,
                );
                let ok_btn = RectF {
                    x: x + w - 88.0,
                    y: *y + 48.0,
                    w: 76.0,
                    h: 22.0,
                };
                let ohov = ok_btn.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    ok_btn.x,
                    ok_btn.y,
                    ok_btn.w,
                    ok_btn.h,
                    9.0,
                    Rgba::new(1.0, 1.0, 1.0, if ohov { 0.22 } else { 0.14 }),
                );
                r.draw_text(
                    tr.cleaner_back,
                    ok_btn.x,
                    ok_btn.y,
                    ok_btn.w,
                    ok_btn.h,
                    family,
                    10.5 * fscale,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, 0.95),
                    TextAlign::Center,
                    crisp,
                );
                push_hit(&mut self.widgets, ok_btn, WidgetAction::CleanerDismissReport);
                *y += rh + 8.0;
            }
        }

        // Inline 2-Step Confirmation Card (No blocking MessageBoxW!)
        let selected_ids = self.cleaner.selected_ids_ordered();
        let selected_bytes: u64 = snap
            .scan_results
            .iter()
            .filter(|r| selected_ids.contains(&r.category_id))
            .map(|r| r.reclaimable_bytes)
            .sum();
        let selected_files: u64 = snap
            .scan_results
            .iter()
            .filter(|r| selected_ids.contains(&r.category_id))
            .map(|r| r.file_count)
            .sum();

        if self.cleaner.confirm_open {
            let ch = 92.0;
            r.fill_rounded_rect(x, *y, w, ch, 14.0, Rgba::u8(239, 68, 68, 0.16));
            r.draw_rounded_rect(x, *y, w, ch, 14.0, 1.0, Rgba::u8(248, 113, 113, 0.45));
            r.draw_text(
                tr.cleaner_confirm_title,
                x + 12.0,
                *y + 9.0,
                w - 24.0,
                18.0,
                family,
                12.0 * fscale,
                700,
                Rgba::u8(254, 202, 202, 1.0),
                TextAlign::Left,
                crisp,
            );
            r.draw_text(
                tr.cleaner_confirm_warn,
                x + 12.0,
                *y + 28.0,
                w - 24.0,
                28.0,
                family,
                10.3 * fscale,
                400,
                Rgba::new(1.0, 1.0, 1.0, 0.85),
                TextAlign::Left,
                crisp,
            );
            let sum_txt = format!(
                "{} cats · {} files · {}",
                selected_ids.len(),
                selected_files,
                format_bytes(selected_bytes)
            );
            r.draw_text(
                &sum_txt,
                x + 12.0,
                *y + 62.0,
                w - 190.0,
                20.0,
                family,
                10.8 * fscale,
                600,
                Rgba::new(1.0, 1.0, 1.0, 0.92),
                TextAlign::Left,
                crisp,
            );

            let cancel_btn = RectF {
                x: x + w - 168.0,
                y: *y + 60.0,
                w: 62.0,
                h: 24.0,
            };
            let c_hov = cancel_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                cancel_btn.x,
                cancel_btn.y,
                cancel_btn.w,
                cancel_btn.h,
                10.0,
                Rgba::new(1.0, 1.0, 1.0, if c_hov { 0.22 } else { 0.12 }),
            );
            r.draw_text(
                tr.cleaner_cancel,
                cancel_btn.x,
                cancel_btn.y,
                cancel_btn.w,
                cancel_btn.h,
                family,
                10.8 * fscale,
                600,
                Rgba::new(1.0, 1.0, 1.0, 0.92),
                TextAlign::Center,
                crisp,
            );
            push_hit(&mut self.widgets, cancel_btn, WidgetAction::CleanerCancelConfirm);

            let del_btn = RectF {
                x: x + w - 100.0,
                y: *y + 60.0,
                w: 90.0,
                h: 24.0,
            };
            let d_hov = del_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                del_btn.x,
                del_btn.y,
                del_btn.w,
                del_btn.h,
                10.0,
                Rgba::u8(239, 68, 68, if d_hov { 0.95 } else { 0.80 }),
            );
            r.draw_text(
                tr.cleaner_confirm_btn,
                del_btn.x,
                del_btn.y,
                del_btn.w,
                del_btn.h,
                family,
                10.8 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 1.0),
                TextAlign::Center,
                crisp,
            );
            push_hit(&mut self.widgets, del_btn, WidgetAction::CleanerConfirmDelete);
            *y += ch + 8.0;

            // Show the actual selected files queued for deletion (with per-file uncheck!)
            for cat in snap
                .scan_results
                .iter()
                .filter(|c| selected_ids.contains(&c.category_id))
            {
                for f in cat
                    .files
                    .iter()
                    .filter(|f| !self.cleaner.excluded_files.contains(&f.path))
                {
                    let fh = 36.0;
                    r.fill_rounded_rect(x, *y, w, fh, 10.0, Rgba::new(1.0, 1.0, 1.0, 0.065));
                    let cb = RectF { x: x + 10.0, y: *y + 10.0, w: 16.0, h: 16.0 };
                    r.fill_rounded_rect(cb.x, cb.y, cb.w, cb.h, 4.5, accent.with_alpha(0.92));
                    draw_check_icon(r, cb.x + 8.0, cb.y + 8.0, Rgba::u8(15, 23, 42, 1.0));
                    push_hit(&mut self.widgets, cb, WidgetAction::CleanerToggleFile(f.path.clone()));
                    draw_file_icon(r, x + 35.0, *y + 18.0, Rgba::new(1.0, 1.0, 1.0, 0.55));
                    r.draw_text(&f.file_name, x + 46.0, *y + 4.0, w - 126.0, 15.0, family, 10.8 * fscale, 600, Rgba::new(1.0, 1.0, 1.0, 0.94), TextAlign::Left, crisp);
                    let sub = format!("{}  ·  {}", i18n::cleaner_cat_name(lang, cat.category_id), f.path.to_string_lossy());
                    r.draw_text(&sub, x + 46.0, *y + 19.0, w - 126.0, 13.0, family, 9.2 * fscale, 400, Rgba::new(1.0, 1.0, 1.0, 0.50), TextAlign::Left, crisp);
                    let sz = format_bytes(f.size_bytes);
                    r.draw_text(&sz, x + w - 74.0, *y + 9.0, 64.0, 18.0, family, 10.5 * fscale, 700, Rgba::u8(254, 202, 202, 0.95), TextAlign::Right, crisp);
                    *y += fh + 4.0;
                }
            }
            return;
        }

        // View B — Selection Toolbar (responsive to narrow Sidebar width!)
        let tb_h = 26.0;
        let narrow_tb = w < 420.0;
        let pills = [
            (tr.cleaner_select_safe, WidgetAction::CleanerSelectSafe, if narrow_tb { 58.0 } else { 70.0 }),
            (tr.cleaner_select_all, WidgetAction::CleanerSelectAll, if narrow_tb { 56.0 } else { 70.0 }),
            (tr.cleaner_deselect, WidgetAction::CleanerDeselectAll, if narrow_tb { 50.0 } else { 60.0 }),
        ];
        let mut px = x;
        for (label, act, pw) in pills {
            let rect = RectF {
                x: px,
                y: *y,
                w: pw,
                h: tb_h - 2.0,
            };
            let hov = rect.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                9.0,
                Rgba::new(1.0, 1.0, 1.0, if hov { 0.18 } else { 0.09 }),
            );
            r.draw_text(
                label,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                family,
                if narrow_tb { 9.6 } else { 10.5 } * fscale,
                600,
                Rgba::new(1.0, 1.0, 1.0, 0.88),
                TextAlign::Center,
                crisp,
            );
            push_hit(&mut self.widgets, rect, act);
            px += pw + 4.0;
        }

        let can_clean = !selected_ids.is_empty();
        let clean_label = if can_clean {
            format!("{} ({})", tr.cleaner_clean_btn, format_bytes(selected_bytes))
        } else {
            tr.cleaner_clean_btn.to_string()
        };
        let clean_w = if narrow_tb { 124.0 } else { 140.0 };
        let clean_btn = RectF {
            x: x + w - clean_w,
            y: *y,
            w: clean_w,
            h: tb_h - 2.0,
        };
        let cl_hov = clean_btn.contains(self.mouse_x, self.mouse_y) && can_clean;
        r.fill_rounded_rect(
            clean_btn.x,
            clean_btn.y,
            clean_btn.w,
            clean_btn.h,
            11.0,
            Rgba::u8(52, 211, 153, if !can_clean { 0.18 } else if cl_hov { 0.96 } else { 0.80 }),
        );
        r.draw_text(
            &clean_label,
            clean_btn.x,
            clean_btn.y,
            clean_btn.w,
            clean_btn.h,
            family,
            10.8 * fscale,
            700,
            Rgba::u8(15, 23, 42, if can_clean { 1.0 } else { 0.45 }),
            TextAlign::Center,
            crisp,
        );
        if can_clean {
            push_hit(&mut self.widgets, clean_btn, WidgetAction::CleanerOpenConfirm);
        }
        *y += tb_h + 6.0;

        // View B — Category Cards (P0 -> P2)
        for item in &snap.scan_results {
            let expanded = self.cleaner.expanded_id == Some(item.category_id);
            let card_h = if expanded { 82.0 } else { 46.0 };
            r.fill_rounded_rect(x, *y, w, card_h, 13.0, Rgba::new(1.0, 1.0, 1.0, 0.07));

            let eligible = self.cleaner.is_eligible(item.category_id);
            let checked = eligible && self.cleaner.selected.contains(&item.category_id);

            // Checkbox (or Handoff icon box)
            let cb = RectF {
                x: x + 10.0,
                y: *y + 14.0,
                w: 18.0,
                h: 18.0,
            };
            if item.handoff_only {
                r.fill_rounded_rect(cb.x, cb.y, cb.w, cb.h, 5.0, Rgba::u8(99, 102, 241, 0.26));
                r.draw_text(
                    "↗",
                    cb.x,
                    cb.y,
                    cb.w,
                    cb.h,
                    family,
                    11.0 * fscale,
                    700,
                    Rgba::u8(199, 210, 254, 0.95),
                    TextAlign::Center,
                    crisp,
                );
            } else {
                r.fill_rounded_rect(
                    cb.x,
                    cb.y,
                    cb.w,
                    cb.h,
                    5.0,
                    if checked {
                        accent.with_alpha(0.92)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, if eligible { 0.12 } else { 0.05 })
                    },
                );
                if checked {
                    draw_check_icon(
                        r,
                        cb.x + cb.w * 0.5,
                        cb.y + cb.h * 0.5,
                        Rgba::u8(15, 23, 42, 1.0),
                    );
                }
                if eligible {
                    push_hit(
                        &mut self.widgets,
                        cb,
                        WidgetAction::CleanerToggleCat(item.category_id),
                    );
                }
            }

            // Category Name + Size + Buttons strictly non-overlapping even at 370px width!
            let has_files = !item.files.is_empty();
            let size_x = x + w - if has_files { 172.0 } else { 122.0 };
            let name = i18n::cleaner_cat_name(lang, item.category_id);
            let name_max_w = (size_x - (x + 36.0) - 4.0).max(80.0);
            r.draw_text(
                name,
                x + 36.0,
                *y + 7.0,
                name_max_w,
                16.0,
                family,
                11.3 * fscale,
                600,
                Rgba::new(1.0, 1.0, 1.0, 0.95),
                TextAlign::Left,
                crisp,
            );

            // Risk Badge + File Count subtitle
            let (risk_lbl, risk_bg, risk_fg) = match item.risk_level {
                CleanupRiskLevel::Safe => (
                    tr.cleaner_risk_safe,
                    Rgba::u8(16, 185, 129, 0.22),
                    Rgba::u8(167, 243, 208, 0.96),
                ),
                CleanupRiskLevel::Caution => (
                    tr.cleaner_risk_caution,
                    Rgba::u8(245, 158, 11, 0.22),
                    Rgba::u8(253, 230, 138, 0.96),
                ),
                CleanupRiskLevel::Advanced => (
                    tr.cleaner_risk_adv,
                    Rgba::u8(244, 63, 94, 0.22),
                    Rgba::u8(254, 205, 211, 0.96),
                ),
            };
            let badge_w = 54.0;
            r.fill_rounded_rect(x + 36.0, *y + 25.0, badge_w, 15.0, 5.0, risk_bg);
            r.draw_text(
                risk_lbl,
                x + 36.0,
                *y + 25.0,
                badge_w,
                15.0,
                family,
                9.2 * fscale,
                700,
                risk_fg,
                TextAlign::Center,
                crisp,
            );

            let mut sub_x = x + 36.0 + badge_w + 5.0;
            if item.handoff_only {
                r.fill_rounded_rect(sub_x, *y + 25.0, 52.0, 15.0, 5.0, Rgba::u8(99, 102, 241, 0.24));
                r.draw_text(
                    tr.cleaner_handoff_badge,
                    sub_x,
                    *y + 25.0,
                    52.0,
                    15.0,
                    family,
                    9.2 * fscale,
                    700,
                    Rgba::u8(199, 210, 254, 0.95),
                    TextAlign::Center,
                    crisp,
                );
                sub_x += 57.0;
            } else if item.requires_admin {
                r.fill_rounded_rect(sub_x, *y + 25.0, 44.0, 15.0, 5.0, Rgba::new(1.0, 1.0, 1.0, 0.12));
                r.draw_text(
                    tr.cleaner_admin_badge,
                    sub_x,
                    *y + 25.0,
                    44.0,
                    15.0,
                    family,
                    9.2 * fscale,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, if snap.is_elevated { 0.90 } else { 0.55 }),
                    TextAlign::Center,
                    crisp,
                );
                sub_x += 49.0;
            }

            let count_avail = (size_x - sub_x - 2.0).max(0.0);
            if count_avail >= 26.0 {
                let count_txt = format!("{} files", item.file_count);
                r.draw_text(
                    &count_txt,
                    sub_x,
                    *y + 25.0,
                    count_avail,
                    15.0,
                    family,
                    9.6 * fscale,
                    400,
                    Rgba::new(1.0, 1.0, 1.0, 0.58),
                    TextAlign::Left,
                    crisp,
                );
            }

            // Size readout
            let size_txt = format_bytes(item.reclaimable_bytes);
            r.draw_text(
                &size_txt,
                size_x,
                *y + 14.0,
                62.0,
                18.0,
                family,
                11.0 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, if item.reclaimable_bytes > 0 { 0.95 } else { 0.45 }),
                TextAlign::Right,
                crisp,
            );

            // Inspect Files button (shows actual files in this category!)
            if has_files {
                let files_btn = RectF {
                    x: x + w - 106.0,
                    y: *y + 12.0,
                    w: 48.0,
                    h: 22.0,
                };
                let fhov = files_btn.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    files_btn.x,
                    files_btn.y,
                    files_btn.w,
                    files_btn.h,
                    8.0,
                    accent.with_alpha(if fhov { 0.34 } else { 0.18 }),
                );
                r.draw_text(
                    tr.cleaner_inspect_files,
                    files_btn.x,
                    files_btn.y,
                    files_btn.w,
                    files_btn.h,
                    family,
                    9.8 * fscale,
                    600,
                    Rgba::new(1.0, 1.0, 1.0, 0.94),
                    TextAlign::Center,
                    crisp,
                );
                push_hit(
                    &mut self.widgets,
                    files_btn,
                    WidgetAction::CleanerInspectCat(item.category_id),
                );
            }

            // Details toggle button
            let det_btn = RectF {
                x: x + w - 54.0,
                y: *y + 12.0,
                w: 44.0,
                h: 22.0,
            };
            let dhov = det_btn.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                det_btn.x,
                det_btn.y,
                det_btn.w,
                det_btn.h,
                8.0,
                Rgba::new(1.0, 1.0, 1.0, if dhov { 0.18 } else { 0.09 }),
            );
            r.draw_text(
                if expanded { tr.cleaner_hide } else { tr.cleaner_details },
                det_btn.x,
                det_btn.y,
                det_btn.w,
                det_btn.h,
                family,
                9.8 * fscale,
                600,
                Rgba::new(1.0, 1.0, 1.0, 0.85),
                TextAlign::Center,
                crisp,
            );
            push_hit(
                &mut self.widgets,
                det_btn,
                WidgetAction::CleanerToggleDetails(item.category_id),
            );

            // Expanded description + optional Windows Handoff button
            if expanded {
                r.draw_line(
                    x + 12.0,
                    *y + 46.0,
                    x + w - 12.0,
                    *y + 46.0,
                    1.0,
                    Rgba::new(1.0, 1.0, 1.0, 0.10),
                );
                let desc_w = if item.handoff_only { w - 118.0 } else { w - 24.0 };
                r.draw_text(
                    i18n::cleaner_cat_desc(lang, item.category_id),
                    x + 12.0,
                    *y + 51.0,
                    desc_w,
                    26.0,
                    family,
                    10.0 * fscale,
                    400,
                    Rgba::new(1.0, 1.0, 1.0, 0.78),
                    TextAlign::Left,
                    crisp,
                );
                if item.handoff_only {
                    let open_btn = RectF {
                        x: x + w - 100.0,
                        y: *y + 52.0,
                        w: 90.0,
                        h: 22.0,
                    };
                    let ohov = open_btn.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(
                        open_btn.x,
                        open_btn.y,
                        open_btn.w,
                        open_btn.h,
                        9.0,
                        Rgba::u8(99, 102, 241, if ohov { 0.45 } else { 0.28 }),
                    );
                    r.draw_text(
                        tr.cleaner_open_win,
                        open_btn.x,
                        open_btn.y,
                        open_btn.w,
                        open_btn.h,
                        family,
                        10.0 * fscale,
                        600,
                        Rgba::u8(224, 231, 255, 1.0),
                        TextAlign::Center,
                        crisp,
                    );
                    push_hit(&mut self.widgets, open_btn, WidgetAction::CleanerOpenHandoff);
                }
            }

            *y += card_h + 6.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pills_row(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: f32,
        w: f32,
        view_y: f32,
        view_h: f32,
        title: &str,
        sub: &str,
        pills: &[(&str, bool, WidgetAction)],
        accent: Rgba,
        family: &str,
        fscale: f32,
        base_w: u16,
        crisp: bool,
    ) -> f32 {
        let mut widths: Vec<f32> = Vec::with_capacity(pills.len());
        let mut total_pw = 0.0f32;
        for (lbl, _, _) in pills {
            let pw = (r.measure_text_width(lbl, family, 10.6 * fscale, 600) + 16.0).max(38.0);
            widths.push(pw);
            total_pw += pw;
        }
        let gap = 5.0f32;
        total_pw += (pills.len().saturating_sub(1) as f32) * gap;

        let title_need = r.measure_text_width(title, family, 12.0 * fscale, 600);
        let sub_need = r.measure_text_width(sub, family, 10.6 * fscale, base_w);
        let avail_side = w - total_pw - 28.0;
        let stack = avail_side < 155.0 || title_need > avail_side + 4.0 || sub_need > avail_side + 12.0;

        let h = if stack { 74.0 } else { 48.0 };
        r.fill_rounded_rect(x, y, w, h, 13.0, Rgba::u8(13, 20, 34, 0.56));
        r.draw_rounded_rect(x, y, w, h, 13.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.11));

        let label_w = if stack {
            (w - 24.0).max(80.0)
        } else {
            avail_side.max(60.0)
        };
        r.draw_text(
            title,
            x + 12.0,
            y + 7.0,
            label_w,
            17.0,
            family,
            12.0 * fscale,
            600,
            Rgba::new(1.0, 1.0, 1.0, 0.96),
            TextAlign::Left,
            crisp,
        );
        r.draw_text(
            sub,
            x + 12.0,
            y + 23.5,
            label_w,
            16.0,
            family,
            10.6 * fscale,
            base_w,
            Rgba::new(1.0, 1.0, 1.0, 0.65),
            TextAlign::Left,
            crisp,
        );

        let pill_y = if stack { y + 43.5 } else { y + 12.0 };
        if stack && !pills.is_empty() {
            // Equal/proportional full-width Bento pills across bottom row — ZERO overflow!
            let inner_avail = (w - 24.0 - gap * (pills.len().saturating_sub(1) as f32)).max(60.0);
            let raw_sum: f32 = widths.iter().sum::<f32>().max(1.0);
            let mut px = x + 12.0;
            for (i, (lbl, active, act)) in pills.iter().enumerate() {
                let pw = (inner_avail * (widths[i] / raw_sum)).max(32.0);
                let pr = RectF {
                    x: px,
                    y: pill_y,
                    w: pw,
                    h: 23.0,
                };
                let hov = pr.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    pr.x,
                    pr.y,
                    pr.w,
                    pr.h,
                    11.5,
                    if *active {
                        accent.with_alpha(0.32)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, if hov { 0.18 } else { 0.10 })
                    },
                );
                if *active {
                    r.draw_rounded_rect(pr.x, pr.y, pr.w, pr.h, 11.5, 1.0, accent.with_alpha(0.65));
                }
                r.draw_text(
                    lbl,
                    pr.x + 2.0,
                    pr.y,
                    (pr.w - 4.0).max(16.0),
                    pr.h,
                    family,
                    10.4 * fscale,
                    if *active { 700 } else { 600 },
                    Rgba::new(1.0, 1.0, 1.0, if *active { 1.0 } else { 0.82 }),
                    TextAlign::Center,
                    crisp,
                );
                if pr.y + pr.h > view_y && pr.y < view_y + view_h {
                    self.widgets.push(HitItem {
                        rect: pr,
                        action: act.clone(),
                    });
                }
                px += pw + gap;
            }
        } else {
            let mut px = x + w - 10.0 - total_pw;
            for (i, (lbl, active, act)) in pills.iter().enumerate() {
                let pw = widths[i];
                let pr = RectF {
                    x: px,
                    y: pill_y,
                    w: pw,
                    h: 24.0,
                };
                let hov = pr.contains(self.mouse_x, self.mouse_y);
                r.fill_rounded_rect(
                    pr.x,
                    pr.y,
                    pr.w,
                    pr.h,
                    12.0,
                    if *active {
                        accent.with_alpha(0.32)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, if hov { 0.18 } else { 0.10 })
                    },
                );
                if *active {
                    r.draw_rounded_rect(pr.x, pr.y, pr.w, pr.h, 12.0, 1.0, accent.with_alpha(0.65));
                }
                r.draw_text(
                    lbl,
                    pr.x,
                    pr.y,
                    pr.w,
                    pr.h,
                    family,
                    10.6 * fscale,
                    if *active { 700 } else { 600 },
                    Rgba::new(1.0, 1.0, 1.0, if *active { 1.0 } else { 0.82 }),
                    TextAlign::Center,
                    crisp,
                );
                if pr.y + pr.h > view_y && pr.y < view_y + view_h {
                    self.widgets.push(HitItem {
                        rect: pr,
                        action: act.clone(),
                    });
                }
                px += pw + gap;
            }
        }
        y + h + 8.0
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_font_family_card(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: f32,
        w: f32,
        view_y: f32,
        view_h: f32,
        title: &str,
        sub: &str,
        cur_font: &str,
        accent: Rgba,
        family: &str,
        fscale: f32,
        base_w: u16,
        crisp: bool,
    ) -> f32 {
        use crate::services::fonts::{is_font_cached, total_cached_bytes, FONT_CATALOG};

        let tr = i18n::tr(Lang::from_code(&self.config.language));
        let cached_bytes = total_cached_bytes();
        let storage_txt = if cached_bytes >= 1024 * 1024 {
            format!("{:.2} MB", cached_bytes as f64 / (1024.0 * 1024.0))
        } else {
            format!("{} KB", (cached_bytes + 512) / 1024)
        };
        let badge_w = (r.measure_text_width(&storage_txt, family, 9.8 * fscale, 600) + 16.0).max(46.0);

        if !self.font_picker_open {
            let h = 48.0;
            let hdr_r = RectF { x, y, w, h };
            let hov = hdr_r.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                x,
                y,
                w,
                h,
                14.0,
                Rgba::new(1.0, 1.0, 1.0, if hov { 0.11 } else { 0.075 }),
            );
            r.draw_rounded_rect(x, y, w, h, 14.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.09));

            let chev_cx = x + w - 20.0;
            let chev_cy = y + h * 0.5;
            draw_chevron_icon(r, chev_cx, chev_cy, false, Rgba::new(1.0, 1.0, 1.0, 0.78));

            let badge_r = RectF {
                x: chev_cx - 14.0 - badge_w,
                y: y + 14.0,
                w: badge_w,
                h: 20.0,
            };
            r.fill_rounded_rect(badge_r.x, badge_r.y, badge_r.w, badge_r.h, 9.0, accent.with_alpha(0.16));
            r.draw_rounded_rect(badge_r.x, badge_r.y, badge_r.w, badge_r.h, 9.0, 1.0, accent.with_alpha(0.35));
            r.draw_text(
                &storage_txt,
                badge_r.x,
                badge_r.y,
                badge_r.w,
                badge_r.h,
                family,
                9.8 * fscale,
                600,
                Rgba::new(0.76, 0.92, 1.0, 0.96),
                TextAlign::Center,
                crisp,
            );

            let label_w = (badge_r.x - x - 20.0).max(120.0);
            r.draw_text(
                title,
                x + 12.0,
                y + 8.0,
                label_w,
                16.0,
                family,
                12.0 * fscale,
                700,
                Rgba::new(1.0, 1.0, 1.0, 0.96),
                TextAlign::Left,
                crisp,
            );
            r.draw_text(
                cur_font,
                x + 12.0,
                y + 25.0,
                label_w,
                15.0,
                cur_font,
                10.8 * fscale,
                500,
                accent.with_alpha(0.92),
                TextAlign::Left,
                crisp,
            );

            if hdr_r.y + hdr_r.h > view_y && hdr_r.y < view_y + view_h {
                self.widgets.push(HitItem {
                    rect: hdr_r,
                    action: WidgetAction::ToggleFontPicker,
                });
            }
            return y + h + 8.0;
        }

        let query = if self.focused_field == Some(FieldId::FontSearch) {
            format!("{}{}", self.edit_buffer, self.ime_comp)
                .trim()
                .to_lowercase()
        } else {
            self.font_search.trim().to_lowercase()
        };
        let flt = self.font_filter;

        let filtered: Vec<&crate::services::fonts::FontSpec> = FONT_CATALOG
            .iter()
            .filter(|f| {
                if !query.is_empty() && !f.id.to_lowercase().contains(&query) {
                    return false;
                }
                let is_local = f.is_system() || is_font_cached(f.id);
                match flt {
                    1 => f.vietnamese_ready,
                    2 => is_local,
                    3 => !is_local,
                    _ => true,
                }
            })
            .collect();

        let row_h = 44.0;
        let row_gap = 6.0;
        let err_h = if self.font_failed.is_some() { 18.0 } else { 0.0 };
        let list_h = if filtered.is_empty() {
            34.0
        } else {
            filtered.len() as f32 * row_h + (filtered.len().saturating_sub(1)) as f32 * row_gap
        };
        let header_h = 104.0 + err_h;
        let total_h = header_h + list_h + 10.0;

        r.fill_rounded_rect(x, y, w, total_h, 14.0, Rgba::new(1.0, 1.0, 1.0, 0.075));
        r.draw_rounded_rect(x, y, w, total_h, 14.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.09));

        // 1. Clickable card header (collapse toggle) + storage badge + chevron
        let hdr_hit = RectF { x, y, w, h: 40.0 };
        let chev_cx = x + w - 20.0;
        let chev_cy = y + 20.0;
        draw_chevron_icon(r, chev_cx, chev_cy, true, Rgba::new(1.0, 1.0, 1.0, 0.78));

        let badge_r = RectF {
            x: chev_cx - 14.0 - badge_w,
            y: y + 10.0,
            w: badge_w,
            h: 20.0,
        };
        r.fill_rounded_rect(badge_r.x, badge_r.y, badge_r.w, badge_r.h, 9.0, accent.with_alpha(0.16));
        r.draw_rounded_rect(badge_r.x, badge_r.y, badge_r.w, badge_r.h, 9.0, 1.0, accent.with_alpha(0.35));
        r.draw_text(
            &storage_txt,
            badge_r.x,
            badge_r.y,
            badge_r.w,
            badge_r.h,
            family,
            9.8 * fscale,
            600,
            Rgba::new(0.76, 0.92, 1.0, 0.96),
            TextAlign::Center,
            crisp,
        );

        let label_w = (badge_r.x - x - 20.0).max(120.0);
        r.draw_text(
            title,
            x + 12.0,
            y + 8.0,
            label_w,
            16.0,
            family,
            12.0 * fscale,
            700,
            Rgba::new(1.0, 1.0, 1.0, 0.96),
            TextAlign::Left,
            crisp,
        );
        r.draw_text(
            sub,
            x + 12.0,
            y + 24.0,
            label_w,
            14.0,
            family,
            10.2 * fscale,
            base_w,
            Rgba::new(1.0, 1.0, 1.0, 0.62),
            TextAlign::Left,
            crisp,
        );
        if hdr_hit.y + hdr_hit.h > view_y && hdr_hit.y < view_y + view_h {
            self.widgets.push(HitItem {
                rect: hdr_hit,
                action: WidgetAction::ToggleFontPicker,
            });
        }

        // 2. Search input box (FieldId::FontSearch)
        let sbox = RectF {
            x: x + 12.0,
            y: y + 43.0,
            w: w - 24.0,
            h: 28.0,
        };
        let s_foc = self.focused_field == Some(FieldId::FontSearch);
        r.fill_rounded_rect(
            sbox.x,
            sbox.y,
            sbox.w,
            sbox.h,
            9.0,
            Rgba::new(0.0, 0.0, 0.0, if s_foc { 0.38 } else { 0.24 }),
        );
        r.draw_rounded_rect(
            sbox.x,
            sbox.y,
            sbox.w,
            sbox.h,
            9.0,
            1.0,
            if s_foc {
                accent.with_alpha(0.75)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.14)
            },
        );
        draw_search_icon(
            r,
            sbox.x + 13.0,
            sbox.y + sbox.h * 0.5,
            Rgba::new(1.0, 1.0, 1.0, 0.58),
        );
        let display_q = if s_foc {
            format!("{}{}|", self.edit_buffer, self.ime_comp)
        } else if self.font_search.is_empty() {
            tr.font_search_ph.to_string()
        } else {
            self.font_search.clone()
        };
        let q_color = if !s_foc && self.font_search.is_empty() {
            Rgba::new(1.0, 1.0, 1.0, 0.42)
        } else {
            Rgba::new(1.0, 1.0, 1.0, 0.94)
        };
        let has_q = !query.is_empty();
        let text_w = sbox.w - if has_q { 52.0 } else { 30.0 };
        r.draw_text(
            &display_q,
            sbox.x + 26.0,
            sbox.y,
            text_w.max(40.0),
            sbox.h,
            family,
            11.0 * fscale,
            500,
            q_color,
            TextAlign::Left,
            crisp,
        );
        if sbox.y + sbox.h > view_y && sbox.y < view_y + view_h {
            self.widgets.push(HitItem {
                rect: RectF {
                    x: sbox.x,
                    y: sbox.y,
                    w: if has_q { sbox.w - 26.0 } else { sbox.w },
                    h: sbox.h,
                },
                action: WidgetAction::FocusField(FieldId::FontSearch),
            });
            if has_q {
                let clr = RectF {
                    x: sbox.x + sbox.w - 24.0,
                    y: sbox.y + 3.0,
                    w: 22.0,
                    h: 22.0,
                };
                draw_close_icon(
                    r,
                    clr.x + clr.w * 0.5,
                    clr.y + clr.h * 0.5,
                    Rgba::new(1.0, 1.0, 1.0, 0.65),
                );
                self.widgets.push(HitItem {
                    rect: clr,
                    action: WidgetAction::ClearFontSearch,
                });
            }
        }

        // 3. Filter pills (All | Vietnamese | Local | Cloud)
        let filters = [
            (0u8, tr.font_filter_all),
            (1u8, tr.font_filter_vi),
            (2u8, tr.font_filter_local),
            (3u8, tr.font_filter_cloud),
        ];
        let mut fx = x + 12.0;
        let fy = y + 77.0;
        for (fid, flbl) in filters {
            let fw = (r.measure_text_width(flbl, family, 10.0 * fscale, 600) + 18.0).max(46.0);
            let fr = RectF {
                x: fx,
                y: fy,
                w: fw,
                h: 21.0,
            };
            let active = flt == fid;
            let hov = fr.contains(self.mouse_x, self.mouse_y);
            r.fill_rounded_rect(
                fr.x,
                fr.y,
                fr.w,
                fr.h,
                10.0,
                if active {
                    accent.with_alpha(0.24)
                } else {
                    Rgba::new(1.0, 1.0, 1.0, if hov { 0.12 } else { 0.06 })
                },
            );
            if active {
                r.draw_rounded_rect(fr.x, fr.y, fr.w, fr.h, 10.0, 1.0, accent.with_alpha(0.55));
            }
            r.draw_text(
                flbl,
                fr.x,
                fr.y,
                fr.w,
                fr.h,
                family,
                10.0 * fscale,
                600,
                Rgba::new(1.0, 1.0, 1.0, if active { 0.98 } else { 0.72 }),
                TextAlign::Center,
                crisp,
            );
            if fr.y + fr.h > view_y && fr.y < view_y + view_h {
                self.widgets.push(HitItem {
                    rect: fr,
                    action: WidgetAction::SetFontFilter(fid),
                });
            }
            fx += fw + 5.0;
        }

        // Optional download error hint
        let mut ry = y + 104.0;
        if self.font_failed.is_some() {
            r.draw_text(
                tr.font_dl_err,
                x + 12.0,
                ry - 2.0,
                w - 24.0,
                16.0,
                family,
                10.0 * fscale,
                600,
                Rgba::u8(248, 113, 113, 0.95),
                TextAlign::Left,
                crisp,
            );
            ry += 18.0;
        }

        // 4. Filtered Font Rows
        if filtered.is_empty() {
            r.draw_text(
                tr.font_empty,
                x + 12.0,
                ry + 4.0,
                w - 24.0,
                24.0,
                family,
                11.0 * fscale,
                500,
                Rgba::new(1.0, 1.0, 1.0, 0.55),
                TextAlign::Center,
                crisp,
            );
        } else {
            for spec in filtered {
                let is_sys = spec.is_system();
                let is_cached = !is_sys && is_font_cached(spec.id);
                let is_local = is_sys || is_cached;
                let is_active = cur_font.eq_ignore_ascii_case(spec.id);
                let is_busy = self
                    .font_downloading
                    .as_deref()
                    .map(|d| d.eq_ignore_ascii_case(spec.id))
                    .unwrap_or(false);

                let rr = RectF {
                    x: x + 10.0,
                    y: ry,
                    w: w - 20.0,
                    h: row_h,
                };
                if rr.y + rr.h > view_y && rr.y < view_y + view_h {
                    let hov = rr.contains(self.mouse_x, self.mouse_y);
                    r.fill_rounded_rect(
                        rr.x,
                        rr.y,
                        rr.w,
                        rr.h,
                        11.0,
                        if is_active {
                            accent.with_alpha(0.14)
                        } else {
                            Rgba::new(1.0, 1.0, 1.0, if hov { 0.09 } else { 0.05 })
                        },
                    );
                    if is_active {
                        r.draw_rounded_rect(
                            rr.x,
                            rr.y,
                            rr.w,
                            rr.h,
                            11.0,
                            1.0,
                            accent.with_alpha(0.48),
                        );
                    }

                    // Right-side action button (+ optional delete button for cached fonts)
                    let trash_space = if is_cached && !is_busy { 30.0 } else { 0.0 };
                    let btn_lbl = if is_busy {
                        tr.font_btn_dl_busy
                    } else if is_active {
                        tr.font_btn_active
                    } else if is_local {
                        tr.font_btn_use
                    } else {
                        tr.font_btn_dl
                    };
                    let has_dl_icon = !is_local && !is_busy;
                    let btn_w = (r.measure_text_width(btn_lbl, family, 10.2 * fscale, 600)
                        + if has_dl_icon { 30.0 } else { 20.0 })
                    .max(58.0);
                    let btn_r = RectF {
                        x: rr.x + rr.w - 8.0 - trash_space - btn_w,
                        y: rr.y + 9.0,
                        w: btn_w,
                        h: 26.0,
                    };
                    let btn_hov = btn_r.contains(self.mouse_x, self.mouse_y);
                    let (btn_bg, btn_border, btn_fg) = if is_active {
                        (
                            Rgba::u8(52, 211, 153, 0.18),
                            Rgba::u8(52, 211, 153, 0.45),
                            Rgba::u8(167, 243, 208, 0.98),
                        )
                    } else if !is_local || is_busy {
                        (
                            accent.with_alpha(if btn_hov { 0.30 } else { 0.20 }),
                            accent.with_alpha(0.50),
                            Rgba::new(0.88, 0.96, 1.0, 0.98),
                        )
                    } else {
                        (
                            Rgba::new(1.0, 1.0, 1.0, if btn_hov { 0.18 } else { 0.10 }),
                            Rgba::new(1.0, 1.0, 1.0, 0.16),
                            Rgba::new(1.0, 1.0, 1.0, 0.92),
                        )
                    };
                    r.fill_rounded_rect(btn_r.x, btn_r.y, btn_r.w, btn_r.h, 9.0, btn_bg);
                    r.draw_rounded_rect(btn_r.x, btn_r.y, btn_r.w, btn_r.h, 9.0, 1.0, btn_border);
                    if has_dl_icon {
                        draw_download_icon(r, btn_r.x + 12.0, btn_r.y + btn_r.h * 0.5, btn_fg);
                        r.draw_text(
                            btn_lbl,
                            btn_r.x + 20.0,
                            btn_r.y,
                            btn_r.w - 24.0,
                            btn_r.h,
                            family,
                            10.2 * fscale,
                            600,
                            btn_fg,
                            TextAlign::Center,
                            crisp,
                        );
                    } else {
                        r.draw_text(
                            btn_lbl,
                            btn_r.x,
                            btn_r.y,
                            btn_r.w,
                            btn_r.h,
                            family,
                            10.2 * fscale,
                            600,
                            btn_fg,
                            TextAlign::Center,
                            crisp,
                        );
                    }
                    if !is_active && !is_busy {
                        self.widgets.push(HitItem {
                            rect: btn_r,
                            action: if is_local {
                                WidgetAction::SetFontFamily(spec.id)
                            } else {
                                WidgetAction::DownloadFont(spec.id)
                            },
                        });
                    }

                    if is_cached && !is_busy {
                        let tr_r = RectF {
                            x: rr.x + rr.w - 34.0,
                            y: rr.y + 9.0,
                            w: 26.0,
                            h: 26.0,
                        };
                        let tr_hov = tr_r.contains(self.mouse_x, self.mouse_y);
                        r.fill_rounded_rect(
                            tr_r.x,
                            tr_r.y,
                            tr_r.w,
                            tr_r.h,
                            9.0,
                            Rgba::u8(248, 113, 113, if tr_hov { 0.24 } else { 0.12 }),
                        );
                        draw_trash_icon(
                            r,
                            tr_r.x + tr_r.w * 0.5,
                            tr_r.y + tr_r.h * 0.5,
                            Rgba::u8(252, 165, 165, 0.95),
                        );
                        self.widgets.push(HitItem {
                            rect: tr_r,
                            action: WidgetAction::DeleteFont(spec.id),
                        });
                    }

                    // Left-side font name + status tag + preview sample
                    let preview_font = if is_local { spec.id } else { family };
                    let info_w = (btn_r.x - rr.x - 16.0).max(80.0);
                    let name_w = r.measure_text_width(spec.id, preview_font, 11.8 * fscale, 700);
                    r.draw_text(
                        spec.id,
                        rr.x + 10.0,
                        rr.y + 5.0,
                        info_w,
                        16.0,
                        preview_font,
                        11.8 * fscale,
                        700,
                        Rgba::new(1.0, 1.0, 1.0, 0.96),
                        TextAlign::Left,
                        crisp,
                    );

                    let (tag_txt, tag_bg, tag_fg) = if is_sys {
                        (
                            tr.font_tag_sys.to_string(),
                            Rgba::new(1.0, 1.0, 1.0, 0.09),
                            Rgba::new(1.0, 1.0, 1.0, 0.72),
                        )
                    } else if is_cached {
                        (
                            format!("{} · {} KB", tr.font_tag_cached, spec.size_kb),
                            Rgba::u8(52, 211, 153, 0.15),
                            Rgba::u8(110, 231, 183, 0.95),
                        )
                    } else {
                        (
                            format!("{} · {} KB", tr.font_tag_cloud, spec.size_kb),
                            Rgba::u8(96, 165, 250, 0.15),
                            Rgba::u8(147, 197, 253, 0.95),
                        )
                    };
                    let tag_x = rr.x + 10.0 + name_w + 8.0;
                    let tag_w = r.measure_text_width(&tag_txt, family, 9.0 * fscale, 600) + 10.0;
                    if tag_x + tag_w < btn_r.x - 6.0 {
                        r.fill_rounded_rect(tag_x, rr.y + 6.0, tag_w, 14.0, 6.0, tag_bg);
                        r.draw_text(
                            &tag_txt,
                            tag_x,
                            rr.y + 6.0,
                            tag_w,
                            14.0,
                            family,
                            9.0 * fscale,
                            600,
                            tag_fg,
                            TextAlign::Center,
                            crisp,
                        );
                    }

                    r.draw_text(
                        tr.font_sample,
                        rr.x + 10.0,
                        rr.y + 23.0,
                        info_w,
                        15.0,
                        preview_font,
                        10.2 * fscale,
                        500,
                        Rgba::new(1.0, 1.0, 1.0, 0.62),
                        TextAlign::Left,
                        crisp,
                    );
                }
                ry += row_h + row_gap;
            }
        }

        y + total_h + 8.0
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slider_num_row(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: f32,
        w: f32,
        view_y: f32,
        view_h: f32,
        title: &str,
        sub: &str,
        slider_id: SliderId,
        val: f32,
        min: f32,
        max: f32,
        field: FieldId,
        unit: &str,
        accent: Rgba,
        family: &str,
        fscale: f32,
        base_w: u16,
        crisp: bool,
    ) -> f32 {
        let sub_need = r.measure_text_width(sub, family, 10.6 * fscale, base_w);
        let title_need = r.measure_text_width(title, family, 12.0 * fscale, 600);
        let side_avail = w - 208.0;
        let stack = w < 435.0 || sub_need > side_avail + 6.0 || title_need > side_avail + 4.0;
        let h = if stack { 66.0 } else { 48.0 };

        r.fill_rounded_rect(x, y, w, h, 13.0, Rgba::u8(13, 20, 34, 0.56));
        r.draw_rounded_rect(x, y, w, h, 13.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.11));

        let txt_w = if stack {
            (w - 96.0).max(120.0)
        } else {
            side_avail.max(100.0)
        };
        r.draw_text(
            title,
            x + 12.0,
            y + 7.0,
            txt_w,
            17.0,
            family,
            12.0 * fscale,
            600,
            Rgba::new(1.0, 1.0, 1.0, 0.96),
            TextAlign::Left,
            crisp,
        );
        r.draw_text(
            sub,
            x + 12.0,
            y + 23.5,
            txt_w,
            16.0,
            family,
            10.5 * fscale,
            base_w,
            Rgba::new(1.0, 1.0, 1.0, 0.65),
            TextAlign::Left,
            crisp,
        );

        let track = if stack {
            RectF {
                x: x + 12.0,
                y: y + 42.0,
                w: (w - 24.0).max(80.0),
                h: 18.0,
            }
        } else {
            RectF {
                x: x + w - 194.0,
                y: y + 14.0,
                w: 106.0,
                h: 20.0,
            }
        };
        let ratio = ((val - min) / (max - min).max(0.001)).clamp(0.0, 1.0);
        draw_slider(r, track, ratio, accent);
        if track.y + track.h > view_y && track.y < view_y + view_h {
            self.widgets.push(HitItem {
                rect: track,
                action: WidgetAction::DragSlider {
                    id: slider_id,
                    min,
                    max,
                },
            });
        }

        self.draw_field_box(
            r,
            RectF {
                x: x + w - 80.0,
                y: if stack { y + 8.0 } else { y + 11.0 },
                w: 70.0,
                h: 25.0,
            },
            field,
            unit,
            view_y,
            view_h,
            accent,
            family,
            fscale,
            crisp,
        );

        y + h + 8.0
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toggle_row(
        &mut self,
        r: &mut NativeRenderer,
        x: f32,
        y: f32,
        w: f32,
        view_y: f32,
        view_h: f32,
        title: &str,
        sub: &str,
        on: bool,
        action: WidgetAction,
        accent: Rgba,
        family: &str,
        fscale: f32,
        base_w: u16,
        crisp: bool,
    ) -> f32 {
        let h = 48.0;
        r.fill_rounded_rect(x, y, w, h, 13.0, Rgba::u8(13, 20, 34, 0.56));
        r.draw_rounded_rect(x, y, w, h, 13.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.11));
        r.draw_text(
            title,
            x + 12.0,
            y + 7.0,
            w - 68.0,
            17.0,
            family,
            12.0 * fscale,
            600,
            Rgba::new(1.0, 1.0, 1.0, 0.96),
            TextAlign::Left,
            crisp,
        );
        r.draw_text(
            sub,
            x + 12.0,
            y + 24.0,
            w - 68.0,
            16.0,
            family,
            11.0 * fscale,
            base_w,
            Rgba::new(1.0, 1.0, 1.0, 0.65),
            TextAlign::Left,
            crisp,
        );

        let sw = RectF {
            x: x + w - 50.0,
            y: y + 13.0,
            w: 38.0,
            h: 22.0,
        };
        r.fill_rounded_rect(
            sw.x,
            sw.y,
            sw.w,
            sw.h,
            11.0,
            if on {
                accent.with_alpha(0.88)
            } else {
                Rgba::u8(6, 10, 18, 0.68)
            },
        );
        r.draw_rounded_rect(
            sw.x,
            sw.y,
            sw.w,
            sw.h,
            11.0,
            1.0,
            if on {
                Rgba::new(0.92, 1.0, 1.0, 0.55)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.16)
            },
        );
        let knob_x = if on { sw.x + 27.0 } else { sw.x + 11.0 };
        r.fill_circle(knob_x, sw.y + 11.0, 8.2, Rgba::new(1.0, 1.0, 1.0, 0.98));

        if sw.y + sw.h > view_y && sw.y < view_y + view_h {
            self.widgets.push(HitItem { rect: sw, action });
        }
        y + h + 8.0
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_field_box(
        &mut self,
        r: &mut NativeRenderer,
        rect: RectF,
        field: FieldId,
        unit: &str,
        view_y: f32,
        view_h: f32,
        accent: Rgba,
        family: &str,
        fscale: f32,
        crisp: bool,
    ) {
        let focused = self.focused_field == Some(field);
        let hov = rect.contains(self.mouse_x, self.mouse_y);
        r.fill_rounded_rect(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            9.0,
            if focused {
                accent.with_alpha(0.20)
            } else if hov {
                Rgba::u8(16, 24, 40, 0.76)
            } else {
                Rgba::u8(6, 10, 18, 0.66)
            },
        );
        r.draw_rounded_rect(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            9.0,
            1.0,
            if focused {
                accent.with_alpha(0.92)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.16)
            },
        );

        let blink = (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            / 500)
            .is_multiple_of(2);
        let text = if focused {
            if blink {
                format!("{}{}|", self.edit_buffer, self.ime_comp)
            } else {
                format!("{}{}", self.edit_buffer, self.ime_comp)
            }
        } else {
            self.read_field_text(field)
        };

        let unit_w = if unit.is_empty() { 0.0 } else { 20.0 };
        r.draw_text(
            &text,
            rect.x + 8.0,
            rect.y,
            (rect.w - 16.0 - unit_w).max(10.0),
            rect.h,
            family,
            12.0 * fscale,
            600,
            Rgba::new(1.0, 1.0, 1.0, 0.98),
            TextAlign::Right,
            crisp,
        );
        if !unit.is_empty() {
            r.draw_text(
                unit,
                rect.x + rect.w - unit_w - 6.0,
                rect.y,
                unit_w,
                rect.h,
                family,
                10.5 * fscale,
                600,
                Rgba::new(1.0, 1.0, 1.0, 0.56),
                TextAlign::Right,
                crisp,
            );
        }

        if rect.y + rect.h > view_y && rect.y < view_y + view_h {
            self.widgets.push(HitItem {
                rect,
                action: WidgetAction::FocusField(field),
            });
        }
    }
}

fn draw_slider(r: &NativeRenderer, rect: RectF, ratio: f32, accent: Rgba) {
    let mode = r.light_adapt_mode();
    let ratio = ratio.clamp(0.0, 1.0);
    let mid_y = rect.y + rect.h * 0.5;
    if mode == 1 {
        // STYLE A (visionOS Pearl): iOS 18 Thick Tactile Capsule Slider
        let prev = r.set_light_adapt(0);
        let cap_h = 14.0f32.min(rect.h);
        let rad = cap_h * 0.5;
        let cy = mid_y - cap_h * 0.5;
        r.fill_rounded_rect(rect.x, cy, rect.w, cap_h, rad, Rgba::u8(226, 232, 240, 0.95));
        let fill_w = (rect.w * ratio).max(0.0);
        if fill_w > 2.0 {
            r.fill_rounded_rect(
                rect.x,
                cy,
                fill_w.max(cap_h.min(rect.w)),
                cap_h,
                rad,
                accent,
            );
        }
        r.set_light_adapt(prev);
    } else if mode == 2 {
        // STYLE B (Teenage Engineering): 12-Block Segmented Mechanical LED Bar
        let prev = r.set_light_adapt(0);
        let segs = 12usize;
        let gap = 2.0f32;
        let seg_h = 8.0f32;
        let seg_w = ((rect.w - gap * (segs as f32 - 1.0)) / segs as f32).max(2.0);
        let lit = (ratio * segs as f32).round() as usize;
        for i in 0..segs {
            let sx = rect.x + i as f32 * (seg_w + gap);
            let col = if i < lit {
                if i + 2 >= lit && lit > 0 {
                    accent // Signal Vermilion peak block (#FF4D00)
                } else {
                    Rgba::u8(21, 22, 25, 0.96)
                }
            } else {
                Rgba::u8(216, 212, 200, 0.95)
            };
            r.fill_rounded_rect(sx, mid_y - seg_h * 0.5, seg_w, seg_h, 1.2, col);
        }
        r.set_light_adapt(prev);
    } else {
        // STYLE C / Classic: Sleek Glowing Velvet / Liquid Glass Rail
        let rail_h = 5.6;
        r.fill_rounded_rect(
            rect.x,
            mid_y - rail_h * 0.5,
            rect.w,
            rail_h,
            2.8,
            Rgba::u8(10, 12, 22, 0.72),
        );
        r.draw_rounded_rect(
            rect.x,
            mid_y - rail_h * 0.5,
            rect.w,
            rail_h,
            2.8,
            1.0,
            Rgba::new(1.0, 1.0, 1.0, 0.13),
        );
        let fill_w = (rect.w * ratio).max(0.0);
        if fill_w > 1.0 {
            r.fill_rounded_rect(rect.x, mid_y - rail_h * 0.5, fill_w, rail_h, 2.8, accent);
        }
        let thumb_x = rect.x + fill_w;
        r.fill_circle(thumb_x, mid_y, 7.2, accent.with_alpha(0.32));
        r.fill_circle(thumb_x, mid_y, 5.2, Rgba::new(1.0, 1.0, 1.0, 0.98));
    }
}

fn draw_eq_bars(
    r: &NativeRenderer,
    x: f32,
    mid_y: f32,
    playing: bool,
    phase: f32,
    accent: Rgba,
) {
    draw_eq_bars_scaled(r, x, mid_y, 1.0, playing, phase, accent);
}

fn draw_eq_bars_scaled(
    r: &NativeRenderer,
    x: f32,
    mid_y: f32,
    scale: f32,
    playing: bool,
    phase: f32,
    accent: Rgba,
) {
    let freqs = [1.0f32, 1.35, 0.85, 1.18];
    let offsets = [0.0f32, 1.2, 2.4, 0.6];
    let max_h = 13.0 * scale;
    let bar_w = 2.4 * scale;
    let step = 4.5 * scale;
    for i in 0..4 {
        let level = if playing {
            0.28 + 0.72 * ((phase * freqs[i] + offsets[i]).sin() * 0.5 + 0.5)
        } else {
            0.28
        };
        let bh = max_h * level;
        r.fill_rounded_rect(
            x + i as f32 * step,
            mid_y + max_h * 0.5 - bh,
            bar_w,
            bh,
            bar_w * 0.5,
            accent.with_alpha(if playing { 0.95 } else { 0.65 }),
        );
    }
}

fn local_today_ymd() -> (i32, u32, u32) {
    unsafe {
        use windows::Win32::Foundation::SYSTEMTIME;
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let st: SYSTEMTIME = GetLocalTime();
        (st.wYear as i32, st.wMonth as u32, st.wDay as u32)
    }
}

fn format_clock_now(is24h: bool) -> String {
    unsafe {
        use windows::Win32::Foundation::SYSTEMTIME;
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let st: SYSTEMTIME = GetLocalTime();
        let h = st.wHour;
        let m = st.wMinute;
        if is24h {
            format!("{h:02}:{m:02}")
        } else {
            let suffix = if h >= 12 { "PM" } else { "AM" };
            let h12 = if h.is_multiple_of(12) { 12 } else { h % 12 };
            format!("{h12}:{m:02} {suffix}")
        }
    }
}

fn format_duration(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".to_string();
    }
    let total = secs.floor() as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{m}:{s:02}")
}

/// Smooth Apple Music-style ping-pong horizontal scroll offset (pause -> glide left -> pause -> glide back).
fn ping_pong_offset(elapsed: f32, overflow: f32, speed: f32) -> f32 {
    if overflow <= 0.5 || speed <= 1.0 {
        return 0.0;
    }
    let pause_start = 1.3;
    let pause_end = 1.1;
    let travel = (overflow / speed).max(0.4);
    let period = pause_start + travel + pause_end + travel;
    let t = elapsed.rem_euclid(period);
    if t < pause_start {
        0.0
    } else if t < pause_start + travel {
        let p = ((t - pause_start) / travel).clamp(0.0, 1.0);
        // Smoothstep S-curve for gentle acceleration/deceleration at ends
        let s = p * p * (3.0 - 2.0 * p);
        overflow * s
    } else if t < pause_start + travel + pause_end {
        overflow
    } else {
        let p = ((t - pause_start - travel - pause_end) / travel).clamp(0.0, 1.0);
        let s = p * p * (3.0 - 2.0 * p);
        overflow * (1.0 - s)
    }
}

/// Zero-allocation Spotify-style balanced 2-line split at natural word/comma/parenthesis boundaries
/// (visual wrapping ONLY — keeps the exact same LRC timestamp so sync never drifts!).
fn split_balanced_two_lines(text: &str) -> Option<(&str, &str)> {
    let trimmed = text.trim();
    let total_chars = trimmed.chars().count();
    if total_chars < 14 {
        return None;
    }
    let mid = total_chars as f32 * 0.5;
    let mut best_byte: Option<usize> = None;
    let mut best_score = f32::INFINITY;

    let mut char_idx = 0usize;
    let mut prev_char = '\0';
    let mut iter = trimmed.char_indices().peekable();
    while let Some((byte_idx, ch)) = iter.next() {
        if ch == ' ' && char_idx >= 3 && total_chars.saturating_sub(char_idx) >= 3 {
            let next_char = iter.peek().map(|&(_, c)| c).unwrap_or('\0');
            let dist = (char_idx as f32 - mid).abs();
            // Prefer splitting naturally after ','/';'/'!'/'?' or right before '(' (e.g. ad-lib parentheticals!)
            let bonus = if prev_char == ','
                || prev_char == ';'
                || prev_char == '!'
                || prev_char == '?'
                || next_char == '('
            {
                4.5
            } else {
                0.0
            };
            let score = dist - bonus;
            if score < best_score {
                best_score = score;
                best_byte = Some(byte_idx);
            }
        }
        prev_char = ch;
        char_idx += 1;
    }

    let split_at = best_byte?;
    let a = trimmed[..split_at].trim();
    let b = trimmed[split_at..].trim();
    if a.is_empty() || b.is_empty() {
        None
    } else {
        Some((a, b))
    }
}

/// Zero-allocation Spotify-style balanced 3-line split at natural word/comma/parenthesis boundaries
/// for extra-long sentences (e.g. > 2 lines at column width) so pill width stays sleek without wide side gaps!
fn split_balanced_three_lines(text: &str) -> Option<(&str, &str, &str)> {
    let trimmed = text.trim();
    let total_chars = trimmed.chars().count();
    if total_chars < 24 {
        return None;
    }
    let target1 = total_chars as f32 / 3.0;
    let mut best_byte1: Option<usize> = None;
    let mut best_score1 = f32::INFINITY;

    let mut char_idx = 0usize;
    let mut prev_char = '\0';
    let mut iter = trimmed.char_indices().peekable();
    while let Some((byte_idx, ch)) = iter.next() {
        if ch == ' ' && char_idx >= 4 && total_chars.saturating_sub(char_idx) >= 12 {
            let next_char = iter.peek().map(|&(_, c)| c).unwrap_or('\0');
            let dist = (char_idx as f32 - target1).abs();
            let bonus = if prev_char == ','
                || prev_char == ';'
                || prev_char == '!'
                || prev_char == '?'
                || next_char == '('
            {
                4.5
            } else {
                0.0
            };
            let score = dist - bonus;
            if score < best_score1 {
                best_score1 = score;
                best_byte1 = Some(byte_idx);
            }
        }
        prev_char = ch;
        char_idx += 1;
    }

    let s1 = best_byte1?;
    let first = trimmed[..s1].trim();
    let rest = trimmed[s1..].trim();
    let (second, third) = split_balanced_two_lines(rest)?;
    if first.is_empty() || second.is_empty() || third.is_empty() {
        None
    } else {
        Some((first, second, third))
    }
}

/// Wraps a lyric sentence into 1, 2, or 3 balanced sub-lines against `wrap_w` (ZERO heap allocs!).
fn wrap_lyric_lines<'a>(
    r: &mut NativeRenderer,
    text: &'a str,
    wrap_w: f32,
    family: &str,
    size: f32,
    weight: u16,
) -> ([&'a str; 3], usize) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return (["", "", ""], 0);
    }
    let full_w = r.measure_text_width(trimmed, family, size, weight);
    if full_w <= wrap_w + 1.0 {
        return ([trimmed, "", ""], 1);
    }
    if let Some((a, b)) = split_balanced_two_lines(trimmed) {
        let wa = r.measure_text_width(a, family, size, weight);
        let wb = r.measure_text_width(b, family, size, weight);
        if wa.max(wb) <= wrap_w + 8.0 {
            return ([a, b, ""], 2);
        }
        if let Some((x, y, z)) = split_balanced_three_lines(trimmed) {
            return ([x, y, z], 3);
        }
        return ([a, b, ""], 2);
    }
    ([trimmed, "", ""], 1)
}

/// Greedy word-wrapping (1..=3 sub-lines) that fills each line naturally up to `wrap_w`
/// — matches Spotify's left/right lyric layout with ZERO wasted empty space on the trailing edge!
fn wrap_lyric_greedy<'a>(
    r: &mut NativeRenderer,
    text: &'a str,
    wrap_w: f32,
    family: &str,
    size: f32,
    weight: u16,
) -> ([&'a str; 3], usize) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return (["", "", ""], 0);
    }
    if r.measure_text_width(trimmed, family, size, weight) <= wrap_w + 1.0 {
        return ([trimmed, "", ""], 1);
    }

    let mut out = ["", "", ""];
    let mut rem = trimmed;
    let mut count = 0usize;

    while !rem.is_empty() && count < 3 {
        if count == 2 || r.measure_text_width(rem, family, size, weight) <= wrap_w + 1.0 {
            out[count] = rem;
            count += 1;
            break;
        }
        // Greedily pick the longest prefix ending at a space that fits within `wrap_w`
        let mut best_end: Option<usize> = None;
        for (byte_idx, ch) in rem.char_indices() {
            if ch == ' ' && byte_idx > 0 {
                let candidate = rem[..byte_idx].trim_end();
                if !candidate.is_empty() {
                    if r.measure_text_width(candidate, family, size, weight) <= wrap_w + 1.0 {
                        best_end = Some(byte_idx);
                    } else {
                        break;
                    }
                }
            }
        }
        let split_at = best_end.or_else(|| rem.find(' '));
        if let Some(idx) = split_at {
            let line = rem[..idx].trim();
            let tail = rem[idx..].trim();
            if line.is_empty() || tail.is_empty() {
                out[count] = rem;
                count += 1;
                break;
            }
            out[count] = line;
            count += 1;
            rem = tail;
        } else {
            out[count] = rem;
            count += 1;
            break;
        }
    }
    (out, count)
}

/// Alignment-aware lyric wrapper:
/// - `Center`: symmetrical balanced 1 / 2 / 3-line splits
/// - `Left` / `Right`: Spotify-style greedy word-wrap filling each line cleanly without empty side gaps!
fn wrap_lyric_for_align<'a>(
    r: &mut NativeRenderer,
    text: &'a str,
    wrap_w: f32,
    family: &str,
    size: f32,
    weight: u16,
    align: TextAlign,
) -> ([&'a str; 3], usize) {
    match align {
        TextAlign::Center => wrap_lyric_lines(r, text, wrap_w, family, size, weight),
        TextAlign::Left | TextAlign::Right => {
            wrap_lyric_greedy(r, text, wrap_w, family, size, weight)
        }
    }
}

/// Chromium Blink `ScoreLineBreaker` + `ParagraphLineBreaker` DP optimal lyric line wrapper:
/// - Minimizes squared raggedness `(target_w - line_w)^2` across 1..=3 lines so every line is
///   compact & visually balanced (zero lopsided half-empty trailing space!)
/// - Applies Chromium's `kOrphansPenalty` (`12_000`) to prevent stranding a lonely 1-word orphan
/// - Prefers natural musical breaks after `,` / `;` / `!` / `?` or before `(`
/// - Runs ONCE per sentence change and caches pre-measured widths -> ZERO per-frame DirectWrite allocs!
fn score_wrap_lyric_dp(
    r: &mut NativeRenderer,
    text: &str,
    max_col_w: f32,
    max_fit_w: f32,
    family: &str,
    size: f32,
    weight: u16,
) -> WrappedBlock {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return WrappedBlock::default();
    }
    let full_w = r.measure_text_width(trimmed, family, size, weight).ceil();
    if full_w <= max_col_w + 1.0 {
        let fit_sz = if full_w > max_fit_w - 2.0 {
            (size * ((max_fit_w - 2.0) / full_w)).clamp(9.0, size)
        } else {
            size
        };
        let eff_w = if (fit_sz - size).abs() > 0.05 {
            r.measure_text_width(trimmed, family, fit_sz, weight).ceil()
        } else {
            full_w
        };
        return WrappedBlock {
            lines: vec![trimmed.to_string()],
            widths: vec![eff_w],
            fit_sz,
        };
    }

    let words: Vec<&str> = trimmed.split_whitespace().collect();
    let m = words.len();
    if m <= 1 {
        let fit_sz = if full_w > max_fit_w - 2.0 {
            (size * ((max_fit_w - 2.0) / full_w)).clamp(9.0, size)
        } else {
            size
        };
        let eff_w = r.measure_text_width(trimmed, family, fit_sz, weight).ceil();
        return WrappedBlock {
            lines: vec![trimmed.to_string()],
            widths: vec![eff_w],
            fit_sz,
        };
    }

    // Measure individual word widths once + space advance
    let sp = (r.measure_text_width("a a", family, size, weight)
        - r.measure_text_width("aa", family, size, weight))
    .max(size * 0.24);
    let mut ww: Vec<f32> = Vec::with_capacity(m);
    for &w in &words {
        ww.push(r.measure_text_width(w, family, size, weight));
    }

    // Prefix sum of word widths for O(1) span width queries
    let mut pref: Vec<f32> = Vec::with_capacity(m + 1);
    pref.push(0.0);
    for &w in &ww {
        pref.push(pref.last().copied().unwrap_or(0.0) + w);
    }
    let span_w = |i: usize, j: usize| -> f32 {
        if j <= i {
            0.0
        } else {
            (pref[j] - pref[i]) + sp * ((j - i - 1) as f32)
        }
    };

    let total_w = span_w(0, m);

    // Chromium ScoreLineBreaker + ParagraphLineBreaker DP solver for `n_lines`:
    // Try `n_lines = 2` FIRST, then `3`, then `4` — picking the SMALLEST `n_lines` whose actual
    // DirectWrite-measured sub-lines fit `<= max_col_w + 3.0`! That guarantees medium 45-85 char
    // sentences ALWAYS render on 2 balanced lines instead of splitting into 3 short lines!
    let run_dp = |n_lines: usize| -> Vec<(usize, usize)> {
        let target_w = (total_w / n_lines as f32).clamp(max_col_w * 0.45, max_col_w);
        let mut dp = vec![vec![f32::INFINITY; m + 1]; n_lines + 1];
        let mut prev = vec![vec![0usize; m + 1]; n_lines + 1];
        dp[0][0] = 0.0;

        for k in 1..=n_lines {
            for j in k..=m {
                if k == n_lines && j != m {
                    continue;
                }
                for i in (k - 1)..j {
                    let base = dp[k - 1][i];
                    if !base.is_finite() {
                        continue;
                    }
                    let lw = span_w(i, j);
                    let mut penalty = 0.0f32;
                    if lw > max_col_w + 3.0 && (j - i) > 1 {
                        let over = lw - max_col_w;
                        penalty += 50_000.0 + over * over * 50.0;
                    }
                    // Squared raggedness: equalizes line widths tightly!
                    let diff = target_w - lw;
                    penalty += diff * diff;
                    // Chromium kOrphansPenalty: avoid stranding a single short word on the final line
                    if k == n_lines && j == m && (j - i) == 1 && m >= 4 && lw < target_w * 0.48 {
                        penalty += 12_000.0;
                    }
                    // Natural phrasing bonus for breaks right after punctuation or before parentheticals
                    if j < m {
                        let last_ch = words[j - 1].chars().last().unwrap_or('\0');
                        let next_ch = words[j].chars().next().unwrap_or('\0');
                        if matches!(last_ch, ',' | ';' | '!' | '?') || next_ch == '(' {
                            penalty -= 400.0;
                        }
                    }
                    let total = base + penalty;
                    if total < dp[k][j] {
                        dp[k][j] = total;
                        prev[k][j] = i;
                    }
                }
            }
        }

        let mut bounds: Vec<(usize, usize)> = Vec::with_capacity(n_lines);
        let mut cur = m;
        for k in (1..=n_lines).rev() {
            let start = prev[k][cur];
            bounds.push((start, cur));
            cur = start;
        }
        bounds.reverse();
        bounds
    };

    let max_k = 4.min(m).max(2);
    let mut lines: Vec<String> = Vec::new();
    let mut widths: Vec<f32> = Vec::new();
    let mut widest = 0.0f32;

    for k_try in 2..=max_k {
        let bounds = run_dp(k_try);
        let mut cand_lines: Vec<String> = Vec::with_capacity(bounds.len());
        let mut cand_widths: Vec<f32> = Vec::with_capacity(bounds.len());
        let mut cand_widest = 0.0f32;
        for (s_i, e_i) in bounds {
            if s_i < e_i {
                let line = words[s_i..e_i].join(" ");
                let lw = r.measure_text_width(&line, family, size, weight).ceil();
                if lw > cand_widest {
                    cand_widest = lw;
                }
                cand_lines.push(line);
                cand_widths.push(lw);
            }
        }
        lines = cand_lines;
        widths = cand_widths;
        widest = cand_widest;
        if widest <= max_col_w + 3.0 {
            break;
        }
    }

    let fit_sz = if widest > max_fit_w - 2.0 && widest > 1.0 {
        (size * ((max_fit_w - 2.0) / widest)).clamp(9.0, size)
    } else {
        size
    };
    if (fit_sz - size).abs() > 0.05 {
        for (line, w_slot) in lines.iter().zip(widths.iter_mut()) {
            *w_slot = r.measure_text_width(line, family, fit_sz, weight).ceil();
        }
    }

    WrappedBlock {
        lines,
        widths,
        fit_sz,
    }
}

/// Draws a pre-wrapped `WrappedBlock` with ZERO DirectWrite measuring or allocations per frame!
#[allow(clippy::too_many_arguments)]
fn draw_wrapped_block(
    r: &mut NativeRenderer,
    block: &WrappedBlock,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    family: &str,
    weight: u16,
    color: Rgba,
    align: TextAlign,
    crisp: bool,
) {
    let count = block.lines.len();
    if count == 0 || w <= 2.0 || color.a <= 0.01 {
        return;
    }
    let sz = block.fit_sz;
    let draw_line = |r: &mut NativeRenderer, line: &str, lw: f32, dy: f32, dh: f32| {
        let box_w = w.max(lw + 16.0);
        let draw_x = match align {
            TextAlign::Left => x,
            TextAlign::Right => x + w - box_w,
            TextAlign::Center => x - (box_w - w) * 0.5,
        };
        r.draw_text(
            line,
            draw_x,
            dy,
            box_w,
            dh,
            family,
            sz,
            weight,
            color,
            align,
            crisp,
        );
    };
    if count == 1 {
        draw_line(r, &block.lines[0], block.widths[0], y, h);
    } else {
        let line_h = (sz * 1.15).max(12.0);
        let top = y + (h - line_h * count as f32) * 0.5;
        for (i, (line, &lw)) in block.lines.iter().zip(block.widths.iter()).enumerate() {
            draw_line(r, line, lw, top + line_h * i as f32, line_h);
        }
    }
}

/// Draws a lyric line aligned Left / Center / Right that automatically wraps into 1, 2, or 3
/// sub-lines whenever it exceeds `wrap_w`, and gently auto-fits if any sub-line exceeds
/// `fit_w` — guaranteeing ZERO "..." truncation and sleek compact pill width!
#[allow(clippy::too_many_arguments)]
fn draw_lyric_wrapped(
    r: &mut NativeRenderer,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    wrap_w: f32,
    fit_w: f32,
    h: f32,
    family: &str,
    size: f32,
    weight: u16,
    color: Rgba,
    align: TextAlign,
    crisp: bool,
) {
    if text.is_empty() || w <= 2.0 || color.a <= 0.01 {
        return;
    }
    let draw_untrimmed = |r: &mut NativeRenderer, line: &str, dy: f32, dh: f32, sz: f32| {
        let lw = r.measure_text_width(line, family, sz, weight).ceil();
        let box_w = w.max(lw + 16.0);
        let draw_x = match align {
            TextAlign::Left => x,
            TextAlign::Right => x + w - box_w,
            TextAlign::Center => x - (box_w - w) * 0.5,
        };
        r.draw_text(
            line,
            draw_x,
            dy,
            box_w,
            dh,
            family,
            sz,
            weight,
            color,
            align,
            crisp,
        );
    };

    let max_fit = fit_w.max(w).max(20.0);
    let (parts, count) = wrap_lyric_for_align(
        r,
        text,
        wrap_w.min(max_fit - 2.0),
        family,
        size,
        weight,
        align,
    );
    if count == 0 {
        return;
    }
    let mut widest = 0.0f32;
    for part in parts.iter().take(count) {
        let pw = r.measure_text_width(part, family, size, weight);
        if pw > widest {
            widest = pw;
        }
    }
    let fit_sz = if widest > max_fit - 2.0 {
        (size * ((max_fit - 2.0) / widest)).clamp(9.0, size)
    } else {
        size
    };
    if count == 1 {
        draw_untrimmed(r, parts[0], y, h, fit_sz);
    } else {
        let line_h = (fit_sz * 1.15).max(12.0);
        let top = y + (h - line_h * count as f32) * 0.5;
        for (i, part) in parts.iter().take(count).enumerate() {
            draw_untrimmed(r, part, top + line_h * i as f32, line_h, fit_sz);
        }
    }
}

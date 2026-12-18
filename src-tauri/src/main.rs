// Quanamic — Native Windows Liquid Glass Dynamic Island & System Cleaner
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cleaner;
mod core;
mod graphics;
mod services;
mod ui;

use cleaner::CleanerController;
use core::config::{self, AppConfig};
use core::i18n;
use core::perf::{self, HighResTimer, PerfState};
use core::tray::{self, TrayIcon, CMD_OPEN_CLEANER, CMD_OPEN_STUDIO, CMD_QUIT, CMD_TOGGLE_VISIBLE};
use graphics::renderer::NativeRenderer;
use services::airclip::{AirClipController, AirClipEvent};
use services::audio::{self, AudioDevice, VolumeState};
use services::borderless::{BorderlessController, BorderlessEvent};
use services::fonts::{self, FontController};
use services::lyrics::{self, LyricsController};
use services::media::{self, MediaCommand, MediaController};
use services::notifications::{self, NotifWake, NotificationController};
use services::sounds::{self, SystemSound};
use services::system::{self, SystemController};
use services::tools;
use services::weather::{self, WeatherController};
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use ui::{StudioTab, UiEffect, UiState, CANVAS_H, CANVAS_W};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId, INFINITE};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::{
    RegisterRawInputDevices, RAWINPUTDEVICE, RIDEV_INPUTSINK,
};
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmNotifyIME, ImmReleaseContext, CPS_CANCEL,
    GCS_COMPSTR, GCS_RESULTSTR, HIMC, IME_COMPOSITION_STRING, NI_COMPOSITIONSTR,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SetActiveWindow, SetCapture, SetFocus,
    VK_CAPITAL, VK_ESCAPE, VK_LBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsWindow, KillTimer, LoadCursorW, LoadIconW,
    MsgWaitForMultipleObjectsEx, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SetForegroundWindow, SetTimer, SetWindowDisplayAffinity, SetWindowLongW, SetWindowPos,
    ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE,
    HWND_TOPMOST, IDC_ARROW, MSG, MWMO_INPUTAVAILABLE, PBT_APMPOWERSTATUSCHANGE, PM_REMOVE,
    QS_ALLINPUT, SM_CXSCREEN, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED,
    WM_CHAR, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_INPUT, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_POWERBROADCAST,
    WM_RBUTTONUP, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSEXW,
    WS_EX_ACCEPTFILES, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const WM_APP_MEDIA: u32 = WM_APP + 1;
const WM_APP_VOLUME: u32 = WM_APP + 2;
const WM_APP_STATS: u32 = WM_APP + 3;
const WM_APP_TRAY: u32 = WM_APP + 5;
const WM_APP_AUDIO_DEVICES: u32 = WM_APP + 6;
const WM_APP_NOTIFICATION: u32 = WM_APP + 7;
const WM_APP_LYRICS: u32 = WM_APP + 8;
const WM_APP_CLEANER: u32 = WM_APP + 9;
const WM_APP_WEATHER: u32 = WM_APP + 10;
const WM_APP_FONT: u32 = WM_APP + 11;
const WM_APP_AIRCLIP: u32 = WM_APP + 12;
const WM_APP_OCR: u32 = WM_APP + 13;
const WM_APP_QR_SCAN: u32 = WM_APP + 14;
const WM_APP_NET_PING: u32 = WM_APP + 15;
const WM_APP_BORDERLESS: u32 = WM_APP + 16;
const WM_DROPFILES_MSG: u32 = 0x0233;
const WM_CLIPBOARDUPDATE_MSG: u32 = 0x031D;
const WM_MOUSEACTIVATE_MSG: u32 = 0x0021;
const WM_IME_STARTCOMPOSITION_MSG: u32 = 0x010D;
const WM_IME_ENDCOMPOSITION_MSG: u32 = 0x010E;
const WM_IME_COMPOSITION_MSG: u32 = 0x010F;
const WM_IME_SETCONTEXT_MSG: u32 = 0x0281;
const MA_ACTIVATE: isize = 1;
const MA_NOACTIVATE: isize = 3;

const TIMER_CLOCK_ID: usize = 1;
const TIMER_STUDIO_HW_ID: usize = 2;
const TIMER_TOPMOST_ID: usize = 3;
const TIMER_STARTUP_TRIM_ID: usize = 4;
const TIMER_FULLSCREEN_ID: usize = 5;
const TIMER_FALLBACK_HIT_ID: usize = 6;
const TIMER_RAM_TRIM_ID: usize = 7;
const TIMER_WEATHER_ID: usize = 8;
const TIMER_COLOR_PICKER_ID: usize = 9;

#[derive(Default)]
struct DragState {
    armed: bool,
    active: bool,
    start_cursor: POINT,
    start_win_x: i32,
    start_win_y: i32,
}

struct AppContext {
    hwnd: HWND,
    dpi: f32,
    win_rect: RECT,
    ui: UiState,
    perf: PerfState,
    media_ctrl: MediaController,
    lyrics_ctrl: LyricsController,
    notif_ctrl: NotificationController,
    sys_ctrl: SystemController,
    cleaner_ctrl: CleanerController,
    weather_ctrl: WeatherController,
    font_ctrl: FontController,
    airclip_ctrl: AirClipController,
    borderless_ctrl: BorderlessController,
    brightness_ctrl: services::power_suite::BrightnessController,
    ocr_result: Arc<Mutex<Option<Result<String, String>>>>,
    qr_scan_result: Arc<Mutex<Option<Result<String, String>>>>,
    dns_ping_result: Arc<Mutex<Option<(bool, Option<u32>)>>>,
    volume_latest: Arc<Mutex<VolumeState>>,
    audio_devices_latest: Arc<Mutex<Vec<AudioDevice>>>,
    drag: DragState,
    last_capsule_click: Option<(Instant, POINT, bool)>,
    click_through: bool,
    cursor_in_halo: bool,
    last_cursor_pt: Option<(i32, i32)>,
    last_hit_check: Instant,
    last_raw_input_at: Instant,
    hover_guard_ms: u32,
    studio_timer_on: bool,
    topmost_timer_on: bool,
    fullscreen_timer_on: bool,
    clock_timer_on: bool,
    pending_gpu_trim: bool,
    pending_font_reload: bool,
    pending_font_delete: Option<String>,
    pending_drag_out: Option<Vec<String>>,
    last_default_audio_name: Option<String>,
    low_battery_warned: bool,
    last_caps_lock: bool,
    picker_wait_release: bool,
    picker_hold_start: Option<Instant>,
    prev_fg_hwnd: Option<HWND>,
    suppress_next_char: bool,
    _tray: TrayIcon,
    visible: bool,
    hidden_by_fullscreen: bool,
}

thread_local! {
    static APP_CTX: RefCell<Option<AppContext>> = const { RefCell::new(None) };
}

/// Re-entrancy-safe `APP_CTX` accessor: uses `try_borrow_mut()` so nested Win32 callbacks
/// (e.g. `EVENT_SYSTEM_FOREGROUND`, `WM_INPUT`, `WM_TIMER` firing inside modal loops) can
/// NEVER panic/abort with `RefCell::BorrowMutError`.
fn with_ctx<R>(f: impl FnOnce(&mut AppContext) -> R) -> Option<R> {
    APP_CTX.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut() {
            guard.as_mut().map(f)
        } else {
            None
        }
    })
}

fn get_monitor_info_from_handle(hmon: HMONITOR, fallback_dpi: f32) -> (RECT, RECT, f32) {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut dpi = if fallback_dpi >= 72.0 {
            fallback_dpi
        } else {
            96.0
        };
        let mut dpi_x: u32 = 0;
        let mut dpi_y: u32 = 0;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x >= 72
        {
            dpi = dpi_x as f32;
        }
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let w = info.rcMonitor.right - info.rcMonitor.left;
            let h = info.rcMonitor.bottom - info.rcMonitor.top;
            if w > 0 && h > 0 {
                return (info.rcMonitor, info.rcWork, dpi);
            }
        }
        let w = GetSystemMetrics(SM_CXSCREEN).max(1280);
        let mon = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: 1080,
        };
        let work = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: 1032,
        };
        (mon, work, dpi)
    }
}

fn get_primary_monitor_info(fallback_dpi: f32) -> (RECT, RECT, f32) {
    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    get_monitor_info_from_handle(hmon, fallback_dpi)
}

fn get_monitor_info_for_point(pt: POINT, fallback_dpi: f32) -> (RECT, RECT, f32) {
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    get_monitor_info_from_handle(hmon, fallback_dpi)
}

fn refresh_monitor_hz(ctx: &mut AppContext) {
    let hz = perf::detect_monitor_refresh_hz_for_window(ctx.hwnd);
    if hz != ctx.perf.detected_refresh_hz {
        ctx.perf.detected_refresh_hz = hz;
        ctx.perf.update_from_config(&ctx.ui.config);
        ctx.ui.hardware = ctx.perf.profile(&ctx.ui.config);
    }
}

/// Computes exact milliseconds until the next local minute boundary (:00) so the clock timer
/// wakes ONCE per minute instead of polling every 15s!
fn ms_until_next_minute() -> u32 {
    unsafe {
        let st = GetLocalTime();
        let rem_sec = 59u32.saturating_sub(st.wSecond as u32);
        let rem_ms = 1000u32.saturating_sub(st.wMilliseconds as u32);
        (rem_sec * 1000 + rem_ms + 60).clamp(500, 61_000)
    }
}

fn sync_timers(ctx: &mut AppContext) {
    unsafe {
        // 1. Minute-aligned clock timer (only active when show_clock is enabled!)
        if ctx.ui.config.show_clock {
            if !ctx.clock_timer_on {
                let _ = SetTimer(ctx.hwnd, TIMER_CLOCK_ID, ms_until_next_minute(), None);
                ctx.clock_timer_on = true;
            }
        } else if ctx.clock_timer_on {
            let _ = KillTimer(ctx.hwnd, TIMER_CLOCK_ID);
            ctx.clock_timer_on = false;
        }

        // 2. Studio HW stats timer (ONLY armed while Settings Studio is open!)
        let want_studio = ctx.ui.show_studio();
        if want_studio && !ctx.studio_timer_on {
            let _ = SetTimer(ctx.hwnd, TIMER_STUDIO_HW_ID, 2_000, None);
            ctx.studio_timer_on = true;
        } else if !want_studio && ctx.studio_timer_on {
            let _ = KillTimer(ctx.hwnd, TIMER_STUDIO_HW_ID);
            ctx.studio_timer_on = false;
            // Immediately release transient Cleaner/App-Picker buffers & schedule 2s GPU/RAM trim!
            ctx.cleaner_ctrl.release_transient_buffers();
            ctx.ui.cleaner.snapshot.processes.clear();
            ctx.ui.cleaner.snapshot.processes.shrink_to_fit();
            ctx.ui.cleaner.snapshot.startups.clear();
            ctx.ui.cleaner.snapshot.startups.shrink_to_fit();
            ctx.ui.cleaner.snapshot.installed_apps.clear();
            ctx.ui.cleaner.snapshot.installed_apps.shrink_to_fit();
            let _ = SetTimer(ctx.hwnd, TIMER_STARTUP_TRIM_ID, 1_500, None);
        }

        // 2b. Pause system.rs RAM polling (INFINITE kernel sleep) whenever Island is hidden
        let ram_visible = ctx.ui.config.show_sys_stats
            && ctx.visible
            && !ctx.hidden_by_fullscreen;
        let prev_ram = ctx
            .sys_ctrl
            .active_flag
            .swap(ram_visible, Ordering::Relaxed);
        if ram_visible && !prev_ram {
            ctx.sys_ctrl.trigger_refresh();
        }

        // 3. Taskbar topmost fallback timer (ONLY when expand_up / bottom-docked; EVENT_SYSTEM_FOREGROUND handles immediate clicks!)
        let want_topmost = ctx.ui.expand_up && ctx.visible && !ctx.hidden_by_fullscreen;
        if want_topmost && !ctx.topmost_timer_on {
            let _ = SetTimer(ctx.hwnd, TIMER_TOPMOST_ID, 4_000, None);
            ctx.topmost_timer_on = true;
        } else if !want_topmost && ctx.topmost_timer_on {
            let _ = KillTimer(ctx.hwnd, TIMER_TOPMOST_ID);
            ctx.topmost_timer_on = false;
        }

        // 4. Fullscreen safety fallback timer (EVENT_SYSTEM_FOREGROUND handles app switch in <1ms;
        // sparse 2.5s check catches in-window fullscreen toggles like YouTube 'F' key)
        let want_fs = ctx.ui.config.fullscreen_auto_hide && ctx.visible;
        if want_fs && !ctx.fullscreen_timer_on {
            let _ = SetTimer(ctx.hwnd, TIMER_FULLSCREEN_ID, 4_000, None);
            ctx.fullscreen_timer_on = true;
        } else if !want_fs && ctx.fullscreen_timer_on {
            let _ = KillTimer(ctx.hwnd, TIMER_FULLSCREEN_ID);
            ctx.fullscreen_timer_on = false;
        }

        // 5. Hybrid in-game / elevated-app hover watchdog (handles games & Admin windows that block
        // WM_INPUT via UIPI or exclusive Raw Input — 350ms when idle -> 0.00% CPU, 16ms when active!)
        let want_guard_ms = if ctx.visible && !ctx.hidden_by_fullscreen {
            if ctx.hover_guard_ms == 16 { 16 } else { 350 }
        } else {
            0
        };
        if want_guard_ms == 0 {
            if ctx.hover_guard_ms != 0 {
                let _ = KillTimer(ctx.hwnd, TIMER_FALLBACK_HIT_ID);
                ctx.hover_guard_ms = 0;
            }
        } else if ctx.hover_guard_ms != want_guard_ms {
            let _ = SetTimer(ctx.hwnd, TIMER_FALLBACK_HIT_ID, want_guard_ms, None);
            ctx.hover_guard_ms = want_guard_ms;
        }
    }
}

/// Positions the native canvas window for preset or custom free-drag coordinates on any monitor.
/// Returns `(phys_w, phys_h, expand_up, anchor_align, win_rect, monitor_dpi)`.
fn position_window(hwnd: HWND, cfg: &AppConfig, fallback_dpi: f32) -> (u32, u32, bool, u8, RECT, f32) {
    let (mon, work, mon_dpi) = if cfg.dock_position == "custom" {
        if let (Some(sx), Some(sy)) = (cfg.custom_screen_x, cfg.custom_screen_y) {
            get_monitor_info_for_point(POINT { x: sx, y: sy }, fallback_dpi)
        } else {
            get_primary_monitor_info(fallback_dpi)
        }
    } else if let (Some(mx), Some(my)) = (cfg.monitor_anchor_x, cfg.monitor_anchor_y) {
        get_monitor_info_for_point(POINT { x: mx, y: my }, fallback_dpi)
    } else {
        get_primary_monitor_info(fallback_dpi)
    };

    let scale = (mon_dpi / 96.0).max(1.0);
    let phys_w = (CANVAS_W * scale).round() as i32;
    let phys_h = (CANVAS_H * scale).round() as i32;
    let mon_w = mon.right - mon.left;
    let mon_h = mon.bottom - mon.top;
    let mon_w_dip = (mon_w as f32 / scale).max(320.0);
    let mon_h_dip = (mon_h as f32 / scale).max(320.0);

    let taskbar_h = (mon.bottom - work.bottom).max((48.0 * scale).round() as i32);
    let pill_h_px = (38.0 * cfg.scale.clamp(0.85, 1.25) * scale).round() as i32;
    let pad_top_px = (12.0 * scale).round() as i32;
    let bottom_anchor_px = ((CANVAS_H - 14.0) * scale).round() as i32;

    let (final_x, final_y, expand_up, anchor_align) = match cfg.dock_position.as_str() {
        "taskbar-left" => {
            let taskbar_top = mon.bottom - taskbar_h;
            let pill_bottom = taskbar_top + (taskbar_h + pill_h_px) / 2;
            (mon.left, pill_bottom - bottom_anchor_px, true, 0u8)
        }
        "top-left" => (
            mon.left,
            mon.top + (10.0 * scale).round() as i32 - pad_top_px,
            false,
            0u8,
        ),
        "top-right" => (
            mon.right - phys_w,
            mon.top + (10.0 * scale).round() as i32 - pad_top_px,
            false,
            2u8,
        ),
        "custom"
            if (cfg.custom_screen_x.is_some() && cfg.custom_screen_y.is_some())
                || (cfg.custom_x >= 0 && cfg.custom_y >= 0) =>
        {
            let (raw_cx_dip, raw_cy_dip) =
                if let (Some(sx), Some(sy)) = (cfg.custom_screen_x, cfg.custom_screen_y) {
                    (
                        (sx - mon.left) as f32 / scale,
                        (sy - mon.top) as f32 / scale,
                    )
                } else {
                    (cfg.custom_x as f32, cfg.custom_y as f32)
                };
            let cx_dip = raw_cx_dip.clamp(4.0, (mon_w_dip - 4.0).max(4.0));
            let cy_dip = raw_cy_dip.clamp(4.0, (mon_h_dip - 4.0).max(4.0));
            let expand_up = cy_dip > (mon_h_dip * 0.5);
            let align = if cx_dip < mon_w_dip * 0.34 {
                0u8
            } else if cx_dip > mon_w_dip * 0.66 {
                2u8
            } else {
                1u8
            };
            let wx = match align {
                0 => mon.left + ((cx_dip - 12.0) * scale).round() as i32,
                2 => mon.left + ((cx_dip - (CANVAS_W - 12.0)) * scale).round() as i32,
                _ => mon.left + ((cx_dip - CANVAS_W * 0.5) * scale).round() as i32,
            };
            let wy = if expand_up {
                mon.top + ((cy_dip - (CANVAS_H - 14.0)) * scale).round() as i32
            } else {
                mon.top + ((cy_dip - 12.0) * scale).round() as i32
            };
            (wx, wy, expand_up, align)
        }
        _ => (
            mon.left + (mon_w - phys_w) / 2,
            mon.top + (10.0 * scale).round() as i32 - pad_top_px,
            false,
            1u8,
        ),
    };

    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            final_x,
            final_y,
            phys_w,
            phys_h,
            SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    let rect = RECT {
        left: final_x,
        top: final_y,
        right: final_x + phys_w,
        bottom: final_y + phys_h,
    };
    (phys_w as u32, phys_h as u32, expand_up, anchor_align, rect, mon_dpi)
}

/// Finalizes a free-drag drop across any connected monitor (including negative virtual coordinates,
/// portrait monitors, and mixed-DPI setups): saves the exact virtual-screen anchor to config.json,
/// adapts DPI & refresh rate for the target monitor, and updates expand direction without jumping.
fn finalize_drag_drop(ctx: &mut AppContext) {
    let old_scale = (ctx.dpi / 96.0).max(1.0);
    let mut rc = RECT::default();
    unsafe {
        if GetWindowRect(ctx.hwnd, &mut rc).is_err() {
            return;
        }
    }

    let cap = ctx.ui.capsule_rect;
    let cap_cx_px = rc.left as f32 + (cap.x + cap.w * 0.5) * old_scale;
    let cap_cy_px = rc.top as f32 + (cap.y + cap.h * 0.5) * old_scale;
    let target_pt = POINT {
        x: cap_cx_px.round() as i32,
        y: cap_cy_px.round() as i32,
    };

    let (mon, _, new_dpi) = get_monitor_info_for_point(target_pt, ctx.dpi);
    let new_scale = (new_dpi / 96.0).max(1.0);
    let mon_w_dip = ((mon.right - mon.left) as f32 / new_scale).max(320.0);
    let mon_h_dip = ((mon.bottom - mon.top) as f32 / new_scale).max(320.0);

    let cap_cx_dip = (cap_cx_px - mon.left as f32) / new_scale;
    let cap_cy_dip = (cap_cy_px - mon.top as f32) / new_scale;
    let cap_left = cap_cx_dip - cap.w * 0.5;
    let cap_top = cap_cy_dip - cap.h * 0.5;

    let c_left = cap_left.clamp(4.0, (mon_w_dip - cap.w - 4.0).max(4.0));
    let c_top = cap_top.clamp(4.0, (mon_h_dip - cap.h - 4.0).max(4.0));
    let c_right = c_left + cap.w;
    let c_bottom = c_top + cap.h;
    let c_cx = c_left + cap.w * 0.5;
    let c_cy = c_top + cap.h * 0.5;

    let expand_up = c_cy > mon_h_dip * 0.5;
    let align = if c_cx < mon_w_dip * 0.34 {
        0u8
    } else if c_cx > mon_w_dip * 0.66 {
        2u8
    } else {
        1u8
    };

    let anchor_x_dip = match align {
        0 => c_left,
        2 => c_right,
        _ => c_cx,
    };
    let anchor_y_dip = if expand_up { c_bottom } else { c_top };
    let anchor_x_px = mon.left + (anchor_x_dip * new_scale).round() as i32;
    let anchor_y_px = mon.top + (anchor_y_dip * new_scale).round() as i32;

    ctx.ui.config.dock_position = "custom".to_string();
    ctx.ui.config.custom_x = anchor_x_dip.round() as i32;
    ctx.ui.config.custom_y = anchor_y_dip.round() as i32;
    ctx.ui.config.custom_screen_x = Some(anchor_x_px);
    ctx.ui.config.custom_screen_y = Some(anchor_y_px);
    ctx.ui.config.monitor_anchor_x = Some((mon.left + mon.right) / 2);
    ctx.ui.config.monitor_anchor_y = Some((mon.top + mon.bottom) / 2);
    let _ = config::save_config(&ctx.ui.config);

    ctx.dpi = new_dpi;
    ctx.ui.set_anchor(expand_up, align);
    let new_cap = ctx.ui.capsule_rect;
    let new_win_x = mon.left + ((c_left - new_cap.x) * new_scale).round() as i32;
    let new_win_y = mon.top + ((c_top - new_cap.y) * new_scale).round() as i32;
    let new_phys_w = (CANVAS_W * new_scale).round() as i32;
    let new_phys_h = (CANVAS_H * new_scale).round() as i32;
    unsafe {
        let _ = SetWindowPos(
            ctx.hwnd,
            HWND_TOPMOST,
            new_win_x,
            new_win_y,
            new_phys_w,
            new_phys_h,
            SWP_NOACTIVATE,
        );
    }
    ctx.win_rect = RECT {
        left: new_win_x,
        top: new_win_y,
        right: new_win_x + new_phys_w,
        bottom: new_win_y + new_phys_h,
    };
    refresh_monitor_hz(ctx);
    sync_timers(ctx);
}

fn set_click_through(hwnd: HWND, ignore: bool) {
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let base = (ex & !(WS_EX_APPWINDOW.0 as i32))
            | (WS_EX_TOOLWINDOW.0 as i32)
            | (WS_EX_TOPMOST.0 as i32)
            | (WS_EX_NOREDIRECTIONBITMAP.0 as i32)
            | (WS_EX_ACCEPTFILES.0 as i32);
        let next = if ignore {
            base | (WS_EX_TRANSPARENT.0 as i32) | (WS_EX_LAYERED.0 as i32)
        } else {
            base & !((WS_EX_TRANSPARENT.0 as i32) | (WS_EX_LAYERED.0 as i32))
        };
        if next != ex {
            SetWindowLongW(hwnd, GWL_EXSTYLE, next);
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

fn read_ime_string(himc: HIMC, index: IME_COMPOSITION_STRING) -> String {
    unsafe {
        let bytes = ImmGetCompositionStringW(himc, index, None, 0);
        if bytes <= 0 {
            return String::new();
        }
        let len_u16 = (bytes as usize) / 2;
        let mut buf = vec![0u16; len_u16];
        let written = ImmGetCompositionStringW(
            himc,
            index,
            Some(buf.as_mut_ptr() as *mut std::ffi::c_void),
            bytes as u32,
        );
        if written <= 0 {
            return String::new();
        }
        let actual_u16 = ((written as usize) / 2).min(buf.len());
        String::from_utf16_lossy(&buf[..actual_u16])
    }
}

/// Reliably focuses Quanamic across Windows 10/11 foreground-lock rules by temporarily attaching
/// to the active foreground window's input queue.
fn force_activate_window(hwnd: HWND) -> Option<HWND> {
    unsafe {
        let fg = GetForegroundWindow();
        let saved = if !fg.0.is_null() && fg != hwnd && IsWindow(fg).as_bool() {
            Some(fg)
        } else {
            None
        };
        let cur_tid = GetCurrentThreadId();
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let attached = if fg_tid != 0 && fg_tid != cur_tid {
            AttachThreadInput(fg_tid, cur_tid, true).as_bool()
        } else {
            false
        };
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetActiveWindow(hwnd);
        let _ = SetFocus(hwnd);
        if attached {
            let _ = AttachThreadInput(fg_tid, cur_tid, false);
        }
        saved
    }
}

fn set_window_focusable(ctx: &mut AppContext, focusable: bool) {
    unsafe {
        if focusable {
            if ctx.click_through {
                ctx.click_through = false;
                set_click_through(ctx.hwnd, false);
            }
            if let Some(prev) = force_activate_window(ctx.hwnd) {
                ctx.prev_fg_hwnd = Some(prev);
            }
        } else {
            let himc = ImmGetContext(ctx.hwnd);
            if !himc.is_invalid() {
                let _ = ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
                let _ = ImmReleaseContext(ctx.hwnd, himc);
            }
        }
    }
}

fn restore_previous_window(ctx: &mut AppContext) {
    if let Some(prev) = ctx.prev_fg_hwnd.take() {
        unsafe {
            if prev != ctx.hwnd && IsWindow(prev).as_bool() {
                let cur_tid = GetCurrentThreadId();
                let prev_tid = GetWindowThreadProcessId(prev, None);
                let attached = if prev_tid != 0 && prev_tid != cur_tid {
                    AttachThreadInput(cur_tid, prev_tid, true).as_bool()
                } else {
                    false
                };
                let _ = SetForegroundWindow(prev);
                if attached {
                    let _ = AttachThreadInput(cur_tid, prev_tid, false);
                }
            }
        }
    }
    evaluate_hover_from_cursor(ctx, true);
}

fn apply_ghost_mode(hwnd: HWND, ghost: bool) {
    unsafe {
        let affinity = if ghost {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        let _ = SetWindowDisplayAffinity(hwnd, affinity);
    }
}

/// Evaluates pointer hit-testing directly on the UI thread with ZERO background polling thread,
/// ZERO Mutex locks, and ZERO PostMessageW hops!
/// Returns `true` if the cursor moved since the previous check.
fn evaluate_hover_from_cursor(ctx: &mut AppContext, force: bool) -> bool {
    if ctx.drag.armed || ctx.drag.active {
        if ctx.click_through {
            set_click_through(ctx.hwnd, false);
            ctx.click_through = false;
        }
        return false;
    }
    if !ctx.visible || ctx.hidden_by_fullscreen {
        return false;
    }

    let now = Instant::now();
    if !force {
        let min_us = if ctx.cursor_in_halo {
            let hz = ctx.perf.hit_test_hz.load(Ordering::Relaxed).clamp(30, 500) as u64;
            (1_000_000 / hz).max(1_800)
        } else {
            20_000 // Cap high-polling 4000Hz gaming mice to <=50 checks/sec when far from Island
        };
        if (now.duration_since(ctx.last_hit_check).as_micros() as u64) < min_us {
            return false;
        }
    }
    ctx.last_hit_check = now;

    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt).is_err() } {
        return false;
    }
    let moved = ctx.last_cursor_pt != Some((pt.x, pt.y));
    if !force && !moved {
        return false;
    }
    ctx.last_cursor_pt = Some((pt.x, pt.y));

    let scale = (ctx.dpi as f64 / 96.0).max(1.0);
    let halo = (140.0 * scale) as i32;
    let wr = ctx.win_rect;
    let in_halo = pt.x >= (wr.left - halo)
        && pt.x <= (wr.right + halo)
        && pt.y >= (wr.top - halo)
        && pt.y <= (wr.bottom + halo);
    ctx.cursor_in_halo = in_halo;

    let inside = if in_halo {
        let cap = ctx.ui.capsule_rect;
        let lx = (pt.x - wr.left) as f64 / scale;
        let ly = (pt.y - wr.top) as f64 / scale;
        let pad = 2.0;
        lx >= (cap.x as f64 - pad)
            && lx <= ((cap.x + cap.w) as f64 + pad)
            && ly >= (cap.y as f64 - pad)
            && ly <= ((cap.y + cap.h) as f64 + pad)
    } else {
        false
    };

    let should_ignore = !inside && !ctx.ui.quick_cmd_open && !ctx.ui.recording_hotkey;
    if ctx.click_through != should_ignore {
        set_click_through(ctx.hwnd, should_ignore);
        ctx.click_through = should_ignore;
        if inside {
            // Reinforce TOPMOST when entering Island so borderless games never steal hover/clicks
            unsafe {
                let _ = SetWindowPos(
                    ctx.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            ctx.ui.on_hover_enter();
        } else {
            ctx.ui.on_hover_leave();
        }
    }
    moved
}

fn set_hover_guard_ms(ctx: &mut AppContext, ms: u32) {
    if ctx.hover_guard_ms != ms {
        ctx.hover_guard_ms = ms;
        unsafe {
            if ms == 0 {
                let _ = KillTimer(ctx.hwnd, TIMER_FALLBACK_HIT_ID);
            } else {
                let _ = SetTimer(ctx.hwnd, TIMER_FALLBACK_HIT_ID, ms, None);
            }
        }
    }
}

fn check_fullscreen_state(ctx: &mut AppContext) {
    if !ctx.visible || ctx.ui.settings_open || ctx.drag.active {
        return;
    }
    let should_hide =
        ctx.ui.config.fullscreen_auto_hide && system::is_fullscreen_app_active(ctx.hwnd);
    if should_hide && !ctx.hidden_by_fullscreen {
        ctx.hidden_by_fullscreen = true;
        ctx.ui.expanded = false;
        ctx.ui.audio_picker_open = false;
        unsafe {
            let _ = ShowWindow(ctx.hwnd, SW_HIDE);
        }
        sync_timers(ctx);
    } else if !should_hide && ctx.hidden_by_fullscreen {
        ctx.hidden_by_fullscreen = false;
        unsafe {
            let _ = ShowWindow(ctx.hwnd, SW_SHOWNOACTIVATE);
        }
        ctx.ui.dirty = true;
        sync_timers(ctx);
    }
}

/// Event-driven WinEventHook callback fired instantly (<1ms) whenever foreground window changes:
/// drives both Fullscreen Auto-Hide and Taskbar Topmost reinforcement with ZERO polling!
unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event != EVENT_SYSTEM_FOREGROUND {
        return;
    }
    with_ctx(|ctx| {
        check_fullscreen_state(ctx);
        if ctx.visible && !ctx.hidden_by_fullscreen && !ctx.drag.active {
            let _ = SetWindowPos(
                ctx.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    });
}

fn sync_lyrics_request(ctx: &mut AppContext) {
    if ctx.ui.config.show_lyrics
        && ctx.ui.media.has_session
        && !ctx.ui.media.is_apple_music
        && !ctx.ui.media.title.trim().is_empty()
    {
        ctx.lyrics_ctrl.request(
            &ctx.ui.media.title,
            &ctx.ui.media.artist,
            &ctx.ui.media.album,
            ctx.ui.media.duration_secs,
        );
    } else {
        ctx.lyrics_ctrl.clear();
    }
}

fn sync_quick_app_icons(ui: &mut UiState, only_bar: bool) {
    let targets: Vec<String> = ui
        .config
        .quick_apps
        .iter()
        .filter(|a| !only_bar || a.show_on_bar)
        .map(|a| a.target.clone())
        .collect();
    for tgt in targets {
        if !ui.app_icon_gpu.contains_key(&tgt) && !ui.app_icon_raw.contains_key(&tgt) {
            let extracted = services::power_suite::extract_app_icon_pbgra(&tgt);
            ui.app_icon_raw.insert(tgt, extracted);
            ui.dirty = true;
        }
    }
}

fn apply_effects(ctx: &mut AppContext, effects: Vec<UiEffect>) {
    for eff in effects {
        match eff {
            UiEffect::SaveConfig => {
                let _ = config::save_config(&ctx.ui.config);
                let only_bar = !ctx.ui.expanded && !ctx.ui.quick_cmd_open;
                sync_quick_app_icons(&mut ctx.ui, only_bar);
                ctx.perf.update_from_config(&ctx.ui.config);
                ctx.ui.hardware = ctx.perf.profile(&ctx.ui.config);
                let want_sys = ctx.ui.config.show_sys_stats;
                let prev_sys = ctx
                    .sys_ctrl
                    .active_flag
                    .swap(want_sys, Ordering::Relaxed);
                let prev_bat = ctx
                    .sys_ctrl
                    .battery_flag
                    .swap(ctx.ui.config.show_battery, Ordering::Relaxed);
                let prev_priv = ctx
                    .sys_ctrl
                    .privacy_flag
                    .swap(ctx.ui.config.show_privacy_dots, Ordering::Relaxed);
                let prev_net = ctx
                    .sys_ctrl
                    .net_flag
                    .swap(ctx.ui.config.show_net_speed, Ordering::Relaxed);
                let prev_notif = ctx
                    .notif_ctrl
                    .enabled_flag
                    .swap(ctx.ui.config.show_notifications, Ordering::Relaxed);
                let prev_weather = ctx
                    .weather_ctrl
                    .enabled_flag
                    .swap(ctx.ui.config.show_weather, Ordering::Relaxed);
                if ctx.ui.config.show_weather && !prev_weather {
                    ctx.weather_ctrl.trigger_fetch();
                }
                if prev_notif != ctx.ui.config.show_notifications {
                    let _ = ctx.notif_ctrl.wake_tx.send(NotifWake::ConfigChanged);
                }
                if (want_sys && !prev_sys)
                    || (ctx.ui.config.show_battery && !prev_bat)
                    || (ctx.ui.config.show_privacy_dots && !prev_priv)
                    || (ctx.ui.config.show_net_speed && !prev_net)
                {
                    ctx.sys_ctrl.trigger_refresh();
                }
                if !ctx.ui.config.fullscreen_auto_hide && ctx.hidden_by_fullscreen && ctx.visible {
                    ctx.hidden_by_fullscreen = false;
                    unsafe {
                        let _ = ShowWindow(ctx.hwnd, SW_SHOWNOACTIVATE);
                    }
                }
                sync_lyrics_request(ctx);
                sync_timers(ctx);
            }
            UiEffect::RepositionWindow => {
                // Keep preset dock positions on the monitor the Island currently lives on
                if ctx.ui.config.dock_position != "custom" {
                    let hmon = unsafe { MonitorFromWindow(ctx.hwnd, MONITOR_DEFAULTTONEAREST) };
                    let (mon, _, _) = get_monitor_info_from_handle(hmon, ctx.dpi);
                    ctx.ui.config.monitor_anchor_x = Some((mon.left + mon.right) / 2);
                    ctx.ui.config.monitor_anchor_y = Some((mon.top + mon.bottom) / 2);
                    let _ = config::save_config(&ctx.ui.config);
                }
                let (_, _, expand_up, align, rect, actual_dpi) =
                    position_window(ctx.hwnd, &ctx.ui.config, ctx.dpi);
                ctx.dpi = actual_dpi;
                ctx.win_rect = rect;
                ctx.ui.set_anchor(expand_up, align);
                refresh_monitor_hz(ctx);
                sync_timers(ctx);
            }
            UiEffect::SetFocusable(f) => {
                set_window_focusable(ctx, f);
            }
            UiEffect::MediaCmd(cmd) => {
                ctx.media_ctrl.send(cmd);
            }
            UiEffect::SetVolume(lvl) => {
                if let Ok(next) = audio::set_volume(lvl) {
                    ctx.ui.volume = next;
                }
            }
            UiEffect::AdjustVolume(delta) => {
                if let Ok(next) = audio::adjust_volume(delta) {
                    ctx.ui.on_volume_external(next);
                }
            }
            UiEffect::ToggleMute => {
                if let Ok(next) = audio::toggle_mute() {
                    ctx.ui.volume = next;
                }
            }
            UiEffect::RefreshAudioDevices => {
                let devs = audio::list_output_devices();
                if let Ok(mut g) = ctx.audio_devices_latest.lock() {
                    *g = devs.clone();
                }
                ctx.ui.audio_devices = devs;
                ctx.ui.app_audio_sessions = audio::list_app_audio_sessions();
            }
            UiEffect::SetAudioOutputDevice(id) => {
                let hwnd_raw = ctx.hwnd.0 as isize;
                let devs_ref = ctx.audio_devices_latest.clone();
                let vol_ref = ctx.volume_latest.clone();
                let _ = std::thread::Builder::new()
                    .name("audio-switch".to_string())
                    .stack_size(256 * 1024)
                    .spawn(move || {
                        let _ = audio::set_default_output_device(&id);
                        let devs = audio::list_output_devices();
                        if let Ok(mut g) = devs_ref.lock() {
                            *g = devs;
                        }
                        if let Ok(v) = audio::get_volume() {
                            if let Ok(mut g) = vol_ref.lock() {
                                *g = v;
                            }
                        }
                        unsafe {
                            let _ = PostMessageW(
                                HWND(hwnd_raw as *mut _),
                                WM_APP_AUDIO_DEVICES,
                                WPARAM(0),
                                LPARAM(0),
                            );
                            let _ = PostMessageW(
                                HWND(hwnd_raw as *mut _),
                                WM_APP_VOLUME,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    });
            }
            UiEffect::ApplyGhostMode(on) => {
                apply_ghost_mode(ctx.hwnd, on);
            }
            UiEffect::ApplyStartWithWindows(on) => {
                let _ = system::set_start_with_windows(on);
                ctx.ui.config.start_with_windows = system::is_start_with_windows();
            }
            UiEffect::ActivateNotification {
                target_hwnd,
                app_match_hint,
            } => {
                notifications::activate_notification_target(target_hwnd, &app_match_hint);
            }
            UiEffect::ActivateMediaSource => {
                if ctx.ui.media.has_session {
                    notifications::activate_media_target(
                        &ctx.ui.media.raw_app_id,
                        &ctx.ui.media.app_name,
                        &ctx.ui.media.title,
                        &ctx.ui.media.artist,
                    );
                }
            }
            UiEffect::TrimRam => {
                ctx.pending_gpu_trim = true;
                perf::trim_process_working_set();
                ctx.ui.hardware.app_ram_mb = perf::read_app_ram_mb();
            }
            UiEffect::ResetConfig => {
                let mut def = AppConfig::default();
                let _ = system::set_start_with_windows(false);
                def.start_with_windows = false;
                let _ = config::save_config(&def);
                ctx.ui.config = def;
                ctx.borderless_ctrl.stop();
                ctx.ui.borderless_active_remote = None;
                ctx.ui.borderless_status = None;
                ctx.ui.borderless_peers = ctx.borderless_ctrl.peers_snapshot();
                let (hk_ok, hk_m, hk_vk) = services::power_suite::register_quick_hotkey(
                    ctx.hwnd,
                    ctx.ui.config.enable_quick_cmd_hotkey,
                    ctx.ui.config.quick_cmd_mods,
                    ctx.ui.config.quick_cmd_vk,
                    true,
                );
                ctx.ui.quick_hotkey_ok = hk_ok;
                ctx.ui.config.quick_cmd_mods = hk_m;
                ctx.ui.config.quick_cmd_vk = hk_vk;
                apply_ghost_mode(ctx.hwnd, false);
                ctx.sys_ctrl
                    .active_flag
                    .store(ctx.ui.config.show_sys_stats, Ordering::Relaxed);
                ctx.sys_ctrl
                    .battery_flag
                    .store(ctx.ui.config.show_battery, Ordering::Relaxed);
                ctx.sys_ctrl
                    .privacy_flag
                    .store(ctx.ui.config.show_privacy_dots, Ordering::Relaxed);
                ctx.notif_ctrl
                    .enabled_flag
                    .store(ctx.ui.config.show_notifications, Ordering::Relaxed);
                let prev_weather = ctx
                    .weather_ctrl
                    .enabled_flag
                    .swap(ctx.ui.config.show_weather, Ordering::Relaxed);
                if ctx.ui.config.show_weather && !prev_weather {
                    ctx.weather_ctrl.trigger_fetch();
                }
                let _ = ctx.notif_ctrl.wake_tx.send(NotifWake::ConfigChanged);
                ctx.sys_ctrl.trigger_refresh();
                ctx.perf.update_from_config(&ctx.ui.config);
                ctx.ui.hardware = ctx.perf.profile(&ctx.ui.config);
                let (_, _, expand_up, align, rect, actual_dpi) =
                    position_window(ctx.hwnd, &ctx.ui.config, ctx.dpi);
                ctx.dpi = actual_dpi;
                ctx.win_rect = rect;
                ctx.ui.set_anchor(expand_up, align);
                refresh_monitor_hz(ctx);
                sync_timers(ctx);
            }
            UiEffect::CleanerScan => {
                let age = ctx.ui.config.cleaner_temp_min_age_hours;
                let _ = ctx.cleaner_ctrl.start_scan(age);
            }
            UiEffect::CleanerClean(ids, excluded) => {
                let age = ctx.ui.config.cleaner_temp_min_age_hours;
                let _ = ctx.cleaner_ctrl.start_clean(ids, excluded, age);
            }
            UiEffect::CleanerCancel => {
                ctx.cleaner_ctrl.cancel();
            }
            UiEffect::CleanerOpenHandoff => {
                ctx.cleaner_ctrl.open_windows_handoff();
            }
            UiEffect::PcBoost => {
                ctx.pending_gpu_trim = true;
                let _ = ctx.cleaner_ctrl.start_boost();
                ctx.sys_ctrl.trigger_refresh();
            }
            UiEffect::CleanerRefreshProcs => {
                ctx.cleaner_ctrl.refresh_processes();
                ctx.ui.dev_ports = services::dev_ocr::scan_listening_tcp_ports();
                ctx.ui.dirty = true;
            }
            UiEffect::CleanerTrimProcess(pid) => {
                ctx.cleaner_ctrl.trim_process(pid);
                ctx.sys_ctrl.trigger_refresh();
            }
            UiEffect::CleanerEndProcess(pid, name) => {
                ctx.cleaner_ctrl.end_process(pid, name);
                ctx.ui.dev_ports = services::dev_ocr::scan_listening_tcp_ports();
                ctx.sys_ctrl.trigger_refresh();
            }
            UiEffect::CleanerRefreshStartups => {
                ctx.cleaner_ctrl.refresh_startups();
            }
            UiEffect::CleanerToggleStartup(name, enable) => {
                ctx.cleaner_ctrl.toggle_startup(name, enable);
            }
            UiEffect::LaunchQuickApp(target) => {
                let trimmed = target.trim();
                if !trimmed.is_empty() && !trimmed.contains('\0') {
                    let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
                    unsafe {
                        let _ = windows::Win32::UI::Shell::ShellExecuteW(
                            HWND::default(),
                            w!("open"),
                            PCWSTR(wide.as_ptr()),
                            PCWSTR::null(),
                            PCWSTR::null(),
                            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                        );
                    }
                }
            }
            UiEffect::RefreshInstalledApps => {
                ctx.cleaner_ctrl.refresh_installed_apps();
            }
            UiEffect::DownloadFont(id) => {
                if !ctx.font_ctrl.request_download(&id) {
                    ctx.ui.font_downloading = None;
                }
            }
            UiEffect::DeleteFont(id) => {
                if ctx.ui.config.font_family.eq_ignore_ascii_case(&id) {
                    ctx.ui.config.font_family = "Segoe UI Variable Text".to_string();
                    let _ = config::save_config(&ctx.ui.config);
                }
                ctx.pending_font_delete = Some(id);
                ctx.ui.dirty = true;
            }
            UiEffect::CopyTextToClipboard(text) => {
                let _ = tools::write_clipboard_text(ctx.hwnd, &text);
            }
            UiEffect::CopyFileToClipboard(path) => {
                let _ = tools::write_clipboard_file_drop(ctx.hwnd, &path);
            }
            UiEffect::StartFileDragOut(paths) => {
                ctx.pending_drag_out = Some(paths);
            }
            UiEffect::SetAppVolume(pid, lvl) => {
                let _ = audio::set_app_session_volume(pid, lvl);
            }
            UiEffect::ToggleAppMute(pid) => {
                let _ = audio::toggle_app_session_mute(pid);
            }
            UiEffect::SetCaffeine(active) => {
                tools::set_caffeine_mode(active);
            }
            UiEffect::PlaySound(snd) => {
                sounds::play_system_sound(snd);
            }
            UiEffect::SetColorPickerActive(active) => unsafe {
                if active {
                    ctx.picker_wait_release = true;
                    ctx.picker_hold_start = None;
                    ctx.ui.color_pick_hold_progress = 0.0;
                    let _ = SetTimer(ctx.hwnd, TIMER_COLOR_PICKER_ID, 16, None);
                } else if ctx.ui.ocr_stage == 0 {
                    ctx.picker_hold_start = None;
                    ctx.ui.color_pick_hold_progress = 0.0;
                    let _ = KillTimer(ctx.hwnd, TIMER_COLOR_PICKER_ID);
                }
            },
            UiEffect::SetOcrActive(active) => {
                if active {
                    services::dev_ocr::spawn_interactive_ocr_snip(
                        ctx.ocr_result.clone(),
                        ctx.hwnd,
                        WM_APP_OCR,
                    );
                }
            }
            UiEffect::SetQrScanActive(active) => {
                if active {
                    services::dev_ocr::spawn_interactive_qr_snip(
                        ctx.qr_scan_result.clone(),
                        ctx.hwnd,
                        WM_APP_QR_SCAN,
                    );
                }
            }
            UiEffect::SetBrightness(lvl) => {
                ctx.brightness_ctrl.set_brightness_async(ctx.hwnd, lvl);
            }
            UiEffect::UpdateQuickCmdHotkey { enable, mods, vk } => {
                let (ok, active_m, active_vk) = services::power_suite::register_quick_hotkey(
                    ctx.hwnd,
                    enable,
                    mods,
                    vk,
                    false,
                );
                ctx.ui.quick_hotkey_ok = ok;
                ctx.ui.config.quick_cmd_mods = active_m;
                ctx.ui.config.quick_cmd_vk = active_vk;
                ctx.ui.dirty = true;
            }
            UiEffect::RestorePreviousWindow => {
                restore_previous_window(ctx);
            }
            UiEffect::FlushDnsAndPing => {
                let slot = ctx.dns_ping_result.clone();
                let hwnd_raw = ctx.hwnd.0 as isize;
                let _ = std::thread::Builder::new()
                    .name("quanamic-dns-ping".into())
                    .stack_size(256 * 1024)
                    .spawn(move || {
                        let res = services::power_suite::flush_dns_and_measure_ping();
                        if let Ok(mut g) = slot.lock() {
                            *g = Some(res);
                        }
                        unsafe {
                            let _ = PostMessageW(
                                HWND(hwnd_raw as *mut _),
                                WM_APP_NET_PING,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    });
            }
            UiEffect::ToggleAirClip(enable) => {
                if enable {
                    ctx.airclip_ctrl.configure_identity(
                        &ctx.ui.config.airclip_device_id,
                        &ctx.ui.config.airclip_device_name,
                        ctx.ui.config.airclip_discoverable,
                        &ctx.ui.config.airclip_trusted_peers,
                    );
                    if let Some(cur) = tools::read_clipboard_text() {
                        ctx.airclip_ctrl.update_pc_clipboard(&cur);
                    }
                    let shelf_paths: Vec<String> =
                        ctx.ui.shelf.items.iter().map(|i| i.path.clone()).collect();
                    ctx.airclip_ctrl.sync_shelf_files(&shelf_paths);
                    if let Ok((url, pin)) = ctx.airclip_ctrl.start(ctx.hwnd, WM_APP_AIRCLIP) {
                        ctx.ui.airclip_running = true;
                        ctx.ui.airclip_url = url;
                        ctx.ui.airclip_pin = pin;
                        ctx.ui.airclip_qr =
                            services::airclip::encode_qr_v3_l(&ctx.airclip_ctrl.qr_url());
                        ctx.ui.airclip_peers = ctx.airclip_ctrl.nearby_peers();
                        sounds::play_system_sound(SystemSound::Connect);
                    }
                } else {
                    ctx.airclip_ctrl.stop();
                    ctx.ui.airclip_running = false;
                    ctx.ui.airclip_url.clear();
                    ctx.ui.airclip_pin.clear();
                    ctx.ui.airclip_qr = None;
                    ctx.ui.airclip_offer = None;
                    ctx.ui.airclip_transfer = None;
                }
                ctx.ui.dirty = true;
            }
            UiEffect::SyncAirClipShelf => {
                if ctx.ui.airclip_running {
                    let shelf_paths: Vec<String> =
                        ctx.ui.shelf.items.iter().map(|i| i.path.clone()).collect();
                    ctx.airclip_ctrl.sync_shelf_files(&shelf_paths);
                }
            }
            UiEffect::AirClipScanPeers => {
                ctx.airclip_ctrl.configure_identity(
                    &ctx.ui.config.airclip_device_id,
                    &ctx.ui.config.airclip_device_name,
                    ctx.ui.config.airclip_discoverable,
                    &ctx.ui.config.airclip_trusted_peers,
                );
                ctx.airclip_ctrl.start_discovery(ctx.hwnd, WM_APP_AIRCLIP);
                ctx.airclip_ctrl.probe_nearby_peers();
                ctx.ui.airclip_peers = ctx.airclip_ctrl.nearby_peers();
                ctx.ui.dirty = true;
            }
            UiEffect::AirClipPairManual(raw) => {
                ctx.airclip_ctrl.configure_identity(
                    &ctx.ui.config.airclip_device_id,
                    &ctx.ui.config.airclip_device_name,
                    ctx.ui.config.airclip_discoverable,
                    &ctx.ui.config.airclip_trusted_peers,
                );
                // Ensure local server has a port to advertise back during pairing
                if !ctx.ui.airclip_running {
                    if let Ok((url, pin)) = ctx.airclip_ctrl.start(ctx.hwnd, WM_APP_AIRCLIP) {
                        ctx.ui.airclip_running = true;
                        ctx.ui.airclip_url = url;
                        ctx.ui.airclip_pin = pin;
                        ctx.ui.airclip_qr =
                            services::airclip::encode_qr_v3_l(&ctx.airclip_ctrl.qr_url());
                    }
                }
                // Allow either full URL (`http://IP:Port/?pin=XXXX`) or `IP:Port PIN` separated by space
                let (host_part, pin_part) = match raw.trim().split_once(' ') {
                    Some((h, p)) if !h.contains("pin=") => (h.trim(), p.trim()),
                    _ => (raw.trim(), ""),
                };
                ctx.airclip_ctrl
                    .pair_manual_peer(host_part, pin_part, ctx.hwnd, WM_APP_AIRCLIP);
            }
            UiEffect::AirClipSendClipboard(peer_id) => {
                let target_peer = ctx
                    .ui
                    .airclip_peers
                    .iter()
                    .find(|p| p.device_id == peer_id)
                    .cloned()
                    .or_else(|| ctx.airclip_ctrl.nearby_peers().into_iter().find(|p| p.device_id == peer_id));
                if let Some(peer) = target_peer {
                    let clip = tools::read_clipboard_text()
                        .or_else(|| ctx.ui.clipboard.items.first().cloned())
                        .unwrap_or_default();
                    if !clip.trim().is_empty() {
                        ctx.airclip_ctrl.send_clipboard_to_peer(
                            peer,
                            clip,
                            false,
                            ctx.hwnd,
                            WM_APP_AIRCLIP,
                        );
                    }
                }
            }
            UiEffect::AirClipSendShelf(peer_id) => {
                let target_peer = ctx
                    .ui
                    .airclip_peers
                    .iter()
                    .find(|p| p.device_id == peer_id)
                    .cloned()
                    .or_else(|| ctx.airclip_ctrl.nearby_peers().into_iter().find(|p| p.device_id == peer_id));
                if let Some(peer) = target_peer {
                    let shelf_paths: Vec<String> =
                        ctx.ui.shelf.items.iter().map(|i| i.path.clone()).collect();
                    if !shelf_paths.is_empty() {
                        ctx.airclip_ctrl.send_files_to_peer(
                            peer,
                            shelf_paths,
                            ctx.hwnd,
                            WM_APP_AIRCLIP,
                        );
                    }
                }
            }
            UiEffect::AirClipRespondOffer {
                offer_id,
                accept,
                trust,
            } => {
                ctx.airclip_ctrl.respond_offer(&offer_id, accept, trust);
                if ctx
                    .ui
                    .airclip_offer
                    .as_ref()
                    .map(|o| o.offer_id == offer_id)
                    .unwrap_or(false)
                {
                    ctx.ui.airclip_offer = None;
                }
                ctx.ui.dirty = true;
            }
            UiEffect::AirClipSyncIdentity => {
                ctx.airclip_ctrl.configure_identity(
                    &ctx.ui.config.airclip_device_id,
                    &ctx.ui.config.airclip_device_name,
                    ctx.ui.config.airclip_discoverable,
                    &ctx.ui.config.airclip_trusted_peers,
                );
                if ctx.ui.config.airclip_discoverable || ctx.ui.airclip_running {
                    ctx.airclip_ctrl.start_discovery(ctx.hwnd, WM_APP_AIRCLIP);
                } else {
                    ctx.airclip_ctrl.stop_discovery();
                }
            }
            UiEffect::BorderlessToggle(enable) => {
                ctx.borderless_ctrl.configure(
                    &ctx.ui.config.airclip_device_id,
                    &ctx.ui.config.airclip_device_name,
                    &ctx.ui.config.borderless_security_key,
                    ctx.ui.config.borderless_remote_edge,
                    ctx.ui.config.borderless_wrap_mouse,
                );
                ctx.borderless_ctrl
                    .set_last_peer(&ctx.ui.config.borderless_last_peer);
                ctx.borderless_ctrl.set_audio_bridge(
                    ctx.ui.config.borderless_audio_speaker,
                    ctx.ui.config.borderless_audio_mic,
                );
                ctx.ui.borderless_audio_diag =
                    services::borderless_audio::inspect_and_prepare_local_audio(
                        ctx.ui.config.borderless_audio_speaker,
                        ctx.ui.config.borderless_audio_mic,
                        false,
                    );
                if enable {
                    match ctx.borderless_ctrl.start(ctx.hwnd, WM_APP_BORDERLESS, true) {
                        Ok(_) => {
                            ctx.ui.borderless_peers = ctx.borderless_ctrl.peers_snapshot();
                            sounds::play_system_sound(SystemSound::Connect);
                        }
                        Err(e) => {
                            ctx.ui.config.borderless_enabled = false;
                            ctx.ui.push_device_banner("Borderless", "Start failed", &e, "#f87171");
                        }
                    }
                } else {
                    ctx.borderless_ctrl.stop();
                    ctx.ui.borderless_active_remote = None;
                    ctx.ui.borderless_peer_mic_live = false;
                    ctx.ui.borderless_peer_spk_live = false;
                    ctx.ui.borderless_voice_recording = false;
                    ctx.ui.borderless_peer_audio_note.clear();
                    ctx.ui.borderless_peers = ctx.borderless_ctrl.peers_snapshot();
                }
                ctx.ui.dirty = true;
            }
            UiEffect::BorderlessSyncConfig => {
                ctx.borderless_ctrl.configure(
                    &ctx.ui.config.airclip_device_id,
                    &ctx.ui.config.airclip_device_name,
                    &ctx.ui.config.borderless_security_key,
                    ctx.ui.config.borderless_remote_edge,
                    ctx.ui.config.borderless_wrap_mouse,
                );
            }
            UiEffect::BorderlessPushLayout => {
                ctx.borderless_ctrl.configure(
                    &ctx.ui.config.airclip_device_id,
                    &ctx.ui.config.airclip_device_name,
                    &ctx.ui.config.borderless_security_key,
                    ctx.ui.config.borderless_remote_edge,
                    ctx.ui.config.borderless_wrap_mouse,
                );
                ctx.borderless_ctrl.push_layout_to_peer();
            }
            UiEffect::BorderlessScanPeers => {
                if ctx.ui.config.borderless_enabled {
                    ctx.borderless_ctrl.probe_peers();
                    ctx.ui.borderless_peers = ctx.borderless_ctrl.peers_snapshot();
                    ctx.ui.dirty = true;
                }
            }
            UiEffect::BorderlessConnect(host) => {
                ctx.borderless_ctrl.configure(
                    &ctx.ui.config.airclip_device_id,
                    &ctx.ui.config.airclip_device_name,
                    &ctx.ui.config.borderless_security_key,
                    ctx.ui.config.borderless_remote_edge,
                    ctx.ui.config.borderless_wrap_mouse,
                );
                ctx.borderless_ctrl.set_audio_bridge(
                    ctx.ui.config.borderless_audio_speaker,
                    ctx.ui.config.borderless_audio_mic,
                );
                if !ctx.ui.config.borderless_enabled {
                    match ctx.borderless_ctrl.start(ctx.hwnd, WM_APP_BORDERLESS, true) {
                        Ok(_) => {
                            ctx.ui.config.borderless_enabled = true;
                            let _ = config::save_config(&ctx.ui.config);
                        }
                        Err(e) => {
                            ctx.ui.borderless_status = Some((e.clone(), 2));
                            ctx.ui.dirty = true;
                            return;
                        }
                    }
                }
                ctx.ui.borderless_status = Some((format!("Connecting to {host}..."), 0));
                ctx.ui.dirty = true;
                ctx.borderless_ctrl
                    .connect_to_peer(&host, ctx.hwnd, WM_APP_BORDERLESS);
            }
            UiEffect::BorderlessPasteKey => {
                if let Some(raw) = tools::read_clipboard_text() {
                    let clean: String = raw
                        .trim()
                        .chars()
                        .filter(|c| !c.is_control() && !c.is_whitespace())
                        .take(32)
                        .collect::<String>()
                        .to_ascii_uppercase();
                    if !clean.is_empty() {
                        ctx.ui.config.borderless_security_key = clean.clone();
                        if ctx.ui.focused_field == Some(ui::FieldId::BorderlessKey) {
                            ctx.ui.edit_buffer = clean.clone();
                        }
                        ctx.borderless_ctrl.configure(
                            &ctx.ui.config.airclip_device_id,
                            &ctx.ui.config.airclip_device_name,
                            &ctx.ui.config.borderless_security_key,
                            ctx.ui.config.borderless_remote_edge,
                            ctx.ui.config.borderless_wrap_mouse,
                        );
                        let _ = config::save_config(&ctx.ui.config);
                        ctx.ui.borderless_status =
                            Some((format!("Key updated: {clean}"), 1));
                        ctx.ui.dirty = true;
                    }
                }
            }
            UiEffect::BorderlessSwitchRemote => {
                ctx.borderless_ctrl.switch_to_remote_now();
            }
            UiEffect::BorderlessReturnLocal => {
                ctx.borderless_ctrl.return_to_local_now();
            }
            UiEffect::BorderlessSyncAudio { apply_defaults } => {
                let spk = ctx.ui.config.borderless_audio_speaker;
                let mic = ctx.ui.config.borderless_audio_mic;
                ctx.ui.borderless_audio_diag =
                    services::borderless_audio::inspect_and_prepare_local_audio(
                        spk,
                        mic,
                        apply_defaults,
                    );
                ctx.borderless_ctrl.set_audio_bridge(spk, mic);
                if !spk {
                    ctx.ui.borderless_peer_spk_live = false;
                }
                if !mic {
                    ctx.ui.borderless_peer_mic_live = false;
                }
                ctx.ui.dirty = true;
            }
            UiEffect::BorderlessToggleVoiceRec => {
                if !ctx.ui.borderless_voice_recording {
                    match ctx.borderless_ctrl.start_remote_voice_clip() {
                        Ok(()) => {
                            ctx.ui.borderless_voice_recording = true;
                            sounds::play_system_sound(SystemSound::Pick);
                        }
                        Err(e) => {
                            ctx.ui.borderless_status = Some((e, 2));
                        }
                    }
                } else {
                    ctx.ui.borderless_voice_recording = false;
                    match ctx.borderless_ctrl.stop_remote_voice_clip() {
                        Ok(wav_path) => {
                            let _ = tools::write_clipboard_file_drop(ctx.hwnd, &wav_path);
                            ctx.ui.shelf.add_path(wav_path);
                            let tr = core::i18n::tr(core::i18n::Lang::from_code(
                                &ctx.ui.config.language,
                            ));
                            ctx.ui.borderless_status =
                                Some((tr.bl_voice_rec_copied.to_string(), 1));
                            sounds::play_system_sound(SystemSound::Drop);
                        }
                        Err(e) => {
                            ctx.ui.borderless_status = Some((e, 2));
                        }
                    }
                }
                ctx.ui.dirty = true;
            }
        }
    }
}

fn mouse_xy(lparam: LPARAM, dpi: f32) -> (f32, f32) {
    let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
    let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let scale = (dpi / 96.0).max(1.0);
    (x_px / scale, y_px / scale)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_INPUT => {
            if services::borderless::is_capturing_remote() {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            with_ctx(|ctx| {
                ctx.last_raw_input_at = Instant::now();
                let caps_now = unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 };
                if caps_now != ctx.last_caps_lock {
                    ctx.last_caps_lock = caps_now;
                    let tr = core::i18n::tr(core::i18n::Lang::from_code(&ctx.ui.config.language));
                    let (title, color) = if caps_now {
                        (tr.dev_caps_on, "#38bdf8")
                    } else {
                        (tr.dev_caps_off, "#94a3b8")
                    };
                    ctx.ui.push_device_banner("Quanamic", title, "CAPS LOCK", color);
                }
                evaluate_hover_from_cursor(ctx, false);
                if ctx.hover_guard_ms == 16 {
                    set_hover_guard_ms(ctx, 350);
                }
            });
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            with_ctx(|ctx| {
                if ctx.drag.armed {
                    let mut pt = POINT::default();
                    if GetCursorPos(&mut pt).is_ok() {
                        let dx = pt.x - ctx.drag.start_cursor.x;
                        let dy = pt.y - ctx.drag.start_cursor.y;
                        if !ctx.drag.active && (dx.abs() + dy.abs() > 5) {
                            ctx.drag.active = true;
                            ctx.ui.hover_open_at = None;
                        }
                        if ctx.drag.active {
                            let nx = ctx.drag.start_win_x + dx;
                            let ny = ctx.drag.start_win_y + dy;
                            let w = ctx.win_rect.right - ctx.win_rect.left;
                            let h = ctx.win_rect.bottom - ctx.win_rect.top;
                            let _ = SetWindowPos(
                                ctx.hwnd,
                                HWND_TOPMOST,
                                nx,
                                ny,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                            ctx.win_rect = RECT {
                                left: nx,
                                top: ny,
                                right: nx + w,
                                bottom: ny + h,
                            };
                            return;
                        }
                    }
                }
                let (x, y) = mouse_xy(lparam, ctx.dpi);
                let eff = ctx.ui.on_mouse_move(x, y);
                apply_effects(ctx, eff);
            });
            LRESULT(0)
        }
        WM_MOUSEACTIVATE_MSG => {
            let mut want_activate = false;
            with_ctx(|ctx| {
                let mut rc = RECT::default();
                if GetWindowRect(ctx.hwnd, &mut rc).is_ok() {
                    ctx.win_rect = rc;
                }
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_ok() {
                    let scale = (ctx.dpi as f64 / 96.0).max(1.0);
                    let lx = ((pt.x - ctx.win_rect.left) as f64 / scale) as f32;
                    let ly = ((pt.y - ctx.win_rect.top) as f64 / scale) as f32;
                    want_activate = ctx.ui.is_focus_field_at(lx, ly)
                        || ctx.ui.focused_field.is_some()
                        || ctx.ui.show_studio();
                }
            });
            LRESULT(if want_activate {
                MA_ACTIVATE
            } else {
                MA_NOACTIVATE
            })
        }
        WM_LBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            with_ctx(|ctx| {
                let (x, y) = mouse_xy(lparam, ctx.dpi);
                let (eff, can_drag) = ctx.ui.on_mouse_down(x, y);
                apply_effects(ctx, eff);
                sync_timers(ctx);
                if can_drag {
                    let mut pt = POINT::default();
                    let mut rc = RECT::default();
                    if GetCursorPos(&mut pt).is_ok() && GetWindowRect(ctx.hwnd, &mut rc).is_ok() {
                        ctx.win_rect = rc;
                        ctx.drag = DragState {
                            armed: true,
                            active: false,
                            start_cursor: pt,
                            start_win_x: rc.left,
                            start_win_y: rc.top,
                        };
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            with_ctx(|ctx| {
                if ctx.drag.armed {
                    let was_dragging = ctx.drag.active;
                    ctx.drag = DragState::default();
                    if was_dragging {
                        ctx.last_capsule_click = None;
                        finalize_drag_drop(ctx);
                    } else {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let now = Instant::now();
                        let is_dbl_click = ctx
                            .last_capsule_click
                            .map(|(prev_at, prev_pt, _)| {
                                now.duration_since(prev_at)
                                    <= std::time::Duration::from_millis(520)
                                    && (pt.x - prev_pt.x).abs() <= 14
                                    && (pt.y - prev_pt.y).abs() <= 14
                            })
                            .unwrap_or(false);

                        if is_dbl_click {
                            let was_collapsed =
                                ctx.last_capsule_click.map(|(_, _, c)| c).unwrap_or(false);
                            ctx.last_capsule_click = None;
                            if ctx.ui.media.has_session && !ctx.ui.show_studio() {
                                notifications::activate_media_target(
                                    &ctx.ui.media.raw_app_id,
                                    &ctx.ui.media.app_name,
                                    &ctx.ui.media.title,
                                    &ctx.ui.media.artist,
                                );
                                if was_collapsed && !ctx.ui.config.hover_to_open {
                                    ctx.ui.expanded = false;
                                    ctx.ui.dirty = true;
                                }
                            }
                        } else {
                            let was_collapsed = !ctx.ui.expanded;
                            ctx.last_capsule_click = Some((now, pt, was_collapsed));
                            ctx.ui.on_pill_click();
                        }
                    }
                    return;
                }
                ctx.last_capsule_click = None;
                let (x, _) = mouse_xy(lparam, ctx.dpi);
                let eff = ctx.ui.on_mouse_up(x);
                apply_effects(ctx, eff);
                sync_timers(ctx);
            });
            LRESULT(0)
        }
        WM_MBUTTONDOWN => {
            with_ctx(|ctx| {
                ctx.media_ctrl.send(MediaCommand::TogglePlay);
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            with_ctx(|ctx| {
                let eff = ctx.ui.on_wheel(delta);
                apply_effects(ctx, eff);
            });
            LRESULT(0)
        }
        WM_IME_SETCONTEXT_MSG => {
            // Hide the legacy white Windows IME floating composition box
            let filtered = LPARAM(lparam.0 & !(0x8000_0000u32 as isize));
            DefWindowProcW(hwnd, msg, wparam, filtered)
        }
        WM_IME_STARTCOMPOSITION_MSG => LRESULT(0),
        WM_IME_COMPOSITION_MSG => {
            let flags = lparam.0 as u32;
            let himc = ImmGetContext(hwnd);
            if !himc.is_invalid() {
                if (flags & GCS_RESULTSTR.0) != 0 {
                    let committed = read_ime_string(himc, GCS_RESULTSTR);
                    with_ctx(|ctx| {
                        ctx.ui.on_ime_commit(&committed);
                    });
                }
                if (flags & GCS_COMPSTR.0) != 0 {
                    let comp = read_ime_string(himc, GCS_COMPSTR);
                    with_ctx(|ctx| {
                        ctx.ui.set_ime_comp(comp);
                    });
                }
                let _ = ImmReleaseContext(hwnd, himc);
            }
            LRESULT(0)
        }
        WM_IME_ENDCOMPOSITION_MSG => {
            with_ctx(|ctx| {
                ctx.ui.set_ime_comp(String::new());
            });
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                with_ctx(|ctx| {
                    if ctx.ui.quick_cmd_open || ctx.ui.recording_hotkey {
                        let eff = ctx.ui.on_window_deactivated();
                        apply_effects(ctx, eff);
                        evaluate_hover_from_cursor(ctx, true);
                        sync_timers(ctx);
                    }
                });
            }
            LRESULT(0)
        }
        WM_SYSCOMMAND => {
            // Suppress SC_KEYMENU (0xF100) so releasing Alt after Alt+Space / Alt+Q never enters Win32 menu mode or beeps!
            if (wparam.0 & 0xFFF0) == 0xF100 {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            with_ctx(|ctx| {
                ctx.suppress_next_char = false;
            });
            let vk = (wparam.0 & 0xFF) as u32;
            let ctrl = (GetKeyState(0x11) as u16 & 0x8000) != 0;
            let alt = (GetKeyState(0x12) as u16 & 0x8000) != 0 || msg == WM_SYSKEYDOWN;
            let shift = (GetKeyState(0x10) as u16 & 0x8000) != 0;
            let win = ((GetKeyState(0x5B) as u16 | GetKeyState(0x5C) as u16) & 0x8000) != 0;

            // Ctrl + V paste directly into focused input or Quick Command bar
            if ctrl && !alt && vk == 0x56 {
                let clip_opt = tools::read_clipboard_text();
                let mut pasted = false;
                with_ctx(|ctx| {
                    if !ctx.ui.recording_hotkey
                        && (ctx.ui.focused_field.is_some() || ctx.ui.quick_cmd_open)
                    {
                        if let Some(ref clip) = clip_opt {
                            ctx.ui.on_paste_text(clip);
                            if ctx.ui.focused_field == Some(ui::FieldId::BorderlessKey) {
                                let norm = ctx.ui.edit_buffer.trim().to_ascii_uppercase();
                                if !norm.is_empty() {
                                    ctx.ui.config.borderless_security_key = norm.clone();
                                    ctx.borderless_ctrl.configure(
                                        &ctx.ui.config.airclip_device_id,
                                        &ctx.ui.config.airclip_device_name,
                                        &ctx.ui.config.borderless_security_key,
                                        ctx.ui.config.borderless_remote_edge,
                                        ctx.ui.config.borderless_wrap_mouse,
                                    );
                                    let _ = config::save_config(&ctx.ui.config);
                                    ctx.ui.borderless_status = Some((format!("Key updated: {norm}"), 1));
                                }
                            }
                        }
                        ctx.suppress_next_char = true;
                        pasted = true;
                    }
                });
                if pasted {
                    return LRESULT(0);
                }
            }

            let mut handled = false;
            with_ctx(|ctx| {
                let (h, eff) = ctx.ui.on_key_down(vk, ctrl, alt, shift, win);
                if h || !eff.is_empty() {
                    apply_effects(ctx, eff);
                    sync_timers(ctx);
                }
                if h {
                    ctx.suppress_next_char = true;
                    handled = true;
                }
            });
            if handled || (msg == WM_SYSKEYDOWN && matches!(vk, 0x12 | 0x79 | 0x20)) {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SYSKEYUP => {
            let vk = (wparam.0 & 0xFF) as u32;
            if matches!(vk, 0x12 | 0x79 | 0x20) {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CHAR => {
            let mut skip = false;
            with_ctx(|ctx| {
                if ctx.suppress_next_char {
                    ctx.suppress_next_char = false;
                    skip = true;
                }
            });
            if skip {
                return LRESULT(0);
            }
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                if ch == '\x03' {
                    // Ctrl+C: Copy current focused field buffer to Windows Clipboard
                    let mut to_copy = None;
                    with_ctx(|ctx| {
                        to_copy = ctx.ui.current_focused_field_text();
                    });
                    if let Some(txt) = to_copy {
                        if !txt.is_empty() {
                            let _ = tools::write_clipboard_text(hwnd, &txt);
                        }
                    }
                } else {
                    with_ctx(|ctx| {
                        let eff = ctx.ui.on_char(ch);
                        apply_effects(ctx, eff);
                    });
                }
            }
            LRESULT(0)
        }
        WM_APP_MEDIA => {
            with_ctx(|ctx| {
                let next_info = ctx.media_ctrl.latest.lock().ok().map(|mut m| {
                    let mut info = m.clone();
                    // Consume raw bytes immediately so `latest` holds ZERO compressed image RAM!
                    info.thumbnail_bytes = m.thumbnail_bytes.take();
                    info
                });
                if let Some(info) = next_info {
                    if !info.has_session {
                        ctx.ui.art = None;
                        ctx.ui.art_id = 0;
                    }
                    ctx.ui.on_media_update(info);
                    sync_lyrics_request(ctx);
                    sync_timers(ctx);
                }
            });
            LRESULT(0)
        }
        WM_APP_LYRICS => {
            with_ctx(|ctx| {
                let data = ctx.lyrics_ctrl.latest.lock().ok().map(|lyr| lyr.clone());
                if let Some(data) = data {
                    ctx.ui.on_lyrics_update(data);
                    sync_timers(ctx);
                }
            });
            LRESULT(0)
        }
        WM_APP_VOLUME => {
            let silent_sync = wparam.0 != 0;
            with_ctx(|ctx| {
                if let Ok(v) = ctx.volume_latest.lock() {
                    let vol = *v;
                    drop(v);
                    if silent_sync {
                        ctx.ui.volume = vol;
                        ctx.ui.dirty = true;
                    } else {
                        ctx.ui.on_volume_external(vol);
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_AUDIO_DEVICES => {
            with_ctx(|ctx| {
                if let Ok(devs) = ctx.audio_devices_latest.lock() {
                    let new_default = devs
                        .iter()
                        .find(|d| d.is_default)
                        .map(|d| d.name.clone());
                    ctx.ui.audio_devices = devs.clone();
                    if let Some(ref dev_name) = new_default {
                        if let Some(ref prev) = ctx.last_default_audio_name {
                            if prev != dev_name {
                                let tr = core::i18n::tr(core::i18n::Lang::from_code(
                                    &ctx.ui.config.language,
                                ));
                                ctx.ui.push_device_banner(
                                    "Quanamic",
                                    tr.dev_audio_connected,
                                    dev_name,
                                    "#38bdf8",
                                );
                                sounds::play_system_sound(SystemSound::Connect);
                            }
                        }
                        ctx.last_default_audio_name = Some(dev_name.clone());
                    }
                    if ctx.ui.settings_open
                        || ctx.ui.config.borderless_audio_speaker
                        || ctx.ui.config.borderless_audio_mic
                    {
                        let spk = ctx.ui.config.borderless_audio_speaker;
                        let mic = ctx.ui.config.borderless_audio_mic;
                        let next_diag =
                            services::borderless_audio::inspect_and_prepare_local_audio(
                                spk, mic, false,
                            );
                        let diag_changed = ctx.ui.borderless_audio_diag != next_diag;
                        ctx.ui.borderless_audio_diag = next_diag;
                        if diag_changed && ctx.ui.config.borderless_enabled && (spk || mic) {
                            ctx.borderless_ctrl.set_audio_bridge(spk, mic);
                        }
                    }
                    ctx.ui.dirty = true;
                }
            });
            LRESULT(0)
        }
        WM_APP_NOTIFICATION => {
            with_ctx(|ctx| {
                let banner = ctx
                    .notif_ctrl
                    .latest
                    .lock()
                    .ok()
                    .and_then(|mut g| g.take());
                if let Some(b) = banner {
                    ctx.ui.on_notification(b);
                }
            });
            LRESULT(0)
        }
        WM_APP_STATS => {
            with_ctx(|ctx| {
                if let Ok(s) = ctx.sys_ctrl.latest.lock() {
                    ctx.ui.stats = s.clone();
                    ctx.ui.dirty = true;
                }
            });
            LRESULT(0)
        }
        WM_APP_CLEANER => {
            with_ctx(|ctx| {
                let snap = ctx.cleaner_ctrl.snapshot();
                let just_boosted = !snap.boosting && ctx.ui.cleaner.snapshot.boosting;
                ctx.ui.cleaner.sync_snapshot(snap);
                if just_boosted {
                    ctx.sys_ctrl.trigger_refresh();
                }
                ctx.ui.dirty = true;
            });
            LRESULT(0)
        }
        WM_APP_WEATHER => {
            with_ctx(|ctx| {
                if let Ok(w) = ctx.weather_ctrl.latest.lock() {
                    ctx.ui.weather = w.clone();
                    ctx.ui.dirty = true;
                }
                // Reclaim transient WinHTTP TLS pages immediately after weather fetch!
                perf::trim_process_working_set();
            });
            LRESULT(0)
        }
        WM_APP_FONT => {
            with_ctx(|ctx| {
                let st = ctx.font_ctrl.state.lock().ok().map(|s| s.clone());
                if let Some(st) = st {
                    ctx.ui.font_downloading = st.downloading_id;
                    if let Some(done_id) = st.completed_id {
                        ctx.pending_font_reload = true;
                        ctx.ui.config.font_family = done_id;
                        ctx.ui.font_failed = None;
                        let _ = config::save_config(&ctx.ui.config);
                    } else if let Some(fail_id) = st.failed_id {
                        ctx.ui.font_failed = Some(fail_id);
                    }
                    ctx.ui.dirty = true;
                }
                perf::trim_process_working_set();
            });
            LRESULT(0)
        }
        WM_DROPFILES_MSG => {
            let paths = tools::extract_dropped_paths(windows::Win32::UI::Shell::HDROP(
                wparam.0 as *mut _,
            ));
            if !paths.is_empty() {
                sounds::play_system_sound(SystemSound::Drop);
            }
            with_ctx(|ctx| {
                ctx.ui.on_files_dropped(paths);
                if ctx.ui.airclip_running {
                    let shelf_paths: Vec<String> =
                        ctx.ui.shelf.items.iter().map(|i| i.path.clone()).collect();
                    ctx.airclip_ctrl.sync_shelf_files(&shelf_paths);
                }
            });
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE_MSG => {
            let files = tools::read_clipboard_files();
            if !files.is_empty() {
                with_ctx(|ctx| {
                    for f in files {
                        ctx.ui.shelf.add_path(f);
                    }
                    if ctx.ui.airclip_running {
                        let shelf_paths: Vec<String> =
                            ctx.ui.shelf.items.iter().map(|i| i.path.clone()).collect();
                        ctx.airclip_ctrl.sync_shelf_files(&shelf_paths);
                    }
                    ctx.ui.dirty = true;
                });
            } else if let Some(text) = tools::read_clipboard_text() {
                with_ctx(|ctx| {
                    ctx.airclip_ctrl.update_pc_clipboard(&text);
                    if ctx.ui.config.airclip_auto_clip_sync
                        && ctx.airclip_ctrl.should_auto_sync_clipboard(&text)
                    {
                        for peer in ctx.airclip_ctrl.nearby_peers() {
                            if peer.trusted {
                                ctx.airclip_ctrl.send_clipboard_to_peer(
                                    peer,
                                    text.clone(),
                                    true,
                                    ctx.hwnd,
                                    WM_APP_AIRCLIP,
                                );
                            }
                        }
                    }
                    if ctx.ui.config.borderless_enabled
                        && ctx.ui.config.borderless_share_clipboard
                        && ctx.borderless_ctrl.should_sync_clipboard(&text)
                    {
                        ctx.borderless_ctrl.send_clipboard(&text);
                    }
                    ctx.ui.on_clipboard_text(text);
                });
            }
            LRESULT(0)
        }
        WM_APP_BORDERLESS => {
            with_ctx(|ctx| {
                let events = ctx.borderless_ctrl.take_events();
                for ev in events {
                    match ev {
                        BorderlessEvent::PeersUpdated(peers) => {
                            ctx.ui.borderless_peers = peers;
                            ctx.ui.dirty = true;
                        }
                        BorderlessEvent::PeerConnected {
                            peer_name,
                            peer_ip,
                            peer_port,
                        } => {
                            let saved_host =
                                if peer_port == services::borderless::BORDERLESS_TCP_PORT {
                                    peer_ip.clone()
                                } else {
                                    format!("{peer_ip}:{peer_port}")
                                };
                            if ctx.ui.config.borderless_last_peer != saved_host {
                                ctx.ui.config.borderless_last_peer = saved_host.clone();
                                ctx.borderless_ctrl.set_last_peer(&saved_host);
                                let _ = config::save_config(&ctx.ui.config);
                            }
                            if ctx.ui.borderless_host_draft.is_empty() {
                                ctx.ui.borderless_host_draft = saved_host;
                            }
                            ctx.ui.borderless_status =
                                Some((format!("Connected: {peer_name} ({peer_ip})"), 1));
                            ctx.ui.push_device_banner(
                                "Borderless",
                                &format!("Connected: {peer_name}"),
                                &peer_ip,
                                "#38bdf8",
                            );
                            ctx.ui.dirty = true;
                            sounds::play_system_sound(SystemSound::Connect);
                        }
                        BorderlessEvent::PeerDisconnected { peer_name, reason } => {
                            ctx.ui.borderless_active_remote = None;
                            ctx.ui.borderless_peer_mic_live = false;
                            ctx.ui.borderless_peer_spk_live = false;
                            ctx.ui.borderless_voice_recording = false;
                            ctx.ui.borderless_peer_audio_note.clear();
                            ctx.ui.borderless_status =
                                Some((format!("{peer_name}: {reason}"), 0));
                            ctx.ui.push_device_banner(
                                "Borderless",
                                &peer_name,
                                &reason,
                                "#94a3b8",
                            );
                            ctx.ui.dirty = true;
                        }
                        BorderlessEvent::ControlChanged { remote_peer_name } => {
                            ctx.ui.borderless_active_remote = remote_peer_name.clone();
                            if let Some(ref name) = remote_peer_name {
                                ctx.ui.borderless_status = Some((
                                    format!("Controlling {name} (Ctrl+Alt+Home to return)"),
                                    1,
                                ));
                                ctx.ui.push_device_banner(
                                    "Borderless",
                                    &format!("-> {name}"),
                                    "Ctrl+Alt+Home to return",
                                    "#34d399",
                                );
                            } else {
                                ctx.ui.borderless_status = None;
                            }
                            ctx.ui.dirty = true;
                        }
                        BorderlessEvent::LayoutSynced {
                            remote_edge,
                            wrap_mouse,
                        } => {
                            let edge_clamped = remote_edge.min(3);
                            if ctx.ui.config.borderless_remote_edge != edge_clamped
                                || ctx.ui.config.borderless_wrap_mouse != wrap_mouse
                            {
                                ctx.ui.config.borderless_remote_edge = edge_clamped;
                                ctx.ui.config.borderless_wrap_mouse = wrap_mouse;
                                let _ = config::save_config(&ctx.ui.config);
                                ctx.ui.dirty = true;
                            }
                        }
                        BorderlessEvent::ClipboardReceived { text, peer_name } => {
                            ctx.airclip_ctrl.mark_external_clipboard_received(&text);
                            ctx.borderless_ctrl.mark_clipboard_received(&text);
                            let _ = tools::write_clipboard_text(ctx.hwnd, &text);
                            ctx.airclip_ctrl.update_pc_clipboard(&text);
                            let preview: String = text.replace('\n', " ").chars().take(44).collect();
                            ctx.ui.on_clipboard_text(text);
                            ctx.ui.push_device_banner(
                                "Borderless",
                                &format!("{peer_name} -> Clipboard"),
                                &preview,
                                "#38bdf8",
                            );
                        }
                        BorderlessEvent::AudioStateChanged {
                            peer_mic_streaming,
                            peer_speaker_playing,
                            peer_note,
                        } => {
                            ctx.ui.borderless_peer_mic_live = peer_mic_streaming;
                            ctx.ui.borderless_peer_spk_live = peer_speaker_playing;
                            ctx.ui.borderless_peer_audio_note = peer_note;
                            ctx.ui.dirty = true;
                        }
                        BorderlessEvent::Error { message } => {
                            ctx.ui.borderless_status = Some((message.clone(), 2));
                            ctx.ui.push_device_banner(
                                "Borderless",
                                "KVM",
                                &message,
                                "#f87171",
                            );
                            ctx.ui.dirty = true;
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_AIRCLIP => {
            let mut urls_to_open: Vec<String> = Vec::new();
            with_ctx(|ctx| {
                let events = ctx.airclip_ctrl.take_events();
                let tr = core::i18n::tr(core::i18n::Lang::from_code(&ctx.ui.config.language));
                for ev in events {
                    match ev {
                        AirClipEvent::ClipboardPush { text, sender } => {
                            ctx.airclip_ctrl.mark_external_clipboard_received(&text);
                            ctx.borderless_ctrl.mark_clipboard_received(&text);
                            let _ = tools::write_clipboard_text(ctx.hwnd, &text);
                            ctx.airclip_ctrl.update_pc_clipboard(&text);
                            let preview: String = text.replace('\n', " ").chars().take(44).collect();
                            ctx.ui.on_clipboard_text(text);
                            ctx.ui.push_device_banner(
                                "AirClip",
                                &format!("{sender} -> PC"),
                                &preview,
                                "#34d399",
                            );
                            sounds::play_system_sound(SystemSound::Connect);
                        }
                        AirClipEvent::HandoffUrl { url, sender } => {
                            let preview: String = url.chars().take(48).collect();
                            ctx.ui.on_clipboard_text(url.clone());
                            ctx.ui.push_device_banner(
                                tr.airclip_handoff_title,
                                &format!("{sender} -> PC"),
                                &preview,
                                "#38bdf8",
                            );
                            sounds::play_system_sound(SystemSound::Connect);
                            urls_to_open.push(url);
                        }
                        AirClipEvent::FileReceived {
                            path,
                            file_name,
                            size_bytes,
                            sender,
                        } => {
                            ctx.ui.airclip_transfer = None;
                            ctx.ui.shelf.add_path(path.clone());
                            if ctx.ui.airclip_running {
                                let shelf_paths: Vec<String> =
                                    ctx.ui.shelf.items.iter().map(|i| i.path.clone()).collect();
                                ctx.airclip_ctrl.sync_shelf_files(&shelf_paths);
                            }
                            let _ = tools::write_clipboard_file_drop(ctx.hwnd, &path);
                            let sz = if size_bytes >= 1024 * 1024 {
                                format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0))
                            } else {
                                format!("{} KB", (size_bytes / 1024).max(1))
                            };
                            ctx.ui.push_device_banner(
                                "AirClip",
                                &format!("{sender} -> Shelf ({sz})"),
                                &file_name,
                                "#a78bfa",
                            );
                            sounds::play_system_sound(SystemSound::Drop);
                        }
                        AirClipEvent::PeersUpdated(peers) => {
                            ctx.ui.airclip_peers = peers;
                            ctx.ui.dirty = true;
                        }
                        AirClipEvent::IncomingOffer(info) => {
                            ctx.ui.airclip_offer = Some(info);
                            ctx.ui.dirty = true;
                            sounds::play_system_sound(SystemSound::Connect);
                        }
                        AirClipEvent::OfferExpired { offer_id } => {
                            if ctx
                                .ui
                                .airclip_offer
                                .as_ref()
                                .map(|o| o.offer_id == offer_id)
                                .unwrap_or(false)
                            {
                                ctx.ui.airclip_offer = None;
                                ctx.ui.dirty = true;
                            }
                        }
                        AirClipEvent::TransferProgress(prog) => {
                            ctx.ui.airclip_transfer = Some(prog);
                            ctx.ui.dirty = true;
                        }
                        AirClipEvent::TransferDone {
                            peer_name,
                            summary,
                            outgoing,
                        } => {
                            ctx.ui.airclip_transfer = None;
                            let dir = if outgoing {
                                format!("PC -> {peer_name}")
                            } else {
                                format!("{peer_name} -> PC")
                            };
                            ctx.ui
                                .push_device_banner("AirClip", &dir, &summary, "#34d399");
                            sounds::play_system_sound(SystemSound::Drop);
                        }
                        AirClipEvent::TransferError { peer_name, message } => {
                            ctx.ui.airclip_transfer = None;
                            ctx.ui.push_device_banner(
                                "AirClip",
                                &peer_name,
                                &message,
                                "#f87171",
                            );
                        }
                        AirClipEvent::PeerTrusted(tp) => {
                            if let Some(ex) = ctx
                                .ui
                                .config
                                .airclip_trusted_peers
                                .iter_mut()
                                .find(|x| x.device_id == tp.device_id)
                            {
                                ex.name = tp.name;
                                ex.token = tp.token;
                            } else {
                                ctx.ui.config.airclip_trusted_peers.push(tp);
                                if ctx.ui.config.airclip_trusted_peers.len() > 24 {
                                    ctx.ui.config.airclip_trusted_peers.remove(0);
                                }
                            }
                            let _ = config::save_config(&ctx.ui.config);
                        }
                    }
                }
            });
            for url in urls_to_open {
                let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
                unsafe {
                    let _ = windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        windows::core::w!("open"),
                        windows::core::PCWSTR(wide.as_ptr()),
                        None,
                        None,
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
            }
            LRESULT(0)
        }
        WM_APP_OCR => {
            with_ctx(|ctx| {
                ctx.ui.ocr_stage = 0;
                let res = ctx.ocr_result.lock().ok().and_then(|mut g| g.take());
                if let Some(outcome) = res {
                    match outcome {
                        Ok(text) if !text.is_empty() => {
                            let _ = tools::write_clipboard_text(ctx.hwnd, &text);
                            ctx.airclip_ctrl.update_pc_clipboard(&text);
                            let preview: String = text.replace('\n', " ").chars().take(48).collect();
                            ctx.ui.on_clipboard_text(text);
                            ctx.ui.push_device_banner("Screen OCR", "Copied Text", &preview, "#38bdf8");
                            sounds::play_system_sound(SystemSound::Pick);
                        }
                        Ok(_) => {
                            ctx.ui.push_device_banner("Screen OCR", "No text detected", "Try a larger clear region", "#94a3b8");
                        }
                        Err(e) => {
                            ctx.ui.push_device_banner("Screen OCR", "OCR Error", &e, "#f87171");
                        }
                    }
                }
                ctx.ui.dirty = true;
                perf::trim_process_working_set();
            });
            LRESULT(0)
        }
        WM_APP_QR_SCAN => {
            with_ctx(|ctx| {
                ctx.ui.qr_scan_active = false;
                let tr = core::i18n::tr(core::i18n::Lang::from_code(&ctx.ui.config.language));
                let res = ctx.qr_scan_result.lock().ok().and_then(|mut g| g.take());
                if let Some(outcome) = res {
                    match outcome {
                        Ok(text) if !text.is_empty() => {
                            let _ = tools::write_clipboard_text(ctx.hwnd, &text);
                            ctx.airclip_ctrl.update_pc_clipboard(&text);
                            let preview: String = text.replace('\n', " ").chars().take(48).collect();
                            ctx.ui.on_clipboard_text(text);
                            ctx.ui.push_device_banner("QR Scanner", tr.qr_scan_done, &preview, "#34d399");
                            sounds::play_system_sound(SystemSound::Pick);
                        }
                        _ => {
                            ctx.ui.push_device_banner("QR Scanner", tr.qr_scan_fail, "QR V1-V10", "#f87171");
                        }
                    }
                }
                ctx.ui.dirty = true;
                perf::trim_process_working_set();
            });
            LRESULT(0)
        }
        WM_APP_NET_PING => {
            with_ctx(|ctx| {
                let tr = core::i18n::tr(core::i18n::Lang::from_code(&ctx.ui.config.language));
                if let Some((_flushed, ping_opt)) =
                    ctx.dns_ping_result.lock().ok().and_then(|mut g| g.take())
                {
                    let sub = match ping_opt {
                        Some(ms) => format!("1.1.1.1 · Ping {ms} ms"),
                        None => "Offline / Firewall".to_string(),
                    };
                    ctx.ui.push_device_banner("Network", tr.flush_dns_done, &sub, "#34d399");
                    sounds::play_system_sound(SystemSound::Connect);
                    ctx.ui.dirty = true;
                }
            });
            LRESULT(0)
        }
        services::power_suite::WM_HOTKEY_MSG => {
            if wparam.0 as i32 == services::power_suite::HOTKEY_QUICK_CMD_ID {
                with_ctx(|ctx| {
                    let next_open = !ctx.ui.quick_cmd_open;
                    if next_open {
                        ctx.suppress_next_char = false;
                        if ctx.hidden_by_fullscreen {
                            ctx.hidden_by_fullscreen = false;
                        }
                        if !ctx.visible {
                            ctx.visible = true;
                        }
                        if ctx.click_through {
                            ctx.click_through = false;
                            set_click_through(ctx.hwnd, false);
                        }
                        unsafe {
                            let _ = ShowWindow(ctx.hwnd, SW_SHOWNOACTIVATE);
                            let _ = SetWindowPos(
                                ctx.hwnd,
                                HWND_TOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                        }
                    }
                    let mut effects = Vec::new();
                    ctx.ui.toggle_quick_command_bar(next_open, &mut effects);
                    apply_effects(ctx, effects);
                    sync_timers(ctx);
                });
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wparam.0 == PBT_APMPOWERSTATUSCHANGE as usize {
                with_ctx(|ctx| {
                    let prev_charging = ctx.ui.stats.is_charging;
                    let prev_has_bat = ctx.ui.stats.has_battery;
                    let (has_battery, battery_percent, is_charging) = system::read_power();
                    if prev_has_bat && has_battery && prev_charging != is_charging {
                        let tr = core::i18n::tr(core::i18n::Lang::from_code(
                            &ctx.ui.config.language,
                        ));
                        let (title, color) = if is_charging {
                            (tr.dev_charging, "#34d399")
                        } else {
                            (tr.dev_unplugged, "#fbbf24")
                        };
                        ctx.ui.push_device_banner(
                            "Quanamic",
                            title,
                            &format!("{battery_percent}%"),
                            color,
                        );
                        if is_charging {
                            sounds::play_system_sound(SystemSound::Charge);
                        }
                    }
                    if has_battery && !is_charging && battery_percent <= 20 && !ctx.low_battery_warned {
                        ctx.low_battery_warned = true;
                        let tr = core::i18n::tr(core::i18n::Lang::from_code(
                            &ctx.ui.config.language,
                        ));
                        ctx.ui.push_device_banner(
                            "Quanamic",
                            tr.dev_low_battery,
                            &format!("{battery_percent}%"),
                            "#f87171",
                        );
                    } else if is_charging || battery_percent > 25 {
                        ctx.low_battery_warned = false;
                    }
                    if ctx.ui.config.show_battery
                        && (ctx.ui.stats.has_battery != has_battery
                            || ctx.ui.stats.battery_percent != battery_percent
                            || ctx.ui.stats.is_charging != is_charging)
                    {
                        ctx.ui.stats.has_battery = has_battery;
                        ctx.ui.stats.battery_percent = battery_percent;
                        ctx.ui.stats.is_charging = is_charging;
                        ctx.ui.dirty = true;
                    }
                });
            }
            LRESULT(1)
        }
        WM_TIMER => {
            with_ctx(|ctx| {
                if wparam.0 == TIMER_CLOCK_ID {
                    // Re-arm for exact next minute boundary (:00) — only 1 wake/min!
                    let _ = SetTimer(ctx.hwnd, TIMER_CLOCK_ID, ms_until_next_minute(), None);
                    ctx.ui.dirty = true;
                } else if wparam.0 == TIMER_STUDIO_HW_ID {
                    if ctx.ui.show_studio() {
                        ctx.ui.hardware = ctx.perf.profile(&ctx.ui.config);
                        ctx.ui.dirty = true;
                    } else {
                        sync_timers(ctx);
                    }
                } else if wparam.0 == TIMER_STARTUP_TRIM_ID {
                    let _ = KillTimer(ctx.hwnd, TIMER_STARTUP_TRIM_ID);
                    ctx.pending_gpu_trim = true;
                    perf::trim_process_working_set();
                    ctx.ui.hardware.app_ram_mb = perf::read_app_ram_mb();
                } else if wparam.0 == TIMER_RAM_TRIM_ID {
                    // Release transient buffers when Studio is closed & compact working set
                    if !ctx.ui.settings_open {
                        ctx.cleaner_ctrl.release_transient_buffers();
                        ctx.ui.cleaner.snapshot.processes.clear();
                        ctx.ui.cleaner.snapshot.processes.shrink_to_fit();
                        ctx.ui.cleaner.snapshot.startups.clear();
                        ctx.ui.cleaner.snapshot.startups.shrink_to_fit();
                        ctx.ui.cleaner.snapshot.installed_apps.clear();
                        ctx.ui.cleaner.snapshot.installed_apps.shrink_to_fit();
                        for r in &mut ctx.ui.cleaner.snapshot.scan_results {
                            r.files.clear();
                            r.files.shrink_to_fit();
                        }
                    }
                    if !ctx.ui.expanded
                        && !ctx.ui.quick_cmd_open
                        && ctx.ui.config.memory_mode != "performance"
                    {
                        if !ctx.ui.media.is_playing {
                            ctx.pending_gpu_trim = true;
                        } else {
                            perf::trim_process_working_set();
                        }
                    }
                } else if wparam.0 == TIMER_WEATHER_ID {
                    if ctx.ui.config.show_weather {
                        ctx.weather_ctrl.trigger_fetch();
                        let _ = SetTimer(ctx.hwnd, TIMER_WEATHER_ID, 30 * 60 * 1000, None);
                    }
                } else if wparam.0 == TIMER_TOPMOST_ID
                    && ctx.visible
                    && !ctx.hidden_by_fullscreen
                    && ctx.ui.expand_up
                    && !ctx.drag.active
                {
                    let _ = SetWindowPos(
                        ctx.hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                } else if wparam.0 == TIMER_FULLSCREEN_ID {
                    check_fullscreen_state(ctx);
                } else if wparam.0 == TIMER_COLOR_PICKER_ID {
                    if !ctx.ui.color_picker_active {
                        ctx.picker_hold_start = None;
                        ctx.ui.color_pick_hold_progress = 0.0;
                        let _ = KillTimer(ctx.hwnd, TIMER_COLOR_PICKER_ID);
                    } else {
                        let esc_down = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                        let lbtn_down = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
                        if esc_down {
                            ctx.ui.color_picker_active = false;
                            ctx.ui.color_sample = None;
                            ctx.ui.color_pick_hold_progress = 0.0;
                            ctx.picker_hold_start = None;
                            ctx.ui.dirty = true;
                            let _ = KillTimer(ctx.hwnd, TIMER_COLOR_PICKER_ID);
                        } else if ctx.picker_wait_release {
                            if !lbtn_down {
                                ctx.picker_wait_release = false;
                            }
                            if let Some(sample) = tools::sample_screen_color_at_cursor() {
                                ctx.ui.color_sample = Some(sample);
                                ctx.ui.dirty = true;
                            }
                        } else if lbtn_down && !ctx.ui.hovered {
                            let start = *ctx.picker_hold_start.get_or_insert_with(Instant::now);
                            let held_s = start.elapsed().as_secs_f32();
                            let prog = (held_s / 0.50).clamp(0.0, 1.0);
                            ctx.ui.color_pick_hold_progress = prog;
                            if let Some(sample) = tools::sample_screen_color_at_cursor() {
                                if held_s >= 0.50 {
                                    let _ = tools::write_clipboard_text(ctx.hwnd, &sample.hex);
                                    ctx.ui.on_clipboard_text(sample.hex.clone());
                                    sounds::play_system_sound(SystemSound::Pick);
                                    ctx.ui.color_picker_active = false;
                                    ctx.ui.color_sample = None;
                                    ctx.ui.color_pick_hold_progress = 0.0;
                                    ctx.picker_hold_start = None;
                                    let _ = KillTimer(ctx.hwnd, TIMER_COLOR_PICKER_ID);
                                } else {
                                    ctx.ui.color_sample = Some(sample);
                                }
                            }
                            ctx.ui.dirty = true;
                        } else {
                            if ctx.picker_hold_start.is_some() || ctx.ui.color_pick_hold_progress > 0.0 {
                                ctx.picker_hold_start = None;
                                ctx.ui.color_pick_hold_progress = 0.0;
                                ctx.ui.dirty = true;
                            }
                            if let Some(sample) = tools::sample_screen_color_at_cursor() {
                                ctx.ui.color_sample = Some(sample);
                                ctx.ui.dirty = true;
                            }
                        }
                    }
                } else if wparam.0 == TIMER_FALLBACK_HIT_ID {
                    if services::borderless::is_capturing_remote() {
                        set_hover_guard_ms(ctx, 350);
                    } else {
                        // Hybrid in-game / Admin-window hover guard:
                        // If WM_INPUT is actively delivering events (normal desktop), stay relaxed at 120ms.
                        // If WM_INPUT is blocked by a game (exclusive Raw Input / anti-cheat / Admin UIPI),
                        // GetCursorPos still works -> boost to 16ms (60Hz) for crisp in-game hover!
                        let raw_silent = ctx.last_raw_input_at.elapsed().as_millis() >= 150;
                        if raw_silent || ctx.cursor_in_halo || ctx.ui.hovered {
                            let moved = evaluate_hover_from_cursor(ctx, true);
                            if raw_silent && (moved || ctx.cursor_in_halo || ctx.ui.hovered) {
                                set_hover_guard_ms(ctx, 16);
                            } else {
                                set_hover_guard_ms(ctx, 350);
                            }
                        } else {
                            set_hover_guard_ms(ctx, 350);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_RBUTTONUP {
                // CRITICAL: Drop APP_CTX borrow BEFORE TrackPopupMenu enters its blocking modal loop!
                let lang = with_ctx(|ctx| i18n::Lang::from_code(&ctx.ui.config.language));
                if let Some(lang) = lang {
                    tray::show_context_menu(hwnd, lang);
                }
            } else if event == WM_LBUTTONUP {
                with_ctx(|ctx| {
                    if !ctx.visible || ctx.hidden_by_fullscreen {
                        let _ = ShowWindow(ctx.hwnd, SW_SHOWNOACTIVATE);
                        ctx.visible = true;
                        ctx.hidden_by_fullscreen = false;
                    }
                    ctx.ui.expanded = !ctx.ui.expanded;
                    if !ctx.ui.expanded {
                        ctx.ui.settings_open = false;
                        ctx.ui.audio_picker_open = false;
                    }
                    ctx.ui.dirty = true;
                    sync_timers(ctx);
                });
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = (wparam.0 & 0xFFFF) as u32;
            match cmd {
                CMD_TOGGLE_VISIBLE => {
                    with_ctx(|ctx| {
                        ctx.visible = !ctx.visible;
                        ctx.hidden_by_fullscreen = false;
                        let _ = ShowWindow(
                            ctx.hwnd,
                            if ctx.visible {
                                SW_SHOWNOACTIVATE
                            } else {
                                SW_HIDE
                            },
                        );
                        ctx.ui.dirty = true;
                        sync_timers(ctx);
                    });
                }
                CMD_OPEN_STUDIO => {
                    with_ctx(|ctx| {
                        if !ctx.visible || ctx.hidden_by_fullscreen {
                            let _ = ShowWindow(ctx.hwnd, SW_SHOWNOACTIVATE);
                            ctx.visible = true;
                            ctx.hidden_by_fullscreen = false;
                        }
                        ctx.ui.expanded = true;
                        ctx.ui.settings_open = true;
                        ctx.ui.audio_picker_open = false;
                        ctx.ui.hardware = ctx.perf.profile(&ctx.ui.config);
                        ctx.ui.dirty = true;
                        sync_timers(ctx);
                    });
                }
                CMD_OPEN_CLEANER => {
                    with_ctx(|ctx| {
                        if !ctx.visible || ctx.hidden_by_fullscreen {
                            let _ = ShowWindow(ctx.hwnd, SW_SHOWNOACTIVATE);
                            ctx.visible = true;
                            ctx.hidden_by_fullscreen = false;
                        }
                        ctx.ui.expanded = true;
                        ctx.ui.settings_open = true;
                        ctx.ui.audio_picker_open = false;
                        ctx.ui.studio_tab = StudioTab::Cleaner;
                        ctx.ui.scroll_y = 0.0;
                        ctx.ui.hardware = ctx.perf.profile(&ctx.ui.config);
                        ctx.ui.dirty = true;
                        sync_timers(ctx);
                    });
                }
                CMD_QUIT => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with_ctx(|ctx| {
                if ctx.drag.armed {
                    let was_dragging = ctx.drag.active;
                    ctx.drag = DragState::default();
                    if was_dragging {
                        finalize_drag_drop(ctx);
                    }
                }
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            with_ctx(|ctx| {
                if !ctx.drag.active {
                    let (_, _, expand_up, align, rect, actual_dpi) =
                        position_window(ctx.hwnd, &ctx.ui.config, ctx.dpi);
                    ctx.dpi = actual_dpi;
                    ctx.win_rect = rect;
                    ctx.ui.set_anchor(expand_up, align);
                    ctx.ui.dirty = true;
                    refresh_monitor_hz(ctx);
                    sync_timers(ctx);
                }
            });
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as f32;
            if new_dpi >= 72.0 {
                with_ctx(|ctx| {
                    if ctx.drag.armed || ctx.drag.active {
                        // Never teleport or ping-pong DPI mid-drag; finalize_drag_drop applies target DPI on drop
                        return;
                    }
                    ctx.dpi = new_dpi;
                    let (_, _, expand_up, align, rect, actual_dpi) =
                        position_window(ctx.hwnd, &ctx.ui.config, new_dpi);
                    ctx.dpi = actual_dpi;
                    ctx.win_rect = rect;
                    ctx.ui.set_anchor(expand_up, align);
                    ctx.ui.dirty = true;
                    refresh_monitor_hz(ctx);
                    sync_timers(ctx);
                });
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = services::power_suite::register_quick_hotkey(hwnd, false, 0, 0, false);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = OleInitialize(None);
    }

    let mut initial_cfg = config::load_config();
    initial_cfg.start_with_windows = system::is_start_with_windows();
    let mut perf_state = PerfState::new(&initial_cfg);

    let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let class_name = w!("QuanamicNativeIsland");

    unsafe {
        // MAKEINTRESOURCEW(1) intentionally passes integer resource ID 1 as a PCWSTR pointer
        #[allow(clippy::manual_dangling_ptr)]
        let app_icon = LoadIconW(hinstance, PCWSTR(1usize as *const u16)).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hIcon: app_icon,
            hIconSm: app_icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    }

    let ex_style =
        WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_ACCEPTFILES;
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class_name,
            PCWSTR(w!("Quanamic").as_ptr()),
            WS_POPUP,
            0,
            0,
            CANVAS_W as i32,
            CANVAS_H as i32,
            None,
            None,
            hinstance,
            None,
        )
        .expect("Failed to create Dynamic Rust native window")
    };

    let dpi = unsafe {
        let d = GetDpiForWindow(hwnd);
        if d > 0 { d as f32 } else { 96.0 }
    };

    apply_ghost_mode(hwnd, initial_cfg.ghost_mode);
    unsafe {
        let use_host_backdrop = BOOL(1);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            &use_host_backdrop as *const _ as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }

    let (phys_w, phys_h, init_expand_up, init_align, init_rect, actual_dpi) =
        position_window(hwnd, &initial_cfg, dpi);
    let init_hz = perf::detect_monitor_refresh_hz_for_window(hwnd);
    if init_hz != perf_state.detected_refresh_hz {
        perf_state.detected_refresh_hz = init_hz;
        perf_state.update_from_config(&initial_cfg);
    }
    let hw_profile = perf_state.profile(&initial_cfg);
    let mut renderer = NativeRenderer::new(hwnd, phys_w, phys_h, actual_dpi)
        .expect("Failed to initialize Direct2D/DirectComposition GPU renderer");

    // Register Raw Input mouse sink -> ultra-low-latency desktop hover (hybrid watchdog handles games/Admin apps)
    unsafe {
        let rid = RAWINPUTDEVICE {
            usUsagePage: 0x01, // HID_USAGE_PAGE_GENERIC
            usUsage: 0x02,     // HID_USAGE_GENERIC_MOUSE
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        let rid_kbd = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06, // Generic Keyboard (for 0%-CPU Caps Lock HUD)
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        let _ = RegisterRawInputDevices(
            &[rid, rid_kbd],
            std::mem::size_of::<RAWINPUTDEVICE>() as u32,
        );
    }

    // Event-driven foreground window hook (<1ms fullscreen auto-hide & taskbar topmost!)
    let fg_hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };

    // Start background native services (NON-BLOCKING startup — zero duplicate sync Core Audio calls!)
    let hwnd_raw = hwnd.0 as isize;
    let media_ctrl = media::start_media_service(hwnd_raw, WM_APP_MEDIA);
    let lyrics_ctrl = lyrics::start_lyrics_service(hwnd_raw, WM_APP_LYRICS);
    let notif_ctrl = notifications::start_notification_service(
        hwnd_raw,
        WM_APP_NOTIFICATION,
        initial_cfg.show_notifications,
    );
    let sys_ctrl = system::start_system_monitor(
        hwnd_raw,
        WM_APP_STATS,
        initial_cfg.show_sys_stats,
        initial_cfg.show_battery,
        initial_cfg.show_privacy_dots,
        initial_cfg.show_net_speed,
    );
    let volume_latest = Arc::new(Mutex::new(VolumeState::default()));
    let audio_devices_latest = Arc::new(Mutex::new(Vec::<AudioDevice>::new()));
    audio::start_volume_monitor(
        hwnd_raw,
        WM_APP_VOLUME,
        WM_APP_AUDIO_DEVICES,
        volume_latest.clone(),
        audio_devices_latest.clone(),
    );

    let cleaner_ctrl = CleanerController::new(hwnd_raw, WM_APP_CLEANER);
    let weather_ctrl = weather::start_weather_service(
        hwnd_raw,
        WM_APP_WEATHER,
        initial_cfg.show_weather,
    );
    let font_ctrl = FontController::new(hwnd_raw, WM_APP_FONT);
    let mut ui_state = UiState::new(initial_cfg.clone(), hw_profile, cleaner_ctrl.snapshot());
    ui_state.brightness_level = services::power_suite::query_monitor_brightness(hwnd);
    // Lazy Shell/WIC icon load: extract only `show_on_bar` icons at boot so heavy Windows Shell COM DLLs stay unloaded!
    sync_quick_app_icons(&mut ui_state, true);
    ui_state.set_anchor(init_expand_up, init_align);
    let (hk_ok, active_mods, active_vk) = services::power_suite::register_quick_hotkey(
        hwnd,
        initial_cfg.enable_quick_cmd_hotkey,
        initial_cfg.quick_cmd_mods,
        initial_cfg.quick_cmd_vk,
        true,
    );
    ui_state.quick_hotkey_ok = hk_ok;
    if ui_state.config.quick_cmd_mods != active_mods || ui_state.config.quick_cmd_vk != active_vk {
        ui_state.config.quick_cmd_mods = active_mods;
        ui_state.config.quick_cmd_vk = active_vk;
    }
    let tray_icon = TrayIcon::new(hwnd, WM_APP_TRAY);
    tools::enable_file_drop(hwnd);
    tools::register_clipboard_listener(hwnd);

    unsafe {
        let _ = SetTimer(hwnd, TIMER_STARTUP_TRIM_ID, 1_500, None);
        // Gentle 20s idle working-set & COM/heap compaction (-> ~1.5-3 MB / 0.0% RAM in Task Manager!)
        let _ = SetTimer(hwnd, TIMER_RAM_TRIM_ID, 20_000, None);
        // Initial weather fetch after 1.2s, then every 30 minutes via short-lived worker
        if initial_cfg.show_weather {
            let _ = SetTimer(hwnd, TIMER_WEATHER_ID, 1_200, None);
        }
    }

    let airclip_ctrl = AirClipController::new();
    airclip_ctrl.configure_identity(
        &initial_cfg.airclip_device_id,
        &initial_cfg.airclip_device_name,
        initial_cfg.airclip_discoverable,
        &initial_cfg.airclip_trusted_peers,
    );
    if initial_cfg.airclip_discoverable {
        airclip_ctrl.start_discovery(hwnd, WM_APP_AIRCLIP);
    }

    let borderless_ctrl = BorderlessController::new();
    borderless_ctrl.configure(
        &initial_cfg.airclip_device_id,
        &initial_cfg.airclip_device_name,
        &initial_cfg.borderless_security_key,
        initial_cfg.borderless_remote_edge,
        initial_cfg.borderless_wrap_mouse,
    );
    borderless_ctrl.set_last_peer(&initial_cfg.borderless_last_peer);
    borderless_ctrl.set_audio_bridge(
        initial_cfg.borderless_audio_speaker,
        initial_cfg.borderless_audio_mic,
    );
    if initial_cfg.borderless_audio_speaker || initial_cfg.borderless_audio_mic {
        ui_state.borderless_audio_diag =
            services::borderless_audio::inspect_and_prepare_local_audio(
                initial_cfg.borderless_audio_speaker,
                initial_cfg.borderless_audio_mic,
                true,
            );
    }
    if initial_cfg.borderless_enabled {
        let _ = borderless_ctrl.start(hwnd, WM_APP_BORDERLESS, true);
    }

    APP_CTX.with(|cell| {
        let mut ctx = AppContext {
            hwnd,
            dpi: actual_dpi,
            win_rect: init_rect,
            ui: ui_state,
            perf: perf_state,
            media_ctrl,
            lyrics_ctrl,
            notif_ctrl,
            sys_ctrl,
            cleaner_ctrl,
            weather_ctrl,
            font_ctrl,
            airclip_ctrl,
            borderless_ctrl,
            brightness_ctrl: services::power_suite::BrightnessController::new(),
            ocr_result: Arc::new(Mutex::new(None)),
            qr_scan_result: Arc::new(Mutex::new(None)),
            dns_ping_result: Arc::new(Mutex::new(None)),
            volume_latest,
            audio_devices_latest,
            drag: DragState::default(),
            last_capsule_click: None,
            click_through: true,
            cursor_in_halo: false,
            last_cursor_pt: None,
            last_hit_check: Instant::now() - std::time::Duration::from_secs(1),
            last_raw_input_at: Instant::now() - std::time::Duration::from_secs(1),
            hover_guard_ms: 0,
            studio_timer_on: false,
            topmost_timer_on: false,
            fullscreen_timer_on: false,
            clock_timer_on: false,
            pending_gpu_trim: false,
            pending_font_reload: false,
            pending_font_delete: None,
            pending_drag_out: None,
            last_default_audio_name: None,
            low_battery_warned: false,
            last_caps_lock: unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 },
            picker_wait_release: false,
            picker_hold_start: None,
            prev_fg_hwnd: None,
            suppress_next_char: false,
            _tray: tray_icon,
            visible: true,
            hidden_by_fullscreen: false,
        };
        sync_timers(&mut ctx);
        *cell.borrow_mut() = Some(ctx);
    });

    // Initial render before showing so there is ZERO white flash!
    APP_CTX.with(|cell| {
        if let Some(ctx) = cell.borrow_mut().as_mut() {
            ctx.ui.render(&mut renderer);
        }
    });
    set_click_through(hwnd, true);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }

    // Demand-driven 0%-idle-CPU / 240Hz-native GPU event loop!
    let frame_timer = HighResTimer::new();
    let mut last_frame = Instant::now();
    let mut msg = MSG::default();

    'main_loop: loop {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    break 'main_loop;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let mut wait_us: Option<u64> = None;

        APP_CTX.with(|cell| {
            if let Some(ctx) = cell.borrow_mut().as_mut() {
                let is_idle_mode =
                    !ctx.ui.expanded && !ctx.ui.quick_cmd_open && !ctx.ui.hovered;
                perf::set_process_memory_priority(is_idle_mode);

                if !is_idle_mode && (ctx.ui.expanded || ctx.ui.quick_cmd_open) {
                    sync_quick_app_icons(&mut ctx.ui, false);
                }

                if ctx.pending_gpu_trim {
                    ctx.pending_gpu_trim = false;
                    if ctx.ui.media.is_playing && !ctx.ui.show_studio() {
                        // Playing music/lyrics: drop only transient WIC decoder (0ms, zero stutter!)
                        renderer.trim_transient_caches();
                        perf::trim_process_working_set();
                    } else {
                        if !ctx.ui.expanded && !ctx.ui.quick_cmd_open {
                            // Evict non-bar app icon GPU textures while collapsed
                            ctx.ui.app_icon_gpu.retain(|tgt, _| {
                                ctx.ui
                                    .config
                                    .quick_apps
                                    .iter()
                                    .any(|a| a.show_on_bar && &a.target == tgt)
                            });
                            ctx.ui.app_icon_gpu.shrink_to_fit();
                            if !ctx.ui.media.has_session {
                                ctx.ui.art = None;
                                ctx.ui.art_id = 0;
                            }
                        }
                        renderer.trim_gpu_memory();
                        perf::trim_process_working_set();
                    }
                    ctx.ui.hardware.app_ram_mb = perf::read_app_ram_mb();
                }

                let scale = (ctx.dpi / 96.0).max(1.0);
                let target_pw = (CANVAS_W * scale).round() as u32;
                let target_ph = (CANVAS_H * scale).round() as u32;
                renderer.set_root_size(target_pw, target_ph, ctx.dpi);

                let animating = ctx.ui.is_animating();
                let deadline_due = ctx
                    .ui
                    .next_deadline_us()
                    .map(|us| us <= 1_500)
                    .unwrap_or(false);

                if animating || ctx.ui.dirty || deadline_due {
                    let now = Instant::now();
                    // When waking from static kernel sleep (`!animating`), start frame 0 with a crisp
                    // 120Hz `dt` instead of a clamped 50ms jump so lyric transitions NEVER skip their opening frames!
                    let dt = if animating {
                        now.duration_since(last_frame)
                            .as_secs_f32()
                            .clamp(0.001, 0.033)
                    } else {
                        1.0 / 120.0
                    };
                    last_frame = now;

                    let prev_cap = ctx.ui.capsule_rect;
                    let effects = ctx.ui.tick(dt);
                    apply_effects(ctx, effects);

                    // Re-verify click-through if the capsule resized under a stationary cursor
                    let cur_cap = ctx.ui.capsule_rect;
                    let cap_moved = (cur_cap.x - prev_cap.x).abs() > 0.5
                        || (cur_cap.y - prev_cap.y).abs() > 0.5
                        || (cur_cap.w - prev_cap.w).abs() > 0.5
                        || (cur_cap.h - prev_cap.h).abs() > 0.5;
                    if cap_moved && ctx.cursor_in_halo {
                        evaluate_hover_from_cursor(ctx, true);
                    }

                    if let Some(del_id) = ctx.pending_font_delete.take() {
                        renderer.unload_custom_fonts();
                        fonts::delete_cached_font(&del_id);
                        renderer.reload_custom_fonts();
                        ctx.ui.dirty = true;
                    }
                    if ctx.pending_font_reload {
                        ctx.pending_font_reload = false;
                        renderer.reload_custom_fonts();
                        ctx.ui.dirty = true;
                    }
                    if animating || ctx.ui.dirty {
                        ctx.ui.render(&mut renderer);
                    }

                    // Schedule next wake: continuous animation budget OR single one-shot deadline sleep!
                    if ctx.ui.is_animating() {
                        let target_hz = perf::resolve_fps_target(
                            ctx.perf.detected_refresh_hz,
                            ctx.ui.config.target_fps,
                        );
                        let frame_budget_us = ctx.ui.desired_frame_us(target_hz);
                        let spent_us = now.elapsed().as_micros() as u64;
                        let frame_sleep = frame_budget_us.saturating_sub(spent_us).max(1000);
                        wait_us = Some(match ctx.ui.next_deadline_us() {
                            Some(d) => frame_sleep.min(d),
                            None => frame_sleep,
                        });
                    } else if let Some(deadline_sleep) = ctx.ui.next_deadline_us() {
                        wait_us = Some(deadline_sleep);
                    }
                } else if let Some(deadline_sleep) = ctx.ui.next_deadline_us() {
                    // Static deadline pending (e.g. Volume HUD or Notification banner):
                    // 0 GPU redraws! Just sleep in kernel until the exact deadline expires!
                    wait_us = Some(deadline_sleep);
                }
            }
        });

        let mut drag_out_paths: Option<Vec<String>> = None;
        APP_CTX.with(|cell| {
            if let Some(ctx) = cell.borrow_mut().as_mut() {
                if let Some(paths) = ctx.pending_drag_out.take() {
                    drag_out_paths = Some(paths);
                }
            }
        });
        if let Some(paths) = drag_out_paths {
            let dropped = tools::start_file_drag_out(&paths);
            if dropped {
                sounds::play_system_sound(SystemSound::Drop);
            }
            continue 'main_loop;
        }

        unsafe {
            match wait_us {
                None => {
                    // ZERO CPU USAGE: block completely in kernel until a Win32 / Raw Input message arrives!
                    let _ = MsgWaitForMultipleObjectsEx(
                        Some(&[]),
                        INFINITE,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                    last_frame = Instant::now();
                }
                Some(us) if us >= 500 => {
                    if let Some(h) = frame_timer.raw_handle() {
                        if frame_timer.arm_us(us) {
                            let handles: [HANDLE; 1] = [h];
                            let _ = MsgWaitForMultipleObjectsEx(
                                Some(&handles),
                                INFINITE,
                                QS_ALLINPUT,
                                MWMO_INPUTAVAILABLE,
                            );
                            if us > 50_000 {
                                last_frame = Instant::now();
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    if !fg_hook.is_invalid() {
        unsafe {
            let _ = UnhookWinEvent(fg_hook);
        }
    }
    APP_CTX.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

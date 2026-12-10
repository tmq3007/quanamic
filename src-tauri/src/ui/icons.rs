// Quanamic — Unified Direct2D Geometric Vector Icon Library (ZERO Emojis)
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

use crate::graphics::renderer::{NativeRenderer, Rgba};
use crate::services::weather::WeatherKind;

pub fn draw_music_icon(r: &NativeRenderer, cx: f32, cy: f32, s: f32, color: Rgba) {
    r.fill_circle(cx - s * 0.35, cy + s * 0.45, s * 0.28, color);
    r.fill_circle(cx + s * 0.45, cy + s * 0.30, s * 0.28, color);
    r.draw_line(cx - s * 0.12, cy + s * 0.4, cx - s * 0.12, cy - s * 0.55, 1.6, color);
    r.draw_line(cx + s * 0.68, cy + s * 0.25, cx + s * 0.68, cy - s * 0.70, 1.6, color);
    r.draw_line(cx - s * 0.12, cy - s * 0.55, cx + s * 0.68, cy - s * 0.70, 2.0, color);
}

pub fn draw_play_pause_icon(r: &NativeRenderer, cx: f32, cy: f32, playing: bool, color: Rgba) {
    if playing {
        r.fill_rounded_rect(cx - 5.0, cy - 6.0, 3.4, 12.0, 1.2, color);
        r.fill_rounded_rect(cx + 1.6, cy - 6.0, 3.4, 12.0, 1.2, color);
    } else {
        r.fill_triangle((cx - 4.0, cy - 6.5), (cx - 4.0, cy + 6.5), (cx + 6.5, cy), color);
    }
}

pub fn draw_skip_icon(r: &NativeRenderer, cx: f32, cy: f32, forward: bool, color: Rgba) {
    if forward {
        r.fill_triangle((cx - 5.5, cy - 5.0), (cx - 5.5, cy + 5.0), (cx + 2.5, cy), color);
        r.fill_rounded_rect(cx + 3.2, cy - 5.0, 2.2, 10.0, 1.0, color);
    } else {
        r.fill_rounded_rect(cx - 5.4, cy - 5.0, 2.2, 10.0, 1.0, color);
        r.fill_triangle((cx + 5.5, cy - 5.0), (cx + 5.5, cy + 5.0), (cx - 2.5, cy), color);
    }
}

pub fn draw_volume_icon(r: &NativeRenderer, cx: f32, cy: f32, muted: bool, color: Rgba) {
    r.fill_rounded_rect(cx - 6.0, cy - 2.5, 3.5, 5.0, 1.0, color);
    r.fill_triangle((cx - 3.0, cy - 2.5), (cx - 3.0, cy + 2.5), (cx + 1.5, cy - 5.5), color);
    r.fill_triangle((cx - 3.0, cy + 2.5), (cx + 1.5, cy - 5.5), (cx + 1.5, cy + 5.5), color);
    if muted {
        r.draw_line(cx + 3.5, cy - 3.0, cx + 7.5, cy + 3.0, 1.4, Rgba::u8(248, 113, 113, 1.0));
        r.draw_line(cx + 7.5, cy - 3.0, cx + 3.5, cy + 3.0, 1.4, Rgba::u8(248, 113, 113, 1.0));
    } else {
        r.draw_line(cx + 4.0, cy - 2.5, cx + 4.0, cy + 2.5, 1.4, color);
        r.draw_line(cx + 6.5, cy - 4.2, cx + 6.5, cy + 4.2, 1.4, color.with_alpha(0.75));
    }
}

pub fn draw_gear_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_circle(cx, cy, 4.2, 1.6, color);
    for i in 0..6 {
        let ang = i as f32 * std::f32::consts::PI / 3.0;
        r.draw_line(
            cx + ang.cos() * 4.8,
            cy + ang.sin() * 4.8,
            cx + ang.cos() * 6.5,
            cy + ang.sin() * 6.5,
            1.5,
            color,
        );
    }
}

pub fn draw_back_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx + 4.0, cy, cx - 4.0, cy, 1.7, color);
    r.draw_line(cx - 4.0, cy, cx - 0.5, cy - 3.8, 1.7, color);
    r.draw_line(cx - 4.0, cy, cx - 0.5, cy + 3.8, 1.7, color);
}

pub fn draw_close_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx - 4.2, cy - 4.2, cx + 4.2, cy + 4.2, 1.7, color);
    r.draw_line(cx + 4.2, cy - 4.2, cx - 4.2, cy + 4.2, 1.7, color);
}

pub fn draw_headphone_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx - 5.2, cy + 0.5, cx - 4.4, cy - 3.2, 1.5, color);
    r.draw_line(cx - 4.4, cy - 3.2, cx - 1.8, cy - 5.2, 1.5, color);
    r.draw_line(cx - 1.8, cy - 5.2, cx + 1.8, cy - 5.2, 1.5, color);
    r.draw_line(cx + 1.8, cy - 5.2, cx + 4.4, cy - 3.2, 1.5, color);
    r.draw_line(cx + 4.4, cy - 3.2, cx + 5.2, cy + 0.5, 1.5, color);
    r.fill_rounded_rect(cx - 6.5, cy - 0.5, 2.8, 5.8, 1.3, color);
    r.fill_rounded_rect(cx + 3.7, cy - 0.5, 2.8, 5.8, 1.3, color);
}

pub fn draw_speaker_output_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_rounded_rect(cx - 4.5, cy - 6.0, 9.0, 12.0, 2.0, 1.4, color);
    r.fill_circle(cx, cy - 2.6, 1.3, color);
    r.draw_circle(cx, cy + 2.2, 2.3, 1.3, color);
}

pub fn draw_check_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx - 4.0, cy + 0.2, cx - 1.2, cy + 3.2, 1.8, color);
    r.draw_line(cx - 1.2, cy + 3.2, cx + 4.4, cy - 3.0, 1.8, color);
}

pub fn draw_boost_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx + 1.4, cy - 5.8, cx - 3.6, cy + 0.6, 1.65, color);
    r.draw_line(cx - 3.6, cy + 0.6, cx + 0.4, cy + 0.6, 1.65, color);
    r.draw_line(cx + 0.4, cy + 0.6, cx - 1.4, cy + 5.8, 1.65, color);
    r.draw_line(cx - 1.4, cy + 5.8, cx + 3.6, cy - 0.6, 1.65, color);
    r.draw_line(cx + 3.6, cy - 0.6, cx - 0.4, cy - 0.6, 1.65, color);
    r.draw_line(cx - 0.4, cy - 0.6, cx + 1.4, cy - 5.8, 1.65, color);
}

pub fn draw_file_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_rounded_rect(cx - 4.0, cy - 5.2, 8.0, 10.4, 1.4, 1.3, color);
    r.draw_line(cx - 2.0, cy - 1.4, cx + 2.0, cy - 1.4, 1.2, color.with_alpha(0.75));
    r.draw_line(cx - 2.0, cy + 1.6, cx + 1.4, cy + 1.6, 1.2, color.with_alpha(0.75));
}

pub fn draw_search_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_circle(cx - 1.2, cy - 1.2, 3.8, 1.5, color);
    r.draw_line(cx + 1.6, cy + 1.6, cx + 4.8, cy + 4.8, 1.6, color);
}

pub fn draw_download_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx, cy - 4.4, cx, cy + 1.8, 1.5, color);
    r.draw_line(cx - 2.8, cy - 0.6, cx, cy + 2.2, 1.5, color);
    r.draw_line(cx + 2.8, cy - 0.6, cx, cy + 2.2, 1.5, color);
    r.draw_line(cx - 4.2, cy + 4.6, cx + 4.2, cy + 4.6, 1.5, color);
}

pub fn draw_trash_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx - 4.4, cy - 3.2, cx + 4.4, cy - 3.2, 1.4, color);
    r.draw_line(cx - 1.8, cy - 4.8, cx + 1.8, cy - 4.8, 1.4, color);
    r.draw_rounded_rect(cx - 3.4, cy - 3.0, 6.8, 7.8, 1.2, 1.4, color);
    r.draw_line(cx - 1.2, cy - 0.8, cx - 1.2, cy + 2.6, 1.2, color.with_alpha(0.8));
    r.draw_line(cx + 1.2, cy - 0.8, cx + 1.2, cy + 2.6, 1.2, color.with_alpha(0.8));
}

pub fn draw_chevron_icon(r: &NativeRenderer, cx: f32, cy: f32, expanded: bool, color: Rgba) {
    if expanded {
        r.draw_line(cx - 4.0, cy + 1.8, cx, cy - 2.2, 1.6, color);
        r.draw_line(cx, cy - 2.2, cx + 4.0, cy + 1.8, 1.6, color);
    } else {
        r.draw_line(cx - 4.0, cy - 1.8, cx, cy + 2.2, 1.6, color);
        r.draw_line(cx, cy + 2.2, cx + 4.0, cy - 1.8, 1.6, color);
    }
}

pub fn draw_shelf_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx - 5.2, cy + 0.6, cx - 5.2, cy + 4.4, 1.5, color);
    r.draw_line(cx - 5.2, cy + 4.4, cx + 5.2, cy + 4.4, 1.5, color);
    r.draw_line(cx + 5.2, cy + 4.4, cx + 5.2, cy + 0.6, 1.5, color);
    r.draw_line(cx, cy - 4.8, cx, cy + 1.2, 1.5, color);
    r.draw_line(cx - 2.4, cy - 1.0, cx, cy + 1.5, 1.5, color);
    r.draw_line(cx + 2.4, cy - 1.0, cx, cy + 1.5, 1.5, color);
}

#[allow(dead_code)]
pub fn draw_clipboard_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_rounded_rect(cx - 4.4, cy - 4.0, 8.8, 9.4, 1.6, 1.45, color);
    r.fill_rounded_rect(cx - 2.2, cy - 5.4, 4.4, 2.4, 1.0, color);
    r.draw_line(cx - 2.2, cy - 0.6, cx + 2.2, cy - 0.6, 1.2, color.with_alpha(0.8));
    r.draw_line(cx - 2.2, cy + 2.2, cx + 1.4, cy + 2.2, 1.2, color.with_alpha(0.8));
}

pub fn draw_note_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_rounded_rect(cx - 4.6, cy - 4.6, 9.2, 9.2, 1.8, 1.45, color);
    r.draw_line(cx - 2.4, cy - 1.4, cx + 2.4, cy - 1.4, 1.2, color.with_alpha(0.82));
    r.draw_line(cx - 2.4, cy + 1.4, cx + 1.2, cy + 1.4, 1.2, color.with_alpha(0.82));
}

pub fn draw_caffeine_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    // Minimalist geometric coffee cup + handle + steam wisps
    r.draw_rounded_rect(cx - 4.6, cy - 1.4, 7.6, 6.2, 1.8, 1.45, color);
    r.draw_rounded_rect(cx + 3.0, cy - 0.2, 2.6, 3.6, 1.2, 1.35, color);
    r.draw_line(cx - 2.2, cy - 3.2, cx - 2.2, cy - 5.2, 1.2, color.with_alpha(0.85));
    r.draw_line(cx + 0.6, cy - 3.2, cx + 0.6, cy - 5.4, 1.2, color.with_alpha(0.85));
}

pub fn draw_timer_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_circle(cx, cy + 0.6, 4.6, 1.45, color);
    r.draw_line(cx - 1.8, cy - 5.2, cx + 1.8, cy - 5.2, 1.4, color);
    r.draw_line(cx, cy + 0.6, cx, cy - 1.8, 1.4, color);
    r.draw_line(cx, cy + 0.6, cx + 2.2, cy + 1.8, 1.35, color);
}

pub fn draw_eyedropper_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx - 4.2, cy + 4.2, cx + 2.6, cy - 2.6, 1.6, color);
    r.draw_line(cx + 0.8, cy - 4.0, cx + 4.0, cy - 0.8, 1.5, color);
    r.fill_circle(cx + 3.2, cy - 3.2, 1.8, color);
    r.fill_circle(cx - 4.4, cy + 4.4, 1.1, color);
}

pub fn draw_ram_icon(r: &NativeRenderer, cx: f32, cy: f32, s: f32, color: Rgba) {
    let w = 9.4 * s;
    let h = 6.8 * s;
    let sw = (1.3 * s).max(1.1);
    r.draw_rounded_rect(cx - w * 0.5, cy - h * 0.5, w, h, 1.5 * s, sw, color);
    r.fill_rounded_rect(cx - 2.4 * s, cy - 1.3 * s, 4.8 * s, 2.6 * s, 0.7 * s, color.with_alpha(0.75));
    for dx in [-2.6, 0.0, 2.6] {
        let px = cx + dx * s;
        r.draw_line(px, cy - h * 0.5 - 1.7 * s, px, cy - h * 0.5, sw, color);
        r.draw_line(px, cy + h * 0.5, px, cy + h * 0.5 + 1.7 * s, sw, color);
    }
}

pub fn draw_weather_icon(
    r: &NativeRenderer,
    cx: f32,
    cy: f32,
    s: f32,
    kind: WeatherKind,
    color: Rgba,
) {
    let sw = (1.35 * s).max(1.1);
    match kind {
        WeatherKind::Clear => {
            r.draw_circle(cx, cy, 2.8 * s, sw, color);
            for i in 0..8 {
                let ang = i as f32 * std::f32::consts::FRAC_PI_4;
                r.draw_line(
                    cx + ang.cos() * 4.1 * s,
                    cy + ang.sin() * 4.1 * s,
                    cx + ang.cos() * 5.4 * s,
                    cy + ang.sin() * 5.4 * s,
                    sw * 0.9,
                    color,
                );
            }
        }
        WeatherKind::Cloudy => {
            r.draw_rounded_rect(cx - 5.2 * s, cy - 0.6 * s, 10.4 * s, 4.6 * s, 2.3 * s, sw, color);
            r.draw_circle(cx - 1.2 * s, cy - 1.8 * s, 2.6 * s, sw, color);
        }
        WeatherKind::Rain => {
            r.draw_rounded_rect(cx - 5.0 * s, cy - 3.6 * s, 10.0 * s, 4.4 * s, 2.2 * s, sw, color);
            r.draw_line(cx - 2.4 * s, cy + 2.2 * s, cx - 3.2 * s, cy + 4.8 * s, sw, color);
            r.draw_line(cx + 0.4 * s, cy + 2.2 * s, cx - 0.4 * s, cy + 4.8 * s, sw, color);
            r.draw_line(cx + 3.0 * s, cy + 2.2 * s, cx + 2.2 * s, cy + 4.8 * s, sw, color);
        }
        WeatherKind::Storm => {
            r.draw_rounded_rect(cx - 5.0 * s, cy - 3.8 * s, 10.0 * s, 4.4 * s, 2.2 * s, sw, color);
            let bolt = Rgba::u8(250, 204, 21, 0.98);
            r.draw_line(cx + 0.6 * s, cy + 1.2 * s, cx - 1.4 * s, cy + 3.4 * s, sw, bolt);
            r.draw_line(cx - 1.4 * s, cy + 3.4 * s, cx + 1.0 * s, cy + 3.4 * s, sw, bolt);
            r.draw_line(cx + 1.0 * s, cy + 3.4 * s, cx - 0.6 * s, cy + 5.6 * s, sw, bolt);
        }
        WeatherKind::Snow => {
            for i in 0..3 {
                let ang = i as f32 * std::f32::consts::FRAC_PI_3;
                let dx = ang.cos() * 4.6 * s;
                let dy = ang.sin() * 4.6 * s;
                r.draw_line(cx - dx, cy - dy, cx + dx, cy + dy, sw, color);
            }
        }
    }
}

pub fn draw_apps_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    let sz = 4.2;
    let off = 1.4;
    r.draw_rounded_rect(cx - off - sz, cy - off - sz, sz, sz, 1.0, 1.45, color);
    r.draw_rounded_rect(cx + off, cy - off - sz, sz, sz, 1.0, 1.45, color);
    r.draw_rounded_rect(cx - off - sz, cy + off, sz, sz, 1.0, 1.45, color);
    r.draw_rounded_rect(cx + off, cy + off, sz, sz, 1.0, 1.45, color);
}

pub fn draw_quick_item_icon(r: &NativeRenderer, icon: &str, cx: f32, cy: f32, color: Rgba) {
    match icon {
        "folder" => {
            r.draw_rounded_rect(cx - 5.5, cy - 3.2, 11.0, 8.2, 1.5, 1.4, color);
            r.draw_line(cx - 5.2, cy - 3.4, cx - 1.2, cy - 5.0, 1.4, color);
            r.draw_line(cx - 1.2, cy - 5.0, cx + 1.2, cy - 3.4, 1.4, color);
        }
        "terminal" => {
            r.draw_rounded_rect(cx - 5.8, cy - 4.6, 11.6, 9.2, 1.6, 1.4, color);
            r.draw_line(cx - 3.2, cy - 1.8, cx - 1.2, cy, 1.4, color);
            r.draw_line(cx - 1.2, cy, cx - 3.2, cy + 1.8, 1.4, color);
            r.draw_line(cx + 0.4, cy + 1.8, cx + 3.4, cy + 1.8, 1.4, color);
        }
        "activity" => {
            r.draw_line(cx - 5.8, cy + 0.5, cx - 3.0, cy + 0.5, 1.45, color);
            r.draw_line(cx - 3.0, cy + 0.5, cx - 1.2, cy - 4.2, 1.45, color);
            r.draw_line(cx - 1.2, cy - 4.2, cx + 1.2, cy + 4.2, 1.45, color);
            r.draw_line(cx + 1.2, cy + 4.2, cx + 3.0, cy + 0.5, 1.45, color);
            r.draw_line(cx + 3.0, cy + 0.5, cx + 5.8, cy + 0.5, 1.45, color);
        }
        "code" => {
            r.draw_line(cx - 2.4, cy - 3.4, cx - 5.4, cy, 1.45, color);
            r.draw_line(cx - 5.4, cy, cx - 2.4, cy + 3.4, 1.45, color);
            r.draw_line(cx + 2.4, cy - 3.4, cx + 5.4, cy, 1.45, color);
            r.draw_line(cx + 5.4, cy, cx + 2.4, cy + 3.4, 1.45, color);
            r.draw_line(cx + 1.0, cy - 4.0, cx - 1.0, cy + 4.0, 1.35, color);
        }
        "play" => {
            r.draw_rounded_rect(cx - 5.8, cy - 4.5, 11.6, 9.0, 1.8, 1.4, color);
            r.fill_triangle((cx - 1.6, cy - 2.4), (cx - 1.6, cy + 2.4), (cx + 2.8, cy), color);
        }
        _ => {
            r.draw_circle(cx, cy, 5.2, 1.4, color);
            r.draw_line(cx - 5.0, cy, cx + 5.0, cy, 1.2, color.with_alpha(0.85));
            r.draw_line(cx, cy - 5.0, cx, cy + 5.0, 1.2, color.with_alpha(0.85));
        }
    }
}

pub fn draw_battery_icon(
    r: &NativeRenderer,
    x: f32,
    mid_y: f32,
    s: f32,
    percent: u8,
    charging: bool,
) {
    let bw = (17.0 * s).round();
    let bh = (10.0 * s).round();
    let bx = x.round();
    let by = (mid_y - bh * 0.5).round();
    let col = if charging {
        Rgba::u8(52, 211, 153, 0.96)
    } else if percent <= 20 {
        Rgba::u8(248, 113, 113, 0.96)
    } else {
        Rgba::new(1.0, 1.0, 1.0, 0.92)
    };
    let stroke = (1.2 * s).max(1.0);
    r.draw_rounded_rect(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 2.5 * s, stroke, col.with_alpha(0.88));
    let nub_h = (4.0 * s).round().max(3.0);
    r.fill_rounded_rect(
        bx + bw + 1.0,
        (by + (bh - nub_h) * 0.5).round(),
        (1.8 * s).round().max(1.5),
        nub_h,
        0.8,
        col.with_alpha(0.82),
    );
    let inset = (2.2 * s).round().max(2.0);
    let inner_w = (bw - inset * 2.0).max(2.0);
    let inner_h = (bh - inset * 2.0).max(2.0);
    let fill_w = (inner_w * (percent.min(100) as f32 / 100.0)).max(2.0);
    r.fill_rounded_rect(bx + inset, by + inset, fill_w, inner_h, 1.1 * s, col);
}

/// Minimalist AirClip / Handoff wireless link icon (concentric broadcast rings + dot).
pub fn draw_airclip_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_rounded_rect(
        cx - 4.8,
        cy - 4.8,
        9.6,
        9.6,
        4.8,
        1.3,
        color.with_alpha(color.a * 0.48),
    );
    r.draw_rounded_rect(
        cx - 2.7,
        cy - 2.7,
        5.4,
        5.4,
        2.7,
        1.3,
        color.with_alpha(color.a * 0.80),
    );
    r.fill_circle(cx, cy, 1.15, color);
}

/// Minimalist Screen OCR viewfinder + text scan lines icon (pure Direct2D vector).
pub fn draw_ocr_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    let s = 4.6;
    let k = 2.1;
    // 4 viewfinder corner brackets
    r.draw_line(cx - s, cy - s, cx - s + k, cy - s, 1.3, color);
    r.draw_line(cx - s, cy - s, cx - s, cy - s + k, 1.3, color);
    r.draw_line(cx + s, cy - s, cx + s - k, cy - s, 1.3, color);
    r.draw_line(cx + s, cy - s, cx + s, cy - s + k, 1.3, color);
    r.draw_line(cx - s, cy + s, cx - s + k, cy + s, 1.3, color);
    r.draw_line(cx - s, cy + s, cx - s, cy + s - k, 1.3, color);
    r.draw_line(cx + s, cy + s, cx + s - k, cy + s, 1.3, color);
    r.draw_line(cx + s, cy + s, cx + s, cy + s - k, 1.3, color);
    // 2 crisp inner text bars
    r.draw_line(cx - 2.4, cy - 1.1, cx + 2.4, cy - 1.1, 1.25, color);
    r.draw_line(cx - 2.4, cy + 1.4, cx + 1.2, cy + 1.4, 1.25, color);
}

/// Minimalist geometric notification bell icon (for generic/fallback notifications).
pub fn draw_bell_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    // Bell dome + body
    r.draw_rounded_rect(cx - 4.2, cy - 5.2, 8.4, 8.2, 4.0, 1.5, color);
    // Flared base brim
    r.draw_line(cx - 5.8, cy + 3.0, cx + 5.8, cy + 3.0, 1.6, color);
    // Top stem + bottom clapper
    r.fill_circle(cx, cy - 6.0, 1.1, color);
    r.fill_circle(cx, cy + 5.2, 1.4, color);
}

/// Minimalist geometric diamond/prism icon for Glass / Style settings tab.
pub fn draw_prism_glass_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_line(cx, cy - 5.4, cx + 5.2, cy, 1.5, color);
    r.draw_line(cx + 5.2, cy, cx, cy + 5.4, 1.5, color);
    r.draw_line(cx, cy + 5.4, cx - 5.2, cy, 1.5, color);
    r.draw_line(cx - 5.2, cy, cx, cy - 5.4, 1.5, color);
    r.fill_circle(cx, cy, 1.5, color);
}

/// Minimalist geometric Dynamic Island capsule-in-screen icon for Island settings tab.
pub fn draw_island_pill_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_rounded_rect(cx - 5.6, cy - 4.6, 11.2, 9.2, 2.6, 1.45, color);
    r.fill_rounded_rect(cx - 2.8, cy - 2.6, 5.6, 2.0, 1.0, color);
}

/// Minimalist geometric calendar icon (rounded page + top binding pins + header bar + date dots).
pub fn draw_calendar_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_rounded_rect(cx - 5.0, cy - 4.4, 10.0, 9.4, 2.2, 1.35, color);
    r.draw_line(cx - 4.6, cy - 1.4, cx + 4.6, cy - 1.4, 1.25, color);
    r.draw_line(cx - 2.6, cy - 5.8, cx - 2.6, cy - 3.4, 1.4, color);
    r.draw_line(cx + 2.6, cy - 5.8, cx + 2.6, cy - 3.4, 1.4, color);
    r.fill_circle(cx - 2.2, cy + 0.9, 0.9, color);
    r.fill_circle(cx + 0.2, cy + 0.9, 0.9, color);
    r.fill_circle(cx + 2.5, cy + 0.9, 0.9, color);
    r.fill_circle(cx - 2.2, cy + 2.9, 0.9, color);
    r.fill_circle(cx + 0.2, cy + 2.9, 0.9, color);
}

/// Minimalist geometric sun brightness icon (core disc + 8 crisp cardinal/diagonal rays).
pub fn draw_sun_brightness_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_circle(cx, cy, 2.6, 1.4, color);
    let r_in = 4.2f32;
    let r_out = 5.8f32;
    for &(dx, dy) in &[
        (1.0f32, 0.0f32),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (0.707, 0.707),
        (-0.707, 0.707),
        (0.707, -0.707),
        (-0.707, -0.707),
    ] {
        r.draw_line(
            cx + dx * r_in,
            cy + dy * r_in,
            cx + dx * r_out,
            cy + dy * r_out,
            1.3,
            color,
        );
    }
}

/// Minimalist Quick Command (`>_` prompt chevron + underline bar) geometric vector icon.
pub fn draw_command_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_rounded_rect(cx - 5.4, cy - 4.6, 10.8, 9.2, 2.4, 1.35, color);
    r.draw_line(cx - 3.0, cy - 1.9, cx - 0.8, cy + 0.1, 1.35, color);
    r.draw_line(cx - 0.8, cy + 0.1, cx - 3.0, cy + 2.1, 1.35, color);
    r.draw_line(cx + 0.6, cy + 2.1, cx + 3.1, cy + 2.1, 1.35, color);
}

/// Minimalist QR code geometric icon (3 finder squares + 2 data dots).
pub fn draw_qr_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    r.draw_rounded_rect(cx - 4.8, cy - 4.8, 3.8, 3.8, 0.8, 1.3, color);
    r.draw_rounded_rect(cx + 1.0, cy - 4.8, 3.8, 3.8, 0.8, 1.3, color);
    r.draw_rounded_rect(cx - 4.8, cy + 1.0, 3.8, 3.8, 0.8, 1.3, color);
    r.fill_circle(cx + 1.8, cy + 1.8, 1.0, color);
    r.fill_circle(cx + 3.8, cy + 3.8, 1.0, color);
    r.fill_circle(cx + 3.8, cy + 1.8, 0.85, color);
}

/// Minimalist network DNS / ping pulse icon (up-down arrows).
pub fn draw_net_pulse_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    // Down arrow on left
    r.draw_line(cx - 2.3, cy - 4.2, cx - 2.3, cy + 3.8, 1.35, color);
    r.draw_line(cx - 4.3, cy + 1.8, cx - 2.3, cy + 4.0, 1.35, color);
    r.draw_line(cx - 0.3, cy + 1.8, cx - 2.3, cy + 4.0, 1.35, color);
    // Up arrow on right
    let up_c = color.with_alpha(color.a * 0.78);
    r.draw_line(cx + 2.3, cy + 4.2, cx + 2.3, cy - 3.8, 1.35, up_c);
    r.draw_line(cx + 0.3, cy - 1.8, cx + 2.3, cy - 4.0, 1.35, up_c);
    r.draw_line(cx + 4.3, cy - 1.8, cx + 2.3, cy - 4.0, 1.35, up_c);
}

/// Minimalist dual-screen crossing icon for Borderless KVM (Mouse & Keyboard Without Borders).
pub fn draw_borderless_icon(r: &NativeRenderer, cx: f32, cy: f32, color: Rgba) {
    // Left screen & Right screen
    r.draw_rounded_rect(cx - 6.0, cy - 4.2, 5.2, 8.4, 1.4, 1.3, color);
    r.draw_rounded_rect(cx + 0.8, cy - 4.2, 5.2, 8.4, 1.4, 1.3, color.with_alpha(color.a * 0.82));
    // Seamless crossing arrow bridging across the border
    r.draw_line(cx - 2.4, cy, cx + 2.6, cy, 1.4, color);
    r.draw_line(cx + 1.0, cy - 1.7, cx + 2.7, cy, 1.4, color);
    r.draw_line(cx + 1.0, cy + 1.7, cx + 2.7, cy, 1.4, color);
}

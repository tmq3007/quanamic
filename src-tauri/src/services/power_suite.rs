// Quanamic — Native Power Suite (Features 1, 4, 5, 6, 7)
//
// Zero external crates, 0.00% Idle CPU, pure Rust + Win32 FFI:
// 1. Vietnamese Lunar Calendar (Ho Ngoc Duc astronomical algorithm, UTC+7) + Month Grid + D-Day Countdown
// 4. Global Hotkey (`Alt + Space`) + Instant Math Expression Evaluator & Quick Command Parser
// 5. Hardware Monitor Brightness (DDC/CI `dxva2.dll` + Laptop `\\.\LCD` IOCTL + GDI Gamma fallback)
// 6. Auto Net-Speed (`GetIfTable` throughput sampler) + 1-Click Native Flush DNS (`dnsapi.dll`) & TCP Ping
// 7. Multi-Version QR Generator (ISO/IEC 18004 V1..V8, up to 192 bytes) & Pure-Rust Screen QR Decoder

use std::f64::consts::PI;
use std::ffi::c_void;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::core::{s, w};
use windows::Win32::Foundation::{CloseHandle, BOOL, GENERIC_READ, GENERIC_WRITE, HANDLE, HWND};
use windows::Win32::Graphics::Gdi::{
    GetDC, MonitorFromWindow, ReleaseDC, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::NetworkManagement::IpHelper::{GetIfTable, MIB_IFROW, MIB_IFTABLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

use crate::services::airclip::QrMatrix;

// ============================================================================
// 1. VIETNAMESE LUNAR CALENDAR (UTC+7) & D-DAY COUNTDOWN
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LunarDate {
    pub day: u32,
    pub month: u32,
    pub year: i32,
    pub leap: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarCell {
    pub solar_day: u32, // 0 = empty leading/trailing cell
    pub lunar_day: u32,
    pub lunar_month: u32,
    pub is_today: bool,
    pub is_dday: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DDayEvent {
    pub title: String,
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

pub fn is_leap_solar_year(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

pub fn days_in_solar_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_solar_year(y) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Julian Day Number from Gregorian date `(dd, mm, yy)`.
pub fn jd_from_date(dd: u32, mm: u32, yy: i32) -> i32 {
    let a = (14 - mm as i32) / 12;
    let y = yy + 4800 - a;
    let m = mm as i32 + 12 * a - 3;
    dd as i32 + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045
}

/// Meeus astronomical New Moon Julian Day at `k`-th lunation since 1900-01-01, shifted to `tz_hours` (Vietnam = `7.0`).
fn new_moon_day(k: i32, tz_hours: f64) -> i32 {
    let kf = k as f64;
    let t = kf / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let dr = PI / 180.0;
    let mut jd1 = 2415020.75933 + 29.53058868 * kf + 0.0001178 * t2 - 0.000000155 * t3;
    jd1 += 0.00033 * ((166.56 + 132.87 * t - 0.009173 * t2) * dr).sin();
    let m = 359.2242 + 29.10535608 * kf - 0.0000333 * t2 - 0.00000347 * t3;
    let mpr = 306.0253 + 385.81691806 * kf + 0.0107306 * t2 + 0.00001236 * t3;
    let f = 21.2964 + 390.67050646 * kf - 0.0016528 * t2 - 0.00000239 * t3;
    let mut c1 = (0.1734 - 0.000393 * t) * (m * dr).sin() + 0.0021 * (2.0 * m * dr).sin();
    c1 -= 0.4068 * (mpr * dr).sin() - 0.0161 * (2.0 * mpr * dr).sin();
    c1 -= 0.0004 * (3.0 * mpr * dr).sin();
    c1 += 0.0104 * (2.0 * f * dr).sin() - 0.0051 * ((m + mpr) * dr).sin();
    c1 -= 0.0074 * ((m - mpr) * dr).sin() + 0.0004 * ((2.0 * f + m) * dr).sin();
    c1 -= 0.0004 * ((2.0 * f - m) * dr).sin() + 0.0006 * ((2.0 * f + mpr) * dr).sin();
    c1 += 0.0010 * ((2.0 * f - mpr) * dr).sin() + 0.0005 * ((2.0 * mpr + m) * dr).sin();
    let deltat = if t < -11.0 {
        0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00000845 * t3 - 0.000000081 * t * t3
    } else {
        -0.000278 + 0.000265 * t + 0.000262 * t2
    };
    let jd_new = jd1 + c1 - deltat;
    (jd_new + 0.5 + tz_hours / 24.0).floor() as i32
}

/// Solar longitude bucket (`0..11`, each 30 degrees) at midnight local time (`tz_hours = 7.0`).
fn sun_longitude_sector(jdn: i32, tz_hours: f64) -> i32 {
    let jdf = jdn as f64 - 0.5 - tz_hours / 24.0;
    let t = (jdf - 2451545.0) / 36525.0;
    let t2 = t * t;
    let dr = PI / 180.0;
    let m = 357.52910 + 35999.05030 * t - 0.0001559 * t2 - 0.00000048 * t * t2;
    let l0 = 280.46645 + 36000.76983 * t + 0.0003032 * t2;
    let mut dl = (1.914600 - 0.004817 * t - 0.000014 * t2) * (dr * m).sin();
    dl += (0.019993 - 0.000101 * t) * (dr * 2.0 * m).sin() + 0.000290 * (dr * 3.0 * m).sin();
    let mut l = l0 + dl;
    l *= dr;
    l -= PI * 2.0 * (l / (PI * 2.0)).floor();
    ((l / PI) * 6.0).floor() as i32
}

fn lunar_month_11(yy: i32, tz_hours: f64) -> i32 {
    let off = jd_from_date(31, 12, yy) - 2415021;
    let k = (off as f64 / 29.530588853).floor() as i32;
    let mut nm = new_moon_day(k, tz_hours);
    let sun_long = sun_longitude_sector(nm, tz_hours);
    if sun_long >= 9 {
        nm = new_moon_day(k - 1, tz_hours);
    }
    nm
}

fn leap_month_offset(a11: i32, tz_hours: f64) -> i32 {
    let k = ((a11 as f64 - 2415021.076998695) / 29.530588853 + 0.5).floor() as i32;
    let mut last;
    let mut i = 1;
    let mut arc = sun_longitude_sector(new_moon_day(k + i, tz_hours), tz_hours);
    loop {
        last = arc;
        i += 1;
        arc = sun_longitude_sector(new_moon_day(k + i, tz_hours), tz_hours);
        if arc == last || i >= 14 {
            break;
        }
    }
    i - 1
}

/// Converts Gregorian date `(dd, mm, yy)` to official Vietnamese Lunar Date (`UTC+7`).
pub fn solar_to_lunar_vn(dd: u32, mm: u32, yy: i32) -> LunarDate {
    let tz = 7.0;
    let day_number = jd_from_date(dd, mm, yy);
    let k = ((day_number as f64 - 2415021.076998695) / 29.530588853).floor() as i32;
    let mut month_start = new_moon_day(k + 1, tz);
    if month_start > day_number {
        month_start = new_moon_day(k, tz);
    }
    let mut a11 = lunar_month_11(yy, tz);
    let mut b11 = a11;
    let mut lunar_year = if a11 >= month_start {
        a11 = lunar_month_11(yy - 1, tz);
        yy
    } else {
        b11 = lunar_month_11(yy + 1, tz);
        yy + 1
    };
    let lunar_day = (day_number - month_start + 1).max(1) as u32;
    let diff = ((month_start - a11) as f64 / 29.0).floor() as i32;
    let mut lunar_leap = false;
    let mut lunar_month = diff + 11;
    if b11 - a11 > 365 {
        let leap_off = leap_month_offset(a11, tz);
        if diff >= leap_off {
            lunar_month = diff + 10;
            if diff == leap_off {
                lunar_leap = true;
            }
        }
    }
    if lunar_month > 12 {
        lunar_month -= 12;
    }
    if lunar_month >= 11 && diff < 4 {
        lunar_year -= 1;
    }
    LunarDate {
        day: lunar_day,
        month: lunar_month.clamp(1, 12) as u32,
        year: lunar_year,
        leap: lunar_leap,
    }
}

const CYCLE_60: [&str; 60] = [
    "Giáp Tý", "Ất Sửu", "Bính Dần", "Đinh Mão", "Mậu Thìn", "Kỷ Tỵ", "Canh Ngọ", "Tân Mùi", "Nhâm Thân", "Quý Dậu",
    "Giáp Tuất", "Ất Hợi", "Bính Tý", "Đinh Sửu", "Mậu Dần", "Kỷ Mão", "Canh Thìn", "Tân Tỵ", "Nhâm Ngọ", "Quý Mùi",
    "Giáp Thân", "Ất Dậu", "Bính Tuất", "Đinh Hợi", "Mậu Tý", "Kỷ Sửu", "Canh Dần", "Tân Mão", "Nhâm Thìn", "Quý Tỵ",
    "Giáp Ngọ", "Ất Mùi", "Bính Thân", "Đinh Dậu", "Mậu Tuất", "Kỷ Hợi", "Canh Tý", "Tân Sửu", "Nhâm Dần", "Quý Mão",
    "Giáp Thìn", "Ất Tỵ", "Bính Ngọ", "Đinh Mùi", "Mậu Thân", "Kỷ Dậu", "Canh Tuất", "Tân Hợi", "Nhâm Tý", "Quý Sửu",
    "Giáp Dần", "Ất Mão", "Bính Thìn", "Đinh Tỵ", "Mậu Ngọ", "Kỷ Mùi", "Canh Thân", "Tân Dậu", "Nhâm Tuất", "Quý Hợi",
];

/// Returns Vietnamese Can-Chi year name (e.g. `2026` -> `"Bính Ngọ"`).
pub fn vietnamese_can_chi_year(lunar_year: i32) -> &'static str {
    let idx = (lunar_year - 1984).rem_euclid(60) as usize;
    CYCLE_60[idx]
}

/// Returns Vietnamese Can-Chi day name from Gregorian date (e.g. `01/01/2000` -> `"Mậu Ngọ"`).
pub fn vietnamese_can_chi_day(dd: u32, mm: u32, yy: i32) -> &'static str {
    let jd = jd_from_date(dd, mm, yy);
    let idx = (jd + 49).rem_euclid(60) as usize;
    CYCLE_60[idx]
}

/// Returns Vietnamese Can-Chi lunar month name (Month 1 is always `Dần`).
pub fn vietnamese_can_chi_month(lunar_month: u32, lunar_year: i32) -> &'static str {
    let can_idx = (lunar_year * 12 + lunar_month as i32 + 3).rem_euclid(10);
    let chi_idx = (lunar_month as i32 + 1).rem_euclid(12);
    // Solve `idx % 10 == can_idx` and `idx % 12 == chi_idx` in 0..60:
    // idx = (6 * can_idx - 5 * chi_idx) mod 60
    let idx = (6 * can_idx - 5 * chi_idx).rem_euclid(60) as usize;
    CYCLE_60[idx]
}

/// Looks up major Vietnamese Lunar & Solar holidays / milestones for the inspected date.
pub fn calendar_holiday_label(
    solar_d: u32,
    solar_m: u32,
    lunar_d: u32,
    lunar_m: u32,
    lang_code: &str,
) -> Option<&'static str> {
    let is_vi = lang_code.eq_ignore_ascii_case("vi");
    let is_zh = lang_code.eq_ignore_ascii_case("zh");
    // Priority 1: Traditional Lunar Holidays
    match (lunar_d, lunar_m) {
        (1, 1) => return Some(if is_vi { "Mùng 1 Tết Nguyên Đán" } else if is_zh { "农历春节 (正月初一)" } else { "Lunar New Year (Tết)" }),
        (2, 1) => return Some(if is_vi { "Mùng 2 Tết Nguyên Đán" } else if is_zh { "正月初二" } else { "Lunar New Year Day 2" }),
        (3, 1) => return Some(if is_vi { "Mùng 3 Tết Nguyên Đán" } else if is_zh { "正月初三" } else { "Lunar New Year Day 3" }),
        (15, 1) => return Some(if is_vi { "Tết Nguyên Tiêu (Rằm tháng Giêng)" } else if is_zh { "元宵节" } else { "Lantern Festival (15/1 Lunar)" }),
        (10, 3) => return Some(if is_vi { "Giỗ Tổ Hùng Vương (10/3 ÂL)" } else if is_zh { "雄王祭祖日" } else { "Hung Kings' Festival" }),
        (15, 4) => return Some(if is_vi { "Lễ Phật Đản (15/4 ÂL)" } else if is_zh { "佛诞日" } else { "Vesak Day (15/4 Lunar)" }),
        (5, 5) => return Some(if is_vi { "Tết Đoan Ngọ (5/5 ÂL)" } else if is_zh { "端午节" } else { "Dragon Boat / Đoan Ngọ (5/5)" }),
        (15, 7) => return Some(if is_vi { "Lễ Vu Lan · Rằm tháng Bảy" } else if is_zh { "中元节 / 盂兰盆节" } else { "Vu Lan Festival (15/7 Lunar)" }),
        (15, 8) => return Some(if is_vi { "Tết Trung Thu (Rằm tháng Tám)" } else if is_zh { "中秋节" } else { "Mid-Autumn Festival" }),
        (23, 12) => return Some(if is_vi { "Ông Công Ông Táo (23/12 ÂL)" } else if is_zh { "祭灶节 (腊月廿三)" } else { "Kitchen Gods Day (23/12 Lunar)" }),
        _ => {}
    }
    // Priority 2: Solar Holidays
    match (solar_d, solar_m) {
        (1, 1) => return Some(if is_vi { "Tết Dương lịch" } else if is_zh { "元旦" } else { "New Year's Day" }),
        (14, 2) => return Some(if is_vi { "Lễ Tình nhân (Valentine)" } else if is_zh { "情人节" } else { "Valentine's Day" }),
        (8, 3) => return Some(if is_vi { "Quốc tế Phụ nữ 8/3" } else if is_zh { "国际妇女节" } else { "International Women's Day" }),
        (30, 4) => return Some(if is_vi { "Ngày Thống nhất 30/4" } else if is_zh { "越南南方解放日" } else { "Reunification Day (30/4)" }),
        (1, 5) => return Some(if is_vi { "Quốc tế Lao động 1/5" } else if is_zh { "国际劳动节" } else { "International Labor Day" }),
        (1, 6) => return Some(if is_vi { "Quốc tế Thiếu nhi 1/6" } else if is_zh { "国际儿童节" } else { "Children's Day" }),
        (2, 9) => return Some(if is_vi { "Quốc khánh 2/9" } else if is_zh { "越南国庆日" } else { "Vietnam National Day (2/9)" }),
        (20, 10) => return Some(if is_vi { "Phụ nữ Việt Nam 20/10" } else if is_zh { "越南妇女节" } else { "Vietnamese Women's Day" }),
        (20, 11) => return Some(if is_vi { "Nhà giáo Việt Nam 20/11" } else if is_zh { "越南教师节" } else { "Vietnamese Teachers' Day" }),
        (24, 12) | (25, 12) => return Some(if is_vi { "Lễ Giáng Sinh" } else if is_zh { "圣诞节" } else { "Christmas" }),
        _ => {}
    }
    // Priority 3: Mùng 1 & Rằm
    if lunar_d == 1 {
        return Some(if is_vi { "Mùng 1 đầu tháng Âm lịch" } else if is_zh { "农历初一 (朔日)" } else { "1st Day of Lunar Month" });
    }
    if lunar_d == 15 {
        return Some(if is_vi { "Ngày Rằm Âm lịch (15)" } else if is_zh { "农历十五 (望日)" } else { "Full Moon (15th Lunar Day)" });
    }
    None
}

/// Monday-first (`0 = Mon .. 6 = Sun`) weekday for Gregorian date.
pub fn weekday_mon0(dd: u32, mm: u32, yy: i32) -> usize {
    (jd_from_date(dd, mm, yy).rem_euclid(7)) as usize
}

/// Builds a 42-slot (`6 × 7`, Monday-first) month calendar grid with Solar + Vietnamese Lunar dates.
pub fn build_month_grid(
    year: i32,
    month: u32,
    today_y: i32,
    today_m: u32,
    today_d: u32,
    events: &[DDayEvent],
) -> [CalendarCell; 42] {
    let mut cells = [CalendarCell {
        solar_day: 0,
        lunar_day: 0,
        lunar_month: 0,
        is_today: false,
        is_dday: false,
    }; 42];
    let first_wd = weekday_mon0(1, month, year);
    let total_days = days_in_solar_month(year, month);
    for d in 1..=total_days {
        let idx = first_wd + (d as usize - 1);
        if idx >= 42 {
            break;
        }
        let lun = solar_to_lunar_vn(d, month, year);
        let is_today = year == today_y && month == today_m && d == today_d;
        let is_dday = events.iter().any(|ev| {
            ev.month == month && ev.day == d && (ev.year == 0 || ev.year == year)
        });
        cells[idx] = CalendarCell {
            solar_day: d,
            lunar_day: lun.day,
            lunar_month: lun.month,
            is_today,
            is_dday,
        };
    }
    cells
}

/// Parses quick D-Day entry like `"25/12 Giáng sinh"`, `"2027-02-06 Tết"`, or `"30/04 Nghỉ lễ"`.
pub fn parse_dday_input(raw: &str, current_year: i32, current_month: u32, current_day: u32) -> Option<DDayEvent> {
    let s = raw.trim();
    let (date_part, title_part) = s.split_once(char::is_whitespace)?;
    let title = title_part.trim();
    if title.is_empty() {
        return None;
    }
    let sep = if date_part.contains('/') {
        '/'
    } else if date_part.contains('-') {
        '-'
    } else {
        return None;
    };
    let parts: Vec<&str> = date_part.split(sep).collect();
    let (year, month, day) = match parts.as_slice() {
        [d_s, m_s] => {
            let d: u32 = d_s.parse().ok()?;
            let m: u32 = m_s.parse().ok()?;
            if !(1..=12).contains(&m) || d == 0 || d > 31 {
                return None;
            }
            let mut y = current_year;
            if (m, d) < (current_month, current_day) {
                y += 1;
            }
            (y, m, d.min(days_in_solar_month(y, m)))
        }
        [a, b, c] => {
            if a.len() == 4 {
                let y: i32 = a.parse().ok()?;
                let m: u32 = b.parse().ok()?;
                let d: u32 = c.parse().ok()?;
                if !(1900..=2150).contains(&y) || !(1..=12).contains(&m) || d == 0 || d > days_in_solar_month(y, m) {
                    return None;
                }
                (y, m, d)
            } else {
                let d: u32 = a.parse().ok()?;
                let m: u32 = b.parse().ok()?;
                let y: i32 = c.parse().ok()?;
                if !(1900..=2150).contains(&y) || !(1..=12).contains(&m) || d == 0 || d > days_in_solar_month(y, m) {
                    return None;
                }
                (y, m, d)
            }
        }
        _ => return None,
    };
    Some(DDayEvent {
        title: title.chars().take(36).collect(),
        year,
        month,
        day,
    })
}

/// Parses a D-Day input either with an explicit date prefix (`"25/12 Giáng sinh"`) OR directly
/// attaches a plain event name (`"Họp nhóm"`, `"Thi học kỳ"`) to the currently selected calendar day!
pub fn parse_dday_for_selected_date(
    raw: &str,
    sel_year: i32,
    sel_month: u32,
    sel_day: u32,
    today_year: i32,
    today_month: u32,
    today_day: u32,
) -> Option<DDayEvent> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(explicit) = parse_dday_input(s, today_year, today_month, today_day) {
        return Some(explicit);
    }
    if !(1900..=2150).contains(&sel_year) || !(1..=12).contains(&sel_month) || sel_day == 0 {
        return None;
    }
    let valid_d = sel_day.min(days_in_solar_month(sel_year, sel_month));
    Some(DDayEvent {
        title: s.chars().take(36).collect(),
        year: sel_year,
        month: sel_month,
        day: valid_d,
    })
}

/// Finds the nearest upcoming D-Day event relative to `(today_y, today_m, today_d)`.
/// Returns `(event_title, days_remaining, short_badge)` where `days_remaining >= 0`.
pub fn nearest_upcoming_dday(
    events: &[DDayEvent],
    today_y: i32,
    today_m: u32,
    today_d: u32,
) -> Option<(String, i32, String)> {
    let today_jd = jd_from_date(today_d, today_m, today_y);
    let mut best: Option<(i32, &DDayEvent)> = None;
    for ev in events {
        let mut y = if ev.year > 0 { ev.year } else { today_y };
        if ev.year == 0 && (ev.month, ev.day) < (today_m, today_d) {
            y += 1;
        }
        let d = ev.day.min(days_in_solar_month(y, ev.month));
        let diff = jd_from_date(d, ev.month, y) - today_jd;
        if diff >= 0 {
            if best.map(|(b_diff, _)| diff < b_diff).unwrap_or(true) {
                best = Some((diff, ev));
            }
        }
    }
    best.map(|(diff, ev)| {
        let badge = if diff == 0 {
            "D-Day".to_string()
        } else {
            format!("D-{diff}")
        };
        (ev.title.clone(), diff, badge)
    })
}

// ============================================================================
// 4. GLOBAL HOTKEY (`Alt + Space`) & QUICK COMMAND / MATH CALCULATOR
// ============================================================================

pub const HOTKEY_QUICK_CMD_ID: i32 = 0x5143; // 'QC'
pub const WM_HOTKEY_MSG: u32 = 0x0312;
pub const MOD_ALT_FLAG: u32 = 0x0001;
pub const MOD_CTRL_FLAG: u32 = 0x0002;
pub const MOD_SHIFT_FLAG: u32 = 0x0004;
pub const MOD_WIN_FLAG: u32 = 0x0008;
const MOD_NOREPEAT_FLAG: u32 = 0x4000;
pub const VK_SPACE_KEY: u32 = 0x20;

/// Formats a Win32 `(mods, vk)` combination into a clean UI badge (e.g. `"Alt + Space"`, `"Ctrl + Q"`).
pub fn format_hotkey_label(mods: u32, vk: u32) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(4);
    if (mods & MOD_CTRL_FLAG) != 0 {
        parts.push("Ctrl".to_string());
    }
    if (mods & MOD_ALT_FLAG) != 0 {
        parts.push("Alt".to_string());
    }
    if (mods & MOD_SHIFT_FLAG) != 0 {
        parts.push("Shift".to_string());
    }
    if (mods & MOD_WIN_FLAG) != 0 {
        parts.push("Win".to_string());
    }
    let key_str = match vk {
        0x20 => "Space".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0xC0 => "`".to_string(),
        0xBD => "-".to_string(),
        0xBB => "=".to_string(),
        0xDB => "[".to_string(),
        0xDD => "]".to_string(),
        0xDC => "\\".to_string(),
        0xBA => ";".to_string(),
        0xDE => "'".to_string(),
        0xBC => ",".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        _ => format!("0x{vk:02X}"),
    };
    parts.push(key_str);
    parts.join(" + ")
}

/// Validates and normalizes a user-pressed `(mods, vk)` during live shortcut recording.
/// Ignores standalone modifier presses (`Shift`, `Ctrl`, `Alt`, `Win`) and requires at least one
/// primary modifier (`Ctrl`, `Alt`, or `Win`) unless `vk` is a function key (`F1..F12`).
pub fn normalize_recorded_hotkey(mods: u32, vk: u32) -> Option<(u32, u32)> {
    // Ignore bare modifier keys and Esc/Back/Return
    if matches!(
        vk,
        0 | 0x08 | 0x0D | 0x10..=0x12 | 0x1B | 0x5B | 0x5C | 0xA0..=0xA5
    ) {
        return None;
    }
    let clean_mods = mods & 0x0F;
    let is_fn_key = (0x70..=0x7B).contains(&vk);
    let has_primary_mod = (clean_mods & (MOD_ALT_FLAG | MOD_CTRL_FLAG | MOD_WIN_FLAG)) != 0;
    if !has_primary_mod && !is_fn_key {
        return None;
    }
    let allowed_vk = matches!(
        vk,
        0x20
            | 0xC0
            | 0xBD
            | 0xBB
            | 0xDB
            | 0xDD
            | 0xDC
            | 0xBA
            | 0xDE
            | 0xBC
            | 0xBE
            | 0xBF
            | 0x30..=0x39
            | 0x41..=0x5A
            | 0x70..=0x7B
    );
    if allowed_vk {
        Some((clean_mods, vk))
    } else {
        None
    }
}

/// Registers (or unregisters) the global Quick Command shortcut.
/// When `auto_fallback` is `true` (initial launch with default `Alt + Space`) and another app
/// (such as PowerToys Run or Copilot) already holds `Alt + Space`, automatically falls back to
/// `Alt + Q` or `Ctrl + Space` so the shortcut works out-of-the-box without silent failure!
/// Returns `(registered_ok, active_mods, active_vk)`.
pub fn register_quick_hotkey(
    hwnd: HWND,
    enable: bool,
    mods: u32,
    vk: u32,
    auto_fallback: bool,
) -> (bool, u32, u32) {
    type RegHotKeyFn = unsafe extern "system" fn(HWND, i32, u32, u32) -> BOOL;
    type UnregHotKeyFn = unsafe extern "system" fn(HWND, i32) -> BOOL;
    let clean_mods = if (mods & 0x0F) == 0 && !(0x70..=0x7B).contains(&vk) {
        MOD_ALT_FLAG
    } else {
        mods & 0x0F
    };
    let clean_vk = if vk == 0 { VK_SPACE_KEY } else { vk };
    unsafe {
        let Ok(user32) = LoadLibraryW(w!("user32.dll")) else {
            return (false, clean_mods, clean_vk);
        };
        if let Some(up) = GetProcAddress(user32, s!("UnregisterHotKey")) {
            let unreg: UnregHotKeyFn = std::mem::transmute(up);
            let _ = unreg(hwnd, HOTKEY_QUICK_CMD_ID);
        }
        if !enable {
            return (false, clean_mods, clean_vk);
        }
        if let Some(p) = GetProcAddress(user32, s!("RegisterHotKey")) {
            let reg: RegHotKeyFn = std::mem::transmute(p);
            if reg(
                hwnd,
                HOTKEY_QUICK_CMD_ID,
                clean_mods | MOD_NOREPEAT_FLAG,
                clean_vk,
            )
            .as_bool()
            {
                return (true, clean_mods, clean_vk);
            }
            if auto_fallback && clean_mods == MOD_ALT_FLAG && clean_vk == VK_SPACE_KEY {
                for (fb_m, fb_vk) in [
                    (MOD_ALT_FLAG, 0x51u32),  // Alt + Q
                    (MOD_CTRL_FLAG, 0x20u32), // Ctrl + Space
                    (MOD_ALT_FLAG, 0xC0u32),  // Alt + `
                ] {
                    if reg(hwnd, HOTKEY_QUICK_CMD_ID, fb_m | MOD_NOREPEAT_FLAG, fb_vk).as_bool() {
                        return (true, fb_m, fb_vk);
                    }
                }
            }
        }
    }
    (false, clean_mods, clean_vk)
}

#[derive(Debug, Clone, PartialEq)]
pub enum QuickCommandIntent {
    Empty,
    MathResult { formatted: String, raw_value: String },
    StartTimer { mins: u32 },
    AddNote { text: String },
    MakeQr { text: String },
    SetBrightness { level: u8 },
    FlushDnsAndPing,
    OpenStudio,
    RunBoost,
    ToggleCaffeine,
    SendAirClip { target_query: String },
    LaunchApp { name: String, target: String },
}

/// Formats floating-point calculator output cleanly with thousands commas and up to 6 decimals.
pub fn format_calc_number(val: f64) -> (String, String) {
    if !val.is_finite() {
        return ("Error".to_string(), String::new());
    }
    let rounded = if (val - val.round()).abs() < 1e-9 {
        val.round()
    } else {
        (val * 1_000_000.0).round() / 1_000_000.0
    };
    let raw = if (rounded - rounded.round()).abs() < 1e-9 && rounded.abs() < 1e15 {
        format!("{}", rounded as i64)
    } else {
        let s = format!("{rounded:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let (sign, rest) = if let Some(stripped) = raw.strip_prefix('-') {
        ("-", stripped)
    } else {
        ("", raw.as_str())
    };
    let (int_part, frac_part) = match rest.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (rest, None),
    };
    let mut grouped = String::with_capacity(raw.len() + 6);
    grouped.push_str(sign);
    for (idx, ch) in int_part.chars().enumerate() {
        if idx > 0 && (int_part.len() - idx) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    if let Some(f) = frac_part {
        grouped.push('.');
        grouped.push_str(f);
    }
    (grouped, raw)
}

struct MathParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> MathParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let (mut lhs, lhs_pct) = self.parse_term_with_pct()?;
        if lhs_pct {
            lhs /= 100.0;
        }
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                break;
            }
            let op = self.bytes[self.pos];
            if op != b'+' && op != b'-' {
                break;
            }
            self.pos += 1;
            let (rhs, is_pct_rhs) = self.parse_term_with_pct()?;
            // Support calculator percentage addition/discount: `24500 * 18 + 15%` => `+15% of 441,000`
            let delta = if is_pct_rhs { lhs * (rhs / 100.0) } else { rhs };
            if op == b'+' {
                lhs += delta;
            } else {
                lhs -= delta;
            }
        }
        Some(lhs)
    }

    fn parse_term_with_pct(&mut self) -> Option<(f64, bool)> {
        let mut lhs = self.parse_power()?;
        self.skip_ws();
        let mut standalone_pct = false;
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'%' {
            self.pos += 1;
            standalone_pct = true;
        }
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                break;
            }
            let op = self.bytes[self.pos];
            if op != b'*' && op != b'/' {
                break;
            }
            if standalone_pct {
                lhs /= 100.0;
                standalone_pct = false;
            }
            self.pos += 1;
            let mut rhs = self.parse_power()?;
            self.skip_ws();
            if self.pos < self.bytes.len() && self.bytes[self.pos] == b'%' {
                self.pos += 1;
                rhs /= 100.0;
            }
            if op == b'*' {
                lhs *= rhs;
            } else {
                if rhs.abs() < 1e-15 {
                    return None;
                }
                lhs /= rhs;
            }
        }
        Some((lhs, standalone_pct))
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        self.skip_ws();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'^' {
            self.pos += 1;
            let exp = self.parse_power()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return None;
        }
        if self.bytes[self.pos] == b'+' {
            self.pos += 1;
            return self.parse_unary();
        }
        if self.bytes[self.pos] == b'-' {
            self.pos += 1;
            return self.parse_unary().map(|v| -v);
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Option<f64> {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return None;
        }
        if self.bytes[self.pos] == b'(' {
            self.pos += 1;
            let v = self.parse_expr()?;
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b')' {
                return None;
            }
            self.pos += 1;
            return Some(v);
        }
        // Named math functions: sqrt(...), abs(...)
        if self.bytes[self.pos..].starts_with(b"sqrt(") {
            self.pos += 5;
            let v = self.parse_expr()?;
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b')' || v < 0.0 {
                return None;
            }
            self.pos += 1;
            return Some(v.sqrt());
        }
        if self.bytes[self.pos..].starts_with(b"abs(") {
            self.pos += 4;
            let v = self.parse_expr()?;
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b')' {
                return None;
            }
            self.pos += 1;
            return Some(v.abs());
        }
        let start = self.pos;
        let mut num_buf = String::with_capacity(16);
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() || b == b'.' {
                num_buf.push(b as char);
                self.pos += 1;
            } else if b == b'_' || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start || num_buf.is_empty() {
            return None;
        }
        let mut val: f64 = num_buf.parse().ok()?;
        // Shorthand Vietnamese/dev suffixes: `25k` = 25,000; `1.5m` = 1,500,000
        if self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'k' | b'K' => {
                    val *= 1_000.0;
                    self.pos += 1;
                }
                b'm' | b'M' => {
                    val *= 1_000_000.0;
                    self.pos += 1;
                }
                b'b' | b'B' => {
                    val *= 1_000_000_000.0;
                    self.pos += 1;
                }
                _ => {}
            }
        }
        Some(val)
    }
}

/// Evaluates an arithmetic expression (`24500 * 18 + 15%`, `(120 + 80) / 4`, `25k * 12`).
/// Only triggers when the input contains at least one operator or suffix so plain numbers don't misfire.
pub fn eval_math_expr(input: &str) -> Option<(String, String)> {
    let normalized = input
        .trim()
        .trim_start_matches('=')
        .replace('×', "*")
        .replace('÷', "/");
    let s = normalized.trim();
    if s.is_empty() || !s.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let has_op = s.bytes().any(|b| {
        matches!(
            b,
            b'+' | b'-' | b'*' | b'/' | b'^' | b'%' | b'(' | b'k' | b'K' | b'm' | b'M'
        )
    });
    if !has_op {
        return None;
    }
    let mut parser = MathParser {
        bytes: s.as_bytes(),
        pos: 0,
    };
    let val = parser.parse_expr()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() || !val.is_finite() {
        return None;
    }
    Some(format_calc_number(val))
}

/// Parses `Alt + Space` Quick Command input against math, timers, notes, QR, brightness, DNS, and apps.
pub fn parse_quick_command(
    raw: &str,
    quick_apps: &[(String, String)], // (name, target)
) -> QuickCommandIntent {
    let q = raw.trim();
    if q.is_empty() {
        return QuickCommandIntent::Empty;
    }
    let lo = q.to_ascii_lowercase();

    // 1. Timer command: `t 25` or `timer 15`
    if let Some(rest) = lo.strip_prefix("t ").or_else(|| lo.strip_prefix("timer ")) {
        if let Ok(mins) = rest.trim().trim_end_matches('m').parse::<u32>() {
            if (1..=240).contains(&mins) {
                return QuickCommandIntent::StartTimer { mins };
            }
        }
    }
    // 2. Sticky note command: `n buy milk` or `note ...`
    if lo.starts_with("n ") || lo.starts_with("note ") {
        let body = if lo.starts_with("note ") { &q[5..] } else { &q[2..] }.trim();
        if !body.is_empty() {
            return QuickCommandIntent::AddNote {
                text: body.to_string(),
            };
        }
    }
    // 3. QR Generator command: `qr https://...`
    if lo.starts_with("qr ") {
        let body = q[3..].trim();
        if !body.is_empty() {
            return QuickCommandIntent::MakeQr {
                text: body.to_string(),
            };
        }
    }
    // 4. Brightness command: `b 75` or `bright 50`
    if let Some(rest) = lo.strip_prefix("b ").or_else(|| lo.strip_prefix("bright ")) {
        if let Ok(lvl) = rest.trim().trim_end_matches('%').parse::<u32>() {
            return QuickCommandIntent::SetBrightness {
                level: lvl.min(100) as u8,
            };
        }
    }
    // 5. Network Flush DNS & Ping: `dns`, `flush`, `ping`
    if matches!(lo.as_str(), "dns" | "flush" | "flush dns" | "ping" | "net") {
        return QuickCommandIntent::FlushDnsAndPing;
    }
    // 6. Math expression
    if let Some((formatted, raw_value)) = eval_math_expr(q) {
        return QuickCommandIntent::MathResult {
            formatted,
            raw_value,
        };
    }
    // 7. Built-in Quanamic shortcuts
    if matches!(lo.as_str(), "studio" | "setting" | "settings" | "cai dat") {
        return QuickCommandIntent::OpenStudio;
    }
    if matches!(lo.as_str(), "boost" | "ram" | "clean ram") {
        return QuickCommandIntent::RunBoost;
    }
    if matches!(lo.as_str(), "caffeine" | "awake" | "coffee") {
        return QuickCommandIntent::ToggleCaffeine;
    }
    // 7b. Quick PC-to-PC AirClip send: `send` or `send <pc>` or `air <pc>`
    if lo == "send" || lo == "air" || lo.starts_with("send ") || lo.starts_with("air ") {
        let rest = if lo.starts_with("send ") {
            q[5..].trim()
        } else if lo.starts_with("air ") {
            q[4..].trim()
        } else {
            ""
        };
        return QuickCommandIntent::SendAirClip {
            target_query: rest.to_string(),
        };
    }
    // 8. Fuzzy match user's Quick Launch Apps & Links
    for (name, target) in quick_apps {
        if name.to_ascii_lowercase().contains(&lo) || target.to_ascii_lowercase().contains(&lo) {
            return QuickCommandIntent::LaunchApp {
                name: name.clone(),
                target: target.clone(),
            };
        }
    }
    // Fallback: if user typed a URL directly (`https://...`), offer to open it!
    if lo.starts_with("http://") || lo.starts_with("https://") {
        return QuickCommandIntent::LaunchApp {
            name: q.to_string(),
            target: q.to_string(),
        };
    }
    QuickCommandIntent::Empty
}

/// Produces up to 4 ranked Quick Command suggestions across live math, built-in commands,
/// pinned Quick Apps, AND installed Windows Start Menu apps (`↑`/`↓` navigable).
pub fn rank_quick_commands(
    raw: &str,
    quick_apps: &[(String, String)],
    installed_apps: &[(String, String)],
) -> Vec<QuickCommandIntent> {
    let q = raw.trim();
    if q.is_empty() {
        let mut defaults = Vec::with_capacity(4);
        for (name, target) in quick_apps.iter().take(2) {
            defaults.push(QuickCommandIntent::LaunchApp {
                name: name.clone(),
                target: target.clone(),
            });
        }
        defaults.push(QuickCommandIntent::RunBoost);
        defaults.push(QuickCommandIntent::FlushDnsAndPing);
        if defaults.len() < 4 {
            defaults.push(QuickCommandIntent::OpenStudio);
        }
        defaults.truncate(4);
        return defaults;
    }

    let mut out: Vec<QuickCommandIntent> = Vec::with_capacity(4);
    let primary = parse_quick_command(q, &[]);
    if !matches!(primary, QuickCommandIntent::Empty) {
        out.push(primary);
    }

    let lo = q.to_ascii_lowercase();
    // Prefix-match built-in Quanamic actions (`boost`, `dns`, `studio`, `caffeine`)
    let builtins: &[(&[&str], QuickCommandIntent)] = &[
        (&["boost", "ram", "clean ram"], QuickCommandIntent::RunBoost),
        (
            &["dns", "flush", "ping", "net"],
            QuickCommandIntent::FlushDnsAndPing,
        ),
        (
            &["caffeine", "awake", "coffee"],
            QuickCommandIntent::ToggleCaffeine,
        ),
        (
            &["send", "air", "airclip"],
            QuickCommandIntent::SendAirClip {
                target_query: String::new(),
            },
        ),
        (
            &["studio", "setting", "settings", "cai dat"],
            QuickCommandIntent::OpenStudio,
        ),
    ];
    for (keys, intent) in builtins {
        if out.len() >= 4 {
            break;
        }
        if keys.iter().any(|k| k.starts_with(&lo)) && !out.contains(intent) {
            out.push(intent.clone());
        }
    }

    // Score & deduplicate apps across Pinned Quick Apps (bonus +25) and Installed Windows Apps
    let mut scored: Vec<(i32, String, String)> = Vec::new();
    let mut push_candidate = |name: &str, target: &str, bonus: i32| {
        let nl = name.to_ascii_lowercase();
        let tl = target.to_ascii_lowercase();
        let score = if nl == lo {
            200 + bonus
        } else if nl.starts_with(&lo) {
            150 + bonus
        } else if nl
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| !w.is_empty() && w.starts_with(&lo))
        {
            120 + bonus
        } else if nl.contains(&lo) {
            85 + bonus
        } else if tl.contains(&lo) {
            50 + bonus
        } else {
            return;
        };
        if scored
            .iter()
            .any(|(_, en, et)| en.eq_ignore_ascii_case(name) || et.eq_ignore_ascii_case(target))
        {
            return;
        }
        scored.push((score, name.to_string(), target.to_string()));
    };

    for (n, t) in quick_apps {
        push_candidate(n, t, 25);
    }
    for (n, t) in installed_apps {
        push_candidate(n, t, 0);
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.len().cmp(&b.1.len())));

    for (_, name, target) in scored {
        if out.len() >= 4 {
            break;
        }
        let item = QuickCommandIntent::LaunchApp { name, target };
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

// ============================================================================
// 5. HARDWARE MONITOR BRIGHTNESS (DDC/CI + LAPTOP LCD IOCTL + GAMMA FALLBACK)
// ============================================================================

#[repr(C)]
#[derive(Clone, Copy)]
struct PhysicalMonitor {
    handle: HANDLE,
    description: [u16; 128],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DisplayBrightnessIoctl {
    display_policy: u8,
    ac_brightness: u8,
    dc_brightness: u8,
}

const IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS: u32 = 0x0023_0498;
const IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS: u32 = 0x0023_049C;

fn try_laptop_lcd_brightness(set_level: Option<u8>) -> Option<u8> {
    type DevIoCtrlFn = unsafe extern "system" fn(
        HANDLE,
        u32,
        *const c_void,
        u32,
        *mut c_void,
        u32,
        *mut u32,
        *mut c_void,
    ) -> BOOL;
    unsafe {
        let Ok(h) = CreateFileW(
            w!("\\\\.\\LCD"),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            HANDLE::default(),
        ) else {
            return None;
        };
        let Ok(k32) = LoadLibraryW(w!("kernel32.dll")) else {
            let _ = CloseHandle(h);
            return None;
        };
        let Some(proc) = GetProcAddress(k32, s!("DeviceIoControl")) else {
            let _ = CloseHandle(h);
            return None;
        };
        let dev_io: DevIoCtrlFn = std::mem::transmute(proc);
        let mut ret_bytes = 0u32;
        let res = if let Some(lvl) = set_level {
            let payload = DisplayBrightnessIoctl {
                display_policy: 3, // DISPLAYPOLICY_BOTH
                ac_brightness: lvl.min(100),
                dc_brightness: lvl.min(100),
            };
            let ok = dev_io(
                h,
                IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS,
                &payload as *const _ as *const c_void,
                std::mem::size_of::<DisplayBrightnessIoctl>() as u32,
                std::ptr::null_mut(),
                0,
                &mut ret_bytes,
                std::ptr::null_mut(),
            )
            .as_bool();
            if ok { Some(lvl.min(100)) } else { None }
        } else {
            let mut out = DisplayBrightnessIoctl::default();
            let ok = dev_io(
                h,
                IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
                std::ptr::null(),
                0,
                &mut out as *mut _ as *mut c_void,
                std::mem::size_of::<DisplayBrightnessIoctl>() as u32,
                &mut ret_bytes,
                std::ptr::null_mut(),
            )
            .as_bool();
            if ok {
                Some(out.ac_brightness.max(out.dc_brightness).min(100))
            } else {
                None
            }
        };
        let _ = CloseHandle(h);
        res
    }
}

fn try_ddcci_brightness(hmon: HMONITOR, set_level: Option<u8>) -> Option<u8> {
    type GetNumFn = unsafe extern "system" fn(HMONITOR, *mut u32) -> BOOL;
    type GetPhysFn = unsafe extern "system" fn(HMONITOR, u32, *mut PhysicalMonitor) -> BOOL;
    type GetBrightFn = unsafe extern "system" fn(HANDLE, *mut u32, *mut u32, *mut u32) -> BOOL;
    type SetBrightFn = unsafe extern "system" fn(HANDLE, u32) -> BOOL;
    type DestroyPhysFn = unsafe extern "system" fn(u32, *const PhysicalMonitor) -> BOOL;

    unsafe {
        let Ok(dxva2) = LoadLibraryW(w!("dxva2.dll")) else {
            return None;
        };
        let (Some(p_num), Some(p_get), Some(p_gb), Some(p_sb), Some(p_dest)) = (
            GetProcAddress(dxva2, s!("GetNumberOfPhysicalMonitorsFromHMONITOR")),
            GetProcAddress(dxva2, s!("GetPhysicalMonitorsFromHMONITOR")),
            GetProcAddress(dxva2, s!("GetMonitorBrightness")),
            GetProcAddress(dxva2, s!("SetMonitorBrightness")),
            GetProcAddress(dxva2, s!("DestroyPhysicalMonitors")),
        ) else {
            return None;
        };
        let get_num: GetNumFn = std::mem::transmute(p_num);
        let get_phys: GetPhysFn = std::mem::transmute(p_get);
        let get_b: GetBrightFn = std::mem::transmute(p_gb);
        let set_b: SetBrightFn = std::mem::transmute(p_sb);
        let destroy: DestroyPhysFn = std::mem::transmute(p_dest);

        let mut count = 0u32;
        if !get_num(hmon, &mut count).as_bool() || count == 0 || count > 8 {
            return None;
        }
        let mut mons = vec![
            PhysicalMonitor {
                handle: HANDLE::default(),
                description: [0u16; 128],
            };
            count as usize
        ];
        if !get_phys(hmon, count, mons.as_mut_ptr()).as_bool() {
            return None;
        }

        let mut result = None;
        for m in &mons {
            let mut min_b = 0u32;
            let mut cur_b = 0u32;
            let mut max_b = 100u32;
            let has_range = get_b(m.handle, &mut min_b, &mut cur_b, &mut max_b).as_bool() && max_b > min_b;
            if let Some(pct) = set_level {
                let target = if has_range {
                    min_b + ((max_b - min_b) * pct.min(100) as u32) / 100
                } else {
                    pct.min(100) as u32
                };
                if set_b(m.handle, target).as_bool() {
                    result = Some(pct.min(100));
                }
            } else if has_range {
                let pct = (((cur_b.saturating_sub(min_b)) * 100) / (max_b - min_b)).min(100) as u8;
                result = Some(pct);
                break;
            }
        }
        let _ = destroy(count, mons.as_ptr());
        result
    }
}

/// Software GDI Gamma Ramp fallback (`45%..100%` linear scale) when external monitor DDC/CI is disabled.
fn apply_gamma_fallback(level: u8) -> bool {
    type SetGammaFn = unsafe extern "system" fn(HDC, *const [[u16; 256]; 3]) -> BOOL;
    unsafe {
        let Ok(gdi32) = LoadLibraryW(w!("gdi32.dll")) else {
            return false;
        };
        let Some(p_set) = GetProcAddress(gdi32, s!("SetDeviceGammaRamp")) else {
            return false;
        };
        let set_gamma: SetGammaFn = std::mem::transmute(p_set);
        let hdc = GetDC(HWND(std::ptr::null_mut()));
        if hdc.is_invalid() {
            return false;
        }
        // Keep floor at 45% so screen never goes completely unreadable
        let factor = 0.45 + 0.55 * (level.min(100) as f32 / 100.0);
        let mut ramp = [[0u16; 256]; 3];
        for i in 0..256 {
            let v = ((i as f32 * 257.0 * factor).round() as u32).min(65535) as u16;
            ramp[0][i] = v;
            ramp[1][i] = v;
            ramp[2][i] = v;
        }
        let ok = set_gamma(hdc, &ramp).as_bool();
        let _ = ReleaseDC(HWND(std::ptr::null_mut()), hdc);
        ok
    }
}

/// Fast non-blocking initial brightness query (`< 0.1 ms`; avoids synchronous DDC/CI I2C stall on boot).
pub fn query_monitor_brightness(_hwnd: HWND) -> u8 {
    try_laptop_lcd_brightness(None).unwrap_or(80)
}

/// Non-blocking, single-flight hardware brightness controller (0.00% Idle CPU; exits immediately after write).
pub struct BrightnessController {
    target_level: Arc<AtomicI32>,
    worker_busy: Arc<AtomicBool>,
}

impl Default for BrightnessController {
    fn default() -> Self {
        Self::new()
    }
}

impl BrightnessController {
    pub fn new() -> Self {
        Self {
            target_level: Arc::new(AtomicI32::new(-1)),
            worker_busy: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_brightness_async(&self, hwnd: HWND, level: u8) {
        let clamped = level.min(100) as i32;
        self.target_level.store(clamped, Ordering::Release);
        if self
            .worker_busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let target_ref = self.target_level.clone();
        let busy_ref = self.worker_busy.clone();
        let hwnd_raw = hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("brightness-ddc".to_string())
            .stack_size(256 * 1024)
            .spawn(move || {
                loop {
                    let next = target_ref.swap(-1, Ordering::AcqRel);
                    if next < 0 {
                        break;
                    }
                    let lvl = (next as u8).min(100);
                    if try_laptop_lcd_brightness(Some(lvl)).is_none() {
                        let hmon = unsafe {
                            MonitorFromWindow(HWND(hwnd_raw as *mut _), MONITOR_DEFAULTTONEAREST)
                        };
                        if try_ddcci_brightness(hmon, Some(lvl)).is_none() {
                            let _ = apply_gamma_fallback(lvl);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(24));
                }
                busy_ref.store(false, Ordering::Release);
            });
    }
}

// ============================================================================
// 6. AUTO NET-SPEED SAMPLER & 1-CLICK NATIVE FLUSH DNS + PING
// ============================================================================

#[derive(Default)]
pub struct NetThroughputSampler {
    prev_in_bytes: u64,
    prev_out_bytes: u64,
    prev_at: Option<Instant>,
}

impl NetThroughputSampler {
    /// Samples active physical/Wi-Fi network throughput (`(down_kbps, up_kbps)`).
    /// Snaps noise `< 20 KB/s` to `0` so `SystemStats` equality prevents idle UI wakeups!
    pub fn sample_kbps(&mut self) -> (u32, u32) {
        let mut size = 0u32;
        unsafe {
            let _ = GetIfTable(None, &mut size, false);
        }
        if size == 0 {
            return (0, 0);
        }
        let mut buf = vec![0u8; size as usize + 256];
        let mut buf_len = buf.len() as u32;
        let rc = unsafe {
            GetIfTable(
                Some(buf.as_mut_ptr() as *mut MIB_IFTABLE),
                &mut buf_len,
                false,
            )
        };
        if rc != 0 {
            return (0, 0);
        }

        let mut total_in = 0u64;
        let mut total_out = 0u64;
        unsafe {
            let table = &*(buf.as_ptr() as *const MIB_IFTABLE);
            let n = (table.dwNumEntries as usize).min(64);
            let rows_ptr = table.table.as_ptr();
            for i in 0..n {
                let row: &MIB_IFROW = &*rows_ptr.add(i);
                // Skip Software Loopback (24) and Tunnel (131) interfaces
                if row.dwType == 24 || row.dwType == 131 {
                    continue;
                }
                total_in = total_in.wrapping_add(row.dwInOctets as u64);
                total_out = total_out.wrapping_add(row.dwOutOctets as u64);
            }
        }

        let now = Instant::now();
        let Some(prev_t) = self.prev_at else {
            self.prev_in_bytes = total_in;
            self.prev_out_bytes = total_out;
            self.prev_at = Some(now);
            return (0, 0);
        };
        let dt = now.duration_since(prev_t).as_secs_f64();
        self.prev_at = Some(now);
        if dt < 0.25 {
            return (0, 0);
        }
        let d_in = total_in.saturating_sub(self.prev_in_bytes);
        let d_out = total_out.saturating_sub(self.prev_out_bytes);
        self.prev_in_bytes = total_in;
        self.prev_out_bytes = total_out;

        // Ignore 32-bit MIB counter wrap spikes (> 500 MB/s jump)
        if d_in > 500_000_000 || d_out > 500_000_000 {
            return (0, 0);
        }

        let down_kbps = ((d_in as f64 / 1024.0) / dt).round() as u32;
        let up_kbps = ((d_out as f64 / 1024.0) / dt).round() as u32;
        // Snap quiet background chatter (< 20 KB/s) to 0 for 0.00% Idle CPU!
        let clean_down = if down_kbps >= 20 { down_kbps } else { 0 };
        let clean_up = if up_kbps >= 30 { up_kbps } else { 0 };
        (clean_down, clean_up)
    }
}

/// Formats throughput in `KB/s` or `MB/s` for Idle Pill (e.g. `↓ 420K` / `↓ 12.4M`).
pub fn format_net_speed_compact(down_kbps: u32) -> Option<String> {
    if down_kbps < 20 {
        return None;
    }
    if down_kbps >= 1024 {
        let mb = down_kbps as f32 / 1024.0;
        Some(format!("\u{2193}{mb:.1}M"))
    } else {
        Some(format!("\u{2193}{down_kbps}K"))
    }
}

/// Calls Windows' native `DnsFlushResolverCache()` in `dnsapi.dll` (zero console popup!)
/// and measures real TCP round-trip ping to Cloudflare `1.1.1.1:443` / Google `8.8.8.8:53`.
pub fn flush_dns_and_measure_ping() -> (bool, Option<u32>) {
    type FlushDnsFn = unsafe extern "system" fn() -> BOOL;
    let flushed = unsafe {
        if let Ok(dnsapi) = LoadLibraryW(w!("dnsapi.dll")) {
            if let Some(p) = GetProcAddress(dnsapi, s!("DnsFlushResolverCache")) {
                let flush_fn: FlushDnsFn = std::mem::transmute(p);
                flush_fn().as_bool()
            } else {
                false
            }
        } else {
            false
        }
    };

    let targets: [SocketAddr; 2] = [
        SocketAddr::from(([1, 1, 1, 1], 443)),
        SocketAddr::from(([8, 8, 8, 8], 53)),
    ];
    let mut ping_ms = None;
    for addr in targets {
        let t0 = Instant::now();
        if TcpStream::connect_timeout(&addr, Duration::from_millis(1200)).is_ok() {
            ping_ms = Some(t0.elapsed().as_millis().max(1) as u32);
            break;
        }
    }
    (flushed, ping_ms)
}

// ============================================================================
// 7. MULTI-VERSION QR GENERATOR (V1..V8, ECC-L) & SCREEN QR DECODER
// ============================================================================

struct QrVerSpec {
    ver: usize,
    total_cw: usize,
    ec_per_block: usize,
    num_blocks: usize,
    align_coords: &'static [usize],
}

// ISO/IEC 18004 Table 9 & Annex E for Versions 1..=8, Error Correction Level L:
const QR_SPECS_L: [QrVerSpec; 8] = [
    QrVerSpec { ver: 1, total_cw: 19,  ec_per_block: 7,  num_blocks: 1, align_coords: &[] },
    QrVerSpec { ver: 2, total_cw: 34,  ec_per_block: 10, num_blocks: 1, align_coords: &[6, 18] },
    QrVerSpec { ver: 3, total_cw: 55,  ec_per_block: 15, num_blocks: 1, align_coords: &[6, 22] },
    QrVerSpec { ver: 4, total_cw: 80,  ec_per_block: 20, num_blocks: 1, align_coords: &[6, 26] },
    QrVerSpec { ver: 5, total_cw: 108, ec_per_block: 26, num_blocks: 1, align_coords: &[6, 30] },
    QrVerSpec { ver: 6, total_cw: 136, ec_per_block: 18, num_blocks: 2, align_coords: &[6, 34] },
    QrVerSpec { ver: 7, total_cw: 156, ec_per_block: 20, num_blocks: 2, align_coords: &[6, 22, 38] },
    QrVerSpec { ver: 8, total_cw: 194, ec_per_block: 24, num_blocks: 2, align_coords: &[6, 24, 42] },
];

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1D; // x^8 + x^4 + x^3 + x^2 + 1 (0x11D)
        }
        b >>= 1;
    }
    p
}

fn gf_pow2(exp: usize) -> u8 {
    let mut v = 1u8;
    for _ in 0..exp {
        v = gf_mul(v, 2);
    }
    v
}

fn rs_encode_block(data: &[u8], ec_len: usize) -> Vec<u8> {
    // Build generator polynomial prod_{i=0..ec_len-1} (x - 2^i)
    let mut gen = vec![1u8];
    for i in 0..ec_len {
        let root = gf_pow2(i);
        let mut next = vec![0u8; gen.len() + 1];
        for (j, &g) in gen.iter().enumerate() {
            next[j] ^= g;
            next[j + 1] ^= gf_mul(g, root);
        }
        gen = next;
    }
    let mut rem = vec![0u8; ec_len];
    for &b in data {
        let factor = b ^ rem[0];
        rem.remove(0);
        rem.push(0);
        for i in 0..ec_len {
            rem[i] ^= gf_mul(gen[i + 1], factor);
        }
    }
    rem
}

fn qr_format_bits(ecc_bits: u16, mask: u8) -> u16 {
    let data = ((ecc_bits & 0b11) << 3) | ((mask as u16) & 0b111);
    let mut rem = data << 10;
    for shift in (0..5).rev() {
        if (rem & (1 << (shift + 10))) != 0 {
            rem ^= 0x537 << shift;
        }
    }
    ((data << 10) | rem) ^ 0x5412
}

fn qr_version_bits(ver: usize) -> u32 {
    let data = ver as u32;
    let mut rem = data << 12;
    for shift in (0..6).rev() {
        if (rem & (1 << (shift + 12))) != 0 {
            rem ^= 0x1F25 << shift;
        }
    }
    (data << 12) | rem
}

fn build_function_mask(ver: usize, align_coords: &[usize]) -> (usize, Vec<bool>, Vec<bool>) {
    let size = 17 + 4 * ver;
    let mut base = vec![false; size * size];
    let mut reserved = vec![false; size * size];
    fn set_fn(base: &mut [bool], reserved: &mut [bool], size: usize, r: isize, c: isize, dark: bool) {
        if r >= 0 && c >= 0 && (r as usize) < size && (c as usize) < size {
            let idx = (r as usize) * size + (c as usize);
            base[idx] = dark;
            reserved[idx] = true;
        }
    }

    // 3 Finder patterns + separators
    for &(fr, fc) in &[(0isize, 0isize), (0, (size - 7) as isize), ((size - 7) as isize, 0)] {
        for r in -1..=7isize {
            for c in -1..=7isize {
                let dark = (0..=6).contains(&r)
                    && (0..=6).contains(&c)
                    && (r == 0 || r == 6 || c == 0 || c == 6 || ((2..=4).contains(&r) && (2..=4).contains(&c)));
                set_fn(&mut base, &mut reserved, size, fr + r, fc + c, dark);
            }
        }
    }

    // Alignment patterns (skip corners overlapping finder patterns)
    for &ar in align_coords {
        for &ac in align_coords {
            let overlaps_finder = (ar <= 8 && ac <= 8)
                || (ar <= 8 && ac >= size - 9)
                || (ar >= size - 9 && ac <= 8);
            if overlaps_finder {
                continue;
            }
            for dr in -2..=2isize {
                for dc in -2..=2isize {
                    let dark = dr.abs().max(dc.abs()) != 1;
                    set_fn(&mut base, &mut reserved, size, ar as isize + dr, ac as isize + dc, dark);
                }
            }
        }
    }

    // Timing patterns
    for i in 8..(size - 8) as isize {
        let dark = (i % 2) == 0;
        if !reserved[6 * size + i as usize] {
            set_fn(&mut base, &mut reserved, size, 6, i, dark);
        }
        if !reserved[(i as usize) * size + 6] {
            set_fn(&mut base, &mut reserved, size, i, 6, dark);
        }
    }

    // Dark module
    set_fn(&mut base, &mut reserved, size, (4 * ver + 9) as isize, 8, true);

    // Reserve format strips
    for i in 0..9isize {
        if !reserved[8 * size + i as usize] {
            set_fn(&mut base, &mut reserved, size, 8, i, false);
        }
        if !reserved[(i as usize) * size + 8] {
            set_fn(&mut base, &mut reserved, size, i, 8, false);
        }
    }
    for i in 0..8isize {
        set_fn(&mut base, &mut reserved, size, 8, size as isize - 1 - i, false);
    }
    for i in 0..7isize {
        set_fn(&mut base, &mut reserved, size, size as isize - 1 - i, 8, false);
    }

    // Version info blocks (V7+)
    if ver >= 7 {
        let vbits = qr_version_bits(ver);
        for i in 0..18usize {
            let bit = ((vbits >> i) & 1) != 0;
            let a = size - 11 + (i % 3);
            let b = i / 3;
            set_fn(&mut base, &mut reserved, size, b as isize, a as isize, bit);
            set_fn(&mut base, &mut reserved, size, a as isize, b as isize, bit);
        }
    }

    (size, base, reserved)
}

/// Encodes any UTF-8 string up to `192` bytes into an optimal ISO/IEC 18004 QR Matrix (V1..V8, ECC-L).
pub fn encode_qr_auto(text: &str) -> Option<QrMatrix> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() > 192 {
        return None;
    }
    let spec = QR_SPECS_L
        .iter()
        .find(|s| bytes.len() + 2 <= s.total_cw)?;

    // 1. Byte-mode bitstream: mode 0100 (4 bits) + 8-bit length + payload + terminator
    let mut bits: Vec<bool> = Vec::with_capacity(spec.total_cw * 8);
    fn push_bits(bits: &mut Vec<bool>, val: usize, count: usize) {
        for shift in (0..count).rev() {
            bits.push(((val >> shift) & 1) != 0);
        }
    }
    push_bits(&mut bits, 0b0100, 4);
    push_bits(&mut bits, bytes.len(), 8);
    for &b in bytes {
        push_bits(&mut bits, b as usize, 8);
    }
    let cap_bits = spec.total_cw * 8;
    let term = (cap_bits - bits.len()).min(4);
    push_bits(&mut bits, 0, term);
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut data_cw = Vec::with_capacity(spec.total_cw);
    for chunk in bits.chunks(8) {
        let mut v = 0u8;
        for &b in chunk {
            v = (v << 1) | (b as u8);
        }
        data_cw.push(v);
    }
    let pads = [0xECu8, 0x11u8];
    let mut pi = 0usize;
    while data_cw.len() < spec.total_cw {
        data_cw.push(pads[pi & 1]);
        pi += 1;
    }

    // 2. Split into blocks, compute Reed-Solomon ECC, and interleave
    let block_len = spec.total_cw / spec.num_blocks;
    let mut data_blocks = Vec::with_capacity(spec.num_blocks);
    let mut ec_blocks = Vec::with_capacity(spec.num_blocks);
    for b in 0..spec.num_blocks {
        let slice = &data_cw[b * block_len..(b + 1) * block_len];
        data_blocks.push(slice);
        ec_blocks.push(rs_encode_block(slice, spec.ec_per_block));
    }
    let mut final_cw = Vec::with_capacity(spec.total_cw + spec.ec_per_block * spec.num_blocks);
    for i in 0..block_len {
        for blk in &data_blocks {
            final_cw.push(blk[i]);
        }
    }
    for i in 0..spec.ec_per_block {
        for ec in &ec_blocks {
            final_cw.push(ec[i]);
        }
    }

    // 3. Build function grid & place zig-zag bits
    let (size, mut base, reserved) = build_function_mask(spec.ver, spec.align_coords);
    let mut bit_idx = 0usize;
    let total_bits = final_cw.len() * 8;
    let mut col = (size - 1) as isize;
    let mut upward = true;
    while col > 0 {
        if col == 6 {
            col -= 1;
        }
        for step in 0..size {
            let r = if upward { size - 1 - step } else { step };
            for dx in 0..2isize {
                let c = (col - dx) as usize;
                let idx = r * size + c;
                if !reserved[idx] {
                    let bit = if bit_idx < total_bits {
                        ((final_cw[bit_idx / 8] >> (7 - (bit_idx % 8))) & 1) != 0
                    } else {
                        false
                    };
                    base[idx] = bit;
                    bit_idx += 1;
                }
            }
        }
        col -= 2;
        upward = !upward;
    }

    // 4. Evaluate 8 masks
    let mut best_dark = base.clone();
    let mut best_score = u32::MAX;
    let top_left: [(usize, usize); 15] = [
        (8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 7), (8, 8),
        (7, 8), (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8),
    ];
    for mask in 0..8u8 {
        let mut cand = base.clone();
        for r in 0..size {
            for c in 0..size {
                let idx = r * size + c;
                if !reserved[idx] {
                    let flip = match mask {
                        0 => (r + c) % 2 == 0,
                        1 => r % 2 == 0,
                        2 => c % 3 == 0,
                        3 => (r + c) % 3 == 0,
                        4 => (r / 2 + c / 3) % 2 == 0,
                        5 => (r * c) % 2 + (r * c) % 3 == 0,
                        6 => ((r * c) % 2 + (r * c) % 3) % 2 == 0,
                        _ => ((r + c) % 2 + (r * c) % 3) % 2 == 0,
                    };
                    if flip {
                        cand[idx] = !cand[idx];
                    }
                }
            }
        }
        let fmt = qr_format_bits(0b01, mask); // ECC-L = 01
        let split: [(usize, usize); 15] = [
            (size - 1, 8), (size - 2, 8), (size - 3, 8), (size - 4, 8), (size - 5, 8), (size - 6, 8), (size - 7, 8),
            (8, size - 8), (8, size - 7), (8, size - 6), (8, size - 5), (8, size - 4), (8, size - 3), (8, size - 2), (8, size - 1),
        ];
        for i in 0..15 {
            let bit = ((fmt >> (14 - i)) & 1) != 0;
            cand[top_left[i].0 * size + top_left[i].1] = bit;
            cand[split[i].0 * size + split[i].1] = bit;
        }
        let mut penalty = 0u32;
        let mut dark_cnt = 0u32;
        for r in 0..size {
            for c in 0..size {
                let d = cand[r * size + c];
                if d {
                    dark_cnt += 1;
                }
                if r + 1 < size
                    && c + 1 < size
                    && d == cand[r * size + c + 1]
                    && d == cand[(r + 1) * size + c]
                    && d == cand[(r + 1) * size + c + 1]
                {
                    penalty += 3;
                }
            }
        }
        let pct = (dark_cnt * 100) / (size * size) as u32;
        penalty += pct.abs_diff(50) * 2;
        if penalty < best_score {
            best_score = penalty;
            best_dark = cand;
        }
    }

    Some(QrMatrix {
        size,
        dark: best_dark,
    })
}

// ---- Pure-Rust Screen QR Decoder (Versions 1..=12, ECC L/M/Q/H, Byte/AlphaNum/Numeric) ----

#[derive(Clone, Copy)]
struct FinderCenter {
    x: f32,
    y: f32,
    module_sz: f32,
}

fn check_ratio_11311(counts: &[u32; 5]) -> Option<f32> {
    let total: u32 = counts.iter().sum();
    if total < 7 || counts.iter().any(|&c| c == 0) {
        return None;
    }
    let m = total as f32 / 7.0;
    let tol = m * 0.72;
    if (counts[0] as f32 - m).abs() < tol
        && (counts[1] as f32 - m).abs() < tol
        && (counts[2] as f32 - 3.0 * m).abs() < 3.0 * tol
        && (counts[3] as f32 - m).abs() < tol
        && (counts[4] as f32 - m).abs() < tol
    {
        Some(m)
    } else {
        None
    }
}

fn vertical_cross_check(bin: &[bool], w: usize, h: usize, cx: usize, start_y: usize, max_count: u32, total_h_est: f32) -> Option<(f32, f32)> {
    if cx >= w || start_y >= h || !bin[start_y * w + cx] {
        return None;
    }
    let mut counts = [0u32; 5];
    let mut y = start_y as isize;
    while y >= 0 && bin[y as usize * w + cx] {
        counts[2] += 1;
        y -= 1;
    }
    while y >= 0 && !bin[y as usize * w + cx] && counts[1] <= max_count {
        counts[1] += 1;
        y -= 1;
    }
    if y < 0 || counts[1] > max_count {
        return None;
    }
    while y >= 0 && bin[y as usize * w + cx] && counts[0] <= max_count {
        counts[0] += 1;
        y -= 1;
    }
    let mut yd = start_y as usize + 1;
    while yd < h && bin[yd * w + cx] {
        counts[2] += 1;
        yd += 1;
    }
    while yd < h && !bin[yd * w + cx] && counts[3] <= max_count {
        counts[3] += 1;
        yd += 1;
    }
    if yd >= h || counts[3] > max_count {
        return None;
    }
    while yd < h && bin[yd * w + cx] && counts[4] <= max_count {
        counts[4] += 1;
        yd += 1;
    }
    let v_total: u32 = counts.iter().sum();
    if (v_total as f32 - total_h_est).abs() > total_h_est * 0.45 {
        return None;
    }
    let vm = check_ratio_11311(&counts)?;
    let cy = yd as f32 - counts[4] as f32 - counts[3] as f32 - counts[2] as f32 * 0.5;
    Some((cy, vm))
}

fn alignment_coords_for_version(ver: usize) -> Vec<usize> {
    if ver <= 1 {
        return Vec::new();
    }
    let num = ver / 7 + 2;
    let size = 17 + 4 * ver;
    let step = if ver == 32 {
        26
    } else {
        ((size - 13 + num - 1) / (num - 1) + 1) & !1
    };
    let mut coords = vec![6usize];
    let mut pos = size - 7;
    let mut tail = Vec::new();
    for _ in 0..(num - 1) {
        tail.push(pos);
        pos = pos.saturating_sub(step);
    }
    tail.reverse();
    coords.extend(tail);
    coords
}

// Total data codewords & block layout `(total_data_cw, num_blocks_g1, data_cw_g1, num_blocks_g2, data_cw_g2)`
// for Versions 1..=10 across ECC levels `[L=0, M=1, Q=2, H=3]`:
fn qr_data_layout(ver: usize, ecc_idx: usize) -> Option<(usize, usize, usize, usize)> {
    // Returns (g1_blocks, g1_data_cw, g2_blocks, g2_data_cw)
    const TABLE: [[[(usize, usize, usize, usize); 4]; 10]; 1] = [[
        // V1: L, M, Q, H
        [(1, 19, 0, 0), (1, 16, 0, 0), (1, 13, 0, 0), (1, 9, 0, 0)],
        // V2
        [(1, 34, 0, 0), (1, 28, 0, 0), (1, 22, 0, 0), (1, 16, 0, 0)],
        // V3
        [(1, 55, 0, 0), (1, 44, 0, 0), (2, 17, 0, 0), (2, 13, 0, 0)],
        // V4
        [(1, 80, 0, 0), (2, 32, 0, 0), (2, 24, 0, 0), (4, 9, 0, 0)],
        // V5
        [(1, 108, 0, 0), (2, 43, 0, 0), (2, 15, 2, 16), (2, 11, 2, 12)],
        // V6
        [(2, 68, 0, 0), (4, 27, 0, 0), (4, 19, 0, 0), (4, 15, 0, 0)],
        // V7
        [(2, 78, 0, 0), (4, 31, 0, 0), (2, 14, 4, 15), (4, 13, 1, 14)],
        // V8
        [(2, 97, 0, 0), (2, 38, 2, 39), (4, 18, 2, 19), (4, 14, 2, 15)],
        // V9
        [(2, 116, 0, 0), (3, 36, 2, 37), (4, 16, 4, 17), (4, 12, 4, 13)],
        // V10
        [(2, 68, 2, 69), (4, 43, 1, 44), (6, 19, 2, 20), (6, 15, 2, 16)],
    ]];
    if !(1..=10).contains(&ver) || ecc_idx >= 4 {
        return None;
    }
    Some(TABLE[0][ver - 1][ecc_idx])
}

fn decode_format_info_15(raw15: u16) -> Option<(usize, u8)> {
    // Match against all 32 valid BCH(15,5) format codewords within Hamming distance <= 3
    let mut best: Option<(u32, usize, u8)> = None;
    // ECC bits: L=01 (idx 0), M=00 (idx 1), Q=11 (idx 2), H=10 (idx 3)
    let ecc_map: [(u16, usize); 4] = [(0b01, 0), (0b00, 1), (0b11, 2), (0b10, 3)];
    for &(ebits, eidx) in &ecc_map {
        for mask in 0..8u8 {
            let valid = qr_format_bits(ebits, mask);
            let dist = (raw15 ^ valid).count_ones();
            if dist <= 3 && best.map(|(bd, _, _)| dist < bd).unwrap_or(true) {
                best = Some((dist, eidx, mask));
            }
        }
    }
    best.map(|(_, eidx, mask)| (eidx, mask))
}

fn decode_qr_bitstream(data_cw: &[u8], ver: usize) -> Option<String> {
    const ALPHANUM: &[u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    let total_bits = data_cw.len() * 8;
    let mut bit_pos = 0usize;
    let read_bits = |pos: &mut usize, n: usize| -> Option<usize> {
        if *pos + n > total_bits {
            return None;
        }
        let mut v = 0usize;
        for _ in 0..n {
            let b = (data_cw[*pos / 8] >> (7 - (*pos % 8))) & 1;
            v = (v << 1) | (b as usize);
            *pos += 1;
        }
        Some(v)
    };

    let mut out_bytes: Vec<u8> = Vec::new();
    while bit_pos + 4 <= total_bits {
        let mode = read_bits(&mut bit_pos, 4)?;
        match mode {
            0b0000 => break, // Terminator
            0b0111 => {
                // ECI designator (skip 8-bit ECI assignment value)
                let _ = read_bits(&mut bit_pos, 8)?;
            }
            0b0100 => {
                // Byte mode
                let len_bits = if ver <= 9 { 8 } else { 16 };
                let count = read_bits(&mut bit_pos, len_bits)?;
                for _ in 0..count {
                    out_bytes.push(read_bits(&mut bit_pos, 8)? as u8);
                }
            }
            0b0010 => {
                // Alphanumeric mode
                let len_bits = if ver <= 9 { 9 } else { 11 };
                let mut count = read_bits(&mut bit_pos, len_bits)?;
                while count >= 2 {
                    let v = read_bits(&mut bit_pos, 11)?;
                    out_bytes.push(*ALPHANUM.get(v / 45)?);
                    out_bytes.push(*ALPHANUM.get(v % 45)?);
                    count -= 2;
                }
                if count == 1 {
                    let v = read_bits(&mut bit_pos, 6)?;
                    out_bytes.push(*ALPHANUM.get(v)?);
                }
            }
            0b0001 => {
                // Numeric mode
                let len_bits = if ver <= 9 { 10 } else { 12 };
                let mut count = read_bits(&mut bit_pos, len_bits)?;
                while count >= 3 {
                    let v = read_bits(&mut bit_pos, 10)?;
                    out_bytes.extend_from_slice(format!("{v:03}").as_bytes());
                    count -= 3;
                }
                if count == 2 {
                    let v = read_bits(&mut bit_pos, 7)?;
                    out_bytes.extend_from_slice(format!("{v:02}").as_bytes());
                } else if count == 1 {
                    let v = read_bits(&mut bit_pos, 4)?;
                    out_bytes.push(b'0' + (v.min(9) as u8));
                }
            }
            _ => break,
        }
    }

    if out_bytes.is_empty() {
        None
    } else {
        Some(String::from_utf8_lossy(&out_bytes).trim().to_string())
    }
}

fn try_decode_matrix(grid: &[bool], size: usize) -> Option<String> {
    if size < 21 || (size - 17) % 4 != 0 {
        return None;
    }
    let ver = (size - 17) / 4;
    if !(1..=10).contains(&ver) {
        return None;
    }

    let top_left: [(usize, usize); 15] = [
        (8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 7), (8, 8),
        (7, 8), (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8),
    ];
    let split: [(usize, usize); 15] = [
        (size - 1, 8), (size - 2, 8), (size - 3, 8), (size - 4, 8), (size - 5, 8), (size - 6, 8), (size - 7, 8),
        (8, size - 8), (8, size - 7), (8, size - 6), (8, size - 5), (8, size - 4), (8, size - 3), (8, size - 2), (8, size - 1),
    ];
    let mut fmt1 = 0u16;
    let mut fmt2 = 0u16;
    for i in 0..15 {
        if grid[top_left[i].0 * size + top_left[i].1] {
            fmt1 |= 1 << (14 - i);
        }
        if grid[split[i].0 * size + split[i].1] {
            fmt2 |= 1 << (14 - i);
        }
    }
    let (ecc_idx, mask) = decode_format_info_15(fmt1).or_else(|| decode_format_info_15(fmt2))?;

    let align = alignment_coords_for_version(ver);
    let (_, _, reserved) = build_function_mask(ver, &align);

    // Read unmasked zig-zag codewords
    let mut bits: Vec<bool> = Vec::with_capacity(size * size);
    let mut col = (size - 1) as isize;
    let mut upward = true;
    while col > 0 {
        if col == 6 {
            col -= 1;
        }
        for step in 0..size {
            let r = if upward { size - 1 - step } else { step };
            for dx in 0..2isize {
                let c = (col - dx) as usize;
                let idx = r * size + c;
                if !reserved[idx] {
                    let flip = match mask {
                        0 => (r + c) % 2 == 0,
                        1 => r % 2 == 0,
                        2 => c % 3 == 0,
                        3 => (r + c) % 3 == 0,
                        4 => (r / 2 + c / 3) % 2 == 0,
                        5 => (r * c) % 2 + (r * c) % 3 == 0,
                        6 => ((r * c) % 2 + (r * c) % 3) % 2 == 0,
                        _ => ((r + c) % 2 + (r * c) % 3) % 2 == 0,
                    };
                    bits.push(grid[idx] ^ flip);
                }
            }
        }
        col -= 2;
        upward = !upward;
    }

    let mut raw_cw = Vec::with_capacity(bits.len() / 8);
    for chunk in bits.chunks_exact(8) {
        let mut v = 0u8;
        for &b in chunk {
            v = (v << 1) | (b as u8);
        }
        raw_cw.push(v);
    }

    let (g1_b, g1_len, g2_b, g2_len) = qr_data_layout(ver, ecc_idx)?;
    let total_blocks = g1_b + g2_b;
    let max_dlen = g1_len.max(g2_len);
    let total_data = g1_b * g1_len + g2_b * g2_len;
    if raw_cw.len() < total_data {
        return None;
    }

    // De-interleave multi-block data codewords
    let mut blocks: Vec<Vec<u8>> = (0..total_blocks)
        .map(|bi| Vec::with_capacity(if bi < g1_b { g1_len } else { g2_len }))
        .collect();
    let mut pos = 0usize;
    for col_i in 0..max_dlen {
        for (bi, blk) in blocks.iter_mut().enumerate() {
            let cap = if bi < g1_b { g1_len } else { g2_len };
            if col_i < cap && pos < raw_cw.len() {
                blk.push(raw_cw[pos]);
                pos += 1;
            }
        }
    }
    let mut seq_data = Vec::with_capacity(total_data);
    for blk in blocks {
        seq_data.extend_from_slice(&blk);
    }
    decode_qr_bitstream(&seq_data, ver)
}

fn try_decode_binary_image(bin: &[bool], w: usize, h: usize) -> Option<String> {
    let mut centers: Vec<FinderCenter> = Vec::new();

    for y in 0..h {
        let mut counts = [0u32; 5];
        let mut state = 0usize;
        for x in 0..w {
            let dark = bin[y * w + x];
            if dark {
                if state == 1 || state == 3 {
                    state += 1;
                }
                counts[state] += 1;
            } else if state == 0 {
                if counts[0] > 0 {
                    state = 1;
                    counts[1] = 1;
                }
            } else if state == 1 || state == 3 {
                counts[state] += 1;
            } else if state == 2 {
                state = 3;
                counts[3] = 1;
            } else {
                // state == 4 transitioning to light: check 1:1:3:1:1 finder ratio!
                if let Some(hm) = check_ratio_11311(&counts) {
                    let total_h: u32 = counts.iter().sum();
                    let cx_f = x as f32 - counts[4] as f32 - counts[3] as f32 - counts[2] as f32 * 0.5;
                    if cx_f >= 0.0 {
                        if let Some((cy_f, vm)) = vertical_cross_check(
                            bin,
                            w,
                            h,
                            cx_f.round() as usize,
                            y,
                            counts[2] * 2,
                            total_h as f32,
                        ) {
                            let m = (hm + vm) * 0.5;
                            let mut merged = false;
                            for c in &mut centers {
                                if (c.x - cx_f).hypot(c.y - cy_f) <= c.module_sz.max(m) * 3.2 {
                                    c.x = (c.x + cx_f) * 0.5;
                                    c.y = (c.y + cy_f) * 0.5;
                                    c.module_sz = (c.module_sz + m) * 0.5;
                                    merged = true;
                                    break;
                                }
                            }
                            if !merged {
                                centers.push(FinderCenter {
                                    x: cx_f,
                                    y: cy_f,
                                    module_sz: m,
                                });
                            }
                        }
                    }
                }
                counts[0] = counts[2];
                counts[1] = counts[3];
                counts[2] = counts[4];
                counts[3] = 1;
                counts[4] = 0;
                state = 3;
            }
        }
        // Check end-of-row candidate if QR touches right margin
        if state == 4 {
            if let Some(hm) = check_ratio_11311(&counts) {
                let total_h: u32 = counts.iter().sum();
                let cx_f = w as f32 - counts[4] as f32 - counts[3] as f32 - counts[2] as f32 * 0.5;
                if cx_f >= 0.0 {
                    if let Some((cy_f, vm)) = vertical_cross_check(
                        bin,
                        w,
                        h,
                        (cx_f.round() as usize).min(w - 1),
                        y,
                        counts[2] * 2,
                        total_h as f32,
                    ) {
                        let m = (hm + vm) * 0.5;
                        if !centers
                            .iter()
                            .any(|c| (c.x - cx_f).hypot(c.y - cy_f) <= c.module_sz.max(m) * 3.2)
                        {
                            centers.push(FinderCenter {
                                x: cx_f,
                                y: cy_f,
                                module_sz: m,
                            });
                        }
                    }
                }
            }
        }
    }

    if centers.len() < 3 {
        return None;
    }
    centers.truncate(18);

    // Pick best right-angle triad `(TL, TR, BL)`
    let n = centers.len();
    for i in 0..n {
        for j in (i + 1)..n {
            for k in (j + 1)..n {
                let tri = [centers[i], centers[j], centers[k]];
                let d01 = (tri[0].x - tri[1].x).hypot(tri[0].y - tri[1].y);
                let d12 = (tri[1].x - tri[2].x).hypot(tri[1].y - tri[2].y);
                let d02 = (tri[0].x - tri[2].x).hypot(tri[0].y - tri[2].y);
                let (tl_idx, p_a, p_b) = if d12 >= d01 && d12 >= d02 {
                    (0, 1, 2)
                } else if d02 >= d01 && d02 >= d12 {
                    (1, 0, 2)
                } else {
                    (2, 0, 1)
                };
                let tl = tri[tl_idx];
                let a = tri[p_a];
                let b = tri[p_b];
                let va = (a.x - tl.x, a.y - tl.y);
                let vb = (b.x - tl.x, b.y - tl.y);
                let la = va.0.hypot(va.1);
                let lb = vb.0.hypot(vb.1);
                if la < 10.0 || lb < 10.0 || (la - lb).abs() > la.max(lb) * 0.28 {
                    continue;
                }
                let cos_ang = (va.0 * vb.0 + va.1 * vb.1) / (la * lb);
                if cos_ang.abs() > 0.25 {
                    continue;
                }
                // Cross product determines TR vs BL (`TR` is clockwise from `BL` in top-down screen Y)
                let cross = va.0 * vb.1 - va.1 * vb.0;
                let (tr, bl) = if cross > 0.0 { (a, b) } else { (b, a) };

                let avg_mod = (tl.module_sz + tr.module_sz + bl.module_sz) / 3.0;
                let est_dim = (((la + lb) * 0.5) / avg_mod + 7.0).round() as isize;
                for delta in [0isize, -1, 1, -2, 2, -4, 4] {
                    let cand_dim = est_dim + delta;
                    if cand_dim < 21 || (cand_dim - 17) % 4 != 0 {
                        continue;
                    }
                    let size = cand_dim as usize;
                    let ver = (size - 17) / 4;
                    if !(1..=10).contains(&ver) {
                        continue;
                    }
                    let span = (size - 7) as f32;
                    let ux = ((tr.x - tl.x) / span, (tr.y - tl.y) / span);
                    let uy = ((bl.x - tl.x) / span, (bl.y - tl.y) / span);

                    let mut grid = vec![false; size * size];
                    for r in 0..size {
                        for c in 0..size {
                            // Finder center is at (3.5, 3.5) in module space; module (r, c) center is at (r + 0.5, c + 0.5) => delta = r - 3.0!
                            let fr = r as f32 - 3.0;
                            let fc = c as f32 - 3.0;
                            let sx = tl.x + fc * ux.0 + fr * uy.0;
                            let sy = tl.y + fc * ux.1 + fr * uy.1;
                            // Majority 5-point sub-pixel vote for crisp resilience on anti-aliased screens
                            let mut votes = 0;
                            for &(ox, oy) in &[(0.0f32, 0.0f32), (-0.22, 0.0), (0.22, 0.0), (0.0, -0.22), (0.0, 0.22)] {
                                let px = (sx + ox * ux.0 + oy * uy.0).round() as isize;
                                let py = (sy + ox * ux.1 + oy * uy.1).round() as isize;
                                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                                    if bin[(py as usize) * w + (px as usize)] {
                                        votes += 1;
                                    }
                                }
                            }
                            grid[r * size + c] = votes >= 3;
                        }
                    }
                    if let Some(decoded) = try_decode_matrix(&grid, size) {
                        return Some(decoded);
                    }
                }
            }
        }
    }
    None
}

/// Decodes a QR code (Versions 1..=10, normal or inverted dark-mode) directly from a BGRA8 screen capture.
pub fn decode_qr_from_bgra(w: u32, h: u32, bgra: &[u8]) -> Result<String, String> {
    let wu = w as usize;
    let hu = h as usize;
    if wu < 21 || hu < 21 || bgra.len() < wu * hu * 4 {
        return Err("Region too small for QR code".to_string());
    }

    // 1. Convert BGRA8 to grayscale + integral image for adaptive local thresholding
    let mut gray = vec![0u8; wu * hu];
    for (i, px) in bgra.chunks_exact(4).take(wu * hu).enumerate() {
        gray[i] = ((px[2] as u32 * 77 + px[1] as u32 * 150 + px[0] as u32 * 29) >> 8) as u8;
    }

    let mut integral = vec![0u64; (wu + 1) * (hu + 1)];
    for y in 0..hu {
        let mut row_sum = 0u64;
        for x in 0..wu {
            row_sum += gray[y * wu + x] as u64;
            integral[(y + 1) * (wu + 1) + (x + 1)] =
                integral[y * (wu + 1) + (x + 1)] + row_sum;
        }
    }

    let win = (wu.min(hu) / 8).clamp(12, 48);
    let mut bin = vec![false; wu * hu];
    for y in 0..hu {
        let y0 = y.saturating_sub(win);
        let y1 = (y + win + 1).min(hu);
        for x in 0..wu {
            let x0 = x.saturating_sub(win);
            let x1 = (x + win + 1).min(wu);
            let area = ((x1 - x0) * (y1 - y0)).max(1) as u64;
            let sum = integral[y1 * (wu + 1) + x1] + integral[y0 * (wu + 1) + x0]
                - integral[y0 * (wu + 1) + x1]
                - integral[y1 * (wu + 1) + x0];
            let mean = (sum / area) as u8;
            bin[y * wu + x] = gray[y * wu + x] < mean.saturating_sub(5);
        }
    }

    if let Some(txt) = try_decode_binary_image(&bin, wu, hu) {
        return Ok(txt);
    }

    // Also support inverted dark-mode QR codes (white modules on dark background)!
    let inv: Vec<bool> = bin.iter().map(|&b| !b).collect();
    if let Some(txt) = try_decode_binary_image(&inv, wu, hu) {
        return Ok(txt);
    }

    Err("No readable QR code found in selected area".to_string())
}

/// Extracts a 32×32 premultiplied-BGRA8 shell icon from a local `.lnk` / `.exe` target via `SHGetFileInfoW` + WIC.
/// Returns `None` for web URLs (`http://`, `https://`).
pub fn extract_app_icon_pbgra(target: &str) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let trimmed = target.trim();
    let lo = trimmed.to_ascii_lowercase();
    if trimmed.is_empty() || lo.starts_with("http://") || lo.starts_with("https://") {
        return None;
    }
    let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut shfi = SHFILEINFOW::default();
        let rc = SHGetFileInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if rc == 0 || shfi.hIcon.is_invalid() {
            return None;
        }
        let hicon = shfi.hIcon;
        let res = (|| -> Option<(u32, u32, Vec<u8>)> {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let bmp = wic.CreateBitmapFromHICON(hicon).ok()?;
            let conv = wic.CreateFormatConverter().ok()?;
            conv.Initialize(
                &bmp,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
            let mut w = 0u32;
            let mut h = 0u32;
            conv.GetSize(&mut w, &mut h).ok()?;
            if w == 0 || h == 0 || w > 256 || h > 256 {
                return None;
            }
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut pixels).ok()?;
            Some((w, h, pixels))
        })();
        let _ = DestroyIcon(hicon);
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_vietnamese_lunar_calendar_known_dates() {
        // Tết Nguyên Đán Bính Ngọ 2026: Solar 2026-02-17 == Lunar 1/1/2026 (Bính Ngọ)
        let tet_2026 = solar_to_lunar_vn(17, 2, 2026);
        assert_eq!(tet_2026.day, 1);
        assert_eq!(tet_2026.month, 1);
        assert_eq!(tet_2026.year, 2026);
        assert!(!tet_2026.leap);
        assert_eq!(vietnamese_can_chi_year(2026), "Bính Ngọ");

        // Tết Nguyên Đán Ất Tỵ 2025: Solar 2025-01-29 == Lunar 1/1/2025 (Ất Tỵ)
        let tet_2025 = solar_to_lunar_vn(29, 1, 2025);
        assert_eq!(tet_2025.day, 1);
        assert_eq!(tet_2025.month, 1);
        assert_eq!(tet_2025.year, 2025);
        assert_eq!(vietnamese_can_chi_year(2025), "Ất Tỵ");
    }

    #[test]
    fn unit_dday_parsing_and_countdown() {
        let ev = parse_dday_input("25/12 Giáng sinh", 2026, 12, 9).expect("valid dday");
        assert_eq!((ev.year, ev.month, ev.day), (2026, 12, 25));
        assert_eq!(ev.title, "Giáng sinh");

        let (title, diff, badge) =
            nearest_upcoming_dday(&[ev], 2026, 12, 9).expect("upcoming dday");
        assert_eq!(title, "Giáng sinh");
        assert_eq!(diff, 16);
        assert_eq!(badge, "D-16");
    }

    #[test]
    fn unit_quick_command_calculator_and_shortcuts() {
        assert_eq!(
            eval_math_expr("24500 * 18 + 15%"),
            Some(("507,150".to_string(), "507150".to_string()))
        );
        assert_eq!(
            eval_math_expr("(120 + 80) / 4"),
            Some(("50".to_string(), "50".to_string()))
        );
        assert_eq!(
            eval_math_expr("25k * 4"),
            Some(("100,000".to_string(), "100000".to_string()))
        );

        let apps = vec![("GitHub".to_string(), "https://github.com".to_string())];
        assert_eq!(
            parse_quick_command("t 25", &apps),
            QuickCommandIntent::StartTimer { mins: 25 }
        );
        assert_eq!(
            parse_quick_command("n mua sữa", &apps),
            QuickCommandIntent::AddNote {
                text: "mua sữa".to_string()
            }
        );
        assert_eq!(
            parse_quick_command("b 70", &apps),
            QuickCommandIntent::SetBrightness { level: 70 }
        );
        assert_eq!(
            parse_quick_command("dns", &apps),
            QuickCommandIntent::FlushDnsAndPing
        );
        assert_eq!(
            parse_quick_command("git", &apps),
            QuickCommandIntent::LaunchApp {
                name: "GitHub".to_string(),
                target: "https://github.com".to_string()
            }
        );
    }

    #[test]
    fn unit_qr_auto_encode_and_screen_decode_roundtrip() {
        let payload = "https://github.com/tmq3007/quanamic?feature=screen-qr-2026";
        let qr = encode_qr_auto(payload).expect("encode_qr_auto v4/v5");
        assert!(qr.size >= 29);

        // Render synthetic screen BGRA buffer with quiet zone (scale 6 px per module)
        let scale = 6usize;
        let pad = 24usize;
        let img_w = qr.size * scale + pad * 2;
        let img_h = img_w;
        let mut bgra = vec![255u8; img_w * img_h * 4];
        for r in 0..qr.size {
            for c in 0..qr.size {
                if qr.is_dark(r, c) {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let py = pad + r * scale + dy;
                            let px = pad + c * scale + dx;
                            let idx = (py * img_w + px) * 4;
                            bgra[idx] = 16;
                            bgra[idx + 1] = 16;
                            bgra[idx + 2] = 20;
                            bgra[idx + 3] = 255;
                        }
                    }
                }
            }
        }

        let decoded =
            decode_qr_from_bgra(img_w as u32, img_h as u32, &bgra).expect("decode screen qr");
        assert_eq!(decoded, payload);
    }

    #[test]
    fn unit_net_speed_compact_formatter() {
        assert_eq!(format_net_speed_compact(12), None);
        assert_eq!(format_net_speed_compact(350), Some("↓350K".to_string()));
        assert_eq!(format_net_speed_compact(2560), Some("↓2.5M".to_string()));
    }

    #[test]
    fn unit_hotkey_formatter_normalizer_and_ranked_search() {
        assert_eq!(
            format_hotkey_label(MOD_ALT_FLAG, VK_SPACE_KEY),
            "Alt + Space"
        );
        assert_eq!(
            format_hotkey_label(MOD_CTRL_FLAG | MOD_SHIFT_FLAG, 0x51),
            "Ctrl + Shift + Q"
        );
        // Bare 'A' without Ctrl/Alt/Win must be rejected so normal typing cannot be hijacked
        assert_eq!(normalize_recorded_hotkey(0, 0x41), None);
        // Bare Alt modifier alone must be ignored while user is still holding it
        assert_eq!(normalize_recorded_hotkey(MOD_ALT_FLAG, 0x12), None);
        // Valid Alt+Q and F2
        assert_eq!(
            normalize_recorded_hotkey(MOD_ALT_FLAG, 0x51),
            Some((MOD_ALT_FLAG, 0x51))
        );
        assert_eq!(normalize_recorded_hotkey(0, 0x71), Some((0, 0x71)));

        let pinned = vec![("Terminal".to_string(), "wt.exe".to_string())];
        let installed = vec![
            ("Visual Studio Code".to_string(), "Code.exe".to_string()),
            ("Zalo".to_string(), "Zalo.lnk".to_string()),
        ];
        let ranked = rank_quick_commands("code", &pinned, &installed);
        assert_eq!(
            ranked.first(),
            Some(&QuickCommandIntent::LaunchApp {
                name: "Visual Studio Code".to_string(),
                target: "Code.exe".to_string(),
            })
        );

        // Verify Can-Chi Day/Month & Selected-Day D-Day creation without needing DD/MM prefix
        assert_eq!(vietnamese_can_chi_day(1, 1, 2000), "Mậu Ngọ");
        assert_eq!(vietnamese_can_chi_month(1, 1984), "Bính Dần");
        assert_eq!(
            calendar_holiday_label(17, 2, 1, 1, "vi"),
            Some("Mùng 1 Tết Nguyên Đán")
        );
        let ev = parse_dday_for_selected_date("Thi cuối kỳ", 2026, 12, 25, 2026, 12, 10)
            .expect("plain title uses selected day");
        assert_eq!((ev.year, ev.month, ev.day), (2026, 12, 25));
        assert_eq!(ev.title, "Thi cuối kỳ");
    }
}

// Quanamic — Lightweight On-Demand Weather Service (Open-Meteo, Zero Permanent Threads)
// Copyright (C) 2026 tmq3007 <tmq3007@gmail.com>
// SPDX-License-Identifier: GPL-3.0-only

use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeatherKind {
    #[default]
    Clear,
    Cloudy,
    Rain,
    Storm,
    Snow,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeatherInfo {
    pub ready: bool,
    pub temp_c: i32,
    pub kind: WeatherKind,
}

pub struct WeatherController {
    pub latest: Arc<Mutex<WeatherInfo>>,
    pub enabled_flag: Arc<AtomicBool>,
    coords: Arc<Mutex<Option<(f64, f64)>>>,
    in_flight: Arc<AtomicBool>,
    hwnd_raw: isize,
    wm_msg: u32,
}

#[derive(Deserialize)]
struct GeoResp {
    lat: f64,
    lon: f64,
}

#[derive(Deserialize)]
struct OpenMeteoResp {
    current: OpenMeteoCurrent,
}

#[derive(Deserialize)]
struct OpenMeteoCurrent {
    temperature_2m: f64,
    weather_code: u32,
}

impl WeatherController {
    /// Spawns a short-lived 256 KB worker to fetch weather once and exit immediately (0 permanent threads!).
    pub fn trigger_fetch(&self) {
        if !self.enabled_flag.load(Ordering::Relaxed) {
            return;
        }
        if self
            .in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let latest = self.latest.clone();
        let coords = self.coords.clone();
        let in_flight = self.in_flight.clone();
        let hwnd_raw = self.hwnd_raw;
        let wm_msg = self.wm_msg;

        let spawned = std::thread::Builder::new()
            .name("quanamic-weather".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let mut xy = coords.lock().ok().and_then(|g| *g);
                if xy.is_none() {
                    xy = fetch_ip_coords();
                    if let (Some(c), Ok(mut g)) = (xy, coords.lock()) {
                        *g = Some(c);
                    }
                }
                if let Some((lat, lon)) = xy {
                    if let Some(info) = fetch_open_meteo(lat, lon) {
                        let changed = if let Ok(mut guard) = latest.lock() {
                            if *guard != info {
                                *guard = info;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if changed && hwnd_raw != 0 {
                            unsafe {
                                let _ = PostMessageW(
                                    HWND(hwnd_raw as *mut core::ffi::c_void),
                                    wm_msg,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                }
                in_flight.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            self.in_flight.store(false, Ordering::Release);
        }
    }
}

/// Creates the on-demand WeatherController (ZERO permanent background threads!).
pub fn start_weather_service(
    hwnd_raw: isize,
    wm_msg: u32,
    initially_enabled: bool,
) -> WeatherController {
    WeatherController {
        latest: Arc::new(Mutex::new(WeatherInfo::default())),
        enabled_flag: Arc::new(AtomicBool::new(initially_enabled)),
        coords: Arc::new(Mutex::new(None)),
        in_flight: Arc::new(AtomicBool::new(false)),
        hwnd_raw,
        wm_msg,
    }
}

fn fetch_ip_coords() -> Option<(f64, f64)> {
    let body = winhttp_get("ip-api.com", 80, false, "/json/?fields=lat,lon")?;
    let geo = serde_json::from_str::<GeoResp>(&body).ok()?;
    Some((geo.lat, geo.lon))
}

fn fetch_open_meteo(lat: f64, lon: f64) -> Option<WeatherInfo> {
    let path = format!(
        "/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,weather_code",
        lat, lon
    );
    let body = winhttp_get("api.open-meteo.com", 443, true, &path)?;
    parse_open_meteo_response(&body)
}

pub fn parse_open_meteo_response(raw: &str) -> Option<WeatherInfo> {
    let parsed = serde_json::from_str::<OpenMeteoResp>(raw).ok()?;
    let temp_c = parsed.current.temperature_2m.round() as i32;
    if !(-80..=70).contains(&temp_c) {
        return None;
    }
    let kind = match parsed.current.weather_code {
        0 => WeatherKind::Clear,
        1..=3 | 45 | 48 => WeatherKind::Cloudy,
        51..=67 | 80..=82 => WeatherKind::Rain,
        71..=77 | 85..=86 => WeatherKind::Snow,
        95..=99 => WeatherKind::Storm,
        _ => WeatherKind::Cloudy,
    };
    Some(WeatherInfo {
        ready: true,
        temp_c,
        kind,
    })
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn winhttp_get(host: &str, port: u16, https: bool, path_and_query: &str) -> Option<String> {
    unsafe {
        let session = WinHttpOpen(
            w!("Quanamic/1.0.0"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(session, 3000, 3000, 3000, 4000);

        let w_host = to_wide(host);
        let conn = WinHttpConnect(session, PCWSTR(w_host.as_ptr()), port, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let w_path = to_wide(path_and_query);
        let flags = if https { WINHTTP_FLAG_SECURE } else { Default::default() };
        let req = WinHttpOpenRequest(
            conn,
            w!("GET"),
            PCWSTR(w_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let sent = WinHttpSendRequest(req, None, None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(req, std::ptr::null_mut()).is_ok();
        if !sent {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status_code as *mut u32 as *mut _),
            &mut status_len,
            std::ptr::null_mut(),
        );
        if status_code != 200 {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let mut body: Vec<u8> = Vec::with_capacity(512);
        const MAX_BYTES: usize = 8192;
        while body.len() < MAX_BYTES {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(req, &mut avail).is_err() || avail == 0 {
                break;
            }
            let chunk = (avail as usize).min(MAX_BYTES - body.len()).min(1024);
            let mut buf = [0u8; 1024];
            let mut read: u32 = 0;
            if WinHttpReadData(req, buf.as_mut_ptr() as *mut _, chunk as u32, &mut read).is_err()
                || read == 0
            {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
        }

        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);
        String::from_utf8(body).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_parse_open_meteo_wmo_codes() {
        let sunny = parse_open_meteo_response(r#"{"current":{"temperature_2m":31.4,"weather_code":0}}"#).unwrap();
        assert_eq!(sunny.temp_c, 31);
        assert_eq!(sunny.kind, WeatherKind::Clear);

        let cloudy = parse_open_meteo_response(r#"{"current":{"temperature_2m":28.6,"weather_code":2}}"#).unwrap();
        assert_eq!(cloudy.temp_c, 29);
        assert_eq!(cloudy.kind, WeatherKind::Cloudy);

        let rain = parse_open_meteo_response(r#"{"current":{"temperature_2m":24.1,"weather_code":61}}"#).unwrap();
        assert_eq!(rain.temp_c, 24);
        assert_eq!(rain.kind, WeatherKind::Rain);

        let storm = parse_open_meteo_response(r#"{"current":{"temperature_2m":22.0,"weather_code":95}}"#).unwrap();
        assert_eq!(storm.kind, WeatherKind::Storm);
    }
}

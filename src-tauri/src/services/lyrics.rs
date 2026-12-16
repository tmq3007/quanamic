use serde::Deserialize;
use std::collections::HashMap;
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

#[derive(Debug, Clone, PartialEq)]
pub struct LyricLine {
    pub time_secs: f64,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LyricStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    NotFound,
}

#[derive(Debug, Clone, Default)]
pub struct TrackLyrics {
    pub track_key: String,
    pub status: LyricStatus,
    pub lines: Vec<LyricLine>,
    /// Fallback track duration from LRCLIB when a player (like Apple Music Windows) reports `EndTime = 0`.
    pub duration_secs: Option<f64>,
}

impl TrackLyrics {
    /// Returns `(line_index, text)` for the lyric active at `pos_secs`, plus the timestamp
    /// of the next upcoming lyric line (for 0%-CPU kernel sleeping between sentences!).
    /// `user_offset_secs` shifts timing (+ delays lyrics when they feel too fast, - advances them).
    pub fn line_at(
        &self,
        pos_secs: f64,
        user_offset_secs: f64,
    ) -> (Option<(usize, &str)>, Option<f64>) {
        if self.lines.is_empty() {
            return (None, None);
        }
        // Compensate ~350ms browser/WASAPI audio output pipeline latency + user fine-tune offset
        let audio_delay = 0.35 + user_offset_secs;
        let t = (pos_secs - audio_delay).max(0.0);
        let idx = self.lines.partition_point(|l| l.time_secs <= t);
        let cur = if idx > 0 {
            let i = idx - 1;
            let txt = self.lines[i].text.as_str();
            if txt.is_empty() {
                None
            } else {
                Some((i, txt))
            }
        } else {
            None
        };
        let next_t = self.lines.get(idx).map(|l| (l.time_secs + audio_delay).max(0.0));
        (cur, next_t)
    }
}

#[derive(Debug, Clone)]
struct FetchReq {
    track_key: String,
    title: String,
    artist: String,
    album: String,
    duration_secs: f64,
}

#[derive(Default)]
struct LyricsShared {
    cache: HashMap<String, (Vec<LyricLine>, Option<f64>)>,
    cache_order: Vec<String>,
    pending_req: Option<FetchReq>,
    active_key: String,
    worker_running: bool,
}

/// On-demand Lyrics Controller (ZERO permanent background threads; WinHTTP/TLS thread exits immediately after fetch!).
pub struct LyricsController {
    pub latest: Arc<Mutex<TrackLyrics>>,
    shared: Arc<Mutex<LyricsShared>>,
    hwnd_raw: isize,
    msg_id: u32,
    last_requested_key: String,
}

impl LyricsController {
    fn post_ui(&self, data: TrackLyrics) {
        if let Ok(mut guard) = self.latest.lock() {
            *guard = data;
        }
        if self.hwnd_raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    HWND(self.hwnd_raw as *mut _),
                    self.msg_id,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }

    pub fn request(
        &mut self,
        title: &str,
        artist: &str,
        album: &str,
        duration_secs: f64,
    ) {
        let t = title.trim();
        if t.is_empty() {
            self.clear();
            return;
        }
        let key = format!("{}|{}", t, artist.trim());
        if key == self.last_requested_key {
            return;
        }
        self.last_requested_key = key.clone();

        let mut need_spawn = false;
        if let Ok(mut st) = self.shared.lock() {
            st.active_key = key.clone();
            if let Some((cached_lines, cached_dur)) = st.cache.get(&key) {
                let ready = TrackLyrics {
                    track_key: key,
                    status: if cached_lines.is_empty() {
                        LyricStatus::NotFound
                    } else {
                        LyricStatus::Ready
                    },
                    lines: cached_lines.clone(),
                    duration_secs: *cached_dur,
                };
                drop(st);
                self.post_ui(ready);
                return;
            }
            st.pending_req = Some(FetchReq {
                track_key: key.clone(),
                title: t.to_string(),
                artist: artist.trim().to_string(),
                album: album.trim().to_string(),
                duration_secs,
            });
            if !st.worker_running {
                st.worker_running = true;
                need_spawn = true;
            }
        }

        self.post_ui(TrackLyrics {
            track_key: key,
            status: LyricStatus::Loading,
            lines: Vec::new(),
            duration_secs: None,
        });

        if need_spawn {
            spawn_lyrics_worker(
                self.hwnd_raw,
                self.msg_id,
                self.latest.clone(),
                self.shared.clone(),
            );
        }
    }

    pub fn clear(&mut self) {
        if !self.last_requested_key.is_empty() {
            self.last_requested_key.clear();
            if let Ok(mut st) = self.shared.lock() {
                st.active_key.clear();
                st.pending_req = None;
            }
            self.post_ui(TrackLyrics::default());
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibRecord {
    #[serde(default)]
    track_name: Option<String>,
    #[serde(default)]
    artist_name: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn url_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                use std::fmt::Write;
                let _ = write!(&mut out, "%{:02X}", b);
            }
        }
    }
    out
}

/// Strips noisy suffixes from Spotify/YouTube titles & extracts clean `(title, primary_artist)`
/// for high hit-rate matching on LRCLIB.
pub fn clean_track_query(raw_title: &str, raw_artist: &str) -> (String, String) {
    let mut title = raw_title.trim().to_string();
    let mut artist = raw_artist.trim().to_string();

    // Handle YouTube "Artist - Title" format when artist is missing or generic channel
    let artist_generic = artist.is_empty()
        || artist.eq_ignore_ascii_case("YouTube Browser Tab")
        || artist.eq_ignore_ascii_case("YouTube");
    if artist_generic {
        if let Some((left, right)) = title.split_once(" - ") {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty() && !r.is_empty() {
                artist = l.to_string();
                title = r.to_string();
            }
        }
    }

    // Strip common noise after pipe '|' or '//' (e.g. "Song | Official Music Video", "Song // Official Audio")
    for sep in [" | ", " // ", " || "] {
        if let Some((left, _)) = title.split_once(sep) {
            if !left.trim().is_empty() {
                title = left.trim().to_string();
            }
        }
    }

    // Remove bracketed/parenthesized video tags like (Official Music Video), [MV], (Lyrics), (Audio)
    title = strip_noise_brackets(&title);
    title = strip_trailing_video_tags(&title);

    // Strip "ft." / "feat." trailing credits from title if present
    let lower = title.to_ascii_lowercase();
    for sep in [" feat. ", " ft. ", " feat ", " (feat.", " (ft."] {
        if let Some(pos) = lower.find(sep) {
            if pos >= 2 {
                title = title[..pos].trim().to_string();
                break;
            }
        }
    }

    // Strip Apple Music "Artist — Album" / "Artist – Album" suffix before further cleanup
    for dash in [" \u{2014} ", " \u{2013} "] {
        if let Some((first, _)) = artist.split_once(dash) {
            let f = first.trim();
            if !f.is_empty() {
                artist = f.to_string();
                break;
            }
        }
    }

    // Strip channel/performance suffixes after '|' or '//' in artist (e.g. YouTube Music `TINH HÀ "SAY HI" | PERFORMANCE`)
    for sep in [" | ", " // ", " || "] {
        if let Some((first, _)) = artist.split_once(sep) {
            let f = first.trim();
            if !f.is_empty() {
                artist = f.to_string();
            }
        }
    }

    // Clean artist: drop "- Topic" / "VEVO" / "Official", keep primary artist before comma / feat
    artist = artist
        .trim_end_matches(" - Topic")
        .trim_end_matches("VEVO")
        .trim_end_matches(" Official")
        .trim()
        .to_string();
    if let Some(pos) = artist.find(',') {
        let first = artist[..pos].trim();
        if !first.is_empty() {
            artist = first.to_string();
        }
    }
    for sep in [" feat. ", " ft. ", " & ", " x ", " X "] {
        if let Some(pos) = artist.find(sep) {
            let first = artist[..pos].trim();
            if first.len() >= 2 {
                artist = first.to_string();
                break;
            }
        }
    }

    (title.trim().to_string(), artist.trim().to_string())
}

fn strip_noise_brackets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let open = chars[i];
        if open == '(' || open == '[' || open == '【' {
            let close = match open {
                '(' => ')',
                '[' => ']',
                _ => '】',
            };
            if let Some(end_rel) = chars[i + 1..].iter().position(|&c| c == close) {
                let inner: String = chars[i + 1..i + 1 + end_rel].iter().collect();
                let low = inner.to_ascii_lowercase();
                let is_noise = low.contains("official")
                    || low.contains("video")
                    || low.contains("lyric")
                    || low.contains("audio")
                    || low.contains("mv")
                    || low.contains("m/v")
                    || low.contains("visualizer")
                    || low.contains("remaster")
                    || low.contains("feat.")
                    || low.contains("ft.")
                    || low.contains("prod")
                    || low.contains("vietsub")
                    || low.contains("karaoke")
                    || low.contains("hd")
                    || low.contains("4k");
                if is_noise {
                    i += end_rel + 2;
                    continue;
                }
            }
        }
        out.push(open);
        i += 1;
    }
    // Collapse double spaces cleanly
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_trailing_video_tags(input: &str) -> String {
    let mut s = input.trim().to_string();
    loop {
        let low = s.to_ascii_lowercase();
        let mut stripped = false;
        for tag in [
            " official music video",
            " official lyric video",
            " official mv lyrics",
            " official video",
            " official audio",
            " official mv",
            " music video",
            " lyric video",
            " lyrics video",
            " mv lyrics",
            " vietsub",
            " lyrics",
            " official",
            " mv",
        ] {
            if low.ends_with(tag) && s.len() > tag.len() + 1 {
                s.truncate(s.len() - tag.len());
                s = s.trim_end_matches([' ', '-', '|', '/']).trim().to_string();
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    s
}

/// Splits a YouTube-style `"Part A - Part B"` title into clean `(left, right)` halves.
pub fn split_youtube_title_pair(clean_title: &str) -> Option<(String, String)> {
    for sep in [" - ", " \u{2013} ", " \u{2014} "] {
        if let Some((l, r)) = clean_title.split_once(sep) {
            let left = strip_trailing_video_tags(&strip_noise_brackets(l.trim()));
            let right = strip_trailing_video_tags(&strip_noise_brackets(r.trim()));
            if left.chars().count() >= 2 && right.chars().count() >= 2 {
                return Some((left, right));
            }
        }
    }
    None
}

fn title_matches_loosely(record_title: &str, expected_title: &str) -> bool {
    let rt = record_title.to_lowercase();
    let et = expected_title.to_lowercase();
    if rt.contains(&et) || et.contains(&rt) {
        return true;
    }
    let mut matched = 0usize;
    let mut total = 0usize;
    for w in et.split_whitespace() {
        let clean = w.trim_matches(|c: char| !c.is_alphanumeric());
        if clean.chars().count() >= 2 {
            total += 1;
            if rt.contains(clean) {
                matched += 1;
            }
        }
    }
    total > 0 && matched * 2 >= total
}

/// Parses standard LRC synced lyrics (`[mm:ss.xx]Text`) into sorted `LyricLine`s.
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines: Vec<LyricLine> = Vec::new();
    let mut offset_secs: f64 = 0.0;

    for raw_line in lrc.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        // Check [offset:±ms]
        if let Some(rest) = line.strip_prefix("[offset:") {
            if let Some(end) = rest.find(']') {
                if let Ok(ms) = rest[..end].trim().parse::<f64>() {
                    offset_secs = ms / 1000.0;
                }
            }
            continue;
        }

        let mut timestamps = Vec::new();
        let mut cursor = line;
        while cursor.starts_with('[') {
            let Some(close_idx) = cursor.find(']') else {
                break;
            };
            let tag = &cursor[1..close_idx];
            if let Some(ts) = parse_lrc_timestamp(tag) {
                timestamps.push(ts);
                cursor = &cursor[close_idx + 1..];
            } else {
                // Non-timestamp metadata tag like [ar:...], [ti:...] -> skip line
                timestamps.clear();
                break;
            }
        }

        if timestamps.is_empty() {
            continue;
        }
        let raw_text = cursor.trim();
        // Treat pure-symbol / music-note placeholders (e.g. "[00:00.00] ♪", "♫", "...", "---")
        // as empty instrumental markers so the pill shows the full song title instead of a bare "♪"!
        let text = if raw_text.chars().any(|c| c.is_alphanumeric()) {
            raw_text.to_string()
        } else {
            String::new()
        };
        for ts in timestamps {
            if lines.len() >= 2000 {
                break;
            }
            lines.push(LyricLine {
                time_secs: (ts - offset_secs).max(0.0),
                text: text.clone(),
            });
        }
    }

    if !lines.iter().any(|l| !l.text.is_empty()) {
        return Vec::new();
    }
    lines.sort_by(|a, b| {
        a.time_secs
            .partial_cmp(&b.time_secs)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<f64> {
    let (min_str, sec_str) = tag.trim().split_once(':')?;
    let mins: f64 = min_str.trim().parse().ok()?;
    let secs: f64 = sec_str.trim().parse().ok()?;
    if mins < 0.0 || !(0.0..60.0).contains(&secs) {
        return None;
    }
    Some(mins * 60.0 + secs)
}

/// Performs a native Win32 WinHTTP HTTPS GET to `lrclib.net` (ZERO third-party HTTP/TLS crates!).
fn winhttp_get_lrclib(path_and_query: &str) -> Option<(u32, String)> {
    unsafe {
        let session = WinHttpOpen(
            w!("Quanamic/1.0.0 (https://github.com/tmq3007/custom_dynamic_island)"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(session, 3000, 3000, 3000, 4000);

        let conn = WinHttpConnect(session, w!("lrclib.net"), 443, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let wide_path = to_wide(path_and_query);
        let req = WinHttpOpenRequest(
            conn,
            w!("GET"),
            PCWSTR(wide_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let headers = w!("Accept: application/json\r\n");
        let sent = WinHttpSendRequest(req, Some(headers.as_wide()), None, 0, 0, 0).is_ok()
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

        let mut body: Vec<u8> = Vec::with_capacity(4096);
        // Strictly cap response at 512 KB for safety against oversized/malformed responses
        const MAX_BODY_BYTES: usize = 512 * 1024;
        while body.len() < MAX_BODY_BYTES {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(req, &mut avail).is_err() || avail == 0 {
                break;
            }
            let remaining = MAX_BODY_BYTES - body.len();
            let chunk_len = (avail as usize).min(16 * 1024).min(remaining);
            if chunk_len == 0 {
                break;
            }
            let mut buf = vec![0u8; chunk_len];
            let mut read: u32 = 0;
            if WinHttpReadData(req, buf.as_mut_ptr() as *mut _, chunk_len as u32, &mut read)
                .is_err()
                || read == 0
            {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
        }

        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);

        String::from_utf8(body).ok().map(|s| (status_code, s))
    }
}

fn clean_album_query(raw_album: &str) -> String {
    let mut alb = raw_album.trim().to_string();
    for suffix in [
        " - Single",
        " - EP",
        " (Single)",
        " (EP)",
        " (Apple Digital Master)",
        " (Deluxe Edition)",
        " (Deluxe)",
    ] {
        if let Some(stripped) = alb.strip_suffix(suffix) {
            alb = stripped.trim().to_string();
        }
    }
    alb
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

fn fetch_synced_lyrics(
    raw_title: &str,
    raw_artist: &str,
    raw_album: &str,
    duration_secs: f64,
) -> (Vec<LyricLine>, Option<f64>) {
    let (raw_ct, raw_ca) = clean_track_query(raw_title, raw_artist);
    let clean_title = truncate_chars(&raw_ct, 160);
    let clean_artist = truncate_chars(&raw_ca, 120);
    if clean_title.is_empty() {
        return (Vec::new(), None);
    }
    let clean_album = truncate_chars(&clean_album_query(raw_album), 120);

    // 1. Exact LRCLIB match with full metadata (highest precision for Spotify & Apple Music!)
    if !clean_artist.is_empty() {
        let try_get = |with_album: bool| -> Option<(Vec<LyricLine>, Option<f64>)> {
            let mut q = format!(
                "/api/get?track_name={}&artist_name={}",
                url_encode_component(&clean_title),
                url_encode_component(&clean_artist)
            );
            if with_album && !clean_album.is_empty() {
                q.push_str("&album_name=");
                q.push_str(&url_encode_component(&clean_album));
            }
            if duration_secs >= 15.0 {
                q.push_str(&format!("&duration={}", duration_secs.round() as u32));
            }
            let (200, body) = winhttp_get_lrclib(&q)? else {
                return None;
            };
            let rec = serde_json::from_str::<LrcLibRecord>(&body).ok()?;
            let lrc = rec.synced_lyrics?;
            let parsed = parse_lrc(&lrc);
            if parsed.is_empty() {
                None
            } else {
                Some((parsed, rec.duration))
            }
        };

        if !clean_album.is_empty() {
            if let Some(hit) = try_get(true) {
                return hit;
            }
        }
        if let Some(hit) = try_get(false) {
            return hit;
        }
    }

    // 2. Smart LRCLIB search fallback (handles Spotify, Apple Music, and YouTube Music live/MV performances!)
    // Allow up to 40s diff on exact track+artist matches (e.g. YT Music MV intros/outros like 4:14 vs 3:43)
    // while still rejecting 90s Apple Music previews (>100s off)!
    if !clean_artist.is_empty() {
        let search_q = format!(
            "/api/search?track_name={}&artist_name={}",
            url_encode_component(&clean_title),
            url_encode_component(&clean_artist)
        );
        let hit = pick_best_from_search(&search_q, duration_secs, &clean_title, 40.0, false);
        if !hit.0.is_empty() {
            return hit;
        }
    }

    // 3. YouTube MV smart split ("Song - Artist" OR "Artist - Song", ignoring uploader channel name!)
    if let Some((left, right)) = split_youtube_title_pair(&clean_title) {
        // 3a. "Song - Artist" (e.g. "Thành Đô - GUrbane | Official MV Lyrics" on channel "ZuongZero Entertainment")
        let q_song_artist = format!(
            "/api/search?track_name={}&artist_name={}",
            url_encode_component(&left),
            url_encode_component(&right)
        );
        let hit = pick_best_from_search(&q_song_artist, duration_secs, &left, 22.0, false);
        if !hit.0.is_empty() {
            return hit;
        }

        // 3b. "Artist - Song" (e.g. "Sơn Tùng M-TP - Chúng Ta Của Hiện Tại")
        let q_artist_song = format!(
            "/api/search?track_name={}&artist_name={}",
            url_encode_component(&right),
            url_encode_component(&left)
        );
        let hit = pick_best_from_search(&q_artist_song, duration_secs, &right, 22.0, false);
        if !hit.0.is_empty() {
            return hit;
        }

        // 3c. Combined clean query without noisy YouTube channel name
        let q_pair = format!(
            "/api/search?q={}",
            url_encode_component(&format!("{left} {right}"))
        );
        let hit = pick_best_from_search(&q_pair, duration_secs, &left, 16.0, true);
        if !hit.0.is_empty() {
            return hit;
        }
        let hit_r = pick_best_from_search(&q_pair, duration_secs, &right, 16.0, true);
        if !hit_r.0.is_empty() {
            return hit_r;
        }
    }

    // 4. Broader combined fallback (when artist tag differs slightly)
    if !clean_artist.is_empty() {
        let broad_q = format!(
            "/api/search?q={}",
            url_encode_component(&format!("{clean_title} {clean_artist}"))
        );
        let hit = pick_best_from_search(&broad_q, duration_secs, &clean_title, 18.0, true);
        if !hit.0.is_empty() {
            return hit;
        }
    }

    // 5. Title-only fallback (strict duration <= 12s + title verification so random YouTube vlogs
    // and 90-second Apple Music previews NEVER false-match!)
    if duration_secs >= 45.0 {
        let title_q = format!("/api/search?q={}", url_encode_component(&clean_title));
        let hit = pick_best_from_search(&title_q, duration_secs, &clean_title, 12.0, true);
        if !hit.0.is_empty() {
            return hit;
        }
    }

    (Vec::new(), None)
}

fn pick_best_from_search(
    path_and_query: &str,
    duration_secs: f64,
    expected_title: &str,
    max_dur_diff: f64,
    require_title_match: bool,
) -> (Vec<LyricLine>, Option<f64>) {
    let Some((200, body)) = winhttp_get_lrclib(path_and_query) else {
        return (Vec::new(), None);
    };
    let Ok(records) = serde_json::from_str::<Vec<LrcLibRecord>>(&body) else {
        return (Vec::new(), None);
    };

    let mut best_lines: Vec<LyricLine> = Vec::new();
    let mut best_dur: Option<f64> = None;
    let mut best_diff = f64::INFINITY;
    for rec in records {
        let Some(ref lrc) = rec.synced_lyrics else {
            continue;
        };
        if require_title_match {
            let rec_title = rec.track_name.as_deref().unwrap_or("");
            let rec_artist = rec.artist_name.as_deref().unwrap_or("");
            let combined = format!("{rec_title} {rec_artist}");
            if !title_matches_loosely(&combined, expected_title) {
                continue;
            }
        }
        let parsed = parse_lrc(lrc);
        if parsed.is_empty() {
            continue;
        }
        if duration_secs >= 15.0 {
            let diff = rec
                .duration
                .map(|d| (d - duration_secs).abs())
                .unwrap_or(999.0);
            if diff <= max_dur_diff && diff < best_diff {
                best_diff = diff;
                best_lines = parsed;
                best_dur = rec.duration;
            }
        } else {
            return (parsed, rec.duration);
        }
    }
    (best_lines, best_dur)
}

fn spawn_lyrics_worker(
    hwnd_raw: isize,
    msg_id: u32,
    latest_bg: Arc<Mutex<TrackLyrics>>,
    shared: Arc<Mutex<LyricsShared>>,
) {
    let shared_bg = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("lyrics-lrclib".to_string())
        .stack_size(160 * 1024)
        .spawn(move || {
            loop {
                let req = if let Ok(mut st) = shared_bg.lock() {
                    match st.pending_req.take() {
                        Some(r) => r,
                        None => {
                            st.worker_running = false;
                            break;
                        }
                    }
                } else {
                    break;
                };

                let (lines, lrc_dur) =
                    fetch_synced_lyrics(&req.title, &req.artist, &req.album, req.duration_secs);

                let mut publish = false;
                if let Ok(mut st) = shared_bg.lock() {
                    if st.cache_order.len() >= 8 {
                        let oldest = st.cache_order.remove(0);
                        st.cache.remove(&oldest);
                    }
                    st.cache_order.push(req.track_key.clone());
                    st.cache
                        .insert(req.track_key.clone(), (lines.clone(), lrc_dur));
                    if st.pending_req.is_none() && st.active_key == req.track_key {
                        publish = true;
                    }
                }

                if publish {
                    if let Ok(mut guard) = latest_bg.lock() {
                        *guard = TrackLyrics {
                            track_key: req.track_key,
                            status: if lines.is_empty() {
                                LyricStatus::NotFound
                            } else {
                                LyricStatus::Ready
                            },
                            lines,
                            duration_secs: lrc_dur,
                        };
                    }
                    if hwnd_raw != 0 {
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
            }
            // Reclaim transient WinHTTP/Schannel TLS pages immediately upon worker exit
            crate::core::perf::trim_process_working_set();
        });

    if spawned.is_err() {
        if let Ok(mut st) = shared.lock() {
            st.worker_running = false;
        }
    }
}

pub fn start_lyrics_service(hwnd_raw: isize, msg_id: u32) -> LyricsController {
    LyricsController {
        latest: Arc::new(Mutex::new(TrackLyrics::default())),
        shared: Arc::new(Mutex::new(LyricsShared::default())),
        hwnd_raw,
        msg_id,
        last_requested_key: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_lrc_vietnamese_and_multi_timestamp() {
        let sample = "\
[ti:Hà Nội]
[ar:Obito]
[offset:0]
[00:00.00] ♪
[00:10.50]Chào Hà Nội những ngày đông
[00:15.25][01:02.00]Điệp khúc lặp lại
[00:20.00]
";
        let lines = parse_lrc(sample);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0].text, "");
        assert!((lines[1].time_secs - 10.5).abs() < 0.01);
        assert_eq!(lines[1].text, "Chào Hà Nội những ngày đông");
        assert!((lines[2].time_secs - 15.25).abs() < 0.01);
        assert_eq!(lines[2].text, "Điệp khúc lặp lại");
        assert!((lines[3].time_secs - 20.0).abs() < 0.01);
        assert_eq!(lines[3].text, "");
        assert!((lines[4].time_secs - 62.0).abs() < 0.01);
        assert_eq!(lines[4].text, "Điệp khúc lặp lại");
    }

    #[test]
    fn test_clean_track_query_spotify_and_youtube() {
        let (t, a) = clean_track_query("Hà Nội", "Obito, Shiki, VSTRA");
        assert_eq!(t, "Hà Nội");
        assert_eq!(a, "Obito");

        let (t2, a2) = clean_track_query(
            "Vũ. - Không Yêu Em Thì Yêu Ai? (feat. Low G) [Official MV]",
            "YouTube Browser Tab",
        );
        assert_eq!(t2, "Không Yêu Em Thì Yêu Ai?");
        assert_eq!(a2, "Vũ.");

        // Apple Music Windows "Artist — Album" format
        let (t3, a3) = clean_track_query(
            "Chúng Ta Của Hiện Tại",
            "Sơn Tùng M-TP \u{2014} Chúng Ta Của Hiện Tại - Single",
        );
        assert_eq!(t3, "Chúng Ta Của Hiện Tại");
        assert_eq!(a3, "Sơn Tùng M-TP");

        // YouTube MV "Song - Artist | Official MV Lyrics" on a third-party uploader channel
        let (t4, _a4) = clean_track_query(
            "Thành Đô - GUrbane | Official MV Lyrics",
            "ZuongZero Entertainment",
        );
        assert_eq!(t4, "Thành Đô - GUrbane");
        assert_eq!(
            split_youtube_title_pair(&t4),
            Some(("Thành Đô".to_string(), "GUrbane".to_string()))
        );

        // YouTube Music live performance channel tag in artist (`| PERFORMANCE`)
        let (t5, a5) = clean_track_query("chờ chút...", "TINH HÀ \"SAY HI\" | PERFORMANCE");
        assert_eq!(t5, "chờ chút...");
        assert_eq!(a5, "TINH HÀ \"SAY HI\"");
    }

    #[test]
    fn test_url_encode_vietnamese() {
        assert_eq!(url_encode_component("Hà Nội"), "H%C3%A0%20N%E1%BB%99i");
    }
}

// Quanamic — AirClip & Handoff (Zero-Dependency LAN Universal Clipboard & Web Handoff)
//
// Runs an on-demand local Wi-Fi HTTP server (0.00% idle CPU when OFF; kernel-blocked accept() when ON).
// Works with iPhone/iPad (Safari & Apple Shortcuts Back-Tap) and Android (Chrome) with zero cloud & zero accounts.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const AIRCLIP_DEFAULT_PORT: u16 = 47821;
const MAX_BODY_BYTES: usize = 64 * 1024; // 64 KiB cap for text/URL payloads
const MAX_UPLOAD_BYTES: u64 = 250 * 1024 * 1024; // 250 MiB streaming cap for photos/videos
const MAX_HEADER_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AirClipEvent {
    ClipboardPush {
        text: String,
        sender: String,
    },
    HandoffUrl {
        url: String,
        sender: String,
    },
    FileReceived {
        path: String,
        file_name: String,
        size_bytes: u64,
        sender: String,
    },
}

pub struct AirClipController {
    running: Arc<AtomicBool>,
    port: u16,
    pin: Arc<Mutex<String>>,
    lan_ip: Arc<Mutex<String>>,
    pc_clipboard: Arc<Mutex<String>>,
    shared_files: Arc<Mutex<Vec<(String, String, u64)>>>,
    events: Arc<Mutex<Vec<AirClipEvent>>>,
}

impl Default for AirClipController {
    fn default() -> Self {
        Self::new()
    }
}

impl AirClipController {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            port: AIRCLIP_DEFAULT_PORT,
            pin: Arc::new(Mutex::new(String::new())),
            lan_ip: Arc::new(Mutex::new(String::new())),
            pc_clipboard: Arc::new(Mutex::new(String::new())),
            shared_files: Arc::new(Mutex::new(Vec::new())),
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    pub fn url(&self) -> String {
        let ip = self
            .lan_ip
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "127.0.0.1".to_string());
        format!("http://{}:{}", ip, self.port)
    }

    pub fn pin(&self) -> String {
        self.pin.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn qr_url(&self) -> String {
        format!("{}/?pin={}", self.url(), self.pin())
    }

    pub fn update_pc_clipboard(&self, text: &str) {
        if let Ok(mut g) = self.pc_clipboard.lock() {
            *g = text.to_string();
        }
    }

    /// Updates the list of pinned Shelf files exposed for download ONLY while Share is active.
    pub fn sync_shelf_files(&self, paths: &[String]) {
        let mut entries = Vec::with_capacity(paths.len());
        for p in paths {
            if let Ok(meta) = std::fs::metadata(p) {
                if meta.is_file() {
                    let name = std::path::Path::new(p)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "file".to_string());
                    entries.push((p.clone(), name, meta.len()));
                }
            }
        }
        if let Ok(mut g) = self.shared_files.lock() {
            *g = entries;
        }
    }

    pub fn take_events(&self) -> Vec<AirClipEvent> {
        if let Ok(mut g) = self.events.lock() {
            std::mem::take(&mut *g)
        } else {
            Vec::new()
        }
    }

    /// Starts the local AirClip HTTP server on a single 256 KB background thread.
    /// Returns `(url, pin)` on success.
    pub fn start(&mut self, hwnd: HWND, wm_notify: u32) -> Result<(String, String), String> {
        if self.running.load(Ordering::Acquire) {
            return Ok((self.url(), self.pin()));
        }

        // Try default port first, fall back to OS-assigned ephemeral port if busy
        let listener = TcpListener::bind(("0.0.0.0", AIRCLIP_DEFAULT_PORT))
            .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
            .map_err(|e| format!("Bind failed: {e}"))?;
        let actual_port = listener
            .local_addr()
            .map(|a| a.port())
            .unwrap_or(AIRCLIP_DEFAULT_PORT);
        self.port = actual_port;

        let pin_str = generate_pin();
        let ip_str = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".to_string());
        if let Ok(mut g) = self.pin.lock() {
            *g = pin_str.clone();
        }
        if let Ok(mut g) = self.lan_ip.lock() {
            *g = ip_str.clone();
        }

        self.running.store(true, Ordering::Release);
        let running = self.running.clone();
        let pin = self.pin.clone();
        let pc_clip = self.pc_clipboard.clone();
        let shared_files = self.shared_files.clone();
        let events = self.events.clone();
        let hwnd_raw = hwnd.0 as isize;

        let res = std::thread::Builder::new()
            .name("quanamic-airclip".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                for incoming in listener.incoming() {
                    if !running.load(Ordering::Acquire) {
                        break;
                    }
                    if let Ok(stream) = incoming {
                        if !running.load(Ordering::Acquire) {
                            break;
                        }
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
                        let cur_pin = pin.lock().map(|g| g.clone()).unwrap_or_default();
                        handle_client(
                            stream,
                            &cur_pin,
                            &pc_clip,
                            &shared_files,
                            &events,
                            HWND(hwnd_raw as *mut _),
                            wm_notify,
                        );
                    }
                }
                running.store(false, Ordering::Release);
            });

        if let Err(e) = res {
            self.running.store(false, Ordering::Release);
            return Err(format!("Spawn failed: {e}"));
        }

        Ok((format!("http://{}:{}", ip_str, actual_port), pin_str))
    }

    /// Cleanly stops the AirClip server and wakes the blocked `accept()` call immediately.
    pub fn stop(&self) {
        if !self.running.swap(false, Ordering::AcqRel) {
            return;
        }
        // Wake the kernel-blocked TcpListener::accept() on loopback so the thread exits immediately.
        let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(120));
        if let Ok(mut g) = self.events.lock() {
            g.clear();
            g.shrink_to_fit();
        }
        if let Ok(mut g) = self.shared_files.lock() {
            g.clear();
            g.shrink_to_fit();
        }
    }
}

impl Drop for AirClipController {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Generates a 4-digit numeric PIN without external RNG crates.
fn generate_pin() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id() as u128;
    let mixed = nanos.wrapping_mul(6364136223846793005) ^ (pid << 17);
    let code = (mixed % 9000) + 1000;
    format!("{code:04}")
}

/// Discovers the active LAN IPv4 address using a non-transmitting UDP route lookup.
pub fn detect_local_ipv4() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let addr = sock.local_addr().ok()?;
    match addr.ip() {
        std::net::IpAddr::V4(v4) if !v4.is_loopback() => Some(v4.to_string()),
        _ => None,
    }
}

/// Strictly validates Handoff URLs so only safe web links (`http://` or `https://`) can be launched.
pub fn validate_handoff_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        // Require a non-empty host after scheme
        let after_scheme = if lower.starts_with("https://") {
            &trimmed[8..]
        } else {
            &trimmed[7..]
        };
        if after_scheme.is_empty() || after_scheme.starts_with('/') || after_scheme.starts_with(' ') {
            return None;
        }
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn parse_query_param<'a>(target: &'a str, key: &str) -> Option<&'a str> {
    let (_, query) = target.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k.eq_ignore_ascii_case(key) {
                return Some(v);
            }
        }
    }
    None
}

fn detect_sender_label(user_agent: &str) -> String {
    let ua = user_agent.to_ascii_lowercase();
    if ua.contains("iphone") {
        "iPhone".to_string()
    } else if ua.contains("ipad") {
        "iPad".to_string()
    } else if ua.contains("android") {
        "Android".to_string()
    } else if ua.contains("macintosh") || ua.contains("mac os") {
        "Mac".to_string()
    } else if ua.contains("shortcuts") || ua.contains("backgroundshortcutrunner") {
        "iPhone Shortcuts".to_string()
    } else {
        "Phone".to_string()
    }
}

struct HttpHead {
    method: String,
    target: String,
    content_len: u64,
    header_pin: String,
    user_agent: String,
    file_name: String,
    initial_body: Vec<u8>,
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Strictly sanitizes uploaded filenames against path traversal and illegal Windows characters.
pub fn sanitize_upload_filename(raw: &str) -> String {
    let decoded = percent_decode(raw);
    let base = decoded
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("airclip_file")
        .trim();
    let mut clean: String = base
        .chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .take(120)
        .collect();
    clean = clean.trim_matches(['.', ' ']).to_string();
    if clean.is_empty() || clean == "." || clean == ".." {
        "airclip_media.bin".to_string()
    } else {
        clean
    }
}

fn airclip_downloads_dir() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Downloads").join("Quanamic AirClip")
}

fn unique_dest_path(dir: &std::path::Path, safe_name: &str) -> PathBuf {
    let first = dir.join(safe_name);
    if !first.exists() {
        return first;
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    if let Some((stem, ext)) = safe_name.rsplit_once('.') {
        dir.join(format!("{stem}_{ts}.{ext}"))
    } else {
        dir.join(format!("{safe_name}_{ts}"))
    }
}

fn read_http_head(stream: &mut TcpStream) -> Option<HttpHead> {
    let mut raw = Vec::with_capacity(1024);
    let mut buf = [0u8; 2048];
    let header_end;

    loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if raw.len() > MAX_HEADER_BYTES {
            return None;
        }
    }

    let head_str = std::str::from_utf8(&raw[..header_end]).ok()?;
    let mut lines = head_str.lines();
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();

    let mut content_len: u64 = 0;
    let mut header_pin = String::new();
    let mut user_agent = String::new();
    let mut file_name = String::new();

    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim();
            if kl == "content-length" {
                content_len = vt.parse::<u64>().unwrap_or(0);
            } else if kl == "x-airclip-pin" {
                header_pin = vt.to_string();
            } else if kl == "user-agent" {
                user_agent = vt.to_string();
            } else if kl == "x-file-name" {
                file_name = vt.to_string();
            }
        }
    }

    Some(HttpHead {
        method,
        target,
        content_len,
        header_pin,
        user_agent,
        file_name,
        initial_body: raw[header_end..].to_vec(),
    })
}

fn read_small_body(stream: &mut TcpStream, initial: &[u8], content_len: u64) -> String {
    let cap = (content_len as usize).min(MAX_BODY_BYTES);
    let mut body = Vec::with_capacity(cap);
    let take_init = initial.len().min(cap);
    body.extend_from_slice(&initial[..take_init]);
    let mut buf = [0u8; 2048];
    while body.len() < cap {
        let to_read = (cap - body.len()).min(buf.len());
        match stream.read(&mut buf[..to_read]) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&buf[..n]),
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&body).to_string()
}

/// Streams a photo/video upload directly to disk using a fixed 8 KiB stack buffer (zero RAM bloat).
fn stream_upload_to_disk(
    stream: &mut TcpStream,
    initial: &[u8],
    content_len: u64,
    raw_name: &str,
) -> Result<(PathBuf, String, u64), &'static str> {
    if content_len == 0 || content_len > MAX_UPLOAD_BYTES {
        return Err("File too large or empty (max 250 MB)");
    }
    let dir = airclip_downloads_dir();
    std::fs::create_dir_all(&dir).map_err(|_| "Cannot create Downloads folder")?;
    let safe_name = sanitize_upload_filename(raw_name);
    let dest = unique_dest_path(&dir, &safe_name);
    let final_name = dest
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or(safe_name);

    let mut file = std::fs::File::create(&dest).map_err(|_| "Cannot create target file")?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));

    let mut written: u64 = 0;
    let init_take = (initial.len() as u64).min(content_len) as usize;
    if init_take > 0 {
        if file.write_all(&initial[..init_take]).is_err() {
            let _ = std::fs::remove_file(&dest);
            return Err("Disk write failed");
        }
        written += init_take as u64;
    }

    let mut buf = [0u8; 8192];
    while written < content_len {
        let to_read = ((content_len - written) as usize).min(buf.len());
        match stream.read(&mut buf[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                if file.write_all(&buf[..n]).is_err() {
                    let _ = std::fs::remove_file(&dest);
                    return Err("Disk write failed");
                }
                written += n as u64;
            }
            Err(_) => {
                let _ = std::fs::remove_file(&dest);
                return Err("Upload interrupted");
            }
        }
    }
    if written < content_len {
        let _ = std::fs::remove_file(&dest);
        return Err("Incomplete upload");
    }
    let _ = file.flush();
    Ok((dest, final_name, written))
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn verify_pin(target: &str, header_pin: &str, expected_pin: &str) -> bool {
    if expected_pin.is_empty() {
        return false;
    }
    if header_pin == expected_pin {
        return true;
    }
    parse_query_param(target, "pin") == Some(expected_pin)
}

fn guess_mime_type(name: &str) -> &'static str {
    let ext = name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" | "heif" => "image/heic",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" | "json" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn stream_download_from_disk(stream: &mut TcpStream, path: &str, name: &str, inline: bool) {
    let Ok(mut file) = std::fs::File::open(path) else {
        write_response(stream, "404 Not Found", "text/plain; charset=utf-8", "File missing");
        return;
    };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let safe_hdr_name = sanitize_upload_filename(name);
    let mime = guess_mime_type(&safe_hdr_name);
    let disp = if inline { "inline" } else { "attachment" };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(20)));
    let header = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: {mime}\r\n\
         Content-Disposition: {disp}; filename=\"{safe_hdr_name}\"\r\n\
         Content-Length: {size}\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n"
    );
    if stream.write_all(header.as_bytes()).is_err() {
        return;
    }
    let mut buf = [0u8; 8192];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if stream.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let _ = stream.flush();
}

fn handle_client(
    mut stream: TcpStream,
    expected_pin: &str,
    pc_clip: &Arc<Mutex<String>>,
    shared_files: &Arc<Mutex<Vec<(String, String, u64)>>>,
    events: &Arc<Mutex<Vec<AirClipEvent>>>,
    hwnd: HWND,
    wm_notify: u32,
) {
    let Some(head) = read_http_head(&mut stream) else {
        return;
    };
    let path = head.target.split('?').next().unwrap_or("/");
    let sender = detect_sender_label(&head.user_agent);

    if head.method == "GET" && (path == "/" || path == "/index.html") {
        let html = build_mobile_html();
        write_response(&mut stream, "200 OK", "text/html; charset=utf-8", html);
        return;
    }

    if path.starts_with("/api/") {
        if !verify_pin(&head.target, &head.header_pin, expected_pin) {
            write_response(
                &mut stream,
                "403 Forbidden",
                "text/plain; charset=utf-8",
                "Invalid PIN",
            );
            return;
        }

        match (head.method.as_str(), path) {
            ("GET", "/api/pull") => {
                let text = pc_clip.lock().map(|g| g.clone()).unwrap_or_default();
                write_response(&mut stream, "200 OK", "text/plain; charset=utf-8", &text);
            }
            ("GET", "/api/shelf") => {
                let list: Vec<serde_json::Value> = shared_files
                    .lock()
                    .map(|g| {
                        g.iter()
                            .enumerate()
                            .map(|(idx, (_, name, size))| {
                                serde_json::json!({ "idx": idx, "name": name, "size": size })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
                write_response(&mut stream, "200 OK", "application/json; charset=utf-8", &json);
            }
            ("GET", "/api/download") => {
                let idx = parse_query_param(&head.target, "idx")
                    .and_then(|s| s.parse::<usize>().ok());
                let inline = parse_query_param(&head.target, "inline") == Some("1");
                let target_file = idx.and_then(|i| {
                    shared_files
                        .lock()
                        .ok()
                        .and_then(|g| g.get(i).map(|(p, n, _)| (p.clone(), n.clone())))
                });
                if let Some((fpath, fname)) = target_file {
                    stream_download_from_disk(&mut stream, &fpath, &fname, inline);
                } else {
                    write_response(
                        &mut stream,
                        "404 Not Found",
                        "text/plain; charset=utf-8",
                        "File not found in Shelf",
                    );
                }
            }
            ("POST", "/api/push") => {
                let body = read_small_body(&mut stream, &head.initial_body, head.content_len);
                let text = body.trim().to_string();
                if text.is_empty() {
                    write_response(
                        &mut stream,
                        "400 Bad Request",
                        "text/plain; charset=utf-8",
                        "Empty payload",
                    );
                    return;
                }
                if let Ok(mut g) = pc_clip.lock() {
                    *g = text.clone();
                }
                if let Ok(mut ev) = events.lock() {
                    ev.push(AirClipEvent::ClipboardPush { text, sender });
                }
                if !hwnd.0.is_null() {
                    unsafe {
                        let _ = PostMessageW(hwnd, wm_notify, WPARAM(0), LPARAM(0));
                    }
                }
                write_response(&mut stream, "200 OK", "text/plain; charset=utf-8", "OK");
            }
            ("POST", "/api/handoff") => {
                let body = read_small_body(&mut stream, &head.initial_body, head.content_len);
                let Some(valid_url) = validate_handoff_url(&body) else {
                    write_response(
                        &mut stream,
                        "400 Bad Request",
                        "text/plain; charset=utf-8",
                        "Only http:// or https:// URLs allowed",
                    );
                    return;
                };
                if let Ok(mut ev) = events.lock() {
                    ev.push(AirClipEvent::HandoffUrl {
                        url: valid_url,
                        sender,
                    });
                }
                if !hwnd.0.is_null() {
                    unsafe {
                        let _ = PostMessageW(hwnd, wm_notify, WPARAM(0), LPARAM(0));
                    }
                }
                write_response(&mut stream, "200 OK", "text/plain; charset=utf-8", "OK");
            }
            ("POST", "/api/upload") => {
                let raw_name = if !head.file_name.is_empty() {
                    head.file_name.as_str()
                } else {
                    parse_query_param(&head.target, "name").unwrap_or("airclip_media.bin")
                };
                match stream_upload_to_disk(
                    &mut stream,
                    &head.initial_body,
                    head.content_len,
                    raw_name,
                ) {
                    Ok((dest, file_name, size_bytes)) => {
                        if let Ok(mut ev) = events.lock() {
                            ev.push(AirClipEvent::FileReceived {
                                path: dest.to_string_lossy().to_string(),
                                file_name,
                                size_bytes,
                                sender,
                            });
                        }
                        if !hwnd.0.is_null() {
                            unsafe {
                                let _ = PostMessageW(hwnd, wm_notify, WPARAM(0), LPARAM(0));
                            }
                        }
                        write_response(&mut stream, "200 OK", "text/plain; charset=utf-8", "OK");
                    }
                    Err(err_msg) => {
                        write_response(
                            &mut stream,
                            "400 Bad Request",
                            "text/plain; charset=utf-8",
                            err_msg,
                        );
                    }
                }
            }
            _ => {
                write_response(
                    &mut stream,
                    "404 Not Found",
                    "text/plain; charset=utf-8",
                    "Not Found",
                );
            }
        }
        return;
    }

    write_response(
        &mut stream,
        "404 Not Found",
        "text/plain; charset=utf-8",
        "Not Found",
    );
}

fn build_mobile_html() -> &'static str {
    r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no">
<title>Quanamic AirClip</title>
<style>
:root{color-scheme:dark}
*{box-sizing:border-box;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif}
body{margin:0;min-height:100vh;background:radial-gradient(circle at top,#142822,#090b0f 65%);color:#f3f6f8;display:flex;justify-content:center;padding:18px}
.card{width:100%;max-width:440px;background:rgba(255,255,255,.06);border:1px solid rgba(255,255,255,.14);border-radius:22px;padding:18px;backdrop-filter:blur(18px);-webkit-backdrop-filter:blur(18px);height:fit-content}
h1{margin:0 0 4px;font-size:19px;font-weight:700;letter-spacing:-.2px}
.sub{margin:0 0 14px;font-size:12.5px;color:rgba(255,255,255,.62)}
label{display:block;font-size:11.5px;color:rgba(255,255,255,.72);margin-bottom:5px;font-weight:600}
input,textarea{width:100%;border-radius:12px;border:1px solid rgba(255,255,255,.16);background:rgba(0,0,0,.34);color:#fff;padding:11px 12px;font-size:15px;outline:none}
input:focus,textarea:focus{border-color:#34d399}
textarea{min-height:108px;resize:vertical;margin-bottom:10px}
.row{display:flex;gap:8px;margin-bottom:10px}
button{flex:1;border:0;border-radius:12px;padding:12px 10px;font-size:14px;font-weight:600;cursor:pointer;transition:transform .08s}
button:active{transform:scale(.98)}
.primary{background:#34d399;color:#052016}
.sec{background:rgba(255,255,255,.12);color:#fff;border:1px solid rgba(255,255,255,.14)}
.handoff{background:rgba(56,189,248,.22);color:#bae6fd;border:1px solid rgba(56,189,248,.38)}
.status{min-height:20px;font-size:12.5px;color:#34d399;margin-top:4px;text-align:center}
details{margin-top:12px;border-top:1px solid rgba(255,255,255,.1);padding-top:10px;font-size:12px;color:rgba(255,255,255,.68);line-height:1.5}
summary{cursor:pointer;font-weight:600;color:rgba(255,255,255,.85)}
code{background:rgba(255,255,255,.1);padding:2px 5px;border-radius:5px;color:#a7f3d0;word-break:break-all}
</style>
</head>
<body>
<div class="card">
  <h1>Quanamic AirClip</h1>
  <p class="sub">LAN Universal Clipboard &amp; Web Handoff</p>
  <label for="pin">4-Digit PIN (shown in Quanamic)</label>
  <input id="pin" type="tel" maxlength="6" placeholder="e.g. 4829" style="margin-bottom:12px;letter-spacing:3px;font-weight:700">
  <label for="txt">Clipboard Text / URL</label>
  <textarea id="txt" placeholder="Paste text or link here..."></textarea>
  <div class="row">
    <button class="primary" onclick="pushClip()">Send to PC</button>
    <button class="sec" onclick="pullClip()">Get from PC</button>
  </div>
  <div class="row">
    <button class="handoff" onclick="handoffUrl()">Handoff Web (Open on PC)</button>
  </div>
  <div class="row">
    <input id="fileIn" type="file" accept="image/*,video/*,*/*" multiple style="display:none" onchange="uploadFiles(this.files)">
    <button class="sec" style="border-color:rgba(167,139,250,.45);color:#ddd6fe;background:rgba(167,139,250,.18)" onclick="document.getElementById('fileIn').click()">Send Photo / Video / File</button>
  </div>
  <div id="barWrap" style="display:none;height:6px;border-radius:99px;background:rgba(255,255,255,.12);overflow:hidden;margin-bottom:8px">
    <div id="barFill" style="height:100%;width:0%;background:#34d399;transition:width .12s"></div>
  </div>
  <div id="st" class="status"></div>
  <div style="margin-top:12px;border-top:1px solid rgba(255,255,255,.1);padding-top:10px">
    <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px">
      <span style="font-size:12px;font-weight:600;color:rgba(255,255,255,.84)">Files from PC (Shelf)</span>
      <button class="sec" style="flex:0;padding:4px 10px;font-size:11.5px;border-radius:8px" onclick="loadShelf(true)">Refresh</button>
    </div>
    <div id="shelfList" style="display:flex;flex-direction:column;gap:6px;font-size:12.5px;color:rgba(255,255,255,.55)">Tap Refresh to load pinned PC files</div>
  </div>
  <details>
    <summary>iPhone 1-Tap Back-Tap Shortcut</summary>
    <p>In Apple <b>Shortcuts</b>:<br>
    • <b>Send to PC:</b> Get Clipboard → Get Contents of URL <code>POST /api/push?pin=PIN</code> (Body: File/Clipboard).<br>
    • <b>Get from PC:</b> Get Contents of URL <code>GET /api/pull?pin=PIN</code> → Copy to Clipboard.<br>
    Bind to <b>Settings → Accessibility → Touch → Back Tap</b>!</p>
  </details>
</div>
<script>
const pinEl=document.getElementById('pin'),txtEl=document.getElementById('txt'),stEl=document.getElementById('st');
const qPin=new URLSearchParams(location.search).get('pin');
if(qPin){localStorage.setItem('q_airclip_pin',qPin.trim());}
pinEl.value=(qPin||localStorage.getItem('q_airclip_pin')||'').trim();
pinEl.addEventListener('input',()=>localStorage.setItem('q_airclip_pin',pinEl.value.trim()));
function msg(t,err){stEl.style.color=err?'#f87171':'#34d399';stEl.textContent=t;}
async function pushClip(){
  const p=pinEl.value.trim(),v=txtEl.value.trim();
  if(!p)return msg('Enter 4-digit PIN first',1);
  if(!v)return msg('Nothing to send',1);
  const r=await fetch('/api/push',{method:'POST',headers:{'X-AirClip-Pin':p},body:v});
  msg(r.ok?'Copied to Windows Clipboard!':await r.text(),!r.ok);
}
async function pullClip(){
  const p=pinEl.value.trim();
  if(!p)return msg('Enter 4-digit PIN first',1);
  loadShelf();
  const r=await fetch('/api/pull',{headers:{'X-AirClip-Pin':p}});
  if(!r.ok)return msg(await r.text(),1);
  const t=await r.text();
  txtEl.value=t;
  if(!t)return msg('Refreshed PC files below!');
  try{await navigator.clipboard.writeText(t);msg('Copied from PC to Phone!');}
  catch{txtEl.select();msg('Loaded from PC — tap & copy');}
}
async function handoffUrl(){
  const p=pinEl.value.trim(),v=txtEl.value.trim();
  if(!p)return msg('Enter 4-digit PIN first',1);
  if(!v)return msg('Paste an http(s):// URL first',1);
  const r=await fetch('/api/handoff',{method:'POST',headers:{'X-AirClip-Pin':p},body:v});
  msg(r.ok?'Opened on Windows!':await r.text(),!r.ok);
}
async function uploadFiles(files){
  const p=pinEl.value.trim();
  if(!p)return msg('Enter 4-digit PIN first',1);
  if(!files||!files.length)return;
  const bw=document.getElementById('barWrap'),bf=document.getElementById('barFill');
  bw.style.display='block';
  for(let i=0;i<files.length;i++){
    const f=files[i];
    msg(`Sending ${f.name} (${i+1}/${files.length})...`);
    await new Promise((resolve)=>{
      const xhr=new XMLHttpRequest();
      xhr.open('POST','/api/upload?pin='+encodeURIComponent(p));
      xhr.setRequestHeader('X-AirClip-Pin',p);
      xhr.setRequestHeader('X-File-Name',encodeURIComponent(f.name));
      xhr.upload.onprogress=(e)=>{if(e.lengthComputable)bf.style.width=Math.round(e.loaded*100/e.total)+'%';};
      xhr.onload=()=>{msg(xhr.status===200?`Sent ${f.name} to Windows Shelf & Clipboard!`:xhr.responseText,xhr.status!==200);resolve();};
      xhr.onerror=()=>{msg('Upload failed',1);resolve();};
      xhr.send(f);
    });
  }
  setTimeout(()=>{bw.style.display='none';bf.style.width='0%';},1200);
  document.getElementById('fileIn').value='';
  loadShelf();
}
function fmtSz(b){return b>=1048576?(b/1048576).toFixed(1)+' MB':Math.max(1,Math.round(b/1024))+' KB';}
function isImg(n){return /\.(png|jpe?g|gif|webp|bmp|heic)$/i.test(n);}
let lastShelfSig='';
async function loadShelf(force){
  const p=pinEl.value.trim(),el=document.getElementById('shelfList');
  if(!p){el.textContent='Enter PIN above first';return;}
  try{
    const r=await fetch('/api/shelf?pin='+encodeURIComponent(p),{headers:{'X-AirClip-Pin':p}});
    if(!r.ok){el.textContent='Invalid PIN';return;}
    const items=await r.json();
    const sig=JSON.stringify(items);
    if(!force&&sig===lastShelfSig)return;
    lastShelfSig=sig;
    if(!items.length){el.textContent='Drop photos/files into Quanamic Share on PC to download here';return;}
    el.innerHTML='';
    for(const it of items){
      const row=document.createElement('div');
      row.style='display:flex;align-items:center;justify-content:space-between;gap:8px;background:rgba(255,255,255,.07);border-radius:10px;padding:7px 10px';
      const dlUrl=`/api/download?idx=${it.idx}&pin=${encodeURIComponent(p)}`;
      if(isImg(it.name)){
        const th=document.createElement('a');
        th.href=dlUrl+'&inline=1';th.target='_blank';
        const im=document.createElement('img');
        im.src=dlUrl+'&inline=1';
        im.style='width:40px;height:40px;object-fit:cover;border-radius:7px;flex-shrink:0;border:1px solid rgba(255,255,255,.18)';
        th.appendChild(im);row.appendChild(th);
      }
      const info=document.createElement('span');
      info.style='overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:#fff;flex:1;font-size:12px';
      info.textContent=`${it.name} (${fmtSz(it.size)})`;
      const a=document.createElement('a');
      a.href=dlUrl;
      a.download=it.name;
      a.textContent='Download';
      a.style='background:#34d399;color:#052016;font-weight:700;font-size:11.5px;padding:6px 10px;border-radius:8px;text-decoration:none;flex-shrink:0';
      row.appendChild(info);row.appendChild(a);el.appendChild(row);
    }
  }catch{}
}
if(pinEl.value)loadShelf(true);
setInterval(()=>{if(!document.hidden&&pinEl.value.trim())loadShelf(false);},3000);
document.addEventListener('visibilitychange',()=>{if(!document.hidden&&pinEl.value.trim())loadShelf(true);});
</script>
</body>
</html>"#
}

/// Pure-Rust ISO/IEC 18004 QR Code (Version 3, Error Correction Level L, 29×29 modules).
/// Supports up to 53 UTF-8 bytes — plenty for LAN URLs like `http://192.168.100.255:47821/?pin=4829`.
#[derive(Debug, Clone)]
pub struct QrMatrix {
    pub size: usize,
    pub dark: Vec<bool>,
}

impl QrMatrix {
    #[inline]
    pub fn is_dark(&self, row: usize, col: usize) -> bool {
        self.dark[row * self.size + col]
    }
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut res = 0u8;
    while b != 0 {
        if (b & 1) != 0 {
            res ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    res
}

fn rs_ec_bytes(data: &[u8], ec_len: usize) -> Vec<u8> {
    let mut gen = vec![0u8; ec_len + 1];
    gen[0] = 1;
    let mut root = 1u8;
    for i in 0..ec_len {
        for j in (1..=i + 1).rev() {
            gen[j] ^= gf_mul(gen[j - 1], root);
        }
        root = gf_mul(root, 2);
    }
    let mut rem = vec![0u8; ec_len];
    for &byte in data {
        let factor = byte ^ rem[0];
        rem.copy_within(1.., 0);
        rem[ec_len - 1] = 0;
        for j in 0..ec_len {
            rem[j] ^= gf_mul(gen[j + 1], factor);
        }
    }
    rem
}

fn qr_format_bits_l(mask: u8) -> u16 {
    let data = ((0b01u16 << 3) | (mask as u16 & 7)) << 10;
    let mut rem = data;
    for shift in (0..=4).rev() {
        if (rem & (1 << (shift + 10))) != 0 {
            rem ^= 0x537 << shift;
        }
    }
    (data | rem) ^ 0x5412
}

pub fn encode_qr_v3_l(text: &str) -> Option<QrMatrix> {
    const SIZE: usize = 29;
    const DATA_CW: usize = 55;
    const EC_CW: usize = 15;

    let bytes = text.as_bytes();
    if bytes.len() > 53 {
        return None;
    }

    // 1. Build bit stream: Byte mode (0100) + 8-bit length + bytes + terminator + pad bytes
    let mut bits: Vec<bool> = Vec::with_capacity(DATA_CW * 8);
    let push_bits = |v: &mut Vec<bool>, val: u32, count: usize| {
        for i in (0..count).rev() {
            v.push(((val >> i) & 1) != 0);
        }
    };
    push_bits(&mut bits, 0b0100, 4);
    push_bits(&mut bits, bytes.len() as u32, 8);
    for &b in bytes {
        push_bits(&mut bits, b as u32, 8);
    }
    let term = (DATA_CW * 8 - bits.len()).min(4);
    push_bits(&mut bits, 0, term);
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut codewords = Vec::with_capacity(DATA_CW + EC_CW);
    for chunk in bits.chunks_exact(8) {
        let mut b = 0u8;
        for &bit in chunk {
            b = (b << 1) | (bit as u8);
        }
        codewords.push(b);
    }
    let pad = [0xECu8, 0x11u8];
    let mut p_idx = 0;
    while codewords.len() < DATA_CW {
        codewords.push(pad[p_idx & 1]);
        p_idx += 1;
    }
    let ec = rs_ec_bytes(&codewords, EC_CW);
    codewords.extend_from_slice(&ec);

    // 2. Place fixed function patterns & mark reserved cells
    let mut base = vec![false; SIZE * SIZE];
    let mut reserved = vec![false; SIZE * SIZE];
    let set_fn = |base: &mut [bool], res: &mut [bool], r: isize, c: isize, val: bool| {
        if (0..SIZE as isize).contains(&r) && (0..SIZE as isize).contains(&c) {
            let idx = (r as usize) * SIZE + (c as usize);
            base[idx] = val;
            res[idx] = true;
        }
    };

    // Finder patterns (7×7) + 1-module white separators
    for &(fr, fc) in &[(0isize, 0isize), (0, 22), (22, 0)] {
        for dr in -1..=7 {
            for dc in -1..=7 {
                let in_finder = (0..=6).contains(&dr) && (0..=6).contains(&dc);
                let dark = in_finder
                    && (dr == 0
                        || dr == 6
                        || dc == 0
                        || dc == 6
                        || ((2..=4).contains(&dr) && (2..=4).contains(&dc)));
                set_fn(&mut base, &mut reserved, fr + dr, fc + dc, dark);
            }
        }
    }

    // Alignment pattern (5×5) centered at (22, 22)
    for dr in -2..=2isize {
        for dc in -2..=2isize {
            let dark = dr.abs().max(dc.abs()) != 1;
            set_fn(&mut base, &mut reserved, 22 + dr, 22 + dc, dark);
        }
    }

    // Timing patterns
    for i in 8..21isize {
        let dark = (i % 2) == 0;
        set_fn(&mut base, &mut reserved, 6, i, dark);
        set_fn(&mut base, &mut reserved, i, 6, dark);
    }

    // Dark module at (21, 8)
    set_fn(&mut base, &mut reserved, 21, 8, true);

    // Reserve format information strips
    for i in 0..9isize {
        if !reserved[(8 * SIZE) + i as usize] {
            set_fn(&mut base, &mut reserved, 8, i, false);
        }
        if !reserved[(i as usize) * SIZE + 8] {
            set_fn(&mut base, &mut reserved, i, 8, false);
        }
    }
    for i in 0..8isize {
        set_fn(&mut base, &mut reserved, 8, SIZE as isize - 1 - i, false);
    }
    for i in 0..7isize {
        set_fn(&mut base, &mut reserved, SIZE as isize - 1 - i, 8, false);
    }

    // 3. Zig-zag data placement
    let mut bit_idx = 0usize;
    let total_bits = codewords.len() * 8;
    let mut col: isize = (SIZE - 1) as isize;
    let mut upward = true;
    while col > 0 {
        if col == 6 {
            col -= 1;
        }
        for step in 0..SIZE {
            let r = if upward { SIZE - 1 - step } else { step };
            for dx in 0..2isize {
                let c = (col - dx) as usize;
                let idx = r * SIZE + c;
                if !reserved[idx] {
                    let bit = if bit_idx < total_bits {
                        ((codewords[bit_idx / 8] >> (7 - (bit_idx % 8))) & 1) != 0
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

    // 4. Evaluate all 8 standard masks and pick the cleanest one
    let mut best_dark = base.clone();
    let mut best_score = u32::MAX;
    for mask in 0..8u8 {
        let mut cand = base.clone();
        for r in 0..SIZE {
            for c in 0..SIZE {
                let idx = r * SIZE + c;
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

        // Write 15-bit format info (MSB bit 14 -> LSB bit 0)
        let fmt = qr_format_bits_l(mask);
        let top_left: [(usize, usize); 15] = [
            (8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 7), (8, 8),
            (7, 8), (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8),
        ];
        let split: [(usize, usize); 15] = [
            (28, 8), (27, 8), (26, 8), (25, 8), (24, 8), (23, 8), (22, 8),
            (8, 21), (8, 22), (8, 23), (8, 24), (8, 25), (8, 26), (8, 27), (8, 28),
        ];
        for i in 0..15 {
            let bit = ((fmt >> (14 - i)) & 1) != 0;
            cand[top_left[i].0 * SIZE + top_left[i].1] = bit;
            cand[split[i].0 * SIZE + split[i].1] = bit;
        }

        // Fast penalty: 2×2 monochrome blocks + dark/light balance
        let mut penalty = 0u32;
        let mut dark_count = 0u32;
        for r in 0..SIZE {
            for c in 0..SIZE {
                let d = cand[r * SIZE + c];
                if d {
                    dark_count += 1;
                }
                if r + 1 < SIZE && c + 1 < SIZE {
                    if d == cand[r * SIZE + c + 1]
                        && d == cand[(r + 1) * SIZE + c]
                        && d == cand[(r + 1) * SIZE + c + 1]
                    {
                        penalty += 3;
                    }
                }
            }
        }
        let pct = (dark_count * 100) / (SIZE * SIZE) as u32;
        penalty += pct.abs_diff(50) * 2;
        if penalty < best_score {
            best_score = penalty;
            best_dark = cand;
        }
    }

    Some(QrMatrix {
        size: SIZE,
        dark: best_dark,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_qr_v3_l_standard_format_and_patterns() {
        // ISO/IEC 18004 Table C.1: ECC-L + Mask 0 format string MUST be 0x77C4
        assert_eq!(qr_format_bits_l(0), 0x77C4);
        let qr = encode_qr_v3_l("http://192.168.1.10:47821/?pin=4829").expect("qr v3-l");
        assert_eq!(qr.size, 29);
        assert_eq!(qr.dark.len(), 29 * 29);
        // Top-left finder center (3,3) is dark, separator (7,0) is light
        assert!(qr.is_dark(3, 3));
        assert!(!qr.is_dark(7, 0));
        // Alignment center (22,22) is dark, ring (21,22) is light, outer (20,22) is dark
        assert!(qr.is_dark(22, 22));
        assert!(!qr.is_dark(21, 22));
        assert!(qr.is_dark(20, 22));
        // Dark module (21,8) is always dark
        assert!(qr.is_dark(21, 8));
        // Over-capacity (>53 bytes) safely returns None
        assert!(encode_qr_v3_l(&"a".repeat(60)).is_none());
    }

    #[test]
    fn unit_sanitize_upload_filename_blocks_traversal() {
        assert_eq!(sanitize_upload_filename("../../Windows/evil.exe"), "evil.exe");
        assert_eq!(sanitize_upload_filename("C:\\Users\\a\\photo%201.jpg"), "photo 1.jpg");
        assert_eq!(sanitize_upload_filename("..."), "airclip_media.bin");
        assert_eq!(sanitize_upload_filename("video:1*2?.mp4"), "video12.mp4");
    }

    #[test]
    fn unit_validate_handoff_url_allows_only_http_https() {
        assert_eq!(
            validate_handoff_url("  https://github.com/tmq3007/quanamic  "),
            Some("https://github.com/tmq3007/quanamic".to_string())
        );
        assert_eq!(
            validate_handoff_url("http://example.com/path?a=1"),
            Some("http://example.com/path?a=1".to_string())
        );
        assert_eq!(validate_handoff_url("file:///C:/Windows/win.ini"), None);
        assert_eq!(validate_handoff_url("javascript:alert(1)"), None);
        assert_eq!(validate_handoff_url("cmd.exe /c calc"), None);
        assert_eq!(validate_handoff_url("https://"), None);
        assert_eq!(validate_handoff_url("https://a.com\r\nInjected"), None);
    }

    #[test]
    fn unit_pin_verification_query_and_header() {
        assert!(verify_pin("/api/pull?pin=4829", "", "4829"));
        assert!(verify_pin("/api/pull", "4829", "4829"));
        assert!(!verify_pin("/api/pull?pin=0000", "", "4829"));
        assert!(!verify_pin("/api/pull", "", "4829"));
        assert!(!verify_pin("/api/pull?pin=4829", "", ""));
    }

    #[test]
    fn integration_airclip_loopback_push_pull_and_auth() {
        let mut ctrl = AirClipController::new();
        let (url, pin) = ctrl.start(HWND(std::ptr::null_mut()), 0).expect("start ok");
        let port = ctrl.port;
        assert!(url.contains(&port.to_string()));
        assert_eq!(pin.len(), 4);

        // 1. Unauthorized pull must return 403
        let mut s1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s1.write_all(b"GET /api/pull?pin=0000 HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp1 = String::new();
        s1.read_to_string(&mut resp1).unwrap();
        assert!(resp1.starts_with("HTTP/1.1 403"));

        // 2. Authorized push must enqueue ClipboardPush & update pc_clipboard
        let body = "Hello from iPhone";
        let req2 = format!(
            "POST /api/push HTTP/1.1\r\nHost: localhost\r\nX-AirClip-Pin: {pin}\r\nUser-Agent: iPhone\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut s2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s2.write_all(req2.as_bytes()).unwrap();
        let mut resp2 = String::new();
        s2.read_to_string(&mut resp2).unwrap();
        assert!(resp2.starts_with("HTTP/1.1 200"));

        let evs = ctrl.take_events();
        assert_eq!(
            evs,
            vec![AirClipEvent::ClipboardPush {
                text: "Hello from iPhone".to_string(),
                sender: "iPhone".to_string(),
            }]
        );

        // 3. Authorized pull returns the latest clipboard text
        let req3 = format!("GET /api/pull?pin={pin} HTTP/1.1\r\nHost: localhost\r\n\r\n");
        let mut s3 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s3.write_all(req3.as_bytes()).unwrap();
        let mut resp3 = String::new();
        s3.read_to_string(&mut resp3).unwrap();
        assert!(resp3.starts_with("HTTP/1.1 200"));
        assert!(resp3.ends_with("Hello from iPhone"));

        ctrl.stop();
        assert!(!ctrl.is_running());
    }
}

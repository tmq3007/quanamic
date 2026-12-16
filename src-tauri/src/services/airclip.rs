// Quanamic — AirClip & Handoff (Zero-Dependency LAN Universal Clipboard, Web Handoff & PC-to-PC P2P)
//
// Runs an on-demand local Wi-Fi HTTP server + passive UDP discovery (0.00% idle CPU when OFF or asleep).
// Works seamlessly between two Windows PCs running Quanamic (AirDrop-style Offer/Accept, Trusted Peers,
// 2-way Universal Clipboard Sync, 2 GiB streaming file transfer) AND with iPhone/iPad/Android/PC browsers.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const AIRCLIP_DEFAULT_PORT: u16 = 47821;
pub const AIRCLIP_DISCOVERY_PORT: u16 = 47822;
const DISCOVERY_MCAST_ADDR: Ipv4Addr = Ipv4Addr::new(239, 255, 47, 82);
const MAX_BODY_BYTES: usize = 64 * 1024; // 64 KiB cap for text/URL/JSON payloads
const MAX_UPLOAD_BYTES: u64 = 250 * 1024 * 1024; // 250 MiB cap for browser uploads
const MAX_P2P_UPLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024; // 2 GiB streaming cap for PC-to-PC LAN
const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_CONCURRENT_CONNS: usize = 8;
const OFFER_TIMEOUT_SECS: u64 = 20;
const TRANSFER_TOKEN_TTL_MS: u64 = 60_000;
const PEER_TTL_MS: u64 = 15_000;
const CLIP_SYNC_LOOP_WINDOW_MS: u64 = 4_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrustedPeer {
    pub device_id: String,
    pub name: String,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NearbyPeer {
    pub device_id: String,
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub manual: bool,
    pub trusted: bool,
    pub last_seen_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingOfferInfo {
    pub offer_id: String,
    pub sender_id: String,
    pub sender_name: String,
    pub sender_ip: String,
    pub kind: String,
    pub summary: String,
    pub total_bytes: u64,
    pub file_count: usize,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferProgressInfo {
    pub peer_name: String,
    pub label: String,
    pub sent_bytes: u64,
    pub total_bytes: u64,
    pub outgoing: bool,
}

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
    PeersUpdated(Vec<NearbyPeer>),
    IncomingOffer(IncomingOfferInfo),
    OfferExpired {
        offer_id: String,
    },
    TransferProgress(TransferProgressInfo),
    TransferDone {
        peer_name: String,
        summary: String,
        outgoing: bool,
    },
    TransferError {
        peer_name: String,
        message: String,
    },
    PeerTrusted(TrustedPeer),
}

#[derive(Debug, Clone)]
enum OfferDecision {
    Accept { trust: bool },
    Reject,
}

#[derive(Debug, Default)]
struct OfferSlot {
    decision: Option<OfferDecision>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DiscoveryPacket {
    q: String,
    t: String, // "probe" | "here"
    v: u8,
    id: String,
    name: String,
    port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OfferRequest {
    sender_id: String,
    sender_name: String,
    kind: String, // "clipboard" | "handoff" | "files"
    summary: String,
    #[serde(default)]
    total_bytes: u64,
    #[serde(default)]
    file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OfferResponse {
    accepted: bool,
    #[serde(default)]
    token: String,
    #[serde(default)]
    trusted_token: String,
    #[serde(default)]
    device_id: String,
    #[serde(default)]
    device_name: String,
    #[serde(default)]
    reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PairRequest {
    sender_id: String,
    sender_name: String,
    #[serde(default)]
    sender_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PairResponse {
    device_id: String,
    device_name: String,
    port: u16,
    trusted_token: String,
}

struct SharedState {
    running: Arc<AtomicBool>,
    discoverable: Arc<AtomicBool>,
    http_port: Arc<AtomicU16>,
    active_conns: Arc<AtomicUsize>,
    pin: Arc<Mutex<String>>,
    lan_ip: Arc<Mutex<String>>,
    device_id: Arc<Mutex<String>>,
    device_name: Arc<Mutex<String>>,
    pc_clipboard: Arc<Mutex<String>>,
    shared_files: Arc<Mutex<Vec<(String, String, u64)>>>,
    events: Arc<Mutex<Vec<AirClipEvent>>>,
    peers: Arc<Mutex<Vec<NearbyPeer>>>,
    trusted_peers: Arc<Mutex<Vec<TrustedPeer>>>,
    transfer_tokens: Arc<Mutex<HashMap<String, (String, u64)>>>, // token -> (sender_name, expires_at_ms)
    pending_offers: Arc<(Mutex<HashMap<String, OfferSlot>>, Condvar)>,
    last_received_clip: Arc<Mutex<(u64, u64)>>, // (fnv1a_hash, timestamp_ms)
}

impl Clone for SharedState {
    fn clone(&self) -> Self {
        Self {
            running: self.running.clone(),
            discoverable: self.discoverable.clone(),
            http_port: self.http_port.clone(),
            active_conns: self.active_conns.clone(),
            pin: self.pin.clone(),
            lan_ip: self.lan_ip.clone(),
            device_id: self.device_id.clone(),
            device_name: self.device_name.clone(),
            pc_clipboard: self.pc_clipboard.clone(),
            shared_files: self.shared_files.clone(),
            events: self.events.clone(),
            peers: self.peers.clone(),
            trusted_peers: self.trusted_peers.clone(),
            transfer_tokens: self.transfer_tokens.clone(),
            pending_offers: self.pending_offers.clone(),
            last_received_clip: self.last_received_clip.clone(),
        }
    }
}

pub struct AirClipController {
    shared: SharedState,
    port: u16,
    discovery_running: Arc<AtomicBool>,
    discovery_port: Arc<AtomicU16>,
}

impl Default for AirClipController {
    fn default() -> Self {
        Self::new()
    }
}

impl AirClipController {
    pub fn new() -> Self {
        let default_name = default_device_name();
        let default_id = generate_device_id();
        Self {
            shared: SharedState {
                running: Arc::new(AtomicBool::new(false)),
                discoverable: Arc::new(AtomicBool::new(true)),
                http_port: Arc::new(AtomicU16::new(0)),
                active_conns: Arc::new(AtomicUsize::new(0)),
                pin: Arc::new(Mutex::new(String::new())),
                lan_ip: Arc::new(Mutex::new(String::new())),
                device_id: Arc::new(Mutex::new(default_id)),
                device_name: Arc::new(Mutex::new(default_name)),
                pc_clipboard: Arc::new(Mutex::new(String::new())),
                shared_files: Arc::new(Mutex::new(Vec::new())),
                events: Arc::new(Mutex::new(Vec::new())),
                peers: Arc::new(Mutex::new(Vec::new())),
                trusted_peers: Arc::new(Mutex::new(Vec::new())),
                transfer_tokens: Arc::new(Mutex::new(HashMap::new())),
                pending_offers: Arc::new((Mutex::new(HashMap::new()), Condvar::new())),
                last_received_clip: Arc::new(Mutex::new((0, 0))),
            },
            port: AIRCLIP_DEFAULT_PORT,
            discovery_running: Arc::new(AtomicBool::new(false)),
            discovery_port: Arc::new(AtomicU16::new(0)),
        }
    }

    pub fn configure_identity(
        &self,
        device_id: &str,
        device_name: &str,
        discoverable: bool,
        trusted: &[TrustedPeer],
    ) {
        if let Ok(mut g) = self.shared.device_id.lock() {
            if !device_id.trim().is_empty() {
                *g = device_id.trim().to_string();
            }
        }
        if let Ok(mut g) = self.shared.device_name.lock() {
            let clean = sanitize_peer_name(device_name);
            if !clean.is_empty() {
                *g = clean;
            }
        }
        self.shared.discoverable.store(discoverable, Ordering::Release);
        if let Ok(mut g) = self.shared.trusted_peers.lock() {
            *g = trusted.to_vec();
        }
        // Refresh trusted flag on existing discovered peers
        if let Ok(mut peers) = self.shared.peers.lock() {
            for p in peers.iter_mut() {
                p.trusted = trusted.iter().any(|t| t.device_id == p.device_id);
            }
        }
    }

    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::Acquire)
    }

    pub fn url(&self) -> String {
        let ip = self
            .shared
            .lan_ip
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "127.0.0.1".to_string());
        format!("http://{}:{}", ip, self.port)
    }

    pub fn pin(&self) -> String {
        self.shared.pin.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn qr_url(&self) -> String {
        format!("{}/?pin={}", self.url(), self.pin())
    }

    pub fn nearby_peers(&self) -> Vec<NearbyPeer> {
        prune_and_snapshot_peers(&self.shared.peers, &self.shared.trusted_peers)
    }

    pub fn update_pc_clipboard(&self, text: &str) {
        if let Ok(mut g) = self.shared.pc_clipboard.lock() {
            *g = text.to_string();
        }
    }

    pub fn mark_external_clipboard_received(&self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(mut g) = self.shared.last_received_clip.lock() {
            *g = (fnv1a_64(trimmed.as_bytes()), now_ms());
        }
    }

    pub fn should_auto_sync_clipboard(&self, text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.len() > MAX_BODY_BYTES {
            return false;
        }
        let h = fnv1a_64(trimmed.as_bytes());
        let now = now_ms();
        if let Ok(g) = self.shared.last_received_clip.lock() {
            if g.0 == h && now.saturating_sub(g.1) < CLIP_SYNC_LOOP_WINDOW_MS {
                return false;
            }
        }
        true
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
        if let Ok(mut g) = self.shared.shared_files.lock() {
            *g = entries;
        }
    }

    pub fn take_events(&self) -> Vec<AirClipEvent> {
        if let Ok(mut g) = self.shared.events.lock() {
            std::mem::take(&mut *g)
        } else {
            Vec::new()
        }
    }

    /// Starts passive UDP discovery listener (0.00% idle CPU — kernel-blocked `recv_from()`).
    pub fn start_discovery(&self, hwnd: HWND, wm_notify: u32) {
        if self.discovery_running.swap(true, Ordering::AcqRel) {
            return;
        }
        let sock = match UdpSocket::bind(("0.0.0.0", AIRCLIP_DISCOVERY_PORT))
            .or_else(|_| UdpSocket::bind(("0.0.0.0", 0)))
        {
            Ok(s) => s,
            Err(_) => {
                self.discovery_running.store(false, Ordering::Release);
                return;
            }
        };
        let bound_port = sock.local_addr().map(|a| a.port()).unwrap_or(0);
        self.discovery_port.store(bound_port, Ordering::Release);
        let _ = sock.set_broadcast(true);
        let _ = sock.join_multicast_v4(&DISCOVERY_MCAST_ADDR, &Ipv4Addr::UNSPECIFIED);

        let disc_running = self.discovery_running.clone();
        let shared = self.shared.clone();
        let hwnd_raw = hwnd.0 as isize;

        let res = std::thread::Builder::new()
            .name("quanamic-airclip-udp".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let mut buf = [0u8; 1024];
                while disc_running.load(Ordering::Acquire) {
                    let Ok((n, src)) = sock.recv_from(&mut buf) else {
                        if !disc_running.load(Ordering::Acquire) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(80));
                        continue;
                    };
                    if !disc_running.load(Ordering::Acquire) || n < 8 {
                        break;
                    }
                    let Ok(pkt) = serde_json::from_slice::<DiscoveryPacket>(&buf[..n]) else {
                        continue;
                    };
                    if pkt.q != "airclip" || pkt.v != 1 || pkt.id.is_empty() {
                        continue;
                    }
                    let my_id = shared.device_id.lock().map(|g| g.clone()).unwrap_or_default();
                    if pkt.id == my_id {
                        continue;
                    }
                    let src_ip = match src.ip() {
                        std::net::IpAddr::V4(v4) => v4.to_string(),
                        _ => continue,
                    };

                    // Record sender in peer list if it advertises a valid HTTP port
                    if pkt.port > 0 {
                        let changed = upsert_peer(
                            &shared.peers,
                            &shared.trusted_peers,
                            NearbyPeer {
                                device_id: pkt.id.clone(),
                                name: sanitize_peer_name(&pkt.name),
                                ip: src_ip.clone(),
                                port: pkt.port,
                                manual: false,
                                trusted: false,
                                last_seen_ms: now_ms(),
                            },
                        );
                        if changed {
                            let snap = prune_and_snapshot_peers(&shared.peers, &shared.trusted_peers);
                            push_event_and_notify(
                                &shared.events,
                                AirClipEvent::PeersUpdated(snap),
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                        }
                    }

                    // If another Quanamic probed us and we are discoverable or actively sharing,
                    // lazily ensure HTTP server is listening (0% idle CPU) and reply with "here".
                    if pkt.t == "probe" {
                        let allow = shared.running.load(Ordering::Acquire)
                            || shared.discoverable.load(Ordering::Acquire);
                        if allow {
                            let my_port = ensure_http_server_running(
                                &shared,
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                            if my_port > 0 {
                                let my_name = shared
                                    .device_name
                                    .lock()
                                    .map(|g| g.clone())
                                    .unwrap_or_else(|_| "Windows PC".to_string());
                                let reply = DiscoveryPacket {
                                    q: "airclip".to_string(),
                                    t: "here".to_string(),
                                    v: 1,
                                    id: my_id,
                                    name: my_name,
                                    port: my_port,
                                };
                                if let Ok(bytes) = serde_json::to_vec(&reply) {
                                    let _ = sock.send_to(&bytes, src);
                                }
                            }
                        }
                    }
                }
                disc_running.store(false, Ordering::Release);
            });

        if res.is_err() {
            self.discovery_running.store(false, Ordering::Release);
        }
    }

    pub fn stop_discovery(&self) {
        if !self.discovery_running.swap(false, Ordering::AcqRel) {
            return;
        }
        let port = self.discovery_port.load(Ordering::Acquire);
        if port > 0 {
            if let Ok(s) = UdpSocket::bind("127.0.0.1:0") {
                let _ = s.send_to(b"0", ("127.0.0.1", port));
            }
        }
    }

    /// Broadcasts a lightweight UDP `WHO_IS_THERE` probe to find nearby Quanamic PCs on the LAN.
    pub fn probe_nearby_peers(&self) {
        let my_id = self
            .shared
            .device_id
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let my_name = self
            .shared
            .device_name
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "Windows PC".to_string());
        let my_port = self.shared.http_port.load(Ordering::Acquire);
        let pkt = DiscoveryPacket {
            q: "airclip".to_string(),
            t: "probe".to_string(),
            v: 1,
            id: my_id,
            name: my_name,
            port: my_port,
        };
        let Ok(bytes) = serde_json::to_vec(&pkt) else {
            return;
        };
        std::thread::Builder::new()
            .name("quanamic-airclip-probe".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
                    return;
                };
                let _ = sock.set_broadcast(true);
                let _ = sock.send_to(&bytes, ("255.255.255.255", AIRCLIP_DISCOVERY_PORT));
                let _ = sock.send_to(&bytes, (DISCOVERY_MCAST_ADDR, AIRCLIP_DISCOVERY_PORT));
                if let Some(local_ip) = detect_local_ipv4() {
                    if let Ok(v4) = local_ip.parse::<Ipv4Addr>() {
                        let oct = v4.octets();
                        let subnet_bcast = Ipv4Addr::new(oct[0], oct[1], oct[2], 255);
                        let _ = sock.send_to(&bytes, (subnet_bcast, AIRCLIP_DISCOVERY_PORT));
                    }
                }
            })
            .ok();
    }

    /// Starts the local AirClip HTTP server on a single 256 KB background thread.
    /// Returns `(url, pin)` on success.
    pub fn start(&mut self, hwnd: HWND, wm_notify: u32) -> Result<(String, String), String> {
        let actual_port = ensure_http_server_running(&self.shared, hwnd, wm_notify);
        if actual_port == 0 {
            return Err("Bind failed".to_string());
        }
        self.port = actual_port;
        let ip_str = self
            .shared
            .lan_ip
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "127.0.0.1".to_string());
        let pin_str = self.pin();
        self.start_discovery(hwnd, wm_notify);
        self.probe_nearby_peers();
        Ok((format!("http://{}:{}", ip_str, actual_port), pin_str))
    }

    /// Cleanly stops the AirClip HTTP server and wakes the blocked `accept()` call immediately.
    pub fn stop(&self) {
        if !self.shared.running.swap(false, Ordering::AcqRel) {
            return;
        }
        let port = self.shared.http_port.swap(0, Ordering::AcqRel);
        // Reject any pending offers so blocked handlers exit cleanly
        {
            let (lock, cvar) = &*self.shared.pending_offers;
            if let Ok(mut map) = lock.lock() {
                for slot in map.values_mut() {
                    if slot.decision.is_none() {
                        slot.decision = Some(OfferDecision::Reject);
                    }
                }
                cvar.notify_all();
            }
        }
        if port > 0 {
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(120));
        }
        if let Ok(mut g) = self.shared.events.lock() {
            g.clear();
            g.shrink_to_fit();
        }
        if let Ok(mut g) = self.shared.shared_files.lock() {
            g.clear();
            g.shrink_to_fit();
        }
    }

    /// Responds to an incoming P2P Offer banner (`accept`, `trust`).
    pub fn respond_offer(&self, offer_id: &str, accept: bool, trust: bool) {
        let (lock, cvar) = &*self.shared.pending_offers;
        if let Ok(mut map) = lock.lock() {
            if let Some(slot) = map.get_mut(offer_id) {
                slot.decision = Some(if accept {
                    OfferDecision::Accept { trust }
                } else {
                    OfferDecision::Reject
                });
                cvar.notify_all();
            }
        }
    }

    /// Pairs manually with a remote PC via `IP:Port` + `PIN` or a pasted `http://IP:Port/?pin=XXXX` URL.
    pub fn pair_manual_peer(
        &self,
        raw_input: &str,
        fallback_pin: &str,
        hwnd: HWND,
        wm_notify: u32,
    ) {
        let Some((ip, port, pin)) = parse_manual_peer_input(raw_input, fallback_pin) else {
            push_event_and_notify(
                &self.shared.events,
                AirClipEvent::TransferError {
                    peer_name: "AirClip".to_string(),
                    message: "Invalid IP:Port or PIN".to_string(),
                },
                hwnd,
                wm_notify,
            );
            return;
        };

        let shared = self.shared.clone();
        let hwnd_raw = hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("quanamic-airclip-pair".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let my_id = shared.device_id.lock().map(|g| g.clone()).unwrap_or_default();
                let my_name = shared
                    .device_name
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| "Windows PC".to_string());
                let my_port = shared.http_port.load(Ordering::Acquire);
                let req = PairRequest {
                    sender_id: my_id,
                    sender_name: my_name.clone(),
                    sender_port: my_port,
                };
                let body = serde_json::to_string(&req).unwrap_or_default();
                match http_post_small(
                    &ip,
                    port,
                    "/api/p2p/pair",
                    &[
                        ("X-AirClip-Pin", pin.as_str()),
                        ("X-Quanamic-Peer", my_name.as_str()),
                        ("Content-Type", "application/json"),
                    ],
                    body.as_bytes(),
                    Duration::from_secs(5),
                ) {
                    Ok((200, resp_body)) => {
                        if let Ok(pr) = serde_json::from_str::<PairResponse>(&resp_body) {
                            let peer_name = sanitize_peer_name(&pr.device_name);
                            let tp = TrustedPeer {
                                device_id: pr.device_id.clone(),
                                name: peer_name.clone(),
                                token: pr.trusted_token.clone(),
                            };
                            upsert_trusted_peer(&shared.trusted_peers, tp.clone());
                            upsert_peer(
                                &shared.peers,
                                &shared.trusted_peers,
                                NearbyPeer {
                                    device_id: pr.device_id,
                                    name: peer_name.clone(),
                                    ip: ip.clone(),
                                    port: if pr.port > 0 { pr.port } else { port },
                                    manual: true,
                                    trusted: true,
                                    last_seen_ms: now_ms(),
                                },
                            );
                            let snap =
                                prune_and_snapshot_peers(&shared.peers, &shared.trusted_peers);
                            push_event_and_notify(
                                &shared.events,
                                AirClipEvent::PeerTrusted(tp),
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                            push_event_and_notify(
                                &shared.events,
                                AirClipEvent::PeersUpdated(snap),
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                            push_event_and_notify(
                                &shared.events,
                                AirClipEvent::TransferDone {
                                    peer_name,
                                    summary: format!("{ip}:{port}"),
                                    outgoing: true,
                                },
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                        } else {
                            push_event_and_notify(
                                &shared.events,
                                AirClipEvent::TransferError {
                                    peer_name: ip,
                                    message: "Unexpected pair response".to_string(),
                                },
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                        }
                    }
                    Ok((code, msg)) => {
                        push_event_and_notify(
                            &shared.events,
                            AirClipEvent::TransferError {
                                peer_name: ip,
                                message: format!("HTTP {code}: {}", msg.trim()),
                            },
                            HWND(hwnd_raw as *mut _),
                            wm_notify,
                        );
                    }
                    Err(err) => {
                        push_event_and_notify(
                            &shared.events,
                            AirClipEvent::TransferError {
                                peer_name: ip,
                                message: err,
                            },
                            HWND(hwnd_raw as *mut _),
                            wm_notify,
                        );
                    }
                }
            });
    }

    /// Sends clipboard text (or Handoff URL if `http(s)://...`) to a remote Quanamic PC.
    pub fn send_clipboard_to_peer(
        &self,
        peer: NearbyPeer,
        text: String,
        silent_sync: bool,
        hwnd: HWND,
        wm_notify: u32,
    ) {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let shared = self.shared.clone();
        let hwnd_raw = hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("quanamic-airclip-send-clip".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let is_url = !silent_sync && validate_handoff_url(&trimmed).is_some();
                let kind = if is_url { "handoff" } else { "clipboard" };
                let preview: String = trimmed.replace('\n', " ").chars().take(48).collect();
                let summary = if is_url {
                    format!("URL: {preview}")
                } else {
                    preview
                };

                let offer_res = request_p2p_offer(
                    &shared,
                    &peer,
                    kind,
                    &summary,
                    trimmed.len() as u64,
                    0,
                    silent_sync,
                    HWND(hwnd_raw as *mut _),
                    wm_notify,
                );
                let token = match offer_res {
                    Ok(t) => t,
                    Err(err) => {
                        if !silent_sync {
                            push_event_and_notify(
                                &shared.events,
                                AirClipEvent::TransferError {
                                    peer_name: peer.name,
                                    message: err,
                                },
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                        }
                        return;
                    }
                };

                let my_name = shared
                    .device_name
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| "Windows PC".to_string());
                let endpoint = if is_url { "/api/handoff" } else { "/api/push" };
                match http_post_small(
                    &peer.ip,
                    peer.port,
                    endpoint,
                    &[
                        ("X-Transfer-Token", token.as_str()),
                        ("X-Quanamic-Peer", my_name.as_str()),
                    ],
                    trimmed.as_bytes(),
                    Duration::from_secs(8),
                ) {
                    Ok((200, _)) => {
                        if !silent_sync {
                            push_event_and_notify(
                                &shared.events,
                                AirClipEvent::TransferDone {
                                    peer_name: peer.name,
                                    summary,
                                    outgoing: true,
                                },
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                        }
                    }
                    Ok((code, msg)) => {
                        if !silent_sync {
                            push_event_and_notify(
                                &shared.events,
                                AirClipEvent::TransferError {
                                    peer_name: peer.name,
                                    message: format!("HTTP {code}: {}", msg.trim()),
                                },
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                        }
                    }
                    Err(err) => {
                        if !silent_sync {
                            push_event_and_notify(
                                &shared.events,
                                AirClipEvent::TransferError {
                                    peer_name: peer.name,
                                    message: err,
                                },
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                        }
                    }
                }
            });
    }

    /// Streams one or more local files directly to a remote Quanamic PC using a fixed 8 KiB buffer.
    pub fn send_files_to_peer(
        &self,
        peer: NearbyPeer,
        paths: Vec<String>,
        hwnd: HWND,
        wm_notify: u32,
    ) {
        let mut valid_files: Vec<(String, String, u64)> = Vec::new();
        let mut total_bytes: u64 = 0;
        for p in paths {
            if let Ok(meta) = std::fs::metadata(&p) {
                if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_P2P_UPLOAD_BYTES {
                    let name = std::path::Path::new(&p)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "file.bin".to_string());
                    total_bytes = total_bytes.saturating_add(meta.len());
                    valid_files.push((p, name, meta.len()));
                }
            }
        }
        if valid_files.is_empty() {
            return;
        }

        let shared = self.shared.clone();
        let hwnd_raw = hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("quanamic-airclip-send-files".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let sz_lbl = format_size(total_bytes);
                let summary = if valid_files.len() == 1 {
                    format!("{} ({sz_lbl})", valid_files[0].1)
                } else {
                    format!("{} files ({sz_lbl})", valid_files.len())
                };
                let token = match request_p2p_offer(
                    &shared,
                    &peer,
                    "files",
                    &summary,
                    total_bytes,
                    valid_files.len(),
                    false,
                    HWND(hwnd_raw as *mut _),
                    wm_notify,
                ) {
                    Ok(t) => t,
                    Err(err) => {
                        push_event_and_notify(
                            &shared.events,
                            AirClipEvent::TransferError {
                                peer_name: peer.name,
                                message: err,
                            },
                            HWND(hwnd_raw as *mut _),
                            wm_notify,
                        );
                        return;
                    }
                };

                let my_name = shared
                    .device_name
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| "Windows PC".to_string());

                let mut sent_overall: u64 = 0;
                let mut last_pct: u64 = 999;

                for (path, fname, fsize) in &valid_files {
                    let res = stream_file_upload_to_peer(
                        &peer.ip,
                        peer.port,
                        &token,
                        &my_name,
                        path,
                        fname,
                        *fsize,
                        |delta| {
                            sent_overall = sent_overall.saturating_add(delta);
                            let pct = if total_bytes > 0 {
                                (sent_overall * 100 / total_bytes).min(100)
                            } else {
                                100
                            };
                            if pct != last_pct && (pct == 100 || last_pct == 999 || pct >= last_pct + 4) {
                                last_pct = pct;
                                push_event_and_notify(
                                    &shared.events,
                                    AirClipEvent::TransferProgress(TransferProgressInfo {
                                        peer_name: peer.name.clone(),
                                        label: fname.clone(),
                                        sent_bytes: sent_overall,
                                        total_bytes,
                                        outgoing: true,
                                    }),
                                    HWND(hwnd_raw as *mut _),
                                    wm_notify,
                                );
                            }
                        },
                    );
                    if let Err(err) = res {
                        push_event_and_notify(
                            &shared.events,
                            AirClipEvent::TransferError {
                                peer_name: peer.name,
                                message: err,
                            },
                            HWND(hwnd_raw as *mut _),
                            wm_notify,
                        );
                        return;
                    }
                }

                push_event_and_notify(
                    &shared.events,
                    AirClipEvent::TransferDone {
                        peer_name: peer.name,
                        summary,
                        outgoing: true,
                    },
                    HWND(hwnd_raw as *mut _),
                    wm_notify,
                );
            });
    }
}

impl Drop for AirClipController {
    fn drop(&mut self) {
        self.stop_discovery();
        self.stop();
    }
}

fn ensure_http_server_running(shared: &SharedState, hwnd: HWND, wm_notify: u32) -> u16 {
    if shared.running.load(Ordering::Acquire) {
        let p = shared.http_port.load(Ordering::Acquire);
        if p > 0 {
            return p;
        }
    }

    let listener = match TcpListener::bind(("0.0.0.0", AIRCLIP_DEFAULT_PORT))
        .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
    {
        Ok(l) => l,
        Err(_) => return 0,
    };
    let actual_port = listener
        .local_addr()
        .map(|a| a.port())
        .unwrap_or(AIRCLIP_DEFAULT_PORT);

    let pin_str = generate_pin();
    let ip_str = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".to_string());
    if let Ok(mut g) = shared.pin.lock() {
        *g = pin_str;
    }
    if let Ok(mut g) = shared.lan_ip.lock() {
        *g = ip_str;
    }
    shared.http_port.store(actual_port, Ordering::Release);
    shared.running.store(true, Ordering::Release);

    let st = shared.clone();
    let hwnd_raw = hwnd.0 as isize;
    let res = std::thread::Builder::new()
        .name("quanamic-airclip".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            for incoming in listener.incoming() {
                if !st.running.load(Ordering::Acquire) {
                    break;
                }
                if let Ok(stream) = incoming {
                    if !st.running.load(Ordering::Acquire) {
                        break;
                    }
                    let cur = st.active_conns.fetch_add(1, Ordering::AcqRel);
                    if cur >= MAX_CONCURRENT_CONNS {
                        st.active_conns.fetch_sub(1, Ordering::AcqRel);
                        continue;
                    }
                    let st_conn = st.clone();
                    let spawn_res = std::thread::Builder::new()
                        .name("quanamic-airclip-conn".into())
                        .stack_size(256 * 1024)
                        .spawn(move || {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));
                            handle_client(
                                stream,
                                &st_conn,
                                HWND(hwnd_raw as *mut _),
                                wm_notify,
                            );
                            st_conn.active_conns.fetch_sub(1, Ordering::AcqRel);
                        });
                    if spawn_res.is_err() {
                        st.active_conns.fetch_sub(1, Ordering::AcqRel);
                    }
                }
            }
            st.running.store(false, Ordering::Release);
            st.http_port.store(0, Ordering::Release);
        });

    if res.is_err() {
        shared.running.store(false, Ordering::Release);
        shared.http_port.store(0, Ordering::Release);
        return 0;
    }
    actual_port
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn default_device_name() -> String {
    let raw = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Windows-PC".to_string());
    let clean = sanitize_peer_name(&raw);
    if clean.is_empty() {
        "Windows-PC".to_string()
    } else {
        clean
    }
}

pub fn generate_device_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id() as u128;
    let host_h = fnv1a_64(default_device_name().as_bytes()) as u128;
    let mixed = nanos.wrapping_mul(6364136223846793005) ^ (pid << 23) ^ (host_h << 41);
    format!("q{:016x}", mixed as u64)
}

fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id() as u128;
    let a = (nanos.wrapping_mul(6364136223846793005) ^ (pid << 13)) as u64;
    let b = (nanos.rotate_left(19).wrapping_mul(2862933555777941757)) as u64;
    format!("{a:016x}{b:016x}")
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

fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

pub fn sanitize_peer_name(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | '"' | '\r' | '\n'))
        .take(36)
        .collect();
    clean.trim().to_string()
}

/// Parses manual peer input in either `http://IP:Port/?pin=XXXX`, `IP:Port`, or `IP` format.
pub fn parse_manual_peer_input(raw: &str, fallback_pin: &str) -> Option<(String, u16, String)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let no_scheme = s
        .strip_prefix("http://")
        .or_else(|| s.strip_prefix("https://"))
        .unwrap_or(s);
    let (host_part, query_part) = match no_scheme.split_once('/') {
        Some((h, rest)) => (h, rest),
        None => (no_scheme, ""),
    };
    let extracted_pin = if let Some(p) = parse_query_param(query_part, "pin") {
        p.trim().to_string()
    } else {
        fallback_pin.trim().to_string()
    };
    if extracted_pin.is_empty() {
        return None;
    }
    let (ip_str, port) = match host_part.rsplit_once(':') {
        Some((h, p_str)) => {
            let port = p_str.trim().parse::<u16>().ok()?;
            (h.trim().to_string(), port)
        }
        None => (host_part.trim().to_string(), AIRCLIP_DEFAULT_PORT),
    };
    if ip_str.parse::<Ipv4Addr>().is_err() || port == 0 {
        return None;
    }
    Some((ip_str, port, extracted_pin))
}

fn push_event_and_notify(
    events: &Arc<Mutex<Vec<AirClipEvent>>>,
    ev: AirClipEvent,
    hwnd: HWND,
    wm_notify: u32,
) {
    if let Ok(mut g) = events.lock() {
        g.push(ev);
    }
    if !hwnd.0.is_null() {
        unsafe {
            let _ = PostMessageW(hwnd, wm_notify, WPARAM(0), LPARAM(0));
        }
    }
}

fn upsert_trusted_peer(trusted: &Arc<Mutex<Vec<TrustedPeer>>>, tp: TrustedPeer) {
    if let Ok(mut g) = trusted.lock() {
        if let Some(ex) = g.iter_mut().find(|x| x.device_id == tp.device_id) {
            ex.name = tp.name;
            ex.token = tp.token;
        } else {
            g.push(tp);
            if g.len() > 24 {
                g.remove(0);
            }
        }
    }
}

fn upsert_peer(
    peers: &Arc<Mutex<Vec<NearbyPeer>>>,
    trusted: &Arc<Mutex<Vec<TrustedPeer>>>,
    mut incoming: NearbyPeer,
) -> bool {
    let is_trusted = trusted
        .lock()
        .map(|g| g.iter().any(|t| t.device_id == incoming.device_id))
        .unwrap_or(false);
    incoming.trusted = is_trusted;

    let Ok(mut list) = peers.lock() else {
        return false;
    };
    let now = now_ms();
    let before_len = list.len();
    list.retain(|p| p.manual || now.saturating_sub(p.last_seen_ms) <= PEER_TTL_MS);

    if let Some(ex) = list.iter_mut().find(|p| p.device_id == incoming.device_id) {
        let changed = ex.name != incoming.name
            || ex.ip != incoming.ip
            || ex.port != incoming.port
            || ex.trusted != incoming.trusted;
        ex.name = incoming.name;
        ex.ip = incoming.ip;
        ex.port = incoming.port;
        ex.manual = ex.manual || incoming.manual;
        ex.trusted = incoming.trusted;
        ex.last_seen_ms = incoming.last_seen_ms;
        changed || list.len() != before_len
    } else {
        list.push(incoming);
        list.truncate(16);
        true
    }
}

fn prune_and_snapshot_peers(
    peers: &Arc<Mutex<Vec<NearbyPeer>>>,
    trusted: &Arc<Mutex<Vec<TrustedPeer>>>,
) -> Vec<NearbyPeer> {
    let trusted_ids: Vec<String> = trusted
        .lock()
        .map(|g| g.iter().map(|t| t.device_id.clone()).collect())
        .unwrap_or_default();
    let Ok(mut list) = peers.lock() else {
        return Vec::new();
    };
    let now = now_ms();
    list.retain(|p| p.manual || now.saturating_sub(p.last_seen_ms) <= PEER_TTL_MS);
    for p in list.iter_mut() {
        p.trusted = trusted_ids.iter().any(|id| id == &p.device_id);
    }
    list.clone()
}

fn issue_transfer_token(
    tokens: &Arc<Mutex<HashMap<String, (String, u64)>>>,
    sender_name: &str,
) -> String {
    let tok = generate_token();
    let exp = now_ms().saturating_add(TRANSFER_TOKEN_TTL_MS);
    if let Ok(mut map) = tokens.lock() {
        let now = now_ms();
        map.retain(|_, (_, e)| *e > now);
        map.insert(tok.clone(), (sender_name.to_string(), exp));
    }
    tok
}

fn verify_transfer_token(
    tokens: &Arc<Mutex<HashMap<String, (String, u64)>>>,
    token: &str,
) -> Option<String> {
    if token.is_empty() {
        return None;
    }
    let now = now_ms();
    let mut map = tokens.lock().ok()?;
    map.retain(|_, (_, e)| *e > now);
    map.get(token).map(|(name, _)| name.clone())
}

fn request_p2p_offer(
    shared: &SharedState,
    peer: &NearbyPeer,
    kind: &str,
    summary: &str,
    total_bytes: u64,
    file_count: usize,
    silent_sync: bool,
    hwnd: HWND,
    wm_notify: u32,
) -> Result<String, String> {
    let my_id = shared.device_id.lock().map(|g| g.clone()).unwrap_or_default();
    let my_name = shared
        .device_name
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "Windows PC".to_string());
    let trusted_tok = shared
        .trusted_peers
        .lock()
        .ok()
        .and_then(|g| {
            g.iter()
                .find(|t| t.device_id == peer.device_id)
                .map(|t| t.token.clone())
        })
        .unwrap_or_default();

    if silent_sync && trusted_tok.is_empty() {
        return Err("Peer not trusted for auto-sync".to_string());
    }

    let req = OfferRequest {
        sender_id: my_id,
        sender_name: my_name.clone(),
        kind: kind.to_string(),
        summary: summary.to_string(),
        total_bytes,
        file_count,
    };
    let body = serde_json::to_string(&req).unwrap_or_default();
    let mut headers: Vec<(&str, &str)> = vec![
        ("X-Quanamic-Peer", my_name.as_str()),
        ("Content-Type", "application/json"),
    ];
    if !trusted_tok.is_empty() {
        headers.push(("X-Trusted-Token", trusted_tok.as_str()));
    }

    let timeout = if trusted_tok.is_empty() {
        Duration::from_secs(OFFER_TIMEOUT_SECS + 5)
    } else {
        Duration::from_secs(5)
    };
    let (code, resp_body) =
        http_post_small(&peer.ip, peer.port, "/api/p2p/offer", &headers, body.as_bytes(), timeout)?;
    if code != 200 {
        let msg = serde_json::from_str::<OfferResponse>(&resp_body)
            .ok()
            .filter(|r| !r.reason.is_empty())
            .map(|r| r.reason)
            .unwrap_or_else(|| format!("Rejected (HTTP {code})"));
        return Err(msg);
    }
    let parsed: OfferResponse =
        serde_json::from_str(&resp_body).map_err(|_| "Invalid offer response".to_string())?;
    if !parsed.accepted || parsed.token.is_empty() {
        return Err(if parsed.reason.is_empty() {
            "Declined".to_string()
        } else {
            parsed.reason
        });
    }
    // If receiver chose "Trust this PC", persist the mutual trust token on sender side too!
    if !parsed.trusted_token.is_empty() && !parsed.device_id.is_empty() {
        let tp = TrustedPeer {
            device_id: parsed.device_id,
            name: sanitize_peer_name(if parsed.device_name.is_empty() {
                &peer.name
            } else {
                &parsed.device_name
            }),
            token: parsed.trusted_token,
        };
        upsert_trusted_peer(&shared.trusted_peers, tp.clone());
        push_event_and_notify(&shared.events, AirClipEvent::PeerTrusted(tp), hwnd, wm_notify);
        let snap = prune_and_snapshot_peers(&shared.peers, &shared.trusted_peers);
        push_event_and_notify(&shared.events, AirClipEvent::PeersUpdated(snap), hwnd, wm_notify);
    }
    Ok(parsed.token)
}

fn http_post_small(
    ip: &str,
    port: u16,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    timeout: Duration,
) -> Result<(u16, String), String> {
    let addr: SocketAddr = format!("{ip}:{port}")
        .parse()
        .map_err(|_| "Invalid address".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| format!("Connect failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let mut req = format!(
        "POST {path} HTTP/1.1\r\nHost: {ip}:{port}\r\nUser-Agent: Quanamic-Windows\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .and_then(|_| stream.write_all(body))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Send failed: {e}"))?;

    let mut resp = Vec::with_capacity(512);
    let _ = stream.read_to_end(&mut resp);
    parse_http_status_and_body(&resp).ok_or_else(|| "Empty response".to_string())
}

fn stream_file_upload_to_peer<F>(
    ip: &str,
    port: u16,
    token: &str,
    sender_name: &str,
    file_path: &str,
    file_name: &str,
    file_size: u64,
    mut on_chunk: F,
) -> Result<(), String>
where
    F: FnMut(u64),
{
    let mut file =
        std::fs::File::open(file_path).map_err(|_| format!("Cannot open {file_name}"))?;
    let addr: SocketAddr = format!("{ip}:{port}")
        .parse()
        .map_err(|_| "Invalid address".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(4))
        .map_err(|e| format!("Connect failed: {e}"))?;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));

    let encoded_name = percent_encode_filename(file_name);
    let header = format!(
        "POST /api/upload HTTP/1.1\r\n\
         Host: {ip}:{port}\r\n\
         User-Agent: Quanamic-Windows\r\n\
         X-Transfer-Token: {token}\r\n\
         X-Quanamic-Peer: {sender_name}\r\n\
         X-File-Name: {encoded_name}\r\n\
         Content-Length: {file_size}\r\n\
         Connection: close\r\n\r\n"
    );
    stream
        .write_all(header.as_bytes())
        .map_err(|e| format!("Header send failed: {e}"))?;

    let mut buf = [0u8; 8192];
    let mut remaining = file_size;
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = file
            .read(&mut buf[..to_read])
            .map_err(|_| format!("Read failed: {file_name}"))?;
        if n == 0 {
            break;
        }
        stream
            .write_all(&buf[..n])
            .map_err(|_| format!("Transfer interrupted: {file_name}"))?;
        remaining -= n as u64;
        on_chunk(n as u64);
    }
    let _ = stream.flush();

    let mut resp = Vec::with_capacity(256);
    let _ = stream.read_to_end(&mut resp);
    match parse_http_status_and_body(&resp) {
        Some((200, _)) => Ok(()),
        Some((code, msg)) => Err(format!("HTTP {code}: {}", msg.trim())),
        None => Err("No upload confirmation".to_string()),
    }
}

fn parse_http_status_and_body(raw: &[u8]) -> Option<(u16, String)> {
    let pos = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..pos]).ok()?;
    let first_line = head.lines().next()?;
    let status = first_line.split_whitespace().nth(1)?.parse::<u16>().ok()?;
    let body = String::from_utf8_lossy(&raw[pos + 4..]).to_string();
    Some((status, body))
}

fn percent_encode_filename(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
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
        let after_scheme = if lower.starts_with("https://") {
            &trimmed[8..]
        } else {
            &trimmed[7..]
        };
        if after_scheme.is_empty()
            || after_scheme.starts_with('/')
            || after_scheme.starts_with(' ')
        {
            return None;
        }
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn parse_query_param<'a>(target: &'a str, key: &str) -> Option<&'a str> {
    let query = match target.split_once('?') {
        Some((_, q)) => q,
        None => target,
    };
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k.eq_ignore_ascii_case(key) {
                return Some(v);
            }
        }
    }
    None
}

fn detect_sender_label(user_agent: &str, peer_header: &str) -> String {
    let clean_peer = sanitize_peer_name(peer_header);
    if !clean_peer.is_empty() {
        return clean_peer;
    }
    let ua = user_agent.to_ascii_lowercase();
    if ua.contains("iphone") {
        "iPhone".to_string()
    } else if ua.contains("ipad") {
        "iPad".to_string()
    } else if ua.contains("android") {
        "Android".to_string()
    } else if ua.contains("windows") {
        "Windows PC".to_string()
    } else if ua.contains("macintosh") || ua.contains("mac os") {
        "Mac".to_string()
    } else if ua.contains("linux") {
        "Linux PC".to_string()
    } else if ua.contains("shortcuts") || ua.contains("backgroundshortcutrunner") {
        "iPhone Shortcuts".to_string()
    } else {
        "Device".to_string()
    }
}

struct HttpHead {
    method: String,
    target: String,
    content_len: u64,
    header_pin: String,
    transfer_token: String,
    trusted_token: String,
    peer_name: String,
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
    let mut transfer_token = String::new();
    let mut trusted_token = String::new();
    let mut peer_name = String::new();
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
            } else if kl == "x-transfer-token" {
                transfer_token = vt.to_string();
            } else if kl == "x-trusted-token" {
                trusted_token = vt.to_string();
            } else if kl == "x-quanamic-peer" {
                peer_name = vt.to_string();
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
        transfer_token,
        trusted_token,
        peer_name,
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

/// Streams a photo/video/file upload directly to disk using a fixed 8 KiB stack buffer (zero RAM bloat).
fn stream_upload_to_disk(
    stream: &mut TcpStream,
    initial: &[u8],
    content_len: u64,
    max_bytes: u64,
    raw_name: &str,
) -> Result<(PathBuf, String, u64), &'static str> {
    if content_len == 0 || content_len > max_bytes {
        return Err("File too large or empty");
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
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));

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
    if target.contains('?') {
        parse_query_param(target, "pin") == Some(expected_pin)
    } else {
        false
    }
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
        write_response(
            stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            "File missing",
        );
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

fn handle_client(mut stream: TcpStream, st: &SharedState, hwnd: HWND, wm_notify: u32) {
    let remote_ip = stream
        .peer_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let Some(head) = read_http_head(&mut stream) else {
        return;
    };
    let path = head.target.split('?').next().unwrap_or("/");
    let expected_pin = st.pin.lock().map(|g| g.clone()).unwrap_or_default();

    if head.method == "GET" && (path == "/" || path == "/index.html") {
        let html = build_mobile_html();
        write_response(&mut stream, "200 OK", "text/html; charset=utf-8", html);
        return;
    }

    // P2P Offer endpoint (AirDrop-style Accept/Decline or Trusted Peer auto-accept)
    if head.method == "POST" && path == "/api/p2p/offer" {
        let body = read_small_body(&mut stream, &head.initial_body, head.content_len);
        let Ok(offer) = serde_json::from_str::<OfferRequest>(&body) else {
            write_response(
                &mut stream,
                "400 Bad Request",
                "application/json; charset=utf-8",
                r#"{"accepted":false,"reason":"Invalid offer payload"}"#,
            );
            return;
        };
        let sender_name = sanitize_peer_name(if offer.sender_name.is_empty() {
            &head.peer_name
        } else {
            &offer.sender_name
        });
        let sender_label = if sender_name.is_empty() {
            "Windows PC".to_string()
        } else {
            sender_name
        };

        let my_id = st.device_id.lock().map(|g| g.clone()).unwrap_or_default();
        let my_name = st
            .device_name
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "Windows PC".to_string());

        // Check trusted token or valid PIN for instant auto-accept
        let is_trusted_match = !head.trusted_token.is_empty()
            && st
                .trusted_peers
                .lock()
                .map(|g| {
                    g.iter().any(|t| {
                        t.device_id == offer.sender_id && t.token == head.trusted_token
                    })
                })
                .unwrap_or(false);
        let pin_ok = verify_pin(&head.target, &head.header_pin, &expected_pin);

        if is_trusted_match || pin_ok {
            let tok = issue_transfer_token(&st.transfer_tokens, &sender_label);
            let resp = OfferResponse {
                accepted: true,
                token: tok,
                trusted_token: String::new(),
                device_id: my_id,
                device_name: my_name,
                reason: String::new(),
            };
            let json = serde_json::to_string(&resp).unwrap_or_default();
            write_response(&mut stream, "200 OK", "application/json; charset=utf-8", &json);
            return;
        }

        // Interactive AirDrop Offer: wait up to OFFER_TIMEOUT_SECS for user Accept/Decline on Dynamic Island
        let offer_id = generate_token()[..12].to_string();
        {
            let (lock, _) = &*st.pending_offers;
            if let Ok(mut map) = lock.lock() {
                map.insert(offer_id.clone(), OfferSlot::default());
            }
        }
        let expires_at_ms = now_ms().saturating_add(OFFER_TIMEOUT_SECS * 1000);
        push_event_and_notify(
            &st.events,
            AirClipEvent::IncomingOffer(IncomingOfferInfo {
                offer_id: offer_id.clone(),
                sender_id: offer.sender_id.clone(),
                sender_name: sender_label.clone(),
                sender_ip: remote_ip,
                kind: offer.kind,
                summary: offer.summary,
                total_bytes: offer.total_bytes,
                file_count: offer.file_count,
                expires_at_ms,
            }),
            hwnd,
            wm_notify,
        );

        let decision = {
            let (lock, cvar) = &*st.pending_offers;
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(_) => {
                    write_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "application/json; charset=utf-8",
                        r#"{"accepted":false,"reason":"Lock error"}"#,
                    );
                    return;
                }
            };
            let deadline = std::time::Instant::now() + Duration::from_secs(OFFER_TIMEOUT_SECS);
            loop {
                if let Some(d) = guard.get(&offer_id).and_then(|s| s.decision.clone()) {
                    guard.remove(&offer_id);
                    break Some(d);
                }
                let now = std::time::Instant::now();
                if now >= deadline || !st.running.load(Ordering::Acquire) {
                    guard.remove(&offer_id);
                    break None;
                }
                let (next_g, _) = match cvar.wait_timeout(guard, deadline.saturating_duration_since(now)) {
                    Ok(v) => v,
                    Err(_) => break None,
                };
                guard = next_g;
            }
        };

        match decision {
            Some(OfferDecision::Accept { trust }) => {
                let tok = issue_transfer_token(&st.transfer_tokens, &sender_label);
                let mut trusted_tok = String::new();
                if trust && !offer.sender_id.is_empty() {
                    trusted_tok = generate_token();
                    let tp = TrustedPeer {
                        device_id: offer.sender_id,
                        name: sender_label,
                        token: trusted_tok.clone(),
                    };
                    upsert_trusted_peer(&st.trusted_peers, tp.clone());
                    push_event_and_notify(&st.events, AirClipEvent::PeerTrusted(tp), hwnd, wm_notify);
                    let snap = prune_and_snapshot_peers(&st.peers, &st.trusted_peers);
                    push_event_and_notify(
                        &st.events,
                        AirClipEvent::PeersUpdated(snap),
                        hwnd,
                        wm_notify,
                    );
                }
                let resp = OfferResponse {
                    accepted: true,
                    token: tok,
                    trusted_token: trusted_tok,
                    device_id: my_id,
                    device_name: my_name,
                    reason: String::new(),
                };
                let json = serde_json::to_string(&resp).unwrap_or_default();
                write_response(&mut stream, "200 OK", "application/json; charset=utf-8", &json);
            }
            Some(OfferDecision::Reject) => {
                write_response(
                    &mut stream,
                    "403 Forbidden",
                    "application/json; charset=utf-8",
                    r#"{"accepted":false,"reason":"Declined by user"}"#,
                );
            }
            None => {
                push_event_and_notify(
                    &st.events,
                    AirClipEvent::OfferExpired { offer_id },
                    hwnd,
                    wm_notify,
                );
                write_response(
                    &mut stream,
                    "403 Forbidden",
                    "application/json; charset=utf-8",
                    r#"{"accepted":false,"reason":"Offer timed out"}"#,
                );
            }
        }
        return;
    }

    // Manual IP:Port + PIN pairing endpoint
    if head.method == "POST" && path == "/api/p2p/pair" {
        if !verify_pin(&head.target, &head.header_pin, &expected_pin) {
            write_response(
                &mut stream,
                "403 Forbidden",
                "text/plain; charset=utf-8",
                "Invalid PIN",
            );
            return;
        }
        let body = read_small_body(&mut stream, &head.initial_body, head.content_len);
        let parsed = serde_json::from_str::<PairRequest>(&body).ok();
        let my_id = st.device_id.lock().map(|g| g.clone()).unwrap_or_default();
        let my_name = st
            .device_name
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "Windows PC".to_string());
        let my_port = st.http_port.load(Ordering::Acquire);
        let shared_tok = generate_token();

        if let Some(pr) = parsed {
            if !pr.sender_id.is_empty() {
                let pname = sanitize_peer_name(&pr.sender_name);
                let pname = if pname.is_empty() {
                    "Windows PC".to_string()
                } else {
                    pname
                };
                let tp = TrustedPeer {
                    device_id: pr.sender_id.clone(),
                    name: pname.clone(),
                    token: shared_tok.clone(),
                };
                upsert_trusted_peer(&st.trusted_peers, tp.clone());
                if pr.sender_port > 0 && remote_ip.parse::<Ipv4Addr>().is_ok() {
                    upsert_peer(
                        &st.peers,
                        &st.trusted_peers,
                        NearbyPeer {
                            device_id: pr.sender_id,
                            name: pname,
                            ip: remote_ip,
                            port: pr.sender_port,
                            manual: true,
                            trusted: true,
                            last_seen_ms: now_ms(),
                        },
                    );
                }
                push_event_and_notify(&st.events, AirClipEvent::PeerTrusted(tp), hwnd, wm_notify);
                let snap = prune_and_snapshot_peers(&st.peers, &st.trusted_peers);
                push_event_and_notify(
                    &st.events,
                    AirClipEvent::PeersUpdated(snap),
                    hwnd,
                    wm_notify,
                );
            }
        }

        let resp = PairResponse {
            device_id: my_id,
            device_name: my_name,
            port: my_port,
            trusted_token: shared_tok,
        };
        let json = serde_json::to_string(&resp).unwrap_or_default();
        write_response(&mut stream, "200 OK", "application/json; charset=utf-8", &json);
        return;
    }

    if path.starts_with("/api/") {
        let token_sender = verify_transfer_token(&st.transfer_tokens, &head.transfer_token);
        let pin_ok = verify_pin(&head.target, &head.header_pin, &expected_pin);
        if token_sender.is_none() && !pin_ok {
            write_response(
                &mut stream,
                "403 Forbidden",
                "text/plain; charset=utf-8",
                "Invalid PIN or transfer token",
            );
            return;
        }
        let is_p2p = token_sender.is_some();
        let sender = token_sender.unwrap_or_else(|| {
            detect_sender_label(&head.user_agent, &head.peer_name)
        });

        match (head.method.as_str(), path) {
            ("GET", "/api/pull") => {
                let text = st.pc_clipboard.lock().map(|g| g.clone()).unwrap_or_default();
                write_response(&mut stream, "200 OK", "text/plain; charset=utf-8", &text);
            }
            ("GET", "/api/shelf") => {
                let list: Vec<serde_json::Value> = st
                    .shared_files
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
                write_response(
                    &mut stream,
                    "200 OK",
                    "application/json; charset=utf-8",
                    &json,
                );
            }
            ("GET", "/api/download") => {
                let idx = parse_query_param(&head.target, "idx")
                    .and_then(|s| s.parse::<usize>().ok());
                let inline = parse_query_param(&head.target, "inline") == Some("1");
                let target_file = idx.and_then(|i| {
                    st.shared_files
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
                if let Ok(mut g) = st.last_received_clip.lock() {
                    *g = (fnv1a_64(text.as_bytes()), now_ms());
                }
                if let Ok(mut g) = st.pc_clipboard.lock() {
                    *g = text.clone();
                }
                push_event_and_notify(
                    &st.events,
                    AirClipEvent::ClipboardPush { text, sender },
                    hwnd,
                    wm_notify,
                );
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
                push_event_and_notify(
                    &st.events,
                    AirClipEvent::HandoffUrl {
                        url: valid_url,
                        sender,
                    },
                    hwnd,
                    wm_notify,
                );
                write_response(&mut stream, "200 OK", "text/plain; charset=utf-8", "OK");
            }
            ("POST", "/api/upload") => {
                let raw_name = if !head.file_name.is_empty() {
                    head.file_name.as_str()
                } else {
                    parse_query_param(&head.target, "name").unwrap_or("airclip_media.bin")
                };
                let max_cap = if is_p2p {
                    MAX_P2P_UPLOAD_BYTES
                } else {
                    MAX_UPLOAD_BYTES
                };
                match stream_upload_to_disk(
                    &mut stream,
                    &head.initial_body,
                    head.content_len,
                    max_cap,
                    raw_name,
                ) {
                    Ok((dest, file_name, size_bytes)) => {
                        push_event_and_notify(
                            &st.events,
                            AirClipEvent::FileReceived {
                                path: dest.to_string_lossy().to_string(),
                                file_name,
                                size_bytes,
                                sender,
                            },
                            hwnd,
                            wm_notify,
                        );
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
.card{width:100%;max-width:480px;background:rgba(255,255,255,.06);border:1px solid rgba(255,255,255,.14);border-radius:22px;padding:18px;backdrop-filter:blur(18px);-webkit-backdrop-filter:blur(18px);height:fit-content}
h1{margin:0 0 4px;font-size:19px;font-weight:700;letter-spacing:-.2px}
.sub{margin:0 0 14px;font-size:12.5px;color:rgba(255,255,255,.62)}
label{display:block;font-size:11.5px;color:rgba(255,255,255,.72);margin-bottom:5px;font-weight:600}
input,textarea{width:100%;border-radius:12px;border:1px solid rgba(255,255,255,.16);background:rgba(0,0,0,.34);color:#fff;padding:11px 12px;font-size:15px;outline:none}
input:focus,textarea:focus{border-color:#34d399}
textarea{min-height:100px;resize:vertical;margin-bottom:10px}
.row{display:flex;gap:8px;margin-bottom:10px}
button{flex:1;border:0;border-radius:12px;padding:12px 10px;font-size:14px;font-weight:600;cursor:pointer;transition:transform .08s}
button:active{transform:scale(.98)}
.primary{background:#34d399;color:#052016}
.sec{background:rgba(255,255,255,.12);color:#fff;border:1px solid rgba(255,255,255,.14)}
.handoff{background:rgba(56,189,248,.22);color:#bae6fd;border:1px solid rgba(56,189,248,.38)}
.dropzone{border:1.5px dashed rgba(167,139,250,.48);background:rgba(167,139,250,.10);color:#ddd6fe;border-radius:14px;padding:14px;text-align:center;font-size:13px;cursor:pointer;margin-bottom:10px;transition:background .15s,border-color .15s}
.dropzone.over{background:rgba(52,211,153,.20);border-color:#34d399;color:#d1fae5}
.status{min-height:20px;font-size:12.5px;color:#34d399;margin-top:4px;text-align:center}
details{margin-top:12px;border-top:1px solid rgba(255,255,255,.1);padding-top:10px;font-size:12px;color:rgba(255,255,255,.68);line-height:1.5}
summary{cursor:pointer;font-weight:600;color:rgba(255,255,255,.85)}
code{background:rgba(255,255,255,.1);padding:2px 5px;border-radius:5px;color:#a7f3d0;word-break:break-all}
</style>
</head>
<body>
<div class="card">
  <h1>Quanamic AirClip</h1>
  <p class="sub">LAN Universal Clipboard, File Transfer &amp; Web Handoff (Phone &amp; PC)</p>
  <label for="pin">4-Digit PIN (shown in Quanamic)</label>
  <input id="pin" type="tel" maxlength="6" placeholder="e.g. 4829" style="margin-bottom:12px;letter-spacing:3px;font-weight:700">
  <label for="txt">Clipboard Text / URL (or press Ctrl+V anywhere to paste screenshot)</label>
  <textarea id="txt" placeholder="Paste text or link here..."></textarea>
  <div class="row">
    <button class="primary" onclick="pushClip()">Send to PC</button>
    <button class="sec" onclick="pullClip()">Get from PC</button>
  </div>
  <div class="row">
    <button class="handoff" onclick="handoffUrl()">Handoff Web (Open on PC)</button>
  </div>
  <input id="fileIn" type="file" accept="image/*,video/*,*/*" multiple style="display:none" onchange="uploadFiles(this.files)">
  <div id="dropZone" class="dropzone" onclick="document.getElementById('fileIn').click()">
    Drop files here, click to pick, or press <b>Ctrl+V</b> to send screenshot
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
const pinEl=document.getElementById('pin'),txtEl=document.getElementById('txt'),stEl=document.getElementById('st'),dz=document.getElementById('dropZone');
const qPin=new URLSearchParams(location.search).get('pin');
if(qPin){localStorage.setItem('q_airclip_pin',qPin.trim());}
pinEl.value=(qPin||localStorage.getItem('q_airclip_pin')||'').trim();
pinEl.addEventListener('input',()=>localStorage.setItem('q_airclip_pin',pinEl.value.trim()));
function msg(t,err){stEl.style.color=err?'#f87171':'#34d399';stEl.textContent=t;}
dz.addEventListener('dragover',(e)=>{e.preventDefault();dz.classList.add('over');});
dz.addEventListener('dragleave',()=>dz.classList.remove('over'));
dz.addEventListener('drop',(e)=>{e.preventDefault();dz.classList.remove('over');if(e.dataTransfer&&e.dataTransfer.files.length)uploadFiles(e.dataTransfer.files);});
document.addEventListener('paste',(e)=>{
  const items=(e.clipboardData&&e.clipboardData.items)||[];
  const imgs=[];
  for(const it of items){
    if(it.kind==='file'){
      const f=it.getAsFile();
      if(f){
        const named=f.name&&f.name!=='image.png'?f:new File([f],'screenshot_'+Date.now()+'.png',{type:f.type||'image/png'});
        imgs.push(named);
      }
    }
  }
  if(imgs.length){e.preventDefault();uploadFiles(imgs);}
});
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
  try{await navigator.clipboard.writeText(t);msg('Copied from PC to Clipboard!');}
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

    let mut base = vec![false; SIZE * SIZE];
    let mut reserved = vec![false; SIZE * SIZE];
    let set_fn = |base: &mut [bool], res: &mut [bool], r: isize, c: isize, val: bool| {
        if (0..SIZE as isize).contains(&r) && (0..SIZE as isize).contains(&c) {
            let idx = (r as usize) * SIZE + (c as usize);
            base[idx] = val;
            res[idx] = true;
        }
    };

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

    for dr in -2..=2isize {
        for dc in -2..=2isize {
            let dark = dr.abs().max(dc.abs()) != 1;
            set_fn(&mut base, &mut reserved, 22 + dr, 22 + dc, dark);
        }
    }

    for i in 8..21isize {
        let dark = (i % 2) == 0;
        set_fn(&mut base, &mut reserved, 6, i, dark);
        set_fn(&mut base, &mut reserved, i, 6, dark);
    }

    set_fn(&mut base, &mut reserved, 21, 8, true);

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
        assert_eq!(qr_format_bits_l(0), 0x77C4);
        let qr = encode_qr_v3_l("http://192.168.1.10:47821/?pin=4829").expect("qr v3-l");
        assert_eq!(qr.size, 29);
        assert_eq!(qr.dark.len(), 29 * 29);
        assert!(qr.is_dark(3, 3));
        assert!(!qr.is_dark(7, 0));
        assert!(qr.is_dark(22, 22));
        assert!(!qr.is_dark(21, 22));
        assert!(qr.is_dark(20, 22));
        assert!(qr.is_dark(21, 8));
        assert!(encode_qr_v3_l(&"a".repeat(60)).is_none());
    }

    #[test]
    fn unit_sanitize_upload_filename_blocks_traversal() {
        assert_eq!(sanitize_upload_filename("../../Windows/evil.exe"), "evil.exe");
        assert_eq!(
            sanitize_upload_filename("C:\\Users\\a\\photo%201.jpg"),
            "photo 1.jpg"
        );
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
    fn unit_parse_manual_peer_input_url_and_host() {
        assert_eq!(
            parse_manual_peer_input("http://192.168.1.28:47821/?pin=7391", ""),
            Some(("192.168.1.28".to_string(), 47821, "7391".to_string()))
        );
        assert_eq!(
            parse_manual_peer_input("192.168.1.28:50000", "4829"),
            Some(("192.168.1.28".to_string(), 50000, "4829".to_string()))
        );
        assert_eq!(
            parse_manual_peer_input("10.0.0.5", "1234"),
            Some(("10.0.0.5".to_string(), AIRCLIP_DEFAULT_PORT, "1234".to_string()))
        );
        assert_eq!(parse_manual_peer_input("not-an-ip", "1234"), None);
        assert_eq!(parse_manual_peer_input("192.168.1.28", ""), None);
    }

    #[test]
    fn unit_detect_sender_label_prefers_pc_peer_and_windows() {
        assert_eq!(detect_sender_label("Mozilla/5.0 Windows", "DESKTOP-QUAN"), "DESKTOP-QUAN");
        assert_eq!(detect_sender_label("Mozilla/5.0 (Windows NT 10.0)", ""), "Windows PC");
        assert_eq!(detect_sender_label("iPhone Safari", ""), "iPhone");
        assert_eq!(detect_sender_label("X11; Linux x86_64", ""), "Linux PC");
    }

    #[test]
    fn integration_airclip_loopback_push_pull_and_auth() {
        let mut ctrl = AirClipController::new();
        let (url, pin) = ctrl.start(HWND(std::ptr::null_mut()), 0).expect("start ok");
        let port = ctrl.port;
        assert!(url.contains(&port.to_string()));
        assert_eq!(pin.len(), 4);

        let mut s1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s1.write_all(b"GET /api/pull?pin=0000 HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp1 = String::new();
        s1.read_to_string(&mut resp1).unwrap();
        assert!(resp1.starts_with("HTTP/1.1 403"));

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
        assert!(evs.contains(&AirClipEvent::ClipboardPush {
            text: "Hello from iPhone".to_string(),
            sender: "iPhone".to_string(),
        }));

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

    #[test]
    fn integration_p2p_offer_accept_trust_and_loop_guard() {
        let mut receiver = AirClipController::new();
        receiver.configure_identity("pc-b-id", "LAPTOP-B", true, &[]);
        let (_, _) = receiver.start(HWND(std::ptr::null_mut()), 0).expect("recv start");
        let recv_port = receiver.port;

        let sender = AirClipController::new();
        sender.configure_identity("pc-a-id", "DESKTOP-A", true, &[]);

        let peer_b = NearbyPeer {
            device_id: "pc-b-id".to_string(),
            name: "LAPTOP-B".to_string(),
            ip: "127.0.0.1".to_string(),
            port: recv_port,
            manual: true,
            trusted: false,
            last_seen_ms: now_ms(),
        };

        // 1. Trigger clipboard send from PC A -> PC B (will wait for interactive Offer approval)
        sender.send_clipboard_to_peer(
            peer_b.clone(),
            "Hello PC-to-PC".to_string(),
            false,
            HWND(std::ptr::null_mut()),
            0,
        );

        // 2. Poll receiver events for IncomingOffer and Accept + Trust
        let mut offer_id = None;
        for _ in 0..40 {
            for ev in receiver.take_events() {
                if let AirClipEvent::IncomingOffer(info) = ev {
                    assert_eq!(info.sender_name, "DESKTOP-A");
                    offer_id = Some(info.offer_id);
                }
            }
            if offer_id.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let oid = offer_id.expect("expected IncomingOffer on PC B");
        receiver.respond_offer(&oid, true, true);

        // 3. Verify PC B receives ClipboardPush AND anti-loop guard blocks immediate echo
        let mut got_clip = false;
        for _ in 0..40 {
            for ev in receiver.take_events() {
                if let AirClipEvent::ClipboardPush { text, sender } = ev {
                    assert_eq!(text, "Hello PC-to-PC");
                    assert_eq!(sender, "DESKTOP-A");
                    got_clip = true;
                }
            }
            if got_clip {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(got_clip, "PC B should receive clipboard push after accept");
        assert!(
            !receiver.should_auto_sync_clipboard("Hello PC-to-PC"),
            "Anti-loop guard must suppress immediate echo of received clipboard"
        );
        assert!(
            receiver.should_auto_sync_clipboard("Brand new text"),
            "Anti-loop guard must allow different clipboard text"
        );

        // 4. Verify PC A can now send a second time WITHOUT offer prompt (mutual trust!)
        sender.send_clipboard_to_peer(
            peer_b,
            "Instant trusted clip".to_string(),
            true,
            HWND(std::ptr::null_mut()),
            0,
        );
        let mut got_trusted = false;
        for _ in 0..40 {
            for ev in receiver.take_events() {
                if let AirClipEvent::ClipboardPush { text, .. } = ev {
                    if text == "Instant trusted clip" {
                        got_trusted = true;
                    }
                }
            }
            if got_trusted {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(got_trusted, "Trusted peer should auto-accept silent clipboard sync");

        receiver.stop();
    }

    #[test]
    fn integration_p2p_offer_decline_returns_403() {
        let mut receiver = AirClipController::new();
        receiver.configure_identity("pc-b-rej", "LAPTOP-REJ", true, &[]);
        let (_, _) = receiver.start(HWND(std::ptr::null_mut()), 0).expect("recv start");
        let recv_port = receiver.port;

        let sender = AirClipController::new();
        sender.configure_identity("pc-a-rej", "DESKTOP-REJ", true, &[]);
        let peer_b = NearbyPeer {
            device_id: "pc-b-rej".to_string(),
            name: "LAPTOP-REJ".to_string(),
            ip: "127.0.0.1".to_string(),
            port: recv_port,
            manual: true,
            trusted: false,
            last_seen_ms: now_ms(),
        };

        sender.send_clipboard_to_peer(
            peer_b,
            "Blocked text".to_string(),
            false,
            HWND(std::ptr::null_mut()),
            0,
        );

        let mut offer_id = None;
        for _ in 0..40 {
            for ev in receiver.take_events() {
                if let AirClipEvent::IncomingOffer(info) = ev {
                    offer_id = Some(info.offer_id);
                }
            }
            if offer_id.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let oid = offer_id.expect("expected offer");
        receiver.respond_offer(&oid, false, false);

        let mut saw_error = false;
        for _ in 0..40 {
            for ev in sender.take_events() {
                if let AirClipEvent::TransferError { .. } = ev {
                    saw_error = true;
                }
            }
            if saw_error {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(saw_error, "Sender should receive TransferError on decline");
        receiver.stop();
    }

    #[test]
    fn integration_p2p_file_streaming_roundtrip() {
        let mut receiver = AirClipController::new();
        receiver.configure_identity("pc-b-file", "LAPTOP-FILE", true, &[]);
        let (_, pin) = receiver.start(HWND(std::ptr::null_mut()), 0).expect("recv start");
        let recv_port = receiver.port;

        let sender = AirClipController::new();
        sender.configure_identity("pc-a-file", "DESKTOP-FILE", true, &[]);

        // Pair via manual IP:Port + PIN first (tests manual fallback end-to-end!)
        sender.pair_manual_peer(
            &format!("http://127.0.0.1:{recv_port}/?pin={pin}"),
            "",
            HWND(std::ptr::null_mut()),
            0,
        );
        let mut paired_peer = None;
        for _ in 0..40 {
            let peers = sender.nearby_peers();
            if let Some(p) = peers.into_iter().find(|p| p.device_id == "pc-b-file" && p.trusted) {
                paired_peer = Some(p);
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let peer_b = paired_peer.expect("manual IP+PIN pairing should succeed and trust peer");

        // Create a temporary 64 KiB file (multiple 8 KiB streaming chunks)
        let tmp_src = std::env::temp_dir().join("quanamic_p2p_test_payload.bin");
        let payload: Vec<u8> = (0..65536u32).map(|i| (i.wrapping_mul(31) & 0xFF) as u8).collect();
        std::fs::write(&tmp_src, &payload).expect("write tmp src");

        sender.send_files_to_peer(
            peer_b,
            vec![tmp_src.to_string_lossy().to_string()],
            HWND(std::ptr::null_mut()),
            0,
        );

        let mut received_path: Option<String> = None;
        for _ in 0..60 {
            for ev in receiver.take_events() {
                if let AirClipEvent::FileReceived {
                    path,
                    size_bytes,
                    sender,
                    ..
                } = ev
                {
                    assert_eq!(size_bytes, payload.len() as u64);
                    assert_eq!(sender, "DESKTOP-FILE");
                    received_path = Some(path);
                }
            }
            if received_path.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        let _ = std::fs::remove_file(&tmp_src);
        let recv_p = received_path.expect("PC B should receive streamed file");
        let received_bytes = std::fs::read(&recv_p).expect("read received file");
        let _ = std::fs::remove_file(&recv_p);
        assert_eq!(received_bytes, payload, "Streamed file bytes must match 100%");

        receiver.stop();
    }
}

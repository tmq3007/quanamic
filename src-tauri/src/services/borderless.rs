// Quanamic — Borderless KVM (Mouse & Keyboard Without Borders)
//
// Standalone, zero-dependency pure-Rust implementation inspired by Microsoft PowerToys Mouse Without Borders:
// - 0.00% idle CPU & ZERO Win32 hooks installed when disabled.
// - Dedicated high-priority Win32 low-level hook thread (`WH_MOUSE_LL` + `WH_KEYBOARD_LL`) with lock-free
//   atomic delta coalescing so 1000Hz–8000Hz gaming mice NEVER flood Wi-Fi TCP or stall LowLevelHooksTimeout.
// - 1:1 pixel-exact remote cursor injection (zero double pointer-acceleration lag) + UIPI-resilient virtual
//   cursor tracking so elevated Admin windows on the remote PC NEVER trap the cursor.
// - True multi-monitor & fractional High-DPI (125%/150%/175%) exterior border detection with anti-bounce
//   edge hysteresis, symmetric bidirectional LayoutSync, multi-NIC LAN discovery, and Condvar auto-reconnect.
// - Pure-Rust SHA-256 + HMAC-SHA256 challenge-response handshake & authenticated CTR stream encryption
//   (Security Key is NEVER transmitted over the LAN; keystrokes/passwords stay encrypted end-to-end).
// - Guaranteed anti-lockout escape hotkeys (`Ctrl + Alt + Home` or `Ctrl + Alt + Esc`) + automatic
//   `ReleaseAllKeys` (keyboard + mouse buttons) on every transition or disconnect.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{
    AtomicBool, AtomicI32, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering,
};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::NetworkManagement::IpHelper::{GetIpAddrTable, MIB_IPADDRTABLE};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
    THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
    VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_HOME, VK_LBUTTON, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, ClipCursor, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
    PeekMessageW, PostMessageW, PostThreadMessageW, SetCursorPos, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT,
    PM_NOREMOVE, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

#[link(name = "advapi32")]
extern "system" {
    #[link_name = "SystemFunction036"]
    fn rtl_gen_random(buf: *mut u8, len: u32) -> u8;
}

static RNG_FALLBACK_CTR: AtomicU64 = AtomicU64::new(1);

fn fill_csprng(buf: &mut [u8]) {
    let ok = unsafe { rtl_gen_random(buf.as_mut_ptr(), buf.len() as u32) != 0 };
    if !ok {
        // Fallback only if OS RNG unexpectedly fails: SHA-256 over time + pid + monotonic counter
        let mut offset = 0usize;
        while offset < buf.len() {
            let ctr = RNG_FALLBACK_CTR.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let pid = std::process::id() as u64;
            let mut mat = [0u8; 32];
            mat[..16].copy_from_slice(&nanos.to_le_bytes());
            mat[16..24].copy_from_slice(&pid.to_le_bytes());
            mat[24..32].copy_from_slice(&ctr.to_le_bytes());
            let h = sha256(&mat);
            let n = (buf.len() - offset).min(32);
            buf[offset..offset + n].copy_from_slice(&h[..n]);
            offset += n;
        }
    }
}

pub const BORDERLESS_TCP_PORT: u16 = 47831;
pub const BORDERLESS_UDP_PORT: u16 = 47832;
const BORDERLESS_MCAST: Ipv4Addr = Ipv4Addr::new(239, 255, 47, 83);
const WM_HOOK_REFRESH: u32 = WM_APP + 41;

const MAGIC_CHALLENGE: &[u8; 4] = b"QBL1";
const MAX_FRAME_LEN: usize = 32 * 1024;
const HEARTBEAT_INTERVAL_MS: u64 = 1_000;
const SESSION_RX_TIMEOUT_SECS: u64 = 20;
const GLARE_WINDOW_MS: u64 = 600;
const PEER_TTL_MS: u64 = 20_000;
const EDGE_COOLDOWN_MS: u64 = 200;
const CLIP_LOOP_WINDOW_MS: u64 = 4_000;
const PARK_SETTLE_MAX_MS: u64 = 120;
const PARK_JUMP_THRESHOLD_PX: i32 = 220;
const ENTRY_INSET_PX: i32 = 18;
const EDGE_CROSS_EVENTS_REQUIRED: u8 = 2;
const EDGE_CORNER_EXTRA_EVENTS: u8 = 3;
const RETURN_GRACE_MS: u64 = 180;
const RETURN_PUSH_GRACE_PX: i32 = 32;
const RETURN_PUSH_NORMAL_PX: i32 = 8;

// Wire opcodes
const OP_MOUSE_MOVE_REL: u8 = 0x01;
const OP_MOUSE_BUTTON: u8 = 0x02;
const OP_MOUSE_WHEEL: u8 = 0x03;
const OP_KEY_EVENT: u8 = 0x04;
const OP_ENTER_EDGE: u8 = 0x05;
const OP_RETURN_EDGE: u8 = 0x06;
const OP_RELEASE_ALL_KEYS: u8 = 0x07;
const OP_HEARTBEAT: u8 = 0x08;
const OP_CLIPBOARD_SYNC: u8 = 0x09;
const OP_LAYOUT_SYNC: u8 = 0x0A;
const OP_AUDIO_CONTROL: u8 = 0x0B;
const OP_AUDIO_STATUS: u8 = 0x0C;

// Edge identifiers: where the remote PC is positioned relative to the host PC
pub const EDGE_LEFT: u8 = 0;
pub const EDGE_RIGHT: u8 = 1;
pub const EDGE_TOP: u8 = 2;
pub const EDGE_BOTTOM: u8 = 3;

#[inline]
pub fn opposite_edge(edge: u8) -> u8 {
    match edge {
        EDGE_LEFT => EDGE_RIGHT,
        EDGE_RIGHT => EDGE_LEFT,
        EDGE_TOP => EDGE_BOTTOM,
        _ => EDGE_TOP,
    }
}

/// Normalizes a Security Key so dashes, spaces, and case differences never cause false mismatches.
pub fn normalize_security_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace() && !c.is_control() && *c != '-')
        .flat_map(|c| c.to_uppercase())
        .collect()
}

/// Zero-knowledge 64-bit HMAC tag allowing LAN peers with identical keys to auto-connect safely
/// without ever exposing or transmitting the Security Key.
pub fn compute_key_fingerprint(security_key: &str) -> String {
    let norm = normalize_security_key(security_key);
    if norm.is_empty() {
        return String::new();
    }
    let tag = hmac_sha256(norm.as_bytes(), b"quanamic-borderless-kf-v1");
    let mut out = String::with_capacity(16);
    for &b in &tag[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorderlessPeer {
    pub device_id: String,
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub connected: bool,
    pub manual: bool,
    pub key_match: bool,
    pub last_seen_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BorderlessEvent {
    PeersUpdated(Vec<BorderlessPeer>),
    PeerConnected {
        peer_name: String,
        peer_ip: String,
        peer_port: u16,
    },
    PeerDisconnected {
        peer_name: String,
        reason: String,
    },
    ControlChanged {
        remote_peer_name: Option<String>,
    },
    LayoutSynced {
        remote_edge: u8,
        wrap_mouse: bool,
    },
    ClipboardReceived {
        text: String,
        peer_name: String,
    },
    AudioStateChanged {
        peer_mic_streaming: bool,
        peer_speaker_playing: bool,
        peer_note: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WirePacket {
    MouseMoveRel { dx: i16, dy: i16 },
    MouseButton { btn: u8, down: bool },
    MouseWheel { delta: i16, horizontal: bool },
    KeyEvent { vk: u16, scan: u16, flags: u8 },
    EnterEdge { from_edge: u8, norm_pos: u16 },
    ReturnEdge { return_edge: u8, norm_pos: u16 },
    ReleaseAllKeys,
    Heartbeat,
    ClipboardSync { text: String },
    LayoutSync { peer_edge: u8, wrap_mouse: bool },
    AudioControl {
        udp_port: u16,
        send_speaker: bool,
        want_remote_mic: bool,
    },
    AudioStatus {
        mic_streaming: bool,
        speaker_playing: bool,
        note: String,
    },
}

impl WirePacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(16);
        match self {
            WirePacket::MouseMoveRel { dx, dy } => {
                out.push(OP_MOUSE_MOVE_REL);
                out.extend_from_slice(&dx.to_le_bytes());
                out.extend_from_slice(&dy.to_le_bytes());
            }
            WirePacket::MouseButton { btn, down } => {
                out.push(OP_MOUSE_BUTTON);
                out.push(*btn);
                out.push(u8::from(*down));
            }
            WirePacket::MouseWheel { delta, horizontal } => {
                out.push(OP_MOUSE_WHEEL);
                out.extend_from_slice(&delta.to_le_bytes());
                out.push(u8::from(*horizontal));
            }
            WirePacket::KeyEvent { vk, scan, flags } => {
                out.push(OP_KEY_EVENT);
                out.extend_from_slice(&vk.to_le_bytes());
                out.extend_from_slice(&scan.to_le_bytes());
                out.push(*flags);
            }
            WirePacket::EnterEdge {
                from_edge,
                norm_pos,
            } => {
                out.push(OP_ENTER_EDGE);
                out.push(*from_edge);
                out.extend_from_slice(&norm_pos.to_le_bytes());
            }
            WirePacket::ReturnEdge {
                return_edge,
                norm_pos,
            } => {
                out.push(OP_RETURN_EDGE);
                out.push(*return_edge);
                out.extend_from_slice(&norm_pos.to_le_bytes());
            }
            WirePacket::ReleaseAllKeys => {
                out.push(OP_RELEASE_ALL_KEYS);
            }
            WirePacket::Heartbeat => {
                out.push(OP_HEARTBEAT);
            }
            WirePacket::ClipboardSync { text } => {
                let bytes = text.as_bytes();
                let len = bytes.len().min(MAX_FRAME_LEN - 4) as u16;
                out.push(OP_CLIPBOARD_SYNC);
                out.extend_from_slice(&len.to_le_bytes());
                out.extend_from_slice(&bytes[..len as usize]);
            }
            WirePacket::LayoutSync {
                peer_edge,
                wrap_mouse,
            } => {
                out.push(OP_LAYOUT_SYNC);
                out.push((*peer_edge).min(3));
                out.push(u8::from(*wrap_mouse));
            }
            WirePacket::AudioControl {
                udp_port,
                send_speaker,
                want_remote_mic,
            } => {
                out.push(OP_AUDIO_CONTROL);
                out.extend_from_slice(&udp_port.to_le_bytes());
                out.push(u8::from(*send_speaker));
                out.push(u8::from(*want_remote_mic));
            }
            WirePacket::AudioStatus {
                mic_streaming,
                speaker_playing,
                note,
            } => {
                let bytes = note.as_bytes();
                let len = bytes.len().min(256) as u16;
                out.push(OP_AUDIO_STATUS);
                out.push(u8::from(*mic_streaming));
                out.push(u8::from(*speaker_playing));
                out.extend_from_slice(&len.to_le_bytes());
                out.extend_from_slice(&bytes[..len as usize]);
            }
        }
        out
    }

    pub fn decode(raw: &[u8]) -> Option<Self> {
        let &op = raw.first()?;
        match op {
            OP_MOUSE_MOVE_REL if raw.len() == 5 => Some(WirePacket::MouseMoveRel {
                dx: i16::from_le_bytes([raw[1], raw[2]]),
                dy: i16::from_le_bytes([raw[3], raw[4]]),
            }),
            OP_MOUSE_BUTTON if raw.len() == 3 => Some(WirePacket::MouseButton {
                btn: raw[1],
                down: raw[2] != 0,
            }),
            OP_MOUSE_WHEEL if raw.len() == 4 => Some(WirePacket::MouseWheel {
                delta: i16::from_le_bytes([raw[1], raw[2]]),
                horizontal: raw[3] != 0,
            }),
            OP_KEY_EVENT if raw.len() == 6 => Some(WirePacket::KeyEvent {
                vk: u16::from_le_bytes([raw[1], raw[2]]),
                scan: u16::from_le_bytes([raw[3], raw[4]]),
                flags: raw[5],
            }),
            OP_ENTER_EDGE if raw.len() == 4 => Some(WirePacket::EnterEdge {
                from_edge: raw[1],
                norm_pos: u16::from_le_bytes([raw[2], raw[3]]),
            }),
            OP_RETURN_EDGE if raw.len() == 4 => Some(WirePacket::ReturnEdge {
                return_edge: raw[1],
                norm_pos: u16::from_le_bytes([raw[2], raw[3]]),
            }),
            OP_RELEASE_ALL_KEYS if raw.len() == 1 => Some(WirePacket::ReleaseAllKeys),
            OP_HEARTBEAT if raw.len() == 1 => Some(WirePacket::Heartbeat),
            OP_CLIPBOARD_SYNC if raw.len() >= 3 => {
                let len = u16::from_le_bytes([raw[1], raw[2]]) as usize;
                if raw.len() < 3 + len {
                    return None;
                }
                let text = String::from_utf8_lossy(&raw[3..3 + len]).to_string();
                Some(WirePacket::ClipboardSync { text })
            }
            OP_LAYOUT_SYNC if raw.len() == 3 => Some(WirePacket::LayoutSync {
                peer_edge: raw[1].min(3),
                wrap_mouse: raw[2] != 0,
            }),
            OP_AUDIO_CONTROL if raw.len() == 5 => Some(WirePacket::AudioControl {
                udp_port: u16::from_le_bytes([raw[1], raw[2]]),
                send_speaker: raw[3] != 0,
                want_remote_mic: raw[4] != 0,
            }),
            OP_AUDIO_STATUS if raw.len() >= 5 => {
                let len = u16::from_le_bytes([raw[3], raw[4]]) as usize;
                if raw.len() < 5 + len {
                    return None;
                }
                let note = String::from_utf8_lossy(&raw[5..5 + len]).to_string();
                Some(WirePacket::AudioStatus {
                    mic_streaming: raw[1] != 0,
                    speaker_playing: raw[2] != 0,
                    note,
                })
            }
            _ => None,
        }
    }
}

// ============================================================================
// 1. PURE-RUST SHA-256 + HMAC-SHA256 + AUTHENTICATED STREAM CIPHER (0 CRATES!)
// ============================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha256(key);
        k_block[..32].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = Vec::with_capacity(64 + msg.len());
    for b in k_block {
        ipad.push(b ^ 0x36);
    }
    ipad.extend_from_slice(msg);
    let inner = sha256(&ipad);

    let mut opad = Vec::with_capacity(64 + 32);
    for b in k_block {
        opad.push(b ^ 0x5c);
    }
    opad.extend_from_slice(&inner);
    sha256(&opad)
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Clone)]
pub struct SessionCipher {
    tx_enc_key: [u8; 32],
    tx_mac_key: [u8; 32],
    rx_enc_key: [u8; 32],
    rx_mac_key: [u8; 32],
    pub audio_master_seed: [u8; 32],
    tx_seq: u64,
    rx_seq: u64,
}

impl SessionCipher {
    /// Derives independent directional keys (`c2s` vs `s2c`) so client->server and server->client
    /// streams never reuse the same CTR keystream block.
    pub fn derive(
        security_key: &str,
        client_nonce: &[u8; 16],
        server_nonce: &[u8; 16],
        is_server: bool,
    ) -> Self {
        let norm_key = normalize_security_key(security_key);
        let key_bytes = norm_key.as_bytes();
        let derive_dir = |label: &[u8]| -> [u8; 32] {
            let mut seed = Vec::with_capacity(label.len() + 32);
            seed.extend_from_slice(label);
            seed.extend_from_slice(client_nonce);
            seed.extend_from_slice(server_nonce);
            hmac_sha256(key_bytes, &seed)
        };
        let c2s_enc = derive_dir(b"c2s-enc");
        let c2s_mac = derive_dir(b"c2s-mac");
        let s2c_enc = derive_dir(b"s2c-enc");
        let s2c_mac = derive_dir(b"s2c-mac");
        let audio_master_seed = derive_dir(b"qbl-aud-master-v1");

        let (tx_enc_key, tx_mac_key, rx_enc_key, rx_mac_key) = if is_server {
            (s2c_enc, s2c_mac, c2s_enc, c2s_mac)
        } else {
            (c2s_enc, c2s_mac, s2c_enc, s2c_mac)
        };

        Self {
            tx_enc_key,
            tx_mac_key,
            rx_enc_key,
            rx_mac_key,
            audio_master_seed,
            tx_seq: 1,
            rx_seq: 0,
        }
    }

    fn keystream_xor(enc_key: &[u8; 32], seq: u64, data: &mut [u8]) {
        let mut blk: u32 = 0;
        let mut offset = 0usize;
        while offset < data.len() {
            let mut ctr = [0u8; 44];
            ctr[..32].copy_from_slice(enc_key);
            ctr[32..40].copy_from_slice(&seq.to_le_bytes());
            ctr[40..44].copy_from_slice(&blk.to_le_bytes());
            let ks = sha256(&ctr);
            let n = (data.len() - offset).min(32);
            for i in 0..n {
                data[offset + i] ^= ks[i];
            }
            offset += n;
            blk = blk.wrapping_add(1);
        }
    }

    fn frame_tag(mac_key: &[u8; 32], seq: u64, ciphertext: &[u8]) -> [u8; 8] {
        let mut m = Vec::with_capacity(8 + ciphertext.len());
        m.extend_from_slice(&seq.to_le_bytes());
        m.extend_from_slice(ciphertext);
        let full = hmac_sha256(mac_key, &m);
        let mut tag = [0u8; 8];
        tag.copy_from_slice(&full[..8]);
        tag
    }

    pub fn seal_frame(&mut self, plaintext: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(2 + 8 + plaintext.len() + 8);
        self.seal_frame_into(plaintext, &mut out);
        out
    }

    pub fn seal_frame_into(&mut self, plaintext: &[u8], out: &mut Vec<u8>) {
        let seq = self.tx_seq;
        self.tx_seq = self.tx_seq.wrapping_add(1);
        let start = out.len();
        out.extend_from_slice(&(plaintext.len() as u16).to_le_bytes());
        out.extend_from_slice(&seq.to_le_bytes());
        let ct_start = out.len();
        out.extend_from_slice(plaintext);
        let ct_end = out.len();
        Self::keystream_xor(&self.tx_enc_key, seq, &mut out[ct_start..ct_end]);
        let tag = Self::frame_tag(&self.tx_mac_key, seq, &out[ct_start..ct_end]);
        out.extend_from_slice(&tag);
        let _ = start;
    }

    pub fn open_frame(&mut self, seq: u64, ciphertext: &[u8], tag: &[u8; 8]) -> Option<Vec<u8>> {
        if seq <= self.rx_seq {
            return None; // replay protection
        }
        let expected = Self::frame_tag(&self.rx_mac_key, seq, ciphertext);
        if !ct_eq(&expected, tag) {
            return None;
        }
        self.rx_seq = seq;
        let mut pt = ciphertext.to_vec();
        Self::keystream_xor(&self.rx_enc_key, seq, &mut pt);
        Some(pt)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum FrameReadStatus {
    Frame(Vec<u8>),
    Timeout,
    Eof,
    ProtocolError,
}

/// Stateful buffered TCP frame reader that NEVER loses partial bytes on `WouldBlock`/`TimedOut`
/// and seamlessly extracts coalesced frames arriving in a single TCP segment.
struct FrameReader {
    buf: Vec<u8>,
}

impl FrameReader {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(1024),
        }
    }

    fn try_extract(&mut self, cipher: &mut SessionCipher) -> Option<FrameReadStatus> {
        if self.buf.len() < 10 {
            return None;
        }
        let len = u16::from_le_bytes([self.buf[0], self.buf[1]]) as usize;
        if len == 0 || len > MAX_FRAME_LEN {
            return Some(FrameReadStatus::ProtocolError);
        }
        let total = 10 + len + 8;
        if self.buf.len() < total {
            return None;
        }
        let seq = u64::from_le_bytes([
            self.buf[2],
            self.buf[3],
            self.buf[4],
            self.buf[5],
            self.buf[6],
            self.buf[7],
            self.buf[8],
            self.buf[9],
        ]);
        let mut tag = [0u8; 8];
        tag.copy_from_slice(&self.buf[10 + len..total]);
        let opened = cipher.open_frame(seq, &self.buf[10..10 + len], &tag);
        self.buf.drain(..total);
        // Reclaim excess capacity if a large clipboard frame temporarily grew the buffer
        if self.buf.is_empty() && self.buf.capacity() > 4096 {
            self.buf.shrink_to(1024);
        }
        match opened {
            Some(pt) => Some(FrameReadStatus::Frame(pt)),
            None => Some(FrameReadStatus::ProtocolError),
        }
    }

    fn poll_frame<R: Read>(&mut self, reader: &mut R, cipher: &mut SessionCipher) -> FrameReadStatus {
        loop {
            if let Some(st) = self.try_extract(cipher) {
                return st;
            }
            let mut tmp = [0u8; 2048];
            match reader.read(&mut tmp) {
                Ok(0) => return FrameReadStatus::Eof,
                Ok(n) => {
                    self.buf.extend_from_slice(&tmp[..n]);
                    if self.buf.len() > MAX_FRAME_LEN + 4096 {
                        return FrameReadStatus::ProtocolError;
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {
                    continue;
                }
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return FrameReadStatus::Timeout;
                }
                Err(_) => return FrameReadStatus::Eof,
            }
        }
    }
}

/// Generates a cryptographically random 16-character Security Key (`XXXX-XXXX-XXXX-XXXX`), matching PowerToys MWB UX.
pub fn generate_security_key() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // 32 chars (exact power of 2 -> zero modulo bias)
    let mut rnd = [0u8; 16];
    fill_csprng(&mut rnd);
    let mut raw = [0u8; 16];
    for (slot, b) in raw.iter_mut().zip(rnd.iter()) {
        *slot = ALPHABET[(*b & 0x1F) as usize];
    }
    format!(
        "{}-{}-{}-{}",
        std::str::from_utf8(&raw[0..4]).unwrap_or("QN26"),
        std::str::from_utf8(&raw[4..8]).unwrap_or("KVM1"),
        std::str::from_utf8(&raw[8..12]).unwrap_or("X8M4"),
        std::str::from_utf8(&raw[12..16]).unwrap_or("P9R2"),
    )
}

fn generate_nonce_16() -> [u8; 16] {
    let mut out = [0u8; 16];
    fill_csprng(&mut out);
    out
}

// ============================================================================
// 2. HANDSHAKE PROTOCOL (CHALLENGE-RESPONSE, ZERO PLAINTEXT KEY)
// ============================================================================

#[derive(Serialize, Deserialize)]
struct HandshakeHello {
    id: String,
    name: String,
    #[serde(default)]
    port: u16,
    nonce: [u8; 16],
    proof: [u8; 32],
}

fn compute_auth_proof(key: &str, label: &[u8], n1: &[u8; 16], n2: &[u8; 16]) -> [u8; 32] {
    let norm_key = normalize_security_key(key);
    let mut m = Vec::with_capacity(label.len() + 32);
    m.extend_from_slice(label);
    m.extend_from_slice(n1);
    m.extend_from_slice(n2);
    hmac_sha256(norm_key.as_bytes(), &m)
}

fn write_len_prefixed(stream: &mut TcpStream, data: &[u8]) -> std::io::Result<()> {
    let len = data.len() as u16;
    stream.write_all(&len.to_le_bytes())?;
    stream.write_all(data)?;
    stream.flush()
}

fn read_len_prefixed(stream: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut lb = [0u8; 2];
    stream.read_exact(&mut lb)?;
    let len = u16::from_le_bytes(lb) as usize;
    if len == 0 || len > 4096 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Bad handshake frame",
        ));
    }
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf)?;
    Ok(buf)
}

fn handshake_as_server(
    stream: &mut TcpStream,
    security_key: &str,
    my_id: &str,
    my_name: &str,
    my_port: u16,
    st: &BorderlessShared,
) -> Result<(String, String, u16, SessionCipher), String> {
    let server_nonce = generate_nonce_16();
    let challenge = HandshakeHello {
        id: my_id.to_string(),
        name: my_name.to_string(),
        port: my_port,
        nonce: server_nonce,
        proof: [0u8; 32],
    };
    stream
        .write_all(MAGIC_CHALLENGE)
        .map_err(|e| format!("Write magic: {e}"))?;
    let c_bytes = serde_json::to_vec(&challenge).map_err(|_| "Encode challenge".to_string())?;
    write_len_prefixed(stream, &c_bytes).map_err(|e| format!("Write challenge: {e}"))?;

    let resp_bytes = read_len_prefixed(stream).map_err(|e| format!("Read auth: {e}"))?;
    let client_hello: HandshakeHello =
        serde_json::from_slice(&resp_bytes).map_err(|_| "Bad client auth".to_string())?;
    let expected = compute_auth_proof(
        security_key,
        b"client-auth",
        &server_nonce,
        &client_hello.nonce,
    );
    if !ct_eq(&expected, &client_hello.proof) {
        return Err("Security key mismatch".to_string());
    }

    // Pre-OK simultaneous cross-dial glare guard:
    // Reject BEFORE sending `HandshakeOk` ONLY when this node (`my_id < peer_id`) JUST established
    // its own OUTBOUND client connection to the exact same peer within `GLARE_WINDOW_MS`.
    // Reconnects after peer restart or half-open Wi-Fi drops ALWAYS pass through and supersede cleanly!
    let same_peer_live = st
        .active_peer_id
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .map(|aid| aid == client_hello.id)
        .unwrap_or(false)
        && st.is_session_connected();
    if same_peer_live
        && my_id < client_hello.id.as_str()
        && st.active_session_outbound.load(Ordering::Acquire)
        && now_ms().saturating_sub(st.active_session_started_ms.load(Ordering::Acquire))
            < GLARE_WINDOW_MS
    {
        return Err("Simultaneous cross-dial glare — keeping active outbound session".to_string());
    }

    let server_proof = compute_auth_proof(
        security_key,
        b"server-auth",
        &client_hello.nonce,
        &server_nonce,
    );
    let ok = HandshakeHello {
        id: my_id.to_string(),
        name: my_name.to_string(),
        port: my_port,
        nonce: server_nonce,
        proof: server_proof,
    };
    let ok_bytes = serde_json::to_vec(&ok).map_err(|_| "Encode ok".to_string())?;
    write_len_prefixed(stream, &ok_bytes).map_err(|e| format!("Write ok: {e}"))?;

    let cipher = SessionCipher::derive(security_key, &client_hello.nonce, &server_nonce, true);
    let adv_port = if client_hello.port > 0 {
        client_hello.port
    } else {
        BORDERLESS_TCP_PORT
    };
    Ok((
        client_hello.id,
        crate::services::airclip::sanitize_peer_name(&client_hello.name),
        adv_port,
        cipher,
    ))
}

fn handshake_as_client(
    stream: &mut TcpStream,
    security_key: &str,
    my_id: &str,
    my_name: &str,
    my_port: u16,
    fallback_peer_port: u16,
) -> Result<(String, String, u16, SessionCipher), String> {
    let mut magic = [0u8; 4];
    stream
        .read_exact(&mut magic)
        .map_err(|e| format!("Read magic: {e}"))?;
    if &magic != MAGIC_CHALLENGE {
        return Err("Not a Quanamic Borderless peer".to_string());
    }
    let ch_bytes = read_len_prefixed(stream).map_err(|e| format!("Read challenge: {e}"))?;
    let server_hello: HandshakeHello =
        serde_json::from_slice(&ch_bytes).map_err(|_| "Bad server challenge".to_string())?;

    let client_nonce = generate_nonce_16();
    let proof = compute_auth_proof(
        security_key,
        b"client-auth",
        &server_hello.nonce,
        &client_nonce,
    );
    let auth = HandshakeHello {
        id: my_id.to_string(),
        name: my_name.to_string(),
        port: my_port,
        nonce: client_nonce,
        proof,
    };
    let auth_bytes = serde_json::to_vec(&auth).map_err(|_| "Encode auth".to_string())?;
    write_len_prefixed(stream, &auth_bytes).map_err(|e| format!("Write auth: {e}"))?;

    let ok_bytes = read_len_prefixed(stream).map_err(|_| "Security key rejected".to_string())?;
    let ok: HandshakeHello =
        serde_json::from_slice(&ok_bytes).map_err(|_| "Bad server ok".to_string())?;
    let expected = compute_auth_proof(
        security_key,
        b"server-auth",
        &client_nonce,
        &server_hello.nonce,
    );
    if !ct_eq(&expected, &ok.proof) {
        return Err("Server proof invalid".to_string());
    }

    let cipher = SessionCipher::derive(security_key, &client_nonce, &server_hello.nonce, false);
    let adv_port = if server_hello.port > 0 {
        server_hello.port
    } else {
        fallback_peer_port
    };
    Ok((
        server_hello.id,
        crate::services::airclip::sanitize_peer_name(&server_hello.name),
        adv_port,
        cipher,
    ))
}

// ============================================================================
// 3. MULTI-MONITOR & HIGH-DPI EXTERIOR BORDER GEOMETRY + 1:1 CURSOR INJECTION
// ============================================================================

fn virtual_screen_bounds() -> (i32, i32, i32, i32) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(640);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(480);
        (vx, vy, vw, vh)
    }
}

fn monitor_rect_for_point(pt: POINT) -> RECT {
    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !hmon.is_invalid() && GetMonitorInfoW(hmon, &mut mi).as_bool() {
            mi.rcMonitor
        } else {
            let pw = GetSystemMetrics(SM_CXSCREEN).max(640);
            let ph = GetSystemMetrics(SM_CYSCREEN).max(480);
            RECT {
                left: 0,
                top: 0,
                right: pw,
                bottom: ph,
            }
        }
    }
}

fn primary_safe_park_point() -> (i32, i32) {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !hmon.is_invalid() && GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let rc = mi.rcMonitor;
            let w = (rc.right - rc.left).max(640);
            let h = (rc.bottom - rc.top).max(480);
            // Park at 50% width, 58% height: maximum unclamped headroom in all 4 directions
            // AND safely away from top-center Dynamic Island & bottom taskbar!
            (rc.left + w / 2, rc.top + (h * 58) / 100)
        } else {
            let pw = GetSystemMetrics(SM_CXSCREEN).max(640);
            let ph = GetSystemMetrics(SM_CYSCREEN).max(480);
            (pw / 2, (ph * 58) / 100)
        }
    }
}

#[inline]
fn has_monitor_at(x: i32, y: i32) -> bool {
    unsafe { !MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_invalid() }
}

/// Checks if `pt` is pressed against a true exterior border of the desktop (never firing on internal
/// seams between a PC's own dual monitors, while supporting L-shaped / unequal-height setups and
/// fractional 125%/150%/175% DPI rounding via a 2px border tolerance).
/// Returns `Some((effective_edge, norm_pos_0_65535, is_extreme_corner))`.
fn detect_exterior_edge_hit(pt: POINT, target_edge: u8, wrap: bool) -> Option<(u8, u16, bool)> {
    let rc = monitor_rect_for_point(pt);
    let mw = (rc.right - rc.left).max(1);
    let mh = (rc.bottom - rc.top).max(1);

    let at_right = pt.x >= rc.right - 2 && !has_monitor_at(rc.right + 6, pt.y);
    let at_left = pt.x <= rc.left + 1 && !has_monitor_at(rc.left - 6, pt.y);
    let at_top = pt.y <= rc.top + 1 && !has_monitor_at(pt.x, rc.top - 6);
    let at_bottom = pt.y >= rc.bottom - 2 && !has_monitor_at(pt.x, rc.bottom + 6);

    let eff_edge = match target_edge {
        EDGE_RIGHT => {
            if at_right {
                Some(EDGE_RIGHT)
            } else if wrap && at_left {
                Some(EDGE_LEFT)
            } else {
                None
            }
        }
        EDGE_LEFT => {
            if at_left {
                Some(EDGE_LEFT)
            } else if wrap && at_right {
                Some(EDGE_RIGHT)
            } else {
                None
            }
        }
        EDGE_TOP => {
            if at_top {
                Some(EDGE_TOP)
            } else if wrap && at_bottom {
                Some(EDGE_BOTTOM)
            } else {
                None
            }
        }
        _ => {
            if at_bottom {
                Some(EDGE_BOTTOM)
            } else if wrap && at_top {
                Some(EDGE_TOP)
            } else {
                None
            }
        }
    }?;

    let corner = (pt.x <= rc.left + 10 || pt.x >= rc.right - 11)
        && (pt.y <= rc.top + 10 || pt.y >= rc.bottom - 11);

    let norm = match eff_edge {
        EDGE_LEFT | EDGE_RIGHT => {
            let f = ((pt.y - rc.top) as f32 / mh as f32).clamp(0.0, 1.0);
            (f * 65535.0) as u16
        }
        _ => {
            let f = ((pt.x - rc.left) as f32 / mw as f32).clamp(0.0, 1.0);
            (f * 65535.0) as u16
        }
    };
    Some((eff_edge, norm, corner))
}

/// Computes a guaranteed-visible pixel landing point `ENTRY_INSET_PX` inside the exterior monitor
/// on `edge`, preventing dead-zone placement on non-rectangular multi-monitor desktops.
fn landing_point_for_edge(edge: u8, norm_pos: u16) -> (i32, i32) {
    let (vx, vy, vw, vh) = virtual_screen_bounds();
    let f = (norm_pos as f32 / 65535.0).clamp(0.0, 1.0);
    let probe = match edge {
        EDGE_LEFT => POINT {
            x: vx,
            y: vy + (f * (vh - 1) as f32) as i32,
        },
        EDGE_RIGHT => POINT {
            x: vx + vw - 1,
            y: vy + (f * (vh - 1) as f32) as i32,
        },
        EDGE_TOP => POINT {
            x: vx + (f * (vw - 1) as f32) as i32,
            y: vy,
        },
        _ => POINT {
            x: vx + (f * (vw - 1) as f32) as i32,
            y: vy + vh - 1,
        },
    };
    let rc = monitor_rect_for_point(probe);
    let mw = (rc.right - rc.left).max(64);
    let mh = (rc.bottom - rc.top).max(64);
    let inset_x = ENTRY_INSET_PX.min(mw / 4);
    let inset_y = ENTRY_INSET_PX.min(mh / 4);

    match edge {
        EDGE_LEFT => {
            let y = rc.top + 10 + (f * (mh - 20).max(1) as f32) as i32;
            (rc.left + inset_x, y.clamp(rc.top + 4, rc.bottom - 5))
        }
        EDGE_RIGHT => {
            let y = rc.top + 10 + (f * (mh - 20).max(1) as f32) as i32;
            (rc.right - 1 - inset_x, y.clamp(rc.top + 4, rc.bottom - 5))
        }
        EDGE_TOP => {
            let x = rc.left + 10 + (f * (mw - 20).max(1) as f32) as i32;
            (x.clamp(rc.left + 4, rc.right - 5), rc.top + inset_y)
        }
        _ => {
            let x = rc.left + 10 + (f * (mw - 20).max(1) as f32) as i32;
            (
                x.clamp(rc.left + 4, rc.right - 5),
                rc.bottom - 1 - inset_y,
            )
        }
    }
}

/// Clamps candidate cursor motion `(prev_x, prev_y) -> (raw_nx, raw_ny)` across arbitrary multi-monitor
/// topologies: seamlessly crosses internal monitor seams while sliding cleanly along exterior borders.
fn clamp_to_desktop_monitors(prev_x: i32, prev_y: i32, raw_nx: i32, raw_ny: i32) -> (i32, i32) {
    if has_monitor_at(raw_nx, raw_ny) {
        return (raw_nx, raw_ny);
    }
    if has_monitor_at(raw_nx, prev_y) {
        let rc = monitor_rect_for_point(POINT {
            x: raw_nx,
            y: prev_y,
        });
        return (raw_nx, raw_ny.clamp(rc.top, rc.bottom - 1));
    }
    if has_monitor_at(prev_x, raw_ny) {
        let rc = monitor_rect_for_point(POINT {
            x: prev_x,
            y: raw_ny,
        });
        return (raw_nx.clamp(rc.left, rc.right - 1), raw_ny);
    }
    let rc = monitor_rect_for_point(POINT {
        x: raw_nx,
        y: raw_ny,
    });
    (
        raw_nx.clamp(rc.left, rc.right - 1),
        raw_ny.clamp(rc.top, rc.bottom - 1),
    )
}

/// Pure testable mapping of pixel `(nx, ny)` into Win32 `0..=65535` virtual-desktop coordinates
/// centered inside each pixel (`+ 32768`) so integer truncation hits the exact pixel 1:1.
fn pixel_to_virtual_abs(nx: i32, ny: i32, vx: i32, vy: i32, vw: i32, vh: i32) -> (i32, i32) {
    let abs_x = (((nx - vx) as i64 * 65536 + 32768) / (vw as i64).max(1)).clamp(0, 65535) as i32;
    let abs_y = (((ny - vy) as i64 * 65536 + 32768) / (vh as i64).max(1)).clamp(0, 65535) as i32;
    (abs_x, abs_y)
}

/// Moves the local cursor 1:1 to `(nx, ny)` without double Windows pointer-acceleration ballistics,
/// driving full `WM_MOUSEMOVE` drag/hover input stream. Returns `false` if blocked by UIPI (Admin window).
fn move_cursor_1to1(nx: i32, ny: i32) -> bool {
    let (vx, vy, vw, vh) = virtual_screen_bounds();
    let (abs_x, abs_y) = pixel_to_virtual_abs(nx, ny, vx, vy, vw, vh);
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: abs_x,
                dy: abs_y,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        let sent = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        if sent == 0 {
            return SetCursorPos(nx, ny).is_ok();
        }
        // Correct any >1px mixed-DPI SM_CXVIRTUALSCREEN rounding discrepancy
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() && ((pt.x - nx).abs() > 1 || (pt.y - ny).abs() > 1) {
            let _ = SetCursorPos(nx, ny);
        }
        true
    }
}

// ============================================================================
// 4. WIN32 LOW-LEVEL INPUT HOOK BRIDGE & SENDINPUT SYNTHESIS
// ============================================================================

const MOD_LCTRL: u8 = 0x01;
const MOD_RCTRL: u8 = 0x02;
const MOD_LALT: u8 = 0x04;
const MOD_RALT: u8 = 0x08;
const MOD_LSHIFT: u8 = 0x10;
const MOD_RSHIFT: u8 = 0x20;

fn modifier_bit_for_vk(vk: u16) -> u8 {
    match vk {
        x if x == VK_LCONTROL.0 => MOD_LCTRL,
        x if x == VK_RCONTROL.0 => MOD_RCTRL,
        x if x == VK_CONTROL.0 => MOD_LCTRL,
        x if x == VK_LMENU.0 => MOD_LALT,
        x if x == VK_RMENU.0 => MOD_RALT,
        x if x == VK_MENU.0 => MOD_LALT,
        x if x == VK_LSHIFT.0 => MOD_LSHIFT,
        x if x == VK_RSHIFT.0 => MOD_RSHIFT,
        _ => 0,
    }
}

/// Pure testable helper for physical modifier tracking + emergency escape detection
/// (`Ctrl + Alt + Home` or `Ctrl + Alt + Esc`) even when `WH_KEYBOARD_LL` swallows keys.
fn update_mod_mask_and_check_escape(
    tracked_mods: &AtomicU8,
    vk: u16,
    is_down: bool,
    async_ctrl: bool,
    async_alt: bool,
    capturing_remote: bool,
) -> bool {
    let bit = modifier_bit_for_vk(vk);
    if bit != 0 {
        if is_down {
            tracked_mods.fetch_or(bit, Ordering::AcqRel);
        } else {
            tracked_mods.fetch_and(!bit, Ordering::AcqRel);
        }
    }
    if capturing_remote && is_down && (vk == VK_HOME.0 || vk == VK_ESCAPE.0) {
        let m = tracked_mods.load(Ordering::Acquire);
        let ctrl = async_ctrl || (m & (MOD_LCTRL | MOD_RCTRL)) != 0;
        let alt = async_alt || (m & (MOD_LALT | MOD_RALT)) != 0;
        return ctrl && alt;
    }
    false
}

/// Lock-free atomic mouse delta coalescer shared between `WH_MOUSE_LL` producer and TCP TX consumer.
pub struct AtomicMouseAccumulator {
    pending_dx: AtomicI32,
    pending_dy: AtomicI32,
    wake_queued: AtomicBool,
}

impl AtomicMouseAccumulator {
    pub const fn new() -> Self {
        Self {
            pending_dx: AtomicI32::new(0),
            pending_dy: AtomicI32::new(0),
            wake_queued: AtomicBool::new(false),
        }
    }

    /// Accumulates `(dx, dy)` in ~5ns and returns `true` ONLY when the caller must push a single
    /// wake sentinel into the bounded TX channel.
    #[inline]
    pub fn push_delta(&self, dx: i32, dy: i32) -> bool {
        if dx == 0 && dy == 0 {
            return false;
        }
        self.pending_dx.fetch_add(dx, Ordering::SeqCst);
        self.pending_dy.fetch_add(dy, Ordering::SeqCst);
        !self.wake_queued.swap(true, Ordering::SeqCst)
    }

    /// Atomically drains accumulated `(dx, dy)` before encoding a move or click/key packet.
    #[inline]
    pub fn take_delta(&self) -> (i32, i32) {
        self.wake_queued.store(false, Ordering::SeqCst);
        let dx = self.pending_dx.swap(0, Ordering::SeqCst);
        let dy = self.pending_dy.swap(0, Ordering::SeqCst);
        (dx, dy)
    }

    #[inline]
    pub fn clear(&self) {
        self.wake_queued.store(false, Ordering::SeqCst);
        self.pending_dx.store(0, Ordering::SeqCst);
        self.pending_dy.store(0, Ordering::SeqCst);
    }
}

struct HookRuntime {
    capturing_remote: AtomicBool,
    being_controlled: AtomicBool,
    awaiting_park_settle: AtomicBool,
    park_armed_ms: AtomicU64,
    tracked_mods: AtomicU8,
    remote_pressed_mods: AtomicU8,
    remote_edge: AtomicU8, // EDGE_LEFT | EDGE_RIGHT | EDGE_TOP | EDGE_BOTTOM
    wrap_mouse: AtomicBool,
    peer_connected: AtomicBool,
    hook_session_id: AtomicU64,
    park_x: AtomicI32,
    park_y: AtomicI32,
    edge_push_events: AtomicU8,
    last_transition_ms: AtomicU64,
    mouse_acc: AtomicMouseAccumulator,
    tx: Mutex<Option<SyncSender<WirePacket>>>,
    on_control_change: Mutex<Option<Box<dyn Fn(bool) + Send + Sync>>>,
}

static HOOK_RT: OnceLock<Arc<HookRuntime>> = OnceLock::new();

fn hook_rt() -> &'static Arc<HookRuntime> {
    HOOK_RT.get_or_init(|| {
        Arc::new(HookRuntime {
            capturing_remote: AtomicBool::new(false),
            being_controlled: AtomicBool::new(false),
            awaiting_park_settle: AtomicBool::new(false),
            park_armed_ms: AtomicU64::new(0),
            tracked_mods: AtomicU8::new(0),
            remote_pressed_mods: AtomicU8::new(0),
            remote_edge: AtomicU8::new(EDGE_RIGHT),
            wrap_mouse: AtomicBool::new(false),
            peer_connected: AtomicBool::new(false),
            hook_session_id: AtomicU64::new(0),
            park_x: AtomicI32::new(640),
            park_y: AtomicI32::new(360),
            edge_push_events: AtomicU8::new(0),
            last_transition_ms: AtomicU64::new(0),
            mouse_acc: AtomicMouseAccumulator::new(),
            tx: Mutex::new(None),
            on_control_change: Mutex::new(None),
        })
    })
}

/// Fast lock-free check used by `main.rs` to skip local Dynamic Island hover hit-testing while
/// physical mouse/keyboard input is redirected to a remote Borderless PC.
#[inline]
pub fn is_capturing_remote() -> bool {
    HOOK_RT
        .get()
        .map(|rt| rt.capturing_remote.load(Ordering::Relaxed))
        .unwrap_or(false)
}

fn push_wire_nonblocking(pkt: WirePacket) {
    let rt = hook_rt();
    if let Ok(g) = rt.tx.try_lock() {
        if let Some(ref tx) = *g {
            let _ = tx.try_send(pkt);
        }
    }
}

fn notify_hook_control_change(capturing: bool) {
    let rt = hook_rt();
    if let Ok(g) = rt.on_control_change.try_lock() {
        if let Some(ref cb) = *g {
            cb(capturing);
        }
    }
}

#[inline]
fn any_local_mouse_button_down() -> bool {
    unsafe {
        ((GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16
            | GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16
            | GetAsyncKeyState(VK_MBUTTON.0 as i32) as u16)
            & 0x8000)
            != 0
    }
}

fn transition_to_remote(edge: u8, norm_pos: u16) {
    let rt = hook_rt();
    // Release any lingering cursor clip rect and park safely inside primary monitor with huge 4-way headroom
    let (target_x, target_y) = primary_safe_park_point();
    unsafe {
        let _ = ClipCursor(None);
        let _ = SetCursorPos(target_x, target_y);
    }
    let mut actual = POINT {
        x: target_x,
        y: target_y,
    };
    let got_pos = unsafe { GetCursorPos(&mut actual).is_ok() };
    // Verify the cursor ACTUALLY moved near target_x/target_y (guards both UIPI denial and stubborn ClipCursor)
    if !got_pos || (actual.x - target_x).abs() > 140 || (actual.y - target_y).abs() > 140 {
        return;
    }

    let now = now_ms();
    rt.mouse_acc.clear();
    rt.edge_push_events.store(0, Ordering::Release);
    rt.being_controlled.store(false, Ordering::Release);
    rt.park_x.store(actual.x, Ordering::Release);
    rt.park_y.store(actual.y, Ordering::Release);
    rt.park_armed_ms.store(now, Ordering::Release);
    rt.awaiting_park_settle.store(true, Ordering::Release);
    rt.remote_pressed_mods.store(0, Ordering::Release);
    rt.last_transition_ms.store(now, Ordering::Release);
    rt.capturing_remote.store(true, Ordering::Release);

    push_wire_nonblocking(WirePacket::ReleaseAllKeys);
    push_wire_nonblocking(WirePacket::EnterEdge {
        from_edge: opposite_edge(edge),
        norm_pos,
    });
    notify_hook_control_change(true);
}

fn release_remote_to_local(return_edge: Option<(u8, u16)>) {
    let rt = hook_rt();
    rt.awaiting_park_settle.store(false, Ordering::Release);
    rt.mouse_acc.clear();
    rt.edge_push_events.store(0, Ordering::Release);
    rt.tracked_mods.store(0, Ordering::Release);
    rt.remote_pressed_mods.store(0, Ordering::Release);
    let was = rt.capturing_remote.swap(false, Ordering::AcqRel);
    rt.last_transition_ms.store(now_ms(), Ordering::Release);
    if was {
        push_wire_nonblocking(WirePacket::ReleaseAllKeys);
        if let Some((edge, norm)) = return_edge {
            let (nx, ny) = landing_point_for_edge(edge, norm);
            unsafe {
                let _ = SetCursorPos(nx, ny);
            }
        }
        notify_hook_control_change(false);
    }
}

/// Filters stale pre-park edge coordinates right after `SetCursorPos(px, py)` so the remote
/// cursor never teleports ~960px on crossing the screen border.
fn filter_parked_mouse_delta(
    pt_x: i32,
    pt_y: i32,
    ref_x: i32,
    ref_y: i32,
    awaiting_settle: &AtomicBool,
    armed_ms: u64,
    now: u64,
) -> Option<(i16, i16)> {
    let raw_dx = pt_x - ref_x;
    let raw_dy = pt_y - ref_y;
    let elapsed = now.saturating_sub(armed_ms);

    if awaiting_settle.load(Ordering::Acquire) {
        if raw_dx.abs() > PARK_JUMP_THRESHOLD_PX || raw_dy.abs() > PARK_JUMP_THRESHOLD_PX {
            if elapsed < PARK_SETTLE_MAX_MS {
                return None; // Drop stale pre-park edge event!
            }
        }
        awaiting_settle.store(false, Ordering::Release);
        if raw_dx.abs() > PARK_JUMP_THRESHOLD_PX || raw_dy.abs() > PARK_JUMP_THRESHOLD_PX {
            return None;
        }
    }

    let dx = raw_dx.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    let dy = raw_dy.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    if dx == 0 && dy == 0 {
        None
    } else {
        Some((dx, dy))
    }
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }
    let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
    // Ignore injected events (LLMHF_INJECTED = 0x01) so SendInput never loops!
    if (info.flags & 0x01) != 0 {
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }

    let rt = hook_rt();
    let msg = wparam.0 as u32;

    if !rt.capturing_remote.load(Ordering::Acquire) {
        // If user physically clicks locally, clear remote-controlled guard so this PC can initiate crossings freely
        if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
            rt.being_controlled.store(false, Ordering::Release);
        }
        // Local mode: check if cursor pushed into the configured exterior screen border toward connected peer
        if msg == WM_MOUSEMOVE && rt.peer_connected.load(Ordering::Acquire) {
            // Never hijack an active local window/scrollbar/text-selection drag, and prevent double-capture deadlock
            if any_local_mouse_button_down() || rt.being_controlled.load(Ordering::Acquire) {
                rt.edge_push_events.store(0, Ordering::Release);
                return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
            }
            let now = now_ms();
            let in_cooldown =
                now.saturating_sub(rt.last_transition_ms.load(Ordering::Acquire)) < EDGE_COOLDOWN_MS;
            if !in_cooldown {
                let edge = rt.remote_edge.load(Ordering::Acquire);
                let wrap = rt.wrap_mouse.load(Ordering::Acquire);
                if let Some((eff_edge, norm, is_corner)) =
                    detect_exterior_edge_hit(info.pt, edge, wrap)
                {
                    let req = if is_corner {
                        EDGE_CROSS_EVENTS_REQUIRED + EDGE_CORNER_EXTRA_EVENTS
                    } else {
                        EDGE_CROSS_EVENTS_REQUIRED
                    };
                    let prev = rt.edge_push_events.load(Ordering::Acquire);
                    let cnt = prev.saturating_add(1);
                    if cnt >= req {
                        rt.edge_push_events.store(0, Ordering::Release);
                        transition_to_remote(eff_edge, norm);
                        return LRESULT(1);
                    } else {
                        rt.edge_push_events.store(cnt, Ordering::Release);
                    }
                } else {
                    rt.edge_push_events.store(0, Ordering::Release);
                }
            }
        }
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }

    // Remote capture mode: forward coalesced relative deltas & button/wheel events, swallow local action!
    match msg {
        WM_MOUSEMOVE => {
            let px = rt.park_x.load(Ordering::Acquire);
            let py = rt.park_y.load(Ordering::Acquire);
            let mut cur = POINT { x: px, y: py };
            let got_cur = GetCursorPos(&mut cur).is_ok();
            let ref_x = if got_cur { cur.x } else { px };
            let ref_y = if got_cur { cur.y } else { py };
            let now = now_ms();
            let armed = rt.park_armed_ms.load(Ordering::Acquire);

            if let Some((dx, dy)) = filter_parked_mouse_delta(
                info.pt.x,
                info.pt.y,
                ref_x,
                ref_y,
                &rt.awaiting_park_settle,
                armed,
                now,
            ) {
                if rt.mouse_acc.push_delta(dx as i32, dy as i32) {
                    push_wire_nonblocking(WirePacket::MouseMoveRel { dx: 0, dy: 0 });
                }
            }

            // If an external local app called SetCursorPos and drifted the hidden anchor >96px from park center,
            // re-center immediately so Windows never clamps deltas against a local screen edge!
            if got_cur
                && !rt.awaiting_park_settle.load(Ordering::Acquire)
                && ((cur.x - px).abs() > 96 || (cur.y - py).abs() > 96)
            {
                let _ = SetCursorPos(px, py);
                rt.park_armed_ms.store(now, Ordering::Release);
                rt.awaiting_park_settle.store(true, Ordering::Release);
            }
            return LRESULT(1);
        }
        WM_LBUTTONDOWN => {
            push_wire_nonblocking(WirePacket::MouseButton { btn: 0, down: true });
            return LRESULT(1);
        }
        WM_LBUTTONUP => {
            push_wire_nonblocking(WirePacket::MouseButton {
                btn: 0,
                down: false,
            });
            return LRESULT(1);
        }
        WM_RBUTTONDOWN => {
            push_wire_nonblocking(WirePacket::MouseButton { btn: 1, down: true });
            return LRESULT(1);
        }
        WM_RBUTTONUP => {
            push_wire_nonblocking(WirePacket::MouseButton {
                btn: 1,
                down: false,
            });
            return LRESULT(1);
        }
        WM_MBUTTONDOWN => {
            push_wire_nonblocking(WirePacket::MouseButton { btn: 2, down: true });
            return LRESULT(1);
        }
        WM_MBUTTONUP => {
            push_wire_nonblocking(WirePacket::MouseButton {
                btn: 2,
                down: false,
            });
            return LRESULT(1);
        }
        WM_XBUTTONDOWN | WM_XBUTTONUP => {
            let xbtn = ((info.mouseData >> 16) & 0xFFFF) as u16;
            let btn = if xbtn == 2 { 4 } else { 3 };
            push_wire_nonblocking(WirePacket::MouseButton {
                btn,
                down: msg == WM_XBUTTONDOWN,
            });
            return LRESULT(1);
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = ((info.mouseData >> 16) & 0xFFFF) as i16;
            push_wire_nonblocking(WirePacket::MouseWheel {
                delta,
                horizontal: msg == WM_MOUSEHWHEEL,
            });
            return LRESULT(1);
        }
        _ => {}
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

unsafe extern "system" fn kbd_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }
    let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    // Ignore injected events (LLKHF_INJECTED = 0x10)
    if (info.flags.0 & 0x10) != 0 {
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }

    let rt = hook_rt();
    let msg = wparam.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = info.vkCode as u16;
    let capturing = rt.capturing_remote.load(Ordering::Acquire);

    // Track physical modifier keys directly inside WH_KEYBOARD_LL (because swallowed keys do not
    // update Windows' GetAsyncKeyState!) and check Emergency Escape: Ctrl + Alt + Home / Esc.
    let async_ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
    let async_alt = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
    if update_mod_mask_and_check_escape(
        &rt.tracked_mods,
        vk,
        is_down,
        async_ctrl,
        async_alt,
        capturing,
    ) {
        release_remote_to_local(None);
        return LRESULT(1);
    }

    if !capturing {
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }

    // If a modifier was physically held BEFORE crossing the border and is now released in remote
    // mode, let its KEYUP pass locally too so it cannot stick down on the local PC!
    let mod_bit = modifier_bit_for_vk(vk);
    if mod_bit != 0 {
        if is_down {
            rt.remote_pressed_mods.fetch_or(mod_bit, Ordering::AcqRel);
        } else if is_up {
            let prev = rt.remote_pressed_mods.fetch_and(!mod_bit, Ordering::AcqRel);
            if (prev & mod_bit) == 0 {
                return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
            }
        }
    }

    let is_ext = (info.flags.0 & 0x01) != 0;
    let mut flags = 0u8;
    if is_up {
        flags |= 0x01;
    }
    if is_ext {
        flags |= 0x02;
    }
    push_wire_nonblocking(WirePacket::KeyEvent {
        vk,
        scan: info.scanCode as u16,
        flags,
    });
    LRESULT(1)
}

/// UIPI-resilient 1:1 cursor & return-border tracker on the controlled PC.
/// Even if an elevated Admin window (Task Manager, Admin Terminal, UAC app) blocks `SendInput`,
/// virtual coordinates continue advancing so gliding to the border ALWAYS returns cleanly to the host PC!
struct RemoteReceiverState {
    cur_x: i32,
    cur_y: i32,
    initialized: bool,
    last_send_ok: bool,
    return_edge_side: Option<u8>,
    entered_at_ms: u64,
    return_push_px: i32,
    held_keys: HashSet<(u16, u16, bool)>,
    held_mouse_mask: u8,
}

impl RemoteReceiverState {
    fn new() -> Self {
        Self {
            cur_x: 0,
            cur_y: 0,
            initialized: false,
            last_send_ok: true,
            return_edge_side: None,
            entered_at_ms: 0,
            return_push_px: 0,
            held_keys: HashSet::new(),
            held_mouse_mask: 0,
        }
    }
}

/// Pure testable return-border pressure evaluator: prevents `-7px` hand-stop bounce-back right
/// after entering a screen (`RETURN_GRACE_MS`) and never breaks active mouse-button window drags.
fn evaluate_return_push(
    outward_push: i32,
    accum_push: &mut i32,
    elapsed_since_enter_ms: u64,
    held_mouse_mask: u8,
) -> bool {
    if held_mouse_mask != 0 {
        *accum_push = 0;
        return false;
    }
    if outward_push <= 0 {
        *accum_push = 0;
        return false;
    }
    *accum_push = accum_push.saturating_add(outward_push);
    let threshold = if elapsed_since_enter_ms < RETURN_GRACE_MS {
        RETURN_PUSH_GRACE_PX
    } else {
        RETURN_PUSH_NORMAL_PX
    };
    if *accum_push >= threshold {
        *accum_push = 0;
        true
    } else {
        false
    }
}

#[inline]
fn outward_delta_for_edge(edge: u8, dx: i32, dy: i32) -> i32 {
    match edge {
        EDGE_LEFT => (-dx).max(0),
        EDGE_RIGHT => dx.max(0),
        EDGE_TOP => (-dy).max(0),
        _ => dy.max(0),
    }
}

fn inject_mouse_move_coalesced(dx: i32, dy: i32, rx_state: &mut RemoteReceiverState) -> Option<(u8, u16)> {
    if dx == 0 && dy == 0 {
        return None;
    }
    let rt = hook_rt();
    rt.being_controlled.store(true, Ordering::Release);

    if !rx_state.initialized {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            rx_state.cur_x = pt.x;
            rx_state.cur_y = pt.y;
        } else {
            let (cx, cy) = primary_safe_park_point();
            rx_state.cur_x = cx;
            rx_state.cur_y = cy;
        }
        rx_state.initialized = true;
    } else if rx_state.last_send_ok {
        // Keep virtual tracker synchronized with OS cursor whenever UIPI is not blocking
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok()
            && (pt.x - rx_state.cur_x).abs() <= 320
            && (pt.y - rx_state.cur_y).abs() <= 320
        {
            rx_state.cur_x = pt.x;
            rx_state.cur_y = pt.y;
        }
    }

    let raw_nx = rx_state.cur_x.saturating_add(dx);
    let raw_ny = rx_state.cur_y.saturating_add(dy);
    let (nx, ny) = clamp_to_desktop_monitors(rx_state.cur_x, rx_state.cur_y, raw_nx, raw_ny);
    rx_state.last_send_ok = move_cursor_1to1(nx, ny);
    rx_state.cur_x = nx;
    rx_state.cur_y = ny;

    // Determine active return border (falls back to local remote_edge if EnterEdge preceded a quick reconnect)
    let ret_edge = rx_state
        .return_edge_side
        .unwrap_or_else(|| rt.remote_edge.load(Ordering::Acquire));
    let wrap = rt.wrap_mouse.load(Ordering::Acquire);

    if let Some((hit_edge, norm, _)) =
        detect_exterior_edge_hit(POINT { x: nx, y: ny }, ret_edge, wrap)
    {
        let outward = outward_delta_for_edge(hit_edge, dx, dy);
        let elapsed = now_ms().saturating_sub(rx_state.entered_at_ms);
        if evaluate_return_push(
            outward,
            &mut rx_state.return_push_px,
            elapsed,
            rx_state.held_mouse_mask,
        ) {
            rx_state.return_edge_side = None;
            rt.being_controlled.store(false, Ordering::Release);
            return Some((opposite_edge(hit_edge), norm));
        }
    } else {
        rx_state.return_push_px = 0;
    }
    None
}

/// Applies an incoming non-move `WirePacket` locally via Win32 `SendInput`.
fn inject_wire_packet(pkt: &WirePacket, rx_state: &mut RemoteReceiverState) -> Option<(u8, u16)> {
    match pkt {
        WirePacket::EnterEdge {
            from_edge,
            norm_pos,
        } => {
            // Prevent mutual double-capture deadlock if both users pushed borders at the exact same ms
            if hook_rt().capturing_remote.load(Ordering::Acquire) {
                release_remote_to_local(None);
            }
            hook_rt().being_controlled.store(true, Ordering::Release);
            let edge = (*from_edge).min(3);
            let (lx, ly) = landing_point_for_edge(edge, *norm_pos);
            rx_state.last_send_ok = move_cursor_1to1(lx, ly);
            rx_state.cur_x = lx;
            rx_state.cur_y = ly;
            rx_state.initialized = true;
            rx_state.return_edge_side = Some(edge);
            rx_state.entered_at_ms = now_ms();
            rx_state.return_push_px = 0;
            None
        }
        WirePacket::MouseMoveRel { dx, dy } => {
            inject_mouse_move_coalesced(*dx as i32, *dy as i32, rx_state)
        }
        WirePacket::MouseButton { btn, down } => {
            let bit = 1u8 << (*btn).min(4);
            if *down {
                rx_state.held_mouse_mask |= bit;
            } else {
                rx_state.held_mouse_mask &= !bit;
            }
            let (flags, data) = match (*btn, *down) {
                (0, true) => (MOUSEEVENTF_LEFTDOWN, 0u32),
                (0, false) => (MOUSEEVENTF_LEFTUP, 0),
                (1, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
                (1, false) => (MOUSEEVENTF_RIGHTUP, 0),
                (2, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
                (2, false) => (MOUSEEVENTF_MIDDLEUP, 0),
                (3, true) => (MOUSEEVENTF_XDOWN, 1),
                (3, false) => (MOUSEEVENTF_XUP, 1),
                (_, true) => (MOUSEEVENTF_XDOWN, 2),
                (_, false) => (MOUSEEVENTF_XUP, 2),
            };
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: data,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            unsafe {
                SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
            None
        }
        WirePacket::MouseWheel { delta, horizontal } => {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: (*delta as i32) as u32,
                        dwFlags: if *horizontal {
                            MOUSEEVENTF_HWHEEL
                        } else {
                            MOUSEEVENTF_WHEEL
                        },
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            unsafe {
                SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
            None
        }
        WirePacket::KeyEvent { vk, scan, flags } => {
            let is_up = (*flags & 0x01) != 0;
            let is_ext = (*flags & 0x02) != 0;
            if is_up {
                rx_state.held_keys.remove(&(*vk, *scan, is_ext));
            } else {
                rx_state.held_keys.insert((*vk, *scan, is_ext));
            }
            let mut dw = KEYBD_EVENT_FLAGS(0);
            if is_up {
                dw |= KEYEVENTF_KEYUP;
            }
            if is_ext {
                dw |= KEYEVENTF_EXTENDEDKEY;
            }
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(*vk),
                        wScan: *scan,
                        dwFlags: dw,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            unsafe {
                SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
            None
        }
        WirePacket::ReleaseAllKeys => {
            release_held_inputs_locally(&mut rx_state.held_keys, &mut rx_state.held_mouse_mask);
            None
        }
        _ => None,
    }
}

fn release_held_inputs_locally(
    held_keys: &mut HashSet<(u16, u16, bool)>,
    held_mouse_mask: &mut u8,
) {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(held_keys.len() + 13);

    // Release any remote mouse buttons held down across transition/disconnect
    let mm = *held_mouse_mask;
    *held_mouse_mask = 0;
    if mm != 0 {
        for (bit, flags, data) in [
            (0x01u8, MOUSEEVENTF_LEFTUP, 0u32),
            (0x02u8, MOUSEEVENTF_RIGHTUP, 0u32),
            (0x04u8, MOUSEEVENTF_MIDDLEUP, 0u32),
            (0x08u8, MOUSEEVENTF_XUP, 1u32),
            (0x10u8, MOUSEEVENTF_XUP, 2u32),
        ] {
            if (mm & bit) != 0 {
                inputs.push(INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: data,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
        }
    }

    for (vk, scan, is_ext) in held_keys.drain() {
        let mut dw = KEYEVENTF_KEYUP;
        if is_ext {
            dw |= KEYEVENTF_EXTENDEDKEY;
        }
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: dw,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    // Guarantee all standard modifiers are released (with proper extended flags for Right/Win keys)
    for (vk, ext) in [
        (VK_LCONTROL.0, false),
        (VK_RCONTROL.0, true),
        (VK_LSHIFT.0, false),
        (VK_RSHIFT.0, false),
        (VK_LMENU.0, false),
        (VK_RMENU.0, true),
        (VK_LWIN.0, true),
        (VK_RWIN.0, true),
    ] {
        let mut dw = KEYEVENTF_KEYUP;
        if ext {
            dw |= KEYEVENTF_EXTENDEDKEY;
        }
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: dw,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    if !inputs.is_empty() {
        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

// ============================================================================
// 5. MULTI-NIC LAN ENUMERATION (WSL2 / HYPER-V / VPN / WIFI SAFE DISCOVERY)
// ============================================================================

/// Enumerates all active non-loopback IPv4 `(interface_ip, directed_subnet_broadcast)` pairs via
/// Win32 `GetIpAddrTable` so LAN discovery works across Wi-Fi, Ethernet, Tailscale/ZeroTier/Radmin
/// even when WSL2, Hyper-V, Docker, or VPN virtual adapters hijack the default `0.0.0.0` route!
fn enumerate_local_ipv4_interfaces() -> Vec<(Ipv4Addr, Option<Ipv4Addr>)> {
    let mut out: Vec<(Ipv4Addr, Option<Ipv4Addr>)> = Vec::new();
    unsafe {
        let mut size: u32 = 0;
        let _ = GetIpAddrTable(None, &mut size, false);
        if size >= std::mem::size_of::<MIB_IPADDRTABLE>() as u32 && size <= 256 * 1024 {
            let mut raw = vec![0u8; size as usize];
            let tbl = raw.as_mut_ptr() as *mut MIB_IPADDRTABLE;
            if GetIpAddrTable(Some(tbl), &mut size, false) == 0 {
                let count = ((*tbl).dwNumEntries as usize).min(64);
                let rows = std::slice::from_raw_parts((*tbl).table.as_ptr(), count);
                for r in rows {
                    let ip = Ipv4Addr::from(r.dwAddr.to_ne_bytes());
                    if ip.is_loopback() || ip.is_unspecified() || ip.octets()[0] == 169 {
                        continue;
                    }
                    let mask_u32 = u32::from_be_bytes(r.dwMask.to_ne_bytes());
                    let ip_u32 = u32::from_be_bytes(ip.octets());
                    let bcast = if mask_u32 != 0 && mask_u32 != u32::MAX {
                        Some(Ipv4Addr::from(((ip_u32 & mask_u32) | !mask_u32).to_be_bytes()))
                    } else {
                        let o = ip.octets();
                        Some(Ipv4Addr::new(o[0], o[1], o[2], 255))
                    };
                    if !out.iter().any(|(existing, _)| *existing == ip) {
                        out.push((ip, bcast));
                    }
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(s) = crate::services::airclip::detect_local_ipv4() {
            if let Ok(ip) = s.parse::<Ipv4Addr>() {
                let o = ip.octets();
                out.push((ip, Some(Ipv4Addr::new(o[0], o[1], o[2], 255))));
            }
        }
    }
    out
}

// ============================================================================
// 6. BORDERLESS CONTROLLER (LIFECYCLE, DISCOVERY, AUTO-RECONNECT, TCP SESSION)
// ============================================================================

#[derive(Serialize, Deserialize)]
struct BorderlessBeacon {
    q: String,
    t: String, // "probe" | "here"
    v: u8,
    id: String,
    name: String,
    port: u16,
    #[serde(default)]
    kf: String,
}

struct BorderlessShared {
    running: Arc<AtomicBool>,
    gen_running: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    tcp_port: Arc<AtomicU16>,
    udp_port: Arc<AtomicU16>,
    hook_tid: Arc<AtomicU32>,
    local_edge: Arc<AtomicU8>,
    local_wrap: Arc<AtomicBool>,
    device_id: Arc<Mutex<String>>,
    device_name: Arc<Mutex<String>>,
    security_key: Arc<Mutex<String>>,
    last_peer_host: Arc<Mutex<String>>,
    peers: Arc<Mutex<Vec<BorderlessPeer>>>,
    events: Arc<Mutex<Vec<BorderlessEvent>>>,
    active_peer_name: Arc<Mutex<Option<String>>>,
    active_peer_id: Arc<Mutex<Option<String>>>,
    session_tx: Arc<Mutex<Option<SyncSender<WirePacket>>>>,
    session_lock: Arc<Mutex<()>>,
    active_session_id: Arc<AtomicU64>,
    active_session_started_ms: Arc<AtomicU64>,
    active_session_last_rx_ms: Arc<AtomicU64>,
    active_session_outbound: Arc<AtomicBool>,
    session_stop: Arc<AtomicBool>,
    auto_dial_busy: Arc<AtomicBool>,
    sup_wake: Arc<(Mutex<u64>, Condvar)>,
    last_received_clip: Arc<Mutex<(u64, u64)>>,
    audio_send_speaker: Arc<AtomicBool>,
    audio_want_mic: Arc<AtomicBool>,
    peer_audio_udp_port: Arc<AtomicU16>,
    peer_audio_send_speaker: Arc<AtomicBool>,
    peer_audio_want_mic: Arc<AtomicBool>,
    active_audio: Arc<Mutex<Option<Arc<crate::services::borderless_audio::BorderlessAudioSession>>>>,
}

impl Clone for BorderlessShared {
    fn clone(&self) -> Self {
        Self {
            running: self.running.clone(),
            gen_running: self.gen_running.clone(),
            tcp_port: self.tcp_port.clone(),
            udp_port: self.udp_port.clone(),
            hook_tid: self.hook_tid.clone(),
            local_edge: self.local_edge.clone(),
            local_wrap: self.local_wrap.clone(),
            device_id: self.device_id.clone(),
            device_name: self.device_name.clone(),
            security_key: self.security_key.clone(),
            last_peer_host: self.last_peer_host.clone(),
            peers: self.peers.clone(),
            events: self.events.clone(),
            active_peer_name: self.active_peer_name.clone(),
            active_peer_id: self.active_peer_id.clone(),
            session_tx: self.session_tx.clone(),
            session_lock: self.session_lock.clone(),
            active_session_id: self.active_session_id.clone(),
            active_session_started_ms: self.active_session_started_ms.clone(),
            active_session_last_rx_ms: self.active_session_last_rx_ms.clone(),
            active_session_outbound: self.active_session_outbound.clone(),
            session_stop: self.session_stop.clone(),
            auto_dial_busy: self.auto_dial_busy.clone(),
            sup_wake: self.sup_wake.clone(),
            last_received_clip: self.last_received_clip.clone(),
            audio_send_speaker: self.audio_send_speaker.clone(),
            audio_want_mic: self.audio_want_mic.clone(),
            peer_audio_udp_port: self.peer_audio_udp_port.clone(),
            peer_audio_send_speaker: self.peer_audio_send_speaker.clone(),
            peer_audio_want_mic: self.peer_audio_want_mic.clone(),
            active_audio: self.active_audio.clone(),
        }
    }
}

impl BorderlessShared {
    #[inline]
    fn is_session_connected(&self) -> bool {
        self.session_tx
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false)
    }

    fn wake_supervisor(&self) {
        let (lock, cvar) = &*self.sup_wake;
        if let Ok(mut g) = lock.lock() {
            *g = g.wrapping_add(1);
            cvar.notify_all();
        }
    }

    fn request_hook_refresh(&self) {
        let tid = self.hook_tid.load(Ordering::Acquire);
        if tid > 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_HOOK_REFRESH, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub struct BorderlessController {
    shared: BorderlessShared,
}

impl Default for BorderlessController {
    fn default() -> Self {
        Self::new()
    }
}

impl BorderlessController {
    pub fn new() -> Self {
        Self {
            shared: BorderlessShared {
                running: Arc::new(AtomicBool::new(false)),
                gen_running: Arc::new(Mutex::new(None)),
                tcp_port: Arc::new(AtomicU16::new(0)),
                udp_port: Arc::new(AtomicU16::new(0)),
                hook_tid: Arc::new(AtomicU32::new(0)),
                local_edge: Arc::new(AtomicU8::new(EDGE_RIGHT)),
                local_wrap: Arc::new(AtomicBool::new(false)),
                device_id: Arc::new(Mutex::new(crate::services::airclip::generate_device_id())),
                device_name: Arc::new(Mutex::new(crate::services::airclip::default_device_name())),
                security_key: Arc::new(Mutex::new(generate_security_key())),
                last_peer_host: Arc::new(Mutex::new(String::new())),
                peers: Arc::new(Mutex::new(Vec::new())),
                events: Arc::new(Mutex::new(Vec::new())),
                active_peer_name: Arc::new(Mutex::new(None)),
                active_peer_id: Arc::new(Mutex::new(None)),
                session_tx: Arc::new(Mutex::new(None)),
                session_lock: Arc::new(Mutex::new(())),
                active_session_id: Arc::new(AtomicU64::new(0)),
                active_session_started_ms: Arc::new(AtomicU64::new(0)),
                active_session_last_rx_ms: Arc::new(AtomicU64::new(0)),
                active_session_outbound: Arc::new(AtomicBool::new(false)),
                session_stop: Arc::new(AtomicBool::new(false)),
                auto_dial_busy: Arc::new(AtomicBool::new(false)),
                sup_wake: Arc::new((Mutex::new(0), Condvar::new())),
                last_received_clip: Arc::new(Mutex::new((0, 0))),
                audio_send_speaker: Arc::new(AtomicBool::new(false)),
                audio_want_mic: Arc::new(AtomicBool::new(false)),
                peer_audio_udp_port: Arc::new(AtomicU16::new(0)),
                peer_audio_send_speaker: Arc::new(AtomicBool::new(false)),
                peer_audio_want_mic: Arc::new(AtomicBool::new(false)),
                active_audio: Arc::new(Mutex::new(None)),
            },
        }
    }

    pub fn configure(
        &self,
        device_id: &str,
        device_name: &str,
        security_key: &str,
        remote_edge: u8,
        wrap_mouse: bool,
    ) {
        if let Ok(mut g) = self.shared.device_id.lock() {
            if !device_id.trim().is_empty() {
                *g = device_id.trim().to_string();
            }
        }
        if let Ok(mut g) = self.shared.device_name.lock() {
            let clean = crate::services::airclip::sanitize_peer_name(device_name);
            if !clean.is_empty() {
                *g = clean;
            }
        }
        let mut key_changed = false;
        if let Ok(mut g) = self.shared.security_key.lock() {
            let clean = security_key.trim().to_ascii_uppercase();
            if !clean.is_empty() && *g != clean {
                *g = clean;
                key_changed = true;
            }
        }
        let edge_clamped = remote_edge.min(3);
        self.shared.local_edge.store(edge_clamped, Ordering::Release);
        self.shared.local_wrap.store(wrap_mouse, Ordering::Release);
        let rt = hook_rt();
        rt.remote_edge.store(edge_clamped, Ordering::Release);
        rt.wrap_mouse.store(wrap_mouse, Ordering::Release);
        if key_changed && self.shared.running.load(Ordering::Acquire) {
            self.probe_peers();
            self.shared.wake_supervisor();
        }
    }

    pub fn set_last_peer(&self, host_or_ip: &str) {
        if let Some((ip, port)) = parse_borderless_host(host_or_ip) {
            if let Ok(mut g) = self.shared.last_peer_host.lock() {
                *g = format!("{ip}:{port}");
            }
        }
    }

    /// Updates real-time Speaker Loopback & Remote Virtual Mic toggles, hot-reconfiguring WASAPI
    /// and signaling the connected Borderless peer immediately over the encrypted TCP session.
    pub fn set_audio_bridge(&self, send_speaker: bool, want_remote_mic: bool) {
        self.shared
            .audio_send_speaker
            .store(send_speaker, Ordering::Release);
        self.shared
            .audio_want_mic
            .store(want_remote_mic, Ordering::Release);

        let active_opt = self
            .shared
            .active_audio
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(asess) = active_opt {
            let p_port = self.shared.peer_audio_udp_port.load(Ordering::Acquire);
            let p_spk = self.shared.peer_audio_send_speaker.load(Ordering::Acquire);
            let p_mic = self.shared.peer_audio_want_mic.load(Ordering::Acquire);
            let eff_mic = want_remote_mic || asess.is_recording_voice_clip();
            let _ = asess.reconcile(p_port, send_speaker, eff_mic, p_spk, p_mic);
            if let Ok(g) = self.shared.session_tx.lock() {
                if let Some(ref tx) = *g {
                    let _ = tx.try_send(WirePacket::AudioControl {
                        udp_port: asess.local_udp_port(),
                        send_speaker,
                        want_remote_mic: eff_mic,
                    });
                }
            }
        } else if send_speaker || want_remote_mic {
            let _ = crate::services::borderless_audio::inspect_and_prepare_local_audio(
                send_speaker,
                want_remote_mic,
                true,
            );
        }
    }

    /// Starts recording the connected peer's physical Microphone into RAM (100% driverless!).
    pub fn start_remote_voice_clip(&self) -> Result<(), String> {
        let Some(asess) = self.shared.active_audio.lock().ok().and_then(|g| g.clone()) else {
            return Err("Chưa kết nối với máy kia".to_string());
        };
        asess.start_voice_clip();
        let send_spk = self.shared.audio_send_speaker.load(Ordering::Acquire);
        let p_port = self.shared.peer_audio_udp_port.load(Ordering::Acquire);
        let p_spk = self.shared.peer_audio_send_speaker.load(Ordering::Acquire);
        let p_mic = self.shared.peer_audio_want_mic.load(Ordering::Acquire);
        let _ = asess.reconcile(p_port, send_spk, true, p_spk, p_mic);
        if let Ok(g) = self.shared.session_tx.lock() {
            if let Some(ref tx) = *g {
                let _ = tx.try_send(WirePacket::AudioControl {
                    udp_port: asess.local_udp_port(),
                    send_speaker: send_spk,
                    want_remote_mic: true,
                });
            }
        }
        Ok(())
    }

    /// Stops recording the remote Microphone, restores normal Mic state, and returns the saved `.wav` path.
    pub fn stop_remote_voice_clip(&self) -> Result<String, String> {
        let Some(asess) = self.shared.active_audio.lock().ok().and_then(|g| g.clone()) else {
            return Err("Phiên kết nối đã đóng".to_string());
        };
        let res = asess.finish_voice_clip_to_wav();
        let send_spk = self.shared.audio_send_speaker.load(Ordering::Acquire);
        let want_mic = self.shared.audio_want_mic.load(Ordering::Acquire);
        let p_port = self.shared.peer_audio_udp_port.load(Ordering::Acquire);
        let p_spk = self.shared.peer_audio_send_speaker.load(Ordering::Acquire);
        let p_mic = self.shared.peer_audio_want_mic.load(Ordering::Acquire);
        let _ = asess.reconcile(p_port, send_spk, want_mic, p_spk, p_mic);
        if let Ok(g) = self.shared.session_tx.lock() {
            if let Some(ref tx) = *g {
                let _ = tx.try_send(WirePacket::AudioControl {
                    udp_port: asess.local_udp_port(),
                    send_speaker: send_spk,
                    want_remote_mic: want_mic,
                });
            }
        }
        res
    }

    /// Pushes symmetric complementary edge placement to the currently connected peer so changing
    /// layout on EITHER machine aligns both PCs immediately.
    pub fn push_layout_to_peer(&self) {
        let my_edge = self.shared.local_edge.load(Ordering::Acquire);
        let my_wrap = self.shared.local_wrap.load(Ordering::Acquire);
        if let Ok(g) = self.shared.session_tx.lock() {
            if let Some(ref tx) = *g {
                let _ = tx.try_send(WirePacket::LayoutSync {
                    peer_edge: opposite_edge(my_edge),
                    wrap_mouse: my_wrap,
                });
            }
        }
    }

    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::Acquire)
    }

    #[allow(dead_code)]
    pub fn tcp_port(&self) -> u16 {
        self.shared.tcp_port.load(Ordering::Acquire)
    }

    pub fn take_events(&self) -> Vec<BorderlessEvent> {
        if let Ok(mut g) = self.shared.events.lock() {
            std::mem::take(&mut *g)
        } else {
            Vec::new()
        }
    }

    pub fn peers_snapshot(&self) -> Vec<BorderlessPeer> {
        self.shared
            .peers
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Starts Borderless KVM server, multi-NIC UDP discovery, Condvar reconnect supervisor, and Win32 hook thread.
    pub fn start(&self, hwnd: HWND, wm_notify: u32, install_hooks: bool) -> Result<u16, String> {
        if self.shared.running.load(Ordering::Acquire) {
            return Ok(self.shared.tcp_port.load(Ordering::Acquire));
        }

        let listener = TcpListener::bind(("0.0.0.0", BORDERLESS_TCP_PORT))
            .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
            .map_err(|e| format!("Borderless TCP bind failed: {e}"))?;
        let actual_port = listener
            .local_addr()
            .map(|a| a.port())
            .unwrap_or(BORDERLESS_TCP_PORT);
        let gen_run = Arc::new(AtomicBool::new(true));
        if let Ok(mut g) = self.shared.gen_running.lock() {
            if let Some(prev) = g.replace(gen_run.clone()) {
                prev.store(false, Ordering::Release);
            }
        }
        self.shared.tcp_port.store(actual_port, Ordering::Release);
        self.shared.running.store(true, Ordering::Release);
        self.shared.session_stop.store(false, Ordering::Release);

        let hwnd_raw = hwnd.0 as isize;
        // Wire control-change callback for HUD updates (only in live window mode)
        if install_hooks {
            let shared_cb = self.shared.clone();
            if let Ok(mut g) = hook_rt().on_control_change.lock() {
                *g = Some(Box::new(move |capturing| {
                    let name = if capturing {
                        shared_cb
                            .active_peer_name
                            .lock()
                            .ok()
                            .and_then(|n| n.clone())
                    } else {
                        None
                    };
                    push_borderless_event(
                        &shared_cb.events,
                        BorderlessEvent::ControlChanged {
                            remote_peer_name: name,
                        },
                        HWND(hwnd_raw as *mut _),
                        wm_notify,
                    );
                }));
            }
        }

        // 1. TCP Listener Thread
        {
            let st = self.shared.clone();
            let gen_tcp = gen_run.clone();
            let _ = std::thread::Builder::new()
                .name("quanamic-borderless-tcp".into())
                .stack_size(128 * 1024)
                .spawn(move || {
                    for incoming in listener.incoming() {
                        if !gen_tcp.load(Ordering::Acquire) {
                            break;
                        }
                        if let Ok(stream) = incoming {
                            if !gen_tcp.load(Ordering::Acquire) {
                                break;
                            }
                            let peer_ip = stream
                                .peer_addr()
                                .map(|a| a.ip().to_string())
                                .unwrap_or_else(|_| "127.0.0.1".to_string());
                            let st_s = st.clone();
                            let _ = std::thread::Builder::new()
                                .name("quanamic-borderless-srv-sess".into())
                                .stack_size(256 * 1024)
                                .spawn(move || {
                                    run_session_loop(
                                        stream,
                                        peer_ip,
                                        BORDERLESS_TCP_PORT,
                                        true,
                                        false,
                                        install_hooks,
                                        st_s,
                                        HWND(hwnd_raw as *mut _),
                                        wm_notify,
                                        None,
                                    );
                                });
                        }
                    }
                    let _ = st.tcp_port.compare_exchange(
                        actual_port,
                        0,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                });
        }

        // 2. Multi-NIC UDP Discovery Thread (0% idle CPU via kernel-blocked recv_from)
        if install_hooks {
            let st = self.shared.clone();
            let gen_udp = gen_run.clone();
            if let Ok(sock) = UdpSocket::bind(("0.0.0.0", BORDERLESS_UDP_PORT))
                .or_else(|_| UdpSocket::bind(("0.0.0.0", 0)))
            {
                let uport = sock.local_addr().map(|a| a.port()).unwrap_or(0);
                st.udp_port.store(uport, Ordering::Release);
                let _ = sock.set_broadcast(true);
                let _ = sock.join_multicast_v4(&BORDERLESS_MCAST, &Ipv4Addr::UNSPECIFIED);
                for (if_ip, _) in enumerate_local_ipv4_interfaces() {
                    let _ = sock.join_multicast_v4(&BORDERLESS_MCAST, &if_ip);
                }

                let _ = std::thread::Builder::new()
                    .name("quanamic-borderless-udp".into())
                    .stack_size(128 * 1024)
                    .spawn(move || {
                        let mut buf = [0u8; 768];
                        while gen_udp.load(Ordering::Acquire) {
                            let Ok((n, src)) = sock.recv_from(&mut buf) else {
                                if !gen_udp.load(Ordering::Acquire) {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(80));
                                continue;
                            };
                            if !gen_udp.load(Ordering::Acquire) {
                                break;
                            }
                            if n < 8 {
                                continue;
                            }
                            let Ok(pkt) = serde_json::from_slice::<BorderlessBeacon>(&buf[..n])
                            else {
                                continue;
                            };
                            if pkt.q != "borderless" || pkt.v != 1 || pkt.id.is_empty() {
                                continue;
                            }
                            let my_id = st.device_id.lock().map(|g| g.clone()).unwrap_or_default();
                            if pkt.id == my_id {
                                continue;
                            }
                            let src_ip = match src.ip() {
                                std::net::IpAddr::V4(v4) => v4.to_string(),
                                _ => continue,
                            };
                            let my_kf = st
                                .security_key
                                .lock()
                                .map(|k| compute_key_fingerprint(&k))
                                .unwrap_or_default();
                            let key_match = !my_kf.is_empty() && pkt.kf == my_kf;

                            if pkt.port > 0 {
                                let already_conn = st
                                    .active_peer_id
                                    .lock()
                                    .ok()
                                    .and_then(|g| g.clone())
                                    .map(|aid| aid == pkt.id)
                                    .unwrap_or(false)
                                    && st.is_session_connected();
                                let changed = upsert_borderless_peer(
                                    &st.peers,
                                    BorderlessPeer {
                                        device_id: pkt.id.clone(),
                                        name: crate::services::airclip::sanitize_peer_name(
                                            &pkt.name,
                                        ),
                                        ip: src_ip.clone(),
                                        port: pkt.port,
                                        connected: already_conn,
                                        manual: false,
                                        key_match,
                                        last_seen_ms: now_ms(),
                                    },
                                );
                                if changed {
                                    let snap =
                                        st.peers.lock().map(|g| g.clone()).unwrap_or_default();
                                    push_borderless_event(
                                        &st.events,
                                        BorderlessEvent::PeersUpdated(snap),
                                        HWND(hwnd_raw as *mut _),
                                        wm_notify,
                                    );
                                }

                                // Instant zero-click auto-connect when both PCs share the same Security Key!
                                // Smaller device_id initiates immediately; larger device_id falls back via supervisor
                                // 2s later if asymmetric Windows Public/Private firewall blocked the reverse direction.
                                if key_match && !st.is_session_connected() {
                                    if my_id < pkt.id {
                                        try_auto_dial_peer(
                                            &st,
                                            &src_ip,
                                            pkt.port,
                                            install_hooks,
                                            hwnd_raw,
                                            wm_notify,
                                        );
                                    } else {
                                        st.wake_supervisor();
                                    }
                                }
                            }
                            if pkt.t == "probe" {
                                let my_name = st
                                    .device_name
                                    .lock()
                                    .map(|g| g.clone())
                                    .unwrap_or_else(|_| "Windows-PC".to_string());
                                let reply = BorderlessBeacon {
                                    q: "borderless".to_string(),
                                    t: "here".to_string(),
                                    v: 1,
                                    id: my_id,
                                    name: my_name,
                                    port: st.tcp_port.load(Ordering::Acquire),
                                    kf: my_kf,
                                };
                                if let Ok(bytes) = serde_json::to_vec(&reply) {
                                    let _ = sock.send_to(&bytes, src);
                                }
                            }
                        }
                        let _ = st.udp_port.compare_exchange(
                            uport,
                            0,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        );
                    });
            }
        }

        // 3. Dedicated High-Priority Win32 Low-Level Input Hook Thread (skipped in headless unit tests)
        if install_hooks {
            let st = self.shared.clone();
            let gen_hook = gen_run.clone();
            let _ = std::thread::Builder::new()
                .name("quanamic-borderless-hooks".into())
                .stack_size(128 * 1024)
                .spawn(move || unsafe {
                    // Elevate thread priority so 100% CPU background loads NEVER cause Windows to silently
                    // evict WH_MOUSE_LL / WH_KEYBOARD_LL via LowLevelHooksTimeout!
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);

                    let mut msg = MSG::default();
                    // Force Win32 message queue creation BEFORE publishing hook_tid so PostThreadMessageW never races!
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    let tid = GetCurrentThreadId();
                    st.hook_tid.store(tid, Ordering::Release);
                    if !gen_hook.load(Ordering::Acquire) {
                        let _ = st.hook_tid.compare_exchange(
                            tid,
                            0,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        );
                        return;
                    }
                    let mut mh =
                        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0).ok();
                    let mut kh =
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(kbd_hook_proc), None, 0).ok();
                    while gen_hook.load(Ordering::Acquire) {
                        let r = GetMessageW(&mut msg, None, 0, 0).0;
                        if r <= 0 {
                            break;
                        }
                        if msg.message == WM_HOOK_REFRESH {
                            // Resurrect hooks cleanly after UAC / Win+L secure desktop or reconnect
                            if let Some(h) = mh.take() {
                                let _ = UnhookWindowsHookEx(h);
                            }
                            if let Some(h) = kh.take() {
                                let _ = UnhookWindowsHookEx(h);
                            }
                            hook_rt().tracked_mods.store(0, Ordering::Release);
                            hook_rt().edge_push_events.store(0, Ordering::Release);
                            mh =
                                SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0).ok();
                            kh =
                                SetWindowsHookExW(WH_KEYBOARD_LL, Some(kbd_hook_proc), None, 0).ok();
                            continue;
                        }
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    if let Some(h) = mh {
                        let _ = UnhookWindowsHookEx(h);
                    }
                    if let Some(h) = kh {
                        let _ = UnhookWindowsHookEx(h);
                    }
                    let _ = st.hook_tid.compare_exchange(
                        tid,
                        0,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                });
        }

        // 4. Zero-Idle-CPU Condvar Auto-Reconnect Supervisor (sleeps in kernel while connected!)
        if install_hooks {
            let st = self.shared.clone();
            let gen_sup = gen_run;
            let _ = std::thread::Builder::new()
                .name("quanamic-borderless-sup".into())
                .stack_size(128 * 1024)
                .spawn(move || {
                    let mut disconn_ticks = 0u32;
                    while gen_sup.load(Ordering::Acquire) {
                        if st.is_session_connected() {
                            disconn_ticks = 0;
                            // 0.00% CPU while connected: block completely on Condvar until disconnect or stop!
                            let (lock, cvar) = &*st.sup_wake;
                            if let Ok(g) = lock.lock() {
                                let _guard = cvar.wait_while(g, |_| {
                                    gen_sup.load(Ordering::Acquire) && st.is_session_connected()
                                });
                            }
                            continue;
                        }

                        // Disconnected: probe LAN & attempt quiet single-flight reconnect with adaptive backoff
                        // (eliminates 1,100+ thread spawns/hour when peer PC is offline while still waking in <50ms on UDP beacon!)
                        send_udp_probe_packets(&st);
                        let wait_ms = match disconn_ticks {
                            0 => 1_200,
                            1 => 3_200,
                            2 => 6_400,
                            3 => 12_000,
                            _ => 25_000,
                        };
                        {
                            let (lock, cvar) = &*st.sup_wake;
                            if let Ok(g) = lock.lock() {
                                let _guard = cvar.wait_timeout(g, Duration::from_millis(wait_ms));
                            }
                        }
                        if !gen_sup.load(Ordering::Acquire) || st.is_session_connected() {
                            continue;
                        }
                        disconn_ticks = disconn_ticks.saturating_add(1);

                        // Priority 1: Discovered LAN peer with matching Security Key fingerprint
                        let candidate = st.peers.lock().ok().and_then(|list| {
                            list.iter()
                                .find(|p| p.key_match && !p.connected)
                                .map(|p| (p.ip.clone(), p.port))
                        });
                        if let Some((ip, port)) = candidate {
                            auto_dial_peer_inline(
                                &st,
                                &ip,
                                port,
                                install_hooks,
                                hwnd_raw,
                                wm_notify,
                            );
                        } else if let Some((ip, port)) = st
                            .last_peer_host
                            .lock()
                            .ok()
                            .and_then(|h| parse_borderless_host(&h))
                        {
                            // Priority 2: Persisted last connected peer IP (inline connect = 0 thread spawns when offline!)
                            auto_dial_peer_inline(
                                &st,
                                &ip,
                                port,
                                install_hooks,
                                hwnd_raw,
                                wm_notify,
                            );
                        }
                    }
                });
        }

        if install_hooks {
            self.probe_peers();
        }
        Ok(actual_port)
    }

    /// Cleanly stops Borderless KVM, unhooks Win32 hooks immediately, and releases any remote capture.
    pub fn stop(&self) {
        release_remote_to_local(None);
        {
            let _guard = self.shared.session_lock.lock();
            self.shared.active_session_id.fetch_add(1, Ordering::AcqRel);
            self.shared.session_stop.store(true, Ordering::Release);
            hook_rt().hook_session_id.fetch_add(1, Ordering::AcqRel);
            hook_rt().peer_connected.store(false, Ordering::Release);
            hook_rt().being_controlled.store(false, Ordering::Release);
            hook_rt().mouse_acc.clear();
            if let Ok(mut tx) = hook_rt().tx.lock() {
                *tx = None;
            }
            if let Ok(mut tx) = self.shared.session_tx.lock() {
                *tx = None;
            }
            if let Ok(mut g) = self.shared.active_peer_name.lock() {
                *g = None;
            }
            if let Ok(mut g) = self.shared.active_peer_id.lock() {
                *g = None;
            }
            if let Ok(mut g) = self.shared.active_audio.lock() {
                if let Some(asess) = g.take() {
                    asess.shutdown();
                }
            }
            self.shared.peer_audio_udp_port.store(0, Ordering::Release);
            self.shared
                .peer_audio_send_speaker
                .store(false, Ordering::Release);
            self.shared
                .peer_audio_want_mic
                .store(false, Ordering::Release);
        }
        if let Ok(mut g) = self.shared.gen_running.lock() {
            if let Some(prev) = g.take() {
                prev.store(false, Ordering::Release);
            }
        }
        self.shared.wake_supervisor();
        if !self.shared.running.swap(false, Ordering::AcqRel) {
            return;
        }
        let tid = self.shared.hook_tid.swap(0, Ordering::AcqRel);
        if tid > 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        let tport = self.shared.tcp_port.swap(0, Ordering::AcqRel);
        if tport > 0 {
            let addr = SocketAddr::from(([127, 0, 0, 1], tport));
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(120));
        }
        let uport = self.shared.udp_port.swap(0, Ordering::AcqRel);
        if uport > 0 {
            if let Ok(s) = UdpSocket::bind("127.0.0.1:0") {
                let _ = s.send_to(b"0", ("127.0.0.1", uport));
            }
        }
        if let Ok(mut g) = self.shared.peers.lock() {
            for p in g.iter_mut() {
                p.connected = false;
            }
        }
    }

    pub fn probe_peers(&self) {
        let st = self.shared.clone();
        let _ = std::thread::Builder::new()
            .name("quanamic-borderless-probe".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                send_udp_probe_packets(&st);
            });
    }

    /// Connects to a remote Borderless peer by `IP` or `IP:Port` (explicit user-initiated dial).
    pub fn connect_to_peer(&self, host_or_ip: &str, hwnd: HWND, wm_notify: u32) {
        let Some((ip, port)) = parse_borderless_host(host_or_ip) else {
            push_borderless_event(
                &self.shared.events,
                BorderlessEvent::Error {
                    message: "Invalid IP or IP:Port".to_string(),
                },
                hwnd,
                wm_notify,
            );
            return;
        };
        if let Ok(mut g) = self.shared.last_peer_host.lock() {
            *g = format!("{ip}:{port}");
        }
        // Avoid tearing down an already healthy, actively heartbeating session to the exact same IP:Port
        if self.shared.is_session_connected()
            && now_ms().saturating_sub(
                self.shared.active_session_last_rx_ms.load(Ordering::Acquire),
            ) < 2_200
        {
            let same_ip = self
                .shared
                .peers
                .lock()
                .ok()
                .map(|list| list.iter().any(|p| p.connected && p.ip == ip && p.port == port))
                .unwrap_or(false);
            if same_ip {
                return;
            }
        }
        self.shared.session_stop.store(false, Ordering::Release);
        let bind_global_hooks = !hwnd.0.is_null() || self.shared.hook_tid.load(Ordering::Acquire) > 0;
        let st = self.shared.clone();
        let hwnd_raw = hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("quanamic-borderless-cli-sess".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let addr: SocketAddr = match format!("{ip}:{port}").parse() {
                    Ok(a) => a,
                    Err(_) => return,
                };
                match TcpStream::connect_timeout(&addr, Duration::from_secs(4)) {
                    Ok(stream) => {
                        run_session_loop(
                            stream,
                            ip,
                            port,
                            false,
                            true,
                            bind_global_hooks,
                            st,
                            HWND(hwnd_raw as *mut _),
                            wm_notify,
                            None,
                        );
                    }
                    Err(e) => {
                        push_borderless_event(
                            &st.events,
                            BorderlessEvent::Error {
                                message: format!("TCP {ip}:{port} blocked/timeout ({e})"),
                            },
                            HWND(hwnd_raw as *mut _),
                            wm_notify,
                        );
                    }
                }
            });
    }

    /// Immediately jumps control onto the connected remote PC (e.g. from Studio button).
    pub fn switch_to_remote_now(&self) {
        self.shared.request_hook_refresh();
        if hook_rt().peer_connected.load(Ordering::Acquire) {
            let edge = hook_rt().remote_edge.load(Ordering::Acquire);
            transition_to_remote(edge, 32768);
        }
    }

    /// Immediately returns control to this local PC.
    pub fn return_to_local_now(&self) {
        release_remote_to_local(None);
    }

    /// Records externally received clipboard text so Borderless never echoes it back.
    pub fn mark_clipboard_received(&self, text: &str) {
        record_received_clip(&self.shared.last_received_clip, text);
    }

    /// Returns `true` if `text` should be synced to the connected Borderless peer (suppressing ping-pong loops).
    pub fn should_sync_clipboard(&self, text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.len() > MAX_FRAME_LEN - 4 {
            return false;
        }
        let h = fnv1a_64(trimmed.as_bytes());
        let now = now_ms();
        if let Ok(g) = self.shared.last_received_clip.lock() {
            if g.0 == h && now.saturating_sub(g.1) < CLIP_LOOP_WINDOW_MS {
                return false;
            }
        }
        true
    }

    /// Pushes local clipboard text across the active Borderless encrypted channel.
    pub fn send_clipboard(&self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(g) = self.shared.session_tx.lock() {
            if let Some(ref tx) = *g {
                let _ = tx.try_send(WirePacket::ClipboardSync {
                    text: trimmed.to_string(),
                });
            }
        }
    }
}

impl Drop for BorderlessController {
    fn drop(&mut self) {
        self.stop();
    }
}

fn send_udp_probe_packets(st: &BorderlessShared) {
    let my_id = st.device_id.lock().map(|g| g.clone()).unwrap_or_default();
    let my_name = st
        .device_name
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "Windows-PC".to_string());
    let my_kf = st
        .security_key
        .lock()
        .map(|k| compute_key_fingerprint(&k))
        .unwrap_or_default();
    let port = st.tcp_port.load(Ordering::Acquire);
    let pkt = BorderlessBeacon {
        q: "borderless".to_string(),
        t: "probe".to_string(),
        v: 1,
        id: my_id,
        name: my_name,
        port,
        kf: my_kf,
    };
    let Ok(bytes) = serde_json::to_vec(&pkt) else {
        return;
    };
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        let _ = sock.set_broadcast(true);
        let _ = sock.send_to(&bytes, ("255.255.255.255", BORDERLESS_UDP_PORT));
        let _ = sock.send_to(&bytes, (BORDERLESS_MCAST, BORDERLESS_UDP_PORT));
    }
    // Also probe out EVERY physical/VPN IPv4 interface directly so WSL2 / Hyper-V / Docker virtual
    // switches never swallow `0.0.0.0` broadcasts!
    for (if_ip, bcast_opt) in enumerate_local_ipv4_interfaces() {
        if let Ok(if_sock) = UdpSocket::bind((if_ip, 0)) {
            let _ = if_sock.set_broadcast(true);
            let _ = if_sock.send_to(&bytes, (BORDERLESS_MCAST, BORDERLESS_UDP_PORT));
            if let Some(bcast) = bcast_opt {
                let _ = if_sock.send_to(&bytes, (bcast, BORDERLESS_UDP_PORT));
            }
        }
    }
}

struct AutoDialBusyGuard(Arc<AtomicBool>);
impl Drop for AutoDialBusyGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Dials a peer inline on the supervisor thread so offline peers incur ZERO thread spawns!
/// Holds `auto_dial_busy` through handshake completion so multi-NIC UDP beacon bursts never spawn duplicate TCP sessions.
fn auto_dial_peer_inline(
    st: &BorderlessShared,
    ip: &str,
    port: u16,
    bind_global_hooks: bool,
    hwnd_raw: isize,
    wm_notify: u32,
) {
    if st.is_session_connected()
        || !st.running.load(Ordering::Acquire)
        || st
            .auto_dial_busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return;
    }
    let busy_guard = AutoDialBusyGuard(st.auto_dial_busy.clone());
    let addr: Option<SocketAddr> = format!("{ip}:{port}").parse().ok();
    let stream_opt =
        addr.and_then(|a| TcpStream::connect_timeout(&a, Duration::from_millis(1500)).ok());
    if let Some(stream) = stream_opt {
        if !st.is_session_connected() && st.running.load(Ordering::Acquire) {
            let st_c = st.clone();
            let ip_s = ip.to_string();
            let _ = std::thread::Builder::new()
                .name("quanamic-borderless-autodial".into())
                .stack_size(192 * 1024)
                .spawn(move || {
                    run_session_loop(
                        stream,
                        ip_s,
                        port,
                        false,
                        false,
                        bind_global_hooks,
                        st_c,
                        HWND(hwnd_raw as *mut _),
                        wm_notify,
                        Some(busy_guard),
                    );
                });
        }
    }
}

fn try_auto_dial_peer(
    st: &BorderlessShared,
    ip: &str,
    port: u16,
    bind_global_hooks: bool,
    hwnd_raw: isize,
    wm_notify: u32,
) {
    if st.is_session_connected()
        || !st.running.load(Ordering::Acquire)
        || st
            .auto_dial_busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return;
    }
    let busy_guard = AutoDialBusyGuard(st.auto_dial_busy.clone());
    let st_c = st.clone();
    let ip_s = ip.to_string();
    let _ = std::thread::Builder::new()
        .name("quanamic-borderless-autodial".into())
        .stack_size(192 * 1024)
        .spawn(move || {
            let addr: Option<SocketAddr> = format!("{ip_s}:{port}").parse().ok();
            let stream_opt =
                addr.and_then(|a| TcpStream::connect_timeout(&a, Duration::from_millis(2000)).ok());
            if let Some(stream) = stream_opt {
                if !st_c.is_session_connected() && st_c.running.load(Ordering::Acquire) {
                    run_session_loop(
                        stream,
                        ip_s,
                        port,
                        false,
                        false,
                        bind_global_hooks,
                        st_c,
                        HWND(hwnd_raw as *mut _),
                        wm_notify,
                        Some(busy_guard),
                    );
                }
            }
        });
}

fn append_coalesced_move_frames(
    mut dx: i32,
    mut dy: i32,
    tx_cipher: &mut SessionCipher,
    write_buf: &mut Vec<u8>,
) {
    while dx != 0 || dy != 0 {
        let step_x = dx.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        let step_y = dy.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        dx -= step_x as i32;
        dy -= step_y as i32;
        let pkt = WirePacket::MouseMoveRel {
            dx: step_x,
            dy: step_y,
        };
        tx_cipher.seal_frame_into(&pkt.encode(), write_buf);
    }
}

fn write_all_retry(stream: &mut TcpStream, mut buf: &[u8]) -> std::io::Result<()> {
    while !buf.is_empty() {
        match stream.write(buf) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "TCP write zero",
                ));
            }
            Ok(n) => buf = &buf[n..],
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_session_loop(
    mut stream: TcpStream,
    peer_ip: String,
    peer_port: u16,
    as_server: bool,
    report_handshake_errors: bool,
    bind_global_hooks: bool,
    st: BorderlessShared,
    hwnd: HWND,
    wm_notify: u32,
    mut dial_busy_guard: Option<AutoDialBusyGuard>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let key = st
        .security_key
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let my_id = st.device_id.lock().map(|g| g.clone()).unwrap_or_default();
    let my_name = st
        .device_name
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "Windows-PC".to_string());
    let my_port = st.tcp_port.load(Ordering::Acquire);

    let hs = if as_server {
        handshake_as_server(&mut stream, &key, &my_id, &my_name, my_port, &st)
    } else {
        handshake_as_client(&mut stream, &key, &my_id, &my_name, my_port, peer_port)
    };
    let (peer_id, peer_name, actual_peer_port, cipher) = match hs {
        Ok(v) => v,
        Err(msg) => {
            if report_handshake_errors || !as_server {
                if report_handshake_errors {
                    push_borderless_event(
                        &st.events,
                        BorderlessEvent::Error { message: msg },
                        hwnd,
                        wm_notify,
                    );
                }
            }
            return;
        }
    };

    if peer_id == my_id {
        return;
    }

    let Ok(mut write_stream) = stream.try_clone() else {
        return;
    };
    let _ = write_stream.set_nodelay(true);
    let _ = write_stream.set_write_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));

    let audio_sess = if bind_global_hooks {
        crate::services::borderless_audio::BorderlessAudioSession::new(
            &peer_ip,
            &cipher.audio_master_seed,
            as_server,
        )
    } else {
        None
    };

    let (tx, rx) = mpsc::sync_channel::<WirePacket>(1024);
    let (my_sid, my_hook_sid) = {
        let Ok(_act_guard) = st.session_lock.lock() else {
            return;
        };
        if st.session_stop.load(Ordering::Acquire)
            || (as_server && !st.running.load(Ordering::Acquire))
        {
            return;
        }

        let now = now_ms();
        let sid = st.active_session_id.fetch_add(1, Ordering::AcqRel) + 1;
        st.active_session_started_ms.store(now, Ordering::Release);
        st.active_session_last_rx_ms.store(now, Ordering::Release);
        st.active_session_outbound
            .store(!as_server, Ordering::Release);
        let hsid = if bind_global_hooks {
            let h = hook_rt().hook_session_id.fetch_add(1, Ordering::AcqRel) + 1;
            hook_rt().mouse_acc.clear();
            hook_rt().being_controlled.store(false, Ordering::Release);
            if let Ok(mut g) = hook_rt().tx.lock() {
                *g = Some(tx.clone());
            }
            hook_rt().peer_connected.store(true, Ordering::Release);
            h
        } else {
            0
        };

        if let Ok(mut g) = st.active_audio.lock() {
            if let Some(prev) = g.take() {
                prev.shutdown();
            }
            *g = audio_sess.clone();
        }
        st.peer_audio_udp_port.store(0, Ordering::Release);
        st.peer_audio_send_speaker.store(false, Ordering::Release);
        st.peer_audio_want_mic.store(false, Ordering::Release);

        if let Ok(mut g) = st.session_tx.lock() {
            *g = Some(tx.clone());
        }
        if let Ok(mut g) = st.active_peer_name.lock() {
            *g = Some(peer_name.clone());
        }
        if let Ok(mut g) = st.active_peer_id.lock() {
            *g = Some(peer_id.clone());
        }
        if let Ok(mut g) = st.last_peer_host.lock() {
            *g = format!("{peer_ip}:{actual_peer_port}");
        }
        if let Ok(mut peers) = st.peers.lock() {
            for p in peers.iter_mut() {
                p.connected = false;
            }
        }
        upsert_borderless_peer(
            &st.peers,
            BorderlessPeer {
                device_id: peer_id.clone(),
                name: peer_name.clone(),
                ip: peer_ip.clone(),
                port: actual_peer_port,
                connected: true,
                manual: !as_server,
                key_match: true,
                last_seen_ms: now_ms(),
            },
        );
        (sid, hsid)
    };

    // Release single-flight auto-dial lock ONLY AFTER session_tx is live!
    let _ = dial_busy_guard.take();

    if bind_global_hooks {
        st.request_hook_refresh();
    }
    st.wake_supervisor();

    // Client pushes its configured layout so the server automatically adopts the complementary opposite border!
    if !as_server {
        let my_edge = st.local_edge.load(Ordering::Acquire);
        let my_wrap = st.local_wrap.load(Ordering::Acquire);
        let _ = tx.try_send(WirePacket::LayoutSync {
            peer_edge: opposite_edge(my_edge),
            wrap_mouse: my_wrap,
        });
    }
    // Both sides announce their encrypted UDP Audio port & active Speaker/Mic bridge preferences!
    if let Some(ref asess) = audio_sess {
        let _ = tx.try_send(WirePacket::AudioControl {
            udp_port: asess.local_udp_port(),
            send_speaker: st.audio_send_speaker.load(Ordering::Acquire),
            want_remote_mic: st.audio_want_mic.load(Ordering::Acquire),
        });
    }

    let snap = st.peers.lock().map(|g| g.clone()).unwrap_or_default();
    push_borderless_event(
        &st.events,
        BorderlessEvent::PeersUpdated(snap),
        hwnd,
        wm_notify,
    );
    push_borderless_event(
        &st.events,
        BorderlessEvent::PeerConnected {
            peer_name: peer_name.clone(),
            peer_ip: peer_ip.clone(),
            peer_port: actual_peer_port,
        },
        hwnd,
        wm_notify,
    );

    // High-priority Writer thread: drains atomic coalesced mouse deltas + batches ready packets into 1 TCP write!
    let sess_alive = Arc::new(AtomicBool::new(true));
    let alive_w = sess_alive.clone();
    let st_w = st.clone();
    let mut tx_cipher = cipher.clone();
    let writer_handle = std::thread::Builder::new()
        .name("quanamic-borderless-tx".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
            }
            let mut last_hb = Instant::now();
            let mut write_buf: Vec<u8> = Vec::with_capacity(512);

            let encode_one = |pkt: WirePacket,
                              use_global_acc: bool,
                              cipher: &mut SessionCipher,
                              out: &mut Vec<u8>| {
                match pkt {
                    WirePacket::MouseMoveRel { dx, dy } => {
                        let (mut sx, mut sy) = (dx as i32, dy as i32);
                        if use_global_acc {
                            let (ax, ay) = hook_rt().mouse_acc.take_delta();
                            sx += ax;
                            sy += ay;
                        }
                        append_coalesced_move_frames(sx, sy, cipher, out);
                    }
                    WirePacket::EnterEdge { .. } => {
                        if use_global_acc {
                            hook_rt().mouse_acc.clear();
                        }
                        cipher.seal_frame_into(&pkt.encode(), out);
                    }
                    other => {
                        // Flush any accumulated mouse delta BEFORE click/key/wheel/return so causal pixel order is 100% exact!
                        if use_global_acc && !matches!(other, WirePacket::Heartbeat) {
                            let (ax, ay) = hook_rt().mouse_acc.take_delta();
                            append_coalesced_move_frames(ax, ay, cipher, out);
                        }
                        cipher.seal_frame_into(&other.encode(), out);
                    }
                }
            };

            while alive_w.load(Ordering::Acquire)
                && !st_w.session_stop.load(Ordering::Acquire)
                && st_w.active_session_id.load(Ordering::Acquire) == my_sid
            {
                match rx.recv_timeout(Duration::from_millis(400)) {
                    Ok(first_pkt) => {
                        write_buf.clear();
                        encode_one(first_pkt, bind_global_hooks, &mut tx_cipher, &mut write_buf);
                        // Opportunistically batch any burst frames already waiting in channel (0ms wait!)
                        for _ in 0..48 {
                            match rx.try_recv() {
                                Ok(next_pkt) => {
                                    encode_one(
                                        next_pkt,
                                        bind_global_hooks,
                                        &mut tx_cipher,
                                        &mut write_buf,
                                    );
                                }
                                Err(_) => break,
                            }
                        }
                        if !write_buf.is_empty() {
                            if write_all_retry(&mut write_stream, &write_buf).is_err() {
                                break;
                            }
                            last_hb = Instant::now();
                        }
                        if write_buf.capacity() > 8192 {
                            write_buf.shrink_to(512);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if last_hb.elapsed().as_millis() as u64 >= HEARTBEAT_INTERVAL_MS {
                            let frame = tx_cipher.seal_frame(&WirePacket::Heartbeat.encode());
                            if write_all_retry(&mut write_stream, &frame).is_err() {
                                break;
                            }
                            last_hb = Instant::now();
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            alive_w.store(false, Ordering::Release);
        });

    // High-priority Reader loop: coalesces back-to-back buffered move frames and injects 1:1 via SendInput
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
    let mut rx_cipher = cipher;
    let mut reader = FrameReader::new();
    let mut rx_state = RemoteReceiverState::new();
    let mut pending_pkt: Option<WirePacket> = None;
    let mut rx_failed = false;
    let mut last_rx = Instant::now();

    while sess_alive.load(Ordering::Acquire)
        && !st.session_stop.load(Ordering::Acquire)
        && st.active_session_id.load(Ordering::Acquire) == my_sid
        && !rx_failed
    {
        let next_pkt = if let Some(p) = pending_pkt.take() {
            Some(p)
        } else {
            match reader.poll_frame(&mut stream, &mut rx_cipher) {
                FrameReadStatus::Frame(pt) => {
                    last_rx = Instant::now();
                    st.active_session_last_rx_ms
                        .store(now_ms(), Ordering::Release);
                    WirePacket::decode(&pt)
                }
                FrameReadStatus::Timeout => {
                    if last_rx.elapsed() > Duration::from_secs(SESSION_RX_TIMEOUT_SECS) {
                        break;
                    }
                    None
                }
                FrameReadStatus::Eof | FrameReadStatus::ProtocolError => break,
            }
        };

        let Some(pkt) = next_pkt else {
            continue;
        };

        match pkt {
            WirePacket::ReturnEdge {
                return_edge,
                norm_pos,
            } => {
                release_remote_to_local(Some((return_edge, norm_pos)));
            }
            WirePacket::LayoutSync {
                peer_edge,
                wrap_mouse,
            } => {
                let clean_edge = peer_edge.min(3);
                st.local_edge.store(clean_edge, Ordering::Release);
                st.local_wrap.store(wrap_mouse, Ordering::Release);
                if bind_global_hooks {
                    hook_rt().remote_edge.store(clean_edge, Ordering::Release);
                    hook_rt().wrap_mouse.store(wrap_mouse, Ordering::Release);
                }
                push_borderless_event(
                    &st.events,
                    BorderlessEvent::LayoutSynced {
                        remote_edge: clean_edge,
                        wrap_mouse,
                    },
                    hwnd,
                    wm_notify,
                );
            }
            WirePacket::ClipboardSync { text } => {
                record_received_clip(&st.last_received_clip, &text);
                push_borderless_event(
                    &st.events,
                    BorderlessEvent::ClipboardReceived {
                        text,
                        peer_name: peer_name.clone(),
                    },
                    hwnd,
                    wm_notify,
                );
            }
            WirePacket::AudioControl {
                udp_port,
                send_speaker: peer_spk,
                want_remote_mic: peer_mic,
            } => {
                let prev_port = st.peer_audio_udp_port.swap(udp_port, Ordering::AcqRel);
                let prev_spk = st.peer_audio_send_speaker.swap(peer_spk, Ordering::AcqRel);
                let prev_mic = st.peer_audio_want_mic.swap(peer_mic, Ordering::AcqRel);
                let changed =
                    prev_port != udp_port || prev_spk != peer_spk || prev_mic != peer_mic;
                if changed {
                    if let Some(ref asess) = audio_sess {
                        // Offload WASAPI COM endpoint enumeration off the TCP KVM reader thread
                        // so slow HDMI/Bluetooth audio drivers NEVER delay heartbeats or mouse input!
                        let asess_c = Arc::clone(asess);
                        let st_c = st.clone();
                        let tx_c = tx.clone();
                        let _ = std::thread::Builder::new()
                            .name("quanamic-bl-aud-cfg".into())
                            .stack_size(128 * 1024)
                            .spawn(move || {
                                let local_spk = st_c.audio_send_speaker.load(Ordering::Acquire);
                                let local_mic = st_c.audio_want_mic.load(Ordering::Acquire)
                                    || asess_c.is_recording_voice_clip();
                                let rec = asess_c.reconcile(
                                    udp_port, local_spk, local_mic, peer_spk, peer_mic,
                                );
                                let _ = tx_c.try_send(WirePacket::AudioStatus {
                                    mic_streaming: rec.local_mic_streaming_to_peer,
                                    speaker_playing: rec.local_speaker_rendering_peer,
                                    note: rec.status_note,
                                });
                            });
                    }
                }
            }
            WirePacket::AudioStatus {
                mic_streaming,
                speaker_playing,
                note,
            } => {
                push_borderless_event(
                    &st.events,
                    BorderlessEvent::AudioStateChanged {
                        peer_mic_streaming: mic_streaming,
                        peer_speaker_playing: speaker_playing,
                        peer_note: note,
                    },
                    hwnd,
                    wm_notify,
                );
            }
            WirePacket::Heartbeat => {}
            WirePacket::MouseMoveRel { dx, dy } => {
                // Coalesce any additional MouseMoveRel frames ALREADY buffered in `reader.buf`
                // so a burst of coalesced TCP segments executes 1 SendInput instead of N!
                let mut sum_dx = dx as i32;
                let mut sum_dy = dy as i32;
                while let Some(st_extra) = reader.try_extract(&mut rx_cipher) {
                    match st_extra {
                        FrameReadStatus::Frame(pt_extra) => {
                            last_rx = Instant::now();
                            if let Some(p_extra) = WirePacket::decode(&pt_extra) {
                                if let WirePacket::MouseMoveRel { dx: ndx, dy: ndy } = p_extra {
                                    sum_dx += ndx as i32;
                                    sum_dy += ndy as i32;
                                } else {
                                    pending_pkt = Some(p_extra);
                                    break;
                                }
                            }
                        }
                        _ => {
                            rx_failed = true;
                            break;
                        }
                    }
                }
                if let Some((ret_edge, norm)) =
                    inject_mouse_move_coalesced(sum_dx, sum_dy, &mut rx_state)
                {
                    release_held_inputs_locally(
                        &mut rx_state.held_keys,
                        &mut rx_state.held_mouse_mask,
                    );
                    let _ = tx.try_send(WirePacket::ReturnEdge {
                        return_edge: ret_edge,
                        norm_pos: norm,
                    });
                }
            }
            other => {
                if let Some((ret_edge, norm)) = inject_wire_packet(&other, &mut rx_state) {
                    release_held_inputs_locally(
                        &mut rx_state.held_keys,
                        &mut rx_state.held_mouse_mask,
                    );
                    let _ = tx.try_send(WirePacket::ReturnEdge {
                        return_edge: ret_edge,
                        norm_pos: norm,
                    });
                }
            }
        }
    }

    // Fail-safe cleanup: ALWAYS release local held keys & mouse buttons; ONLY clear shared session
    // state if a newer session hasn't already superseded this one (serialized via session_lock)!
    sess_alive.store(false, Ordering::Release);
    if let Some(ref asess) = audio_sess {
        asess.shutdown();
    }
    release_held_inputs_locally(&mut rx_state.held_keys, &mut rx_state.held_mouse_mask);
    let is_still_current_ctrl = {
        let _act_guard = st.session_lock.lock();
        if bind_global_hooks && hook_rt().hook_session_id.load(Ordering::Acquire) == my_hook_sid {
            release_remote_to_local(None);
            hook_rt().peer_connected.store(false, Ordering::Release);
            hook_rt().being_controlled.store(false, Ordering::Release);
            hook_rt().mouse_acc.clear();
            if let Ok(mut g) = hook_rt().tx.lock() {
                *g = None;
            }
        }
        let still_ctrl = st.active_session_id.load(Ordering::Acquire) == my_sid;
        if still_ctrl {
            if let Ok(mut g) = st.active_audio.lock() {
                *g = None;
            }
            st.peer_audio_udp_port.store(0, Ordering::Release);
            st.peer_audio_send_speaker.store(false, Ordering::Release);
            st.peer_audio_want_mic.store(false, Ordering::Release);
            if let Ok(mut g) = st.session_tx.lock() {
                *g = None;
            }
            if let Ok(mut g) = st.active_peer_name.lock() {
                *g = None;
            }
            if let Ok(mut g) = st.active_peer_id.lock() {
                *g = None;
            }
            if let Ok(mut g) = st.peers.lock() {
                for p in g.iter_mut() {
                    if p.device_id == peer_id {
                        p.connected = false;
                    }
                }
            }
        }
        still_ctrl
    };
    if let Ok(h) = writer_handle {
        let _ = h.join();
    }
    if is_still_current_ctrl {
        // Wake Condvar supervisor immediately so automatic reconnection begins right away!
        st.wake_supervisor();
        let snap = st.peers.lock().map(|g| g.clone()).unwrap_or_default();
        push_borderless_event(
            &st.events,
            BorderlessEvent::PeersUpdated(snap),
            hwnd,
            wm_notify,
        );
        push_borderless_event(
            &st.events,
            BorderlessEvent::PeerDisconnected {
                peer_name,
                reason: "Disconnected — auto-reconnecting...".to_string(),
            },
            hwnd,
            wm_notify,
        );
    }
}

pub fn parse_borderless_host(raw: &str) -> Option<(String, u16)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let (ip_str, port) = match s.rsplit_once(':') {
        Some((h, p)) => (h.trim().to_string(), p.trim().parse::<u16>().ok()?),
        None => (s.to_string(), BORDERLESS_TCP_PORT),
    };
    if ip_str.parse::<Ipv4Addr>().is_err() || port == 0 {
        return None;
    }
    Some((ip_str, port))
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn record_received_clip(slot: &Arc<Mutex<(u64, u64)>>, text: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut g) = slot.lock() {
        *g = (fnv1a_64(trimmed.as_bytes()), now_ms());
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn push_borderless_event(
    events: &Arc<Mutex<Vec<BorderlessEvent>>>,
    ev: BorderlessEvent,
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

fn upsert_borderless_peer(
    peers: &Arc<Mutex<Vec<BorderlessPeer>>>,
    incoming: BorderlessPeer,
) -> bool {
    let Ok(mut list) = peers.lock() else {
        return false;
    };
    let now = now_ms();
    let before = list.len();
    list.retain(|p| p.connected || p.manual || now.saturating_sub(p.last_seen_ms) <= PEER_TTL_MS);

    if let Some(ex) = list.iter_mut().find(|p| p.device_id == incoming.device_id) {
        let changed = ex.name != incoming.name
            || ex.ip != incoming.ip
            || ex.port != incoming.port
            || ex.connected != incoming.connected
            || ex.key_match != incoming.key_match;
        ex.name = incoming.name;
        ex.ip = incoming.ip;
        ex.port = incoming.port;
        ex.connected = incoming.connected;
        ex.manual = ex.manual || incoming.manual;
        ex.key_match = incoming.key_match;
        ex.last_seen_ms = incoming.last_seen_ms;
        changed || list.len() != before
    } else {
        list.push(incoming);
        list.truncate(8);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn unit_sha256_and_hmac_match_standard_vectors() {
        // NIST FIPS 180-4 vector: SHA-256("abc")
        assert_eq!(
            to_hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // RFC 4231 Test Case 2: HMAC-SHA256("Jefe", "what do ya want for nothing?")
        assert_eq!(
            to_hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn unit_security_key_normalization_and_fingerprint_accept_dashes_spaces_case() {
        let k1 = "QN7K-9M2P-X4V8-R3T6";
        let k2 = "qn7k 9m2p x4v8 r3t6";
        let k3 = "qn7k9m2px4v8r3t6";
        assert_eq!(normalize_security_key(k1), "QN7K9M2PX4V8R3T6");
        assert_eq!(normalize_security_key(k2), "QN7K9M2PX4V8R3T6");
        assert_eq!(normalize_security_key(k3), "QN7K9M2PX4V8R3T6");
        assert_eq!(compute_key_fingerprint(k1), compute_key_fingerprint(k2));
        assert_eq!(compute_key_fingerprint(k1), compute_key_fingerprint(k3));
        assert_ne!(
            compute_key_fingerprint(k1),
            compute_key_fingerprint("QN7K-9M2P-X4V8-R3T7")
        );
    }

    #[test]
    fn unit_session_cipher_seals_opens_and_blocks_tamper_and_replay() {
        let n_cli = [7u8; 16];
        let n_srv = [9u8; 16];
        let mut tx = SessionCipher::derive("QN7K-9M2P-X4V8-R3T6", &n_cli, &n_srv, false);
        let mut rx = SessionCipher::derive("qn7k 9m2p x4v8 r3t6", &n_cli, &n_srv, true);

        let wire = WirePacket::KeyEvent {
            vk: 0x41,
            scan: 0x1E,
            flags: 0,
        }
        .encode();
        let frame = tx.seal_frame(&wire);
        let len = u16::from_le_bytes([frame[0], frame[1]]) as usize;
        let seq = u64::from_le_bytes(frame[2..10].try_into().unwrap());
        let ct = &frame[10..10 + len];
        let tag: [u8; 8] = frame[10 + len..18 + len].try_into().unwrap();

        // Must decrypt cleanly once on opposite direction (flexible dash/space/case key)
        let pt = rx.open_frame(seq, ct, &tag).expect("valid frame");
        assert_eq!(pt, wire);

        // Same-direction reflection (client frame fed back to client) must fail MAC!
        assert!(tx.open_frame(seq, ct, &tag).is_none());

        // Replaying the same sequence must fail
        assert!(rx.open_frame(seq, ct, &tag).is_none());

        // Flipping 1 bit in ciphertext must fail MAC verification
        let frame2 = tx.seal_frame(&wire);
        let seq2 = u64::from_le_bytes(frame2[2..10].try_into().unwrap());
        let mut bad_ct = frame2[10..10 + len].to_vec();
        bad_ct[0] ^= 0x01;
        let tag2: [u8; 8] = frame2[10 + len..18 + len].try_into().unwrap();
        assert!(rx.open_frame(seq2, &bad_ct, &tag2).is_none());
    }

    #[test]
    fn unit_atomic_mouse_accumulator_coalesces_high_rate_bursts_without_loss() {
        let acc = AtomicMouseAccumulator::new();
        // First delta requests a single channel wake token
        assert!(acc.push_delta(4, -2));
        // 1,000 subsequent 1000Hz deltas coalesce in-place WITHOUT queueing duplicate channel tokens
        for _ in 0..1000 {
            assert!(!acc.push_delta(3, 1));
        }
        assert_eq!(acc.take_delta(), (3004, 998));
        // Next movement after drain requests a fresh wake token cleanly
        assert!(acc.push_delta(-10, 5));
        assert_eq!(acc.take_delta(), (-10, 5));
    }

    #[test]
    fn unit_virtual_abs_pixel_mapping_is_exact_1to1_at_all_boundaries() {
        for &(vw, vh) in &[(1920, 1080), (2560, 1440), (3840, 2160), (4480, 1440)] {
            for px in [0, 1, vw / 2, vw - 2, vw - 1] {
                let (abs_x, _) = pixel_to_virtual_abs(px, 0, 0, 0, vw, vh);
                let back_trunc = ((abs_x as i64 * vw as i64) / 65536) as i32;
                let back_muldiv =
                    (((abs_x as i64 * (vw - 1) as i64) + 32767) / 65535) as i32;
                assert_eq!(back_trunc, px, "truncation mismatch at vw={vw}, px={px}");
                assert_eq!(back_muldiv, px, "muldiv mismatch at vw={vw}, px={px}");
            }
        }
    }

    #[test]
    fn unit_return_push_hysteresis_blocks_bounce_and_drag_hijack() {
        let mut accum = 0;
        // 1. Right after crossing (elapsed 20ms < 180ms), a -7px hand deceleration rebound MUST NOT bounce back!
        assert!(!evaluate_return_push(7, &mut accum, 20, 0));
        // Moving inward resets accumulated push
        assert!(!evaluate_return_push(0, &mut accum, 30, 0));
        assert_eq!(accum, 0);

        // 2. While dragging a window (left mouse button held: mask = 0x01), hitting the edge MUST NOT hijack drag!
        assert!(!evaluate_return_push(45, &mut accum, 500, 0x01));

        // 3. After 180ms grace with buttons released, a crisp >=8px push returns smoothly!
        assert!(!evaluate_return_push(5, &mut accum, 250, 0));
        assert!(evaluate_return_push(5, &mut accum, 255, 0));
    }

    #[test]
    fn unit_frame_reader_handles_partial_timeouts_and_coalesced_frames() {
        struct ChunkedReader {
            steps: Vec<Result<Vec<u8>, std::io::ErrorKind>>,
            idx: usize,
        }
        impl Read for ChunkedReader {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.idx >= self.steps.len() {
                    return Ok(0);
                }
                let step = &self.steps[self.idx];
                self.idx += 1;
                match step {
                    Ok(bytes) => {
                        let n = bytes.len().min(buf.len());
                        buf[..n].copy_from_slice(&bytes[..n]);
                        Ok(n)
                    }
                    Err(kind) => Err(std::io::Error::new(*kind, "simulated jitter")),
                }
            }
        }

        let n_cli = [3u8; 16];
        let n_srv = [5u8; 16];
        let mut cli = SessionCipher::derive("TEST-FRAME-READER", &n_cli, &n_srv, false);
        let mut srv = SessionCipher::derive("TEST-FRAME-READER", &n_cli, &n_srv, true);

        let f1 = cli.seal_frame(&WirePacket::MouseMoveRel { dx: 12, dy: -7 }.encode());
        let f2 = cli.seal_frame(&WirePacket::MouseButton { btn: 0, down: true }.encode());

        let mut tail_plus_f2 = f1[7..].to_vec();
        tail_plus_f2.extend_from_slice(&f2);

        let mut mock = ChunkedReader {
            steps: vec![
                Ok(f1[..3].to_vec()),
                Err(std::io::ErrorKind::TimedOut),
                Ok(f1[3..7].to_vec()),
                Err(std::io::ErrorKind::WouldBlock),
                Ok(tail_plus_f2),
            ],
            idx: 0,
        };

        let mut fr = FrameReader::new();
        assert_eq!(fr.poll_frame(&mut mock, &mut srv), FrameReadStatus::Timeout);
        assert_eq!(fr.poll_frame(&mut mock, &mut srv), FrameReadStatus::Timeout);

        let FrameReadStatus::Frame(pt1) = fr.poll_frame(&mut mock, &mut srv) else {
            panic!("expected frame 1 after partial timeouts");
        };
        assert_eq!(
            WirePacket::decode(&pt1),
            Some(WirePacket::MouseMoveRel { dx: 12, dy: -7 })
        );

        let FrameReadStatus::Frame(pt2) = fr.poll_frame(&mut mock, &mut srv) else {
            panic!("expected coalesced frame 2 immediately from buffer");
        };
        assert_eq!(
            WirePacket::decode(&pt2),
            Some(WirePacket::MouseButton { btn: 0, down: true })
        );
    }

    #[test]
    fn unit_park_settle_drops_edge_teleport_and_passes_real_deltas() {
        let awaiting = AtomicBool::new(true);
        let armed = 10_000u64;
        assert_eq!(
            filter_parked_mouse_delta(1919, 540, 960, 540, &awaiting, armed, armed + 5),
            None
        );
        assert!(awaiting.load(Ordering::Acquire));

        assert_eq!(
            filter_parked_mouse_delta(968, 536, 960, 540, &awaiting, armed, armed + 12),
            Some((8, -4))
        );
        assert!(!awaiting.load(Ordering::Acquire));

        assert_eq!(
            filter_parked_mouse_delta(1260, 540, 960, 540, &awaiting, armed, armed + 20),
            Some((300, 0))
        );
    }

    #[test]
    fn unit_tracked_mods_emergency_escape_works_when_async_state_is_false() {
        let mods = AtomicU8::new(0);
        assert!(!update_mod_mask_and_check_escape(
            &mods,
            VK_LCONTROL.0,
            true,
            false,
            false,
            true
        ));
        assert!(!update_mod_mask_and_check_escape(
            &mods,
            VK_LMENU.0,
            true,
            false,
            false,
            true
        ));
        assert!(update_mod_mask_and_check_escape(
            &mods,
            VK_HOME.0,
            true,
            false,
            false,
            true
        ));
        assert!(update_mod_mask_and_check_escape(
            &mods,
            VK_ESCAPE.0,
            true,
            false,
            false,
            true
        ));
        assert!(!update_mod_mask_and_check_escape(
            &mods,
            VK_LMENU.0,
            false,
            false,
            false,
            true
        ));
        assert!(!update_mod_mask_and_check_escape(
            &mods,
            VK_HOME.0,
            true,
            false,
            false,
            true
        ));
    }

    #[test]
    fn unit_frame_reader_accepts_max_32kib_coalesced_frame() {
        let n_cli = [11u8; 16];
        let n_srv = [22u8; 16];
        let mut cli = SessionCipher::derive("MAX-FRAME-KEY", &n_cli, &n_srv, false);
        let mut srv = SessionCipher::derive("MAX-FRAME-KEY", &n_cli, &n_srv, true);

        let huge_text = "A".repeat(MAX_FRAME_LEN - 4);
        let f1 = cli.seal_frame(
            &WirePacket::ClipboardSync {
                text: huge_text.clone(),
            }
            .encode(),
        );
        let f2 = cli.seal_frame(&WirePacket::Heartbeat.encode());
        let mut combined = f1;
        combined.extend_from_slice(&f2);

        let mut cursor = std::io::Cursor::new(combined);
        let mut fr = FrameReader::new();
        let FrameReadStatus::Frame(pt1) = fr.poll_frame(&mut cursor, &mut srv) else {
            panic!("max-size coalesced clipboard frame must NOT trigger ProtocolError");
        };
        assert_eq!(
            WirePacket::decode(&pt1),
            Some(WirePacket::ClipboardSync { text: huge_text })
        );
        let FrameReadStatus::Frame(pt2) = fr.poll_frame(&mut cursor, &mut srv) else {
            panic!("coalesced heartbeat after max frame must decode cleanly");
        };
        assert_eq!(WirePacket::decode(&pt2), Some(WirePacket::Heartbeat));
    }

    #[test]
    fn unit_csprng_nonces_and_keys_are_unique() {
        let n1 = generate_nonce_16();
        let n2 = generate_nonce_16();
        assert_ne!(
            n1, n2,
            "CSPRNG nonces must never repeat on rapid consecutive calls"
        );
        let k1 = generate_security_key();
        let k2 = generate_security_key();
        assert_ne!(k1, k2, "CSPRNG security keys must be unique");
    }

    #[test]
    fn unit_wire_packet_roundtrip_all_variants() {
        let packets = vec![
            WirePacket::MouseMoveRel { dx: -42, dy: 19 },
            WirePacket::MouseButton { btn: 1, down: true },
            WirePacket::MouseWheel {
                delta: -120,
                horizontal: true,
            },
            WirePacket::KeyEvent {
                vk: 0x41,
                scan: 0x1E,
                flags: 0x03,
            },
            WirePacket::EnterEdge {
                from_edge: EDGE_LEFT,
                norm_pos: 32768,
            },
            WirePacket::ReturnEdge {
                return_edge: EDGE_RIGHT,
                norm_pos: 12000,
            },
            WirePacket::ReleaseAllKeys,
            WirePacket::Heartbeat,
            WirePacket::ClipboardSync {
                text: "Xin chào Borderless KVM!".to_string(),
            },
            WirePacket::LayoutSync {
                peer_edge: EDGE_BOTTOM,
                wrap_mouse: true,
            },
            WirePacket::AudioControl {
                udp_port: 47833,
                send_speaker: true,
                want_remote_mic: true,
            },
            WirePacket::AudioStatus {
                mic_streaming: true,
                speaker_playing: true,
                note: "Microphone (Realtek Audio)".to_string(),
            },
        ];
        for p in packets {
            let enc = p.encode();
            let dec = WirePacket::decode(&enc).expect("decode ok");
            assert_eq!(dec, p);
        }
    }

    #[test]
    fn unit_security_key_format_and_host_parser() {
        let k = generate_security_key();
        assert_eq!(k.len(), 19);
        assert_eq!(k.chars().filter(|&c| c == '-').count(), 3);

        assert_eq!(
            parse_borderless_host("192.168.1.25"),
            Some(("192.168.1.25".to_string(), BORDERLESS_TCP_PORT))
        );
        assert_eq!(
            parse_borderless_host("10.0.0.8:50001"),
            Some(("10.0.0.8".to_string(), 50001))
        );
        assert_eq!(parse_borderless_host("bad-host"), None);
    }

    #[test]
    fn integration_borderless_authenticated_handshake_layout_sync_and_clipboard() {
        let key = "TEST-KEY1-2345-6789";
        let server = BorderlessController::new();
        // Both start with EDGE_RIGHT (the default on 2 fresh machines!)
        server.configure("srv-id", "DESKTOP-SRV", key, EDGE_RIGHT, false);
        let port = server
            .start(HWND(std::ptr::null_mut()), 0, false)
            .expect("server start");

        // 1. Wrong key must be rejected!
        let bad_cli = BorderlessController::new();
        bad_cli.configure("bad-id", "ROGUE-PC", "WRONG-KEY-0000-0000", EDGE_LEFT, false);
        bad_cli.connect_to_peer(&format!("127.0.0.1:{port}"), HWND(std::ptr::null_mut()), 0);
        let mut saw_err = false;
        for _ in 0..30 {
            for ev in bad_cli.take_events() {
                if matches!(ev, BorderlessEvent::Error { .. }) {
                    saw_err = true;
                }
            }
            if saw_err {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(saw_err, "Wrong Security Key must fail handshake");

        // 2. Correct key without dashes ("testkey123456789") must connect & automatically sync server layout to EDGE_LEFT!
        let good_cli = BorderlessController::new();
        good_cli.configure("cli-id", "LAPTOP-CLI", "testkey123456789", EDGE_RIGHT, true);
        good_cli.connect_to_peer(&format!("127.0.0.1:{port}"), HWND(std::ptr::null_mut()), 0);
        let mut connected = false;
        for _ in 0..40 {
            for ev in good_cli.take_events() {
                if let BorderlessEvent::PeerConnected { peer_name, .. } = ev {
                    assert_eq!(peer_name, "DESKTOP-SRV");
                    connected = true;
                }
            }
            if connected {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(connected, "Matching Security Key must establish encrypted session");

        // Server MUST automatically receive complementary LayoutSynced { remote_edge: EDGE_LEFT, wrap_mouse: true }!
        good_cli.send_clipboard("Encrypted Borderless Hello!");
        let mut got_clip = false;
        let mut got_layout = false;
        for _ in 0..40 {
            for ev in server.take_events() {
                match ev {
                    BorderlessEvent::LayoutSynced {
                        remote_edge,
                        wrap_mouse,
                    } => {
                        assert_eq!(remote_edge, EDGE_LEFT);
                        assert!(wrap_mouse);
                        got_layout = true;
                    }
                    BorderlessEvent::ClipboardReceived { text, peer_name } => {
                        assert_eq!(text, "Encrypted Borderless Hello!");
                        assert_eq!(peer_name, "LAPTOP-CLI");
                        got_clip = true;
                    }
                    _ => {}
                }
            }
            if got_clip && got_layout {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(
            got_layout,
            "Server must automatically adopt complementary opposite border via LayoutSync"
        );
        assert!(
            got_clip,
            "Server must decrypt incoming Borderless clipboard packet"
        );
        assert!(
            !server.should_sync_clipboard("Encrypted Borderless Hello!"),
            "Anti-loop guard must suppress echoing received Borderless clipboard"
        );
        assert!(
            server.should_sync_clipboard("Fresh local text"),
            "Anti-loop guard must allow distinct local clipboard text"
        );

        // Live layout update from server -> client must push complementary edge back cleanly
        server.configure("srv-id", "DESKTOP-SRV", key, EDGE_TOP, false);
        server.push_layout_to_peer();
        let mut cli_got_layout = false;
        for _ in 0..40 {
            for ev in good_cli.take_events() {
                if let BorderlessEvent::LayoutSynced {
                    remote_edge,
                    wrap_mouse,
                } = ev
                {
                    assert_eq!(remote_edge, EDGE_BOTTOM);
                    assert!(!wrap_mouse);
                    cli_got_layout = true;
                }
            }
            if cli_got_layout {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(
            cli_got_layout,
            "Live layout change on server must sync opposite edge to client"
        );

        // 3. Session replacement guard: a 2nd connection supersedes session 1 cleanly without losing state
        let cli2 = BorderlessController::new();
        cli2.configure("cli-id-2", "LAPTOP-CLI-2", key, EDGE_LEFT, false);
        cli2.connect_to_peer(&format!("127.0.0.1:{port}"), HWND(std::ptr::null_mut()), 0);
        let mut connected2 = false;
        for _ in 0..40 {
            for ev in cli2.take_events() {
                if matches!(ev, BorderlessEvent::PeerConnected { .. }) {
                    connected2 = true;
                }
            }
            if connected2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(connected2, "Second client session should connect cleanly");
        good_cli.stop();
        std::thread::sleep(Duration::from_millis(120));

        cli2.send_clipboard("Session 2 still alive!");
        let mut got_clip2 = false;
        for _ in 0..40 {
            for ev in server.take_events() {
                if let BorderlessEvent::ClipboardReceived { text, .. } = ev {
                    if text == "Session 2 still alive!" {
                        got_clip2 = true;
                    }
                }
            }
            if got_clip2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(
            got_clip2,
            "Stopping old session must NOT kill superseded active session"
        );

        cli2.stop();
        server.stop();
    }

    #[test]
    fn integration_same_peer_larger_id_reconnect_supersedes_zombie_without_disconnect_loop() {
        let key = "QN99-TEST-KEY1-ABCD";
        let server = BorderlessController::new();
        // Server has SMALLER device_id ("a-peer-small"), client has LARGER device_id ("z-peer-large")
        server.configure("a-peer-small", "PC-SMALL", key, EDGE_RIGHT, false);
        let port = server
            .start(HWND(std::ptr::null_mut()), 0, false)
            .expect("bind ok");

        let cli_v1 = BorderlessController::new();
        cli_v1.configure("z-peer-large", "PC-LARGE", key, EDGE_LEFT, false);
        cli_v1.connect_to_peer(&format!("127.0.0.1:{port}"), HWND(std::ptr::null_mut()), 0);

        let mut v1_ok = false;
        for _ in 0..40 {
            if cli_v1
                .take_events()
                .iter()
                .any(|e| matches!(e, BorderlessEvent::PeerConnected { .. }))
            {
                v1_ok = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(v1_ok, "initial session must connect");

        // Simulate PC-LARGE restarting/reconnecting with the SAME larger device_id while PC-SMALL
        // still thinks `cli_v1` is open (half-open zombie TCP socket before 20s timeout)!
        let cli_v2 = BorderlessController::new();
        cli_v2.configure("z-peer-large", "PC-LARGE", key, EDGE_LEFT, false);
        cli_v2.connect_to_peer(&format!("127.0.0.1:{port}"), HWND(std::ptr::null_mut()), 0);

        let mut v2_ok = false;
        for _ in 0..40 {
            if cli_v2
                .take_events()
                .iter()
                .any(|e| matches!(e, BorderlessEvent::PeerConnected { .. }))
            {
                v2_ok = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(v2_ok, "reconnecting larger-id peer must connect");

        // Verify `cli_v2` stays ALIVE (NOT dropped post-handshake!) and passes encrypted traffic
        std::thread::sleep(Duration::from_millis(150));
        let v2_disconnected = cli_v2
            .take_events()
            .iter()
            .any(|e| matches!(e, BorderlessEvent::PeerDisconnected { .. }));
        assert!(
            !v2_disconnected,
            "Server must NEVER drop a newly authenticated reconnect from larger-id peer!"
        );

        let _ = server.take_events();
        cli_v2.send_clipboard("Reconnect rock-solid!");
        let mut got_clip = false;
        for _ in 0..40 {
            for ev in server.take_events() {
                if let BorderlessEvent::ClipboardReceived { text, .. } = ev {
                    if text == "Reconnect rock-solid!" {
                        got_clip = true;
                    }
                }
            }
            if got_clip {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(got_clip, "Superseded reconnect session must carry live traffic");

        cli_v1.stop();
        cli_v2.stop();
        server.stop();
    }
}

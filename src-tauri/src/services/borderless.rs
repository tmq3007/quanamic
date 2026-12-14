// Quanamic — Borderless KVM (Mouse & Keyboard Without Borders)
//
// Standalone, zero-dependency pure-Rust implementation inspired by Microsoft PowerToys Mouse Without Borders:
// - 0.00% idle CPU & ZERO Win32 hooks installed when disabled.
// - Dedicated Win32 low-level hook thread (`WH_MOUSE_LL` + `WH_KEYBOARD_LL`) with lock-free bounded channel
//   so network I/O NEVER stalls Windows' 300ms LowLevelHooksTimeout.
// - Pure-Rust SHA-256 + HMAC-SHA256 challenge-response handshake & authenticated CTR stream encryption
//   (Security Key is NEVER transmitted over the LAN; keystrokes/passwords stay encrypted end-to-end).
// - Guaranteed anti-lockout escape hotkeys (`Ctrl + Alt + Home` or `Ctrl + Alt + Esc`) + automatic
//   `ReleaseAllKeys` on every transition or disconnect so modifier keys NEVER get stuck.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL,
    MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_HOME,
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, PeekMessageW,
    PostMessageW, PostThreadMessageW, SetCursorPos, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, SM_CXSCREEN,
    SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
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

const MAGIC_CHALLENGE: &[u8; 4] = b"QBL1";
const MAX_FRAME_LEN: usize = 32 * 1024;
const HEARTBEAT_INTERVAL_MS: u64 = 1500;
const PEER_TTL_MS: u64 = 15_000;
const EDGE_COOLDOWN_MS: u64 = 260;
const CLIP_LOOP_WINDOW_MS: u64 = 4_000;
const PARK_SETTLE_MAX_MS: u64 = 120;
const PARK_JUMP_THRESHOLD_PX: i32 = 220;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorderlessPeer {
    pub device_id: String,
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub connected: bool,
    pub manual: bool,
    pub last_seen_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BorderlessEvent {
    PeersUpdated(Vec<BorderlessPeer>),
    PeerConnected {
        peer_name: String,
        peer_ip: String,
    },
    PeerDisconnected {
        peer_name: String,
        reason: String,
    },
    ControlChanged {
        remote_peer_name: Option<String>,
    },
    ClipboardReceived {
        text: String,
        peer_name: String,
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
        let norm_key = security_key.trim().to_ascii_uppercase();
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
        let seq = self.tx_seq;
        self.tx_seq = self.tx_seq.wrapping_add(1);
        let mut ct = plaintext.to_vec();
        Self::keystream_xor(&self.tx_enc_key, seq, &mut ct);
        let tag = Self::frame_tag(&self.tx_mac_key, seq, &ct);
        let mut out = Vec::with_capacity(2 + 8 + ct.len() + 8);
        out.extend_from_slice(&(ct.len() as u16).to_le_bytes());
        out.extend_from_slice(&seq.to_le_bytes());
        out.extend_from_slice(&ct);
        out.extend_from_slice(&tag);
        out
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
    nonce: [u8; 16],
    proof: [u8; 32],
}

fn compute_auth_proof(key: &str, label: &[u8], n1: &[u8; 16], n2: &[u8; 16]) -> [u8; 32] {
    let norm_key = key.trim().to_ascii_uppercase();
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
) -> Result<(String, String, SessionCipher), String> {
    let server_nonce = generate_nonce_16();
    let challenge = HandshakeHello {
        id: my_id.to_string(),
        name: my_name.to_string(),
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

    let server_proof = compute_auth_proof(
        security_key,
        b"server-auth",
        &client_hello.nonce,
        &server_nonce,
    );
    let ok = HandshakeHello {
        id: my_id.to_string(),
        name: my_name.to_string(),
        nonce: server_nonce,
        proof: server_proof,
    };
    let ok_bytes = serde_json::to_vec(&ok).map_err(|_| "Encode ok".to_string())?;
    write_len_prefixed(stream, &ok_bytes).map_err(|e| format!("Write ok: {e}"))?;

    let cipher = SessionCipher::derive(security_key, &client_hello.nonce, &server_nonce, true);
    Ok((
        client_hello.id,
        crate::services::airclip::sanitize_peer_name(&client_hello.name),
        cipher,
    ))
}

fn handshake_as_client(
    stream: &mut TcpStream,
    security_key: &str,
    my_id: &str,
    my_name: &str,
) -> Result<(String, String, SessionCipher), String> {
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
    Ok((
        server_hello.id,
        crate::services::airclip::sanitize_peer_name(&server_hello.name),
        cipher,
    ))
}

// ============================================================================
// 3. WIN32 LOW-LEVEL INPUT HOOK BRIDGE & SENDINPUT SYNTHESIS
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

struct HookRuntime {
    capturing_remote: AtomicBool,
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
    last_transition_ms: Mutex<u64>,
    tx: Mutex<Option<SyncSender<WirePacket>>>,
    on_control_change: Mutex<Option<Box<dyn Fn(bool) + Send + Sync>>>,
}

static HOOK_RT: OnceLock<Arc<HookRuntime>> = OnceLock::new();

fn hook_rt() -> &'static Arc<HookRuntime> {
    HOOK_RT.get_or_init(|| {
        Arc::new(HookRuntime {
            capturing_remote: AtomicBool::new(false),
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
            last_transition_ms: Mutex::new(0),
            tx: Mutex::new(None),
            on_control_change: Mutex::new(None),
        })
    })
}

fn virtual_screen_bounds() -> (i32, i32, i32, i32) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(640);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(480);
        (vx, vy, vw, vh)
    }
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

fn primary_screen_center() -> (i32, i32) {
    unsafe {
        let pw = GetSystemMetrics(SM_CXSCREEN).max(640);
        let ph = GetSystemMetrics(SM_CYSCREEN).max(480);
        (pw / 2, ph / 2)
    }
}

fn transition_to_remote(edge: u8, norm_pos: u16) {
    let rt = hook_rt();
    // Always park on the PRIMARY monitor center (guaranteed valid monitor space even on L-shaped multi-monitor!)
    let (target_x, target_y) = primary_screen_center();
    let set_ok = unsafe { SetCursorPos(target_x, target_y).is_ok() };
    let mut actual = POINT {
        x: target_x,
        y: target_y,
    };
    let got_pos = unsafe { GetCursorPos(&mut actual).is_ok() };
    // If UIPI (e.g. elevated Admin foreground window) blocked SetCursorPos and cursor is still stuck near border,
    // abort safely instead of entering a broken teleporting capture state.
    if !set_ok && (!got_pos || (actual.x - target_x).abs() > 160 || (actual.y - target_y).abs() > 160) {
        return;
    }
    let px = if got_pos { actual.x } else { target_x };
    let py = if got_pos { actual.y } else { target_y };

    let now = now_ms();
    rt.park_x.store(px, Ordering::Release);
    rt.park_y.store(py, Ordering::Release);
    rt.park_armed_ms.store(now, Ordering::Release);
    rt.awaiting_park_settle.store(true, Ordering::Release);
    rt.remote_pressed_mods.store(0, Ordering::Release);
    rt.capturing_remote.store(true, Ordering::Release);
    if let Ok(mut t) = rt.last_transition_ms.try_lock() {
        *t = now;
    }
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
    rt.tracked_mods.store(0, Ordering::Release);
    rt.remote_pressed_mods.store(0, Ordering::Release);
    let was = rt.capturing_remote.swap(false, Ordering::AcqRel);
    if let Ok(mut t) = rt.last_transition_ms.try_lock() {
        *t = now_ms();
    }
    if was {
        push_wire_nonblocking(WirePacket::ReleaseAllKeys);
        let (vx, vy, vw, vh) = virtual_screen_bounds();
        if let Some((edge, norm)) = return_edge {
            let f = (norm as f32) / 65535.0;
            let (nx, ny) = match edge {
                EDGE_LEFT => (vx + 6, vy + (f * (vh - 12) as f32) as i32 + 6),
                EDGE_RIGHT => (vx + vw - 7, vy + (f * (vh - 12) as f32) as i32 + 6),
                EDGE_TOP => (vx + (f * (vw - 12) as f32) as i32 + 6, vy + 6),
                _ => (vx + (f * (vw - 12) as f32) as i32 + 6, vy + vh - 7),
            };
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
    park_x: i32,
    park_y: i32,
    awaiting_settle: &AtomicBool,
    armed_ms: u64,
    now: u64,
) -> Option<(i16, i16)> {
    let raw_dx = pt_x - park_x;
    let raw_dy = pt_y - park_y;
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
        // Local mode: check if cursor pushed into the configured screen border toward connected peer
        if msg == WM_MOUSEMOVE && rt.peer_connected.load(Ordering::Acquire) {
            let in_cooldown = rt
                .last_transition_ms
                .try_lock()
                .map(|t| now_ms().saturating_sub(*t) < EDGE_COOLDOWN_MS)
                .unwrap_or(false);
            if !in_cooldown {
                let (vx, vy, vw, vh) = virtual_screen_bounds();
                let edge = rt.remote_edge.load(Ordering::Acquire);
                let wrap = rt.wrap_mouse.load(Ordering::Acquire);
                let hit = match edge {
                    EDGE_RIGHT => info.pt.x >= vx + vw - 1 || (wrap && info.pt.x <= vx),
                    EDGE_LEFT => info.pt.x <= vx || (wrap && info.pt.x >= vx + vw - 1),
                    EDGE_TOP => info.pt.y <= vy || (wrap && info.pt.y >= vy + vh - 1),
                    _ => info.pt.y >= vy + vh - 1 || (wrap && info.pt.y <= vy),
                };
                if hit {
                    let eff_edge = if wrap {
                        if info.pt.x >= vx + vw - 1 {
                            EDGE_RIGHT
                        } else if info.pt.x <= vx {
                            EDGE_LEFT
                        } else if info.pt.y <= vy {
                            EDGE_TOP
                        } else {
                            EDGE_BOTTOM
                        }
                    } else {
                        edge
                    };
                    let norm = match eff_edge {
                        EDGE_LEFT | EDGE_RIGHT => {
                            let f = ((info.pt.y - vy) as f32 / vh.max(1) as f32).clamp(0.0, 1.0);
                            (f * 65535.0) as u16
                        }
                        _ => {
                            let f = ((info.pt.x - vx) as f32 / vw.max(1) as f32).clamp(0.0, 1.0);
                            (f * 65535.0) as u16
                        }
                    };
                    transition_to_remote(eff_edge, norm);
                    return LRESULT(1);
                }
            }
        }
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }

    // Remote capture mode: forward relative deltas & button/wheel events, swallow local action!
    match msg {
        WM_MOUSEMOVE => {
            let px = rt.park_x.load(Ordering::Acquire);
            let py = rt.park_y.load(Ordering::Acquire);
            let armed = rt.park_armed_ms.load(Ordering::Acquire);
            if let Some((dx, dy)) = filter_parked_mouse_delta(
                info.pt.x,
                info.pt.y,
                px,
                py,
                &rt.awaiting_park_settle,
                armed,
                now_ms(),
            ) {
                push_wire_nonblocking(WirePacket::MouseMoveRel { dx, dy });
            }
            return LRESULT(1);
        }
        WM_LBUTTONDOWN => {
            push_wire_nonblocking(WirePacket::MouseButton { btn: 0, down: true });
            return LRESULT(1);
        }
        WM_LBUTTONUP => {
            push_wire_nonblocking(WirePacket::MouseButton { btn: 0, down: false });
            return LRESULT(1);
        }
        WM_RBUTTONDOWN => {
            push_wire_nonblocking(WirePacket::MouseButton { btn: 1, down: true });
            return LRESULT(1);
        }
        WM_RBUTTONUP => {
            push_wire_nonblocking(WirePacket::MouseButton { btn: 1, down: false });
            return LRESULT(1);
        }
        WM_MBUTTONDOWN => {
            push_wire_nonblocking(WirePacket::MouseButton { btn: 2, down: true });
            return LRESULT(1);
        }
        WM_MBUTTONUP => {
            push_wire_nonblocking(WirePacket::MouseButton { btn: 2, down: false });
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

/// Applies an incoming `WirePacket` locally via Win32 `SendInput`, returning `Some((return_edge, norm_pos))`
/// when the synthesized remote cursor crosses back over the return border toward the host PC.
fn inject_wire_packet(
    pkt: &WirePacket,
    held_keys: &mut HashSet<(u16, u16, bool)>,
    return_edge_side: &mut Option<u8>,
) -> Option<(u8, u16)> {
    match pkt {
        WirePacket::EnterEdge {
            from_edge,
            norm_pos,
        } => {
            *return_edge_side = Some(*from_edge);
            let (vx, vy, vw, vh) = virtual_screen_bounds();
            let f = (*norm_pos as f32) / 65535.0;
            let (x, y) = match *from_edge {
                EDGE_LEFT => (vx + 6, vy + (f * (vh - 12) as f32) as i32 + 6),
                EDGE_RIGHT => (vx + vw - 7, vy + (f * (vh - 12) as f32) as i32 + 6),
                EDGE_TOP => (vx + (f * (vw - 12) as f32) as i32 + 6, vy + 6),
                _ => (vx + (f * (vw - 12) as f32) as i32 + 6, vy + vh - 7),
            };
            unsafe {
                let _ = SetCursorPos(x, y);
            }
            None
        }
        WirePacket::MouseMoveRel { dx, dy } => {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: *dx as i32,
                        dy: *dy as i32,
                        mouseData: 0,
                        dwFlags: MOUSEEVENTF_MOVE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            unsafe {
                SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
            // Check if cursor pushed back into the return border!
            if let Some(ret_edge) = *return_edge_side {
                let mut pt = POINT::default();
                if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                    let (vx, vy, vw, vh) = virtual_screen_bounds();
                    let hit = match ret_edge {
                        EDGE_LEFT => pt.x <= vx && *dx < 0,
                        EDGE_RIGHT => pt.x >= vx + vw - 1 && *dx > 0,
                        EDGE_TOP => pt.y <= vy && *dy < 0,
                        _ => pt.y >= vy + vh - 1 && *dy > 0,
                    };
                    if hit {
                        let norm = match ret_edge {
                            EDGE_LEFT | EDGE_RIGHT => {
                                let f = ((pt.y - vy) as f32 / vh.max(1) as f32).clamp(0.0, 1.0);
                                (f * 65535.0) as u16
                            }
                            _ => {
                                let f = ((pt.x - vx) as f32 / vw.max(1) as f32).clamp(0.0, 1.0);
                                (f * 65535.0) as u16
                            }
                        };
                        *return_edge_side = None;
                        return Some((opposite_edge(ret_edge), norm));
                    }
                }
            }
            None
        }
        WirePacket::MouseButton { btn, down } => {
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
                held_keys.remove(&(*vk, *scan, is_ext));
            } else {
                held_keys.insert((*vk, *scan, is_ext));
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
            release_held_keys_locally(held_keys);
            None
        }
        _ => None,
    }
}

fn release_held_keys_locally(held_keys: &mut HashSet<(u16, u16, bool)>) {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(held_keys.len() + 8);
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
    // Also guarantee all standard modifiers are released (with proper extended flags for Right/Win keys)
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
// 4. BORDERLESS CONTROLLER (LIFECYCLE, DISCOVERY, TCP SESSION)
// ============================================================================

#[derive(Serialize, Deserialize)]
struct BorderlessBeacon {
    q: String,
    t: String, // "probe" | "here"
    v: u8,
    id: String,
    name: String,
    port: u16,
}

struct BorderlessShared {
    running: Arc<AtomicBool>,
    gen_running: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    tcp_port: Arc<AtomicU16>,
    udp_port: Arc<AtomicU16>,
    hook_tid: Arc<AtomicU32>,
    device_id: Arc<Mutex<String>>,
    device_name: Arc<Mutex<String>>,
    security_key: Arc<Mutex<String>>,
    peers: Arc<Mutex<Vec<BorderlessPeer>>>,
    events: Arc<Mutex<Vec<BorderlessEvent>>>,
    active_peer_name: Arc<Mutex<Option<String>>>,
    active_peer_id: Arc<Mutex<Option<String>>>,
    session_tx: Arc<Mutex<Option<SyncSender<WirePacket>>>>,
    session_lock: Arc<Mutex<()>>,
    active_session_id: Arc<AtomicU64>,
    session_stop: Arc<AtomicBool>,
    last_received_clip: Arc<Mutex<(u64, u64)>>,
}

impl Clone for BorderlessShared {
    fn clone(&self) -> Self {
        Self {
            running: self.running.clone(),
            gen_running: self.gen_running.clone(),
            tcp_port: self.tcp_port.clone(),
            udp_port: self.udp_port.clone(),
            hook_tid: self.hook_tid.clone(),
            device_id: self.device_id.clone(),
            device_name: self.device_name.clone(),
            security_key: self.security_key.clone(),
            peers: self.peers.clone(),
            events: self.events.clone(),
            active_peer_name: self.active_peer_name.clone(),
            active_peer_id: self.active_peer_id.clone(),
            session_tx: self.session_tx.clone(),
            session_lock: self.session_lock.clone(),
            active_session_id: self.active_session_id.clone(),
            session_stop: self.session_stop.clone(),
            last_received_clip: self.last_received_clip.clone(),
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
                device_id: Arc::new(Mutex::new(crate::services::airclip::generate_device_id())),
                device_name: Arc::new(Mutex::new(crate::services::airclip::default_device_name())),
                security_key: Arc::new(Mutex::new(generate_security_key())),
                peers: Arc::new(Mutex::new(Vec::new())),
                events: Arc::new(Mutex::new(Vec::new())),
                active_peer_name: Arc::new(Mutex::new(None)),
                active_peer_id: Arc::new(Mutex::new(None)),
                session_tx: Arc::new(Mutex::new(None)),
                session_lock: Arc::new(Mutex::new(())),
                active_session_id: Arc::new(AtomicU64::new(0)),
                session_stop: Arc::new(AtomicBool::new(false)),
                last_received_clip: Arc::new(Mutex::new((0, 0))),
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
        if let Ok(mut g) = self.shared.security_key.lock() {
            let clean = security_key.trim().to_ascii_uppercase();
            if !clean.is_empty() {
                *g = clean;
            }
        }
        let rt = hook_rt();
        rt.remote_edge.store(remote_edge, Ordering::Release);
        rt.wrap_mouse.store(wrap_mouse, Ordering::Release);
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

    /// Starts Borderless KVM server, UDP discovery, and dedicated Win32 input hook thread.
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
        // Wire control-change callback for HUD updates
        {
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
                .stack_size(256 * 1024)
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
                                        st_s,
                                        HWND(hwnd_raw as *mut _),
                                        wm_notify,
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

        // 2. UDP Discovery Thread (0% idle CPU via kernel-blocked recv_from)
        {
            let st = self.shared.clone();
            let gen_udp = gen_run.clone();
            if let Ok(sock) = UdpSocket::bind(("0.0.0.0", BORDERLESS_UDP_PORT))
                .or_else(|_| UdpSocket::bind(("0.0.0.0", 0)))
            {
                let uport = sock.local_addr().map(|a| a.port()).unwrap_or(0);
                st.udp_port.store(uport, Ordering::Release);
                let _ = sock.set_broadcast(true);
                let _ = sock.join_multicast_v4(&BORDERLESS_MCAST, &Ipv4Addr::UNSPECIFIED);

                let _ = std::thread::Builder::new()
                    .name("quanamic-borderless-udp".into())
                    .stack_size(256 * 1024)
                    .spawn(move || {
                        let mut buf = [0u8; 512];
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
                            let Ok(pkt) = serde_json::from_slice::<BorderlessBeacon>(&buf[..n]) else {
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
                            if pkt.port > 0 {
                                let changed = upsert_borderless_peer(
                                    &st.peers,
                                    BorderlessPeer {
                                        device_id: pkt.id.clone(),
                                        name: crate::services::airclip::sanitize_peer_name(&pkt.name),
                                        ip: src_ip,
                                        port: pkt.port,
                                        connected: false,
                                        manual: false,
                                        last_seen_ms: now_ms(),
                                    },
                                );
                                if changed {
                                    let snap = st.peers.lock().map(|g| g.clone()).unwrap_or_default();
                                    push_borderless_event(
                                        &st.events,
                                        BorderlessEvent::PeersUpdated(snap),
                                        HWND(hwnd_raw as *mut _),
                                        wm_notify,
                                    );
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

        // 3. Dedicated Win32 Low-Level Input Hook Thread (skipped in headless unit tests)
        if install_hooks {
            let st = self.shared.clone();
            let gen_hook = gen_run;
            let _ = std::thread::Builder::new()
                .name("quanamic-borderless-hooks".into())
                .stack_size(256 * 1024)
                .spawn(move || unsafe {
                    let mut msg = MSG::default();
                    // Force Win32 message queue creation BEFORE publishing hook_tid so PostThreadMessageW(WM_QUIT) never races!
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    let tid = GetCurrentThreadId();
                    st.hook_tid.store(tid, Ordering::Release);
                    if !gen_hook.load(Ordering::Acquire) {
                        let _ = st.hook_tid.compare_exchange(tid, 0, Ordering::AcqRel, Ordering::Acquire);
                        return;
                    }
                    let mh = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0).ok();
                    let kh = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kbd_hook_proc), None, 0).ok();
                    while gen_hook.load(Ordering::Acquire) {
                        let r = GetMessageW(&mut msg, None, 0, 0).0;
                        if r <= 0 {
                            break;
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

        self.probe_peers();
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
        }
        if let Ok(mut g) = self.shared.gen_running.lock() {
            if let Some(prev) = g.take() {
                prev.store(false, Ordering::Release);
            }
        }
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
        let my_id = self.shared.device_id.lock().map(|g| g.clone()).unwrap_or_default();
        let my_name = self
            .shared
            .device_name
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "Windows-PC".to_string());
        let port = self.shared.tcp_port.load(Ordering::Acquire);
        let pkt = BorderlessBeacon {
            q: "borderless".to_string(),
            t: "probe".to_string(),
            v: 1,
            id: my_id,
            name: my_name,
            port,
        };
        let Ok(bytes) = serde_json::to_vec(&pkt) else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("quanamic-borderless-probe".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
                    return;
                };
                let _ = sock.set_broadcast(true);
                let _ = sock.send_to(&bytes, ("255.255.255.255", BORDERLESS_UDP_PORT));
                let _ = sock.send_to(&bytes, (BORDERLESS_MCAST, BORDERLESS_UDP_PORT));
                if let Some(ip) = crate::services::airclip::detect_local_ipv4() {
                    if let Ok(v4) = ip.parse::<Ipv4Addr>() {
                        let o = v4.octets();
                        let _ = sock.send_to(
                            &bytes,
                            (Ipv4Addr::new(o[0], o[1], o[2], 255), BORDERLESS_UDP_PORT),
                        );
                    }
                }
            });
    }

    /// Connects to a remote Borderless peer by `IP` or `IP:Port`.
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
        self.shared.session_stop.store(false, Ordering::Release);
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
                            st,
                            HWND(hwnd_raw as *mut _),
                            wm_notify,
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

fn run_session_loop(
    mut stream: TcpStream,
    peer_ip: String,
    peer_port: u16,
    as_server: bool,
    st: BorderlessShared,
    hwnd: HWND,
    wm_notify: u32,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let key = st.security_key.lock().map(|g| g.clone()).unwrap_or_default();
    let my_id = st.device_id.lock().map(|g| g.clone()).unwrap_or_default();
    let my_name = st
        .device_name
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "Windows-PC".to_string());

    let hs = if as_server {
        handshake_as_server(&mut stream, &key, &my_id, &my_name)
    } else {
        handshake_as_client(&mut stream, &key, &my_id, &my_name)
    };
    let (peer_id, peer_name, cipher) = match hs {
        Ok(v) => v,
        Err(msg) => {
            push_borderless_event(
                &st.events,
                BorderlessEvent::Error { message: msg },
                hwnd,
                wm_notify,
            );
            return;
        }
    };

    let Ok(mut write_stream) = stream.try_clone() else {
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));

    let (tx, rx) = mpsc::sync_channel::<WirePacket>(512);
    let (my_sid, my_hook_sid) = {
        let Ok(_act_guard) = st.session_lock.lock() else {
            return;
        };
        if st.session_stop.load(Ordering::Acquire) || (as_server && !st.running.load(Ordering::Acquire)) {
            return;
        }
        // Simultaneous-connect glare tie-breaker: if already connected to the SAME peer_id,
        // deterministically keep the socket initiated by the lexicographically smaller device_id.
        let same_peer_live = st
            .active_peer_id
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .map(|aid| aid == peer_id)
            .unwrap_or(false)
            && st.session_tx.lock().map(|g| g.is_some()).unwrap_or(false);
        if same_peer_live {
            let keep_server = my_id > peer_id;
            if as_server != keep_server {
                return;
            }
        }

        let sid = st.active_session_id.fetch_add(1, Ordering::AcqRel) + 1;
        let hsid = hook_rt().hook_session_id.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut g) = st.session_tx.lock() {
            *g = Some(tx.clone());
        }
        if let Ok(mut g) = hook_rt().tx.lock() {
            *g = Some(tx.clone());
        }
        hook_rt().peer_connected.store(true, Ordering::Release);
        if let Ok(mut g) = st.active_peer_name.lock() {
            *g = Some(peer_name.clone());
        }
        if let Ok(mut g) = st.active_peer_id.lock() {
            *g = Some(peer_id.clone());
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
                port: peer_port,
                connected: true,
                manual: !as_server,
                last_seen_ms: now_ms(),
            },
        );
        (sid, hsid)
    };
    let snap = st.peers.lock().map(|g| g.clone()).unwrap_or_default();
    push_borderless_event(&st.events, BorderlessEvent::PeersUpdated(snap), hwnd, wm_notify);
    push_borderless_event(
        &st.events,
        BorderlessEvent::PeerConnected {
            peer_name: peer_name.clone(),
            peer_ip: peer_ip.clone(),
        },
        hwnd,
        wm_notify,
    );

    // Writer thread: seals & flushes packets with TCP_NODELAY + periodic heartbeats
    let sess_alive = Arc::new(AtomicBool::new(true));
    let alive_w = sess_alive.clone();
    let st_w = st.clone();
    let mut tx_cipher = cipher.clone();
    let writer_handle = std::thread::Builder::new()
        .name("quanamic-borderless-tx".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            let mut last_hb = Instant::now();
            while alive_w.load(Ordering::Acquire)
                && !st_w.session_stop.load(Ordering::Acquire)
                && st_w.active_session_id.load(Ordering::Acquire) == my_sid
            {
                match rx.recv_timeout(Duration::from_millis(400)) {
                    Ok(pkt) => {
                        let frame = tx_cipher.seal_frame(&pkt.encode());
                        if write_stream.write_all(&frame).is_err() {
                            break;
                        }
                        last_hb = Instant::now();
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if last_hb.elapsed().as_millis() as u64 >= HEARTBEAT_INTERVAL_MS {
                            let frame = tx_cipher.seal_frame(&WirePacket::Heartbeat.encode());
                            if write_stream.write_all(&frame).is_err() {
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

    // Reader loop: stateful buffered FrameReader decrypts frames and injects via SendInput
    let mut rx_cipher = cipher;
    let mut reader = FrameReader::new();
    let mut held_keys: HashSet<(u16, u16, bool)> = HashSet::new();
    let mut return_edge_side: Option<u8> = None;
    let mut last_rx = Instant::now();

    while sess_alive.load(Ordering::Acquire)
        && !st.session_stop.load(Ordering::Acquire)
        && st.active_session_id.load(Ordering::Acquire) == my_sid
    {
        match reader.poll_frame(&mut stream, &mut rx_cipher) {
            FrameReadStatus::Frame(pt) => {
                last_rx = Instant::now();
                if let Some(pkt) = WirePacket::decode(&pt) {
                    match pkt {
                        WirePacket::ReturnEdge {
                            return_edge,
                            norm_pos,
                        } => {
                            release_remote_to_local(Some((return_edge, norm_pos)));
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
                        WirePacket::Heartbeat => {}
                        other => {
                            if let Some((ret_edge, norm)) =
                                inject_wire_packet(&other, &mut held_keys, &mut return_edge_side)
                            {
                                release_held_keys_locally(&mut held_keys);
                                let _ = tx.try_send(WirePacket::ReturnEdge {
                                    return_edge: ret_edge,
                                    norm_pos: norm,
                                });
                            }
                        }
                    }
                }
            }
            FrameReadStatus::Timeout => {
                if last_rx.elapsed() > Duration::from_secs(6) {
                    break;
                }
            }
            FrameReadStatus::Eof | FrameReadStatus::ProtocolError => break,
        }
    }

    // Fail-safe cleanup: ALWAYS release local held keys; ONLY clear shared session state
    // if a newer session hasn't already superseded this one (serialized via session_lock)!
    sess_alive.store(false, Ordering::Release);
    release_held_keys_locally(&mut held_keys);
    let is_still_current_ctrl = {
        let _act_guard = st.session_lock.lock();
        if hook_rt().hook_session_id.load(Ordering::Acquire) == my_hook_sid {
            release_remote_to_local(None);
            hook_rt().peer_connected.store(false, Ordering::Release);
            if let Ok(mut g) = hook_rt().tx.lock() {
                *g = None;
            }
        }
        let still_ctrl = st.active_session_id.load(Ordering::Acquire) == my_sid;
        if still_ctrl {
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
        let snap = st.peers.lock().map(|g| g.clone()).unwrap_or_default();
        push_borderless_event(&st.events, BorderlessEvent::PeersUpdated(snap), hwnd, wm_notify);
        push_borderless_event(
            &st.events,
            BorderlessEvent::PeerDisconnected {
                peer_name,
                reason: "Disconnected".to_string(),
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
            || ex.connected != incoming.connected;
        ex.name = incoming.name;
        ex.ip = incoming.ip;
        ex.port = incoming.port;
        ex.connected = incoming.connected;
        ex.manual = ex.manual || incoming.manual;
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
    fn unit_session_cipher_seals_opens_and_blocks_tamper_and_replay() {
        let n_cli = [7u8; 16];
        let n_srv = [9u8; 16];
        let mut tx = SessionCipher::derive("QN7K-9M2P-X4V8-R3T6", &n_cli, &n_srv, false);
        let mut rx = SessionCipher::derive("qn7k-9m2p-x4v8-r3t6", &n_cli, &n_srv, true);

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

        // Must decrypt cleanly once on opposite direction (case-insensitive key)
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

        // Split f1 across timeouts, then coalesce tail of f1 + full f2 in one read!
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
        // Stale pre-park edge event (1919 vs park 960 -> +959px) 5ms after transition MUST be dropped
        assert_eq!(
            filter_parked_mouse_delta(1919, 540, 960, 540, &awaiting, armed, armed + 5),
            None
        );
        assert!(awaiting.load(Ordering::Acquire));

        // First real small movement near park center settles and forwards cleanly
        assert_eq!(
            filter_parked_mouse_delta(968, 536, 960, 540, &awaiting, armed, armed + 12),
            Some((8, -4))
        );
        assert!(!awaiting.load(Ordering::Acquire));

        // Subsequent fast flick passes through cleanly once settled
        assert_eq!(
            filter_parked_mouse_delta(1260, 540, 960, 540, &awaiting, armed, armed + 20),
            Some((300, 0))
        );
    }

    #[test]
    fn unit_tracked_mods_emergency_escape_works_when_async_state_is_false() {
        // Simulates real WH_KEYBOARD_LL where swallowed Ctrl & Alt return async_ctrl=false, async_alt=false!
        let mods = AtomicU8::new(0);
        assert!(!update_mod_mask_and_check_escape(&mods, VK_LCONTROL.0, true, false, false, true));
        assert!(!update_mod_mask_and_check_escape(&mods, VK_LMENU.0, true, false, false, true));
        // Pressing Home while both tracked modifiers are held MUST trigger escape even with async=false!
        assert!(update_mod_mask_and_check_escape(&mods, VK_HOME.0, true, false, false, true));
        // Also works with Esc
        assert!(update_mod_mask_and_check_escape(&mods, VK_ESCAPE.0, true, false, false, true));
        // Releasing Alt must prevent escape
        assert!(!update_mod_mask_and_check_escape(&mods, VK_LMENU.0, false, false, false, true));
        assert!(!update_mod_mask_and_check_escape(&mods, VK_HOME.0, true, false, false, true));
    }

    #[test]
    fn unit_frame_reader_accepts_max_32kib_coalesced_frame() {
        let n_cli = [11u8; 16];
        let n_srv = [22u8; 16];
        let mut cli = SessionCipher::derive("MAX-FRAME-KEY", &n_cli, &n_srv, false);
        let mut srv = SessionCipher::derive("MAX-FRAME-KEY", &n_cli, &n_srv, true);

        let huge_text = "A".repeat(MAX_FRAME_LEN - 4);
        let f1 = cli.seal_frame(&WirePacket::ClipboardSync { text: huge_text.clone() }.encode());
        let f2 = cli.seal_frame(&WirePacket::Heartbeat.encode());
        let mut combined = f1;
        combined.extend_from_slice(&f2);

        let mut cursor = std::io::Cursor::new(combined);
        let mut fr = FrameReader::new();
        let FrameReadStatus::Frame(pt1) = fr.poll_frame(&mut cursor, &mut srv) else {
            panic!("max-size coalesced clipboard frame must NOT trigger ProtocolError");
        };
        assert_eq!(WirePacket::decode(&pt1), Some(WirePacket::ClipboardSync { text: huge_text }));
        let FrameReadStatus::Frame(pt2) = fr.poll_frame(&mut cursor, &mut srv) else {
            panic!("coalesced heartbeat after max frame must decode cleanly");
        };
        assert_eq!(WirePacket::decode(&pt2), Some(WirePacket::Heartbeat));
    }

    #[test]
    fn unit_csprng_nonces_and_keys_are_unique() {
        let n1 = generate_nonce_16();
        let n2 = generate_nonce_16();
        assert_ne!(n1, n2, "CSPRNG nonces must never repeat on rapid consecutive calls");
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
    fn integration_borderless_authenticated_handshake_and_clipboard() {
        let key = "TEST-KEY1-2345-6789";
        let server = BorderlessController::new();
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

        // 2. Correct key must connect & deliver encrypted clipboard frame
        let good_cli = BorderlessController::new();
        good_cli.configure("cli-id", "LAPTOP-CLI", key, EDGE_LEFT, false);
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

        good_cli.send_clipboard("Encrypted Borderless Hello!");
        let mut got_clip = false;
        for _ in 0..40 {
            for ev in server.take_events() {
                if let BorderlessEvent::ClipboardReceived { text, peer_name } = ev {
                    assert_eq!(text, "Encrypted Borderless Hello!");
                    assert_eq!(peer_name, "LAPTOP-CLI");
                    got_clip = true;
                }
            }
            if got_clip {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(got_clip, "Server must decrypt incoming Borderless clipboard packet");
        assert!(
            !server.should_sync_clipboard("Encrypted Borderless Hello!"),
            "Anti-loop guard must suppress echoing received Borderless clipboard"
        );
        assert!(
            server.should_sync_clipboard("Fresh local text"),
            "Anti-loop guard must allow distinct local clipboard text"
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
        // Stop old session 1 -> MUST NOT wipe session 2 on server!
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
        assert!(got_clip2, "Stopping old session must NOT kill superseded active session");

        cli2.stop();
        server.stop();
    }
}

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
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU16, AtomicU32, AtomicU8, Ordering};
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
    CallNextHookEx, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, PostMessageW,
    PostThreadMessageW, SetCursorPos, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    WM_XBUTTONDOWN, WM_XBUTTONUP,
};

pub const BORDERLESS_TCP_PORT: u16 = 47831;
pub const BORDERLESS_UDP_PORT: u16 = 47832;
const BORDERLESS_MCAST: Ipv4Addr = Ipv4Addr::new(239, 255, 47, 83);

const MAGIC_CHALLENGE: &[u8; 4] = b"QBL1";
const MAX_FRAME_LEN: usize = 32 * 1024;
const HEARTBEAT_INTERVAL_MS: u64 = 1500;
const PEER_TTL_MS: u64 = 15_000;
const EDGE_COOLDOWN_MS: u64 = 260;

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
    enc_key: [u8; 32],
    mac_key: [u8; 32],
    tx_seq: u64,
    rx_seq: u64,
}

impl SessionCipher {
    pub fn derive(security_key: &str, client_nonce: &[u8; 16], server_nonce: &[u8; 16]) -> Self {
        let norm_key = security_key.trim().to_ascii_uppercase();
        let mut seed_enc = Vec::with_capacity(3 + 32);
        seed_enc.extend_from_slice(b"enc");
        seed_enc.extend_from_slice(client_nonce);
        seed_enc.extend_from_slice(server_nonce);

        let mut seed_mac = Vec::with_capacity(3 + 32);
        seed_mac.extend_from_slice(b"mac");
        seed_mac.extend_from_slice(client_nonce);
        seed_mac.extend_from_slice(server_nonce);

        let key_bytes = norm_key.as_bytes();
        Self {
            enc_key: hmac_sha256(key_bytes, &seed_enc),
            mac_key: hmac_sha256(key_bytes, &seed_mac),
            tx_seq: 1,
            rx_seq: 0,
        }
    }

    fn keystream_xor(&self, seq: u64, data: &mut [u8]) {
        let mut blk: u32 = 0;
        let mut offset = 0usize;
        while offset < data.len() {
            let mut ctr = [0u8; 44];
            ctr[..32].copy_from_slice(&self.enc_key);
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

    fn frame_tag(&self, seq: u64, ciphertext: &[u8]) -> [u8; 8] {
        let mut m = Vec::with_capacity(8 + ciphertext.len());
        m.extend_from_slice(&seq.to_le_bytes());
        m.extend_from_slice(ciphertext);
        let full = hmac_sha256(&self.mac_key, &m);
        let mut tag = [0u8; 8];
        tag.copy_from_slice(&full[..8]);
        tag
    }

    pub fn seal_frame(&mut self, plaintext: &[u8]) -> Vec<u8> {
        let seq = self.tx_seq;
        self.tx_seq = self.tx_seq.wrapping_add(1);
        let mut ct = plaintext.to_vec();
        self.keystream_xor(seq, &mut ct);
        let tag = self.frame_tag(seq, &ct);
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
        let expected = self.frame_tag(seq, ciphertext);
        if !ct_eq(&expected, tag) {
            return None;
        }
        self.rx_seq = seq;
        let mut pt = ciphertext.to_vec();
        self.keystream_xor(seq, &mut pt);
        Some(pt)
    }
}

fn read_encrypted_frame(stream: &mut TcpStream, cipher: &mut SessionCipher) -> std::io::Result<Option<Vec<u8>>> {
    let mut hdr = [0u8; 10];
    if let Err(e) = stream.read_exact(&mut hdr) {
        return Err(e);
    }
    let len = u16::from_le_bytes([hdr[0], hdr[1]]) as usize;
    if len == 0 || len > MAX_FRAME_LEN {
        return Ok(None);
    }
    let seq = u64::from_le_bytes([
        hdr[2], hdr[3], hdr[4], hdr[5], hdr[6], hdr[7], hdr[8], hdr[9],
    ]);
    let mut ct = vec![0u8; len];
    stream.read_exact(&mut ct)?;
    let mut tag = [0u8; 8];
    stream.read_exact(&mut tag)?;
    Ok(cipher.open_frame(seq, &ct, &tag))
}

/// Generates a human-friendly 16-character Security Key (`XXXX-XXXX-XXXX-XXXX`), matching PowerToys MWB UX.
pub fn generate_security_key() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
        ^ ((std::process::id() as u64) << 19);
    let mut raw = [0u8; 16];
    for (i, slot) in raw.iter_mut().enumerate() {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407 ^ i as u64);
        let idx = ((seed >> 24) as usize) % ALPHABET.len();
        *slot = ALPHABET[idx];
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
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id() as u64;
    let mut material = [0u8; 24];
    material[..16].copy_from_slice(&nanos.to_le_bytes());
    material[16..24].copy_from_slice(&pid.to_le_bytes());
    let h = sha256(&material);
    let mut out = [0u8; 16];
    out.copy_from_slice(&h[..16]);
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

    let cipher = SessionCipher::derive(security_key, &client_hello.nonce, &server_nonce);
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

    let cipher = SessionCipher::derive(security_key, &client_nonce, &server_hello.nonce);
    Ok((
        server_hello.id,
        crate::services::airclip::sanitize_peer_name(&server_hello.name),
        cipher,
    ))
}

// ============================================================================
// 3. WIN32 LOW-LEVEL INPUT HOOK BRIDGE & SENDINPUT SYNTHESIS
// ============================================================================

struct HookRuntime {
    capturing_remote: AtomicBool,
    remote_edge: AtomicU8, // EDGE_LEFT | EDGE_RIGHT | EDGE_TOP | EDGE_BOTTOM
    wrap_mouse: AtomicBool,
    peer_connected: AtomicBool,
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
            remote_edge: AtomicU8::new(EDGE_RIGHT),
            wrap_mouse: AtomicBool::new(false),
            peer_connected: AtomicBool::new(false),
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

fn transition_to_remote(edge: u8, norm_pos: u16) {
    let rt = hook_rt();
    let (vx, vy, vw, vh) = virtual_screen_bounds();
    let px = vx + vw / 2;
    let py = vy + vh / 2;
    rt.park_x.store(px, Ordering::Release);
    rt.park_y.store(py, Ordering::Release);
    rt.capturing_remote.store(true, Ordering::Release);
    if let Ok(mut t) = rt.last_transition_ms.try_lock() {
        *t = now_ms();
    }
    unsafe {
        let _ = SetCursorPos(px, py);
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
            let dx = (info.pt.x - px).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            let dy = (info.pt.y - py).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            if dx != 0 || dy != 0 {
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
    let vk = info.vkCode as u16;

    // Guaranteed Anti-Lockout Emergency Escape: Ctrl + Alt + Home OR Ctrl + Alt + Esc
    if is_down && (vk == VK_HOME.0 || vk == VK_ESCAPE.0) {
        let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
        let alt = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
        if ctrl && alt && rt.capturing_remote.load(Ordering::Acquire) {
            release_remote_to_local(None);
            return LRESULT(1);
        }
    }

    if !rt.capturing_remote.load(Ordering::Acquire) {
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }

    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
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
    held_keys: &mut HashSet<(u16, u16)>,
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
                held_keys.remove(&(*vk, *scan));
            } else {
                held_keys.insert((*vk, *scan));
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

fn release_held_keys_locally(held_keys: &mut HashSet<(u16, u16)>) {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(held_keys.len() + 8);
    for (vk, scan) in held_keys.drain() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    // Also guarantee all standard modifiers are released
    for vk in [
        VK_LCONTROL.0,
        VK_RCONTROL.0,
        VK_LSHIFT.0,
        VK_RSHIFT.0,
        VK_LMENU.0,
        VK_RMENU.0,
        VK_LWIN.0,
        VK_RWIN.0,
    ] {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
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
    tcp_port: Arc<AtomicU16>,
    udp_port: Arc<AtomicU16>,
    hook_tid: Arc<AtomicU32>,
    device_id: Arc<Mutex<String>>,
    device_name: Arc<Mutex<String>>,
    security_key: Arc<Mutex<String>>,
    peers: Arc<Mutex<Vec<BorderlessPeer>>>,
    events: Arc<Mutex<Vec<BorderlessEvent>>>,
    active_peer_name: Arc<Mutex<Option<String>>>,
    session_tx: Arc<Mutex<Option<SyncSender<WirePacket>>>>,
    session_stop: Arc<AtomicBool>,
}

impl Clone for BorderlessShared {
    fn clone(&self) -> Self {
        Self {
            running: self.running.clone(),
            tcp_port: self.tcp_port.clone(),
            udp_port: self.udp_port.clone(),
            hook_tid: self.hook_tid.clone(),
            device_id: self.device_id.clone(),
            device_name: self.device_name.clone(),
            security_key: self.security_key.clone(),
            peers: self.peers.clone(),
            events: self.events.clone(),
            active_peer_name: self.active_peer_name.clone(),
            session_tx: self.session_tx.clone(),
            session_stop: self.session_stop.clone(),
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
                tcp_port: Arc::new(AtomicU16::new(0)),
                udp_port: Arc::new(AtomicU16::new(0)),
                hook_tid: Arc::new(AtomicU32::new(0)),
                device_id: Arc::new(Mutex::new(crate::services::airclip::generate_device_id())),
                device_name: Arc::new(Mutex::new(crate::services::airclip::default_device_name())),
                security_key: Arc::new(Mutex::new(generate_security_key())),
                peers: Arc::new(Mutex::new(Vec::new())),
                events: Arc::new(Mutex::new(Vec::new())),
                active_peer_name: Arc::new(Mutex::new(None)),
                session_tx: Arc::new(Mutex::new(None)),
                session_stop: Arc::new(AtomicBool::new(false)),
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
            let _ = std::thread::Builder::new()
                .name("quanamic-borderless-tcp".into())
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
                    st.running.store(false, Ordering::Release);
                    st.tcp_port.store(0, Ordering::Release);
                });
        }

        // 2. UDP Discovery Thread (0% idle CPU via kernel-blocked recv_from)
        {
            let st = self.shared.clone();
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
                        while st.running.load(Ordering::Acquire) {
                            let Ok((n, src)) = sock.recv_from(&mut buf) else {
                                if !st.running.load(Ordering::Acquire) {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(80));
                                continue;
                            };
                            if !st.running.load(Ordering::Acquire) || n < 8 {
                                break;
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
                        st.udp_port.store(0, Ordering::Release);
                    });
            }
        }

        // 3. Dedicated Win32 Low-Level Input Hook Thread (skipped in headless unit tests)
        if install_hooks {
            let st = self.shared.clone();
            let _ = std::thread::Builder::new()
                .name("quanamic-borderless-hooks".into())
                .stack_size(256 * 1024)
                .spawn(move || unsafe {
                    let tid = GetCurrentThreadId();
                    st.hook_tid.store(tid, Ordering::Release);
                    let mh = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0).ok();
                    let kh = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kbd_hook_proc), None, 0).ok();
                    let mut msg = MSG::default();
                    while st.running.load(Ordering::Acquire) {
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
                    st.hook_tid.store(0, Ordering::Release);
                });
        }

        self.probe_peers();
        Ok(actual_port)
    }

    /// Cleanly stops Borderless KVM, unhooks Win32 hooks immediately, and releases any remote capture.
    pub fn stop(&self) {
        release_remote_to_local(None);
        hook_rt().peer_connected.store(false, Ordering::Release);
        if let Ok(mut tx) = hook_rt().tx.lock() {
            *tx = None;
        }
        if let Ok(mut tx) = self.shared.session_tx.lock() {
            *tx = None;
        }
        self.shared.session_stop.store(true, Ordering::Release);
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
        if let Ok(mut g) = self.shared.active_peer_name.lock() {
            *g = None;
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

    // Reader loop: decrypts incoming frames and injects via SendInput (or handles ReturnEdge)
    let mut rx_cipher = cipher;
    let mut held_keys: HashSet<(u16, u16)> = HashSet::new();
    let mut return_edge_side: Option<u8> = None;
    let mut last_rx = Instant::now();

    while sess_alive.load(Ordering::Acquire)
        && !st.session_stop.load(Ordering::Acquire)
    {
        match read_encrypted_frame(&mut stream, &mut rx_cipher) {
            Ok(Some(pt)) => {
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
            Ok(None) => {
                // Invalid MAC / tampered frame -> drop session immediately
                break;
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if last_rx.elapsed() > Duration::from_secs(6) {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    // Fail-safe cleanup: ALWAYS release local capture and any held keys!
    sess_alive.store(false, Ordering::Release);
    release_held_keys_locally(&mut held_keys);
    release_remote_to_local(None);
    hook_rt().peer_connected.store(false, Ordering::Release);
    if let Ok(mut g) = st.session_tx.lock() {
        *g = None;
    }
    if let Ok(mut g) = hook_rt().tx.lock() {
        *g = None;
    }
    if let Ok(mut g) = st.active_peer_name.lock() {
        *g = None;
    }
    if let Ok(mut g) = st.peers.lock() {
        for p in g.iter_mut() {
            if p.device_id == peer_id {
                p.connected = false;
            }
        }
    }
    if let Ok(h) = writer_handle {
        let _ = h.join();
    }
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
        let mut tx = SessionCipher::derive("QN7K-9M2P-X4V8-R3T6", &n_cli, &n_srv);
        let mut rx = SessionCipher::derive("QN7K-9M2P-X4V8-R3T6", &n_cli, &n_srv);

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

        // Must decrypt cleanly once
        let pt = rx.open_frame(seq, ct, &tag).expect("valid frame");
        assert_eq!(pt, wire);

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

        good_cli.stop();
        server.stop();
    }
}

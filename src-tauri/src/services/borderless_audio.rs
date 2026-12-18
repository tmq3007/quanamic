// Quanamic — Borderless Real-Time Encrypted LAN Audio Bridge (Zero-Download ADPCM 12ms + Remote Mic Recorder)
//
// Pure-Rust, zero-third-party-crate implementation built directly on Windows CoreAudio (WASAPI) + MMCSS + UDP:
// - 4:1 Self-Contained Block IMA ADPCM Compression: Shrinks 48 kHz Stereo from 1.54 Mbps -> ~395 Kbps
//   (246 B/packet) and 48 kHz Mono Mic to ~200 Kbps (124 B/packet). Each 5 ms packet carries its own
//   exact `(predictor, step_index)` state so Wi-Fi packet loss NEVER corrupts subsequent audio frames.
// - 12 ms Ultra-Low-Latency Jitter Buffer + `avrt.dll` MMCSS `"Pro Audio"` real-time kernel thread priority.
// - 100% Zero-Download Operation:
//   * Speaker Bridge (`CH_SPEAKER_ADPCM`): Works immediately out-of-the-box via WASAPI Loopback on any
//     active Windows playback endpoint (including monitor HDMI/DP audio on speakerless PCs).
//   * Remote Mic Voice Clip (`Thu thoại Mic máy kia -> Ctrl+V`): Captures the remote PC's physical
//     Microphone over the encrypted LAN channel and exports a 48 kHz `.wav` directly onto the local
//     Clipboard (`CF_HDROP`) + File Shelf for instant `Ctrl+V` into Zalo, Messenger, Telegram, Discord —
//     ZERO virtual drivers or downloads required! (Automatically upgrades to live Virtual Mic if a virtual
//     cable driver happens to be present).

use std::fs;
use std::io::Write;
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    IAudioCaptureClient, IAudioClient, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_NOPERSIST,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, SetThreadPriority, WaitForSingleObject,
    THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_HIGHEST,
};

use crate::services::audio::{
    is_virtual_cable_name, list_capture_devices, list_output_devices, set_default_endpoint_any,
    AudioDevice,
};
use crate::services::borderless::{hmac_sha256, sha256};

#[link(name = "avrt")]
extern "system" {
    fn AvSetMmThreadCharacteristicsW(task_name: *const u16, task_index: *mut u32) -> isize;
    fn AvRevertMmThreadCharacteristics(avrt_handle: isize) -> i32;
}

struct MmcssGuard(isize);
impl MmcssGuard {
    fn enter_pro_audio() -> Self {
        unsafe {
            let mut task_idx: u32 = 0;
            let h = AvSetMmThreadCharacteristicsW(w!("Pro Audio").as_ptr(), &mut task_idx);
            if h == 0 {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            }
            Self(h)
        }
    }
}
impl Drop for MmcssGuard {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                let _ = AvRevertMmThreadCharacteristics(self.0);
            }
        }
    }
}

pub const BORDERLESS_AUDIO_UDP_PORT: u16 = 47833;
pub const AUDIO_SAMPLE_RATE: u32 = 48_000;
pub const FRAME_SAMPLES_5MS: usize = 240; // 5 ms @ 48 kHz
pub const SPEAKER_PAYLOAD_BYTES: usize = FRAME_SAMPLES_5MS * 2 * 2; // 960 B raw PCM stereo
pub const MIC_PAYLOAD_BYTES: usize = FRAME_SAMPLES_5MS * 2; // 480 B raw PCM mono
pub const SPEAKER_ADPCM_BYTES: usize = 6 + FRAME_SAMPLES_5MS; // 246 B (4:1 compressed stereo!)
pub const MIC_ADPCM_BYTES: usize = 4 + (FRAME_SAMPLES_5MS / 2); // 124 B (4:1 compressed mono!)

pub const CH_PING: u8 = 0;
pub const CH_SPEAKER: u8 = 1;
pub const CH_MIC: u8 = 2;
pub const CH_SPEAKER_ADPCM: u8 = 3;
pub const CH_MIC_ADPCM: u8 = 4;
const MAX_CHANNEL_ID: u8 = CH_MIC_ADPCM;

const AUDIO_HDR_LEN: usize = 12;
const AUDIO_TAG_LEN: usize = 8;
const MAGIC_AUDIO: [u8; 2] = *b"QA";

const MAX_VOICE_REC_SAMPLES: usize = (AUDIO_SAMPLE_RATE as usize) * 180; // 3 minutes max (~8.6 MB RAM cap)

const TAG_PCM: u16 = 1;
const TAG_IEEE_FLOAT: u16 = 3;
const TAG_EXTENSIBLE: u16 = 0xFFFE;

const SUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const SUBTYPE_IEEE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

#[inline]
fn ct_eq_8(a: &[u8; 8], b: &[u8; 8]) -> bool {
    let mut diff = 0u8;
    for i in 0..8 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

// ============================================================================
// 1. PURE-RUST SELF-CONTAINED BLOCK IMA ADPCM 4:1 CODEC (PACKET-LOSS IMMUNE)
// ============================================================================

const IMA_INDEX_TABLE: [i8; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];
const IMA_STEP_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

#[derive(Clone, Copy, Default)]
pub struct ImaAdpcmState {
    pub predictor: i32,
    pub step_idx: i8,
}

impl ImaAdpcmState {
    #[inline]
    pub fn encode_sample(&mut self, sample: i16) -> u8 {
        let step = IMA_STEP_TABLE[self.step_idx as usize];
        let mut diff = (sample as i32) - self.predictor;
        let mut nibble: u8 = 0;
        if diff < 0 {
            nibble = 8;
            diff = -diff;
        }
        let mut vpdiff = step >> 3;
        if diff >= step {
            nibble |= 4;
            diff -= step;
            vpdiff += step;
        }
        let half = step >> 1;
        if diff >= half {
            nibble |= 2;
            diff -= half;
            vpdiff += half;
        }
        let quarter = step >> 2;
        if diff >= quarter {
            nibble |= 1;
            vpdiff += quarter;
        }
        if (nibble & 8) != 0 {
            self.predictor -= vpdiff;
        } else {
            self.predictor += vpdiff;
        }
        self.predictor = self.predictor.clamp(-32768, 32767);
        self.step_idx = (self.step_idx + IMA_INDEX_TABLE[nibble as usize]).clamp(0, 88);
        nibble
    }

    #[inline]
    pub fn decode_nibble(&mut self, nibble: u8) -> i16 {
        let nib = (nibble & 0x0F) as usize;
        let step = IMA_STEP_TABLE[self.step_idx as usize];
        let mut vpdiff = step >> 3;
        if (nib & 4) != 0 {
            vpdiff += step;
        }
        if (nib & 2) != 0 {
            vpdiff += step >> 1;
        }
        if (nib & 1) != 0 {
            vpdiff += step >> 2;
        }
        if (nib & 8) != 0 {
            self.predictor -= vpdiff;
        } else {
            self.predictor += vpdiff;
        }
        self.predictor = self.predictor.clamp(-32768, 32767);
        self.step_idx = (self.step_idx + IMA_INDEX_TABLE[nib]).clamp(0, 88);
        self.predictor as i16
    }
}

/// Encodes `960 B` (`240` stereo `i16` LE frames) into `246 B` self-contained ADPCM block.
pub fn encode_stereo_adpcm_5ms(
    pcm_le: &[u8],
    st_l: &mut ImaAdpcmState,
    st_r: &mut ImaAdpcmState,
    out: &mut Vec<u8>,
) {
    debug_assert_eq!(pcm_le.len(), SPEAKER_PAYLOAD_BYTES);
    out.clear();
    out.reserve(SPEAKER_ADPCM_BYTES);
    out.extend_from_slice(&(st_l.predictor.clamp(-32768, 32767) as i16).to_le_bytes());
    out.extend_from_slice(&(st_r.predictor.clamp(-32768, 32767) as i16).to_le_bytes());
    out.push(st_l.step_idx.clamp(0, 88) as u8);
    out.push(st_r.step_idx.clamp(0, 88) as u8);

    for frame in pcm_le.chunks_exact(4) {
        let l = i16::from_le_bytes([frame[0], frame[1]]);
        let r = i16::from_le_bytes([frame[2], frame[3]]);
        let nl = st_l.encode_sample(l);
        let nr = st_r.encode_sample(r);
        out.push((nl & 0x0F) | ((nr & 0x0F) << 4));
    }
}

/// Decodes `246 B` self-contained ADPCM block into `240` stereo `[i16; 2]` frames.
pub fn decode_stereo_adpcm_5ms(adpcm: &[u8], out_frames: &mut [[i16; 2]; FRAME_SAMPLES_5MS]) -> bool {
    if adpcm.len() != SPEAKER_ADPCM_BYTES {
        return false;
    }
    let mut st_l = ImaAdpcmState {
        predictor: i16::from_le_bytes([adpcm[0], adpcm[1]]) as i32,
        step_idx: (adpcm[4].min(88)) as i8,
    };
    let mut st_r = ImaAdpcmState {
        predictor: i16::from_le_bytes([adpcm[2], adpcm[3]]) as i32,
        step_idx: (adpcm[5].min(88)) as i8,
    };
    for (i, &packed) in adpcm[6..].iter().enumerate() {
        let l = st_l.decode_nibble(packed & 0x0F);
        let r = st_r.decode_nibble(packed >> 4);
        out_frames[i] = [l, r];
    }
    true
}

/// Encodes `480 B` (`240` mono `i16` LE samples) into `124 B` self-contained ADPCM block.
pub fn encode_mono_adpcm_5ms(pcm_le: &[u8], st_m: &mut ImaAdpcmState, out: &mut Vec<u8>) {
    debug_assert_eq!(pcm_le.len(), MIC_PAYLOAD_BYTES);
    out.clear();
    out.reserve(MIC_ADPCM_BYTES);
    out.extend_from_slice(&(st_m.predictor.clamp(-32768, 32767) as i16).to_le_bytes());
    out.push(st_m.step_idx.clamp(0, 88) as u8);
    out.push(0);

    for pair in pcm_le.chunks_exact(4) {
        let s0 = i16::from_le_bytes([pair[0], pair[1]]);
        let s1 = i16::from_le_bytes([pair[2], pair[3]]);
        let n0 = st_m.encode_sample(s0);
        let n1 = st_m.encode_sample(s1);
        out.push((n0 & 0x0F) | ((n1 & 0x0F) << 4));
    }
}

/// Decodes `124 B` self-contained ADPCM block into `240` mono `i16` samples.
pub fn decode_mono_adpcm_5ms(adpcm: &[u8], out_samples: &mut [i16; FRAME_SAMPLES_5MS]) -> bool {
    if adpcm.len() != MIC_ADPCM_BYTES {
        return false;
    }
    let mut st_m = ImaAdpcmState {
        predictor: i16::from_le_bytes([adpcm[0], adpcm[1]]) as i32,
        step_idx: (adpcm[2].min(88)) as i8,
    };
    for (i, &packed) in adpcm[4..].iter().enumerate() {
        out_samples[i * 2] = st_m.decode_nibble(packed & 0x0F);
        out_samples[i * 2 + 1] = st_m.decode_nibble(packed >> 4);
    }
    true
}

// ============================================================================
// 2. SRTP-STYLE AUTHENTICATED UDP AUDIO CIPHER + 64-PACKET REPLAY WINDOW
// ============================================================================

#[derive(Clone, Copy, Default)]
pub struct ReplayWindow {
    max_seq: u32,
    mask: u64,
    initialized: bool,
}

impl ReplayWindow {
    pub fn accept(&mut self, seq: u32) -> bool {
        if seq == 0 {
            return false;
        }
        if !self.initialized {
            self.initialized = true;
            self.max_seq = seq;
            self.mask = 1;
            return true;
        }
        if seq > self.max_seq {
            let shift = seq - self.max_seq;
            if shift >= 64 {
                self.mask = 1;
            } else {
                self.mask = (self.mask << shift) | 1;
            }
            self.max_seq = seq;
            true
        } else {
            let back = self.max_seq - seq;
            if back >= 64 {
                return false;
            }
            let bit = 1u64 << back;
            if (self.mask & bit) != 0 {
                return false;
            }
            self.mask |= bit;
            true
        }
    }
}

#[derive(Clone)]
pub struct UdpAudioKeys {
    pub token: u32,
    pub tx_enc_key: [u8; 32],
    pub tx_mac_key: [u8; 32],
    pub rx_enc_key: [u8; 32],
    pub rx_mac_key: [u8; 32],
}

impl UdpAudioKeys {
    pub fn derive(master_seed: &[u8; 32], is_server: bool) -> Self {
        let tok_h = hmac_sha256(master_seed, b"qbl-aud-tok-v1");
        let raw_tok = u32::from_le_bytes([tok_h[0], tok_h[1], tok_h[2], tok_h[3]]);
        let token = if raw_tok == 0 { 0x5142_4C31 } else { raw_tok };

        let c2s_enc = hmac_sha256(master_seed, b"c2s-aud-enc-v1");
        let c2s_mac = hmac_sha256(master_seed, b"c2s-aud-mac-v1");
        let s2c_enc = hmac_sha256(master_seed, b"s2c-aud-enc-v1");
        let s2c_mac = hmac_sha256(master_seed, b"s2c-aud-mac-v1");

        let (tx_enc_key, tx_mac_key, rx_enc_key, rx_mac_key) = if is_server {
            (s2c_enc, s2c_mac, c2s_enc, c2s_mac)
        } else {
            (c2s_enc, c2s_mac, s2c_enc, s2c_mac)
        };

        Self {
            token,
            tx_enc_key,
            tx_mac_key,
            rx_enc_key,
            rx_mac_key,
        }
    }

    pub fn sender(&self, channel: u8) -> UdpAudioChannelTx {
        UdpAudioChannelTx {
            token: self.token,
            channel,
            enc_key: self.tx_enc_key,
            mac_key: self.tx_mac_key,
            next_seq: 1,
        }
    }

    pub fn receiver(&self) -> UdpAudioRx {
        UdpAudioRx {
            token: self.token,
            enc_key: self.rx_enc_key,
            mac_key: self.rx_mac_key,
            windows: [ReplayWindow::default(); (MAX_CHANNEL_ID as usize) + 1],
        }
    }
}

fn xor_audio_keystream(enc_key: &[u8; 32], channel: u8, seq: u32, data: &mut [u8]) {
    let mut blk: u32 = 0;
    let mut offset = 0usize;
    while offset < data.len() {
        let mut ctr = [0u8; 41];
        ctr[..32].copy_from_slice(enc_key);
        ctr[32] = channel;
        ctr[33..37].copy_from_slice(&seq.to_le_bytes());
        ctr[37..41].copy_from_slice(&blk.to_le_bytes());
        let ks = sha256(&ctr);
        let n = (data.len() - offset).min(32);
        for i in 0..n {
            data[offset + i] ^= ks[i];
        }
        offset += n;
        blk = blk.wrapping_add(1);
    }
}

fn compute_audio_tag(mac_key: &[u8; 32], header_and_ct: &[u8]) -> [u8; 8] {
    let full = hmac_sha256(mac_key, header_and_ct);
    let mut tag = [0u8; 8];
    tag.copy_from_slice(&full[..8]);
    tag
}

pub struct UdpAudioChannelTx {
    token: u32,
    channel: u8,
    enc_key: [u8; 32],
    mac_key: [u8; 32],
    next_seq: u32,
}

impl UdpAudioChannelTx {
    pub fn seal_into(&mut self, payload: &[u8], out: &mut Vec<u8>) {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        out.clear();
        out.reserve(AUDIO_HDR_LEN + payload.len() + AUDIO_TAG_LEN);
        out.extend_from_slice(&MAGIC_AUDIO);
        out.push(self.channel);
        out.push(0);
        out.extend_from_slice(&self.token.to_le_bytes());
        out.extend_from_slice(&seq.to_le_bytes());
        out.extend_from_slice(payload);
        if !payload.is_empty() {
            xor_audio_keystream(
                &self.enc_key,
                self.channel,
                seq,
                &mut out[AUDIO_HDR_LEN..AUDIO_HDR_LEN + payload.len()],
            );
        }
        let tag = compute_audio_tag(&self.mac_key, out);
        out.extend_from_slice(&tag);
    }
}

pub struct UdpAudioRx {
    token: u32,
    enc_key: [u8; 32],
    mac_key: [u8; 32],
    windows: [ReplayWindow; (MAX_CHANNEL_ID as usize) + 1],
}

impl UdpAudioRx {
    pub fn open_in_place<'a>(&mut self, packet: &'a mut [u8]) -> Option<(u8, &'a [u8])> {
        if packet.len() < AUDIO_HDR_LEN + AUDIO_TAG_LEN {
            return None;
        }
        if packet[0..2] != MAGIC_AUDIO {
            return None;
        }
        let ch = packet[2];
        if ch > MAX_CHANNEL_ID {
            return None;
        }
        let pkt_tok = u32::from_le_bytes([packet[4], packet[5], packet[6], packet[7]]);
        if pkt_tok != self.token {
            return None;
        }
        let seq = u32::from_le_bytes([packet[8], packet[9], packet[10], packet[11]]);
        let tag_pos = packet.len() - AUDIO_TAG_LEN;
        let payload_len = tag_pos - AUDIO_HDR_LEN;
        match ch {
            CH_PING if payload_len != 0 => return None,
            CH_SPEAKER if payload_len != SPEAKER_PAYLOAD_BYTES => return None,
            CH_MIC if payload_len != MIC_PAYLOAD_BYTES => return None,
            CH_SPEAKER_ADPCM if payload_len != SPEAKER_ADPCM_BYTES => return None,
            CH_MIC_ADPCM if payload_len != MIC_ADPCM_BYTES => return None,
            _ => {}
        }

        let mut got_tag = [0u8; 8];
        got_tag.copy_from_slice(&packet[tag_pos..]);
        let expected_tag = compute_audio_tag(&self.mac_key, &packet[..tag_pos]);
        if !ct_eq_8(&got_tag, &expected_tag) {
            return None;
        }
        if !self.windows[ch as usize].accept(seq) {
            return None;
        }
        if payload_len > 0 {
            xor_audio_keystream(
                &self.enc_key,
                ch,
                seq,
                &mut packet[AUDIO_HDR_LEN..tag_pos],
            );
        }
        Some((ch, &packet[AUDIO_HDR_LEN..tag_pos]))
    }
}

// ============================================================================
// 3. 12ms ULTRA-LOW-LATENCY DRIFT-COMPENSATED JITTER BUFFER
// ============================================================================

const JITTER_CAPACITY_FRAMES: usize = 24_000; // 500 ms stereo ring @ 48 kHz
const JITTER_PREBUFFER_FRAMES: usize = 576; // 12 ms ultra-low-latency cushion!
const JITTER_DRIFT_HIGH_FRAMES: usize = 2_400; // 50 ms -> gentle 1/96 blended catch-up
const JITTER_HARD_MAX_FRAMES: usize = 4_800; // 100 ms -> snap back to 18 ms
const JITTER_SNAP_TARGET_FRAMES: usize = 864; // 18 ms
const JITTER_REPRIME_EMPTY_FRAMES: usize = 1_920; // 40 ms silence -> re-prime

pub struct AudioJitterBuffer {
    ring: Vec<[i16; 2]>,
    read_idx: usize,
    write_idx: usize,
    len: usize,
    priming: bool,
    empty_run: usize,
    drift_counter: u32,
    fade_in_rem: u16,
    last_frame: [i16; 2],
}

impl Default for AudioJitterBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioJitterBuffer {
    pub fn new() -> Self {
        Self {
            ring: vec![[0i16; 2]; JITTER_CAPACITY_FRAMES],
            read_idx: 0,
            write_idx: 0,
            len: 0,
            priming: true,
            empty_run: 0,
            drift_counter: 0,
            fade_in_rem: 16,
            last_frame: [0, 0],
        }
    }

    #[cfg(test)]
    #[inline]
    pub fn buffered_frames(&self) -> usize {
        self.len
    }

    fn push_frame(&mut self, frame: [i16; 2]) {
        if self.len == JITTER_CAPACITY_FRAMES {
            self.read_idx = (self.read_idx + 1) % JITTER_CAPACITY_FRAMES;
            self.len -= 1;
        }
        self.ring[self.write_idx] = frame;
        self.write_idx = (self.write_idx + 1) % JITTER_CAPACITY_FRAMES;
        self.len += 1;
    }

    fn trim_to_target_if_excessive(&mut self) {
        if self.len > JITTER_HARD_MAX_FRAMES {
            let drop_cnt = self.len - JITTER_SNAP_TARGET_FRAMES;
            self.read_idx = (self.read_idx + drop_cnt) % JITTER_CAPACITY_FRAMES;
            self.len = JITTER_SNAP_TARGET_FRAMES;
            self.fade_in_rem = 16;
        }
        if self.priming && self.len >= JITTER_PREBUFFER_FRAMES {
            self.priming = false;
            self.empty_run = 0;
            self.fade_in_rem = 16;
        }
    }

    pub fn push_stereo_frames(&mut self, frames: &[[i16; 2]]) {
        for &f in frames {
            self.push_frame(f);
        }
        self.trim_to_target_if_excessive();
    }

    pub fn push_mono_samples(&mut self, samples: &[i16]) {
        for &m in samples {
            self.push_frame([m, m]);
        }
        self.trim_to_target_if_excessive();
    }

    pub fn push_stereo_le_bytes(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks_exact(4) {
            let l = i16::from_le_bytes([chunk[0], chunk[1]]);
            let r = i16::from_le_bytes([chunk[2], chunk[3]]);
            self.push_frame([l, r]);
        }
        self.trim_to_target_if_excessive();
    }

    pub fn push_mono_le_bytes(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks_exact(2) {
            let m = i16::from_le_bytes([chunk[0], chunk[1]]);
            self.push_frame([m, m]);
        }
        self.trim_to_target_if_excessive();
    }

    fn pop_raw(&mut self) -> [i16; 2] {
        let f = self.ring[self.read_idx];
        self.read_idx = (self.read_idx + 1) % JITTER_CAPACITY_FRAMES;
        self.len -= 1;
        f
    }

    pub fn pop_stereo_frames(&mut self, out_frames: &mut [[i16; 2]]) {
        for slot in out_frames.iter_mut() {
            if self.priming {
                *slot = [0, 0];
                continue;
            }
            if self.len == 0 {
                self.empty_run += 1;
                self.last_frame[0] = ((self.last_frame[0] as i32 * 28) / 32) as i16;
                self.last_frame[1] = ((self.last_frame[1] as i32 * 28) / 32) as i16;
                *slot = self.last_frame;
                if self.empty_run >= JITTER_REPRIME_EMPTY_FRAMES {
                    self.priming = true;
                    self.last_frame = [0, 0];
                }
                continue;
            }

            self.empty_run = 0;
            if self.len > JITTER_DRIFT_HIGH_FRAMES {
                self.drift_counter = self.drift_counter.wrapping_add(1);
                if (self.drift_counter % 96) == 0 && self.len >= 2 {
                    let a = self.pop_raw();
                    let b = self.pop_raw();
                    let blended = [
                        ((a[0] as i32 + b[0] as i32) / 2) as i16,
                        ((a[1] as i32 + b[1] as i32) / 2) as i16,
                    ];
                    self.last_frame = blended;
                    *slot = blended;
                    continue;
                }
            }

            let mut f = self.pop_raw();
            if self.fade_in_rem > 0 {
                let gain_num = (17 - self.fade_in_rem) as i32;
                f[0] = ((f[0] as i32 * gain_num) / 16) as i16;
                f[1] = ((f[1] as i32 * gain_num) / 16) as i16;
                self.fade_in_rem -= 1;
            }
            self.last_frame = f;
            *slot = f;
        }
    }
}

// ============================================================================
// 4. ZERO-DRIVER REMOTE MIC `.WAV` RECORDER (DIRECT CLIPBOARD `CF_HDROP`!)
// ============================================================================

#[derive(Default)]
struct VoiceClipBuffer {
    active: bool,
    samples: Vec<i16>,
}

/// Writes a standard RIFF WAVE (`48 kHz, 16-bit Mono PCM`) byte buffer ready for Zalo/Discord/Messenger/Web.
pub fn encode_wav_mono_48k(samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = AUDIO_SAMPLE_RATE * 2;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // WAVE_FORMAT_PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // 1 channel (Mono)
    out.extend_from_slice(&AUDIO_SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // 16-bit
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn save_remote_voice_wav(samples: &[i16]) -> Result<String, String> {
    if samples.len() < (AUDIO_SAMPLE_RATE as usize / 10) {
        return Err("No remote mic audio received yet (check connection)".to_string());
    }
    let dir = std::env::temp_dir().join("Quanamic");
    let _ = fs::create_dir_all(&dir);

    // Keep temp directory spotless: prune old Quanamic-Voice-*.wav files beyond latest 8
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut old_wavs: Vec<(SystemTime, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let name = p.file_name()?.to_str()?;
                if name.starts_with("Quanamic-Voice-") && name.ends_with(".wav") {
                    let mtime = e.metadata().ok()?.modified().ok()?;
                    Some((mtime, p))
                } else {
                    None
                }
            })
            .collect();
        if old_wavs.len() >= 8 {
            old_wavs.sort_by_key(|(t, _)| *t);
            let remove_cnt = old_wavs.len() - 7;
            for (_, p) in old_wavs.into_iter().take(remove_cnt) {
                let _ = fs::remove_file(p);
            }
        }
    }

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let filename = format!("Quanamic-Voice-{secs}.wav");
    let full_path = dir.join(filename);
    let wav_bytes = encode_wav_mono_48k(samples);
    let mut f = fs::File::create(&full_path).map_err(|e| format!("Save WAV failed: {e}"))?;
    f.write_all(&wav_bytes)
        .map_err(|e| format!("Write WAV failed: {e}"))?;
    Ok(full_path.to_string_lossy().to_string())
}

// ============================================================================
// 5. SMART DEVICE DIAGNOSTICS & ZERO-CONFIG ROUTING
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BorderlessAudioDiagnostics {
    pub has_any_render: bool,
    pub speaker_source_name: String,
    pub has_virtual_mic_cable: bool,
    pub virtual_mic_feeder_name: String,
    pub virtual_mic_output_name: String,
    pub has_physical_mic: bool,
    pub physical_mic_name: String,
    pub single_cable_conflict: bool,
}

#[derive(Debug, Clone)]
struct LocalRoutingPlan {
    pub diag: BorderlessAudioDiagnostics,
    pub speaker_loopback_id: Option<String>,
    pub mic_playback_target_id: Option<String>,
    pub virtual_mic_feeder_id: Option<String>,
    pub virtual_mic_capture_id: Option<String>,
    pub preferred_non_cable_render_id: Option<String>,
}

fn pick_virtual_cable_feeder(outputs: &[AudioDevice]) -> Option<&AudioDevice> {
    outputs
        .iter()
        .find(|d| {
            let l = d.name.to_ascii_lowercase();
            l.contains("cable input")
                || l.contains("cable-b input")
                || l.contains("voicemeeter aux")
        })
        .or_else(|| outputs.iter().find(|d| is_virtual_cable_name(&d.name)))
}

fn pick_virtual_cable_capture(inputs: &[AudioDevice]) -> Option<&AudioDevice> {
    inputs
        .iter()
        .find(|d| {
            let l = d.name.to_ascii_lowercase();
            l.contains("cable output")
                || l.contains("cable-b output")
                || l.contains("voicemeeter out")
        })
        .or_else(|| inputs.iter().find(|d| is_virtual_cable_name(&d.name)))
}

fn compute_local_routing(want_speaker_loopback: bool, want_virtual_mic: bool) -> LocalRoutingPlan {
    let outputs = list_output_devices();
    let inputs = list_capture_devices();

    let v_feeder = pick_virtual_cable_feeder(&outputs).cloned();
    let v_capture = pick_virtual_cable_capture(&inputs).cloned();
    let phys_mic = inputs
        .iter()
        .find(|d| !is_virtual_cable_name(&d.name))
        .cloned();

    let non_cable_render = outputs
        .iter()
        .find(|d| d.is_default && !is_virtual_cable_name(&d.name))
        .or_else(|| outputs.iter().find(|d| !is_virtual_cable_name(&d.name)))
        .cloned();

    let alt_render = outputs
        .iter()
        .find(|d| Some(&d.id) != v_feeder.as_ref().map(|vf| &vf.id))
        .cloned();

    let default_render = outputs
        .iter()
        .find(|d| d.is_default)
        .or_else(|| outputs.first())
        .cloned();

    let mut single_cable_conflict = false;
    let speaker_dev = if !want_virtual_mic {
        default_render.clone()
    } else if let Some(ref vf) = v_feeder {
        if let Some(ref def) = default_render {
            if def.id != vf.id {
                Some(def.clone())
            } else if let Some(ref nc) = non_cable_render {
                Some(nc.clone())
            } else if let Some(ref alt) = alt_render {
                Some(alt.clone())
            } else {
                if want_speaker_loopback {
                    single_cable_conflict = true;
                }
                None
            }
        } else {
            None
        }
    } else {
        default_render.clone()
    };

    // Driverless Direct Playback fallback: if no virtual cable is installed, play incoming remote Mic
    // onto any local playback device that is NOT currently being loopback-captured to the peer!
    let mic_playback_target_id = if let Some(ref vf) = v_feeder {
        Some(vf.id.clone())
    } else {
        non_cable_render
            .as_ref()
            .filter(|d| {
                !want_speaker_loopback
                    || speaker_dev.as_ref().map(|s| s.id != d.id).unwrap_or(true)
            })
            .map(|d| d.id.clone())
    };

    let diag = BorderlessAudioDiagnostics {
        has_any_render: !outputs.is_empty(),
        speaker_source_name: speaker_dev
            .as_ref()
            .or(default_render.as_ref())
            .map(|d| d.name.clone())
            .unwrap_or_default(),
        has_virtual_mic_cable: v_feeder.is_some(),
        virtual_mic_feeder_name: v_feeder.as_ref().map(|d| d.name.clone()).unwrap_or_default(),
        virtual_mic_output_name: v_capture
            .as_ref()
            .map(|d| d.name.clone())
            .unwrap_or_else(|| {
                if v_feeder.is_some() {
                    "CABLE Output (VB-Audio)".to_string()
                } else {
                    String::new()
                }
            }),
        has_physical_mic: phys_mic.is_some(),
        physical_mic_name: phys_mic.as_ref().map(|d| d.name.clone()).unwrap_or_default(),
        single_cable_conflict,
    };

    LocalRoutingPlan {
        diag,
        speaker_loopback_id: speaker_dev.map(|d| d.id),
        mic_playback_target_id,
        virtual_mic_feeder_id: v_feeder.map(|d| d.id),
        virtual_mic_capture_id: v_capture.map(|d| d.id),
        preferred_non_cable_render_id: non_cable_render.or(alt_render).map(|d| d.id),
    }
}

pub fn inspect_and_prepare_local_audio(
    want_speaker_loopback: bool,
    want_virtual_mic: bool,
    apply_defaults: bool,
) -> BorderlessAudioDiagnostics {
    let mut plan = compute_local_routing(want_speaker_loopback, want_virtual_mic);
    if apply_defaults && want_virtual_mic && plan.diag.has_virtual_mic_cable {
        let mut changed = false;
        if let (Some(ref vf_id), Some(ref nc_id)) = (
            &plan.virtual_mic_feeder_id,
            &plan.preferred_non_cable_render_id,
        ) {
            let outputs = list_output_devices();
            let def_is_feeder = outputs
                .iter()
                .find(|d| d.is_default)
                .map(|d| &d.id == vf_id)
                .unwrap_or(false);
            if def_is_feeder && nc_id != vf_id && set_default_endpoint_any(nc_id) {
                changed = true;
            }
        }
        if let Some(ref vc_id) = plan.virtual_mic_capture_id {
            let inputs = list_capture_devices();
            let already_def = inputs
                .iter()
                .find(|d| d.is_default)
                .map(|d| &d.id == vc_id)
                .unwrap_or(false);
            if !already_def && set_default_endpoint_any(vc_id) {
                changed = true;
            }
        }
        if changed {
            plan = compute_local_routing(want_speaker_loopback, want_virtual_mic);
        }
    }
    plan.diag
}

fn pick_remote_physical_speaker() -> Option<AudioDevice> {
    let outputs = list_output_devices();
    outputs
        .iter()
        .find(|d| d.is_default && !is_virtual_cable_name(&d.name))
        .or_else(|| outputs.iter().find(|d| !is_virtual_cable_name(&d.name)))
        .or_else(|| outputs.first())
        .cloned()
}

fn pick_remote_physical_mic() -> Option<AudioDevice> {
    let inputs = list_capture_devices();
    inputs
        .iter()
        .find(|d| d.is_default && !is_virtual_cable_name(&d.name))
        .or_else(|| inputs.iter().find(|d| !is_virtual_cable_name(&d.name)))
        .or_else(|| inputs.first())
        .cloned()
}

// ============================================================================
// 6. UNIVERSAL WASAPI FORMAT FALLBACK CONVERTER
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SampleKind {
    I16,
    I24,
    I32,
    F32,
}

#[derive(Clone, Copy, Debug)]
struct NativeFormatInfo {
    sample_rate: u32,
    channels: usize,
    block_align: usize,
    kind: SampleKind,
}

struct WaveFormatGuard(*mut WAVEFORMATEX);
impl Drop for WaveFormatGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CoTaskMemFree(Some(self.0.cast()));
            }
        }
    }
}

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0 .0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

unsafe fn parse_wave_format(fmt: *const WAVEFORMATEX) -> Option<NativeFormatInfo> {
    if fmt.is_null() {
        return None;
    }
    let wf = &*fmt;
    let channels = wf.nChannels as usize;
    let sample_rate = wf.nSamplesPerSec;
    let block_align = wf.nBlockAlign as usize;
    let bits = wf.wBitsPerSample;
    let tag = wf.wFormatTag;
    if channels == 0
        || channels > 16
        || !(8_000..=384_000).contains(&sample_rate)
        || block_align == 0
    {
        return None;
    }

    let kind = if tag == TAG_IEEE_FLOAT && bits == 32 {
        SampleKind::F32
    } else if tag == TAG_PCM {
        match bits {
            16 => SampleKind::I16,
            24 => SampleKind::I24,
            32 => SampleKind::I32,
            _ => return None,
        }
    } else if tag == TAG_EXTENSIBLE && wf.cbSize >= 22 {
        let ext = &*(fmt as *const WAVEFORMATEXTENSIBLE);
        let sub = std::ptr::read_unaligned(std::ptr::addr_of!(ext.SubFormat));
        if sub == SUBTYPE_IEEE_FLOAT && bits == 32 {
            SampleKind::F32
        } else if sub == SUBTYPE_PCM {
            match bits {
                16 => SampleKind::I16,
                24 => SampleKind::I24,
                32 => SampleKind::I32,
                _ => return None,
            }
        } else {
            return None;
        }
    } else {
        return None;
    };

    Some(NativeFormatInfo {
        sample_rate,
        channels,
        block_align,
        kind,
    })
}

#[inline]
fn decode_channel_sample(frame_bytes: &[u8], ch: usize, kind: SampleKind) -> f32 {
    match kind {
        SampleKind::F32 => {
            let o = ch * 4;
            if o + 4 > frame_bytes.len() {
                return 0.0;
            }
            let v = f32::from_le_bytes([
                frame_bytes[o],
                frame_bytes[o + 1],
                frame_bytes[o + 2],
                frame_bytes[o + 3],
            ]);
            if v.is_finite() {
                v.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        }
        SampleKind::I16 => {
            let o = ch * 2;
            if o + 2 > frame_bytes.len() {
                return 0.0;
            }
            i16::from_le_bytes([frame_bytes[o], frame_bytes[o + 1]]) as f32 / 32768.0
        }
        SampleKind::I24 => {
            let o = ch * 3;
            if o + 3 > frame_bytes.len() {
                return 0.0;
            }
            let raw = ((frame_bytes[o + 2] as i32) << 24)
                | ((frame_bytes[o + 1] as i32) << 16)
                | ((frame_bytes[o] as i32) << 8);
            (raw >> 8) as f32 / 8_388_608.0
        }
        SampleKind::I32 => {
            let o = ch * 4;
            if o + 4 > frame_bytes.len() {
                return 0.0;
            }
            i32::from_le_bytes([
                frame_bytes[o],
                frame_bytes[o + 1],
                frame_bytes[o + 2],
                frame_bytes[o + 3],
            ]) as f32
                / 2_147_483_648.0
        }
    }
}

#[inline]
fn f32_to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

struct NativeResampler {
    info: NativeFormatInfo,
    phase: f64,
    prev_lr: [f32; 2],
    has_prev: bool,
}

impl NativeResampler {
    fn new(info: NativeFormatInfo) -> Self {
        Self {
            info,
            phase: 0.0,
            prev_lr: [0.0, 0.0],
            has_prev: false,
        }
    }

    fn convert_to_48k_stereo(&mut self, raw: &[u8], num_frames: usize, out: &mut Vec<[i16; 2]>) {
        let step = self.info.sample_rate as f64 / AUDIO_SAMPLE_RATE as f64;
        let ba = self.info.block_align;
        for i in 0..num_frames {
            let start = i * ba;
            let lr = if start + ba <= raw.len() {
                let fb = &raw[start..start + ba];
                let l = decode_channel_sample(fb, 0, self.info.kind);
                let r = if self.info.channels >= 2 {
                    decode_channel_sample(fb, 1, self.info.kind)
                } else {
                    l
                };
                [l, r]
            } else {
                [0.0, 0.0]
            };

            if !self.has_prev {
                self.prev_lr = lr;
                self.has_prev = true;
            }

            while self.phase <= 1.0 {
                let t = self.phase as f32;
                let il = self.prev_lr[0] + (lr[0] - self.prev_lr[0]) * t;
                let ir = self.prev_lr[1] + (lr[1] - self.prev_lr[1]) * t;
                out.push([f32_to_i16(il), f32_to_i16(ir)]);
                self.phase += step;
            }
            self.phase -= 1.0;
            self.prev_lr = lr;
        }
    }
}

fn canonical_pcm_waveformat(channels: u16) -> WAVEFORMATEX {
    let block_align = channels * 2;
    WAVEFORMATEX {
        wFormatTag: TAG_PCM,
        nChannels: channels,
        nSamplesPerSec: AUDIO_SAMPLE_RATE,
        nAvgBytesPerSec: AUDIO_SAMPLE_RATE * (block_align as u32),
        nBlockAlign: block_align,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}

unsafe fn open_device_by_id(device_id: &str) -> Result<IMMDevice, String> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        .map_err(|e| format!("MMDeviceEnumerator: {e}"))?;
    let mut wide: Vec<u16> = device_id.encode_utf16().collect();
    wide.push(0);
    enumerator
        .GetDevice(PCWSTR(wide.as_ptr()))
        .map_err(|e| format!("GetDevice failed: {e}"))
}

// ============================================================================
// 7. REAL-TIME MMCSS PRO-AUDIO WASAPI CAPTURE & RENDER WORKERS
// ============================================================================

#[inline]
fn is_pcm16_frame_silent(bytes: &[u8]) -> bool {
    for c in bytes.chunks_exact(2) {
        let s = i16::from_le_bytes([c[0], c[1]]);
        if s.unsigned_abs() > 3 {
            return false;
        }
    }
    true
}

fn send_audio_datagram(sock: &UdpSocket, peer_target: &AtomicU64, pkt: &[u8]) {
    let packed = peer_target.load(Ordering::Acquire);
    if packed == 0 {
        return;
    }
    let ip_u32 = (packed >> 16) as u32;
    let port = (packed & 0xFFFF) as u16;
    if ip_u32 == 0 || port == 0 {
        return;
    }
    let addr = SocketAddr::from((std::net::Ipv4Addr::from(ip_u32), port));
    let _ = sock.send_to(pkt, addr);
}

#[inline]
fn pack_ipv4_target(ip: std::net::Ipv4Addr, port: u16) -> u64 {
    ((u32::from(ip) as u64) << 16) | (port as u64)
}

fn run_wasapi_capture_worker(
    device_id: String,
    is_loopback: bool,
    out_channels: u16,
    mut tx_ch: UdpAudioChannelTx,
    sock: Arc<UdpSocket>,
    peer_target: Arc<AtomicU64>,
    alive: Arc<AtomicBool>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _mmcss = MmcssGuard::enter_pro_audio();

        let Ok(device) = open_device_by_id(&device_id) else {
            return;
        };
        let Ok(audio_client) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
            return;
        };

        let base_loop_flag = if is_loopback {
            AUDCLNT_STREAMFLAGS_LOOPBACK
        } else {
            0
        };
        let autoconv_flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
            | AUDCLNT_STREAMFLAGS_NOPERSIST;

        let canonical_fmt = canonical_pcm_waveformat(out_channels);
        let mut event_guard: Option<HandleGuard> = None;
        let mut fallback_resampler: Option<NativeResampler> = None;

        let mut initialized = false;
        if let Ok(ev) = CreateEventW(None, false, false, PCWSTR::null()) {
            let hg = HandleGuard(ev);
            if audio_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    base_loop_flag | autoconv_flags | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    150_000, // 15 ms low-latency shared capture buffer
                    0,
                    &canonical_fmt,
                    None,
                )
                .is_ok()
                && audio_client.SetEventHandle(hg.0).is_ok()
            {
                event_guard = Some(hg);
                initialized = true;
            }
        }

        let audio_client = if initialized {
            audio_client
        } else {
            let Ok(ac2) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
                return;
            };
            if ac2
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    base_loop_flag | autoconv_flags,
                    150_000,
                    0,
                    &canonical_fmt,
                    None,
                )
                .is_ok()
            {
                initialized = true;
                ac2
            } else {
                let Ok(ac3) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
                    return;
                };
                let Ok(mix_ptr) = ac3.GetMixFormat() else {
                    return;
                };
                let _wf_guard = WaveFormatGuard(mix_ptr);
                let Some(info) = parse_wave_format(mix_ptr) else {
                    return;
                };
                if ac3
                    .Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        base_loop_flag | AUDCLNT_STREAMFLAGS_NOPERSIST,
                        200_000,
                        0,
                        mix_ptr,
                        None,
                    )
                    .is_err()
                {
                    return;
                }
                fallback_resampler = Some(NativeResampler::new(info));
                initialized = true;
                ac3
            }
        };

        if !initialized {
            return;
        }
        let Ok(capture_client) = audio_client.GetService::<IAudioCaptureClient>() else {
            return;
        };
        if audio_client.Start().is_err() {
            return;
        }

        let raw_chunk_bytes = if out_channels == 2 {
            SPEAKER_PAYLOAD_BYTES
        } else {
            MIC_PAYLOAD_BYTES
        };
        let mut pcm_accum: Vec<u8> = Vec::with_capacity(raw_chunk_bytes * 4);
        let mut resampled_tmp: Vec<[i16; 2]> = Vec::with_capacity(512);
        let mut adpcm_buf: Vec<u8> = Vec::with_capacity(SPEAKER_ADPCM_BYTES);
        let mut wire_pkt: Vec<u8> = Vec::with_capacity(SPEAKER_ADPCM_BYTES + 32);
        let mut adpcm_l = ImaAdpcmState::default();
        let mut adpcm_r = ImaAdpcmState::default();
        let mut silent_streak: u32 = 0;

        while alive.load(Ordering::Acquire) {
            if let Some(ref hg) = event_guard {
                let _ = WaitForSingleObject(hg.0, 25);
            } else {
                std::thread::sleep(Duration::from_millis(4));
            }
            if !alive.load(Ordering::Acquire) {
                break;
            }

            loop {
                let Ok(pkt_frames) = capture_client.GetNextPacketSize() else {
                    break;
                };
                if pkt_frames == 0 {
                    break;
                }

                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames: u32 = 0;
                let mut flags: u32 = 0;
                if capture_client
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                    .is_err()
                {
                    break;
                }
                if num_frames == 0 {
                    let _ = capture_client.ReleaseBuffer(0);
                    break;
                }

                let is_silent_flag = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0;
                if let Some(ref mut resampler) = fallback_resampler {
                    let byte_len = (num_frames as usize) * resampler.info.block_align;
                    resampled_tmp.clear();
                    if is_silent_flag || data_ptr.is_null() {
                        let est = ((num_frames as u64 * AUDIO_SAMPLE_RATE as u64)
                            / (resampler.info.sample_rate.max(1) as u64))
                            as usize;
                        resampled_tmp.resize(est, [0, 0]);
                    } else {
                        let raw = std::slice::from_raw_parts(data_ptr, byte_len);
                        resampler.convert_to_48k_stereo(raw, num_frames as usize, &mut resampled_tmp);
                    }
                    for &[l, r] in &resampled_tmp {
                        if out_channels == 2 {
                            pcm_accum.extend_from_slice(&l.to_le_bytes());
                            pcm_accum.extend_from_slice(&r.to_le_bytes());
                        } else {
                            let mono = ((l as i32 + r as i32) / 2) as i16;
                            pcm_accum.extend_from_slice(&mono.to_le_bytes());
                        }
                    }
                } else {
                    let byte_len = (num_frames as usize) * (out_channels as usize) * 2;
                    if is_silent_flag || data_ptr.is_null() {
                        pcm_accum.resize(pcm_accum.len() + byte_len, 0);
                    } else {
                        let raw = std::slice::from_raw_parts(data_ptr, byte_len);
                        pcm_accum.extend_from_slice(raw);
                    }
                }

                let _ = capture_client.ReleaseBuffer(num_frames);

                while pcm_accum.len() >= raw_chunk_bytes {
                    let frame_slice = &pcm_accum[..raw_chunk_bytes];
                    if is_loopback && is_pcm16_frame_silent(frame_slice) {
                        silent_streak = silent_streak.saturating_add(1);
                    } else {
                        silent_streak = 0;
                    }
                    if !is_loopback || silent_streak <= 12 {
                        if out_channels == 2 {
                            encode_stereo_adpcm_5ms(
                                frame_slice,
                                &mut adpcm_l,
                                &mut adpcm_r,
                                &mut adpcm_buf,
                            );
                        } else {
                            encode_mono_adpcm_5ms(frame_slice, &mut adpcm_l, &mut adpcm_buf);
                        }
                        tx_ch.seal_into(&adpcm_buf, &mut wire_pkt);
                        send_audio_datagram(&sock, &peer_target, &wire_pkt);
                    } else {
                        adpcm_l = ImaAdpcmState::default();
                        adpcm_r = ImaAdpcmState::default();
                    }
                    pcm_accum.drain(..raw_chunk_bytes);
                }
            }
        }

        let _ = audio_client.Stop();
    }
}

fn run_wasapi_render_worker(
    device_id: String,
    jitter: Arc<Mutex<AudioJitterBuffer>>,
    alive: Arc<AtomicBool>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _mmcss = MmcssGuard::enter_pro_audio();

        let Ok(device) = open_device_by_id(&device_id) else {
            return;
        };
        let Ok(audio_client) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
            return;
        };

        let stereo_fmt = canonical_pcm_waveformat(2);
        let autoconv_flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
            | AUDCLNT_STREAMFLAGS_NOPERSIST;

        let mut event_guard: Option<HandleGuard> = None;
        let mut initialized = false;
        if let Ok(ev) = CreateEventW(None, false, false, PCWSTR::null()) {
            let hg = HandleGuard(ev);
            if audio_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    autoconv_flags | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    180_000, // 18 ms low-latency shared render buffer
                    0,
                    &stereo_fmt,
                    None,
                )
                .is_ok()
                && audio_client.SetEventHandle(hg.0).is_ok()
            {
                event_guard = Some(hg);
                initialized = true;
            }
        }

        let audio_client = if initialized {
            audio_client
        } else {
            let Ok(ac2) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
                return;
            };
            if ac2
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    autoconv_flags,
                    180_000,
                    0,
                    &stereo_fmt,
                    None,
                )
                .is_err()
            {
                return;
            }
            ac2
        };

        let Ok(buffer_frames) = audio_client.GetBufferSize() else {
            return;
        };
        let Ok(render_client) = audio_client.GetService::<IAudioRenderClient>() else {
            return;
        };

        if buffer_frames > 0 {
            if let Ok(ptr) = render_client.GetBuffer(buffer_frames) {
                if !ptr.is_null() {
                    std::ptr::write_bytes(ptr, 0, (buffer_frames as usize) * 4);
                }
                let _ = render_client.ReleaseBuffer(buffer_frames, 0);
            }
        }
        if audio_client.Start().is_err() {
            return;
        }

        let mut scratch: Vec<[i16; 2]> = vec![[0i16; 2]; buffer_frames as usize];

        while alive.load(Ordering::Acquire) {
            if let Some(ref hg) = event_guard {
                let _ = WaitForSingleObject(hg.0, 20);
            } else {
                std::thread::sleep(Duration::from_millis(4));
            }
            if !alive.load(Ordering::Acquire) {
                break;
            }

            let Ok(padding) = audio_client.GetCurrentPadding() else {
                break;
            };
            let avail = buffer_frames.saturating_sub(padding) as usize;
            if avail == 0 {
                continue;
            }
            let n = avail.min(scratch.len());
            if let Ok(mut jb) = jitter.lock() {
                jb.pop_stereo_frames(&mut scratch[..n]);
            } else {
                scratch[..n].fill([0, 0]);
            }

            if let Ok(dst_ptr) = render_client.GetBuffer(n as u32) {
                if !dst_ptr.is_null() {
                    let dst_bytes = std::slice::from_raw_parts_mut(dst_ptr, n * 4);
                    for (i, &[l, r]) in scratch[..n].iter().enumerate() {
                        let lb = l.to_le_bytes();
                        let rb = r.to_le_bytes();
                        let o = i * 4;
                        dst_bytes[o] = lb[0];
                        dst_bytes[o + 1] = lb[1];
                        dst_bytes[o + 2] = rb[0];
                        dst_bytes[o + 3] = rb[1];
                    }
                }
                let _ = render_client.ReleaseBuffer(n as u32, 0);
            }
        }

        let _ = audio_client.Stop();
    }
}

// ============================================================================
// 8. SESSION AUDIO ORCHESTRATOR (HOT-TOGGLEABLE + ZERO-DRIVER VOICE RECORDER)
// ============================================================================

struct WorkerHandle {
    device_id: String,
    alive: Arc<AtomicBool>,
}

impl WorkerHandle {
    fn stop(&self) {
        self.alive.store(false, Ordering::Release);
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct BorderlessAudioSession {
    sock: Arc<UdpSocket>,
    local_udp_port: u16,
    peer_ip: std::net::Ipv4Addr,
    peer_udp_port: Arc<AtomicU16>,
    peer_target: Arc<AtomicU64>,
    keys: UdpAudioKeys,
    sess_alive: Arc<AtomicBool>,
    rx_started: AtomicBool,
    speaker_jitter: Arc<Mutex<AudioJitterBuffer>>,
    mic_jitter: Arc<Mutex<AudioJitterBuffer>>,
    voice_clip: Arc<Mutex<VoiceClipBuffer>>,
    workers: Mutex<SessionWorkers>,
}

#[derive(Default)]
struct SessionWorkers {
    tx_speaker_loopback: Option<WorkerHandle>,
    rx_speaker_render: Option<WorkerHandle>,
    tx_physical_mic: Option<WorkerHandle>,
    rx_mic_render: Option<WorkerHandle>,
}

#[derive(Debug, Clone, Default)]
pub struct AudioReconcileResult {
    pub local_mic_streaming_to_peer: bool,
    pub local_speaker_rendering_peer: bool,
    pub status_note: String,
}

impl BorderlessAudioSession {
    pub fn new(peer_ip_str: &str, master_seed: &[u8; 32], is_server: bool) -> Option<Arc<Self>> {
        let peer_ip: std::net::Ipv4Addr = peer_ip_str.parse().ok()?;
        let sock = UdpSocket::bind(("0.0.0.0", BORDERLESS_AUDIO_UDP_PORT))
            .or_else(|_| UdpSocket::bind(("0.0.0.0", 0)))
            .ok()?;
        let local_udp_port = sock.local_addr().ok()?.port();
        let _ = sock.set_read_timeout(Some(Duration::from_millis(350)));

        Some(Arc::new(Self {
            sock: Arc::new(sock),
            local_udp_port,
            peer_ip,
            peer_udp_port: Arc::new(AtomicU16::new(0)),
            peer_target: Arc::new(AtomicU64::new(0)),
            keys: UdpAudioKeys::derive(master_seed, is_server),
            sess_alive: Arc::new(AtomicBool::new(true)),
            rx_started: AtomicBool::new(false),
            speaker_jitter: Arc::new(Mutex::new(AudioJitterBuffer::new())),
            mic_jitter: Arc::new(Mutex::new(AudioJitterBuffer::new())),
            voice_clip: Arc::new(Mutex::new(VoiceClipBuffer::default())),
            workers: Mutex::new(SessionWorkers::default()),
        }))
    }

    #[inline]
    pub fn local_udp_port(&self) -> u16 {
        self.local_udp_port
    }

    pub fn start_voice_clip(&self) {
        if let Ok(mut vc) = self.voice_clip.lock() {
            vc.samples.clear();
            vc.samples.reserve(AUDIO_SAMPLE_RATE as usize * 15);
            vc.active = true;
        }
    }

    pub fn finish_voice_clip_to_wav(&self) -> Result<String, String> {
        let samples = if let Ok(mut vc) = self.voice_clip.lock() {
            vc.active = false;
            std::mem::take(&mut vc.samples)
        } else {
            return Err("Voice recorder lock error".to_string());
        };
        save_remote_voice_wav(&samples)
    }

    pub fn is_recording_voice_clip(&self) -> bool {
        self.voice_clip.lock().map(|g| g.active).unwrap_or(false)
    }

    pub fn send_firewall_pinhole_ping(&self) {
        let mut ping_tx = self.keys.sender(CH_PING);
        let mut pkt = Vec::with_capacity(24);
        ping_tx.seal_into(&[], &mut pkt);
        send_audio_datagram(&self.sock, &self.peer_target, &pkt);
    }

    fn ensure_rx_thread(self: &Arc<Self>) {
        if self
            .rx_started
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let me = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("quanamic-bl-audio-rx".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
                }
                let mut rx_cipher = me.keys.receiver();
                let mut ping_tx = me.keys.sender(CH_PING);
                let mut ping_buf = Vec::with_capacity(24);
                let mut buf = [0u8; 1400];
                let mut spk_dec = [[0i16; 2]; FRAME_SAMPLES_5MS];
                let mut mic_dec = [0i16; FRAME_SAMPLES_5MS];
                let mut last_ping = Instant::now();

                while me.sess_alive.load(Ordering::Acquire) {
                    match me.sock.recv_from(&mut buf) {
                        Ok((n, src)) => {
                            if let Some((ch, payload)) = rx_cipher.open_in_place(&mut buf[..n]) {
                                if let std::net::IpAddr::V4(v4) = src.ip() {
                                    if v4 == me.peer_ip {
                                        me.peer_target.store(
                                            pack_ipv4_target(v4, src.port()),
                                            Ordering::Release,
                                        );
                                    }
                                }
                                match ch {
                                    CH_SPEAKER_ADPCM => {
                                        if decode_stereo_adpcm_5ms(payload, &mut spk_dec) {
                                            if let Ok(mut jb) = me.speaker_jitter.lock() {
                                                jb.push_stereo_frames(&spk_dec);
                                            }
                                        }
                                    }
                                    CH_SPEAKER => {
                                        if let Ok(mut jb) = me.speaker_jitter.lock() {
                                            jb.push_stereo_le_bytes(payload);
                                        }
                                    }
                                    CH_MIC_ADPCM => {
                                        if decode_mono_adpcm_5ms(payload, &mut mic_dec) {
                                            if let Ok(mut vc) = me.voice_clip.lock() {
                                                if vc.active && vc.samples.len() < MAX_VOICE_REC_SAMPLES {
                                                    let cap = (MAX_VOICE_REC_SAMPLES - vc.samples.len())
                                                        .min(mic_dec.len());
                                                    vc.samples.extend_from_slice(&mic_dec[..cap]);
                                                }
                                            }
                                            if let Ok(mut jb) = me.mic_jitter.lock() {
                                                jb.push_mono_samples(&mic_dec);
                                            }
                                        }
                                    }
                                    CH_MIC => {
                                        if let Ok(mut vc) = me.voice_clip.lock() {
                                            if vc.active && vc.samples.len() < MAX_VOICE_REC_SAMPLES {
                                                for c in payload.chunks_exact(2) {
                                                    if vc.samples.len() >= MAX_VOICE_REC_SAMPLES {
                                                        break;
                                                    }
                                                    vc.samples.push(i16::from_le_bytes([c[0], c[1]]));
                                                }
                                            }
                                        }
                                        if let Ok(mut jb) = me.mic_jitter.lock() {
                                            jb.push_mono_le_bytes(payload);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Err(_) => {
                            if !me.sess_alive.load(Ordering::Acquire) {
                                break;
                            }
                        }
                    }

                    if last_ping.elapsed() >= Duration::from_millis(1200) {
                        let rec_on = me.is_recording_voice_clip();
                        let any_active = rec_on
                            || me
                                .workers
                                .lock()
                                .map(|w| {
                                    w.tx_speaker_loopback.is_some()
                                        || w.rx_speaker_render.is_some()
                                        || w.tx_physical_mic.is_some()
                                        || w.rx_mic_render.is_some()
                                })
                                .unwrap_or(false);
                        if any_active {
                            ping_tx.seal_into(&[], &mut ping_buf);
                            send_audio_datagram(&me.sock, &me.peer_target, &ping_buf);
                        }
                        last_ping = Instant::now();
                    }
                }
            });
    }

    pub fn reconcile(
        self: &Arc<Self>,
        peer_udp_port: u16,
        local_send_speaker: bool,
        local_want_mic: bool,
        peer_send_speaker: bool,
        peer_want_mic: bool,
    ) -> AudioReconcileResult {
        if peer_udp_port > 0 {
            self.peer_udp_port.store(peer_udp_port, Ordering::Release);
            self.peer_target.store(
                pack_ipv4_target(self.peer_ip, peer_udp_port),
                Ordering::Release,
            );
        }

        let rec_active = self.is_recording_voice_clip();
        let any_needed = local_send_speaker
            || local_want_mic
            || rec_active
            || peer_send_speaker
            || peer_want_mic;
        if any_needed {
            self.ensure_rx_thread();
            self.send_firewall_pinhole_ping();
        }

        let _ = inspect_and_prepare_local_audio(local_send_speaker, local_want_mic, true);
        let plan = compute_local_routing(local_send_speaker, local_want_mic);

        let effective_send_speaker =
            local_send_speaker && !peer_send_speaker && !plan.diag.single_cable_conflict;

        let mut res = AudioReconcileResult::default();
        let Ok(mut w) = self.workers.lock() else {
            return res;
        };

        // 1. Outbound Speaker Loopback (ADPCM 4:1 compressed -> Remote Speakers)
        let want_spk_tx_id = if effective_send_speaker {
            plan.speaker_loopback_id.clone()
        } else {
            None
        };
        Self::sync_worker(&mut w.tx_speaker_loopback, want_spk_tx_id, |dev_id, alive| {
            let tx_ch = self.keys.sender(CH_SPEAKER_ADPCM);
            let sock = Arc::clone(&self.sock);
            let target = Arc::clone(&self.peer_target);
            let _ = std::thread::Builder::new()
                .name("quanamic-bl-spk-tx".into())
                .stack_size(128 * 1024)
                .spawn(move || {
                    run_wasapi_capture_worker(dev_id, true, 2, tx_ch, sock, target, alive);
                });
        });

        // 2. Inbound Speaker Playback (Remote system audio -> This PC's physical Speakers)
        let remote_spk_dev = if peer_send_speaker {
            pick_remote_physical_speaker()
        } else {
            None
        };
        res.local_speaker_rendering_peer = remote_spk_dev.is_some();
        Self::sync_worker(
            &mut w.rx_speaker_render,
            remote_spk_dev.as_ref().map(|d| d.id.clone()),
            |dev_id, alive| {
                if let Ok(mut jb) = self.speaker_jitter.lock() {
                    *jb = AudioJitterBuffer::new();
                }
                let jb = Arc::clone(&self.speaker_jitter);
                let _ = std::thread::Builder::new()
                    .name("quanamic-bl-spk-rx".into())
                    .stack_size(128 * 1024)
                    .spawn(move || {
                        run_wasapi_render_worker(dev_id, jb, alive);
                    });
            },
        );

        // 3. Outbound Physical Mic Capture (ADPCM 4:1 compressed -> Remote Virtual Mic / Voice Clip)
        let phys_mic_dev = if peer_want_mic {
            pick_remote_physical_mic()
        } else {
            None
        };
        res.local_mic_streaming_to_peer = phys_mic_dev.is_some();
        if peer_want_mic {
            res.status_note = match phys_mic_dev {
                Some(ref d) => d.name.clone(),
                None => "Remote PC has no active microphone".to_string(),
            };
        } else if let Some(ref d) = remote_spk_dev {
            res.status_note = d.name.clone();
        }
        Self::sync_worker(
            &mut w.tx_physical_mic,
            phys_mic_dev.map(|d| d.id),
            |dev_id, alive| {
                let tx_ch = self.keys.sender(CH_MIC_ADPCM);
                let sock = Arc::clone(&self.sock);
                let target = Arc::clone(&self.peer_target);
                let _ = std::thread::Builder::new()
                    .name("quanamic-bl-mic-tx".into())
                    .stack_size(128 * 1024)
                    .spawn(move || {
                        run_wasapi_capture_worker(dev_id, false, 1, tx_ch, sock, target, alive);
                    });
            },
        );

        // 4. Inbound Mic Playback (Virtual cable if present, or driverless direct speaker Intercom!)
        let mic_target_id = if local_want_mic {
            plan.mic_playback_target_id.clone()
        } else {
            None
        };
        Self::sync_worker(&mut w.rx_mic_render, mic_target_id, |dev_id, alive| {
            if let Ok(mut jb) = self.mic_jitter.lock() {
                *jb = AudioJitterBuffer::new();
            }
            let jb = Arc::clone(&self.mic_jitter);
            let _ = std::thread::Builder::new()
                .name("quanamic-bl-vmic-rx".into())
                .stack_size(128 * 1024)
                .spawn(move || {
                    run_wasapi_render_worker(dev_id, jb, alive);
                });
        });

        res
    }

    fn sync_worker<F>(slot: &mut Option<WorkerHandle>, desired_device_id: Option<String>, spawn_fn: F)
    where
        F: FnOnce(String, Arc<AtomicBool>),
    {
        if let Some(ref cur) = slot {
            if Some(&cur.device_id) == desired_device_id.as_ref()
                && cur.alive.load(Ordering::Acquire)
            {
                return;
            }
            cur.stop();
        }
        *slot = None;
        if let Some(dev_id) = desired_device_id {
            let alive = Arc::new(AtomicBool::new(true));
            spawn_fn(dev_id.clone(), Arc::clone(&alive));
            *slot = Some(WorkerHandle {
                device_id: dev_id,
                alive,
            });
        }
    }

    pub fn shutdown(&self) {
        self.sess_alive.store(false, Ordering::Release);
        if let Ok(mut vc) = self.voice_clip.lock() {
            vc.active = false;
            vc.samples.clear();
            vc.samples.shrink_to_fit();
        }
        if let Ok(mut w) = self.workers.lock() {
            w.tx_speaker_loopback = None;
            w.rx_speaker_render = None;
            w.tx_physical_mic = None;
            w.rx_mic_render = None;
        }
        if self.local_udp_port > 0 {
            if let Ok(tmp) = UdpSocket::bind("127.0.0.1:0") {
                let _ = tmp.send_to(b"0", ("127.0.0.1", self.local_udp_port));
            }
        }
    }
}

impl Drop for BorderlessAudioSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_ima_adpcm_4to1_fidelity_and_packet_loss_immunity() {
        let mut st_l = ImaAdpcmState::default();
        let mut st_r = ImaAdpcmState::default();
        let mut adpcm1 = Vec::new();
        let mut adpcm2 = Vec::new();

        // Generate smooth 440 Hz & 880 Hz stereo sine waves across two 5 ms frames
        let mut pcm1 = Vec::with_capacity(SPEAKER_PAYLOAD_BYTES);
        let mut pcm2 = Vec::with_capacity(SPEAKER_PAYLOAD_BYTES);
        let mut orig2 = [[0i16; 2]; FRAME_SAMPLES_5MS];
        for i in 0..FRAME_SAMPLES_5MS {
            let t1 = (i as f32) / (AUDIO_SAMPLE_RATE as f32);
            let l1 = ((t1 * 440.0 * std::f32::consts::TAU).sin() * 18000.0) as i16;
            let r1 = ((t1 * 880.0 * std::f32::consts::TAU).sin() * 15000.0) as i16;
            pcm1.extend_from_slice(&l1.to_le_bytes());
            pcm1.extend_from_slice(&r1.to_le_bytes());

            let t2 = ((i + FRAME_SAMPLES_5MS) as f32) / (AUDIO_SAMPLE_RATE as f32);
            let l2 = ((t2 * 440.0 * std::f32::consts::TAU).sin() * 18000.0) as i16;
            let r2 = ((t2 * 880.0 * std::f32::consts::TAU).sin() * 15000.0) as i16;
            orig2[i] = [l2, r2];
            pcm2.extend_from_slice(&l2.to_le_bytes());
            pcm2.extend_from_slice(&r2.to_le_bytes());
        }

        encode_stereo_adpcm_5ms(&pcm1, &mut st_l, &mut st_r, &mut adpcm1);
        encode_stereo_adpcm_5ms(&pcm2, &mut st_l, &mut st_r, &mut adpcm2);
        assert_eq!(adpcm1.len(), SPEAKER_ADPCM_BYTES); // 246 B vs 960 B raw!

        // Simulate packet #1 being LOST on Wi-Fi: decode ONLY packet #2 cold!
        let mut dec2 = [[0i16; 2]; FRAME_SAMPLES_5MS];
        assert!(decode_stereo_adpcm_5ms(&adpcm2, &mut dec2));
        let max_err = orig2
            .iter()
            .zip(dec2.iter())
            .map(|(a, b)| (a[0] as i32 - b[0] as i32).abs().max((a[1] as i32 - b[1] as i32).abs()))
            .max()
            .unwrap_or(0);
        assert!(
            max_err < 350,
            "Self-contained ADPCM block must recover cleanly after packet loss (max_err={max_err})"
        );
    }

    #[test]
    fn unit_wav_encoder_produces_valid_44byte_riff_pcm_header() {
        let samples = vec![1000i16, -1000, 2500, -2500];
        let wav = encode_wav_mono_48k(&samples);
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]), 48_000);
        assert_eq!(u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]), 8);
    }

    #[test]
    fn unit_udp_audio_cipher_encrypts_adpcm_and_handles_out_of_order_and_replay() {
        let seed = sha256(b"quanamic-borderless-audio-test-seed");
        let client_keys = UdpAudioKeys::derive(&seed, false);
        let server_keys = UdpAudioKeys::derive(&seed, true);

        let mut spk_tx = client_keys.sender(CH_SPEAKER_ADPCM);
        let mut mic_tx = server_keys.sender(CH_MIC_ADPCM);
        let mut srv_rx = server_keys.receiver();
        let mut cli_rx = client_keys.receiver();

        let spk_adpcm: Vec<u8> = (0..SPEAKER_ADPCM_BYTES)
            .map(|i| ((i * 7 + 13) & 0xFF) as u8)
            .collect();
        let mut p1 = Vec::new();
        let mut p2 = Vec::new();
        let mut p3 = Vec::new();
        spk_tx.seal_into(&spk_adpcm, &mut p1);
        spk_tx.seal_into(&spk_adpcm, &mut p2);
        spk_tx.seal_into(&spk_adpcm, &mut p3);

        let mut p3_copy = p3.clone();
        let (ch3, dec3) = srv_rx.open_in_place(&mut p3_copy).expect("p3 valid");
        assert_eq!(ch3, CH_SPEAKER_ADPCM);
        assert_eq!(dec3, spk_adpcm.as_slice());

        let mut p1_copy = p1.clone();
        let (ch1, dec1) = srv_rx.open_in_place(&mut p1_copy).expect("p1 out-of-order valid");
        assert_eq!(ch1, CH_SPEAKER_ADPCM);
        assert_eq!(dec1, spk_adpcm.as_slice());

        let mut p1_replay = p1.clone();
        assert!(srv_rx.open_in_place(&mut p1_replay).is_none());

        let mut p2_tampered = p2.clone();
        p2_tampered[AUDIO_HDR_LEN + 5] ^= 0x40;
        assert!(srv_rx.open_in_place(&mut p2_tampered).is_none());

        let mic_adpcm: Vec<u8> = (0..MIC_ADPCM_BYTES)
            .map(|i| ((i * 3 + 5) & 0xFF) as u8)
            .collect();
        let mut m1 = Vec::new();
        mic_tx.seal_into(&mic_adpcm, &mut m1);
        let (mch, mdec) = cli_rx.open_in_place(&mut m1).expect("mic adpcm valid");
        assert_eq!(mch, CH_MIC_ADPCM);
        assert_eq!(mdec, mic_adpcm.as_slice());
    }

    #[test]
    fn unit_jitter_buffer_12ms_prebuffer_and_drift_snap() {
        let mut jb = AudioJitterBuffer::new();
        let mut out = [[0i16; 2]; 240];
        let mono_5ms = [12000i16; FRAME_SAMPLES_5MS];

        // 2 packets = 480 frames (< 576 prebuffer) -> priming outputs silence
        jb.push_mono_samples(&mono_5ms);
        jb.push_mono_samples(&mono_5ms);
        jb.pop_stereo_frames(&mut out);
        assert_eq!(out[0], [0, 0]);

        // 3rd packet = 720 frames (>= 576 = 12 ms!) -> immediately exits priming!
        jb.push_mono_samples(&mono_5ms);
        jb.pop_stereo_frames(&mut out);
        assert_eq!(out[32], [12000, 12000]);

        for _ in 0..40 {
            jb.push_mono_samples(&mono_5ms);
            assert!(jb.buffered_frames() <= JITTER_HARD_MAX_FRAMES);
        }
    }

    #[test]
    fn unit_native_resampler_converts_44k1_f32_to_48k_i16() {
        let info = NativeFormatInfo {
            sample_rate: 44_100,
            channels: 2,
            block_align: 8,
            kind: SampleKind::F32,
        };
        let mut rs = NativeResampler::new(info);
        let mut raw = Vec::with_capacity(441 * 8);
        for _ in 0..441 {
            raw.extend_from_slice(&0.5f32.to_le_bytes());
            raw.extend_from_slice(&(-0.5f32).to_le_bytes());
        }
        let mut out = Vec::new();
        rs.convert_to_48k_stereo(&raw, 441, &mut out);
        assert!((478..=482).contains(&out.len()));
        assert!((out[100][0] - 16384).abs() <= 2);
        assert!((out[100][1] + 16384).abs() <= 2);
    }

    #[test]
    fn unit_virtual_cable_classifier_detects_vbcable_and_spares_hdmi_realtek() {
        assert!(is_virtual_cable_name("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(is_virtual_cable_name("CABLE Output (VB-Audio Virtual Cable)"));
        assert!(!is_virtual_cable_name("Digital Audio (HDMI) (3- High Definition Audio Device)"));
        assert!(!is_virtual_cable_name("Speakers (Realtek(R) Audio)"));
    }
}

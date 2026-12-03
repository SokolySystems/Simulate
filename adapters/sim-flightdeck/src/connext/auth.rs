//! Garmin Connext (`com.garmin.connext`) record-layer handshake, MD5 challenge-response
//! Garmin Connext (`com.garmin.connext`) record-layer handshake, MD5 challenge-response
//! authentication, device capability advertisement, and service subscription wire records (`~/PanelConnect` & `~/avionics-link`).

use super::{DATA_KIND, encode_control_record, encode_data_record};

/// 11-byte greeting control body exchanged in both directions (`01 0f 00 02 ... 01 14`).
pub const GREETING_BODY: &[u8] = b"\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\x14";

/// Controller channel-open record body (`u32-LE {0, 0x102, 3, 1}`).
pub const CONTROLLER_START_BODY: &[u8] =
    b"\x00\x00\x00\x00\x02\x01\x00\x00\x03\x00\x00\x00\x01\x00\x00\x00";

/// Device channel-open record body (`u32-LE {0, 0x101, 4, 2}`).
pub const DEVICE_START_BODY: &[u8] =
    b"\x00\x00\x00\x00\x01\x01\x00\x00\x04\x00\x00\x00\x02\x00\x00\x00";
/// Panel handshake-counter request body (`03`/`0x12`).
pub const DEVICE_COUNTER_BODY: &[u8] =
    b"\x00\x00\x00\x00\x00\x03\x00\x00\x00\x01\x13\x00\x01\x00\x00\x00\x01\x12";

/// Controller handshake-counter reply body (`04`/`0x13`).
pub const CONTROLLER_COUNTER_BODY: &[u8] =
    b"\x00\x00\x00\x00\x00\x04\x00\x00\x00\x01\x13\x00\x02\x00\x00\x00\x01\x13";

/// Flight-plan service capability advertisement body (`src=0x00, svc=0x50, sub=0x1000`).
pub const FPL_CAPABILITY_BODY: &[u8] = b"\x2f\x91\x01\x00\x00\x10\x03";
const AUTH_SESSION_CONTROL: &[u8] =
    b"\x00\x00\x00\x00\x00\x00\x10\x00\x00\x01\x01\x01\x00\x10\x00\x00";
const REGISTRATION_START: &[u8] = b"\x00\x00\x00\x00\x00\x00\x20\x00\x00\x01\x00";
const SUBSCRIPTION_BODY: &[u8] = b"\
    \x00\x00\x00\x00\x02\x01\x00\x00\x03\x00\x00\x00\x01\x00\x00\x00\
    \x04\x10\x00\x00\x05\x10\x00\x00\x01\x50\x00\x10\x00\x50\x00\x10\
    \x02\x10\x00\x00\x0c\x10\x00\x00";
const REGISTRATION_BODY: &[u8] = b"\
    \x00\x00\x00\x00\x00\x00\x22\x00\x00\x01\x00\x01\x00\x22\x00\x00\
    \x00\x02\x30\x00\x00\x01\x05\x01\x02\x30\x00\x00\x00\x10\x30\x00\
    \x00\x01\x0f\x01\x10\x30\x00\x00\x00\x00\x10\x00\x00\x01\x0a\x01\
    \x00\x10\x00\x00\x00\x09\x10\x00\x00\x01\x0a\x01\x09\x10\x00\x00\
    \x01\x00\x20\x00\x00\x00\x02\x20\x00\x00\x01\x00\x01\x02\x20\x00\
    \x00\x00\x04\x20\x00\x00\x01\x00\x01\x04\x20\x00\x00\x00\x10\x20\
    \x00\x00\x01\x00\x01\x10\x20\x00\x00\x00\x00\x21\x00\x00\x01\x00\
    \x01\x00\x21\x00\x00\x00\x10\x21\x00\x00\x01\x00\x01\x10\x21\x00\
    \x00\x00\x00\x50\x00\x10\x01\x0a\x01\x00\x50\x00\x10\x00\x02\x50\
    \x00\x10\x01\x0a\x01\x02\x50\x00\x10\x00\x10\x50\x00\x10\x01\x0a\
    \x01\x10\x50\x00\x10\x00\x20\x50\x00\x10\x01\x0a\x01\x20\x50\x00\x10";
const CAPABILITIES: [(u16, u16); 55] = [
    (0x0000, 0),
    (0x0101, 0),
    (0x2001, 0),
    (0x2003, 0),
    (0x2005, 0),
    (0x2200, 0),
    (0x3000, 0),
    (0x3002, 0),
    (0x3010, 0),
    (0x3011, 0),
    (0x3012, 0),
    (0x3013, 0),
    (0x0000, 0x2000),
    (0x0010, 0x2000),
    (0x0011, 0x2000),
    (0x0020, 0x2000),
    (0x0030, 0x2000),
    (0x0040, 0x2000),
    (0x0050, 0x2000),
    (0x0060, 0x2000),
    (0x0070, 0x2000),
    (0x0080, 0x2000),
    (0x0090, 0x2000),
    (0x00a0, 0x2000),
    (0x00b0, 0x2000),
    (0x00b1, 0x2000),
    (0x1000, 0),
    (0x1006, 0),
    (0x1009, 0),
    (0x1007, 0),
    (0x1008, 0),
    (0x1010, 0),
    (0x1011, 0),
    (0x1012, 0),
    (0x1013, 0),
    (0x1014, 0),
    (0x1015, 0),
    (0x1016, 0),
    (0x1017, 0),
    (0x1018, 0),
    (0x1019, 0),
    (0x2000, 0),
    (0x2002, 0),
    (0x2004, 0),
    (0x2010, 0),
    (0x2100, 0),
    (0x2101, 0),
    (0x2110, 0),
    (0x5000, 0x1000),
    (0x5002, 0x1000),
    (0x5004, 0x1000),
    (0x5010, 0x1000),
    (0x5020, 0x1000),
    (0x0004, 0),
    (0x0002, 0),
];

/// Controller handshake & authorization lifecycle phase on a Garmin Connext link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnextHandshakePhase {
    /// Waiting for panel `01 0f 00 02 ... 01 14` greeting.
    #[default]
    AwaitGreeting = 0,
    /// Greeting echoed and controller channels opened; waiting for handshake counter or services.
    AwaitHandshake = 1,
    /// Handshake counter completed; ready to answer `src=0x02` challenges.
    AwaitAuthorization = 2,
    /// Challenge response sent; waiting for `src=0x04` accept token.
    AwaitAcceptance = 3,
    /// Accept token verified; waiting for `src=0x00` capability list to send `GRM_SALT`.
    AwaitCapabilities = 4,
    /// Authenticated (`GRM_SALT` & subscriptions sent); `FPN/RI` flight-plan writes accepted.
    Authenticated = 5,
}

impl ConnextHandshakePhase {
    /// Compact ASCII status string for diagnostics and UI badges.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AwaitGreeting => "await_greeting",
            Self::AwaitHandshake => "await_handshake",
            Self::AwaitAuthorization => "await_authorization",
            Self::AwaitAcceptance => "await_acceptance",
            Self::AwaitCapabilities => "await_capabilities",
            Self::Authenticated => "authenticated",
        }
    }
}

/// Challenge-response authorization material (`MD5(digest_seed || nonce)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnextAuthConfig {
    /// Link session slot (`9` on standard Flight Stream / GPS 175 / GTN Connext links).
    pub key_slot: u32,
    /// 48-byte MD5 digest prefix (`MD5(digest_seed || challenge16)`).
    pub digest_seed: [u8; 48],
    /// Optional `GRM_SALT` authorization payload sent after acceptance (`588` bytes when paired).
    pub authorization_blob: Vec<u8>,
}

impl ConnextAuthConfig {
    /// Computes `MD5(digest_seed || nonce16)` used for both challenge responses and accept tokens.
    #[must_use]
    pub fn digest(&self, nonce: &[u8; 16]) -> [u8; 16] {
        let mut msg = [0u8; 64];
        if let Some(head) = msg.get_mut(..48) {
            head.copy_from_slice(&self.digest_seed);
        }
        if let Some(tail) = msg.get_mut(48..64) {
            tail.copy_from_slice(nonce);
        }
        md5(&msg)
    }

    /// Encodes the 44-byte `src=0x03, svc=0x00` challenge response record.
    #[must_use]
    pub fn build_challenge_response(&self, challenge: &[u8; 16], nonce: &[u8; 16]) -> Vec<u8> {
        let mut body = Vec::with_capacity(36);
        body.extend_from_slice(&self.key_slot.to_le_bytes());
        body.extend_from_slice(&self.digest(challenge));
        body.extend_from_slice(nonce);
        encode_data_record(DATA_KIND, 0x03, 0x00, 0x0000, &body)
    }
}

/// Encodes the controller's greeting echo + channel-open (`{0, 0x102, 3, 1}`) burst.
#[must_use]
pub fn encode_controller_open() -> Vec<u8> {
    let mut out = encode_control_record(GREETING_BODY);
    out.extend_from_slice(&encode_data_record(
        DATA_KIND,
        0x00,
        0x00,
        0x0000,
        CONTROLLER_START_BODY,
    ));
    out
}

/// Encodes the virtual panel's counter request + device channel-open burst.
#[must_use]
pub fn encode_device_handshake() -> Vec<u8> {
    let mut out = encode_control_record(DEVICE_COUNTER_BODY);
    out.extend_from_slice(&encode_data_record(
        DATA_KIND,
        0x00,
        0x00,
        0x0000,
        DEVICE_START_BODY,
    ));
    out
}

/// Encodes the 55-entry device capability record (`src=0x00, svc=0x00, sub=0x0000`).
#[must_use]
pub fn encode_capability_record() -> Vec<u8> {
    let mut body = Vec::with_capacity(CAPABILITIES.len() * 4);
    for (identifier, subtype) in CAPABILITIES {
        body.extend_from_slice(&identifier.to_le_bytes());
        body.extend_from_slice(&subtype.to_le_bytes());
    }
    encode_data_record(DATA_KIND, 0x00, 0x00, 0x0000, &body)
}

/// Encodes the post-accept `GRM_SALT` + channel-open + session control burst.
#[must_use]
pub fn encode_authorization_material(blob: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if !blob.is_empty() {
        out.extend_from_slice(&encode_data_record(DATA_KIND, 0x01, 0x00, 0x0000, blob));
    }
    out.extend_from_slice(&encode_data_record(
        DATA_KIND,
        0x00,
        0x00,
        0x0000,
        CONTROLLER_START_BODY,
    ));
    out.extend_from_slice(&encode_control_record(AUTH_SESSION_CONTROL));
    out
}

/// Encodes the post-auth service registration burst (`REGISTRATION_START`, then
/// `REGISTRATION_BODY` + `SUBSCRIPTION_BODY`).
#[must_use]
pub fn encode_service_registration() -> [Vec<u8>; 2] {
    let first = encode_control_record(REGISTRATION_START);
    let mut second = encode_control_record(REGISTRATION_BODY);
    second.extend_from_slice(&encode_data_record(
        DATA_KIND,
        0x00,
        0x00,
        0x0000,
        SUBSCRIPTION_BODY,
    ));
    [first, second]
}

/// Encodes ForeFlight's `FPN` file-type negotiation record (`src=0x00, svc=0x50, sub=0x1000`).
#[must_use]
pub fn encode_fpl_filetype_negotiation() -> Vec<u8> {
    encode_data_record(DATA_KIND, 0x00, 0x50, 0x1000, FPL_CAPABILITY_BODY)
}

const MD5_SHIFTS: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
    14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15,
    21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

const MD5_K: [u32; 64] = [
    0xd76a_a478,
    0xe8c7_b756,
    0x2420_70db,
    0xc1bd_ceee,
    0xf57c_0faf,
    0x4787_c62a,
    0xa830_4613,
    0xfd46_9501,
    0x6980_98d8,
    0x8b44_f7af,
    0xffff_5bb1,
    0x895c_d7be,
    0x6b90_1122,
    0xfd98_7193,
    0xa679_438e,
    0x49b4_0821,
    0xf61e_2562,
    0xc040_b340,
    0x265e_5a51,
    0xe9b6_c7aa,
    0xd62f_105d,
    0x0244_1453,
    0xd8a1_e681,
    0xe7d3_fbc8,
    0x21e1_cde6,
    0xc337_07d6,
    0xf4d5_0d87,
    0x455a_14ed,
    0xa9e3_e905,
    0xfcef_a3f8,
    0x676f_02d9,
    0x8d2a_4c8a,
    0xfffa_3942,
    0x8771_f681,
    0x6d9d_6122,
    0xfde5_380c,
    0xa4be_ea44,
    0x4bde_cfa9,
    0xf6bb_4b60,
    0xbebf_bc70,
    0x289b_7ec6,
    0xeaa1_27fa,
    0xd4ef_3085,
    0x0488_1d05,
    0xd9d4_d039,
    0xe6db_99e5,
    0x1fa2_7cf8,
    0xc4ac_5665,
    0xf429_2244,
    0x432a_ff97,
    0xab94_23a7,
    0xfc93_a039,
    0x655b_59c3,
    0x8f0c_cc92,
    0xffef_f47d,
    0x8584_5dd1,
    0x6fa8_7e4f,
    0xfe2c_e6e0,
    0xa301_4314,
    0x4e08_11a1,
    0xf753_7e82,
    0xbd3a_f235,
    0x2ad7_d2bb,
    0xeb86_d391,
];

/// Pure-Rust RFC 1321 MD5 digest used for Garmin Connext link-layer challenge tokens.
#[must_use]
pub fn md5(input: &[u8]) -> [u8; 16] {
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = input.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) = (0x6745_2301_u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476);
    let (chunks, _) = padded.as_chunks::<64>();
    for chunk in chunks {
        let mut m = [0u32; 16];
        let (words, _) = chunk.as_chunks::<4>();
        for (slot, word_bytes) in m.iter_mut().zip(words) {
            *slot = u32::from_le_bytes(*word_bytes);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64usize {
            let (f, g) = if i < 16 {
                ((b & c) | ((!b) & d), i)
            } else if i < 32 {
                ((d & b) | ((!d) & c), (5 * i + 1) % 16)
            } else if i < 48 {
                (b ^ c ^ d, (3 * i + 5) % 16)
            } else {
                (c ^ (b | (!d)), (7 * i) % 16)
            };
            let k_i = MD5_K.get(i).copied().unwrap_or(0);
            let m_g = m.get(g).copied().unwrap_or(0);
            let s_i = MD5_SHIFTS.get(i).copied().unwrap_or(0);
            let sum = a.wrapping_add(f).wrapping_add(k_i).wrapping_add(m_g);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(sum.rotate_left(s_i));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    for (idx, word) in [a0, b0, c0, d0].into_iter().enumerate() {
        if let Some(dst) = out.get_mut((idx * 4)..(idx * 4 + 4)) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
    }
    out
}

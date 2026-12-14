//! Data Link ASCII Characters (DLAC) 6-bit packed text decoder for FIS-B Product 413 and TWGO.

const DLAC_ALPHABET: &[u8; 64] =
    b"\x03ABCDEFGHIJKLMNOPQRSTUVWXYZ\x1a\x09\x1e\x0a| !\"#$%&'()*+,-./0123456789:;<=>?";

/// A decoded textual weather report from FIS-B Product 413.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FisBTextReport {
    /// Report type token (`METAR`, `SPECI`, `TAF`, `PIREP`, `WINDS`, etc.).
    pub report_type: Option<String>,
    /// Station identifier (`KJFK`, `KDOV`, etc.).
    pub location: Option<String>,
    /// Raw UTC day/hour/minute issue token (`061651Z`).
    pub issue_time: Option<String>,
    /// Remaining text payload.
    pub text: String,
}

/// Decodes packed 6-bit DLAC bytes into UTF-8 text.
#[must_use]
pub fn decode_dlac_text(payload: &[u8]) -> String {
    let mut output = String::with_capacity(payload.len().saturating_mul(2));
    let mut accumulator = 0_u32;
    let mut available_bits = 0_u8;
    let mut pending_spaces = false;
    for &byte in payload {
        accumulator = (accumulator << 8) | u32::from(byte);
        available_bits = available_bits.wrapping_add(8);
        while available_bits >= 6 {
            available_bits = available_bits.saturating_sub(6);
            let symbol = ((accumulator >> available_bits) & 0x3f) as u8;
            append_symbol(&mut output, symbol, &mut pending_spaces);
            accumulator = if available_bits == 0 {
                0
            } else {
                accumulator & ((1_u32 << available_bits) - 1)
            };
        }
    }
    output
}

fn append_symbol(output: &mut String, symbol: u8, pending_spaces: &mut bool) {
    if *pending_spaces {
        for _ in 0..symbol.min(64) {
            output.push(' ');
        }
        *pending_spaces = false;
    } else if symbol == 28 {
        *pending_spaces = true;
    } else if let Some(&ch) = DLAC_ALPHABET.get(usize::from(symbol)) {
        output.push(char::from(ch));
    }
}

/// Splits a Product 413 DLAC payload into individual [`FisBTextReport`] items.
#[must_use]
pub fn decode_product_413_reports(payload: &[u8]) -> Vec<FisBTextReport> {
    decode_dlac_text(payload)
        .split(['\x1e', '\x03'])
        .filter_map(parse_report)
        .collect()
}

fn parse_report(raw: &str) -> Option<FisBTextReport> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut fields = trimmed.splitn(4, ' ');
    let report_type = nonempty(fields.next());
    let location = nonempty(fields.next());
    let issue_time = nonempty(fields.next());
    let text = fields.next().unwrap_or_default().trim().to_owned();
    if report_type.as_deref() == Some("TAF") && location.as_deref() == Some("AMD") {
        let mut sub = text.splitn(2, ' ');
        let time_tok = nonempty(sub.next());
        let body = sub.next().unwrap_or_default().trim().to_owned();
        return Some(FisBTextReport {
            report_type: Some("TAF AMD".to_owned()),
            location: issue_time,
            issue_time: time_tok,
            text: body,
        });
    }
    Some(FisBTextReport {
        report_type,
        location,
        issue_time,
        text,
    })
}

fn nonempty(value: Option<&str>) -> Option<String> {
    value.filter(|s| !s.is_empty()).map(str::to_owned)
}

/// Encodes ASCII text into packed 6-bit DLAC bytes (for tests and fixtures).
#[must_use]
pub fn encode_dlac_text(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut accumulator = 0_u32;
    let mut pending_bits = 0_u8;
    for ch in text.chars() {
        let sym = encode_symbol(ch);
        accumulator = (accumulator << 6) | u32::from(sym);
        pending_bits = pending_bits.wrapping_add(6);
        while pending_bits >= 8 {
            pending_bits = pending_bits.saturating_sub(8);
            bytes.push(((accumulator >> pending_bits) & 0xff) as u8);
        }
    }
    if pending_bits > 0 {
        bytes.push(((accumulator << (8 - pending_bits)) & 0xff) as u8);
    }
    bytes
}

fn encode_symbol(ch: char) -> u8 {
    match ch {
        '\x03' => 0,
        'A'..='Z' => (ch as u8) - b'A' + 1,
        '\x1a' => 27,
        '\x09' => 28,
        '\x1e' => 29,
        '\x0a' => 30,
        '|' => 31,
        ' '..='?' => ch as u8,
        _ => 0,
    }
}

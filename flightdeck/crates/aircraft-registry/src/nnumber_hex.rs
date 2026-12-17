//! Deterministic FAA US N-number to 24-bit ICAO Mode S hex encoder/formatter.

const BASE_ICAO_US: u32 = 0xA00001;
const SUFFIX_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
const RADIX_ONE_LETTER: u32 = 25;
const RADIX_TWO_LETTERS: u32 = 601;
const STRIDE_D1: u32 = 101_711;
const STRIDE_D2: u32 = 10_111;
const STRIDE_D3: u32 = 951;
const STRIDE_D4: u32 = 35;

fn suffix_index(ch: u8) -> Option<u32> {
    SUFFIX_ALPHABET
        .iter()
        .position(|c| *c == ch)
        .and_then(|idx| u32::try_from(idx).ok())
}

fn suffix_offset(letters: &[u8]) -> Option<u32> {
    match letters {
        [] => Some(0),
        [first] => suffix_index(*first).map(|idx| idx.saturating_add(1)),
        [first, second] => {
            let i1 = suffix_index(*first)?;
            let i2 = suffix_index(*second)?;
            Some(
                i1.saturating_mul(RADIX_ONE_LETTER)
                    .saturating_add(i2)
                    .saturating_add(2),
            )
        }
        _ => None,
    }
}

fn validate_and_split_nnumber(raw: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    let trimmed = raw.trim().to_ascii_uppercase();
    let suffix = trimmed.strip_prefix('N').unwrap_or(trimmed.as_str());
    let bytes = suffix.as_bytes();
    if bytes.is_empty() || bytes.len() > 5 {
        return None;
    }
    let first = *bytes.first()?;
    if !(b'1'..=b'9').contains(&first) {
        return None;
    }
    let mut digits = Vec::with_capacity(5);
    let mut letters = Vec::with_capacity(2);
    for &b in bytes {
        if b.is_ascii_digit() && letters.is_empty() {
            digits.push(b.saturating_sub(b'0'));
        } else if suffix_index(b).is_some() && letters.len() < 2 {
            letters.push(b);
        } else {
            return None;
        }
    }
    if digits.len() == 5 && !letters.is_empty() {
        return None;
    }
    if digits.len() == 4 && letters.len() > 1 {
        return None;
    }
    Some((digits, letters))
}

/// Computes the deterministic FAA 24-bit ICAO Mode S address (`A00001`..`ADF7C7`) for a US tail.
#[must_use]
pub fn nnumber_to_icao24(raw: &str) -> Option<u32> {
    let (digits, letters) = validate_and_split_nnumber(raw)?;
    let d1 = u32::from(*digits.first()?);
    let mut offset = d1.saturating_sub(1).saturating_mul(STRIDE_D1);

    if let Some(&d2) = digits.get(1) {
        offset = offset
            .saturating_add(RADIX_TWO_LETTERS)
            .saturating_add(u32::from(d2).saturating_mul(STRIDE_D2));
    }
    if let Some(&d3) = digits.get(2) {
        offset = offset
            .saturating_add(RADIX_TWO_LETTERS)
            .saturating_add(u32::from(d3).saturating_mul(STRIDE_D3));
    }
    if let Some(&d4) = digits.get(3) {
        offset = offset
            .saturating_add(RADIX_TWO_LETTERS)
            .saturating_add(u32::from(d4).saturating_mul(STRIDE_D4));
    }
    if let Some(&d5) = digits.get(4) {
        offset = offset
            .saturating_add(RADIX_ONE_LETTER)
            .saturating_add(u32::from(d5));
    } else if !letters.is_empty() {
        let letter_off = suffix_offset(&letters)?;
        offset = offset.saturating_add(letter_off);
    }

    Some(BASE_ICAO_US.saturating_add(offset))
}

/// Formats a 24-bit ICAO Mode S address as a 6-digit uppercase hex string, or parses octal/hex text.
#[must_use]
pub fn format_mode_s_hex(code: u32) -> String {
    format!("{code:06X}")
}

/// Decodes a Base-8 octal Mode S integer string (e.g. FAA `"50304523"`) into uppercase 6-digit hex.
#[must_use]
pub fn octal_mode_s_to_hex(octal: &str) -> Option<String> {
    let cleaned = octal.trim();
    if cleaned.is_empty() {
        return None;
    }
    u32::from_str_radix(cleaned, 8)
        .ok()
        .filter(|v| *v > 0 && *v <= 0xFF_FFFF)
        .map(format_mode_s_hex)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_known_faa_mode_s_hex() {
        assert_eq!(
            nnumber_to_icao24("N1").map(format_mode_s_hex).as_deref(),
            Some("A00001")
        );
        assert_eq!(
            nnumber_to_icao24("N172SP")
                .map(format_mode_s_hex)
                .as_deref(),
            Some("A12239")
        );
        assert_eq!(
            nnumber_to_icao24("N1988").map(format_mode_s_hex).as_deref(),
            Some("A18953")
        );
        assert_eq!(
            nnumber_to_icao24("N1000A")
                .map(format_mode_s_hex)
                .as_deref(),
            Some("A0070D")
        );
        assert_eq!(
            nnumber_to_icao24("N10000")
                .map(format_mode_s_hex)
                .as_deref(),
            Some("A00725")
        );
    }

    #[test]
    fn rejects_invalid_nnumbers() {
        assert_eq!(nnumber_to_icao24("N0"), None);
        assert_eq!(nnumber_to_icao24("N123I"), None);
        assert_eq!(nnumber_to_icao24("N123O"), None);
        assert_eq!(nnumber_to_icao24("N123456"), None);
        assert_eq!(nnumber_to_icao24("N1234AB"), None);
        assert_eq!(nnumber_to_icao24("N12345A"), None);
    }

    #[test]
    fn converts_faa_octal_to_hex() {
        assert_eq!(octal_mode_s_to_hex("50304523").as_deref(), Some("A18953"));
        assert_eq!(octal_mode_s_to_hex("50221071").as_deref(), Some("A12239"));
    }
}

//! Datamax I & W Class Programmer's Manual, Appendices F and G.
use super::super::linear::LinearField;
use crate::barcodes::code128::{auto_words, literal_words, Set, Token, ESCAPE_FNC_1};
use crate::elements::barcode_symbol::{BarcodeKind, PostalCode};
use crate::elements::label_element::LabelElement;

/// The initial subset selector is not data. Table G-1 assigns the same
/// numeric codewords to &A through &G across the three subsets.
pub(super) fn code128(data: &[u8]) -> Result<(Vec<u8>, String), String> {
    use Set::*;
    let (start, mut input) = match data {
        [b'A', tail @ ..] => (A, tail),
        [b'B', tail @ ..] => (B, tail),
        [b'C', tail @ ..] => (C, tail),
        // Keep automatic compaction for existing jobs without selectors.
        _ if !data.contains(&b'&') && data.is_ascii() => {
            let text = String::from_utf8_lossy(data);
            return Ok((auto_words(&text)?, text.into_owned()));
        }
        _ => (B, data),
    };
    let mut tokens = Vec::new();
    while let Some((&byte, tail)) = input.split_first() {
        input = tail;
        if byte == b'&'
            && let [escape @ b'A'..=b'G', rest @ ..] = tail
        {
            tokens.push(Token::Word(96 + (escape - b'A')));
            input = rest;
        } else if (96..=127).contains(&byte) {
            // In A, backtick through DEL stand for NUL through US. In B
            // those same words give lowercase letters and punctuation.
            tokens.push(Token::Word(byte - 32));
        } else {
            tokens.push(Token::Byte(byte));
        }
    }
    if tokens.is_empty() {
        return Err("DPL Code 128 has no data after its subset selector".into());
    }
    literal_words(Some(start), &tokens)
}

/// Random-weight data already contains its complete application identifiers
/// and values. It has no fixed 19-digit case-code field.
pub(super) fn random_weight(data: &str) -> Result<Vec<u8>, String> {
    if data.len() < 34 || !data.bytes().all(|b| b.is_ascii_digit()) {
        return Err("DPL random weight requires at least 34 decimal digits".into());
    }
    auto_words(&format!("{ESCAPE_FNC_1}{data}"))
}

pub(super) fn symbol(field: LinearField, kind: &[u8], data: &str) -> Result<LabelElement, String> {
    use BarcodeKind::*;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let symbol = match kind {
        b"I" | b"i" => {
            if !matches!(data.as_bytes(), [b'A'..=b'D', _, .., b'A'..=b'D']) {
                return Err("DPL Codabar requires A–D start and stop characters".into());
            }
            return field.codabar(data, false);
        }
        b"K" | b"k" => {
            let digits = data.strip_suffix('+').unwrap_or(data);
            if !(1..=14).contains(&digits.len()) {
                return Err("DPL Plessey requires 1–14 digits".into());
            }
            if digits.len() != data.len() {
                // Table F-1 adds a second M-11 after the normal M-10.
                // The encoder's combined scheme uses the opposite order.
                let checks = crate::barcodes::check_text::msi_mod10_then_11(digits.as_bytes())?;
                return field.symbol(Msi { check: b'A' }, &format!("{digits}{checks}"));
            }
            return field.symbol(Msi { check: b'B' }, digits);
        }
        b"M" | b"m" if data.len() == 2 => EanSupplement,
        b"N" | b"n" if data.len() == 5 => EanSupplement,
        b"M" | b"m" | b"N" | b"n" => return Err("invalid DPL UPC supplement length".into()),
        b"O" | b"o" => Code93,
        b"p" if matches!(data.len(), 5 | 9 | 11) && digits(data) => Postal(PostalCode::Postnet),
        b"p" => return Err("DPL Postnet requires 5, 9 or 11 digits".into()),
        b"W1G" | b"W1g" => {
            if !data.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
                return Err("DPL Code 11 requires digits or dashes".into());
            }
            Code11 { checks: 2 }
        }
        _ => {
            return Err(format!(
                "unsupported DPL bar code type {}",
                String::from_utf8_lossy(kind)
            ))
        }
    };
    field.symbol(symbol, data)
}

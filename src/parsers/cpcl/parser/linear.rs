//! CPCL for Link-OS pp. 40–42. Special values are single printer bytes,
//! including the values that stand in for NUL, LF and CR on a command line.
use crate::barcodes::code128::{literal_words, Set, Token};

pub(super) fn code128(kind: &str, raw: &[u8]) -> Result<(Vec<u8>, String), String> {
    let start = match kind {
        "128A" => Some(Set::A),
        "128B" => Some(Set::B),
        "128C" => Some(Set::C),
        _ => None,
    };
    let mut tokens = Vec::new();
    if kind.starts_with("UCCEAN") && raw.first() != Some(&134) {
        tokens.push(Token::Word(102));
    }
    for &byte in raw {
        if tokens.len() >= 2 * (32000 / 11) {
            return Err("Code 128 input too long".into());
        }
        tokens.push(match byte {
            0 => continue,
            1..=127 => Token::Byte(byte),
            128..=134 => Token::Word(byte - 32),
            135 => Token::Byte(0),
            136 => Token::Byte(b'\n'),
            137 => Token::Byte(b'\r'),
            _ => return Err("invalid CPCL Code 128 control byte".into()),
        });
    }
    literal_words(start, &tokens)
}

/// The space before a supplement is significant. It distinguishes its first
/// digit from a check digit at the end of the primary field.
pub(super) fn retail(
    field: crate::parsers::linear::LinearField,
    code: &str,
    data: &str,
) -> Result<Vec<crate::elements::label_element::LabelElement>, String> {
    use crate::parsers::retail::Retail;
    let bad = || format!("invalid CPCL {code} primary data or supplement");
    let mut parts = data.split_ascii_whitespace();
    let body = parts.next().ok_or_else(bad)?;
    let suffix = parts.next();
    let (name, expected) = if let Some(name) = code.strip_suffix('2') {
        (name, 2)
    } else if let Some(name) = code.strip_suffix('5') {
        (name, 5)
    } else {
        (code, 0)
    };
    let (kind, valid_lengths) = match name {
        "EAN13" => (Retail::Ean13, 12..=13),
        "EAN8" => (Retail::Ean8, 6..=8),
        "UPCA" => (Retail::Upca, 11..=12),
        "UPCE" => (Retail::Upce { check_digit: false }, 6..=7),
        _ => return Err(bad()),
    };
    if !valid_lengths.contains(&body.len())
        || !body.bytes().all(|b| b.is_ascii_digit())
        || suffix.map_or(0, str::len) != expected
        || parts.next().is_some()
    {
        return Err(bad());
    }
    let body = if matches!(kind, Retail::Ean8) && body.len() == 6 {
        format!("0{body}")
    } else {
        body.to_owned()
    };
    kind.pair(field, body, suffix)
}

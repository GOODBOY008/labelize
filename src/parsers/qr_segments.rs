//! Counted QR segments shared by frontends using N/A/B/K payload syntax.

use crate::elements::barcode_qr::{
    QrCharacterMode, QrEncoding, QrErrorCorrectionLevel as Ec, QrSegment, QrStructuredAppend,
};
use encoding_rs::SHIFT_JIS;

pub(super) struct ManualData {
    pub bytes: Vec<u8>,
    pub segments: Vec<QrSegment>,
}

impl ManualData {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum SegmentInput {
    Raw,
    UnicodeKanji,
    Hex,
}

pub(super) fn decode_hex(data: &[u8]) -> Result<Vec<u8>, String> {
    let (pairs, tail) = data.as_chunks::<2>();
    if !tail.is_empty() || !data.iter().all(u8::is_ascii_hexdigit) {
        return Err("QR hex-ASCII input must consist of hexadecimal byte pairs".into());
    }
    Ok(pairs
        .iter()
        .map(|pair| {
            let digit = |n| char::from(n).to_digit(16).unwrap() as u8;
            digit(pair[0]) << 4 | digit(pair[1])
        })
        .collect())
}

/// Consume the declared binary length before looking for a separator.
/// A single-segment field may declare more bytes than are present. In a
/// multi-segment stream the boundaries must be exact.
pub(super) fn manual(
    mut input: &[u8],
    separator: Option<u8>,
    format: SegmentInput,
) -> Result<ManualData, String> {
    use QrCharacterMode::*;
    let mut content = Vec::new();
    let mut segments = Vec::new();
    loop {
        if segments.len() >= 200 {
            return Err("too many QR segments".into());
        }
        let (&switch, body) = input.split_first().ok_or("missing QR segment")?;
        let mode = match switch.to_ascii_uppercase() {
            b'B' => Binary,
            b'N' => Numeric,
            b'A' => Alphanumeric,
            b'K' => Kanji,
            _ => return Err("invalid QR segment mode".into()),
        };
        let (value, tail) = if mode == Binary {
            let size = body
                .get(..4)
                .ok_or("QR binary segment requires a four-digit byte count")?;
            let count = decimal(size)? * if format == SegmentInput::Hex { 2 } else { 1 };
            let data = &body[4..];
            if data.is_empty() || (separator.is_some() && count > data.len()) {
                return Err("QR binary segment has an invalid byte count".into());
            }
            data.split_at(count.min(data.len()))
        } else {
            let end = separator.and_then(|sep| body.iter().position(|&b| b == sep));
            body.split_at(end.unwrap_or(body.len()))
        };
        if value.is_empty() {
            return Err("empty QR segment".into());
        }
        let hex = format == SegmentInput::Hex && matches!(mode, Kanji | Binary);
        let bytes = if hex {
            decode_hex(value)?
        } else if mode == Kanji && format == SegmentInput::UnicodeKanji {
            let text = std::str::from_utf8(value).map_err(|_| "invalid Unicode QR Kanji")?;
            let (encoded, _, errors) = SHIFT_JIS.encode(text);
            if errors {
                return Err("QR Kanji must be representable in Shift JIS".into());
            }
            encoded.into_owned()
        } else {
            value.to_vec()
        };
        content.extend_from_slice(if hex { &bytes } else { value });
        segments.push(QrSegment { mode, bytes });
        if tail.is_empty() || separator.is_none() {
            break;
        }
        if tail.first().copied() != separator {
            return Err("missing QR segment separator".into());
        }
        input = &tail[1..];
    }
    Ok(ManualData {
        bytes: content,
        segments,
    })
}

fn decimal(digits: &[u8]) -> Result<usize, String> {
    if !digits.iter().all(u8::is_ascii_digit) {
        return Err("invalid QR decimal field".into());
    }
    Ok(digits.iter().fold(0, |n, b| n * 10 + usize::from(b - b'0')))
}

/// D followed by two decimal fields, an unsigned hexadecimal byte and a comma.
pub(super) fn append_header(field: &[u8]) -> Result<QrStructuredAppend, String> {
    let Some([b'D', a, b, c, d, hi, lo, b',']) = field.get(..8) else {
        return Err("invalid QR structured append header".into());
    };
    let position = decimal(&[*a, *b])? as u8;
    let total = decimal(&[*c, *d])? as u8;
    if !(2..=16).contains(&total) || !(1..=total).contains(&position) {
        return Err("invalid QR structured append position or total".into());
    }
    let digit = |b: u8| char::from(b).to_digit(16).ok_or("invalid QR parity");
    let parity = ((digit(*hi)? << 4) | digit(*lo)?) as u8;
    Ok(QrStructuredAppend {
        position,
        total,
        parity,
    })
}

/// Keep the ordinary automatic text path for valid UTF-8. Otherwise store
/// the exact octets in a byte segment so display replacements never scan.
pub(super) fn automatic(data: &[u8], options: &mut QrEncoding) -> String {
    if let Ok(text) = std::str::from_utf8(data) {
        return text.to_owned();
    }
    options.segments.push(QrSegment {
        mode: QrCharacterMode::Binary,
        bytes: data.to_vec(),
    });
    String::from_utf8_lossy(data).into_owned()
}

/// Decode a correction level and an optional mask. The frontends handle
/// their different input switches and delimiters in the remainder.
pub(super) fn header<'a>(
    mut field: &'a [u8],
    options: &mut QrEncoding,
) -> Result<(Ec, &'a [u8]), String> {
    if field.starts_with(b"D") {
        options.structured_append = Some(append_header(field)?);
        field = &field[8..];
    }
    let (&indicator, mut rest) = field.split_first().ok_or("missing QR correction level")?;
    let level = match indicator {
        b'H' => Ec::H,
        b'Q' => Ec::Q,
        b'L' => Ec::L,
        _ => Ec::M,
    };
    if let [mask @ b'0'..=b'9', tail @ ..] = rest {
        options.mask = (*mask <= b'7').then_some(*mask - b'0');
        rest = tail;
    }
    Ok((level, rest))
}

pub(super) fn configured(
    data: &[u8],
    options: &mut QrEncoding,
    manual_input: bool,
    format: SegmentInput,
) -> Result<String, String> {
    if !manual_input || data.is_empty() {
        if format == SegmentInput::Hex {
            return Ok(automatic(&decode_hex(data)?, options));
        }
        return Ok(automatic(data, options));
    }
    let parsed = manual(data, Some(b','), format)?;
    let text = parsed.text();
    options.segments = parsed.segments;
    Ok(text)
}

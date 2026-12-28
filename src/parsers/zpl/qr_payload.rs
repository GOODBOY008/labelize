//! ^FD payload conventions for `^BQ` QR fields.
//!
//! Resolve field switches after variable substitution. Count binary
//! segments against printer bytes, including escaped delimiters and NULs.

use super::super::qr_segments::{append_header, manual, SegmentInput};
use crate::barcodes::qrcode::symbol_modules;
use crate::elements::barcode_qr::{
    BarcodeQrWithData, QrCharacterMode, QrEncoding, QrErrorCorrectionLevel,
};
use qrcode::{optimize::Parser, types::Mode};

/// Resolve the symbol once the payload, substitutions and label offsets
/// are known. Byte padding can leave a negative origin for the renderer.
pub(super) fn resolve_qr_layout(qr: &mut BarcodeQrWithData) {
    use QrErrorCorrectionLevel::{H, M, Q};

    // Even version 40-L cannot hold more than 7089 digits. Leave oversized
    // payloads to the renderer's normal error path without sizing them here.
    if qr.barcode.encoding.segments.is_empty() && (qr.data.is_empty() || qr.data.len() > 7089) {
        return;
    }
    let typeset = qr.position.calculate_from_bottom;
    let options = &qr.barcode.encoding;
    let boost = options.segments.is_empty()
        && options.structured_append.is_none()
        && qr.error_correction != H
        && Parser::new(qr.data.as_bytes())
            .all(|run| matches!(run.mode, Mode::Numeric | Mode::Alphanumeric));
    if !typeset && !boost && !qr.position.right_anchored {
        return;
    }
    let Some(side) = symbol_modules(&qr.data, qr.error_correction, options) else {
        return;
    };

    // Labelary treats the requested level as a minimum. For numeric and
    // alphanumeric fields, choose the strongest level that keeps this version.
    // Comparing actual versions also handles a truncated terminator at capacity.
    if boost {
        for level in [H, Q, M] {
            if level == qr.error_correction {
                break;
            }
            if symbol_modules(&qr.data, level, options) == Some(side) {
                qr.error_correction = level;
                break;
            }
        }
    }
    // The field spans a whole number of bytes in modules, excluding the
    // transparent quiet zone. ^FO keeps the vertical gap supplied by ^BY.
    let padding = (8 - side % 8) % 8 * qr.barcode.magnification;
    if typeset {
        qr.height = padding;
    }
    if qr.position.right_anchored {
        // The symbol origin reaches the left edge before the extra
        // byte padding is applied, just as on the typeset height axis.
        let width = side * qr.barcode.magnification;
        qr.position.x = qr.position.x.saturating_sub(width).max(0) - padding;
        qr.position.right_anchored = false;
    }
}

fn level(indicator: u8) -> Option<QrErrorCorrectionLevel> {
    use QrErrorCorrectionLevel::*;
    match indicator {
        b'H' => Some(H),
        b'Q' => Some(Q),
        b'M' => Some(M),
        b'L' => Some(L),
        _ => None,
    }
}

pub(super) fn command_level(value: &str) -> QrErrorCorrectionLevel {
    match value.as_bytes() {
        [] => QrErrorCorrectionLevel::Q,
        [byte] => level(byte.to_ascii_uppercase()).unwrap_or(QrErrorCorrectionLevel::M),
        _ => QrErrorCorrectionLevel::M,
    }
}

/// Read a UTF-8 field. For mixed input the returned text concatenates the
/// segments and the mode is Automatic. The byte-oriented printer path below
/// also accepts binary segments that are not UTF-8.
pub fn parse_qr_fd_payload(
    field: &str,
) -> Result<(String, QrErrorCorrectionLevel, QrCharacterMode), String> {
    let (bytes, ec, mode) = parse(field.as_bytes(), None, &mut QrEncoding::default(), true)?;
    let content = String::from_utf8(bytes)
        .map_err(|_| "qr barcode byte mode length splits a UTF-8 character")?;
    Ok((content, ec, mode))
}

pub(super) fn field_data(
    options: &mut QrEncoding,
    text: &str,
    raw: Option<&[u8]>,
    charset: i32,
) -> Result<(String, QrErrorCorrectionLevel), String> {
    let (bytes, ec, _) = parse(text.as_bytes(), raw, options, matches!(charset, 28..=30))?;
    if options.segments.is_empty() {
        return Ok((super::super::qr_segments::automatic(&bytes, options), ec));
    }
    // Labelary compacts a counted, all-digit byte field like a serial
    // number. Keep existing preview sizes when the command leaves encoding
    // options implicit. Explicit options and structured input retain B mode.
    if options.structured_append.is_none()
        && options.default_level.is_none()
        && options.mask.is_none()
        && matches!(options.segments.as_slice(), [segment] if segment.mode == QrCharacterMode::Binary)
        && bytes.iter().all(u8::is_ascii_digit)
    {
        options.segments[0].mode = QrCharacterMode::Numeric;
    }
    Ok((String::from_utf8_lossy(&bytes).into_owned(), ec))
}

fn parse(
    mut field: &[u8],
    raw: Option<&[u8]>,
    options: &mut QrEncoding,
    unicode: bool,
) -> Result<(Vec<u8>, QrErrorCorrectionLevel, QrCharacterMode), String> {
    let initial_len = field.len();
    use QrCharacterMode::*;
    let default = options.default_level.unwrap_or(QrErrorCorrectionLevel::H);
    if field.is_empty() {
        return Ok((Vec::new(), default, Automatic));
    }
    if field.starts_with(b"D")
        && (field.get(1).is_some_and(u8::is_ascii_digit) || field.get(7) == Some(&b','))
    {
        options.structured_append = Some(append_header(field)?);
        field = &field[8..];
    }
    let mixed = options.structured_append.is_some();
    // Accept a command-level fallback when the level was omitted in ^FD.
    // Keep the historical three-byte fallback for unknown format indicators.
    let (ec, is_manual, data) = match field {
        [input @ (b'A' | b'M'), b',', body @ ..] => (default, *input == b'M', body),
        [indicator, input, separator, body @ ..]
            if indicator.is_ascii() && input.is_ascii() && separator.is_ascii() =>
        {
            (level(*indicator).unwrap_or(default), *input == b'M', body)
        }
        _ => return Err("invalid qr barcode data prefix".into()),
    };
    // Prefixes are ASCII. Count bytes after the same prefix in the original
    // field, even when the decoded text contains replacement characters.
    let start = initial_len - data.len();
    let input = raw.and_then(|bytes| bytes.get(start..)).unwrap_or(data);
    if !is_manual || data.is_empty() {
        let mut bytes = input.to_vec();
        if mixed && bytes.iter().filter(|&&b| b == b',').count() >= 200 {
            return Err("too many QR segments".into());
        }
        bytes.retain(|&b| b != b'|' && !(mixed && b == b','));
        return Ok((bytes, ec, Automatic));
    }
    if !mixed && let Some((&switch, value)) = input.split_first() {
        // Legacy carrier fields use | as an alphanumeric separator and
        // expect automatic compaction after the separators are removed.
        let unknown = switch.is_ascii() && !matches!(switch, b'A' | b'B' | b'K' | b'N');
        if unknown || (switch == b'A' && value.contains(&b'|')) {
            let bytes = value.iter().copied().filter(|&b| b != b'|').collect();
            return Ok((bytes, ec, if unknown { Automatic } else { Alphanumeric }));
        }
    }
    let format = if unicode {
        SegmentInput::UnicodeKanji
    } else {
        SegmentInput::Raw
    };
    let parsed = manual(input, mixed.then_some(b','), format)?;
    let mode = match parsed.segments.as_slice() {
        [segment] => segment.mode,
        _ => Automatic,
    };
    options.segments = parsed.segments;
    Ok((parsed.bytes, ec, mode))
}

//! QR payload conventions for DPL W1D (manual-format) records.
use super::super::qr_segments::{configured, header, SegmentInput};
use crate::elements::barcode_qr::{QrEncoding, QrErrorCorrectionLevel};

/// The text-only helper cannot return structured-append metadata. Parse
/// complete DPL jobs to preserve the sequence and parity of each symbol.
pub fn resolve_dpl_qr_payload(data: &str) -> Result<(String, QrErrorCorrectionLevel), String> {
    if without_model(data.as_bytes()).starts_with(b"D") {
        return Err("DPL QR structured append requires a complete barcode field".into());
    }
    let mut options = QrEncoding::default();
    let parsed = field_data(data.as_bytes(), &mut options)?;
    if options
        .segments
        .iter()
        .any(|s| std::str::from_utf8(&s.bytes).is_err())
    {
        return Err("DPL QR binary input requires a complete barcode field".into());
    }
    Ok(parsed)
}

fn without_model(data: &[u8]) -> &[u8] {
    match data {
        [b'1' | b'2', b',', rest @ ..] => rest,
        [b'1' | b'2', b'H' | b'Q' | b'M' | b'L', ..] => &data[1..],
        _ => data,
    }
}

pub(super) fn field_data(
    raw: &[u8],
    options: &mut QrEncoding,
) -> Result<(String, QrErrorCorrectionLevel), String> {
    // Appendix G also shows compact records without commas, including
    // L8mK814081418142 and a384A384B. The latter uses the default M level.
    let raw = without_model(raw);
    let (level, rest) = match raw {
        [b'a' | b'm' | b'A', ..] | [] => (QrErrorCorrectionLevel::M, raw),
        _ => header(raw, options)?,
    };
    let (manual, format, data) = match rest {
        [mode @ (b'A' | b'a' | b'M' | b'm'), data @ ..] => {
            let format = if mode.is_ascii_lowercase() {
                SegmentInput::Hex
            } else {
                SegmentInput::Raw
            };
            (mode.eq_ignore_ascii_case(&b'M'), format, data)
        }
        _ => (false, SegmentInput::Raw, rest),
    };
    let data = data.strip_prefix(b",").unwrap_or(data);
    Ok((configured(data, options, manual, format)?, level))
}

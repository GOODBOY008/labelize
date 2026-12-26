//! QR configuration and data lines in CPCL barcode blocks.
use crate::elements::barcode_qr::{QrEncoding, QrErrorCorrectionLevel};

/// The text-only helper cannot return structured-append metadata. Parse
/// complete CPCL jobs to preserve the sequence and parity of each symbol.
pub fn resolve_cpcl_qr_payload(data: &str) -> Result<(String, QrErrorCorrectionLevel), String> {
    if data.starts_with('D') {
        return Err("CPCL QR structured append requires a complete barcode field".into());
    }
    field_data(data.as_bytes(), &mut QrEncoding::default())
}

pub(super) fn field_data(
    raw: &[u8],
    options: &mut QrEncoding,
) -> Result<(String, QrErrorCorrectionLevel), String> {
    use super::super::qr_segments::{configured, header, SegmentInput};
    if raw.is_empty() {
        return Ok((String::new(), QrErrorCorrectionLevel::M));
    }
    let (level, rest) = header(raw, options)?;
    let (manual, data) = match rest {
        [b'M' | b'm', b',', data @ ..] => (true, data),
        [b'A' | b'a', b',', data @ ..] | [b',', data @ ..] => (false, data),
        _ => return Err("invalid QR data format".into()),
    };
    Ok((configured(data, options, manual, SegmentInput::Raw)?, level))
}

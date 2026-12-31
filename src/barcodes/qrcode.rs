use image::{Rgba, RgbaImage};
use qrcode::bits::{encode_auto, Bits};
use qrcode::optimize::{total_encoded_len, Optimizer, Parser, Segment};
use qrcode::types::{EcLevel, Mode, QrError, QrResult, Version};
use qrcode::{canvas::Canvas, ec::construct_codewords};

use crate::elements::barcode_qr::{QrEncoding, QrErrorCorrectionLevel};

fn encoder_level(level: QrErrorCorrectionLevel) -> EcLevel {
    match level {
        QrErrorCorrectionLevel::L => EcLevel::L,
        QrErrorCorrectionLevel::M => EcLevel::M,
        QrErrorCorrectionLevel::Q => EcLevel::Q,
        QrErrorCorrectionLevel::H => EcLevel::H,
    }
}

/// Size the symbol with the same segmentation as the renderer, without
/// constructing error-correction codewords, evaluating masks or drawing it.
pub(crate) fn symbol_modules(
    content: &str,
    level: QrErrorCorrectionLevel,
    options: &QrEncoding,
) -> Option<i32> {
    codewords(content.as_bytes(), encoder_level(level), options)
        .ok()
        .map(|(version, _)| i32::from(version.width()))
}

fn codewords(data: &[u8], ec: EcLevel, options: &QrEncoding) -> QrResult<(Version, Vec<u8>)> {
    if !options.segments.is_empty() || options.structured_append.is_some() {
        return super::qr_segments::codewords(data, ec, options);
    }
    if data.len() > 7089 {
        return Err(QrError::DataTooLong);
    }
    let bits = encode_payload(data, ec)?;
    Ok((bits.version(), bits.into_bytes()))
}

/// Generate a QR code image using a proper QR code encoder.
pub fn encode(
    content: &str,
    magnification: i32,
    ec_level: QrErrorCorrectionLevel,
) -> Result<RgbaImage, String> {
    encode_with_options(content, magnification, ec_level, &QrEncoding::default())
}

/// Encode a Model 2 symbol. Explicit segments carry their own data bytes.
pub fn encode_with_options(
    content: &str,
    magnification: i32,
    ec_level: QrErrorCorrectionLevel,
    options: &QrEncoding,
) -> Result<RgbaImage, String> {
    if content.is_empty() && options.segments.is_empty() {
        return Err("QR code: empty content".to_string());
    }

    let mag = magnification.max(1) as u32;

    let ec = encoder_level(ec_level);

    let (version, words) = codewords(content.as_bytes(), ec, options)
        .map_err(|e| format!("QR code encoding failed: {}", e))?;
    let side = version.width() as u32;
    let (data, ecc) = construct_codewords(&words, version, ec)
        .map_err(|e| format!("QR code encoding failed: {e}"))?;
    let mut canvas = Canvas::new(version, ec);
    canvas.draw_all_functional_patterns();
    canvas.draw_data(&data, &ecc);
    let modules = match options.mask {
        Some(index) => super::qr_mask::explicit(canvas, index)?,
        None => super::qr_mask::select(&canvas, side as usize),
    };

    // Render to image with quiet zone — ZPL ^BQ includes a 4-module quiet zone
    let quiet_zone = u32::from(crate::margins::QR.encoder_modules[0]);
    let img_side = (side + 2 * quiet_zone).saturating_mul(mag);
    let mut img = super::checked_image(img_side, img_side)?;

    let black = Rgba([0, 0, 0, 255]);
    for (idx, &color) in modules.iter().enumerate() {
        let row = idx as u32 / side;
        let col = idx as u32 % side;
        if color == qrcode::types::Color::Dark {
            let px = (col + quiet_zone) * mag;
            let py = (row + quiet_zone) * mag;
            for dy in 0..mag {
                for dx in 0..mag {
                    if px + dx < img_side && py + dy < img_side {
                        img.put_pixel(px + dx, py + dy, black);
                    }
                }
            }
        }
    }

    Ok(img)
}

// A greedy left-to-right merge can spend a short digit run on the preceding
// Byte segment before it sees a longer alphanumeric span on the right.
fn encode_payload(data: &[u8], ec: EcLevel) -> QrResult<Bits> {
    let original = encode_auto(data, ec)?;
    // Versions 1–9 share character-count widths. Leave the other version
    // groups and the dependency's multibyte/Kanji decisions alone.
    let Version::Normal(max_version @ 1..=9) = original.version() else {
        return Ok(original);
    };
    if !data.is_ascii() {
        return Ok(original);
    }

    let mut runs: Vec<_> = Parser::new(data).collect();
    let mut previous_byte = None;
    let mut changed = false;
    for end in 0..runs.len() {
        if runs[end].mode != Mode::Byte {
            continue;
        }
        if let Some(start) = previous_byte.replace(end) {
            // At least two distinct runs (digits and alphanumerics) bounded
            // on both sides by data that requires Byte mode.
            if end - start >= 3 {
                changed |= fold_mixed_runs(&mut runs[start..=end]);
            }
        }
    }
    if !changed {
        return Ok(original);
    }

    // Present the whole span to the greedy optimizer, including its first digits.
    runs.dedup_by(|next, prev| {
        if prev.mode != next.mode {
            return false;
        }
        prev.end = next.end;
        true
    });
    let segments: Vec<_> = Optimizer::new(runs.into_iter(), original.version()).collect();
    let needed = total_encoded_len(&segments, original.version());
    for number in 1..=max_version {
        let mut bits = Bits::new(Version::Normal(number));
        if needed <= bits.max_len(ec)? {
            bits.push_segments(data, segments.into_iter())?;
            bits.push_terminator(ec)?;
            return Ok(bits);
        }
    }
    // Never enlarge a symbol just to match a different segmentation.
    Ok(original)
}

/// Classify short runs from both byte boundaries before joining them.
/// The run thresholds follow the Okapi heuristic for versions 1–9
/// (see the QR segmentation probes in docs/RENDERING_NOTES.md).
/// Switching back to the same mode costs an extra segment header.
fn fold_mixed_runs(runs: &mut [Segment]) -> bool {
    use Mode::{Alphanumeric, Byte, Numeric};

    let mut changed = false;
    for _ in 0..2 {
        for i in 1..runs.len() - 1 {
            let previous = runs[i - 1].mode;
            let returns = previous == runs[i + 1].mode;
            let min_len = match (previous, runs[i].mode, returns) {
                (Byte, Numeric, false) => 3,
                (Byte, Numeric, true) => 4,
                (Byte, Alphanumeric, false) => 4,
                (Byte, Alphanumeric, true) => 7,
                (Alphanumeric, Numeric, false) => 6,
                (Alphanumeric, Numeric, true) => 9,
                _ => continue,
            };
            if runs[i].end - runs[i].begin < min_len {
                runs[i].mode = previous;
                changed = true;
            }
        }
        // The second pass works from the other end and restores byte order.
        runs.reverse();
    }
    changed
}

use crate::elements::barcode_128::BarcodeMode;
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::text_alignment::TextAlignment;

pub fn split_command<'a>(command: &'a str, prefix: &str) -> Vec<&'a str> {
    let data = &command[prefix.len()..];
    data.split(',').collect()
}

pub fn command_text<'a>(command: &'a str, prefix: &str) -> &'a str {
    &command[prefix.len()..]
}

// ZPL single-letter parameters are case-insensitive on Zebra printers and in
// Labelary (verified pixel-identical for lowercase vs uppercase n/r/i/b, y,
// l/r/j/c and u/a/d), so every converter here folds its letter to uppercase.

pub fn to_field_orientation(b: u8) -> FieldOrientation {
    match b.to_ascii_uppercase() {
        b'N' => FieldOrientation::Normal,
        b'R' => FieldOrientation::Rotated90,
        b'I' => FieldOrientation::Rotated180,
        b'B' => FieldOrientation::Rotated270,
        _ => FieldOrientation::Normal,
    }
}

pub fn to_field_alignment(s: &str) -> Option<FieldAlignment> {
    match s.trim().parse::<i32>() {
        Ok(0) => Some(FieldAlignment::Left),
        Ok(1) => Some(FieldAlignment::Right),
        Ok(2) => Some(FieldAlignment::Auto),
        _ => None,
    }
}

pub fn to_text_alignment(b: u8) -> TextAlignment {
    match b.to_ascii_uppercase() {
        b'L' => TextAlignment::Left,
        b'R' => TextAlignment::Right,
        b'J' => TextAlignment::Justified,
        b'C' => TextAlignment::Center,
        _ => TextAlignment::Left,
    }
}

pub fn to_barcode_mode(b: u8) -> BarcodeMode {
    match b.to_ascii_uppercase() {
        b'U' => BarcodeMode::Ucc,
        b'A' => BarcodeMode::Automatic,
        b'D' => BarcodeMode::Ean,
        _ => BarcodeMode::No,
    }
}

pub fn to_bool_field(b: u8) -> bool {
    b.eq_ignore_ascii_case(&b'Y')
}

pub fn to_positive_int(s: &str) -> Option<i32> {
    s.trim().parse::<f64>().ok().map(|v| v.abs().round() as i32)
}

/// Like [`to_positive_int`] but tolerates leading garbage before the number, matching
/// printer/Labelary leniency for malformed numeric parameters (e.g. `^FOB50,660` -> x=50,
/// observed verbatim in courier-generated ZPL). Strict parse is tried first so well-formed
/// input is unaffected.
pub fn to_positive_int_lenient(s: &str) -> Option<i32> {
    let t = s.trim();
    to_positive_int(t).or_else(|| {
        let start = t.find(|c: char| c.is_ascii_digit())?;
        let digits: String = t[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        to_positive_int(&digits)
    })
}

pub fn parse_int(s: &str) -> Option<i32> {
    s.trim().parse::<i32>().ok()
}

pub fn parse_float(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok()
}

pub fn parse_int_ceil(s: &str) -> Option<i32> {
    s.trim().parse::<f64>().ok().map(|v| v.ceil() as i32)
}

// ── ^MU-aware variants ───────────────────────────────────────────────────────
// `scale` is dots-per-unit per ^MU, exactly 1.0 while ^MU is inactive -- then each
// helper delegates to its unscaled counterpart so existing behaviour is untouched.
// Non-dot units are fractional by nature (^FO37.5,5 in mm), hence parse-then-round.

pub fn parse_int_scaled(s: &str, scale: f64) -> Option<i32> {
    if scale == 1.0 {
        return parse_int(s);
    }
    parse_float(s).map(|v| (v * scale).round() as i32)
}

pub fn parse_int_ceil_scaled(s: &str, scale: f64) -> Option<i32> {
    if scale == 1.0 {
        return parse_int_ceil(s);
    }
    parse_float(s).map(|v| (v * scale).ceil() as i32)
}

pub fn to_positive_int_scaled(s: &str, scale: f64) -> Option<i32> {
    if scale == 1.0 {
        return to_positive_int(s);
    }
    parse_float(s).map(|v| (v.abs() * scale).round() as i32)
}

// Accept fractional layout parameters in dots as well as physical units.
// Keep ratios and counts on their existing, separate conversion paths.
pub fn layout_dots(value: &str, scale: f64) -> Option<i32> {
    let dots = parse_float(value)? * scale;
    // Half dots round toward positive infinity before ^LH / ^FO / ^FT
    // discard the sign. ^LS and ^LT keep the same signed rounding.
    dots.is_finite().then(|| (dots + 0.5).floor() as i32)
}

pub fn to_positive_int_lenient_scaled(s: &str, scale: f64) -> Option<i32> {
    if let Some(dots) = layout_dots(s, scale) {
        return Some(dots.saturating_abs());
    }
    if scale == 1.0 {
        return to_positive_int_lenient(s);
    }
    let t = s.trim();
    to_positive_int_scaled(t, scale).or_else(|| {
        let start = t.find(|c: char| c.is_ascii_digit())?;
        let digits: String = t[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        to_positive_int_scaled(&digits, scale)
    })
}

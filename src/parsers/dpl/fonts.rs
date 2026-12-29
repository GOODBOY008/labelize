//! DPL font metrics: the internal bit-mapped fonts 0-8 (Table C-2, 203
//! dpi cells) and the smooth font 9 point-size table. Nothing
//! imports the Zebra matrices.

use crate::elements::font_face::FontFace;

pub struct DplFont {
    /// Character cell height in dots at 1x.
    pub height: f64,
    /// Character cell width in dots at 1x.
    pub width: f64,
    pub face: FontFace,
}

/// Resolve the internal bit-mapped font `0`-`8` (Table C-2, 203 dpi).
/// Fonts 3-6 carry uppercase-only character sets; font 7 is OCR-A and
/// font 8 OCR-B.
pub fn bitmap_font(b: u8) -> Option<DplFont> {
    let cell = |h: f64, w: f64| DplFont {
        height: h,
        width: w,
        face: FontFace::BitmapMono,
    };
    match b {
        b'0' => Some(cell(7.0, 5.0)),
        b'1' => Some(cell(13.0, 7.0)),
        b'2' => Some(cell(18.0, 10.0)),
        b'3' => Some(cell(27.0, 14.0)),
        b'4' => Some(cell(36.0, 18.0)),
        b'5' => Some(cell(52.0, 18.0)),
        b'6' => Some(cell(64.0, 32.0)),
        b'7' => Some(cell(32.0, 15.0)),
        b'8' => Some(cell(28.0, 15.0)),
        _ => None,
    }
}

/// Appendix C, tables C-2 through C-5. The separation column is part of
/// the advance, not the glyph body. At 300 and 600 dpi the printer uses
/// different native matrices, not a fractional 203 dpi bitmap.
pub(crate) fn bitmap_metrics(id: u8, dpmm: f64) -> (DplFont, f64) {
    let index = usize::from(id - b'0');
    let mut font = bitmap_font(id).unwrap();
    let (gap, factor) = match dpmm.round() as i32 {
        12 | 24 => {
            let (h, w, g) = [
                (10., 7., 1.),
                (19., 10., 3.),
                (27., 15., 3.),
                (40., 21., 3.),
                (53., 27., 4.),
                (77., 27., 4.),
                (95., 47., 6.),
                (47., 22., 7.),
                (41., 22., 7.),
            ][index];
            font.height = h;
            font.width = w;
            (g, if dpmm > 18. { 2. } else { 1. })
        }
        _ => ([1., 2., 2., 2., 3., 3., 4., 5., 5.][index], dpmm / 8.),
    };
    let advance = (font.width + gap) / font.width;
    font.width *= factor;
    font.height *= factor;
    (font, advance)
}

/// Internal CG Triumvirate size codes from Table C-6. Availability of
/// the smallest and largest sizes depends on the selected printhead.
pub fn smooth_font_points(eee: &str) -> Option<f64> {
    match eee.to_ascii_uppercase().as_str() {
        "A04" => Some(4.),
        "A05" | "000" => Some(5.),
        "A06" | "001" => Some(6.),
        "A08" | "002" => Some(8.),
        "A10" | "003" => Some(10.),
        "A12" | "004" => Some(12.),
        "A14" | "005" => Some(14.),
        "A18" | "006" => Some(18.),
        "A24" | "007" => Some(24.),
        "A30" | "008" => Some(30.),
        "A36" | "009" => Some(36.),
        "A48" | "010" => Some(48.),
        "A72" => Some(72.),
        _ => None,
    }
}

/// Format record fields c and d span 1–61 for human-readable fonts.
/// Barcode modules have a separate resolution-dependent range.
pub(super) fn text_multiplier(ch: u8) -> f64 {
    f64::from(match ch {
        b'1'..=b'9' => ch - b'0',
        b'A'..=b'Z' => ch - b'A' + 10,
        b'a'..=b'z' => ch - b'a' + 36,
        _ => 1,
    })
}

/// Base-25 multiplier digit: `1`-`9` are 1-9, `A`-`O` are 10-24. A `0`
/// selects the command's default and reports 0 — callers substitute their
/// own default.
pub fn multiplier(ch: u8) -> f64 {
    match ch {
        b'0' => 0.0,
        b'1'..=b'9' => (ch - b'0') as f64,
        b'A'..=b'O' => (ch - b'A' + 10) as f64,
        b'a'..=b'o' => (ch - b'a' + 10) as f64,
        _ => 1.0,
    }
}

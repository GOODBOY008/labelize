//! TSPL resident font metrics (the `TEXT` command's font numbers 1-8 and
//! the Asian bitmap faces `TST24.BF2`-style).
//!
//! Like EPL, TSPL fonts are bitmap cells sized in dots; the parser maps each
//! font to a cell size plus a [`FontFace`] rendering class and hands the
//! renderer fully precomputed dimensions. TSPL owns its table here — nothing
//! imports the Zebra font matrices.

use crate::elements::{
    field_orientation::FieldOrientation, font::FontInfo, font_face::FontFace, text_flow::TextCell,
};

/// TSPL2 outlines are sized in points. The built-in Roman face takes its
/// aspect ratio from the font. Bitmap fonts retain integer magnification.
pub(super) fn text_font(
    name: &str,
    orientation: FieldOrientation,
    x: &str,
    y: &str,
    dpmm: i32,
) -> Result<FontInfo, String> {
    let key = name.trim().to_ascii_uppercase();
    let (face, width, height) = if key == "0" || key.ends_with(".TTF") {
        let points = |s: &str| {
            let pt = super::parser::parse_f64_arg(s).ok_or("invalid TSPL font point size")?;
            let dots = (pt * 25.4 * f64::from(dpmm) / 72.).round();
            if !pt.is_finite() || pt <= 0. || dots > 32000. {
                return Err("TSPL font size is out of range");
            }
            Ok(dots.max(1.))
        };
        let height = points(y)?;
        let width = if name.eq_ignore_ascii_case("ROMAN.TTF") {
            height
        } else {
            points(x)?
        };
        (FontFace::CondensedBold, width, height)
    } else {
        let font = bitmap(&key, dpmm);
        let factor = |s: &str| f64::from(super::parser::parse_i32_arg(s).unwrap_or(1).clamp(1, 10));
        (
            font.face,
            font.base_width * factor(x),
            font.base_height * factor(y),
        )
    };
    let advance_mult = match key.as_str() {
        "1.EFT" | "2.EFT" | "3.EFT" | "4.EFT" | "5.EFT" if dpmm < 12 => {
            let body = bitmap(&key, dpmm).base_width;
            1. + (if key == "5.EFT" { 4. } else { 2. }) / body
        }
        "D.FNT" | "G.FNT" => 1.2,
        "E8.FNT" => 20. / 15.,
        "F.FNT" => 16. / 13.,
        "H8.FNT" => 19. / 13.,
        _ => 1.,
    };
    Ok(FontInfo {
        name: name.to_owned(),
        advance_mult,
        dedot_zero: matches!(key.as_str(), "E8.FNT" | "H8.FNT"),
        face,
        width,
        height,
        orientation,
        resources: None,
    })
}

/// Native cap and baseline for resident emulation files listed for
/// both TEXT and BLOCK in the TSPL2 guide, pp. 114 and 118.
pub(super) fn emulated_cell(font: &FontInfo) -> Option<TextCell> {
    let key = font.name.to_ascii_uppercase();
    let (cap, baseline, h) = match key.as_str() {
        "A.FNT" => (7., 7., 9.),
        "D.FNT" => (14., 14., 18.),
        "E8.FNT" => (20., 23., 28.),
        "F.FNT" => (21., 21., 26.),
        "G.FNT" => (48., 48., 60.),
        "H8.FNT" => (21., 21., 21.),
        _ => return None,
    };
    let scale = font.height as f32 / h;
    Some(TextCell {
        baseline: baseline * scale,
        cap_height: cap * scale,
        proportional_unit: 0.,
        uppercase_ocr: key == "H8.FNT",
    })
}

pub struct TsplFont {
    /// Cell width in dots at 1x (the full-width advance for Asian fonts).
    pub base_width: f64,
    /// Cell height in dots at 1x.
    pub base_height: f64,
    pub face: FontFace,
}

/// Resolve a TSPL `TEXT`/`BLOCK` font identifier (case-insensitive; quotes
/// already stripped by the argument splitter). Unknown fonts fall back to
/// font 1, the TSC default.
pub fn resident_font(name: &str) -> TsplFont {
    bitmap(&name.trim().to_ascii_uppercase(), 8)
}

fn bitmap(key: &str, dpmm: i32) -> TsplFont {
    let cell = |w: f64, h: f64, face| TsplFont {
        base_width: w,
        base_height: h,
        face,
    };
    match key {
        // EZ emulation files use independent native matrices. A, B
        // and GS include their separator in the resolved cell.
        "A.FNT" => cell(6., 9., FontFace::BitmapMono),
        "B.FNT" => cell(9., 11., FontFace::BitmapBold),
        "D.FNT" => cell(10., 18., FontFace::BitmapMono),
        "E8.FNT" => cell(15., 28., FontFace::BitmapMono),
        "F.FNT" => cell(13., 26., FontFace::BitmapMono),
        "G.FNT" => cell(40., 60., FontFace::BitmapMono),
        "H8.FNT" => cell(13., 21., FontFace::BitmapMono),
        "GS.FNT" => cell(26., 24., FontFace::Symbol),
        "1.EFT" | "2.EFT" | "3.EFT" | "4.EFT" | "5.EFT" => {
            let cells = if dpmm >= 12 {
                [(12., 20.), (16., 28.), (20., 36.), (24., 44.), (48., 80.)]
            } else {
                [(8., 12.), (10., 16.), (12., 20.), (14., 24.), (32., 48.)]
            };
            let (w, h) = cells[usize::from(key.as_bytes()[0] - b'1')];
            cell(w, h, FontFace::BitmapMono)
        }
        // Monospaced ASCII fonts 1-8: the manual's width × height cells.
        // Drawn with the monospace substitute and the fixed-cell model
        // (cap-top aligned, cell-height line pitch).
        "2" => cell(12.0, 20.0, FontFace::BitmapMono),
        "3" => cell(16.0, 24.0, FontFace::BitmapMono),
        "4" => cell(24.0, 32.0, FontFace::BitmapMono),
        "5" => cell(32.0, 48.0, FontFace::BitmapMono),
        "6" => cell(14.0, 19.0, FontFace::BitmapMono),
        "7" => cell(21.0, 27.0, FontFace::BitmapMono),
        "8" => cell(14.0, 25.0, FontFace::BitmapMono),
        // Named Chinese bitmap fonts share these full-width cell sizes.
        "TST16.BF2" | "TTT16.BF2" | "TSS16.BF2" => cell(16.0, 16.0, FontFace::BitmapSquare),
        "TST24.BF2" | "TTT24.BF2" | "TSS24.BF2" => cell(24.0, 24.0, FontFace::BitmapSquare),
        // Font 1 and everything unrecognized: TSC defaults to font 1.
        _ => cell(8.0, 12.0, FontFace::BitmapMono),
    }
}

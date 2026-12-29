//! Link-OS built-in bitmap metrics (section 8.2) and SETMAG overrides
//! (section 6.31). For proportional faces the nominal width is the em
//! used to scale the substitute, not the advance of every character.

use crate::elements::font_face::FontFace;

pub struct CpclFont {
    /// Cell width in dots at 1x (the full-width advance for Asian fonts).
    pub width: f64,
    /// Character cell height in dots at 1x.
    pub height: f64,
    pub face: FontFace,
}

/// Resolve a `TEXT {font} {size}` pair. `size` outside the resident table
/// (and unrecognized font names) falls back to the
/// Standard font 0 size 0 cell — the manual's default face.
pub fn resident_font(font: &str, size: usize) -> CpclFont {
    magnified_font(font, size, 0., 0.)
}

/// Use the native bitmap of the selected size, then apply nonzero
/// magnification overrides **instead of** the size's multipliers.
pub(super) fn magnified_font(font: &str, size: usize, mag_w: f64, mag_h: f64) -> CpclFont {
    let (mut base, w, h) = font_definition(font, size);
    base.width *= if mag_w > 0. { mag_w } else { w };
    base.height *= if mag_h > 0. { mag_h } else { h };
    base
}

// Link-OS SETMAG tables, pp. 151–152. Sizes 2–7 of font 4
// select a separate numeric bitmap, with a half-height size 2.
fn font_definition(font: &str, size: usize) -> (CpclFont, f64, f64) {
    let fixed = FontFace::BitmapMono;
    let prop = FontFace::ResidentBitmap;
    let (width, height, face, w, h) = match font.trim().to_ascii_uppercase().as_str() {
        "GBUNSG16.CPF" => (16., 16., FontFace::BitmapSquare, 1., 1.),
        "GBUNSG24.CPF" => (24., 24., FontFace::BitmapSquare, 1., 1.),
        "0" => {
            // The published cell sizes for 4–6 jump to 32 by 36.
            let (w, h) = [
                (1., 1.),
                (2., 1.),
                (1., 2.),
                (2., 2.),
                (4., 2.),
                (2., 4.),
                (4., 4.),
            ]
            .get(size)
            .copied()
            .unwrap_or((1., 1.));
            (8., 9., fixed, w, h)
        }
        "1" => (24., 48., prop, 1., 1.),
        "2" => (20., 12., fixed, 1., if size == 1 { 2. } else { 1. }),
        "4" if (2..=7).contains(&size) => (
            90.,
            90.,
            prop,
            1.,
            if size == 2 { 0.5 } else { (size - 2) as f64 },
        ),
        "4" => (47., 47., prop, 1., if size == 1 { 2. } else { 1. }),
        "5" if matches!(size, 2 | 3) => (23., 23., prop, 2., if size == 2 { 2. } else { 4. }),
        "5" => (24., 24., prop, 1., if size == 1 { 2. } else { 1. }),
        "6" => (28., 27., fixed, 1., 1.),
        "7" => (12., 24., fixed, 1., if size == 1 { 2. } else { 1. }),
        _ => (8., 9., fixed, 1., 1.),
    };
    (
        CpclFont {
            width,
            height,
            face,
        },
        w,
        h,
    )
}

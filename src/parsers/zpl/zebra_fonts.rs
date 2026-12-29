//! Zebra font-designator knowledge: matrices, magnification rules, and the
//! designator→[`FontFace`] resolution.
//!
//! Everything in this file describes how ZPL font names behave and belongs
//! exclusively to the ZPL parser; other languages resolve their own font
//! identifiers into `FontFace` values and never call in here.

use std::collections::HashMap;

use crate::elements::font::{FamilyRequest, FontFamily, FontInfo};
use crate::elements::font_face::FontFace;

fn bitmap_font_sizes() -> &'static HashMap<&'static str, [f64; 2]> {
    use std::sync::OnceLock;
    static SIZES: OnceLock<HashMap<&str, [f64; 2]>> = OnceLock::new();
    SIZES.get_or_init(|| {
        let mut m = HashMap::new();
        // Store the body matrix, excluding the natural intercharacter gap.
        // Font A magnifies its five-dot body, then adds one spacing dot per
        // magnification when resolving the advance in with_adjusted_sizes.
        m.insert("A", [9.0, 5.0]);
        m.insert("B", [11.0, 7.0]);
        m.insert("C", [18.0, 10.0]);
        m.insert("D", [18.0, 10.0]);
        m.insert("E", [28.0, 15.0]);
        m.insert("F", [26.0, 13.0]);
        m.insert("G", [60.0, 40.0]);
        m.insert("H", [21.0, 13.0]);
        m.insert("GS", [24.0, 24.0]);
        m
    })
}

fn pqrs_font_matrices() -> &'static HashMap<&'static str, [f64; 2]> {
    use std::sync::OnceLock;
    static SIZES: OnceLock<HashMap<&str, [f64; 2]>> = OnceLock::new();
    SIZES.get_or_init(|| {
        let mut m = HashMap::new();
        // Zebra resident bitmap fonts P-V: base cell matrices at 8 dpmm (203 dpi),
        // from the official Font Matrices table:
        // https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-font-barcodes-fonts-andbar-codes/r-zpl-font-barcodes-font-matrices.html
        // Unlike A-H (where a missing h/w derives from the other to keep one
        // magnification), Labelary renders P-V with h and w INDEPENDENT: a missing
        // param stays at 1x base (verified: ^AQN,,48 is 2x wide but 1x tall,
        // ^AQN,56, is 1x wide but 2x tall). Magnification is stepwise:
        // mag = round(param / base), min 1 (e.g. Q w=30 -> 1x, w=36 -> 2x).
        m.insert("P", [20.0, 18.0]);
        m.insert("Q", [28.0, 24.0]);
        m.insert("R", [35.0, 31.0]);
        m.insert("S", [40.0, 35.0]);
        m.insert("T", [48.0, 42.0]);
        m.insert("U", [59.0, 53.0]);
        m.insert("V", [80.0, 71.0]);
        m
    })
}

pub use crate::elements::font::is_pv_font;

/// Labelary's extra scalable designators, after any explicit ^CW remap.
/// https://labelary.com/faq.html#i18n
pub(super) fn international_family(name: &str) -> Option<FamilyRequest> {
    let family = match name {
        "N" => FontFamily::Sans,
        "J" => FontFamily::Cjk,
        "L" => FontFamily::Arabic,
        _ => return None,
    };
    // At 8 dpmm, ^FO and ^FT coincide when the latter is 3/4 of a
    // cell lower for all three families (24, 32, 47, 64 and 100 dots).
    Some(FamilyRequest {
        family,
        baseline_ratio: 0.75,
    })
}

pub fn is_standard_font(font: &FontInfo) -> bool {
    font.name == "0"
        || font.name == "1"
        || international_family(&font.name).is_some()
        || bitmap_font_sizes().contains_key(font.name.as_str())
        // Zebra resident scalable fonts (not bitmap, not font-0)
        || matches!(
            font.name.as_str(),
            "P" | "Q" | "R" | "S" | "T" | "U" | "V" | "W" | "X" | "Y" | "Z"
        )
}

/// Returns true for Zebra bitmap fonts (A-H, GS), false for the scalable font "0".
pub fn is_bitmap_font(font: &FontInfo) -> bool {
    bitmap_font_sizes().contains_key(font.name.as_str())
}

/// Resolve a ZPL font designator into the rendering class plus the
/// per-designator bitmap knobs the renderer consumes (`advance_mult`,
/// `dedot_zero`). Unmapped designators log once and fall back to plain mono.
pub fn resolve_designator(name: &str) -> (FontFace, f64, bool) {
    if let Some(request) = international_family(name) {
        let substitute = match request.family {
            FontFamily::Cjk => FontFace::BitmapSquare,
            FontFamily::Sans | FontFamily::Arabic => FontFace::Mono,
        };
        return (substitute, 1.0, false);
    }
    let face = match name {
        "0" => FontFace::CondensedBold,
        "1" => FontFace::ScalableMono,
        "B" => FontFace::BitmapBold,
        "GS" => FontFace::Symbol,
        "P" | "Q" | "R" | "S" | "T" | "U" | "V" => FontFace::ResidentBitmap,
        "A" | "C" | "D" | "E" | "F" | "G" | "H" => FontFace::BitmapMono,
        "W" | "X" | "Y" | "Z" => FontFace::Mono,
        // The parser has resolved qualified names against its downloaded fonts.
        _ if name.contains(':') => FontFace::Mono,
        _ => {
            warn_unmapped_font(name);
            FontFace::Mono
        }
    };
    let bitmap = bitmap_font_sizes().contains_key(name);
    (
        face,
        bitmap_advance_mult(name),
        bitmap && bitmap_zero_dedot(name),
    )
}

/// Refresh the render-facing fields (`face`, `advance_mult`, `dedot_zero`)
/// of `font` from its — by then final — designator. Call this once the name
/// has settled (^CW remap, numeric fallbacks, default-font inheritance).
pub(crate) fn apply_face(font: &mut FontInfo) {
    let (face, advance_mult, dedot_zero) = resolve_designator(&font.name);
    font.face = face;
    font.advance_mult = advance_mult;
    font.dedot_zero = dedot_zero;
}

/// Font names with no built-in mapping silently fall back to DejaVu Sans Mono.
/// Surface that once per name -- not once per rendered field -- so rendering
/// many labels (e.g. through the HTTP service) doesn't flood stderr.
fn warn_unmapped_font(name: &str) {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static WARNED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let first_time = WARNED
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map(|mut seen| seen.insert(name.to_string()))
        .unwrap_or(false);
    if first_time {
        eprintln!(
            "labelize: no mapping for ZPL font '{name}'; substituting DejaVu Sans Mono (layout may differ)"
        );
    }
}

/// Bitmap matrix dimensions select whole magnifications from 1× to 10×.
fn bitmap_magnification(requested: f64, base: f64) -> f64 {
    (requested / base).round().clamp(1.0, 10.0)
}

/// Apply Zebra's font-size derivation rules to `font` (magnification
/// step-off for bitmap fonts, P-V matrix independence, scalable fill-ins).
pub fn with_adjusted_sizes(font: &FontInfo) -> FontInfo {
    let mut font = font.clone();
    if let Some(resources) = font.resources.as_ref().filter(|r| r.primary.is_some()) {
        let (w, h) = resources.native_cell.unwrap_or((24, 24));
        if font.width <= 0.0 && font.height <= 0.0 {
            font.width = f64::from(w);
            font.height = f64::from(h);
        } else if font.height <= 0.0 {
            font.height = font.width * f64::from(h) / f64::from(w);
        } else if font.width <= 0.0 {
            font.width = font.height * f64::from(w) / f64::from(h);
        }
        return font;
    }

    if font.name == "1" {
        // Zebra scalable font 1 — Labelary substitutes a monospace face
        // (see tuning::FONT1_* for the probed model). With the height slot
        // empty the width value feeds both axes with a doubled em
        // (^A1,,10,40 renders identical to ^A1,,10,10); a missing width
        // derives from the height, mirroring the font-0 rule.
        if font.width == 0.0 && font.height == 0.0 {
            font.width = 10.0;
            font.height = 10.0;
        } else {
            if font.width == 0.0 {
                font.width = font.height;
            }
            if font.height == 0.0 {
                font.height = 2.0 * font.width;
            }
        }
        return font;
    }

    let sizes = bitmap_font_sizes();

    if let Some(org_size) = sizes.get(font.name.as_str()) {
        // Select each magnification on the body matrix. The natural gap
        // contributes to the advance only after the width is quantized.
        let [height, width] = *org_size;
        let advance = match font.name.as_str() {
            "A" => 6.0,
            "B" | "GS" => width + 2.0,
            _ => width,
        };
        let mag_h = bitmap_magnification(font.height, height);
        let mag_w = bitmap_magnification(font.width, width);
        font.width = advance * if font.width == 0.0 { mag_h } else { mag_w };
        font.height = height * if font.height == 0.0 { mag_w } else { mag_h };
        font
    } else if let Some(org_size) = pqrs_font_matrices().get(font.name.as_str()) {
        // Zebra resident bitmap fonts P-V. Base cell matrices at 8 dpmm from the
        // official Font Matrices table (P 20x18, Q 28x24, R 35x31, S 40x35,
        // T 48x42, U 59x53, V 80x71). Magnification is stepwise and INDEPENDENT
        // for h and w: mag_h = round(h / base_h), mag_w = round(w / base_w),
        // min 1; a missing (0) param stays at 1x base instead of deriving from
        // the other (verified against Labelary: ^AQN,,48 is 2x wide / 1x tall,
        // ^AQN,56, is 1x wide / 2x tall, ^AQN,,30 stays 1x/1x).
        let base_h = org_size[0];
        let base_w = org_size[1];
        font.height = base_h * bitmap_magnification(font.height, base_h);
        font.width = base_w * bitmap_magnification(font.width, base_w);
        font
    } else {
        // Scalable font (font 0)
        if font.width == 0.0 {
            font.width = font.height;
        }
        if font.height == 0.0 {
            font.height = font.width;
        }
        font.width = font.width.max(10.0);
        font.height = font.height.max(10.0);
        font
    }
}

/// Resolve fixed baselines from the printer's Intercharacter Gap and
/// Baseline Parameters table. For P–V the measured line advance excludes
/// upper leading in a field block. Millimetres and aliases have already
/// been resolved when we select this matrix.
pub(super) fn apply_cell_metrics(
    font: &FontInfo,
    wrapped: bool,
    flow: &mut crate::elements::text_flow::TextFlow,
) {
    if font.resources.as_ref().is_some_and(|r| r.primary.is_some()) {
        return;
    }
    let name = font.name.as_str();
    let (cap, baseline, pitch) = match name {
        "A" => (7, 7, 9),
        "C" | "D" => (14, 14, 18),
        "E" => (20, 23, 28),
        "F" => (21, 21, 26),
        "G" => (48, 48, 60),
        "H" => (21, 21, 21),
        "P" => (12, 15, 17),
        "Q" => (17, 21, 24),
        "R" => (22, 27, 30),
        "S" => (25, 31, 34),
        "T" => (31, 37, 40),
        "U" => (38, 46, 50),
        "V" => (50, 62, 67),
        _ => return,
    };
    let &[base, body] = bitmap_font_sizes()
        .get(name)
        .or_else(|| pqrs_font_matrices().get(name))
        .unwrap();
    // Horizontal magnification is independent of cap height. The seven
    // proportional sizes share advances in 54ths of the design em.
    let unit = match name {
        "P" => 0.298,
        "Q" => 0.420,
        "R" => 0.541,
        "S" => 0.617,
        "T" => 0.729,
        "U" => 0.927,
        "V" => 1.232,
        _ => 0.,
    };
    let mag = font.height / base;
    let leading = if wrapped { base - f64::from(pitch) } else { 0. };
    if leading != 0. {
        flow.line_height = Some(mag * f64::from(pitch));
    }
    flow.cell = Some(crate::elements::text_flow::TextCell {
        cap_height: (mag * f64::from(cap)) as f32,
        proportional_unit: (unit * font.width / body) as f32,
        baseline: (mag * (f64::from(baseline) - leading)) as f32,
        uppercase_ocr: name == "H",
    });
}

/// Bounded blocks use their own leading. Measured over six forced
/// lines at several magnifications, in dots per native cell.
pub(super) fn bounded_line_advance(font: &FontInfo) -> f64 {
    let height = font.height.max(1.0);
    match font.name.as_str() {
        "A" => height * (9.6 / 9.),
        "B" => height * (11.52 / 11.),
        "C" | "D" => height * (18.9 / 18.),
        "E" | "F" | "G" | "H" => height,
        _ => height * 1.26,
    }
}

/// Width-derived cell height used by Labelary's extra-spacing limit. The
/// original body matrix, rather than the substitute's advance, controls it.
pub(crate) fn spacing_limit_height(source: &FontInfo, resolved: &FontInfo) -> f64 {
    if source.name == "P" {
        // This resident face has a separately measured limit: resolved
        // widths 18/36 accept gaps 162/324, then drop 163/325 to zero.
        // The other resident faces do not share this multiplier.
        0.9 * resolved.width
    } else if let Some(matrix) = bitmap_font_sizes().get(source.name.as_str()) {
        let base_height = matrix[0];
        let body_width = matrix[1];
        let magnitude = if source.width > 0.0 {
            bitmap_magnification(source.width, body_width)
        } else if source.height > 0.0 {
            bitmap_magnification(source.height, base_height)
        } else {
            1.0
        };
        base_height * magnitude
    } else if source.width > 0.0 {
        source.width
    } else {
        resolved.width
    }
}

/// The multiplier decouples ONLY the pen advance: glyph ink is still laid out
/// with the substitute's own shape width (`scale.x` unchanged), so glyph
/// rasterization and the vertical model are untouched. Fonts 0, 1 and P–V have
/// their own calibrated advance models and return 1.0 here.
pub(crate) fn bitmap_advance_mult(name: &str) -> f64 {
    match name {
        "C" | "D" | "G" => 1.2,
        "E" => 4.0 / 3.0,
        "F" => 16.0 / 13.0,
        "H" => 19.0 / 13.0,
        _ => 1.0,
    }
}

/// Whether the substitute face's dotted zero must be removed for this bitmap
/// font. Labelary's reference zeros are not uniform: measured over the
/// `HHHHHHHHHH 0000000000` probe rows, every font except E and H carries an
/// interior zero dot in the reference bitmaps, so the DejaVu substitute's dot
/// STAYS; E and H have empty interiors at every probed size and removing the
/// dot there is a pure win (see tuning history for the per-font verdicts and
/// the corpus check that kept A/C/D/F/G keeping their dots).
pub(crate) fn bitmap_zero_dedot(name: &str) -> bool {
    matches!(name, "E" | "H")
}

/// v1.7.x method forms of the font predicates above. The inherent impl
/// lives here (methods may be defined anywhere in the defining crate) so
/// `elements` stays free of parser references; method bodies are thin
/// delegates and add nothing new — extend the free functions, not these.
impl FontInfo {
    pub fn is_standard_font(&self) -> bool {
        is_standard_font(self)
    }

    /// Returns true for Zebra bitmap fonts (A-H, GS), false for the scalable font "0".
    pub fn is_bitmap_font(&self) -> bool {
        is_bitmap_font(self)
    }

    pub fn with_adjusted_sizes(&self) -> FontInfo {
        with_adjusted_sizes(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face_of(name: &str) -> FontFace {
        resolve_designator(name).0
    }

    #[test]
    fn designators_resolve_to_their_faces() {
        assert_eq!(face_of("0"), FontFace::CondensedBold);
        assert_eq!(face_of("1"), FontFace::ScalableMono);
        assert_eq!(face_of("B"), FontFace::BitmapBold);
        assert_eq!(resolve_designator("D"), resolve_designator("C"));
        assert_eq!(face_of("GS"), FontFace::Symbol);
        assert_eq!(face_of("P"), FontFace::ResidentBitmap);
        assert_eq!(face_of("V"), FontFace::ResidentBitmap);
        assert_eq!(face_of("A"), FontFace::BitmapMono);
        assert_eq!(face_of("H"), FontFace::BitmapMono);
        assert_eq!(face_of("W"), FontFace::Mono);
        assert_eq!(face_of("N"), FontFace::Mono);
        assert_eq!(face_of("J"), FontFace::BitmapSquare);
        assert_eq!(face_of("L"), FontFace::Mono);
    }

    #[test]
    fn unmapped_designators_fall_back_to_plain_mono() {
        assert_eq!(face_of("2"), FontFace::Mono);
        assert_eq!(face_of("E:TT0003M_.FNT"), FontFace::Mono);
    }

    #[test]
    fn bitmap_knobs_carry_the_per_font_tables() {
        let (_, adv, _) = resolve_designator("C");
        assert_eq!(adv, 1.2);
        let (_, adv, _) = resolve_designator("E");
        assert_eq!(adv, 4.0 / 3.0);
        let (_, _, dedot) = resolve_designator("E");
        assert!(dedot);
        let (_, _, dedot) = resolve_designator("A");
        assert!(!dedot);
        // Scalable faces have no bitmap knobs.
        let (_, adv, dedot) = resolve_designator("0");
        assert_eq!((adv, dedot), (1.0, false));
    }

    #[test]
    fn apply_face_refreshes_from_the_settled_name() {
        let mut font = FontInfo::default();
        font.name = "0".to_string();
        apply_face(&mut font);
        assert_eq!(font.face, FontFace::CondensedBold);
        font.name = "B".to_string();
        apply_face(&mut font);
        assert_eq!(font.face, FontFace::BitmapBold);
        assert!(!font.dedot_zero);
    }
}

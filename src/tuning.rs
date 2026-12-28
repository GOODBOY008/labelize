//! Calibration constants for matching Zebra/Labelary text output.
//!
//! Keep the resident spacing, ink and line pitch independent. The spacing
//! tables use Roboto Condensed Bold metrics. Calibrated Latin text uses
//! Roboto Flex or an explicitly supplied face for its outlines only.

pub(crate) mod condensed;

/// Proportional matrix advances for printable ASCII, starting at space.
/// Measured in each P–V size from pairs of 'I' markers separated by
/// five copies of the character. The shared integer grid is independent
/// of both the outline and the horizontal dot magnification.
#[rustfmt::skip]
pub(crate) const RESIDENT_ADVANCES: [u8; 95] = [
    16, 16, 26, 26, 26, 49, 33, 16, 16, 16, 26, 49, 16, 49, 16, 16, // 20–2F
    26, 26, 26, 26, 26, 26, 26, 26, 26, 26, 16, 16, 54, 49, 54, 24, // 30–3F
    49, 30, 30, 29, 32, 27, 27, 32, 33, 15, 24, 30, 26, 41, 33, 31, // 40–4F
    30, 31, 32, 29, 27, 33, 29, 44, 30, 30, 27, 16, 26, 16, 27, 27, // 50–5F
    16, 25, 27, 24, 27, 26, 15, 27, 27, 14, 14, 24, 14, 41, 27, 26, // 60–6F
    27, 27, 18, 23, 15, 27, 24, 36, 24, 24, 21, 27, 27, 27, 54,     // 70–7E
];

/// Ink measured on Labelary for the five resident symbols at 1×, 2× and 3×.
/// The matrix is 24 dots square with two more dots of horizontal advance.
pub(crate) fn symbol_ink_size(ch: char, advance: f32, height: f32) -> (f32, f32) {
    let (w, h) = match ch {
        'A' | 'B' => (15.0, 15.0),
        'C' => (19.0, 10.0),
        'E' => (22.0, 24.0),
        _ => (24.0, 24.0),
    };
    (advance * (w / 26.0), height * (h / 24.0))
}

/// Width-to-height ratio for the scalable font 0.
///
/// This is the glyph shape width only; per-character spacing lives in
/// [`FONT0_ADVANCE_DELTAS`]. Fitted on Labelary *ink* widths of 14 probe
/// glyphs (H A O S a o e x n s t 1 M W at a 100-dot cell): the rendered
/// outline widths then match Labelary's font-0 substitute to ~3px RMS, and
/// the residual spacing error is absorbed per-character by the delta table.
pub(crate) const FONT0_RATIO: f64 = 1.2968;

/// Vertical scale applied to the font 0 substitute's em, on top of the cell
/// height. ab_glyph normalizes both axes by `hhea ascent - descent`.
/// The 3.008 subset retains the calibrated 2701 units for a 2048-unit em.
/// Multiplying the resulting 0.539-cell capitals by this factor gives the
/// 0.75-cell cap height measured on Labelary. The same factor divides the
/// font-0 constants below, which are expressed in *scaled-em* units because
/// they are multiplied by `scale.y` at their use sites.
pub(crate) const FONT0_CAP_SCALE: f64 = 1.3913;

/// ^FB line pitch factor for font 0. Labelary's font-0 block pitch equals the
/// cell height exactly (probed: 60px tops at h=60), while the cap-scaled em
/// inflates `scale.y`, so the pitch factor undoes [`FONT0_CAP_SCALE`].
pub(crate) const FONT0_LINE_HEIGHT: f64 = 0.7188;

/// Constant vertical offset applied to the font 0 text pen, in pixels.
///
/// Glyph bounds are rounded to integers when rasterised, so a sub-pixel
/// disagreement with Zebra's own dot-grid snapping shows up as a one-pixel offset
/// on a large share of glyphs.
pub(crate) const TEXT_Y_OFFSET: f64 = 0.2;

/// Vertical font 0 text offset expressed as a fraction of the font cell height.
///
/// The substitute face's ascent metric differs from Zebra's cell metrics, and that
/// error scales with the font size, so this part of the correction is
/// size-proportional rather than a constant pixel shift. Added to the pen as
/// `em * scale.y`, on top of [`TEXT_Y_OFFSET`]. A pure constant of -1.3 px scores
/// the same on the calibration corpus; the split is preferred because the
/// size-proportional part is the physically motivated one and so generalises to
/// font sizes the corpus does not cover.
pub(crate) const TEXT_Y_OFFSET_EM: f64 = -0.2516;

/// Advance-axis correction for rotated font 0 text, in pixels.
///
/// Rotated fields (I = 180°, B = 270°) are drawn into a buffer whose length is
/// `ceil(text_width) + 2`, and after rotation the buffer's far end — not the pen
/// origin — sits on the field origin. The 2px padding therefore pushes the whole
/// string 2px along the reading direction relative to Labelary, which anchors the
/// pen origin at the field origin. Probes across h=12..113 and the golden corpus
/// agree on 2.0 as the joint optimum; R and N rotations anchor at the pen already
/// and are unaffected.
pub(crate) const ROTATED_ADVANCE_OFFSET: f64 = 2.0;

/// Advance for characters the font-0 substitute has no glyph for (CJK text
/// decoded via ^CI28 and similar), in *scaled-em* units (0.2976 em of the
/// cell height, divided by [`FONT0_CAP_SCALE`]).
///
/// Neither the substitute face nor Labelary's own font-0 substitution covers
/// these characters, and Labelary renders them as blank space — no .notdef
/// box, no ink — while still advancing the pen. Measured with the probe-run
/// method (`^FD123` vs `^FD中123` vs `^FD中文123`: the x-shift of the
/// trailing "123" isolates the missing-glyph advance, and n vs 2n divides the
/// 1 px quantisation error): 12/13 px per character at a 42 dot cell across
/// hanzi, katakana and hangul, i.e. 12.5/42 ≈ 0.2976 em, constant per
/// character. Rendering nothing and advancing by this amount reproduces
/// Labelary's output; drawing anything (box or fallback glyph) diverges.
pub(crate) const FONT0_MISSING_GLYPH_ADVANCE_EM: f64 = 0.21390;

/// Characters Labelary's font 0 has no glyph for (probe-verified under ^CI28:
/// each renders blank with the uniform missing-glyph advance) even though the
/// substitute subset carries outlines for them. The renderer routes these
/// through the missing-glyph path — blank ink, calibrated advance — so the
/// font file itself stays untouched.
pub const FONT0_LABELARY_BLANKED: &[char] =
    &['\u{0100}', '\u{015C}', '\u{0180}', '\u{2100}', '\u{2044}'];

pub(crate) fn font0_is_labelary_blanked(ch: char) -> bool {
    FONT0_LABELARY_BLANKED.contains(&ch)
}

/// Per-character ink calibration for font 0: Labelary's rendered ink extents
/// `(left, width)` relative to the pen origin plus a vertical shift `dy`, in
/// scaled-em units (the extents are multiplied by `scale.y * width_ratio` at
/// use, like the advance deltas; `dy` by `scale.y` only since vertical ink
/// does not scale with the w/h cell ratio). See [`FONT0_INK_TARGETS`].
pub(crate) fn font0_ink_target(ch: char) -> Option<(f64, f64, f64)> {
    FONT0_INK_TARGETS
        .iter()
        .find(|&&(c, ..)| c == ch)
        .copied()
        .map(|(_, l, w, dy)| (l, w, dy))
}

/// Labelary's font-0 substitute (a Helvetica-class face) draws many punctuation
/// and operator glyphs much wider than the Roboto Condensed subset, while the
/// advance deltas above already give those characters their full Labelary
/// advance — so the narrow ink sits at the start of a correctly-sized cell and
/// leaves a visible gap after the symbol (issue #78: `EMB-  812`, tiny `=`,
/// thin `<`/`>`). The renderer horizontally stretches (or shrinks) the
/// substitute's outline and shifts it so the pen-relative ink box matches
/// Labelary's measured extents instead of editing the font file. A non-zero
/// `dy` additionally shifts glyphs whose substitute sits systematically above
/// or below Labelary's baseline-relative ink (the underscore is the extreme:
/// Roboto's rides ~0.14 em high, which matters on `Recebedor:______`-style
/// signature lines).
///
/// Each entry was probed by rendering the character alone at `^A0N,80,80` and
/// `^A0N,40,40` against Labelary (same method as the advance deltas: ink
/// extents in px / `h × FONT0_CAP_SCALE`, averaged over the two sizes; the
/// control glyphs A/H/0 agree within ±1 px). Characters not listed match
/// closely enough that calibration would only encode quantisation noise.
/// `©` and `®` entries are expressed in *superscript* em units because both
/// render at REGISTERED_MARK_SCALE for font 0 (Labelary draws them the same
/// small size, ~0.34 em wide — see the renderer's superscript path).
const FONT0_INK_TARGETS: &[(char, f64, f64, f64)] = &[
    // dashes and math operators: Labelary renders them at ~0.41 em wide,
    // starting ~0.12 em right of the pen
    ('-', 0.1213, 0.4133, 0.0180),
    ('–', 0.1213, 0.4133, 0.0539),
    ('—', 0.0359, 0.5750, 0.0719),
    ('+', 0.1213, 0.4133, 0.0),
    ('=', 0.1213, 0.4133, 0.0),
    ('<', 0.1438, 0.4313, 0.0),
    ('>', 0.1438, 0.4313, 0.0),
    ('±', 0.1213, 0.4133, 0.0269),
    ('×', 0.1213, 0.4043, 0.0),
    ('÷', 0.1213, 0.3998, 0.0270),
    ('~', 0.1438, 0.4447, 0.0314),
    // wide punctuation
    ('%', 0.0225, 0.6065, 0.0),
    ('{', 0.0539, 0.2561, 0.0),
    ('}', 0.0404, 0.2605, 0.0),
    ('|', 0.1617, 0.0359, 0.0),
    ('…', 0.0674, 0.5076, 0.0179),
    ('‰', 0.0315, 0.8490, 0.0),
    ('°', 0.0359, 0.2695, 0.0),
    ('_', 0.0000, 0.3594, 0.1396),
    ('¼', 0.0539, 0.5166, 0.0),
    ('½', 0.0494, 0.5256, 0.0),
    ('·', -0.0135, 0.0988, -0.0231),
    ('•', -0.0135, 0.0988, 0.0225),
    // quotes: Labelary substitutes curly shapes for the ASCII forms; these
    // targets pair with [`font0_shape_glyph`]'s shape substitution (dy values
    // are measured against the substituted shape's own ink position)
    ('\'', 0.0584, 0.1033, 0.0225),
    ('`', 0.0539, 0.1033, 0.0359),
    ('"', 0.0584, 0.2246, 0.0359),
    // smaller-than-Roboto glyphs
    ('@', 0.1078, 0.4313, 0.0),
    ('™', 0.0494, 0.3414, 0.0540),
    // superscript-rendered marks (em units of the 0.55-scaled em)
    ('©', 0.0409, 0.6207, 0.0),
    ('®', 0.0409, 0.6207, 0.0),
];

/// Shape substitution for font 0: Labelary's font-0 substitute draws the ASCII
/// quote characters as curly typographic quotes (probe-verified: `'` renders
/// with the `’` ink shape, `` ` `` as `‘`, `"` as `“`). The renderer draws the
/// substituted outline while keeping advance metrics keyed on the original
/// character, so the calibrated advance deltas stay authoritative.
pub(crate) fn font0_shape_glyph(ch: char) -> char {
    match ch {
        '\'' => '’',
        '`' => '‘',
        '"' => '“',
        _ => ch,
    }
}

/// Labelary's substitute for Zebra scalable font 1 is a monospace face (DejaVu
/// Sans Mono class), unlike font 0's condensed-proportional substitute. Probed
/// against Labelary at h=10..40, w=10..40:
///
/// - `^A1N,h,w` renders cap ≈ 0.73·h with advance ≈ 1.17·w.
/// - `^A1,,…,w` (height slot empty) feeds the width value to BOTH axes with a
///   doubled em: cap ≈ 0.73·2w, advance ≈ 1.17·w — a trailing extra parameter
///   is ignored (`^A1,,10,40` renders identical to `^A1,,10,10`).
///
/// [`FONT1_RATIO`] is the scale.x-per-width-dot for `get_scale_x`: ab_glyph
/// advances DejaVu Sans Mono at h_advance(≈1235)/height(2384) ≈ 0.518 of
/// scale.x, and scale.x = ratio × w, so ratio ≈ 1.17 / 0.518.
pub(crate) const FONT1_RATIO: f64 = 2.32;

/// Cap-height correction for font 1: DejaVu Sans Mono caps land at
/// 1493/2384 ≈ 0.626 of the ab_glyph scale; multiplying scale.y by this factor
/// puts caps at 0.73 of the height parameter, matching Labelary.
pub(crate) const FONT1_CAP_SCALE: f64 = 1.164;
/// ^FB line pitch factor for font 1. Labelary's block line pitch measures
/// 18.75px (five justified lines at tops 1429/1447.75/1466.5/1485.25/1504 in
/// the packliste reference at a 23.3px scaled em), i.e. (18.75 − 1px spacing)
/// / em ≈ 0.7625 of the scaled em, versus the 1.0 factor used elsewhere.
pub(crate) const FONT1_LINE_HEIGHT: f64 = 0.7625;

/// Constant pen-x offset for font 1, in pixels. The mono substitute's
/// left side bearing rounds one pixel wider than Labelary's face — every
/// probed font-1 line (numbers row and justified block) starts 1px right of
/// the reference, so the whole pen is shifted back.
pub(crate) const FONT1_X_OFFSET: f64 = -1.0;

/// Per-character advance correction for font 0, in em units (multiplied by the
/// font cell height at use). Characters absent from the table need no correction.
pub(crate) fn font0_advance_delta(ch: char) -> f64 {
    use std::collections::HashMap;
    use std::sync::OnceLock;

    static TABLE: OnceLock<HashMap<char, f64>> = OnceLock::new();
    TABLE
        .get_or_init(|| FONT0_ADVANCE_DELTAS.iter().copied().collect())
        .get(&ch)
        .copied()
        .unwrap_or(0.0)
}

/// Calibrated per-character advance deltas for font 0, in em units.
///
/// The substitute face's advances differ per character — some drastically: `<`, `>`,
/// `+` and `=` are less than half the reference width, and `|`, `\\`, `{`, `}` and
/// `"` around half. A single global ratio cannot express that.
///
/// Measured from a probe suite that renders each character as runs of n and 2n
/// copies: subtracting the two run extents cancels the glyph's ink width and divides
/// the 1 px measurement error by n, giving ~0.003 em resolution — ten times finer
/// than whole-label comparison can resolve, and enough to separate a real advance
/// error from pixel quantisation.
const FONT0_ADVANCE_DELTAS: &[(char, f64)] = &[
    // Regenerated for the Roboto Condensed Bold subset: each entry is
    // (Labelary advance − rendered advance) in scaled-em units, derived from
    // the validated per-character Labelary model of the previous calibration
    // plus direct probes of the six Latin Extended-A chars from issue #65.
    (' ', 0.04998),
    ('!', 0.02784),
    ('"', 0.11782),
    ('#', -0.02836),
    ('$', -0.01318),
    ('%', 0.19767),
    ('&', 0.02765),
    ('\'', 0.06791),
    ('(', -0.01667),
    (')', -0.01625),
    ('*', 0.02340),
    ('+', 0.31338),
    (',', 0.03756),
    ('-', 0.39237),
    ('.', 0.00602),
    ('/', -0.02194),
    ('0', -0.01283),
    ('1', -0.01294),
    ('2', -0.01329),
    ('3', -0.01318),
    ('4', -0.01274),
    ('5', -0.01283),
    ('6', -0.01308),
    ('7', -0.01283),
    ('8', -0.01274),
    ('9', -0.01274),
    (':', 0.01809),
    (';', 0.03218),
    ('<', 0.39866),
    ('=', 0.29371),
    ('>', 0.39348),
    ('?', 0.00187),
    ('@', 0.10761),
    ('A', -0.02431),
    ('B', 0.00123),
    ('C', -0.01945),
    ('D', 0.02392),
    ('E', 0.01250),
    ('F', 0.02329),
    ('G', 0.00950),
    ('H', 0.00316),
    ('I', 0.00712),
    ('J', -0.02788),
    ('K', 0.00646),
    ('L', 0.00649),
    ('M', 0.00785),
    ('N', 0.00420),
    ('O', -0.01526),
    ('P', -0.00429),
    ('Q', -0.01527),
    ('R', 0.03169),
    ('S', 0.00195),
    ('T', -0.02443),
    ('U', 0.03318),
    ('V', -0.02497),
    ('W', 0.05313),
    ('X', 0.00226),
    ('Y', 0.01434),
    ('Z', -0.01545),
    ('[', 0.02585),
    ('\\', 0.07486),
    (']', 0.02543),
    ('^', 0.08752),
    ('_', 0.07668),
    ('`', -0.02219),
    ('a', -0.00116),
    ('b', 0.00939),
    ('c', -0.00648),
    ('d', 0.00905),
    ('e', 0.00615),
    ('f', -0.03325),
    ('g', 0.00387),
    ('h', 0.01156),
    ('i', 0.00794),
    ('j', 0.01143),
    ('k', -0.01960),
    ('l', 0.00794),
    ('m', 0.01909),
    ('n', 0.01156),
    ('o', -0.00697),
    ('p', 0.00939),
    ('q', 0.00801),
    ('r', 0.00354),
    ('s', -0.01691),
    ('t', -0.01946),
    ('u', 0.01156),
    ('v', 0.00111),
    ('w', 0.02985),
    ('x', -0.00131),
    ('y', 0.00296),
    ('z', -0.04130),
    ('{', 0.14869),
    ('|', 0.18024),
    ('}', 0.14859),
    ('~', -0.03016),
    (' ', -0.14834),
    ('¡', 0.05063),
    ('¢', 0.00401),
    ('£', -0.02629),
    ('¤', -0.12540),
    ('¥', 0.02816),
    ('¦', 0.00338),
    ('§', -0.04596),
    ('¨', -0.08879),
    ('©', 0.04934),
    ('ª', -0.05964),
    ('«', 0.04611),
    ('¬', 0.02092),
    ('®', 0.04934),
    ('¯', -0.08154),
    ('°', 0.07014),
    ('±', 0.02954),
    ('²', -0.01892),
    ('³', -0.01892),
    ('´', 0.00749),
    ('µ', 0.03526),
    ('¶', 0.09213),
    ('·', 0.04096),
    ('¸', 0.06581),
    ('¹', -0.01892),
    ('º', -0.06862),
    ('»', 0.04576),
    ('¼', 0.10539),
    ('½', 0.07710),
    ('¾', 0.04742),
    ('¿', 0.04783),
    ('À', -0.01773),
    ('Á', -0.01773),
    ('Â', -0.01773),
    ('Ã', -0.01773),
    ('Ä', -0.01773),
    ('Å', -0.01773),
    ('Æ', -0.01193),
    ('Ç', 0.00125),
    ('È', 0.01677),
    ('É', 0.01677),
    ('Ê', 0.01677),
    ('Ë', 0.01677),
    ('Ì', 0.01098),
    ('Í', 0.01098),
    ('Î', 0.01098),
    ('Ï', 0.01098),
    ('Ð', 0.03468),
    ('Ñ', 0.01156),
    ('Ò', 0.01778),
    ('Ó', 0.01778),
    ('Ô', 0.01778),
    ('Õ', 0.01778),
    ('Ö', 0.01778),
    ('×', 0.03230),
    ('Ø', 0.01881),
    ('Ù', 0.04055),
    ('Ú', 0.04055),
    ('Û', 0.04055),
    ('Ü', 0.04055),
    ('Ý', 0.02092),
    ('Þ', 0.02747),
    ('ß', -0.02485),
    ('à', -0.00116),
    ('á', 0.03092),
    ('â', 0.03092),
    ('ã', 0.03092),
    ('ä', -0.00116),
    ('å', 0.03092),
    ('æ', 0.01049),
    ('ç', -0.00648),
    ('è', 0.00615),
    ('é', 0.00615),
    ('ê', 0.02540),
    ('ë', 0.02540),
    ('ì', 0.01684),
    ('í', 0.01684),
    ('î', 0.01684),
    ('ï', 0.01684),
    ('ð', 0.00849),
    ('ñ', 0.01156),
    ('ò', 0.01194),
    ('ó', 0.01194),
    ('ô', 0.01194),
    ('õ', 0.01194),
    ('ö', -0.00731),
    ('÷', 0.01056),
    ('ø', 0.01263),
    ('ù', 0.01574),
    ('ú', 0.01574),
    ('û', 0.01574),
    ('ü', 0.01146),
    ('ý', 0.00746),
    ('þ', 0.01091),
    ('ÿ', 0.00746),
    ('Ă', -0.02433),
    ('ă', -0.00204),
    ('Ą', 0.00481),
    ('ą', 0.03092),
    ('Ć', 0.00125),
    ('ć', 0.00652),
    ('Č', 0.00125),
    ('č', -0.00221),
    ('Ď', 0.04504),
    ('ď', -0.03844),
    ('Đ', 0.01445),
    ('đ', -0.04090),
    ('Ę', 0.01532),
    ('ę', 0.01304),
    ('Ě', 0.01677),
    ('ě', 0.02540),
    ('Ĝ', 0.03089),
    ('ĝ', 0.00815),
    ('İ', 0.01098),
    ('ı', 0.01684),
    ('Ł', 0.01401),
    ('Ń', 0.01156),
    ('ń', 0.01574),
    ('Ň', 0.01156),
    ('ň', 0.01574),
    ('Ő', 0.01778),
    ('ő', 0.01194),
    ('Œ', 0.01115),
    ('œ', -0.01987),
    ('Ř', 0.05297),
    ('ř', 0.00783),
    ('Ś', 0.01682),
    ('ś', 0.00193),
    ('Ş', 0.02264),
    ('ş', 0.00193),
    ('Š', 0.02264),
    ('š', 0.00193),
    ('Ţ', -0.02676),
    ('ţ', -0.01820),
    ('Ť', -0.02015),
    ('ť', 0.01201),
    ('Ů', 0.04055),
    ('ů', 0.01574),
    ('Ÿ', 0.02092),
    ('Ź', -0.00536),
    ('ź', -0.02394),
    ('Ż', -0.01118),
    ('ż', -0.02394),
    ('Ž', -0.01118),
    ('ž', -0.03702),
    ('ƒ', 0.12996),
    ('ˆ', -0.07844),
    ('ˇ', -0.06256),
    ('ˈ', 0.06550),
    ('˘', -0.07188),
    ('˙', 0.05442),
    ('˚', 0.00680),
    ('˛', 0.04096),
    ('˜', -0.06670),
    ('˝', -0.01943),
    (' ', -0.30190),
    // Dash family re-probed directly for issue #78 (displacement method at
    // h=40 and h=80): Labelary advances '-', '–' and '—' identically at
    // exactly 0.9 × cell-height px (0.6469 em), so the en dash needs a large
    // positive delta (Roboto's own advance is under 0.39 em) and the em dash
    // less than the old model-derived value.
    ('–', 0.25974),
    ('—', 0.18422),
    ('‘', 0.04031),
    ('’', 0.04341),
    ('‚', 0.02892),
    ('“', 0.08993),
    ('”', 0.08752),
    ('„', 0.09097),
    ('†', 0.03161),
    ('‡', 0.00366),
    ('•', 0.05108),
    ('…', 0.25855),
    ('‰', 0.22780),
    ('‹', 0.00131),
    ('›', 0.00822),
    ('€', -0.01318),
    ('™', 0.23404),
    ('⅓', 0.01843),
    ('⅔', -0.04472),
    ('−', 0.02195),
    ('ﬁ', -0.02222),
    ('ﬂ', -0.02498),
];

/// Direction in which upright glyphs are placed before field rotation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextDirection {
    #[default]
    Horizontal,
    Vertical,
    Reverse,
}

/// The point that stays fixed when a text field rotates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextOrigin {
    /// Page-aligned field corner, or a typeset baseline when requested.
    #[default]
    Field,
    /// The top of the first cell, before rotation.
    TopLeft,
    /// The bottom of the first cell, before rotation.
    BottomLeft,
}

/// Resolved bitmap geometry in printer dots at the selected magnification.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextCell {
    pub baseline: f32,
    pub cap_height: f32,
    /// Dots per spacing unit of the proportional matrix, zero for fixed pitch.
    pub proportional_unit: f32,
    /// A fixed-width OCR matrix has no lowercase slots and uses a
    /// common body width for all available character outlines.
    pub uppercase_ocr: bool,
}

/// How a field fits its local rectangle before rotation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextFit {
    #[default]
    Natural,
    /// Reduce both axes proportionally until the paragraph fits.
    Shrink,
    /// Scale a single line independently along each axis.
    Stretch,
}

/// Resolved text placement in printer dots, independent of input language.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextFlow {
    pub direction: TextDirection,
    pub character_spacing: i32,
    /// Extra advance used when measuring line wrapping, independent of ink spacing.
    pub wrap_spacing: f64,
    /// Nominal width used for the reverse pen origin and vertical field rotation.
    pub origin_width: f64,
    pub origin: TextOrigin,
    pub cell: Option<TextCell>,
    /// Override the face's default line advance, before extra line spacing.
    pub line_height: Option<f64>,
    pub fit: TextFit,
    /// Additional impressions one dot apart along the page's X axis.
    pub overstrike: u16,
    /// A reversed, bounded field with an inset supplies its own black
    /// background. Reserve this many dots across the direction of advance.
    pub reverse_inset: Option<u16>,
}

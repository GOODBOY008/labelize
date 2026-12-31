#![doc = include_str!("../README.crate.md")]

/// Crate version, exposed for the wasm/Android bindings' diagnostics.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod assets;
pub mod barcodes;
pub mod drawers;
pub mod elements;
// Compatibility alias for the pre-reorganization layout; the ^CI tables
// live at parsers::zpl::charsets now (ZPL-only).
pub mod encodings;
pub mod error;
pub mod hex;
pub mod images;
pub mod job;
pub mod lang;
mod margins;
pub mod output;
pub mod parsers;
pub use parsers::native;
#[cfg(feature = "playground")]
pub mod playground;
pub mod render;
pub mod reverse;
pub mod template;
pub mod text;
pub use text::{
    FontEntry, FontFamily, FontRegistry, FontRegistryBuilder, MissingGlyphPolicy, TextMode,
};
pub(crate) mod tuning;

/// Font-0 characters Labelary blanks even though the substitute subset has
/// outlines for them (see `tuning`). Exposed for the display-sweep ratchets.
pub use tuning::FONT0_LABELARY_BLANKED;

#[cfg(feature = "skill")]
pub mod skill;

#[cfg(feature = "vector")]
pub use drawers::renderer::scene::{
    encode_scenes_pdf, LabelScene, RasterFallback, ScenePngOptions, SceneStats,
};
pub use drawers::renderer::Renderer;
pub use elements::drawer_options::DrawerOptions;
pub use elements::label_info::LabelInfo;
pub use error::LabelizeError;
pub use images::monochrome::encode_png;
pub use images::pdf::encode_pdf;
pub use lang::{
    detect_language, format_source, parse_labels, parse_labels_with_origin,
    parse_labels_with_text_options, validate, EplOrigin, InputOptions, Language, ValidationReport,
};
pub use output::{
    render_label_with_output, render_label_with_text_options, render_pdf_with_origin,
    render_pdf_with_output, render_pdf_with_text_options, render_png_with_origin,
    render_png_with_output, render_png_with_text_options, OutputMode, OutputOptions,
};
pub use parsers::{
    CpclParser, DplParser, EplParser, TsplParser, ZplFieldMode, ZplParseOptions, ZplParser,
};
pub use render::{
    render_pdf, render_png, RenderOptions, Rendered, TextOptions, DEFAULT_LABEL_HEIGHT_MM,
    DEFAULT_LABEL_WIDTH_MM,
};
pub use reverse::{
    encode_image_bytes, image_to_tspl, image_to_zpl, tspl_from_image_bytes, zpl_from_image_bytes,
    ReverseLanguage, ReverseOptions,
};
pub use template::{PrintTemplate, TemplateField, TemplateProblem, TemplateUse, TemplateValues};

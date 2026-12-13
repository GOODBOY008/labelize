//! Per-job Unicode layout policy and reusable, immutable font resources.
//! Printer-specific decoding stays in the parsers. Font lookup never reads
//! the host locale, system font directories or network.
mod locale;
mod options;
mod registry;
pub(crate) mod resolver;
pub(crate) mod script;

pub use crate::elements::font::FontFamily;
pub use options::{MissingGlyphPolicy, TextMode, TextOptions};
pub use registry::{FontEntry, FontRegistry, FontRegistryBuilder};

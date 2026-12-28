//! Shared selection policy. The caller supplies the effective glyph lookup,
//! including any resident-face substitutions, to both measuring and painting.
use super::TextOptions;
use crate::{
    elements::{font::FontResources, font_face::FontFace, text_field::TextField},
    LabelizeError,
};
use ab_glyph::{Font, FontRef};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug)]
pub(crate) enum FontSource {
    Resident(FontFace),
    Supplied(std::sync::Arc<[u8]>),
}

impl FontSource {
    pub fn ttf_data(&self) -> &[u8] {
        match self {
            Self::Resident(face) => face.ttf_data(),
            Self::Supplied(bytes) => bytes,
        }
    }
}
impl PartialEq for FontSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Resident(a), Self::Resident(b)) => a == b,
            (Self::Supplied(a), Self::Supplied(b)) => std::sync::Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}
impl Eq for FontSource {}

pub(crate) struct FontResolver;

impl FontResolver {
    /// Build a per-field list. Explicit fonts come first. Only bring in
    /// registry fonts for unresolved clusters, so a downloaded or registered
    /// font that covers the field does not force the embedded asset to inflate.
    pub fn sources(
        text: &TextField,
        resources: &FontResources,
        options: &TextOptions,
    ) -> Result<Vec<FontSource>, LabelizeError> {
        // An international face denotes a family request. Its resident
        // substitute must not hide a registered regional variant, even for
        // characters present in both fonts. Actual downloaded fonts and
        // their explicit links always retain priority.
        let family = resources.family.map(|request| request.family);
        let mut sources = Vec::new();
        if let Some(bytes) = &resources.primary {
            sources.push(FontSource::Supplied(bytes.clone()));
        } else if family.is_none() {
            sources.push(FontSource::Resident(text.font.face));
        }
        sources.extend(
            resources
                .fallbacks
                .iter()
                .cloned()
                .map(FontSource::Supplied),
        );
        // P–V use a proportional Latin face. Keep the previous bold mono
        // coverage for extended characters outside that subset, after any
        // explicit links. Both faces share the same resident baseline.
        if family.is_none()
            && resources.primary.is_none()
            && text.font.face == FontFace::ResidentBitmap
        {
            sources.push(FontSource::Resident(FontFace::BitmapBoldWide));
        }
        if family.is_none() && !options.is_unicode() {
            if !resources.fallbacks.is_empty() {
                sources.push(FontSource::Resident(FontFace::CondensedBold));
            }
            return Ok(sources);
        }

        let mut pending = text.text.graphemes(true).collect::<Vec<_>>();
        for source in &sources {
            let font = FontRef::try_from_slice(source.ttf_data())
                .map_err(|e| LabelizeError::Render(e.to_string()))?;
            pending.retain(|cluster| {
                !covers_cluster(cluster, |c| {
                    let letter = match source {
                        FontSource::Resident(face) if face.uppercases_input() => {
                            c.to_ascii_uppercase()
                        }
                        FontSource::Resident(FontFace::CondensedBold)
                            if crate::tuning::font0_is_labelary_blanked(c) =>
                        {
                            return false
                        }
                        _ => c,
                    };
                    font.glyph_id(letter).0 != 0
                })
            });
            if pending.is_empty() {
                return Ok(sources);
            }
        }
        // An explicit family is part of the field, independent of automatic
        // fallback. Printer mode may use only that family's untagged faces.
        for entry in options
            .fonts
            .candidates(family, options.locale(), options.is_unicode())
        {
            let before = pending.len();
            pending.retain(|cluster| !covers_cluster(cluster, |c| entry.covers(c)));
            if pending.len() < before {
                sources.push(FontSource::Supplied(entry.bytes.clone()));
            }
            if pending.is_empty() && !sources.is_empty() {
                return Ok(sources);
            }
        }
        if family.is_some() {
            sources.push(FontSource::Resident(text.font.face));
        }
        if !options.is_unicode() {
            return Ok(sources);
        }
        for &face in options.fonts.embedded_faces() {
            if !sources.contains(&FontSource::Resident(face)) {
                sources.push(FontSource::Resident(face));
            }
        }
        Ok(sources)
    }

    /// Never split a grapheme across two fonts. Format controls affect the
    /// surrounding text and do not require independent printable glyphs.
    pub fn select(
        cluster: &str,
        count: usize,
        unicode: bool,
        mut covers: impl FnMut(usize, char) -> bool,
    ) -> Option<usize> {
        (0..count).find(|&i| {
            if unicode {
                covers_cluster(cluster, |c| covers(i, c))
            } else {
                cluster
                    .chars()
                    .all(|c| c.is_control() || c == '\u{200d}' || covers(i, c))
            }
        })
    }

    pub fn missing(options: &TextOptions, cluster: &str) -> LabelizeError {
        let codepoints = cluster
            .chars()
            .filter(|&c| requires_glyph(c))
            .map(|c| format!("U+{:04X}", c as u32))
            .collect::<Vec<_>>()
            .join(" ");
        LabelizeError::Parse(format!(
            "label {}: missing glyph for {codepoints}",
            options.label_number
        ))
    }
}

fn covers_cluster(cluster: &str, mut covers: impl FnMut(char) -> bool) -> bool {
    cluster.chars().all(|c| !requires_glyph(c) || covers(c))
}

pub(crate) fn requires_glyph(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{2069}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{e0100}'..='\u{e01ef}')
}

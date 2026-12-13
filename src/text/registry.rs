use super::{locale, FontFamily};
use crate::{elements::font_face::FontFace, LabelizeError};
use ab_glyph::{Font, FontRef};
use rustybuzz::ttf_parser::{name_id, Face, PlatformId};
use std::sync::Arc;

/// A named, validated single-face outline font with optional language tags.
#[derive(Clone)]
pub struct FontEntry {
    id: String,
    family: Option<FontFamily>,
    locales: Vec<String>,
    pub(crate) bytes: Arc<[u8]>,
    coverage: Arc<[u64]>,
    units_per_em: u16,
}

impl FontEntry {
    pub fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    /// Whether this face maps a Unicode scalar to a nonzero glyph.
    pub fn covers(&self, c: char) -> bool {
        let i = c as usize;
        self.coverage
            .get(i / 64)
            .is_some_and(|word| word & (1 << (i % 64)) != 0)
    }

    pub fn id(&self) -> &str {
        &self.id
    }
    /// `None` denotes a general fallback, independent of the selected family.
    pub fn family(&self) -> Option<FontFamily> {
        self.family
    }
    pub fn locales(&self) -> &[String] {
        &self.locales
    }
}

impl std::fmt::Debug for FontEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontEntry")
            .field("id", &self.id)
            .field("family", &self.family)
            .field("locales", &self.locales)
            .field("byte_count", &self.bytes.len())
            .finish()
    }
}

/// Keep private font bytes out of registry and builder debug output.
#[derive(Clone)]
struct CondensedOutlines(Arc<[u8]>);

impl std::fmt::Debug for CondensedOutlines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CondensedOutlines")
            .field("byte_count", &self.0.len())
            .finish()
    }
}

/// A shareable immutable snapshot. No mutable process-wide font state.
#[derive(Clone, Debug)]
pub struct FontRegistry {
    entries: Arc<[FontEntry]>,
    embedded: bool,
    helvetica: Option<CondensedOutlines>,
}

impl Default for FontRegistry {
    fn default() -> Self {
        Self {
            entries: Arc::default(),
            embedded: true,
            helvetica: None,
        }
    }
}

impl FontRegistry {
    /// An empty builder. Enable the built-in fallback with
    /// [`FontRegistryBuilder::with_embedded_fonts`].
    pub fn builder() -> FontRegistryBuilder {
        FontRegistryBuilder::default()
    }
    pub fn entries(&self) -> &[FontEntry] {
        &self.entries
    }

    /// Whether a field can select a family without a locale or Unicode fallback.
    pub fn has_family_defaults(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.family.is_some() && entry.locales.is_empty())
    }

    pub(crate) fn helvetica_neue_condensed_bold(&self) -> Option<&Arc<[u8]>> {
        self.helvetica.as_ref().map(|face| &face.0)
    }

    pub(crate) fn embedded_faces(&self) -> &'static [FontFace] {
        if self.embedded {
            &[FontFace::BitmapSquare]
        } else {
            &[]
        }
    }

    pub(crate) fn candidates(
        &self,
        family: Option<FontFamily>,
        tag: Option<&str>,
        include_general: bool,
    ) -> Vec<&FontEntry> {
        let mut candidates: Vec<_> = self
            .entries
            .iter()
            .filter_map(|entry| {
                // Family variants precede general fallbacks. Without a locale,
                // select only a family's untagged default, preserving Auto's
                // registration order for ordinary, unscoped entries.
                match entry.family {
                    Some(requested) if Some(requested) != family => return None,
                    Some(_) if tag.is_none() && !entry.locales.is_empty() => return None,
                    None if !include_general => return None,
                    _ => {}
                }
                let rank = locale::rank(tag, &entry.locales)?;
                Some(((entry.family.is_none(), rank), entry))
            })
            .collect();
        candidates.sort_by_key(|(rank, _)| *rank);
        candidates.into_iter().map(|(_, entry)| entry).collect()
    }
}

/// Register fonts in priority order. Tagged entries match a requested locale
/// or its parents. Without a locale all general fallbacks are considered,
/// along with the untagged default of the requested family.
#[derive(Clone, Debug, Default)]
pub struct FontRegistryBuilder {
    entries: Vec<FontEntry>,
    embedded: bool,
    helvetica: Option<CondensedOutlines>,
}

fn parse_outline_font<'a>(
    id: &str,
    bytes: &'a [u8],
) -> Result<(FontRef<'a>, Face<'a>), LabelizeError> {
    let invalid = || LabelizeError::Parse(format!("invalid or unsupported font: {id}"));
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(LabelizeError::Parse(format!("font {id} exceeds 16 MiB")));
    }
    if bytes.starts_with(b"ttcf") {
        return Err(invalid());
    }
    let font = FontRef::try_from_slice(bytes).map_err(|_| invalid())?;
    let face = Face::parse(bytes, 0).map_err(|_| invalid())?;
    let tables = face.tables();
    if (tables.glyf.is_none() && tables.cff.is_none() && tables.cff2.is_none())
        || font.height_unscaled() <= 0.0
    {
        return Err(invalid());
    }
    Ok((font, face))
}

impl FontRegistryBuilder {
    pub fn with_embedded_fonts(mut self) -> Self {
        self.embedded = true;
        self
    }

    /// Use a separately licensed Helvetica Neue Condensed Bold face for the
    /// resident condensed face's ASCII letters and digits in Unicode mode.
    /// Supply a single TTF or OTF (up to 16 MiB) with the PostScript name
    /// `HelveticaNeue-CondensedBold`. This never registers a fallback font.
    /// Ensure your license covers your use, including any PDF embedding.
    pub fn with_helvetica_neue_condensed_bold(
        mut self,
        bytes: impl Into<Arc<[u8]>>,
    ) -> Result<Self, LabelizeError> {
        const NAME: &str = "HelveticaNeue-CondensedBold";
        if self.helvetica.is_some() {
            return Err(LabelizeError::Parse(format!("duplicate {NAME} override")));
        }
        let bytes = bytes.into();
        let (font, face) = parse_outline_font(NAME, &bytes)?;
        if !face.names().into_iter().any(|record| {
            record.name_id == name_id::POST_SCRIPT_NAME
                && (record.to_string().as_deref() == Some(NAME)
                    || (record.platform_id == PlatformId::Macintosh
                        && record.encoding_id == 0
                        && record.name == NAME.as_bytes()))
        }) {
            return Err(LabelizeError::Parse(format!(
                "expected PostScript name {NAME}"
            )));
        }
        for ch in ('0'..='9').chain('A'..='Z').chain('a'..='z') {
            let glyph = font.glyph_id(ch);
            if glyph.0 == 0 || font.outline(glyph).is_none() {
                return Err(LabelizeError::Parse(format!(
                    "{NAME} lacks an outline for {ch}"
                )));
            }
        }
        self.helvetica = Some(CondensedOutlines(bytes));
        Ok(self)
    }

    /// Add one TTF or OpenType face, up to 16 MiB. Collections, bitmap-only
    /// fonts and fonts without a usable Unicode character map are unsupported.
    pub fn register_bytes(
        self,
        id: &str,
        bytes: impl Into<Arc<[u8]>>,
        locales: &[&str],
    ) -> Result<Self, LabelizeError> {
        self.register(None, id, bytes.into(), locales)
    }

    /// Register an outline font only for fields requesting this family.
    /// Use no locale tags for the default face, or supply BCP 47 tags to
    /// override it for specific locales. The same font limits apply as
    /// for [`Self::register_bytes`].
    pub fn register_family_bytes(
        self,
        family: FontFamily,
        id: &str,
        bytes: impl Into<Arc<[u8]>>,
        locales: &[&str],
    ) -> Result<Self, LabelizeError> {
        self.register(Some(family), id, bytes.into(), locales)
    }

    fn register(
        mut self,
        family: Option<FontFamily>,
        id: &str,
        bytes: Arc<[u8]>,
        locales: &[&str],
    ) -> Result<Self, LabelizeError> {
        if id.trim().is_empty() || self.entries.iter().any(|entry| entry.id == id) {
            return Err(LabelizeError::Parse(format!(
                "empty or duplicate font id: {id}"
            )));
        }
        let locales = locales
            .iter()
            .map(|tag| locale::normalize(tag))
            .collect::<Result<_, _>>()?;
        let invalid = || LabelizeError::Parse(format!("invalid or unsupported font: {id}"));
        let (font, face) = parse_outline_font(id, &bytes)?;
        let tables = face.tables();
        // Keep every Unicode mapping, including several scalars that alias
        // the same glyph. The bitset is bounded by the Unicode scalar range.
        let mut coverage = Vec::new();
        for table in tables
            .cmap
            .ok_or_else(invalid)?
            .subtables
            .into_iter()
            .filter(|t| t.is_unicode())
        {
            table.codepoints(|n| {
                if let Some(c) = char::from_u32(n)
                    && font.glyph_id(c).0 != 0
                {
                    let i = n as usize;
                    if coverage.len() <= i / 64 {
                        coverage.resize(i / 64 + 1, 0u64);
                    }
                    coverage[i / 64] |= 1 << (i % 64);
                }
            });
        }
        if coverage.is_empty() {
            return Err(invalid());
        }
        let units_per_em = face.units_per_em();
        self.entries.push(FontEntry {
            id: id.into(),
            family,
            locales,
            bytes,
            coverage: coverage.into(),
            units_per_em,
        });
        Ok(self)
    }

    /// Freeze the validated set for sharing among renders.
    pub fn build(self) -> Result<FontRegistry, LabelizeError> {
        Ok(FontRegistry {
            entries: self.entries.into(),
            embedded: self.embedded,
            helvetica: self.helvetica,
        })
    }
}

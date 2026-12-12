use super::locale;
use crate::{elements::font_face::FontFace, LabelizeError};
use ab_glyph::{Font, FontRef};
use std::sync::Arc;

/// A named, validated single-face outline font with optional language tags.
#[derive(Clone)]
pub struct FontEntry {
    id: String,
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
    pub fn locales(&self) -> &[String] {
        &self.locales
    }
}

impl std::fmt::Debug for FontEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontEntry")
            .field("id", &self.id)
            .field("locales", &self.locales)
            .field("byte_count", &self.bytes.len())
            .finish()
    }
}

/// A shareable immutable snapshot. No mutable process-wide font state.
#[derive(Clone, Debug)]
pub struct FontRegistry {
    entries: Arc<[FontEntry]>,
    embedded: bool,
}

impl Default for FontRegistry {
    fn default() -> Self {
        Self {
            entries: Arc::default(),
            embedded: true,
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

    pub(crate) fn embedded_faces(&self) -> &'static [FontFace] {
        if self.embedded {
            &[FontFace::BitmapSquare]
        } else {
            &[]
        }
    }

    pub(crate) fn candidates(&self, tag: Option<&str>) -> Vec<&FontEntry> {
        let mut candidates: Vec<_> = self
            .entries
            .iter()
            .filter_map(|entry| Some((locale::rank(tag, &entry.locales)?, entry)))
            .collect();
        candidates.sort_by_key(|(rank, _)| *rank);
        candidates.into_iter().map(|(_, entry)| entry).collect()
    }
}

/// Register fonts in priority order. Tagged entries match a requested locale
/// or its parents. If no locale is requested, all entries are considered.
#[derive(Clone, Debug, Default)]
pub struct FontRegistryBuilder {
    entries: Vec<FontEntry>,
    embedded: bool,
}

impl FontRegistryBuilder {
    pub fn with_embedded_fonts(mut self) -> Self {
        self.embedded = true;
        self
    }

    /// Add one TTF or OpenType face, up to 16 MiB. Collections, bitmap-only
    /// fonts and fonts without a usable Unicode character map are unsupported.
    pub fn register_bytes(
        mut self,
        id: &str,
        bytes: impl Into<Arc<[u8]>>,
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
        let bytes = bytes.into();
        let invalid = || LabelizeError::Parse(format!("invalid or unsupported font: {id}"));
        if bytes.len() > 16 * 1024 * 1024 {
            return Err(LabelizeError::Parse(format!("font {id} exceeds 16 MiB")));
        }
        if bytes.starts_with(b"ttcf") {
            return Err(invalid());
        }
        let font = FontRef::try_from_slice(&bytes).map_err(|_| invalid())?;
        let face = rustybuzz::ttf_parser::Face::parse(&bytes, 0).map_err(|_| invalid())?;
        let tables = face.tables();
        if (tables.glyf.is_none() && tables.cff.is_none() && tables.cff2.is_none())
            || font.height_unscaled() <= 0.0
        {
            return Err(invalid());
        }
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
        })
    }
}

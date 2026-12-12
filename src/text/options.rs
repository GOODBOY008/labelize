use super::{locale, FontRegistry};
use crate::LabelizeError;
use std::sync::Arc;

/// Preserve the printer's character and font rules, or allow Unicode fallback.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextMode {
    #[default]
    Printer,
    Unicode,
}

/// Behavior when no available font can display an entire grapheme.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MissingGlyphPolicy {
    /// Retain the printer's blank advance or missing-glyph marker.
    #[default]
    Preserve,
    /// Fail the render before emitting a partial label.
    Error,
}

/// Configuration for a single job. Clones share the immutable font data.
#[derive(Clone, Debug)]
pub struct TextOptions {
    pub(crate) mode: TextMode,
    pub(crate) locale: Option<Arc<str>>,
    pub(crate) fonts: FontRegistry,
    pub(crate) missing: MissingGlyphPolicy,
    pub(crate) label_number: usize,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self {
            mode: TextMode::Printer,
            locale: None,
            fonts: FontRegistry::default(),
            missing: MissingGlyphPolicy::Preserve,
            label_number: 1,
        }
    }
}

impl TextOptions {
    pub fn unicode() -> Self {
        Self {
            mode: TextMode::Unicode,
            ..Default::default()
        }
    }

    /// Shared validation for native and WebAssembly entry points.
    pub fn from_params(
        mode: &str,
        locale: Option<&str>,
        strict: bool,
    ) -> Result<Self, LabelizeError> {
        match mode {
            "printer" if locale.is_some() || strict => Err(LabelizeError::Parse(
                "locale and strict glyph checking require Unicode text mode".into(),
            )),
            "printer" => Ok(Self::default()),
            "unicode" => {
                let mut options = Self::unicode();
                if let Some(tag) = locale {
                    options = options.with_locale(tag)?;
                }
                if strict {
                    options.missing = MissingGlyphPolicy::Error;
                }
                Ok(options)
            }
            _ => Err(LabelizeError::Parse(
                "text_mode must be printer or unicode".into(),
            )),
        }
    }

    pub fn mode(&self) -> TextMode {
        self.mode
    }
    pub fn is_unicode(&self) -> bool {
        self.mode == TextMode::Unicode
    }
    pub fn is_strict(&self) -> bool {
        self.is_unicode() && self.missing == MissingGlyphPolicy::Error
    }
    pub fn locale(&self) -> Option<&str> {
        self.locale.as_deref()
    }

    /// Select a regional preference for fallback fonts in Unicode mode.
    pub fn with_locale(mut self, tag: &str) -> Result<Self, LabelizeError> {
        if !self.is_unicode() {
            return Err(LabelizeError::Parse(
                "locale requires Unicode text mode".into(),
            ));
        }
        self.locale = Some(locale::normalize(tag)?.into());
        Ok(self)
    }

    pub fn with_font_registry(mut self, fonts: FontRegistry) -> Self {
        self.fonts = fonts;
        self
    }

    pub fn with_missing_glyph_policy(mut self, policy: MissingGlyphPolicy) -> Self {
        self.missing = policy;
        self
    }

    /// Set the one-based diagnostic page number for rendering a parsed label.
    pub fn with_label_number(mut self, number: usize) -> Self {
        self.label_number = number.max(1);
        self
    }
}

//! Template writer constraints. No printer is contacted. These are static
//! options for a target, not a guarantee that a particular record fits.
use super::*;

/// Inclusive endpoints. Several ranges describe a pitch with holes on a
/// printer's native grid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct DotRange {
    pub min: u32,
    pub max: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct DeviceFont {
    pub id: &'static str,
    pub default: bool,
    pub utf8: bool,
    pub max_magnification: u32,
}

/// A path uses a device drive, a colon and an ASCII file name. The actual
/// font and glyph coverage still depend on the printer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct FontPath {
    pub drives: &'static str,
    pub max_bytes: usize,
    pub punctuation: &'static str,
}

impl FontPath {
    pub fn accepts(&self, name: &str) -> bool {
        let b = name.as_bytes();
        (3..=self.max_bytes).contains(&b.len())
            && self.drives.as_bytes().contains(&b[0])
            && b[1] == b':'
            && b[2..]
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || self.punctuation.as_bytes().contains(c))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct Pdf417Options {
    /// True when the printer command can retain column count zero. Otherwise
    /// [Symbol::for_target] resolves it from the encoded sample.
    pub automatic_at_bind: bool,
    pub max_columns: u8,
    pub min_security: u8,
    pub max_security: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct SymbolCapabilities {
    pub kind: &'static str,
    /// Left, top, right, bottom before rotation, in modules.
    pub quiet: [u16; 4],
    pub symmetric_quiet: u16,
    /// Opt-in geometry. Serialized separately to preserve the v1 table.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub margins: MarginPolicy,
    /// Clockwise degrees, independent of command syntax.
    pub rotations: Vec<u16>,
    pub module_dots: Vec<DotRange>,
    /// Native Data Matrix shape option.
    pub rectangular: Option<bool>,
    pub pdf417: Option<Pdf417Options>,
    /// Payload, capacity, actual placement and clipping require real data.
    pub requires_binding: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct Capabilities {
    pub version: u32,
    pub language: Language,
    pub dpmm: u32,
    pub page_height: u32,
    pub page_width: DotRange,
    pub continuous: bool,
    pub gap_dots: Option<DotRange>,
    /// Configurable template charsets. ZPL markers always use UTF-8.
    pub encodings: Vec<&'static str>,
    pub fonts: Vec<DeviceFont>,
    pub font_path: Option<FontPath>,
    pub text_rotations: Vec<u16>,
    pub text_blocks: bool,
    pub reverse: bool,
    pub symbols: Vec<SymbolCapabilities>,
}

const TURNS: [FieldOrientation; 4] = [Normal, Rotated90, Rotated180, Rotated270];

impl Target {
    pub(super) fn pdf417_options(self) -> Pdf417Options {
        Pdf417Options {
            automatic_at_bind: self.language == Language::Zpl,
            max_columns: 30,
            min_security: u8::from(self.language == Language::Epl),
            max_security: 8,
        }
    }

    pub(super) fn font_path(self) -> Option<FontPath> {
        (self.language == Language::Zpl).then_some(FontPath {
            drives: "REBAZ",
            max_bytes: 128,
            punctuation: "._-",
        })
    }

    pub(super) fn supports_rectangle(self) -> bool {
        matches!(self.language, Language::Tspl | Language::Zpl)
    }

    pub(super) fn supports_reverse(self) -> bool {
        self.language == Language::Zpl
    }

    /// The pitch ranges come from the same representability check used
    /// when building a command, including non-contiguous metric steps.
    pub fn symbol_capabilities(self, kind: Barcode) -> SymbolCapabilities {
        let (left, right, side) = kind.quiet();
        let mut ranges: Vec<DotRange> = Vec::new();
        for pitch in 1..=self.max_module(kind) {
            if !self.pitch_allowed(kind, pitch) {
                continue;
            }
            if let Some(last) = ranges.last_mut().filter(|r| r.max + 1 == pitch) {
                last.max = pitch;
            } else {
                ranges.push(DotRange {
                    min: pitch,
                    max: pitch,
                });
            }
        }
        SymbolCapabilities {
            kind: kind.name(),
            quiet: [left as u16, side as u16, right as u16, side as u16],
            symmetric_quiet: kind.symmetric_quiet(),
            margins: kind.margin_policy(),
            rotations: TURNS
                .into_iter()
                .filter(|r| self.orientation_error(kind, *r).is_none())
                .map(|r| r as u16 * 90)
                .collect(),
            module_dots: ranges,
            rectangular: matches!(kind, DataMatrix { .. }).then(|| self.supports_rectangle()),
            pdf417: matches!(kind, Pdf417 { .. }).then(|| self.pdf417_options()),
            requires_binding: true,
        }
    }

    /// Query the native writer. Always bind and check the actual job before
    /// output. A printer's installed fonts and sensors are not discoverable here.
    ///
    /// ```
    /// use labelize::{Language, native::{Target, Barcode}};
    /// let printer = Target::new(Language::Epl, 8, 320)?;
    /// assert_eq!(printer.capabilities().gap_dots.unwrap().min, 16);
    /// let code = printer.symbol_capabilities(Barcode::Ean13);
    /// assert_eq!(code.quiet, [11, 0, 7, 0]);
    /// # Ok::<(), labelize::LabelizeError>(())
    /// ```
    pub fn capabilities(self) -> Capabilities {
        let inline = self.zpl_template().is_ok();
        let encodings = if inline {
            vec!["utf8"]
        } else {
            [(false, "ascii"), (true, "utf8")]
                .into_iter()
                .filter_map(|(utf8, name)| self.template(utf8).ok().map(|_| name))
                .collect()
        };
        let fonts = self
            .resident_ids()
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                let font = self.font(id, false).expect("registered resident font");
                DeviceFont {
                    id,
                    default: i == 0,
                    utf8: self.font(id, true).is_ok(),
                    max_magnification: font.max_magnification(),
                }
            })
            .collect();
        Capabilities {
            version: 1,
            language: self.language,
            dpmm: self.dpmm,
            page_height: self.page_height,
            page_width: self.width_range(),
            gap_dots: self.gap_range(),
            continuous: self
                .page(self.width_range().min, Media::EplContinuous)
                .is_ok(),
            encodings,
            fonts,
            font_path: self.font_path(),
            text_blocks: inline,
            reverse: self.supports_reverse(),
            text_rotations: TURNS.into_iter().map(|r| r as u16 * 90).collect(),
            symbols: [
                Code128,
                Code39,
                Ean13,
                Ean8,
                Upca,
                Itf,
                Qr(QrErrorCorrectionLevel::M),
                DataMatrix { rectangular: false },
                Pdf417 {
                    columns: 3,
                    security: 2,
                },
                Aztec,
            ]
            .map(|kind| self.symbol_capabilities(kind))
            .into(),
        }
    }
}

impl Barcode {
    /// Resolve a symmetric design margin. Zero means the automatic margin.
    /// Check the actual printed body separately after substitution.
    pub fn resolve_quiet(self, requested: u16) -> Result<u16> {
        self.resolve_quiet_checked(requested).map_err(Into::into)
    }

    /// Validate a design margin, retaining the actual and required module counts.
    pub fn resolve_quiet_checked(self, requested: u16) -> DeviceResult<u16> {
        let minimum = self.symmetric_quiet();
        match requested {
            0 => Ok(minimum),
            n if n >= minimum => Ok(n),
            _ => Err(DeviceIssue::invalid(
                "barcode.quiet_too_small",
                format!("{} requires at least {minimum} quiet modules", self.name()),
            )
            .symbol(self)
            .value(Unit::Modules, requested, Some(minimum.into()), None)),
        }
    }
}

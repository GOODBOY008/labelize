//! Planning native printer fields in dots. The caller selects a physical
//! target and positions the ink. Language rules translate it to a device
//! anchor, dot pitch and bar height. Input printer programs are never edited.
mod bounds;
mod capabilities;
pub use capabilities::{
    Capabilities, DeviceFont, DotRange, FontPath, Pdf417Options, SymbolCapabilities,
};
mod commands;
mod issue;
pub use issue::{DeviceIssue, DeviceResult, Disposition, Unit};
mod fonts;
mod layout;
pub use layout::{
    CaptionSpace, FieldRect, MeasuredField, ModuleSize, NativeField, SymbolLayout, SymbolOptions,
};
mod media;
mod writer;
use super::retail::Retail;
use crate::drawers::renderer::field_anchor;
use crate::elements::{barcode_qr::QrErrorCorrectionLevel, field_orientation::FieldOrientation};
use crate::error::Result;
pub use crate::margins::{MarginPolicy, UncheckedMargin};
use crate::{LabelizeError, Language};
pub use bounds::{Align, Bounds};
pub use commands::{Command, Symbol};
pub use fonts::{ResidentFont, ResidentText, TextExtent};
pub use media::{Media, PageCommands};
pub use writer::{TemplateWriter, ZplText};
use Barcode::*;
use FieldOrientation::*;

fn error(message: impl Into<String>) -> LabelizeError {
    LabelizeError::Encode(message.into())
}

/// Native barcode types supported by the template writer. PDF417 column
/// count zero requests automatic selection from the sample.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Barcode {
    Code128,
    Code39,
    Ean13,
    Ean8,
    Upca,
    Itf,
    Qr(QrErrorCorrectionLevel),
    DataMatrix { rectangular: bool },
    Pdf417 { columns: u8, security: u8 },
    Aztec,
}

/// Coordinates are the top left of the *displayed* ink, after rotation.
/// Width and height describe that ink *before* rotation, including guards
/// but excluding captions and quiet zones. All distances are whole dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InkBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub orientation: FieldOrientation,
}

/// Native template targets use whole dots at the 203 or 300 dpi class.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target {
    language: Language,
    dpmm: u32,
    page_height: u32,
}

/// Native command parameters. DPL uses tenths of a millimetre for its
/// column, row and linear height. Its module units depend on symbology.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Placement {
    pub x: u32,
    pub y: u32,
    pub module: u32,
    pub bar_height: u32,
    pub angle: u16,
    /// Planned ink after rotation and quantization to native device units.
    pub ink: Bounds,
    /// Ink plus the required or recommended blank margins, in output dots.
    pub with_quiet: Bounds,
}

impl Barcode {
    pub fn name(self) -> &'static str {
        match self {
            Code128 => "code128",
            Code39 => "code39",
            Ean13 => "ean13",
            Ean8 => "ean8",
            Upca => "upca",
            Itf => "itf",
            Qr(_) => "qr",
            DataMatrix { .. } => "datamatrix",
            Pdf417 { .. } => "pdf417",
            Aztec => "aztec",
        }
    }

    fn retail(self) -> Option<Retail> {
        match self {
            Ean13 => Some(Retail::Ean13),
            Ean8 => Some(Retail::Ean8),
            Upca => Some(Retail::Upca),
            _ => None,
        }
    }

    fn matrix(self) -> bool {
        matches!(self, Qr(_) | DataMatrix { .. } | Pdf417 { .. } | Aztec)
    }
}

impl Target {
    pub fn new(language: Language, dpmm: i32, page_height: u32) -> Result<Self> {
        Self::new_checked(language, dpmm, page_height).map_err(Into::into)
    }

    pub fn new_checked(language: Language, dpmm: i32, page_height: u32) -> DeviceResult<Self> {
        let invalid = |code| {
            let mut problem = DeviceIssue::invalid(
                code,
                "Use 8 or 12 dots/mm and a page height of 1 to 32000 dots",
            );
            problem.language = Some(language);
            problem
        };
        if !matches!(dpmm, 8 | 12) {
            return Err(invalid("device.resolution").value(
                Unit::DotsPerMm,
                dpmm,
                Some(8),
                Some(12),
            ));
        }
        if !(1..=32000).contains(&page_height) {
            return Err(invalid("device.page_height").value(
                Unit::Dots,
                page_height,
                Some(1),
                Some(32000),
            ));
        }
        Ok(Self {
            language,
            dpmm: dpmm as u32,
            page_height,
        })
    }

    fn guard_height(self, kind: Barcode) -> u32 {
        kind.retail().map_or(0, |retail| {
            if self.language == Language::Zpl {
                u32::from(super::zpl::stored_formats::RETAIL_GUARDS.height)
            } else {
                retail.guard_height() as u32
            }
        })
    }

    fn max_module(self, kind: Barcode) -> u32 {
        use Language::*;
        match (self.language, kind) {
            (Zpl | Epl, Qr(_)) => 100,
            (Zpl, DataMatrix { .. }) => 32000,
            (Tspl, Aztec) => 20,
            (Epl, Pdf417 { .. }) => 9,
            (Cpcl, Qr(_)) => 32,
            (Dpl, Code39 | Itf) => 8,
            (Dpl, Qr(_) | Aztec) => (24 * self.dpmm + 5) / 10,
            (Dpl, DataMatrix { .. }) => 24 * self.dpmm / 8,
            (Dpl, Pdf417 { .. }) => self.dpmm,
            (Dpl, _) => 24,
            (Epl, Aztec) => 55,
            (Epl, DataMatrix { .. }) => 40,
            _ => 10,
        }
    }

    fn units(self, dots: u32, per_mm: u32) -> u32 {
        (dots * per_mm + self.dpmm / 2) / self.dpmm
    }

    fn dpl_pitch(self, kind: Barcode, m: u32) -> Option<u32> {
        let exact = |dots: u32, per_mm: u32| {
            let units = self.units(dots, per_mm).max(1);
            (units <= 24 && (units * self.dpmm + per_mm / 2) / per_mm == dots).then_some(units)
        };
        match kind {
            Qr(_) | Aztec => exact(m, 10),
            DataMatrix { .. } => exact(m, 8),
            Pdf417 { .. } => {
                exact(3 * m, 8)?;
                exact(m, 8)
            }
            _ => Some(m),
        }
    }

    /// Return the largest exactly representable pitch at or below the
    /// requested value when automatic. A fixed request never shrinks.
    pub fn module(self, kind: Barcode, requested: u32, automatic: bool) -> Result<u32> {
        self.module_checked(kind, requested, automatic)
            .map_err(Into::into)
    }

    /// Select only an exactly representable pitch. A fixed request is never rounded down.
    pub fn module_checked(
        self,
        kind: Barcode,
        requested: u32,
        automatic: bool,
    ) -> DeviceResult<u32> {
        let max = requested.min(self.max_module(kind));
        let min = if automatic { 1 } else { requested.max(1) };
        if let Some(pitch) = (min..=max).rev().find(|&m| self.pitch_allowed(kind, m)) {
            return Ok(pitch);
        }
        let limits = self.symbol_capabilities(kind).module_dots;
        let issue = DeviceIssue::invalid("barcode.module_unavailable", format!(
            "This printer cannot represent a {requested}-dot module at {} dots/mm. Use automatic sizing or change the module width.", self.dpmm))
            .at(self).symbol(kind).value(Unit::Dots, requested,
                limits.first().map(|r| r.min.into()), limits.last().map(|r| r.max.into()));
        Err(if (1..=32000).contains(&requested) {
            issue.fixed()
        } else {
            issue
        })
    }

    fn pitch_allowed(self, kind: Barcode, m: u32) -> bool {
        (self.language != Language::Dpl || self.dpl_pitch(kind, m).is_some())
            && !(self.language == Language::Epl && matches!(kind, Pdf417 { .. }) && m < 2)
    }

    fn orientation_error(
        self,
        kind: Barcode,
        orientation: FieldOrientation,
    ) -> Option<&'static str> {
        match self.language {
            Language::Cpcl if !matches!(orientation, Normal | Rotated270) => {
                Some("CPCL barcodes support 0° or 270° rotation")
            }
            Language::Zpl if matches!(kind, Qr(_)) && orientation != Normal => {
                Some("Native ZPL QR requires 0° rotation")
            }
            Language::Epl
                if orientation != Normal && kind.matrix() && !matches!(kind, Pdf417 { .. }) =>
            {
                Some("This EPL2 matrix field requires 0° rotation")
            }
            _ => None,
        }
    }

    /// Convert ink placement to the coordinate system used by a native
    /// command. Out-of-range origins are rejected rather than clipped.
    pub fn place(self, kind: Barcode, ink: InkBox, module: u32) -> Result<Placement> {
        self.place_checked(kind, ink, module).map_err(Into::into)
    }

    /// Resolve the actual device origin, guard height and quantized extent.
    pub fn place_checked(self, kind: Barcode, ink: InkBox, module: u32) -> DeviceResult<Placement> {
        self.module_checked(kind, module, false)?;
        let issue = |code, detail| DeviceIssue::invalid(code, detail).at(self).symbol(kind);
        let InkBox {
            mut x,
            mut y,
            width,
            height,
            orientation,
        } = ink;
        if width == 0 || height == 0 || width > 32000 || height > 32000 || x > 32000 || y > 32000 {
            return Err(issue("barcode.extent", "Invalid barcode extent"));
        }
        if let Some(reason) = self.orientation_error(kind, orientation) {
            return Err(issue("barcode.rotation", reason).fixed().value(
                Unit::Degrees,
                (orientation as u16) * 90,
                None,
                None,
            ));
        }
        let mut angle = (orientation as u16) * 90;
        let guard = self.guard_height(kind);
        let mut bar_height = height
            .checked_sub(guard)
            .filter(|&h| h > 0)
            .ok_or_else(|| {
                issue(
                    "barcode.guard_height",
                    "Barcode height is too small for the retail guard bars",
                )
                .value(Unit::Dots, height, Some(i64::from(guard) + 1), None)
            })?;
        let mut pitch = module;
        if self.language == Language::Dpl {
            let (dx, dy) = field_anchor(width as i32, height as i32, orientation, true, false);
            x = self.units(x + dx as u32, 10);
            let row = self.page_height.checked_sub(y + dy as u32).ok_or_else(|| {
                issue("field.outside_media", "DPL field falls outside the media").value(
                    Unit::Dots,
                    y + dy as u32,
                    None,
                    Some(self.page_height.into()),
                )
            })?;
            y = self.units(row, 10);
            if x > 9999 || y > 9999 {
                return Err(issue(
                    "field.position_range",
                    "DPL position or size exceeds four digits",
                )
                .fixed()
                .value(Unit::DeviceUnits, x.max(y), Some(0), Some(9999)));
            }
            if !kind.matrix() {
                bar_height = self.units(bar_height, 10);
                if !(1..=999).contains(&bar_height) {
                    return Err(issue(
                        "barcode.height_range",
                        "DPL bar height exceeds the three-digit field",
                    )
                    .fixed()
                    .value(Unit::DeviceUnits, bar_height, Some(1), Some(999)));
                }
            }
            pitch = self.dpl_pitch(kind, module).ok_or_else(|| {
                issue("barcode.pitch_inconsistent", "Invalid DPL module size").failure()
            })?;
        } else {
            // A page origin is relative to the shorter data bars.
            match orientation {
                Rotated90 => x += guard,
                Rotated180 => y += guard,
                _ => {}
            }
            match self.language {
                Language::Cpcl => {
                    if !kind.matrix() {
                        // CPCL for Link-OS p.41 counts the final device dot.
                        pitch -= 1;
                        let leading =
                            kind.retail().map_or(0, |r| r.quiet_zones().0 as u32) * module;
                        if orientation == Normal {
                            x = x.checked_sub(leading).ok_or_else(|| {
                                issue(
                                    "barcode.leading_quiet",
                                    "CPCL barcode requires space for the leading quiet zone",
                                )
                                .value(
                                    Unit::Dots,
                                    x,
                                    Some(leading.into()),
                                    None,
                                )
                            })?;
                        } else {
                            y += width + leading;
                        }
                    }
                }
                Language::Tspl if matches!(kind, Pdf417 { .. }) => angle = (360 - angle) % 360,
                Language::Zpl if matches!(kind, Qr(_)) => {
                    // The generated ^BY uses a one-dot height at an ^FO anchor.
                    y = y.checked_sub(1).ok_or_else(|| {
                        issue("barcode.top_margin", "ZPL QR requires a top margin").value(
                            Unit::Dots,
                            y,
                            Some(1),
                            None,
                        )
                    })?;
                }
                _ => {}
            }
        }
        let (ink, with_quiet) = self.bounds(ink, kind, module, (x, y, bar_height, guard));
        Ok(Placement {
            ink,
            with_quiet,
            x,
            y,
            module: pitch,
            bar_height,
            angle,
        })
    }
}

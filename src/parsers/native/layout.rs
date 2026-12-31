//! One encoder sample, one local layout, one device transformation.
//! The compositor, the field writer and preflight can share the result.
use super::*;

/// Physical requests round once at the selected density. The resulting
/// pitch is fixed. Only Automatic may select a smaller device pitch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ModuleSize {
    #[default]
    Automatic,
    Dots(u32),
    Millimeters(f64),
}

/// Space measured by the caller for a human-readable line and the gap
/// above it. The writer never selects a document font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptionSpace {
    pub height: u32,
    pub gap: u32,
}

/// Alignment applies to the whole reserved rectangle. Linear bars fill
/// the available height. Pass None for symbols with no caption.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SymbolOptions {
    pub module: ModuleSize,
    /// Zero uses the symmetric design minimum.
    pub quiet_modules: u16,
    pub horizontal: Align,
    pub vertical: Align,
    pub caption: Option<CaptionSpace>,
    pub reverse: bool,
}

/// Rectangle relative to the unrotated object, in whole printer dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FieldRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl FieldRect {
    fn locate(self, area: InkBox) -> Result<InkBox> {
        area.locate(self.x, self.y, self.width, self.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SymbolLayout {
    /// Largest geometric pitch before checking the device grid.
    pub fitting_module_dots: u32,
    /// Selected pitch in physical dots, even for metric devices.
    pub module_dots: u32,
    pub quiet_modules: u16,
    pub available_height: u32,
    /// Minimum object width and height at the selected pitch, including
    /// the reserved caption, gap and any native guard extension.
    pub minimum_dots: [u32; 2],
    pub body: FieldRect,
    pub reserved: FieldRect,
    pub caption: Option<FieldRect>,
    /// Ink and reserved area on paper, before device quantization.
    pub ink: InkBox,
    pub with_quiet: Bounds,
}

/// A representable field. Compare the physical design to the device
/// placement to inspect any coordinate or bar height quantization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MeasuredField {
    pub layout: SymbolLayout,
    pub placement: Placement,
}

#[derive(Debug)]
#[non_exhaustive]
pub struct NativeField {
    pub measured: MeasuredField,
    pub command: Command,
}

impl Symbol {
    /// Standard single-line caption reserve for a linear symbol. The
    /// caller supplies the measured font height. The gap is half a
    /// millimetre, rounded to the nearest printer dot.
    pub fn caption_space(&self, height: u32, dpmm: u32) -> Option<CaptionSpace> {
        (!self.resolved.matrix()).then_some(CaptionSpace {
            height,
            gap: dpmm.div_ceil(2),
        })
    }

    /// Measure the artwork at printer resolution, without constraining
    /// the chosen pitch to a particular native command's device grid.
    pub fn measure_symbol(
        &self,
        area: InkBox,
        dpmm: u32,
        options: SymbolOptions,
    ) -> DeviceResult<SymbolLayout> {
        self.layout(area, dpmm, options, None)
    }

    fn layout(
        &self,
        area: InkBox,
        dpmm: u32,
        options: SymbolOptions,
        target: Option<Target>,
    ) -> DeviceResult<SymbolLayout> {
        let kind = self.resolved;
        let invalid = |code, detail| DeviceIssue::invalid(code, detail).symbol(kind);
        let bounds = |e| DeviceIssue::wrapping("field.bounds", e).symbol(kind);
        area.displayed().map_err(bounds)?;
        if dpmm == 0 {
            return Err(
                invalid("device.resolution", "Expected a positive printer density").value(
                    Unit::DotsPerMm,
                    dpmm,
                    Some(1),
                    None,
                ),
            );
        }
        let quiet_modules = kind.resolve_quiet_checked(options.quiet_modules)?;
        let (w, h) = self.modules.dimensions();
        if self.encoded_geometry != (kind, (w, h)) {
            return Err(invalid(
                "barcode.sample_changed",
                "Encode the new symbol before measuring it",
            ));
        }
        if w == 0 || h == 0 || w > 32000 || h > 32000 {
            return Err(invalid("barcode.extent", "Invalid barcode extent"));
        }
        let (caption, reserve) = match options.caption {
            None => (None, 0),
            Some(CaptionSpace { height, gap }) => {
                let reserve = u64::from(height) + u64::from(gap);
                if height == 0 {
                    return Err(invalid(
                        "barcode.caption_height",
                        "Barcode caption leaves no room for bars",
                    )
                    .value(Unit::Dots, 0, Some(1), None));
                }
                if reserve >= u64::from(area.height) {
                    return Err(invalid(
                        "barcode.caption_height",
                        "Barcode caption leaves no room for bars",
                    )
                    .value(
                        Unit::Dots,
                        reserve as i64,
                        None,
                        Some(i64::from(area.height) - 1),
                    ));
                }
                (
                    Some(FieldRect {
                        x: 0,
                        y: area.height - height,
                        width: area.width,
                        height,
                    }),
                    reserve as u32,
                )
            }
        };
        let available_height = area.height - reserve;
        let padding = u32::from(quiet_modules) * 2;
        let mut limit = area.width / (w + padding);
        if kind.matrix() {
            limit = limit.min(available_height / (h + padding));
        }
        let requested = match options.module {
            ModuleSize::Automatic => limit,
            ModuleSize::Dots(n) => n,
            ModuleSize::Millimeters(mm) if mm.is_finite() && mm > 0. => {
                (mm * f64::from(dpmm)).round() as u32
            }
            ModuleSize::Millimeters(_) => {
                return Err(invalid(
                    "barcode.module_invalid",
                    "Expected a positive module width",
                ))
            }
        };
        const DOES_NOT_FIT: &str = "Barcode does not fit at the selected module size; enlarge the object or use automatic sizing";
        if limit == 0 {
            let (code, actual, minimum) = if w + padding > area.width {
                ("barcode.object_width", area.width, w + padding)
            } else {
                ("barcode.object_height", area.height, h + padding + reserve)
            };
            return Err(invalid(code, DOES_NOT_FIT).value(
                Unit::Dots,
                actual,
                Some(minimum.into()),
                None,
            ));
        }
        if requested == 0 || requested > limit {
            return Err(invalid("barcode.module_fit", DOES_NOT_FIT).value(
                Unit::Dots,
                requested,
                Some(1),
                Some(limit.into()),
            ));
        }
        let (module_dots, guard) = match target {
            Some(t) => (
                t.module_checked(kind, requested, options.module == ModuleSize::Automatic)?,
                t.guard_height(kind),
            ),
            None => (requested, 0),
        };
        // The geometric limit bounds all products by the object extent.
        let margin = u32::from(quiet_modules) * module_dots;
        let width = (w + padding) * module_dots;
        let (height, side, minimum) = if kind.matrix() {
            let full = (h + padding) * module_dots;
            (full, margin, full)
        } else {
            (available_height, 0, guard + 1)
        };
        let reserved = FieldRect {
            x: options.horizontal.offset(area.width - width),
            y: options.vertical.offset(available_height - height),
            width,
            height,
        };
        let body = FieldRect {
            x: reserved.x + margin,
            y: reserved.y + side,
            width: w * module_dots,
            height: height - 2 * side,
        };
        Ok(SymbolLayout {
            fitting_module_dots: limit,
            module_dots,
            quiet_modules,
            available_height,
            minimum_dots: [width, minimum + reserve],
            body,
            reserved,
            caption,
            ink: body.locate(area).map_err(bounds)?,
            with_quiet: reserved
                .locate(area)
                .and_then(InkBox::displayed)
                .map_err(bounds)?,
        })
    }
}

impl Target {
    /// Measure an encoded sample using exactly the validation performed
    /// before writing a native field. A fixed-only alternative is explicit
    /// on the returned issue. Never use it for variable data.
    pub fn measure_symbol(
        self,
        symbol: &Symbol,
        area: InkBox,
        options: SymbolOptions,
    ) -> DeviceResult<MeasuredField> {
        let layout = symbol
            .layout(area, self.dpmm, options, Some(self))
            .map_err(|issue| issue.at(self))?;
        let placement = self.validate_barcode(
            symbol.for_target(self),
            layout.ink,
            layout.module_dots,
            options.reverse,
        )?;
        Ok(MeasuredField { layout, placement })
    }

    /// Produce the command directly from the measured device placement.
    /// The caller still supplies the expression and checks every bound job.
    pub fn plan_native_field(
        self,
        symbol: &Symbol,
        area: InkBox,
        options: SymbolOptions,
    ) -> DeviceResult<NativeField> {
        let measured = self.measure_symbol(symbol, area, options)?;
        let command = self.command_for(
            symbol.for_target(self),
            measured.layout.ink,
            measured.placement,
            options.reverse,
        )?;
        Ok(NativeField { measured, command })
    }
}

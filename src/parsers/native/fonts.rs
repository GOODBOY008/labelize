//! Export only verified font identifiers. Parsing an unknown name with a
//! fallback face is useful for a preview, but cannot prove device support.
use super::*;
use crate::elements::font_face::FontFace;
use crate::parsers::{cpcl, dpl, epl, tspl};

#[derive(Clone, Debug)]
pub struct ResidentFont {
    target: Target,
    id: String,
    advance: f64,
    height: f64,
    maximum: u32,
    wide: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TextExtent {
    pub width: u32,
    pub height: u32,
    pub factor: u32,
}

impl Target {
    /// The first entry is the default. A path-based font is not a
    /// resident identifier and must be checked separately.
    pub(super) fn resident_ids(self) -> &'static [&'static str] {
        match self.language {
            Language::Epl => &["1", "2", "3", "4", "5"],
            Language::Dpl => &["2", "0", "1"],
            Language::Cpcl => &["0", "7", "GBUNSG16.CPF", "GBUNSG24.CPF"],
            Language::Tspl => &[
                "1",
                "2",
                "3",
                "4",
                "5",
                "6",
                "7",
                "8",
                "TSS16.BF2",
                "TST16.BF2",
                "TTT16.BF2",
                "TSS24.BF2",
                "TST24.BF2",
                "TTT24.BF2",
            ],
            Language::Zpl => &[],
        }
    }

    /// Select a device-backed font with the same metrics used by the parser.
    /// A blank identifier selects the target's usual template font.
    pub fn font(self, id: &str, utf8: bool) -> Result<ResidentFont> {
        self.font_checked(id, utf8).map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::font].
    pub fn font_checked(self, id: &str, utf8: bool) -> DeviceResult<ResidentFont> {
        use Language::*;
        let ids = self.resident_ids();
        let id = if id.is_empty() {
            ids.first().copied().unwrap_or("")
        } else {
            id
        };
        if !ids.contains(&id) {
            return Err(DeviceIssue::invalid(
                "font.unknown",
                format!("Unverified {:?} device font '{id}'", self.language),
            )
            .at(self));
        }
        let (advance, height, maximum, wide) = match self.language {
            Epl => {
                let (_, h, advance) =
                    epl::fonts::text_cell(i32::from(id.as_bytes()[0] - b'0'), self.dpmm as i32);
                (f64::from(advance), f64::from(h), 8, false)
            }
            Dpl => {
                let (font, ratio) =
                    dpl::fonts::bitmap_metrics(id.as_bytes()[0], f64::from(self.dpmm));
                (font.width * ratio, font.height, 24, false)
            }
            Cpcl => {
                let font = cpcl::fonts::resident_font(id, 0);
                (
                    font.width,
                    font.height,
                    16,
                    font.face == FontFace::BitmapSquare,
                )
            }
            Tspl => {
                let font = tspl::fonts::resident_font(id);
                (
                    font.base_width,
                    font.base_height,
                    10,
                    font.face == FontFace::BitmapSquare,
                )
            }
            Zpl => unreachable!("ZPL fonts use device paths"),
        };
        if utf8 && !wide {
            return Err(DeviceIssue::invalid(
                "font.utf8",
                "Select a verified printer CJK font for UTF-8 text",
            )
            .at(self));
        }
        Ok(ResidentFont {
            target: self,
            id: id.to_owned(),
            advance,
            height,
            maximum,
            wide,
        })
    }
}

impl ResidentFont {
    /// Largest whole-number magnification accepted by this device font.
    pub fn max_magnification(&self) -> u32 {
        self.maximum
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// Compute the extent in dots. Use a ceiling on height for a separate
    /// caption, otherwise select the nearest whole magnification.
    pub fn measure(&self, sample: &str, height_dots: u32, fit_below: bool) -> Result<TextExtent> {
        self.measure_checked(sample, height_dots, fit_below)
            .map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::measure].
    pub fn measure_checked(
        &self,
        sample: &str,
        height_dots: u32,
        fit_below: bool,
    ) -> DeviceResult<TextExtent> {
        if sample.len() > 65536
            || sample
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return Err(DeviceIssue::invalid(
                "text.single_line",
                "Use a single line of up to 65536 bytes for this printer text field",
            )
            .at(self.target));
        }
        if !self.wide && !sample.is_ascii() {
            return Err(DeviceIssue::invalid(
                "font.ascii",
                "This resident font requires ASCII text",
            )
            .at(self.target)
            .fixed());
        }
        let ratio = f64::from(height_dots) / self.height;
        let factor = (if fit_below {
            ratio.floor()
        } else {
            ratio.round()
        } as u32)
            .max(1);
        if factor > self.maximum {
            return Err(DeviceIssue::invalid(
                "font.magnification",
                "Font exceeds the supported device magnification",
            )
            .at(self.target)
            .fixed()
            .value(
                Unit::Magnification,
                factor,
                Some(1),
                Some(self.maximum.into()),
            ));
        }
        let cells = if self.wide {
            use ab_glyph::{Font, FontRef};
            let font =
                FontRef::try_from_slice(FontFace::BitmapSquare.ttf_data()).map_err(|_| {
                    DeviceIssue::invalid("font.unavailable", "Missing device font")
                        .at(self.target)
                        .failure()
                })?;
            let em = font.units_per_em().ok_or_else(|| {
                DeviceIssue::invalid("font.metrics", "Missing device font metrics")
                    .at(self.target)
                    .failure()
            })?;
            sample
                .chars()
                .map(|c| f64::from(font.h_advance_unscaled(font.glyph_id(c)) / em))
                .sum()
        } else {
            sample.chars().count() as f64
        };
        let width = (self.advance * f64::from(factor) * cells).round() as u32;
        let height = (self.height * f64::from(factor)).round() as u32;
        Ok(TextExtent {
            width,
            height,
            factor,
        })
    }

    /// Build one single-line field at a native printer origin. DPL takes
    /// the displayed top left and resolves its bottom-up coordinates here.
    /// Use [Self::aligned_command] for a displayed area on any target.
    pub fn command(
        &self,
        x: u32,
        y: u32,
        orientation: FieldOrientation,
        extent: TextExtent,
    ) -> Result<Command> {
        self.command_checked(x, y, orientation, extent)
            .map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::command].
    pub fn command_checked(
        &self,
        x: u32,
        y: u32,
        orientation: FieldOrientation,
        extent: TextExtent,
    ) -> DeviceResult<Command> {
        let id = &self.id;
        let TextExtent {
            factor: f,
            width,
            height,
        } = extent;
        if f == 0 || f > self.maximum || [width, height, x, y].into_iter().any(|v| v > 32000) {
            return Err(
                DeviceIssue::invalid("font.extent", "Invalid device font extent").at(self.target),
            );
        }
        let angle = orientation as u16 * 90;
        let (head, tail, codec) = match self.target.language {
            Language::Tspl => (
                format!("TEXT {x},{y},\"{id}\",{angle},{f},{f},\""),
                "\"\r\n",
                "tspl",
            ),
            Language::Epl => (
                format!("A{x},{y},{},{id},{f},{f},N,\"", angle / 90),
                "\"\r\n",
                "epl",
            ),
            Language::Cpcl => {
                let op = match orientation {
                    Normal => "TEXT",
                    Rotated90 => "T270",
                    Rotated180 => "T180",
                    Rotated270 => "T90",
                };
                (
                    format!("SETMAG {f} {f}\r\n{op} {id} 0 {x} {y} "),
                    "\r\n",
                    "line",
                )
            }
            Language::Dpl => {
                let (dx, dy) = field_anchor(width as i32, height as i32, orientation, true, false);
                let col = self.target.units(x + dx as u32, 10);
                let row = self.target.units(
                    self.target
                        .page_height
                        .checked_sub(y + dy as u32)
                        .ok_or_else(|| {
                            DeviceIssue::invalid(
                                "field.outside_media",
                                "DPL field falls outside the media",
                            )
                            .at(self.target)
                        })?,
                    10,
                );
                if row > 9999 || col > 9999 {
                    return Err(DeviceIssue::invalid(
                        "field.position_range",
                        "DPL position exceeds four digits",
                    )
                    .at(self.target)
                    .fixed()
                    .value(Unit::DeviceUnits, row.max(col), None, Some(9999)));
                }
                let scale = char::from_digit(f, 36).unwrap().to_ascii_uppercase();
                (
                    format!("{}{id}{scale}{scale}000{row:04}{col:04}", 1 + angle / 90),
                    "\r",
                    "line",
                )
            }
            Language::Zpl => {
                return Err(
                    DeviceIssue::invalid("font.target", "Use an explicit ZPL font field")
                        .at(self.target),
                )
            }
        };
        Ok(Command {
            target: self.target,
            base_kind: "text",
            head,
            tail,
            codec: codec.into(),
            parameters: "-".into(),
        })
    }
}

/// Style selected by the caller for a single resident line. A caption
/// uses the reserved top in the local object and rounds magnification down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResidentText {
    pub height_dots: u32,
    pub horizontal: Align,
    pub vertical: Align,
    pub caption_top: Option<u32>,
    pub reverse: bool,
    pub wrap: bool,
}

impl ResidentFont {
    /// Check device options, measure the actual line, then align it once.
    pub fn plan_line(
        &self,
        area: InkBox,
        sample: &str,
        style: ResidentText,
    ) -> DeviceResult<Command> {
        let invalid = |code, detail| DeviceIssue::invalid(code, detail).at(self.target);
        area.displayed()
            .map_err(|e| DeviceIssue::wrapping("field.bounds", e).at(self.target))?;
        if style.height_dots == 0 || style.height_dots > 32000 {
            return Err(
                invalid("font.size", "Invalid text size or line spacing").value(
                    Unit::Dots,
                    style.height_dots,
                    Some(1),
                    Some(32000),
                ),
            );
        }
        if style.caption_top.is_some_and(|top| top >= area.height) {
            return Err(invalid("font.placement", "Field exceeds its expected area"));
        }
        if style.reverse && !self.target.supports_reverse() {
            return Err(invalid(
                "field.reverse",
                "Reverse-color fields are unavailable for this target",
            )
            .fixed());
        }
        if style.wrap {
            return Err(
                invalid("text.wrap", "Use a single line for this printer text field").fixed(),
            );
        }
        let extent =
            self.measure_checked(sample, style.height_dots, style.caption_top.is_some())?;
        if let Some(top) = style.caption_top {
            let available = area.height - top + 1;
            if extent.height > available {
                return Err(
                    invalid("font.caption_fit", "Field exceeds its expected area")
                        .value(Unit::Dots, extent.height, None, Some(available.into()))
                        .fixed(),
                );
            }
        }
        self.aligned_command_checked(
            area,
            extent,
            style.horizontal,
            style.vertical,
            style.caption_top,
        )
    }

    /// Align a measured line. A caption can supply a top chosen by barcode
    /// layout. Its lower edge may round by one dot on the resident font grid.
    pub fn aligned_command(
        &self,
        area: InkBox,
        extent: TextExtent,
        horizontal: Align,
        vertical: Align,
        caption_top: Option<u32>,
    ) -> Result<Command> {
        self.aligned_command_checked(area, extent, horizontal, vertical, caption_top)
            .map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::aligned_command].
    pub fn aligned_command_checked(
        &self,
        area: InkBox,
        extent: TextExtent,
        horizontal: Align,
        vertical: Align,
        caption_top: Option<u32>,
    ) -> DeviceResult<Command> {
        if extent.width > area.width || extent.height > area.height {
            let (actual, max) = if extent.width > area.width {
                (extent.width, area.width)
            } else {
                (extent.height, area.height)
            };
            return Err(DeviceIssue::invalid(
                "font.fit",
                "Sample text exceeds the object at this device font size",
            )
            .at(self.target)
            .fixed()
            .value(Unit::Dots, actual, None, Some(max.into())));
        }
        let x = horizontal.offset(area.width - extent.width);
        let y = caption_top.unwrap_or_else(|| vertical.offset(area.height - extent.height));
        let pos = area
            .locate_inner(
                x,
                y,
                extent.width,
                extent.height,
                u32::from(caption_top.is_some()),
            )
            .map_err(|e| DeviceIssue::wrapping("font.placement", e).at(self.target))?;
        // Top-left resident text is anchored at the rotated local origin.
        // DPL already converts a displayed corner to its bottom-left home.
        let (dx, dy) = match (self.target.language, pos.orientation) {
            (Language::Dpl, _) | (_, Normal) => (0, 0),
            (_, Rotated90) => (extent.height, 0),
            (_, Rotated180) => (extent.width, extent.height),
            (_, Rotated270) => (0, extent.width),
        };
        self.command_checked(pos.x + dx, pos.y + dy, pos.orientation, extent)
    }
}

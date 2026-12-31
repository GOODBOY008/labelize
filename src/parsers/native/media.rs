//! Media setup for a native field stream. Keep the feed gap out of the
//! drawable canvas, and never silently choose a gap for unknown stock.
use super::*;

/// Media selection when writing a printer program. EPL's historical
/// zero-gap mode uses the configured height and reports that approximation.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum Media {
    #[default]
    Printer,
    EplContinuous,
    EplGap(u16),
}

/// Wrap fields in this prologue and terminator. Bitmap or download data is
/// inserted *between* these commands (DPL downloads precede the prologue).
#[non_exhaustive]
pub struct PageCommands {
    pub start: String,
    pub end: &'static str,
}

impl Target {
    pub(super) fn gap_range(self) -> Option<DotRange> {
        (self.language == Language::Epl).then_some(DotRange {
            min: if self.dpmm == 8 { 16 } else { 18 },
            max: 240,
        })
    }

    pub(super) fn width_range(self) -> DotRange {
        DotRange {
            min: if self.language == Language::Zpl { 2 } else { 1 },
            max: 32000,
        }
    }

    pub fn page(self, width: u32, media: Media) -> Result<PageCommands> {
        self.page_checked(width, media).map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::page].
    pub fn page_checked(self, width: u32, media: Media) -> DeviceResult<PageCommands> {
        let widths = self.width_range();
        let width_error = |msg| {
            DeviceIssue::invalid("device.page_width", msg)
                .at(self)
                .value(
                    Unit::Dots,
                    width,
                    Some(widths.min.into()),
                    Some(widths.max.into()),
                )
        };
        if width == 0 || width > widths.max {
            return Err(width_error("Invalid native page width"));
        }
        if self.language != Language::Epl && media != Media::Printer {
            return Err(
                DeviceIssue::invalid("device.stock", "EPL stock requires an EPL target").at(self),
            );
        }
        let height = self.page_height;
        let dpi = if self.dpmm == 8 { 200 } else { 300 };
        let (start, end) = match self.language {
            Language::Zpl => {
                if width < widths.min {
                    return Err(width_error("ZPL print width must be at least two dots"));
                }
                (
                    format!("^XA\n^MUD,{dpi},{dpi}\n^PW{width}\n^LL{height}\n^LH0,0\n"),
                    "^XZ\n",
                )
            }
            Language::Epl => {
                // The reference-point command selects the entire printhead.
                // Restore the origin *before* setting the desired width.
                let mut prefix = format!("N\r\nR0,0\r\nq{width}\r\n");
                let gap = match media {
                    Media::Printer => None,
                    Media::EplContinuous => Some(0),
                    Media::EplGap(dots) => {
                        let DotRange { min, max } = self.gap_range().unwrap();
                        if !(min..=max).contains(&u32::from(dots)) {
                            return Err(DeviceIssue::invalid(
                                "device.gap",
                                format!(
                                    "EPL gap must be {min} to {max} dots at {} dots/mm",
                                    self.dpmm
                                ),
                            )
                            .at(self)
                            .value(
                                Unit::Dots,
                                dots,
                                Some(min.into()),
                                Some(max.into()),
                            ));
                        }
                        Some(dots)
                    }
                };
                if let Some(gap) = gap {
                    prefix.push_str(&format!("Q{height},{gap}\r\n"));
                }
                (prefix, "P1\r\n")
            }
            Language::Cpcl => (
                format!("! 0 {dpi} {dpi} {height} 1\r\nPAGE-WIDTH {width}\r\nBARCODE-TEXT OFF\r\n"),
                "PRINT\r\n",
            ),
            Language::Tspl => (
                format!(
                    "DIRECTION 1\r\nREFERENCE 0,0\r\nSHIFT 0\r\nSIZE {} mm,{} mm\r\nCLS\r\n",
                    f64::from(width) / f64::from(self.dpmm),
                    f64::from(height) / f64::from(self.dpmm)
                ),
                "PRINT 1,1\r\n",
            ),
            Language::Dpl => ("\x02L\rm\rD11\r".to_owned(), "E\r"),
        };
        Ok(PageCommands { start, end })
    }
}

impl Target {
    /// An inline, byte-counted monochrome field at the page origin. Each row
    /// starts on a byte boundary, most significant bit first, set bits are ink.
    /// The engine handles printer polarity and any padding at the right edge.
    pub fn bitmap(self, width: u32, data: &[u8]) -> Result<Vec<u8>> {
        let height = self.page_height;
        if !(1..=32000).contains(&width)
            || width.div_ceil(8) * height > 16 * 1024 * 1024
            || (self.language == Language::Tspl && width * height > 16 * 1024 * 1024)
        {
            return Err(error("Invalid native bitmap size"));
        }
        let row = width.div_ceil(8);
        if data.len() != (row * height) as usize {
            return Err(error("The bitmap length does not match the declared page"));
        }
        let mut out = match self.language {
            Language::Cpcl => format!("CG {row} {height} 0 0 "),
            Language::Epl => format!("GW0,0,{row},{height},"),
            Language::Tspl => format!("BITMAP 0,0,{row},{height},0,"),
            _ => {
                return Err(error(
                    "This page does not support an inline monochrome field",
                ))
            }
        }
        .into_bytes();
        let keep = 0xff_u8 << ((8 - width % 8) % 8);
        for line in data.chunks_exact(row as usize) {
            let (last, rest) = line.split_last().expect("nonempty row");
            if self.language == Language::Cpcl {
                out.extend_from_slice(rest);
                out.push(*last & keep);
            } else {
                out.extend(rest.iter().map(|v| !*v));
                out.push(!(*last & keep));
            }
        }
        out.extend_from_slice(b"\r\n");
        Ok(out)
    }
}

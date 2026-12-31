//! DPL uses bottom-left metric positions and named bitmap downloads.
use super::*;

impl TemplateWriter {
    /// Append a fixed DPL rectangle in dots. A missing stroke fills the box.
    pub fn dpl_rectangle(
        &mut self,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        stroke: Option<u32>,
    ) -> Result<()> {
        self.dpl_rectangle_checked(x, y, width, height, stroke)
            .map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::dpl_rectangle].
    pub fn dpl_rectangle_checked(
        &mut self,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        stroke: Option<u32>,
    ) -> DeviceResult<()> {
        let t = self.target;
        if t.language != Language::Dpl || width == 0 || height == 0 || stroke == Some(0) {
            return Err(DeviceIssue::invalid("shape.extent", "Invalid DPL rectangle").at(t));
        }
        let bottom = y
            .checked_add(height)
            .and_then(|end| t.page_height.checked_sub(end))
            .ok_or_else(|| {
                DeviceIssue::invalid("field.outside_media", "DPL field falls outside the media")
                    .at(t)
            })?;
        let row = t.dpl_units(bottom)?;
        let column = t.dpl_units(x)?;
        let w = t.dpl_units(width)?.max(1);
        let h = t.dpl_units(height)?.max(1);
        let command = if let Some(dots) = stroke {
            let pen = t.dpl_units(dots)?.max(1);
            format!("b{w:04}{h:04}{pen:04}{pen:04}")
        } else {
            format!("l{w:04}{h:04}")
        };
        self.body
            .extend_from_slice(format!("1X11000{row:04}{column:04}{command}\r").as_bytes());
        Ok(())
    }
}

impl Target {
    fn dpl_units(self, dots: u32) -> DeviceResult<u32> {
        let issue = DeviceIssue::invalid("shape.range", "DPL position or size exceeds four digits")
            .at(self);
        if dots > 32000 {
            return Err(issue.value(Unit::Dots, dots, Some(0), Some(32000)));
        }
        let units = self.units(dots, 10);
        if units > 9999 {
            return Err(issue
                .fixed()
                .value(Unit::DeviceUnits, units, Some(0), Some(9999)));
        }
        Ok(units)
    }

    pub(super) fn dpl_background(
        self,
        image: &GrayImage,
        mut header: Vec<u8>,
        footer: &mut Vec<u8>,
    ) -> Result<Vec<u8>> {
        let (w, h) = image.dimensions();
        let mut downloads = Vec::new();
        let mut left = w;
        let mut top = h;
        let mut right = 0;
        let mut bottom = 0;
        for (x, y, pixel) in image.enumerate_pixels() {
            if pixel[0] < 128 {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
        if right == 0 {
            return Ok(header);
        }

        // Pad only as far as the nearest whole-mm anchor so a 300-dpi label
        // retains its original dots after DPL's tenths-of-a-mm conversion.
        let d = self.dpmm;
        left = (left / d).min(999) * d;
        bottom = h - ((h - bottom) / d).min(999) * d;
        let width = right - left;
        let row_bytes = width.div_ceil(8);
        let max_rows = (2 * 1024 * 1024 / row_bytes) / d * d;
        while bottom > top {
            let height = (bottom - top).min(max_rows);
            let y = bottom - height;
            let tile = image::imageops::crop_imm(image, left, y, width, height).to_image();
            let bmp = monochrome_bmp(&tile);
            let mut crc = flate2::Crc::new();
            crc.update(&bmp);
            let name = format!("LS{:08X}{bottom:04X}", crc.sum());
            // SOH D disables immediate-command interpretation for the binary download.
            downloads.extend_from_slice(format!("\x01D\x02IDb{name}\r").as_bytes());
            downloads.extend(bmp);
            let row = self.dpl_units(h - bottom)?;
            let column = self.dpl_units(left)?;
            header.extend_from_slice(format!("1Y11000{row:04}{column:04}{name}\r").as_bytes());
            footer.extend_from_slice(format!("\x02xDG{name}\r").as_bytes());
            bottom = y;
        }
        downloads.extend(header);
        Ok(downloads)
    }
}

// Windows 1-bit BMP: white palette index 0, black index 1, bottom-up rows padded to four bytes.
fn monochrome_bmp(image: &GrayImage) -> Vec<u8> {
    let packed = packed(image);
    let row = image.width().div_ceil(8) as usize;
    let stride = row.next_multiple_of(4);
    let data_bytes = stride * image.height() as usize;
    const PIXELS: usize = 14 + 40 + 8;
    let mut bmp = vec![0; PIXELS + data_bytes];
    let length = bmp.len() as u32;
    bmp[..2].copy_from_slice(b"BM");
    bmp[2..6].copy_from_slice(&length.to_le_bytes());
    bmp[10..14].copy_from_slice(&(PIXELS as u32).to_le_bytes());
    bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&image.width().to_le_bytes());
    bmp[22..26].copy_from_slice(&image.height().to_le_bytes());
    bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
    bmp[28..30].copy_from_slice(&1u16.to_le_bytes());
    bmp[34..38].copy_from_slice(&(data_bytes as u32).to_le_bytes());
    bmp[54..57].fill(255);
    for (src, dst) in packed
        .chunks_exact(row)
        .rev()
        .zip(bmp[PIXELS..].chunks_exact_mut(stride))
    {
        dst[..row].copy_from_slice(src);
    }
    bmp
}

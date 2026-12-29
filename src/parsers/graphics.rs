//! Shared geometric operations for frontends that specify endpoints.
use crate::elements::{
    graphic_box::GraphicBox, graphic_diagonal_line::GraphicDiagonalLine,
    label_element::LabelElement, label_position::LabelPosition, line_color::LineColor,
};

/// Position is the top left of the endpoints' bounds after applying the
/// printer origin. Resolve axes separately so a vertical or horizontal
/// stroke never degenerates into a zero-area polygon.
pub(super) fn segment(
    position: LabelPosition,
    (x1, y1): (i32, i32),
    (x2, y2): (i32, i32),
    thickness: i32,
) -> LabelElement {
    let dx = x1.max(x2).saturating_sub(x1.min(x2));
    let dy = y1.max(y2).saturating_sub(y1.min(y2));
    if dx == 0 || dy == 0 {
        let width = if dx == 0 {
            thickness
        } else {
            dx.saturating_add(1)
        };
        let height = if dy == 0 {
            thickness
        } else {
            dy.saturating_add(1)
        };
        LabelElement::GraphicBox(GraphicBox {
            reverse_print: Default::default(),
            position,
            width,
            height,
            border_thickness: width.min(height),
            corner_rounding: 0,
            line_color: LineColor::Black,
        })
    } else {
        LabelElement::DiagonalLine(GraphicDiagonalLine {
            reverse_print: Default::default(),
            position,
            width: dx,
            height: dy,
            border_thickness: thickness,
            line_color: LineColor::Black,
            top_to_bottom: (x1 < x2) == (y1 < y2),
        })
    }
}

mod pcx;
use crate::{
    elements::graphic_field::{GraphicField, GraphicFieldFormat, GraphicFieldMode},
    job::ScanError,
    reverse::InkBitmap,
};
pub(super) use pcx::pcx;
use std::collections::HashMap;

/// Download names are job-local identifiers, never filesystem paths.
#[derive(Default)]
pub(super) struct ImageStore {
    images: HashMap<String, InkBitmap>,
    stored: usize,
    recalled: usize,
}

pub(super) const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
pub(super) const MAX_JOB_BYTES: usize = 128 * 1024 * 1024;

impl ImageStore {
    pub(super) fn put(&mut self, name: String, image: InkBitmap) -> Result<(), ScanError> {
        let old = self.images.get(&name).map_or(0, |old| old.bits.len());
        let size = self.stored - old + image.bits.len();
        if size + self.recalled > MAX_JOB_BYTES {
            return Err(ScanError::Limit("Stored graphics exceed job size limit"));
        }
        self.stored = size;
        self.images.insert(name, image);
        Ok(())
    }

    pub(super) fn remove(&mut self, name: &str) {
        if let Some(image) = self.images.remove(name) {
            self.stored -= image.bits.len();
        }
    }

    pub(super) fn remove_matching(&mut self, matches: impl Fn(&str) -> bool) {
        self.images.retain(|name, image| {
            if matches(name) {
                self.stored -= image.bits.len();
                false
            } else {
                true
            }
        });
    }

    pub(super) fn get(&mut self, name: &str) -> Result<Option<InkBitmap>, ScanError> {
        let Some(image) = self.images.get(name) else {
            return Ok(None);
        };
        let size = self.recalled + image.bits.len();
        if size + self.stored > MAX_JOB_BYTES {
            return Err(ScanError::Limit("Recalled graphics exceed job size limit"));
        }
        self.recalled = size;
        Ok(Some(image.clone()))
    }
}

pub(super) fn field(image: InkBitmap, position: LabelPosition) -> GraphicField {
    GraphicField {
        position,
        magnification_x: 1,
        magnification_y: 1,
        format: GraphicFieldFormat::Raw,
        data_bytes: image.bits.len() as i32,
        total_bytes: image.bits.len() as i32,
        row_bytes: image.row_bytes as i32,
        data: image.bits,
        mode: GraphicFieldMode::Or,
        reverse_print: Default::default(),
        zero_bits_black: false,
    }
}

/// Repack real pixels, excluding byte and plane padding. The angle is in
/// counter-clockwise quarter turns. Nearest-neighbour sampling preserves
/// hard printer dots when the preview and device have different densities.
pub(super) fn transform(
    image: InkBitmap,
    turns: u8,
    width: u32,
    height: u32,
) -> Result<InkBitmap, ScanError> {
    let (w, h) = (image.width, image.height);
    if turns == 0 && (width, height) == (w, h) {
        return Ok(image);
    }
    let mut out = blank(width, height)?;
    let (span_x, span_y) = if turns.is_multiple_of(2) {
        (w, h)
    } else {
        (h, w)
    };
    for y in 0..height {
        let v = ((2 * y + 1) as u64 * u64::from(span_y) / (2 * u64::from(height))) as u32;
        for x in 0..width {
            let u = ((2 * x + 1) as u64 * u64::from(span_x) / (2 * u64::from(width))) as u32;
            let (sx, sy) = match turns {
                1 => (w - 1 - v, u),
                2 => (w - 1 - u, h - 1 - v),
                3 => (v, h - 1 - u),
                _ => (u, v),
            };
            if image.bits[sy as usize * image.row_bytes + sx as usize / 8] & (0x80 >> (sx % 8)) != 0
            {
                out.bits[y as usize * out.row_bytes + x as usize / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    Ok(out)
}

pub(super) fn blank(width: u32, height: u32) -> Result<InkBitmap, ScanError> {
    if !(1..=32000).contains(&width)
        || !(1..=32000).contains(&height)
        || width * height > 16 * 1024 * 1024
    {
        return Err(ScanError::Limit(
            "Graphic dimensions exceed 32000 dots or 16 Mi pixels",
        ));
    }
    let row_bytes = width.div_ceil(8) as usize;
    Ok(InkBitmap {
        width,
        height,
        row_bytes,
        bits: vec![0; row_bytes * height as usize],
    })
}

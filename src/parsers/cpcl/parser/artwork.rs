//! Graphic placement in the device's native dot grid.
use super::{
    header_dpmm, linear, CpclSession, GraphicBox, InkBitmap, LabelElement, LineColor, Placement,
};
use crate::{elements::graphic_field::GraphicFieldFormat, job::ScanError, parsers::graphics};

fn account(s: &mut CpclSession, image: &InkBitmap) -> Result<(), ScanError> {
    if s.settings.graphic_bytes + image.bits.len() > graphics::MAX_JOB_BYTES {
        return Err(ScanError::Limit("CPCL graphics exceed job size limit"));
    }
    s.settings.graphic_bytes += image.bits.len();
    Ok(())
}

pub(super) fn image_mode(s: &mut CpclSession, mode: &str) {
    if mode.eq_ignore_ascii_case("XOR") {
        s.settings.xor = true;
    } else if mode.eq_ignore_ascii_case("OR") {
        s.settings.xor = false;
    }
}

pub(super) fn place(
    s: &mut CpclSession,
    image: InkBitmap,
    x: f64,
    y: f64,
    placement: Placement<'_>,
) -> Result<(), ScanError> {
    let mut position = s.position(x, y);
    let (turns, mag, vertical, hex) = match placement {
        Placement::Packed { vertical, hex } => (u8::from(vertical), None, vertical, hex),
        Placement::Pcx { turns, mag, .. } => (turns, mag, false, false),
    };
    let (w, h) = if turns.is_multiple_of(2) {
        (image.width, image.height)
    } else {
        (image.height, image.width)
    };
    let width = (f64::from(w) * s.dpmm / header_dpmm(s.hdpi))
        .round()
        .max(1.) as u32;
    let height = (f64::from(h) * s.dpmm / header_dpmm(s.vdpi))
        .round()
        .max(1.) as u32;
    if matches!(placement, Placement::Pcx { .. }) {
        let page = s.page_width_mm.unwrap_or(576. / header_dpmm(s.hdpi));
        if width > (page * s.dpmm).round() as u32 {
            return Ok(());
        }
    }
    let image = graphics::transform(image, turns, width, height)?;
    account(s, &image)?;
    let mut field = graphics::field(image, position.clone());
    if hex {
        field.format = GraphicFieldFormat::Hex;
    }
    if let Some((mx, my)) = mag {
        let factor = |v: f64| (v.round() as i32).clamp(1, 65535);
        field.magnification_x = factor(s.x_mm(mx) * header_dpmm(s.hdpi));
        field.magnification_y = factor(s.y_mm(my) * header_dpmm(s.vdpi));
    } else {
        // Vertical graphics read upwards from their lower-left anchor.
        // All PCX rotations use the rotated image's upper left.
        linear::place(
            s,
            &mut position,
            vertical,
            if vertical {
                height as i32
            } else {
                width as i32
            },
        );
        field.position = position;
    }
    s.elements.push(LabelElement::GraphicField(field));
    Ok(())
}

/// Straight lines and boxes accept justification and the current fill.
/// Inverse lines ignore the pattern regardless of the IMAGE setting.
pub(super) fn rectangle(
    s: &mut CpclSession,
    mut rect: GraphicBox,
    vertical: bool,
) -> Result<(), String> {
    if vertical {
        // Vertical line justification runs upwards from just past the
        // lower endpoint, like other vertical fields (guide pp. 115, 119).
        rect.position.y = rect.position.y.saturating_add(rect.height);
        linear::place(s, &mut rect.position, true, rect.height);
    } else {
        linear::place(s, &mut rect.position, false, rect.width);
    }
    if s.pattern == 100 || rect.reverse_print.value {
        s.elements.push(LabelElement::GraphicBox(rect));
        return Ok(());
    }
    rect.position.y = rect.position.y.saturating_sub(s.line_span(0., s.vdpi));
    if matches!(s.pattern, 0 | 99) {
        if s.pattern == 0 {
            rect.line_color = LineColor::White;
        }
        s.elements.push(LabelElement::GraphicBox(rect));
        return Ok(());
    }
    let (w, h, t) = (rect.width, rect.height, rect.border_thickness);
    let mut image =
        graphics::blank(w as u32, h as u32).map_err(|_| "CPCL pattern exceeds image limits")?;
    account(s, &image).map_err(|_| "CPCL graphics exceed job size limit")?;
    let tile = tile(s.pattern);
    let dot = |v: i32, dpi: f64| {
        ((f64::from(v) * header_dpmm(dpi) / s.dpmm).floor() as i32).rem_euclid(8)
    };
    for y in 0..h {
        let row = tile[dot(rect.position.y.saturating_add(y), s.vdpi) as usize];
        for x in 0..w {
            if x >= t && x < w - t && y >= t && y < h - t {
                continue;
            }
            if row & (128 >> dot(rect.position.x.saturating_add(x), s.hdpi)) != 0 {
                image.bits[y as usize * image.row_bytes + x as usize / 8] |= 128 >> (x % 8);
            }
        }
    }
    s.elements.push(LabelElement::GraphicField(graphics::field(
        image,
        rect.position,
    )));
    Ok(())
}

// Link-OS CPCL Programming Guide, PATTERN, pp. 130–132. Eight-dot
// repeats are expressed as ink bits, most significant dot first.
fn tile(pattern: u8) -> [u8; 8] {
    match pattern {
        1..=4 => [0, 0x20, 0, 0, 0, 0x02, 0, 0],
        5..=9 => [0x20, 0, 0x02, 0, 0x80, 0, 0x08, 0],
        10..=18 => [0x20, 0x02, 0x80, 0x08, 0x20, 0x02, 0x80, 0x08],
        19..=31 => [0x44, 0x11, 0x44, 0x11, 0x44, 0x11, 0x44, 0x11],
        32..=44 => [0xaa, 0x44, 0xaa, 0x11, 0xaa, 0x44, 0xaa, 0x11],
        45..=56 => [0x55, 0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55, 0xaa],
        57..=67 => tile(37).map(|b| !b),
        68..=81 => tile(25).map(|b| !b),
        82..=90 => tile(12).map(|b| !b),
        91..=95 => tile(6).map(|b| !b),
        96..=98 => tile(3).map(|b| !b),
        101 => [255, 255, 0, 0, 0, 0, 0, 0],
        102 => [0xc0; 8],
        103 => std::array::from_fn(|i| 0x83u8.rotate_left(i as u32)),
        104 => std::array::from_fn(|i| 0xc1u8.rotate_right(i as u32)),
        105 => [255, 255, 0xc0, 0xc0, 0xc0, 0xc0, 0xc0, 0xc0],
        106 => std::array::from_fn(|i| (128 >> i) | (1 << i)),
        _ => [255; 8],
    }
}

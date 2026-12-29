//! Class Series 2 Programmer's Manual, tables 8-13 through 8-15.
//! Resolve vertices in device dots, then keep the lower-left anchor.
//! Patterned fields are dot masks, independent of the output canvas.
use super::{DplState, FieldOrientation, LabelElement, LineColor, RecordCtx};
use crate::{elements::graphic_circle::GraphicCircle, parsers::graphics, reverse::InkBitmap};
use imageproc::drawing::BresenhamLineIter;

fn decimal(bytes: &[u8]) -> Result<f64, String> {
    if !bytes.iter().all(u8::is_ascii_digit) {
        return Err("Invalid DPL graphic coordinate".into());
    }
    super::parse_units(bytes)
}

pub(super) fn shape(
    state: &DplState,
    ctx: &RecordCtx<'_>,
    kind: u8,
    data: &[u8],
) -> Result<LabelElement, String> {
    if ctx.orientation != FieldOrientation::Normal || ctx.c != b'1' || ctx.d != b'1' {
        return Err("DPL polygons and circles require rotation and multipliers of 1".into());
    }
    let pattern = ctx
        .eee
        .parse::<u8>()
        .ok()
        .filter(|&n| n <= 11)
        .ok_or("Invalid DPL fill pattern")?;
    let data = data
        .strip_prefix(b"0010001")
        .ok_or("DPL graphic prefix not supported (expected 0010001)")?;
    let mut position = ctx.position.clone();
    let image = if kind == b'C' {
        if data.len() != 4 {
            return Err("A DPL circle requires a four-digit radius".into());
        }
        let radius = state.dots(decimal(data)?);
        if !(1..=15999).contains(&radius) {
            return Err("DPL circle radius out of range".into());
        }
        position.x = position.x.saturating_sub(radius);
        position.y = position.y.saturating_sub(radius);
        let diameter = 2 * radius + 1;
        if pattern <= 1 {
            return Ok(LabelElement::GraphicCircle(GraphicCircle {
                position,
                circle_diameter: diameter,
                border_thickness: if pattern == 0 { 1 } else { diameter },
                line_color: LineColor::Black,
                reverse_print: Default::default(),
            }));
        }
        let mut image = mask(diameter, diameter)?;
        for y in 0..diameter {
            for x in 0..diameter {
                let d = (x - radius).pow(2) + (y - radius).pow(2);
                if d <= radius * radius + radius
                    && (d >= radius * radius - radius || ink(pattern, x, y))
                {
                    set(&mut image, x, y);
                }
            }
        }
        image
    } else {
        if data.is_empty() || !data.len().is_multiple_of(8) || data.len() > 8 * 4095 {
            return Err("A DPL polygon requires 2 to 4096 complete row/column pairs".into());
        }
        let mut points = vec![(position.x, position.y)];
        let (mut left, mut right, mut bottom, mut top) =
            (position.x, position.x, position.y, position.y);
        for point in data.as_chunks::<8>().0 {
            let x = state.dots(decimal(&point[4..])? + state.column_offset);
            let y = state.dots(decimal(&point[..4])? + state.row_offset);
            left = left.min(x);
            right = right.max(x);
            top = top.max(y);
            bottom = bottom.min(y);
            points.push((x, y));
        }
        position.x = left;
        position.y = bottom;
        let w = right.saturating_sub(left).saturating_add(1);
        let h = top.saturating_sub(bottom).saturating_add(1);
        let mut image = mask(w, h)?;
        for (x, y) in &mut points {
            *x -= left;
            *y = top - *y;
        }
        polygon(&mut image, points, pattern)?;
        image
    };
    Ok(LabelElement::GraphicField(graphics::field(image, position)))
}

fn mask(w: i32, h: i32) -> Result<InkBitmap, String> {
    graphics::blank(w as u32, h as u32)
        .map_err(|_| "DPL graphic exceeds dimensions or area limit".into())
}

fn set(image: &mut InkBitmap, x: i32, y: i32) {
    image.bits[y as usize * image.row_bytes + x as usize / 8] |= 128 >> (x % 8);
}

fn polygon(image: &mut InkBitmap, mut points: Vec<(i32, i32)>, pattern: u8) -> Result<(), String> {
    // Bound scanline work even when a long record doubles back on itself.
    if points.len() * image.width.max(image.height) as usize > 32 * 1024 * 1024 {
        return Err("DPL polygon exceeds drawing limit".into());
    }
    if points.len() > 2 {
        points.push(points[0]);
    }
    if pattern != 0 && points.len() > 2 {
        let mut crossings = Vec::with_capacity(points.len());
        for y in 0..image.height as i32 {
            crossings.clear();
            for edge in points.windows(2) {
                let ((x0, y0), (x1, y1)) = (edge[0], edge[1]);
                // Half-open edges count a shared vertex only once.
                if (y0 > y) != (y1 > y) {
                    crossings.push(
                        f64::from(x0) + f64::from(x1 - x0) * f64::from(y - y0) / f64::from(y1 - y0),
                    );
                }
            }
            crossings.sort_unstable_by(f64::total_cmp);
            for pair in crossings.as_chunks::<2>().0 {
                for x in pair[0].ceil() as i32..=pair[1].floor() as i32 {
                    if ink(pattern, x, y) {
                        set(image, x, y);
                    }
                }
            }
        }
    }
    for edge in points.windows(2) {
        let point = |(x, y)| (x as f32, y as f32);
        for (x, y) in BresenhamLineIter::new(point(edge[0]), point(edge[1])) {
            set(image, x, y);
        }
    }
    Ok(())
}

// The manual specifies densities and hatch directions, not dot phases.
fn ink(pattern: u8, x: i32, y: i32) -> bool {
    let (x, y) = (x % 8, y % 8);
    match pattern {
        1 => true,
        2..=6 => {
            const BAYER: [[u8; 4]; 4] =
                [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
            BAYER[y as usize % 4][x as usize % 4] < [1, 2, 4, 6, 8][pattern as usize - 2]
        }
        7 => x == y || x + y == 7,
        8 => (6..=12).contains(&((x - 4).pow(2) + (y - 4).pow(2))),
        9 => (x + y) % 4 == 0,
        10 => (x - y) % 4 == 0,
        11 => x == 0 || y == 0,
        _ => false,
    }
}

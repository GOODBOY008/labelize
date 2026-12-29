//! Outlines and transforms shared by text rendering, preflight and the vector scene.
use super::*;
use ab_glyph::OutlineCurve;
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Rect, Transform};

pub(super) fn transform(p: &LabelPosition) -> Option<Transform> {
    match p.transform {
        FieldTransform::None => None,
        FieldTransform::MirrorX => Some(Transform::from_row(-1., 0., 0., 1., 2. * p.x as f32, 0.)),
        FieldTransform::Rotate(degrees) => {
            Some(Transform::from_rotate(f32::from(degrees)).post_translate(p.x as f32, p.y as f32))
        }
    }
}

pub(super) fn rotation(orientation: FieldOrientation, w: u32, h: u32, x: f32, y: f32) -> Transform {
    match orientation {
        FieldOrientation::Normal => Transform::from_translate(x, y),
        FieldOrientation::Rotated90 => Transform::from_row(0.0, 1.0, -1.0, 0.0, h as f32 + x, y),
        FieldOrientation::Rotated180 => {
            Transform::from_row(-1.0, 0.0, 0.0, -1.0, w as f32 + x, h as f32 + y)
        }
        FieldOrientation::Rotated270 => Transform::from_row(0.0, -1.0, 1.0, 0.0, x, w as f32 + y),
    }
}

pub(super) fn placement(font: &FontRef, g: &text_layout::PlacedGlyph) -> Transform {
    outline_placement(font, g).post_translate(g.x as f32, g.y as f32)
}

pub(super) fn outline_placement(font: &FontRef, g: &text_layout::PlacedGlyph) -> Transform {
    Transform::from_row(
        g.glyph.scale.x / font.height_unscaled(),
        0.,
        0.,
        -g.glyph.scale.y / font.height_unscaled(),
        g.glyph.position.x,
        g.glyph.position.y,
    )
}

pub(super) fn path(font: &FontRef, glyph: &text_layout::PlacedGlyph) -> Option<Path> {
    let outline = font.outline(glyph.glyph.id)?;
    let mut contours = Vec::<Vec<OutlineCurve>>::new();
    let mut previous = None;
    for curve in outline.curves {
        let (start, end) = match curve {
            OutlineCurve::Line(a, b) => (a, b),
            OutlineCurve::Quad(a, _, c) => (a, c),
            OutlineCurve::Cubic(a, _, _, d) => (a, d),
        };
        if previous != Some(start) {
            contours.push(Vec::new());
        }
        contours.last_mut()?.push(curve);
        previous = Some(end);
    }
    // The substitute monospace zero has an outer contour, counter, and dot.
    // Keep the existing size-dependent decision: at tiny sizes the dot can
    // merge into the ring and the legacy consumer leaves it intact. When the
    // old coverage test removes an island, remove its smallest contour here.
    let remove_dot = glyph.dedot
        && contours.len() == 3
        && font
            .outline_glyph(glyph.glyph.clone())
            .is_some_and(|g| dedotted_pixels(&g).iter().any(|v| *v));
    let dot = remove_dot
        .then(|| {
            contours
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| contour_area(a).total_cmp(&contour_area(b)))
                .map(|(i, _)| i)
        })
        .flatten();
    let mut builder = PathBuilder::new();
    for (index, contour) in contours.iter().enumerate() {
        if dot == Some(index) {
            continue;
        }
        for (n, curve) in contour.iter().enumerate() {
            let start = match curve {
                OutlineCurve::Line(a, _)
                | OutlineCurve::Quad(a, _, _)
                | OutlineCurve::Cubic(a, _, _, _) => a,
            };
            if n == 0 {
                builder.move_to(start.x, start.y);
            }
            match curve {
                OutlineCurve::Line(_, b) => builder.line_to(b.x, b.y),
                OutlineCurve::Quad(_, b, c) => builder.quad_to(b.x, b.y, c.x, c.y),
                OutlineCurve::Cubic(_, b, c, d) => builder.cubic_to(b.x, b.y, c.x, c.y, d.x, d.y),
            }
        }
        builder.close();
    }
    builder.finish()
}

fn contour_area(curves: &[OutlineCurve]) -> f32 {
    let (mut x0, mut y0, mut x1, mut y1) = (
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    );
    for curve in curves {
        let points: &[ab_glyph::Point] = match curve {
            OutlineCurve::Line(a, b) => &[*a, *b],
            OutlineCurve::Quad(a, b, c) => &[*a, *b, *c],
            OutlineCurve::Cubic(a, b, c, d) => &[*a, *b, *c, *d],
        };
        for p in points {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
    }
    (x1 - x0) * (y1 - y0)
}

pub(super) fn rotate_dot(
    x: i64,
    y: i64,
    w: u32,
    h: u32,
    orientation: FieldOrientation,
) -> (i64, i64) {
    let (w, h) = (i64::from(w), i64::from(h));
    match orientation {
        FieldOrientation::Normal => (x, y),
        FieldOrientation::Rotated90 => (h - 1 - y, x),
        FieldOrientation::Rotated180 => (w - 1 - x, h - 1 - y),
        FieldOrientation::Rotated270 => (y, w - 1 - x),
    }
}

/// Visit ink on the page before clipping to the media. Preserve the existing
/// dot grid for reflection and right-angle turns. For arbitrary angles rotate
/// the curves themselves so thin stems do not break into disconnected dots.
pub(super) fn visit(
    run: &text_layout::TextLayout,
    position: &LabelPosition,
    mut put: impl FnMut(i64, i64, Rgba<u8>),
) -> Result<(), LabelizeError> {
    let angle = match position.transform {
        FieldTransform::Rotate(degrees) => Some(Transform::from_rotate(f32::from(degrees))),
        _ => None,
    };
    for (face, glyphs) in run.fonts.runs(&run.glyphs) {
        let font = FontRef::try_from_slice(face.ttf_data())
            .map_err(|e| LabelizeError::Render(e.to_string()))?;
        for g in glyphs {
            if let Some(matrix) = angle {
                visit_rotated(&font, g, run.buffer.as_ref(), matrix, &mut |x, y, c| {
                    put(i64::from(position.x) + x, i64::from(position.y) + y, c)
                })?;
                continue;
            }
            let Some(outline) = text_layout::raster_outline(&font, &g.glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            let area = bounds.width() * bounds.height();
            if !area.is_finite() || area > 16.0 * 1024.0 * 1024.0 {
                return Err(LabelizeError::Render(
                    "Glyph exceeds analysis bounds".into(),
                ));
            }
            text_layout::visit_glyph(
                &outline,
                g.x,
                g.y,
                g.dedot,
                g.color[3],
                |mut x, mut y, alpha| {
                    if alpha == 0 {
                        return;
                    }
                    if let Some(buf) = &run.buffer {
                        if !(0..i64::from(buf.width)).contains(&x)
                            || !(0..i64::from(buf.height)).contains(&y)
                        {
                            return;
                        }
                        (x, y) = rotate_dot(x, y, buf.width, buf.height, buf.orientation);
                        x += i64::from(buf.x);
                        y += i64::from(buf.y);
                    }
                    if position.transform == FieldTransform::MirrorX {
                        x = 2 * i64::from(position.x) - 1 - x;
                    }
                    let mut color = g.color;
                    color[3] = alpha;
                    put(x, y, color);
                },
            );
        }
    }
    Ok(())
}

fn visit_rotated(
    font: &FontRef,
    g: &text_layout::PlacedGlyph,
    buffer: Option<&text_layout::TextBuffer>,
    mut matrix: Transform,
    put: &mut impl FnMut(i64, i64, Rgba<u8>),
) -> Result<(), LabelizeError> {
    let Some(path) = path(font, g) else {
        return Ok(());
    };
    if let Some(b) = buffer {
        matrix = matrix.pre_concat(rotation(
            b.orientation,
            b.width,
            b.height,
            b.x as f32,
            b.y as f32,
        ));
    }
    let glyph = matrix.pre_concat(placement(font, g));
    let Some(bounds) = path.bounds().transform(glyph).and_then(|b| b.round_out()) else {
        return Ok(());
    };
    // Only allocate the current glyph, even for a long off-page line.
    let (w, h) = (bounds.width(), bounds.height());
    if u64::from(w) * u64::from(h) > 16 * 1024 * 1024 {
        return Err(LabelizeError::Render(
            "Rotated glyph exceeds analysis bounds".into(),
        ));
    }
    let mut mask =
        Mask::new(w, h).ok_or_else(|| LabelizeError::Render("Invalid rotated glyph".into()))?;
    let (x, y) = (bounds.left(), bounds.top());
    let local = Transform::from_translate(-(x as f32), -(y as f32));
    mask.fill_path(&path, FillRule::Winding, true, local.pre_concat(glyph));
    if let Some(b) = buffer
        && let Some(rect) = Rect::from_xywh(0., 0., b.width as f32, b.height as f32)
    {
        mask.intersect_path(
            &PathBuilder::from_rect(rect),
            FillRule::Winding,
            true,
            local.pre_concat(matrix),
        );
    }
    for (n, &alpha) in mask.data().iter().enumerate() {
        if alpha != 0 {
            let mut color = g.color;
            color[3] = (u16::from(alpha) * u16::from(color[3]) / 255) as u8;
            put(
                i64::from(x) + i64::from(n as u32 % w),
                i64::from(y) + i64::from(n as u32 / w),
                color,
            );
        }
    }
    Ok(())
}

//! Shape paths shared by raster previews and the scalable scene.
//! Raster previews use the field bounds as pixel edges. The vector scene
//! retains its historical dot-centred coordinates for PDF and scaled output.
use super::{line_color_to_rgba, LabelElement, LabelizeError};
use crate::elements::{graphic_box::GraphicBox, graphic_diagonal_line::GraphicDiagonalLine};
use image::{Pixel, RgbaImage};
use tiny_skia::{FillRule, Mask, PathBuilder, Rect, Transform};

/// Return false for elements that should use the ordinary print renderer.
/// Only the clipped bounding box needs an 8-bit coverage buffer. In
/// particular, never filter already-painted ink or neighboring barcode dots.
pub(super) fn draw(canvas: &mut RgbaImage, element: &LabelElement) -> Result<bool, LabelizeError> {
    let (path, color) = match element {
        LabelElement::GraphicBox(g) if g.corner_rounding > 0 => {
            (box_outline(g, false), g.line_color)
        }
        LabelElement::GraphicCircle(g) => {
            let d = g.circle_diameter as f32;
            (
                ellipse(
                    g.position.x as f32,
                    g.position.y as f32,
                    d,
                    d,
                    g.border_thickness.max(1) as f32,
                ),
                g.line_color,
            )
        }
        LabelElement::GraphicEllipse(g) => (
            ellipse(
                g.position.x as f32,
                g.position.y as f32,
                g.width.max(1) as f32,
                g.height.max(1) as f32,
                g.border_thickness.max(1) as f32,
            ),
            g.line_color,
        ),
        LabelElement::DiagonalLine(g) => (diagonal(g, g.height.max(1) as f32), g.line_color),
        _ => return Ok(false),
    };
    let Some(path) = path.finish() else {
        return Ok(true);
    };
    let bounds = path.bounds().round_out();
    let Some(view) = bounds.and_then(|b| {
        b.intersect(&tiny_skia::IntRect::from_xywh(
            0,
            0,
            canvas.width(),
            canvas.height(),
        )?)
    }) else {
        return Ok(true);
    };
    let (left, top) = (view.x(), view.y());
    let mut mask = Mask::new(view.width(), view.height())
        .ok_or_else(|| LabelizeError::Render("invalid shape bounds".into()))?;
    mask.fill_path(
        &path,
        FillRule::EvenOdd,
        true,
        Transform::from_translate(-left as f32, -top as f32),
    );
    let mut ink = line_color_to_rgba(color);
    for (j, row) in mask.data().chunks_exact(view.width() as usize).enumerate() {
        for (i, &coverage) in row.iter().enumerate() {
            if coverage == 0 {
                continue;
            }
            let dst = canvas.get_pixel_mut(left as u32 + i as u32, top as u32 + j as u32);
            // Repainting the same opaque stroke must not darken its edges.
            // Combine ink coverage on paper, but preserve alpha on masks.
            if dst[3] == 255 {
                let value = if ink[0] == 0 {
                    dst[0].min(255 - coverage)
                } else {
                    dst[0].max(coverage)
                };
                *dst = image::Rgba([value, value, value, 255]);
            } else {
                ink[3] = coverage;
                dst.blend(&ink);
            }
        }
    }
    Ok(true)
}

pub(super) fn box_outline(g: &GraphicBox, snap_radius: bool) -> PathBuilder {
    let w = g.width.max(g.border_thickness) as f32;
    let h = g.height.max(g.border_thickness) as f32;
    let border = g.border_thickness.max(0) as f32;
    let radius = (w.min(h) / 2.0) * (g.corner_rounding as f32 / 8.0);
    let radius = if snap_radius { radius.round() } else { radius };
    let mut path = PathBuilder::new();
    rounded_rect(
        &mut path,
        g.position.x as f32,
        g.position.y as f32,
        w,
        h,
        radius,
    );
    if border < w / 2.0 && border < h / 2.0 {
        rounded_rect(
            &mut path,
            g.position.x as f32 + border,
            g.position.y as f32 + border,
            w - 2.0 * border,
            h - 2.0 * border,
            (radius - border).max(0.0),
        );
    }
    path
}

fn rounded_rect(p: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, radius: f32) {
    let Some(rect) = Rect::from_xywh(x, y, w, h) else {
        return;
    };
    let r = radius.max(0.0).min(w / 2.0).min(h / 2.0);
    if r == 0.0 {
        p.push_rect(rect);
        return;
    }
    let c = r * 0.552_284_8;
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - r + c, y, x + w, y + r - c, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - r + c, x + w - r + c, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + r - c, y + h, x, y + h - r + c, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + r - c, x + r - c, y, x + r, y);
    p.close();
}

pub(super) fn ellipse(x: f32, y: f32, w: f32, h: f32, border: f32) -> PathBuilder {
    let mut path = PathBuilder::new();
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        path.push_oval(rect);
    }
    if let Some(rect) = Rect::from_xywh(x + border, y + border, w - 2.0 * border, h - 2.0 * border)
    {
        path.push_oval(rect);
    }
    path
}

/// A one-dot stroke passes through pixel centres with square caps. A
/// thicker diagonal is a horizontal band, with the top edge at y.
pub(super) fn diagonal(g: &GraphicDiagonalLine, band_height: f32) -> PathBuilder {
    let (x, y, w, h) = (
        g.position.x as f32,
        g.position.y as f32,
        g.width as f32,
        g.height as f32,
    );
    let b = g.border_thickness.max(1) as f32;
    let mut path = PathBuilder::new();
    let (top, bottom) = if g.top_to_bottom {
        (x, x + w)
    } else {
        (x + w, x)
    };
    if b == 1.0 {
        // The raster renderer draws a one-dot line segment,
        // not a horizontal band. Keep a full dot of width
        // perpendicular to the segment, through pixel centers,
        // with square caps that include both endpoint dots.
        let dx = bottom - top;
        let length = dx.hypot(h);
        if length == 0.0 {
            if let Some(rect) = Rect::from_xywh(top, y, 1.0, 1.0) {
                path.push_rect(rect);
            }
        } else {
            let (tx, ty) = (0.5 * dx / length, 0.5 * h / length);
            let (nx, ny) = (-ty, tx);
            let (ax, ay) = (top + 0.5 - tx, y + 0.5 - ty);
            let (bx, by) = (bottom + 0.5 + tx, y + h + 0.5 + ty);
            path.move_to(ax - nx, ay - ny);
            path.line_to(bx - nx, by - ny);
            path.line_to(bx + nx, by + ny);
            path.line_to(ax + nx, ay + ny);
            path.close();
        }
    } else {
        path.move_to(top, y);
        path.line_to(top + b, y);
        path.line_to(bottom + b, y + band_height);
        path.line_to(bottom, y + band_height);
        path.close();
    }
    path
}

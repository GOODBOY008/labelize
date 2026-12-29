use super::*;
use tiny_skia::{Mask, Paint, Pixmap, PixmapPaint};

pub(in crate::drawers::renderer) fn samples(
    scene: &LabelScene,
    options: ScenePngOptions,
) -> Result<Vec<u8>, LabelizeError> {
    let scale = options.scale;
    let (w, h) = (
        (scene.width as f64 * scale).ceil(),
        (scene.height as f64 * scale).ceil(),
    );
    if !scale.is_finite()
        || scale <= 0.0
        || w < 1.0
        || h < 1.0
        || w > MAX_DIMENSION
        || h > MAX_DIMENSION
        || w * h > MAX_OUTPUT_PIXELS
    {
        return Err(LabelizeError::Render(
            "invalid output scale or output pixel limit exceeded".into(),
        ));
    }
    let (w, h) = (w as u32, h as u32);
    let mut pixmap = Pixmap::new(w, h)
        .ok_or_else(|| LabelizeError::Render("could not allocate output canvas".into()))?;
    pixmap.fill(tiny_skia::Color::WHITE);
    // Where the far page edge lands on a device pixel, cancel the
    // group's reflection during scan conversion and flip the finished
    // samples. Opposite winding or traversal can otherwise round coverage
    // differently. Fractional edge pixels stay in the scene transform.
    let flip_x = scene.page_flip.0 && f64::from(scene.width) * scale == f64::from(w);
    let flip_y = scene.page_flip.1 && f64::from(scene.height) * scale == f64::from(h);
    let factor = scale as f32;
    let transform = Transform::from_row(
        if flip_x { -factor } else { factor },
        0.,
        0.,
        if flip_y { -factor } else { factor },
        if flip_x { w as f32 } else { 0. },
        if flip_y { h as f32 } else { 0. },
    );
    draw_ops(&scene.ops, &mut pixmap, transform, None, options.antialias)?;
    let mut samples: Vec<u8> = pixmap
        .pixels()
        .iter()
        .map(|p| {
            let value = p.red();
            if options.antialias {
                value
            } else if value > 128 {
                255
            } else {
                0
            }
        })
        .collect();
    if flip_y {
        samples.reverse();
    }
    if flip_x != flip_y {
        for row in samples.chunks_exact_mut(w as usize) {
            row.reverse();
        }
    }
    Ok(samples)
}

pub(super) fn encode(
    scene: &LabelScene,
    options: ScenePngOptions,
) -> Result<Vec<u8>, LabelizeError> {
    let samples = samples(scene, options)?;
    let scale = options.scale;
    let w = (scene.width as f64 * scale).ceil() as u32;
    let h = (scene.height as f64 * scale).ceil() as u32;
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let ppm = (scene.dpmm as f64 * scale * 1000.0).round();
        if ppm < 1.0 || ppm > u32::MAX as f64 {
            return Err(LabelizeError::Render(
                "PNG physical resolution out of range".into(),
            ));
        }
        encoder.set_pixel_dims(Some(png::PixelDimensions {
            xppu: ppm as u32,
            yppu: ppm as u32,
            unit: png::Unit::Meter,
        }));
        let mut writer = encoder
            .write_header()
            .map_err(|e| LabelizeError::Encode(e.to_string()))?;
        writer
            .write_image_data(&samples)
            .map_err(|e| LabelizeError::Encode(e.to_string()))?;
    }
    Ok(out)
}

/// A full-page clip is already enforced by the pixmap. A rotated or skewed
/// rectangle can have a page-sized bounding box without covering the page.
fn covers_canvas(bounds: Rect, transform: Transform, pixmap: &Pixmap) -> bool {
    !transform.has_skew()
        && bounds.transform(transform).is_some_and(|area| {
            area.left() <= 0.0
                && area.top() <= 0.0
                && area.right() >= pixmap.width() as f32
                && area.bottom() >= pixmap.height() as f32
        })
}

/// For scalable text, tessellate at the requested output resolution close
/// to the glyph. Adding a large integer page offset before flattening a
/// curve can round an edge across a pixel even at 1x. Keep only the
/// fractional part of the offset in the curve transform.
fn draw_local_glyph(
    page: &mut Pixmap,
    path: &Path,
    paint: &Paint<'_>,
    frame: Transform,
    placement: Transform,
    clip: Option<&Mask>,
) -> Result<(), LabelizeError> {
    let (x, y) = (frame.tx.floor(), frame.ty.floor());
    let matrix = frame.post_translate(-x, -y).pre_concat(placement);
    let Some(bounds) = path.bounds().transform(matrix).and_then(|r| r.round_out()) else {
        return Ok(());
    };
    // Clip on composition. Clipping the path before scan conversion can
    // also change the coverage of pixels just inside a page edge.
    if bounds.right() as f32 + x <= 0.
        || bounds.bottom() as f32 + y <= 0.
        || bounds.left() as f32 + x >= page.width() as f32
        || bounds.top() as f32 + y >= page.height() as f32
    {
        return Ok(());
    }
    if u64::from(bounds.width()) * u64::from(bounds.height()) > MAX_SOURCE_PIXELS {
        page.fill_path(
            path,
            paint,
            FillRule::Winding,
            frame.pre_concat(placement),
            clip,
        );
        return Ok(());
    }
    let left = bounds.left() as f32;
    let top = bounds.top() as f32;
    let mut tile = Pixmap::new(bounds.width(), bounds.height())
        .ok_or_else(|| LabelizeError::Render("invalid glyph dimensions".into()))?;
    tile.fill_path(
        path,
        paint,
        FillRule::Winding,
        matrix.post_translate(-left, -top),
        None,
    );
    page.draw_pixmap(
        (x + left) as i32,
        (y + top) as i32,
        tile.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        clip,
    );
    Ok(())
}

/// Printer-dot coverage for this caption only. The scene paints glyph
/// outlines, whose edges can differ from the legacy font rasterizer.
/// Bound the temporary target to the existing caption layout.
pub(in crate::drawers::renderer) fn caption_mask(
    layout: &text_layout::TextLayout,
    element: &LabelElement,
    (x, y): (i32, i32),
    (width, height): (u32, u32),
    preview: bool,
) -> Result<RgbaImage, LabelizeError> {
    let mut image = Pixmap::new(width, height)
        .ok_or_else(|| LabelizeError::Render("Invalid caption dimensions".into()))?;
    let mut transform = Transform::from_translate(-(x as f32), -(y as f32));
    if let Some(local) = element.position().and_then(glyphs::transform) {
        transform = transform.pre_concat(local);
    }
    let op = text_op(layout.clone(), false, TextCoverage::Barcode);
    draw_ops(&[op], &mut image, transform, None, preview)?;
    RgbaImage::from_raw(width, height, image.take())
        .ok_or_else(|| LabelizeError::Render("Invalid caption mask".into()))
}

fn draw_ops(
    ops: &[Op],
    pixmap: &mut Pixmap,
    transform: Transform,
    clip: Option<&Mask>,
    preview: bool,
) -> Result<(), LabelizeError> {
    // In print mode the final threshold resolves fractional coverage.
    // In previews keep it for artwork, but snap symbol edges (including
    // rectangular clip edges) so non-integer scaling cannot blur modules.
    for op in ops {
        match op {
            Op::TextBlock { ops, .. } => draw_ops(ops, pixmap, transform, clip, preview)?,
            Op::SolidRect { bounds, color } => {
                let mut paint = Paint::default();
                paint.set_color_rgba8(*color, *color, *color, 255);
                pixmap.fill_rect(*bounds, &paint, transform, clip);
            }
            Op::Path {
                path,
                color,
                rule,
                binary,
            } => {
                let mut paint = Paint {
                    anti_alias: !preview || !binary,
                    ..Default::default()
                };
                paint.set_color_rgba8(*color, *color, *color, 255);
                pixmap.fill_path(path, &paint, *rule, transform, clip);
            }
            Op::Group {
                transform: local,
                clip: bounds,
                ops,
            } => {
                let transform = transform.pre_concat(*local);
                // Symbol groups only change the transform. Borrowing the
                // parent mask saves a full-page copy per barcode.
                let Some(bounds) = bounds.filter(|r| !covers_canvas(*r, transform, pixmap)) else {
                    draw_ops(ops, pixmap, transform, clip, preview)?;
                    continue;
                };
                let path = PathBuilder::from_rect(bounds);
                let mask = if let Some(parent) = clip {
                    let mut mask = parent.clone();
                    mask.intersect_path(&path, FillRule::Winding, !preview, transform);
                    mask
                } else {
                    let mut mask = Mask::new(pixmap.width(), pixmap.height()).ok_or_else(|| {
                        LabelizeError::Render("could not allocate clip mask".into())
                    })?;
                    mask.fill_path(&path, FillRule::Winding, !preview, transform);
                    mask
                };
                draw_ops(ops, pixmap, transform, Some(&mask), preview)?;
            }
            Op::Image { image, x, y } => {
                let mut source = Pixmap::new(image.width(), image.height())
                    .ok_or_else(|| LabelizeError::Render("invalid image".into()))?;
                for (output, input) in source.pixels_mut().iter_mut().zip(image.pixels()) {
                    *output = tiny_skia::ColorU8::from_rgba(input[0], input[1], input[2], input[3])
                        .premultiply();
                }
                pixmap.draw_pixmap(
                    0,
                    0,
                    source.as_ref(),
                    &PixmapPaint::default(),
                    transform.pre_translate(*x, *y),
                    clip,
                );
            }
            Op::Text {
                fonts,
                glyphs,
                coverage,
                ..
            } => {
                for (face, glyphs) in fonts.runs(glyphs) {
                    let font = FontRef::try_from_slice(face.ttf_data())
                        .map_err(|e| LabelizeError::Render(e.to_string()))?;
                    for g in glyphs {
                        if let Some(path) = super::glyphs::path(&font, g) {
                            let mut paint = Paint {
                                anti_alias: !preview || *coverage != TextCoverage::Barcode,
                                ..Default::default()
                            };
                            paint.set_color_rgba8(g.color[0], g.color[1], g.color[2], g.color[3]);
                            if *coverage == TextCoverage::Local {
                                draw_local_glyph(
                                    pixmap,
                                    &path,
                                    &paint,
                                    transform.pre_translate(g.x as f32, g.y as f32),
                                    glyphs::outline_placement(&font, g),
                                    clip,
                                )?;
                            } else {
                                let local = glyphs::placement(&font, g);
                                pixmap.fill_path(
                                    &path,
                                    &paint,
                                    FillRule::Winding,
                                    transform.pre_concat(local),
                                    clip,
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_coverage_uses_device_edges_and_rejects_skew() {
        let page = Pixmap::new(24, 18).unwrap();
        let rect = Rect::from_xywh(0.0, 0.0, 8.0, 6.0).unwrap();
        assert!(covers_canvas(rect, Transform::from_scale(3.0, 3.0), &page));
        assert!(covers_canvas(
            rect,
            Transform::from_row(-3.0, 0.0, 0.0, 3.0, 24.0, 0.0),
            &page,
        ));
        // A fractional last pixel still needs a clip. A skewed bounding
        // box can also cover both horizontal edges but miss the corners.
        for transform in [
            Transform::from_scale(2.99, 3.0),
            Transform::from_row(3.0, 0.0, 0.0, 3.0, 0.5, 0.0),
            Transform::from_row(3.0, 0.0, 1.0, 3.0, 0.0, 0.0),
        ] {
            assert!(!covers_canvas(rect, transform, &page));
        }
    }

    #[test]
    fn symbol_groups_keep_partial_parent_clips() {
        let bounds = Rect::from_xywh(0.0, 0.0, 8.0, 6.0).unwrap();
        for child_clip in [None, Some(bounds)] {
            let mut page = Pixmap::new(8, 6).unwrap();
            let ops = [Op::Group {
                transform: Transform::identity(),
                clip: Rect::from_xywh(2.0, 1.0, 4.0, 3.0),
                ops: vec![Op::Group {
                    transform: Transform::identity(),
                    clip: child_clip,
                    ops: vec![Op::Path {
                        path: PathBuilder::from_rect(bounds),
                        binary: true,
                        color: 0,
                        rule: FillRule::Winding,
                    }],
                }],
            }];
            draw_ops(&ops, &mut page, Transform::identity(), None, true).unwrap();
            for (i, pixel) in page.pixels().iter().enumerate() {
                let inside = (2..6).contains(&(i % 8)) && (1..4).contains(&(i / 8));
                assert_eq!(pixel.alpha(), if inside { 255 } else { 0 });
            }
        }
    }
}

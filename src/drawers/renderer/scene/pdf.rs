use super::*;
use krilla::geom::{
    Path as PdfPath, PathBuilder as PdfPathBuilder, Point, Size, Transform as PdfTransform,
};
use krilla::paint::{Fill, FillRule as PdfFillRule};
use krilla::surface::Surface;
use krilla::tagging::{ContentTag, SpanTag};
use krilla::text::{Font, GlyphId, KrillaGlyph};
use krilla::{page::PageSettings, Document};

// Avoid rounding a dot-aligned boundary into the adjacent pixel in PDF viewers.
const EDGE_GUARD: f32 = 0.000_1;

/// Encode one or more scenes into one PDF, preserving each page's physical size.
pub fn encode_scenes_pdf(scenes: &[LabelScene]) -> Result<Vec<u8>, LabelizeError> {
    encode(scenes, false)
}

#[cfg(test)]
pub(crate) fn outline_control(scenes: &[LabelScene]) -> Result<Vec<u8>, LabelizeError> {
    encode(scenes, true)
}

fn encode(scenes: &[LabelScene], outlined: bool) -> Result<Vec<u8>, LabelizeError> {
    if scenes.is_empty() {
        return Err(LabelizeError::Render("no scenes to encode".into()));
    }
    let mut document = Document::new();
    let mut fonts = Vec::new();
    for scene in scenes {
        let settings =
            PageSettings::from_wh(page_extent(scene.width_mm), page_extent(scene.height_mm))
                .ok_or_else(|| LabelizeError::Render("invalid PDF page dimensions".into()))?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        let scale = (72.0 / (25.4 * scene.dpmm as f64)) as f32;
        surface.push_transform(&PdfTransform::from_scale(scale, scale));
        let result = draw_ops(
            &scene.ops,
            &mut surface,
            &mut fonts,
            outlined,
            false,
            Some(scene.width),
        );
        surface.pop();
        surface.finish();
        page.finish();
        result?;
    }
    document
        .finish()
        .map_err(|e| LabelizeError::Encode(format!("vector PDF: {e:?}")))
}

// Viewers ceil the physical page size to a device-pixel canvas. Rounding a
// mathematically exact dot boundary upwards can therefore add a whole pixel
// and stretch narrow barcode modules. Use the adjacent lower f32 only when
// nearest rounding would exceed the requested physical size.
fn page_extent(mm: f64) -> f32 {
    let exact = mm * 72.0 / 25.4;
    let rounded = exact as f32;
    if rounded as f64 > exact {
        rounded.next_down()
    } else {
        rounded
    }
}

fn pdf_transform(t: Transform) -> PdfTransform {
    PdfTransform::from_row(t.sx, t.ky, t.kx, t.sy, t.tx, t.ty)
}

fn pdf_path(path: &Path) -> Result<PdfPath, LabelizeError> {
    let mut builder = PdfPathBuilder::new();
    for segment in path.segments() {
        match segment {
            tiny_skia::PathSegment::MoveTo(p) => builder.move_to(p.x, p.y),
            tiny_skia::PathSegment::LineTo(p) => builder.line_to(p.x, p.y),
            tiny_skia::PathSegment::QuadTo(c, p) => builder.quad_to(c.x, c.y, p.x, p.y),
            tiny_skia::PathSegment::CubicTo(a, b, p) => {
                builder.cubic_to(a.x, a.y, b.x, b.y, p.x, p.y)
            }
            tiny_skia::PathSegment::Close => builder.close(),
        }
    }
    builder
        .finish()
        .ok_or_else(|| LabelizeError::Render("invalid drawing path".into()))
}

fn first_text_line(op: &Op) -> Option<usize> {
    match op {
        Op::Text { glyphs, .. } => glyphs.first().map(|glyph| glyph.logical_line),
        Op::Group { ops, .. } => ops.first().and_then(first_text_line),
        _ => None,
    }
}

// PDFium can round a solid rectangle outward by one device pixel. Use
// the same bias on a painted field and its opaque mask. Otherwise a
// floating-point translation can leave a hairline outside an erased edge.
fn solid_rect(surface: &mut Surface<'_>, r: Rect, color: u8) -> Result<(), LabelizeError> {
    let inner = Rect::from_ltrb(
        r.left() + EDGE_GUARD,
        r.top() + EDGE_GUARD,
        r.right() - EDGE_GUARD,
        r.bottom() - EDGE_GUARD,
    )
    .unwrap_or(r);
    surface.set_fill(Some(Fill {
        paint: krilla::color::rgb::Color::new(color, color, color).into(),
        ..Fill::default()
    }));
    surface.draw_path(&pdf_path(&PathBuilder::from_rect(inner))?);
    Ok(())
}

fn draw_ops<'a>(
    ops: &'a [Op],
    surface: &mut Surface<'_>,
    fonts: &mut Vec<PdfFont<'a>>,
    outlined: bool,
    in_text_block: bool,
    page_width: Option<u32>,
) -> Result<(), LabelizeError> {
    for op in ops {
        match op {
            Op::Path {
                path, color, rule, ..
            } => {
                surface.set_fill(Some(Fill {
                    paint: krilla::color::rgb::Color::new(*color, *color, *color).into(),
                    rule: match rule {
                        FillRule::EvenOdd => PdfFillRule::EvenOdd,
                        _ => PdfFillRule::NonZero,
                    },
                    ..Fill::default()
                }));
                surface.draw_path(&pdf_path(path)?);
            }
            Op::SolidRect { bounds, color } => {
                solid_rect(surface, *bounds, *color)?;
            }
            Op::Image { image, x, y } => {
                surface.push_transform(&PdfTransform::from_translate(*x, *y));
                if let Some(paths) = binary_image_paths(image) {
                    // Local image resampling can change entire rows/columns
                    // even with Interpolate=false. Bilevel pixels have exact
                    // geometry: paint their background once, then their ink.
                    let bounds =
                        Rect::from_xywh(0.0, 0.0, image.width() as f32, image.height() as f32)
                            .ok_or_else(|| LabelizeError::Render("empty image".into()))?;
                    solid_rect(surface, bounds, 255)?;
                    surface.set_fill(Some(Fill::default()));
                    for path in paths {
                        surface.draw_path(&path);
                    }
                } else {
                    surface.draw_image(
                        krilla::image::Image::from_rgba8(
                            image.as_raw().clone(),
                            image.width(),
                            image.height(),
                        ),
                        Size::from_wh(image.width() as f32, image.height() as f32)
                            .ok_or_else(|| LabelizeError::Render("empty image".into()))?,
                    );
                }
                surface.pop();
            }
            Op::Group {
                transform,
                clip,
                ops,
            } => {
                surface.push_transform(&pdf_transform(*transform));
                if let Some(clip) = clip {
                    // A glyph can start exactly at the printable edge. Rounding
                    // the clip outwards in points lets Poppler paint a sliver
                    // in the margin. Guard only the page's print-width clip,
                    // leaving nested text and symbol clips unchanged.
                    let bounds = if page_width.is_some_and(|w| clip.width() < w as f32) {
                        Rect::from_ltrb(
                            clip.left() + EDGE_GUARD,
                            clip.top(),
                            clip.right() - EDGE_GUARD,
                            clip.bottom(),
                        )
                        .unwrap_or(*clip)
                    } else {
                        *clip
                    };
                    surface.push_clip_path(
                        &pdf_path(&PathBuilder::from_rect(bounds))?,
                        &PdfFillRule::NonZero,
                    );
                }
                let result = draw_ops(ops, surface, fonts, outlined, in_text_block, None);
                if clip.is_some() {
                    surface.pop();
                }
                surface.pop();
                result?;
            }
            Op::TextBlock {
                logical_text,
                reverse_lines,
                ops,
            } => {
                // A word can wrap across lines or span multiple shaped runs.
                surface.start_tagged(ContentTag::Span(
                    SpanTag::empty().with_actual_text(Some(logical_text)),
                ));
                // Reverse blocks wrap from the end of the source. Emit shaped
                // lines in reading order so viewers can locate the span even
                // when each run has its own clipping transform.
                let result = if *reverse_lines {
                    ops.chunk_by(|a, b| first_text_line(a) == first_text_line(b))
                        .rev()
                        .try_for_each(|line| draw_ops(line, surface, fonts, outlined, true, None))
                } else {
                    draw_ops(ops, surface, fonts, outlined, true, None)
                };
                surface.end_tagged();
                result?;
            }
            Op::Text {
                fonts: faces,
                glyphs,
                native_run,
                ..
            } => {
                if in_text_block || *native_run {
                    draw_line(glyphs, faces, fonts, surface, outlined, *native_run)?;
                    continue;
                }
                let mut rest = glyphs.as_slice();
                while !rest.is_empty() {
                    let count = rest
                        .iter()
                        .skip(1)
                        .position(|g| g.line_start)
                        .map(|i| i + 1)
                        .unwrap_or(rest.len());
                    let (line, tail) = rest.split_at(count);
                    rest = tail;
                    let mut text = String::with_capacity(line.len());
                    for g in line {
                        append_text(&mut text, g);
                    }
                    surface.start_tagged(ContentTag::Span(
                        SpanTag::empty().with_actual_text(Some(&text)),
                    ));
                    let result = draw_line(line, faces, fonts, surface, outlined, false);
                    surface.end_tagged();
                    result?;
                }
            }
        }
    }
    Ok(())
}

// Bound the cost of representing binary pixels as rectangles. Dense/noisy
// source images and images with grayscale or alpha keep their image encoding.
// This does not reconstruct smooth outlines from raster text or graphics.
fn binary_image_paths(image: &RgbaImage) -> Option<Vec<PdfPath>> {
    use std::collections::BTreeMap;
    const MAX_RECTS: usize = 4096;
    if image
        .pixels()
        .any(|p| p[3] != 255 || p[0] != p[1] || p[1] != p[2] || !matches!(p[0], 0 | 255))
    {
        return None;
    }
    let mut active = BTreeMap::<(u32, u32), u32>::new();
    let mut builder = PdfPathBuilder::new();
    let mut count = 0;
    let mut flush = |(x, width): (u32, u32), from: u32, to: u32| {
        count += 1;
        // Bias binary pixel edges toward the interior by less than 1/1000
        // dot. This absorbs point/dot transform roundoff: Poppler otherwise
        // adds gray coverage to the neighboring white pixel at exact dot
        // boundaries, which can change local barcode binarization.
        let (x, y, right, bottom) = (
            x as f32 + EDGE_GUARD,
            from as f32 + EDGE_GUARD,
            (x + width) as f32 - EDGE_GUARD,
            to as f32 - EDGE_GUARD,
        );
        builder.move_to(x, y);
        builder.line_to(right, y);
        builder.line_to(right, bottom);
        builder.line_to(x, bottom);
        builder.close();
        count <= MAX_RECTS
    };
    for y in 0..image.height() {
        let mut next = BTreeMap::new();
        let mut x = 0;
        while x < image.width() {
            if image.get_pixel(x, y)[0] == 255 {
                x += 1;
                continue;
            }
            let start = x;
            while x < image.width() && image.get_pixel(x, y)[0] == 0 {
                x += 1;
            }
            let key = (start, x - start);
            next.insert(key, active.remove(&key).unwrap_or(y));
        }
        for (key, from) in active {
            if !flush(key, from, y) {
                return None;
            }
        }
        active = next;
    }
    for (key, from) in active {
        if !flush(key, from, image.height()) {
            return None;
        }
    }
    Some(builder.finish().into_iter().collect())
}

// A line can switch faces at every punctuation mark. Keep both font readers
// for the lifetime of this document, borrowing metrics from the source scenes.
struct PdfFont<'a> {
    source: &'a text_layout::LayoutFont,
    font: Font,
    metrics: FontRef<'a>,
    factor: f32,
}

impl<'a> PdfFont<'a> {
    fn new(source: &'a text_layout::LayoutFont) -> Result<Self, LabelizeError> {
        let data = match source {
            text_layout::LayoutFont::Resident(face) => face.ttf_data().into(),
            text_layout::LayoutFont::Supplied(bytes) => {
                // Krilla owns a sized handle to the shared slice.
                let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(bytes.clone());
                shared.into()
            }
        };
        let font = Font::new(data, 0)
            .ok_or_else(|| LabelizeError::Render("embedded font could not be loaded".into()))?;
        let metrics = FontRef::try_from_slice(source.ttf_data())
            .map_err(|e| LabelizeError::Render(e.to_string()))?;
        let factor = metrics
            .units_per_em()
            .ok_or_else(|| LabelizeError::Render("font has no em size".into()))?
            / metrics.height_unscaled();
        Ok(Self {
            source,
            font,
            metrics,
            factor,
        })
    }
}

fn append_text(text: &mut String, glyph: &text_layout::PlacedGlyph) {
    if let Some(value) = &glyph.extracted {
        text.push_str(value);
    } else {
        text.push(glyph.character);
    }
}

// Preserve a single ActualText span across outline switches. In particular,
// punctuation, spaces and non-ASCII glyphs can share a word with Latin ink.
fn draw_line<'a>(
    glyphs: &'a [text_layout::PlacedGlyph],
    faces: &'a text_layout::PaintFonts,
    fonts: &mut Vec<PdfFont<'a>>,
    surface: &mut Surface<'_>,
    outlined: bool,
    native_run: bool,
) -> Result<(), LabelizeError> {
    for (face, run) in faces.runs(glyphs) {
        let font = if let Some(font) = fonts.iter().find(|font| font.source == face) {
            font
        } else {
            fonts.push(PdfFont::new(face)?);
            fonts.last().unwrap()
        };
        draw_run(run, font, surface, outlined, native_run)?;
    }
    Ok(())
}

fn draw_run(
    glyphs: &[text_layout::PlacedGlyph],
    face: &PdfFont<'_>,
    surface: &mut Surface<'_>,
    outlined: bool,
    native_run: bool,
) -> Result<(), LabelizeError> {
    let metrics = &face.metrics;
    let mut rest = glyphs;
    let mut text = String::new();
    let mut positioned = Vec::with_capacity(if native_run { rest.len() } else { 1 });
    while let Some(first) = rest.first() {
        // Individually positioned characters can keep their native ink
        // beside a corrected zero. Keep shaped runs together for search.
        let count = rest
            .iter()
            .take_while(|g| {
                g.glyph.scale == first.glyph.scale
                    && g.color == first.color
                    && (native_run || g.dedot == first.dedot)
            })
            .count();
        let (run, tail) = rest.split_at(count);
        let corrected = run.iter().any(|glyph| glyph.dedot);
        rest = tail;
        let sx = first.glyph.scale.x * face.factor;
        let sy = first.glyph.scale.y * face.factor;
        if sx <= 0.0 || sy <= 0.0 {
            continue;
        }
        // Corrected resident zero outlines need a searchable text layer with
        // the original glyph mapping; its ink is replaced by the shared path.
        // Fill opacity leaves the text in the page stream (no form XObject).
        let ink = krilla::color::rgb::Color::new(first.color[0], first.color[1], first.color[2]);
        surface.set_fill(Some(Fill {
            paint: ink.into(),
            opacity: if corrected {
                krilla::num::NormalizedF32::ZERO
            } else {
                krilla::num::NormalizedF32::ONE
            },
            ..Fill::default()
        }));
        surface.push_transform(&PdfTransform::from_scale(sx, sy));
        // Use native runs for mixed-font lines. Separate ActualText spans
        // at font boundaries can split words or reorder rows in readers.
        // Otherwise position each glyph independently to avoid accumulating
        // rounding errors from viewers that use integer CID widths.
        let group_size = if native_run { run.len() } else { 1 };
        for group in run.chunks(group_size) {
            text.clear();
            positioned.clear();
            let origin = &group[0];
            for (index, g) in group.iter().enumerate() {
                let start = text.len();
                append_text(&mut text, g);
                let advance = group.get(index + 1).map_or_else(
                    || {
                        metrics.h_advance_unscaled(g.glyph.id)
                            / metrics.units_per_em().unwrap_or(1.0)
                    },
                    |next| (next.glyph.position.x - g.glyph.position.x) / sx,
                );
                positioned.push(KrillaGlyph {
                    glyph_id: GlyphId::new(g.glyph.id.0 as u32),
                    text_range: start..text.len(),
                    x_advance: advance,
                    y_advance: 0.0,
                    x_offset: 0.0,
                    y_offset: (origin.glyph.position.y - g.glyph.position.y) / sy,
                    location: None,
                });
            }
            surface.draw_glyphs(
                Point::from_xy(
                    (origin.x as f32 + origin.glyph.position.x) / sx,
                    (origin.y as f32 + origin.glyph.position.y) / sy,
                ),
                &positioned,
                face.font.clone(),
                &text,
                1.0,
                outlined,
            );
        }
        surface.pop();
        if corrected {
            // A reverse field paints white letters on a black backing.
            surface.set_fill(Some(Fill {
                paint: ink.into(),
                ..Fill::default()
            }));
            for g in run {
                if let Some(path) = super::glyphs::path(metrics, g) {
                    let path = pdf_path(&path)?;
                    surface.push_transform(&PdfTransform::from_row(
                        g.glyph.scale.x / metrics.height_unscaled(),
                        0.0,
                        0.0,
                        -g.glyph.scale.y / metrics.height_unscaled(),
                        g.glyph.position.x + g.x as f32,
                        g.glyph.position.y + g.y as f32,
                    ));
                    surface.draw_path(&path);
                    surface.pop();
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
    fn grayscale_alpha_and_complex_images_keep_their_image_encoding() {
        for pixel in [Rgba([128, 128, 128, 255]), Rgba([0, 0, 0, 128])] {
            let scene = LabelScene {
                width: 8,
                height: 8,
                width_mm: 1.0,
                height_mm: 1.0,
                dpmm: 8,
                page_flip: (false, false),
                ops: vec![Op::Image {
                    image: Arc::new(RgbaImage::from_pixel(8, 8, pixel)),
                    x: 0.0,
                    y: 0.0,
                }],
                stats: SceneStats::default(),
            };
            let pdf = lopdf::Document::load_mem(&scene.to_pdf().unwrap()).unwrap();
            assert!(pdf.objects.values().any(|object| {
                object.as_stream().is_ok_and(|stream| {
                    stream
                        .dict
                        .get(b"Subtype")
                        .and_then(|v| v.as_name())
                        .is_ok_and(|name| name == b"Image")
                })
            }));
        }
        let noisy = RgbaImage::from_fn(130, 130, |x, y| {
            let v = if (x + y) % 2 == 0 { 0 } else { 255 };
            Rgba([v, v, v, 255])
        });
        assert!(binary_image_paths(&noisy).is_none());
    }
}

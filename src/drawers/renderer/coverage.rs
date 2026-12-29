//! Content on the original dot grid, before destination clipping. This pass
//! consumes the same text runs, symbols and packed rows as the drawing code.
use super::*;
use crate::elements::field_orientation::FieldOrientation as Rotation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum ElementKind {
    Text,
    Barcode,
    Caption,
    Graphic,
    Bitmap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum Visibility {
    Inside,
    Partial,
    Outside,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum Evidence {
    Ink,
    Disjoint,
    Conservative,
}

pub(crate) struct Loss {
    pub element: usize,
    pub kind: ElementKind,
    pub visibility: Visibility,
    pub evidence: Evidence,
    pub bounds: [i64; 4],
    pub clip: [i64; 4],
}

#[derive(Clone, Copy)]
struct Page {
    width: i64,
    height: i64,
    paper: i64,
    inverted: bool,
    mirrored: bool,
}

impl Page {
    // Layout runs in the printable window. Only after clipping does the
    // renderer center that window and rotate/mirror the physical page.
    fn physical(self, [l, t, r, b]: [i64; 4]) -> [i64; 4] {
        let (l, r) = if self.inverted ^ self.mirrored {
            (self.width - r, self.width - l)
        } else {
            (l, r)
        };
        let (t, b) = if self.inverted {
            (self.height - b, self.height - t)
        } else {
            (t, b)
        };
        // Mirroring swaps the two margins, which may differ by one dot.
        let margin = self.paper - self.width;
        let offset = if self.inverted ^ self.mirrored {
            margin - margin / 2
        } else {
            margin / 2
        };
        [l + offset, t, r + offset, b]
    }
}

struct Ink {
    page: Page,
    bounds: [i64; 4],
    inside: bool,
    outside: bool,
    uncertain: bool,
}

impl Ink {
    fn new(page: Page) -> Self {
        Self {
            page,
            bounds: [i64::MAX, i64::MAX, i64::MIN, i64::MIN],
            inside: false,
            outside: false,
            uncertain: false,
        }
    }

    fn rect(&mut self, x: i64, y: i64, w: i64, h: i64) {
        if w <= 0 || h <= 0 {
            return;
        }
        let r = x + w;
        let b = y + h;
        self.bounds[0] = self.bounds[0].min(x);
        self.bounds[1] = self.bounds[1].min(y);
        self.bounds[2] = self.bounds[2].max(r);
        self.bounds[3] = self.bounds[3].max(b);
        self.inside |= x < self.page.width && y < self.page.height && r > 0 && b > 0;
        self.outside |= x < 0 || y < 0 || r > self.page.width || b > self.page.height;
    }

    fn loss(&self, element: usize, kind: ElementKind) -> Option<Loss> {
        if !self.outside {
            return None;
        }
        let (visibility, evidence) = if self.uncertain {
            (Visibility::Unknown, Evidence::Conservative)
        } else if self.inside {
            (Visibility::Partial, Evidence::Ink)
        } else {
            (Visibility::Outside, Evidence::Disjoint)
        };
        Some(Loss {
            element,
            kind,
            visibility,
            evidence,
            bounds: self.page.physical(self.bounds),
            clip: self
                .page
                .physical([0, 0, self.page.width, self.page.height]),
        })
    }

    fn image(&mut self, img: &RgbaImage, x: i32, y: i32, rotation: Rotation) {
        let (w, h) = img.dimensions();
        for (u, v, p) in img.enumerate_pixels() {
            if p[3] != 0 && p[0] < 255 {
                let (dx, dy) = rotate(i64::from(u), i64::from(v), w, h, rotation);
                self.rect(i64::from(x) + dx, i64::from(y) + dy, 1, 1);
            }
        }
    }

    fn text(
        &mut self,
        run: &text_layout::TextLayout,
        grayscale: bool,
    ) -> Result<(), LabelizeError> {
        for (face, glyphs) in run.fonts.runs(&run.glyphs) {
            let font = FontRef::try_from_slice(face.ttf_data())
                .map_err(|e| LabelizeError::Render(e.to_string()))?;
            for placed in glyphs {
                let Some(outline) = text_layout::raster_outline(&font, &placed.glyph) else {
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
                    placed.x,
                    placed.y,
                    placed.dedot,
                    placed.color[3],
                    |mut x, mut y, alpha| {
                        if alpha == 0 || (!grayscale && alpha < 127) {
                            return;
                        }
                        if let Some(buf) = &run.buffer {
                            // A local text block may intentionally crop glyphs. Only
                            // its surviving marks are positioned on the paper.
                            if !(0..i64::from(buf.width)).contains(&x)
                                || !(0..i64::from(buf.height)).contains(&y)
                            {
                                return;
                            }
                            (x, y) = rotate(x, y, buf.width, buf.height, buf.orientation);
                            x += i64::from(buf.x);
                            y += i64::from(buf.y);
                        }
                        self.rect(x, y, 1, 1);
                    },
                );
            }
        }
        Ok(())
    }

    fn bitmap(&mut self, rows: BitmapRows<'_>, pos: &LabelPosition, mag: (i32, i32), offset: i64) {
        if rows.row_bytes == 0 || rows.row_bytes > rows.data.len() {
            return;
        }
        let (x, y, width, height, mx, my) =
            rows.placement(pos, mag, offset, self.page.height as u32);
        if x >= 0
            && y >= 0
            && x + width * mx <= self.page.width
            && y + height * my <= self.page.height
        {
            return;
        }
        // Walk counted rows, never allocating a canvas spanning outliers.
        for (row, bytes) in rows.data.chunks_exact(rows.row_bytes).enumerate() {
            for (column, &byte) in bytes.iter().enumerate() {
                let mut bits = if rows.zero_bits_black { !byte } else { byte };
                while bits != 0 {
                    let i = bits.leading_zeros();
                    let dot = (column * 8) as i64 + i64::from(i);
                    self.rect(x + dot * mx, y + row as i64 * my, mx, my);
                    bits &= !(0x80 >> i);
                }
            }
        }
    }

    fn shape(&mut self, pos: &LabelPosition, w: i32, h: i32, extra: i64) {
        self.rect(
            i64::from(pos.x),
            i64::from(pos.y),
            i64::from(w) + extra,
            i64::from(h) + extra,
        );
        // The envelope doesn't prove ink at the corners of a curved outline.
        self.uncertain = true;
    }
}

fn rotate(x: i64, y: i64, w: u32, h: u32, orientation: Rotation) -> (i64, i64) {
    let (w, h) = (i64::from(w), i64::from(h));
    match orientation {
        Rotation::Normal => (x, y),
        Rotation::Rotated90 => (h - 1 - y, x),
        Rotation::Rotated180 => (w - 1 - x, h - 1 - y),
        Rotation::Rotated270 => (y, w - 1 - x),
    }
}

pub(crate) fn inspect(
    label: &LabelInfo,
    options: &DrawerOptions,
    text: &crate::TextOptions,
    vector: bool,
    mut emit: impl FnMut(Loss),
) -> Result<(), LabelizeError> {
    let paper = canvas_dots(options.label_width_mm, options.dpmm) as i64;
    let height = canvas_dots(options.label_height_mm, options.dpmm) as u32;
    let width = if label.print_width > 0 {
        paper.min(i64::from(label.print_width))
    } else {
        paper
    };
    let page = Page {
        width,
        height: i64::from(height),
        paper,
        inverted: options.enable_inverted_labels && label.inverted,
        mirrored: label.mirrored,
    };
    let mut state = DrawerState::new();
    let mut context = RenderContext::new(text.clone());
    for (index, raw) in label.elements.iter().enumerate() {
        let element = index + 1;
        let adjusted = resolve_fixed_origin(raw, height);
        let item = adjusted.as_ref().unwrap_or(raw);
        let mut ink = Ink::new(page);
        if item.is_reverse_print() {
            let color = match item {
                LabelElement::GraphicBox(g) => g.line_color,
                LabelElement::GraphicCircle(g) => g.line_color,
                LabelElement::GraphicEllipse(g) => g.line_color,
                LabelElement::DiagonalLine(g) => g.line_color,
                _ => LineColor::Black,
            };
            if color == LineColor::White {
                // A white shape contributes nothing to an inversion mask.
                continue;
            }
        }
        let kind = match item {
            LabelElement::Text(t) => {
                for run in text_layout::layouts(t, &mut state, text)?.runs {
                    ink.text(&run, options.antialias || vector)?;
                }
                ElementKind::Text
            }
            LabelElement::GraphicBox(g) => {
                let x = i64::from(g.position.x);
                let y = i64::from(g.position.y);
                let w = i64::from(g.width.max(g.border_thickness));
                let h = i64::from(g.height.max(g.border_thickness));
                let stroke = i64::from(g.border_thickness);
                if g.corner_rounding != 0 {
                    ink.rect(x, y, w, h);
                    ink.uncertain = true;
                } else if stroke >= w || stroke >= h {
                    ink.rect(x, y, w, h);
                } else if stroke > 0 {
                    ink.rect(x, y, w, stroke);
                    ink.rect(x, y + h - stroke, w, stroke);
                    ink.rect(x, y, stroke, h);
                    ink.rect(x + w - stroke, y, stroke, h);
                }
                ink.uncertain |= g.line_color == LineColor::White;
                ElementKind::Graphic
            }
            LabelElement::GraphicCircle(g) => {
                ink.shape(&g.position, g.circle_diameter, g.circle_diameter, 0);
                ElementKind::Graphic
            }
            LabelElement::GraphicEllipse(g) => {
                ink.shape(&g.position, g.width.max(1), g.height.max(1), 0);
                ElementKind::Graphic
            }
            LabelElement::DiagonalLine(g) => {
                // A thick band extends horizontally, never by its thickness
                // below the endpoint. A single stroked line has square caps.
                if (vector || options.antialias) && g.border_thickness <= 1 {
                    if let Some(path) = shapes::diagonal(g, g.height.max(1) as f32).finish() {
                        let b = path.bounds();
                        let (x, y) = (b.left().floor() as i64, b.top().floor() as i64);
                        ink.rect(
                            x,
                            y,
                            b.right().ceil() as i64 - x,
                            b.bottom().ceil() as i64 - y,
                        );
                    }
                } else {
                    ink.rect(
                        i64::from(g.position.x),
                        i64::from(g.position.y),
                        i64::from(g.width) + i64::from(g.border_thickness.max(1)),
                        i64::from(g.height) + i64::from(vector || !options.antialias),
                    );
                }
                ink.uncertain = true;
                ElementKind::Graphic
            }
            LabelElement::InvertRegion(g) => {
                ink.shape(&g.position, g.width, g.height, 0);
                ElementKind::Graphic
            }
            LabelElement::GraphicField(g) => {
                if g.row_bytes <= 0 {
                    continue;
                }
                let n = if g.total_bytes > 0 {
                    (g.total_bytes as usize).min(g.data.len())
                } else {
                    g.data.len()
                };
                let rows = BitmapRows {
                    data: &g.data[..n],
                    row_bytes: g.row_bytes as usize,
                    zero_bits_black: g.zero_bits_black,
                };
                let mag = (g.magnification_x, g.magnification_y);
                ink.bitmap(rows, &g.position, mag, 0);
                if g.mode == GraphicFieldMode::Overwrite && !ink.outside {
                    // White bits also paint. If only paper would be clipped,
                    // keep the same conservative evidence as a white box.
                    let (x, y, w, h, mx, my) = rows.placement(&g.position, mag, 0, height);
                    ink.rect(x, y, w * mx, h * my);
                    ink.uncertain = true;
                }
                ink.uncertain |= g.mode == GraphicFieldMode::Xor;
                ElementKind::Bitmap
            }
            LabelElement::RasterLabel(g) => {
                let bitmap = context.bitmap(g, options)?;
                // Page-relative saved frames include the print margins.
                if g.page_relative {
                    ink.page.width = paper;
                }
                ink.bitmap(
                    bitmap.rows(),
                    &g.position,
                    (g.magnification_x, g.magnification_y),
                    0,
                );
                ElementKind::Bitmap
            }
            LabelElement::Barcode128(_)
            | LabelElement::BarcodeEan13(_)
            | LabelElement::BarcodeEan8(_)
            | LabelElement::BarcodeUca(_)
            | LabelElement::Barcode2of5(_)
            | LabelElement::BarcodeSymbol(_)
            | LabelElement::Barcode39(_)
            | LabelElement::BarcodePdf417(_)
            | LabelElement::BarcodeAztec(_)
            | LabelElement::BarcodeDatamatrix(_)
            | LabelElement::BarcodeQr(_)
            | LabelElement::Maxicode(_)
            | LabelElement::BarcodeUcpe(_) => {
                let mut caption = Ink::new(page);
                for part in barcode_layout::layout(item, height, options)
                    .map_err(LabelizeError::Render)?
                    .parts
                {
                    match part {
                        barcode_layout::BarcodePart::Symbol {
                            image,
                            position,
                            orientation,
                        } => {
                            ink.image(&image, position.x, position.y, orientation);
                        }
                        barcode_layout::BarcodePart::Text {
                            raster,
                            x,
                            y,
                            layout,
                        } => {
                            if vector {
                                caption.text(&layout, true)?;
                            } else {
                                caption.image(&raster, x, y, Rotation::Normal);
                            }
                        }
                    }
                }
                // A visible caption is not evidence that its symbol is visible.
                if let Some(loss) = caption.loss(element, ElementKind::Caption) {
                    emit(loss)
                }
                ElementKind::Barcode
            }
            _ => continue,
        };
        if raw.is_reverse_print() && kind != ElementKind::Barcode {
            ink.uncertain = true;
        }
        if let Some(loss) = ink.loss(element, kind) {
            emit(loss)
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_before_mirroring_keeps_the_odd_margin_on_the_correct_side() {
        let page = Page {
            width: 5,
            height: 8,
            paper: 8,
            mirrored: true,
            inverted: false,
        };
        assert_eq!(page.physical([0, 0, 5, 8]), [2, 0, 7, 8]);
        assert_eq!(page.physical([-1, 0, 1, 1]), [6, 0, 8, 1]);
        assert_eq!(
            Page {
                inverted: true,
                ..page
            }
            .physical([-1, 0, 1, 1]),
            [0, 7, 2, 8]
        );
    }
}

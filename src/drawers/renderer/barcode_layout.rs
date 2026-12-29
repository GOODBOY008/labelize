//! Shared symbol placement and human-readable barcode text layout.
use super::text_layout::{LayoutFont, PlacedGlyph, TextBuffer, TextLayout};
use super::*;
use crate::elements::barcode_symbol::{BarcodeKind, BarcodeSymbol, CaptionStyle, PostalCode};

#[derive(Clone, Debug)]
pub(crate) enum BarcodePart {
    Symbol {
        image: RgbaImage,
        position: LabelPosition,
        orientation: FieldOrientation,
    },
    Text {
        raster: RgbaImage,
        x: i32,
        y: i32,
        #[cfg_attr(not(feature = "vector"), allow(dead_code))]
        layout: TextLayout,
    },
}

impl BarcodePart {
    /// Page coordinates after applying rotation. Caption rasters are already
    /// rotated, while symbol modules are rotated only when painted.
    pub(crate) fn bounds(&self) -> Option<tiny_skia::IntRect> {
        match self {
            Self::Symbol {
                image,
                position,
                orientation,
            } => {
                let (w, h) = match orientation {
                    FieldOrientation::Rotated90 | FieldOrientation::Rotated270 => {
                        (image.height(), image.width())
                    }
                    _ => image.dimensions(),
                };
                tiny_skia::IntRect::from_xywh(position.x, position.y, w, h)
            }
            Self::Text { raster, x, y, .. } => {
                tiny_skia::IntRect::from_xywh(*x, *y, raster.width(), raster.height())
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct BarcodeLayout {
    height: u32,
    dpmm: i32,
    /// Retail guards extend past the baseline without moving it.
    data_height: Option<u32>,
    pub parts: Vec<BarcodePart>,
}

impl BarcodeLayout {
    /// Use the encoded bar dimensions for continuation. Captions can be
    /// wider or taller than the symbol and do not extend its baseline.
    pub(super) fn advance(&self, element: &LabelElement, state: &mut DrawerState) {
        if let Some(p) = element.position()
            && let Some(BarcodePart::Symbol {
                image,
                position,
                orientation,
            }) = self
                .parts
                .iter()
                .find(|part| matches!(part, BarcodePart::Symbol { .. }))
        {
            let (w, h) = image.dimensions();
            if let LabelElement::BarcodeQr(qr) = element {
                let border = 4 * qr.barcode.magnification;
                // Advance to the symbol edge, not the transparent quiet zone.
                let dx = if p.right_anchored {
                    border
                } else {
                    w as i32 - border
                };
                state.auto_pos_x = f64::from(position.x) + f64::from(dx);
                state.auto_pos_y = f64::from(position.y) + f64::from(h as i32 - border);
                return;
            }
            let h = self.data_height.unwrap_or(h);
            state.advance(
                p,
                *orientation,
                p.right_anchored,
                w.into(),
                h.into(),
                h.into(),
            );
        }
    }

    fn height(&self) -> u32 {
        self.height
    }
    pub(super) fn draw(&self, canvas: &mut RgbaImage, symbols: &mut SymbolRegions) {
        for part in &self.parts {
            match part {
                BarcodePart::Symbol {
                    image,
                    position,
                    orientation,
                } => {
                    if let Some(bounds) = part.bounds() {
                        symbols.0.push(bounds);
                    }
                    super::overlay_with_rotation(canvas, image, position, *orientation);
                }
                BarcodePart::Text { raster, x, y, .. } => super::overlay_at(canvas, raster, *x, *y),
            }
        }
    }
}

/// Text can overprint a symbol, or show through a transparent light module.
/// Resolve those intersections to printer dots after all fields are painted.
#[derive(Default)]
pub(super) struct SymbolRegions(Vec<tiny_skia::IntRect>);

impl SymbolRegions {
    pub(super) fn finish(&self, canvas: &mut RgbaImage) {
        let Some(page) = tiny_skia::IntRect::from_xywh(0, 0, canvas.width(), canvas.height())
        else {
            return;
        };
        for bounds in &self.0 {
            if let Some(area) = page.intersect(bounds) {
                for y in area.top()..area.bottom() {
                    for x in area.left()..area.right() {
                        let pixel = canvas.get_pixel_mut(x as u32, y as u32);
                        let value = if pixel[0] > 128 { 255 } else { 0 };
                        *pixel = Rgba([value, value, value, 255]);
                    }
                }
            }
        }
    }
}

pub(crate) fn layout(
    element: &LabelElement,
    height: u32,
    options: &DrawerOptions,
) -> Result<BarcodeLayout, String> {
    let mut canvas = BarcodeLayout {
        height,
        dpmm: options.dpmm,
        data_height: None,
        parts: Vec::new(),
    };
    match element {
        LabelElement::Barcode128(b) => draw_barcode_128(&mut canvas, b)?,
        LabelElement::BarcodeEan13(b) => draw_barcode_ean13(&mut canvas, b)?,
        LabelElement::BarcodeEan8(b) => draw_barcode_ean8(&mut canvas, b)?,
        LabelElement::BarcodeUca(b) => draw_barcode_upca(&mut canvas, b)?,
        LabelElement::BarcodeUcpe(b) => draw_barcode_upce(&mut canvas, b)?,
        LabelElement::Barcode2of5(b) => draw_barcode_2of5(&mut canvas, b)?,
        LabelElement::BarcodeSymbol(b) => {
            if !b.data.is_empty() {
                let rendered = super::barcode_raster::render(&b.symbol, &b.data)?;
                let pos = symbol_position(&b.symbol, &rendered, &b.position, canvas.height());
                overlay_with_rotation(&mut canvas, &rendered.image, &pos, b.symbol.orientation);
                if b.symbol.caption {
                    draw_symbol_caption(
                        &mut canvas,
                        &b.symbol,
                        &rendered.caption,
                        &pos,
                        &rendered.image,
                    )?;
                }
            }
        }
        LabelElement::Barcode39(b) => draw_barcode_39(&mut canvas, b)?,
        LabelElement::BarcodePdf417(b) => draw_barcode_pdf417(&mut canvas, b)?,
        LabelElement::BarcodeAztec(b) => draw_barcode_aztec(&mut canvas, b)?,
        LabelElement::BarcodeDatamatrix(b) => draw_barcode_datamatrix(&mut canvas, b)?,
        LabelElement::BarcodeQr(b) => draw_barcode_qr(&mut canvas, b, options)?,
        LabelElement::Maxicode(b) => draw_maxicode(&mut canvas, b, options.dpmm)?,
        _ => return Err("expected a barcode element".into()),
    }
    if let Some(p) = element.position()
        && p.transform == FieldTransform::MirrorX
    {
        // Symbols are stored in encoder orientation, captions in page
        // orientation. Their left edges must move around the same axis.
        for part in &mut canvas.parts {
            match part {
                BarcodePart::Symbol {
                    image,
                    position,
                    orientation,
                } => {
                    let width = match orientation {
                        FieldOrientation::Rotated90 | FieldOrientation::Rotated270 => {
                            image::imageops::flip_vertical_in_place(image);
                            image.height()
                        }
                        _ => {
                            image::imageops::flip_horizontal_in_place(image);
                            image.width()
                        }
                    };
                    position.x = reflected_x(p.x, position.x, width as i32);
                }
                BarcodePart::Text { raster, x, .. } => {
                    image::imageops::flip_horizontal_in_place(raster);
                    *x = reflected_x(p.x, *x, raster.width() as i32);
                }
            }
        }
    }
    Ok(canvas)
}

/// Retail and GS1-128 primaries reserve a quiet zone along the displayed
/// barcode axis. The anchor uses the symbol width without the quiet zone.
/// A linked retail component overhangs the primary on both sides.
fn symbol_position(
    spec: &BarcodeSymbol,
    rendered: &super::barcode_raster::RenderedSymbol,
    position: &LabelPosition,
    canvas_height: u32,
) -> LabelPosition {
    use FieldOrientation::*;
    let module = spec.module;
    let mut width = rendered.image.width();
    let inset = match spec.kind {
        BarcodeKind::DataBar {
            variant: v @ 7..=10,
            ..
        } => {
            if !rendered.composite {
                7
            } else {
                // EAN-8 has a four-module leading overhang. The other
                // linked fields have three modules before the first bar
                // and include that space in their anchor width.
                let lead = if v == 10 { 4 } else { 3 };
                if v != 10 {
                    width += lead * module;
                }
                match spec.orientation {
                    Normal | Rotated90 => 7 - lead,
                    Rotated180 | Rotated270 => 6,
                }
            }
        }
        BarcodeKind::DataBar {
            variant: 11 | 12, ..
        } => 10,
        _ => 0,
    };
    let mut pos = adjust_typeset_position(
        (width, rendered.image.height()),
        position,
        spec.orientation,
        canvas_height,
    );
    let offset = (inset * module) as i32;
    match spec.orientation {
        Normal | Rotated180 => pos.x = pos.x.saturating_add(offset),
        Rotated90 | Rotated270 => pos.y = pos.y.saturating_add(offset),
    }
    pos
}

trait Overlay {
    fn place(&self, target: &mut BarcodeLayout, x: i32, y: i32);
}
impl Overlay for RgbaImage {
    fn place(&self, target: &mut BarcodeLayout, x: i32, y: i32) {
        target.parts.push(BarcodePart::Symbol {
            image: self.clone(),
            position: LabelPosition {
                x,
                y,
                ..Default::default()
            },
            orientation: FieldOrientation::Normal,
        });
    }
}
fn overlay_at<T: Overlay>(target: &mut BarcodeLayout, image: &T, x: i32, y: i32) {
    image.place(target, x, y);
}
fn overlay_with_rotation(
    target: &mut BarcodeLayout,
    image: &RgbaImage,
    position: &LabelPosition,
    orientation: FieldOrientation,
) {
    target.parts.push(BarcodePart::Symbol {
        image: image.clone(),
        position: position.clone(),
        orientation,
    });
}

#[derive(Clone)]
struct TextImage {
    raster: RgbaImage,
    layout: TextLayout,
}
impl TextImage {
    fn new(raster: RgbaImage, face: LayoutFont, glyphs: Vec<PlacedGlyph>) -> Self {
        Self::with_layout(
            raster,
            TextLayout {
                fonts: text_layout::PaintFonts::new(face),
                glyphs,
                buffer: None,
            },
        )
    }

    /// Paint positioned caption glyphs on the printer dot grid while
    /// retaining the same positions for native PDF text.
    fn from_glyphs(
        width: u32,
        height: u32,
        face: LayoutFont,
        glyphs: Vec<PlacedGlyph>,
    ) -> Result<Self, String> {
        let mut text = Self::new(barcodes::checked_image(width, height)?, face, glyphs);
        text.layout.draw_glyphs(&mut text.raster)?;
        for pixel in text.raster.pixels_mut() {
            pixel[3] = if pixel[3] > 127 { 255 } else { 0 };
        }
        Ok(text)
    }

    fn with_layout(raster: RgbaImage, mut layout: TextLayout) -> Self {
        layout.buffer = Some(TextBuffer {
            width: raster.width(),
            height: raster.height(),
            orientation: FieldOrientation::Normal,
            x: 0,
            y: 0,
        });
        Self { raster, layout }
    }
}
impl Overlay for TextImage {
    fn place(&self, target: &mut BarcodeLayout, x: i32, y: i32) {
        let mut layout = self.layout.clone();
        if let Some(buffer) = &mut layout.buffer {
            buffer.x = x;
            buffer.y = y;
        }
        target.parts.push(BarcodePart::Text {
            raster: self.raster.clone(),
            x,
            y,
            layout,
        });
    }
}
fn rotated(image: &TextImage, orientation: FieldOrientation) -> TextImage {
    let raster = match orientation {
        FieldOrientation::Rotated90 => super::rotate_90(&image.raster),
        FieldOrientation::Rotated180 => super::rotate_180(&image.raster),
        FieldOrientation::Rotated270 => super::rotate_270(&image.raster),
        _ => image.raster.clone(),
    };
    let mut layout = image.layout.clone();
    if let Some(buffer) = &mut layout.buffer {
        buffer.orientation = orientation;
    }
    TextImage { raster, layout }
}
// The legacy HRI uses imageproc's uncalibrated pen walk at 3x resolution.
// Preserve those glyph positions, expressed back in source dots.
fn plain_glyphs(font: &FontRef, scale: PxScale, text: &str, x: i32, y: i32) -> Vec<PlacedGlyph> {
    let ss = PxScale {
        x: scale.x * 3.0,
        y: scale.y * 3.0,
    };
    let scaled = font.as_scaled(ss);
    let mut pen = 0.0;
    let mut previous = None;
    let mut glyphs = Vec::new();
    for character in text.chars() {
        let id = font.glyph_id(character);
        let large = id.with_scale_and_position(ss, ab_glyph::point(pen, scaled.ascent()));
        glyphs.push(PlacedGlyph {
            alternate: false,
            extracted: None,
            character,
            glyph: id
                .with_scale_and_position(scale, ab_glyph::point(pen / 3.0, scaled.ascent() / 3.0)),
            x,
            y,
            color: Rgba([0, 0, 0, 255]),
            dedot: false,
            line_start: false,
            logical_line: 0,
        });
        pen += scaled.h_advance(id);
        if font.outline_glyph(large).is_some() {
            if let Some(prev) = previous {
                pen += scaled.kern(id, prev);
            }
            previous = Some(id);
        }
    }
    glyphs
}

fn mono_cell_scale(pitch: f32) -> PxScale {
    PxScale {
        x: 11.3 * pitch,
        y: 11.1 * pitch,
    }
}

/// Center each glyph in its own cell. The natural advance of the substitute
/// font does not determine the gap to the next digit or guard.
fn caption_glyph(
    font: &FontRef,
    character: char,
    scale: PxScale,
    center: f32,
    baseline: f32,
) -> PlacedGlyph {
    let id = font.glyph_id(character);
    let left = center - font.as_scaled(scale).h_advance(id) / 2.0;
    PlacedGlyph {
        alternate: false,
        extracted: None,
        character,
        glyph: id.with_scale_and_position(scale, ab_glyph::point(left, baseline)),
        x: 0,
        y: 0,
        color: Rgba([0, 0, 0, 255]),
        dedot: false,
        line_start: false,
        logical_line: 0,
    }
}

fn draw_barcode_128(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_128::Barcode128WithData,
) -> Result<(), String> {
    let (words, display_text) = barcodes::code128::field_words(bc)?;
    let img = barcodes::code128::finish(words, bc.barcode.height, bc.width)?;
    let pos =
        adjust_image_typeset_position(&img, &bc.position, bc.barcode.orientation, canvas.height());
    overlay_with_rotation(canvas, &img, &pos, bc.barcode.orientation);

    if bc.barcode.line {
        draw_barcode_interpretation_line(
            canvas,
            &display_text,
            &pos,
            &img,
            bc.barcode.orientation,
            bc.barcode.line_above,
            bc.width,
            bc.caption_style,
            bc.line_alignment,
        )?;
    }
    Ok(())
}

/// The data bars define the field and caption origin. The taller guards
/// project beyond the baseline, on the leading side after a 90° or 180° turn.
fn place_retail_bars(
    canvas: &mut BarcodeLayout,
    img: &RgbaImage,
    data_height: u32,
    position: &LabelPosition,
    orientation: FieldOrientation,
) -> LabelPosition {
    canvas.data_height = Some(data_height);
    let height = if position.from_bottom {
        img.height()
    } else {
        data_height
    };
    let mut pos = adjust_typeset_position(
        (img.width(), height),
        position,
        orientation,
        canvas.height(),
    );
    let guard = (img.height() - data_height) as i32;
    let mut bars = pos.clone();
    // Bottom-origin fields anchor the whole rotated symbol, including
    // guards. Offset the caption's data area inside that rectangle.
    match (position.from_bottom, orientation) {
        (true, FieldOrientation::Rotated90) => pos.x = pos.x.saturating_add(guard),
        (true, FieldOrientation::Rotated180) => pos.y = pos.y.saturating_add(guard),
        (false, FieldOrientation::Rotated90) => bars.x = bars.x.saturating_sub(guard),
        (false, FieldOrientation::Rotated180) => bars.y = bars.y.saturating_sub(guard),
        _ => {}
    }
    overlay_with_rotation(canvas, img, &bars, orientation);
    pos
}

fn draw_barcode_ean13(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_ean13::BarcodeEan13WithData,
) -> Result<(), String> {
    let sym =
        barcodes::ean13::encode_with_guards(&bc.data, bc.barcode.height, bc.width, bc.guards)?;
    let img = &sym.image;
    let pos = place_retail_bars(
        canvas,
        img,
        img.height() - sym.guard_height,
        &bc.position,
        bc.barcode.orientation,
    );

    if bc.barcode.line && !bc.barcode.line_above && bc.guards.compact_caption(bc.width) {
        let mw = bc.width.max(1) as f32;
        let chars: Vec<char> = sym.digits.iter().map(|d| char::from(b'0' + d)).collect();
        // Number-system digit left of the bars; digits 2..7 and 8..13 (incl.
        // check) at a uniform ~6.6-module cadence calibrated off Labelary.
        let mut centers = vec![-6.5 * mw];
        centers.extend((0..6).map(|i| mw * (7.0 + 6.6 * i as f32)));
        centers.extend((0..6).map(|j| mw * (53.2 + 6.6 * j as f32)));
        draw_narrow_retail_caption(
            canvas,
            &chars,
            &centers,
            &pos,
            (img.width() as i32, (img.height() - sym.guard_height) as i32),
            bc.barcode.orientation,
            bc.width,
        );
    } else if bc.barcode.line {
        let mut caption = RetailCaption::new(
            canvas.dpmm,
            bc.width,
            RetailLine::primary(bc.barcode.line_above, 10.5),
            img.height() - sym.guard_height,
        );
        caption.number_system(sym.digits[0]);
        caption.group(&sym.digits[1..7], 5..44);
        caption.group(&sym.digits[7..], 51..90);
        caption.draw(canvas, &pos, img.width(), bc.barcode.orientation)?;
    }
    Ok(())
}

fn draw_barcode_ean8(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_ean8::BarcodeEan8WithData,
) -> Result<(), String> {
    let sym = barcodes::ean8::encode_with_guards(&bc.data, bc.barcode.height, bc.width, bc.guards)?;
    let img = &sym.image;
    let pos = place_retail_bars(
        canvas,
        img,
        img.height() - sym.guard_height,
        &bc.position,
        bc.barcode.orientation,
    );

    if bc.barcode.line && !bc.barcode.line_above && bc.guards.compact_caption(bc.width) {
        let mw = bc.width.max(1) as f32;
        let chars: Vec<char> = sym.digits.iter().map(|d| char::from(b'0' + d)).collect();
        // Left digits under modules 3..30, right digits under 36..63.
        let centers: Vec<f32> = (0..4)
            .map(|i| mw * (6.5 + 7.0 * i as f32))
            .chain((0..4).map(|j| mw * (39.5 + 7.0 * j as f32)))
            .collect();
        draw_narrow_retail_caption(
            canvas,
            &chars,
            &centers,
            &pos,
            (img.width() as i32, (img.height() - sym.guard_height) as i32),
            bc.barcode.orientation,
            bc.width,
        );
    } else if bc.barcode.line {
        let mut caption = RetailCaption::new(
            canvas.dpmm,
            bc.width,
            RetailLine::primary(bc.barcode.line_above, 11.5),
            img.height() - sym.guard_height,
        );
        caption.group(&sym.digits[..4], 5..30);
        caption.group(&sym.digits[4..], 37..62);
        caption.draw(canvas, &pos, img.width(), bc.barcode.orientation)?;
    }
    Ok(())
}

fn draw_barcode_upca(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_upca::BarcodeUcaWithData,
) -> Result<(), String> {
    let sym = barcodes::upca::encode_with_guards(&bc.data, bc.barcode.height, bc.width, bc.guards)?;
    let img = &sym.image;
    let pos = place_retail_bars(
        canvas,
        img,
        img.height() - sym.guard_height,
        &bc.position,
        bc.barcode.orientation,
    );

    if bc.barcode.line && !bc.barcode.line_above && bc.guards.compact_caption(bc.width) {
        let mw = bc.width.max(1) as f32;
        let chars: Vec<char> = sym
            .digits
            .iter()
            .map(|d| char::from(b'0' + d))
            .chain(
                bc.barcode
                    .check_digit
                    .then_some(char::from(b'0' + sym.check_digit)),
            )
            .collect();
        // Number-system digit left of the bars; M1..M5 under left groups
        // 2..6, P1..P5 under right groups 1..5, check digit right of the
        // end guard (~module 99) — all calibrated against Labelary.
        let mut centers = vec![-9.0 * mw];
        centers.extend((0..5).map(|i| mw * (13.5 + 7.0 * i as f32)));
        centers.extend((0..5).map(|j| mw * (53.5 + 7.0 * j as f32)));
        if bc.barcode.check_digit {
            centers.push(99.0 * mw);
        }
        draw_narrow_retail_caption(
            canvas,
            &chars,
            &centers,
            &pos,
            (img.width() as i32, (img.height() - sym.guard_height) as i32),
            bc.barcode.orientation,
            bc.width,
        );
    } else if bc.barcode.line {
        let mut caption = RetailCaption::new(
            canvas.dpmm,
            bc.width,
            RetailLine::primary(bc.barcode.line_above, 13.5),
            img.height() - sym.guard_height,
        );
        caption.number_system(sym.digits[0]);
        caption.group(&sym.digits[1..6], 12..44);
        caption.group(&sym.digits[6..], 51..83);
        if bc.barcode.check_digit {
            caption.check_digit(sym.check_digit, 97);
        }
        caption.draw(canvas, &pos, img.width(), bc.barcode.orientation)?;
    }
    Ok(())
}

fn draw_barcode_upce(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_upce::BarcodeUcpeWithData,
) -> Result<(), String> {
    let sym = barcodes::upce::encode(&bc.data, bc.barcode.height, bc.width)?;
    let img = &sym.image;
    let pos = place_retail_bars(
        canvas,
        img,
        sym.data_height,
        &bc.position,
        bc.barcode.orientation,
    );

    if bc.barcode.line {
        let mut caption = RetailCaption::new(
            canvas.dpmm,
            bc.width,
            RetailLine::primary(bc.barcode.line_above, 3.5),
            sym.data_height,
        );
        caption.number_system(sym.number_system);
        caption.group(&sym.digits, 5..44);
        if bc.barcode.check_digit {
            caption.check_digit(sym.check_digit, 53);
        }
        caption.draw(canvas, &pos, img.width(), bc.barcode.orientation)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum RetailLine {
    Above(f32),
    Below,
    Supplement,
}

impl RetailLine {
    fn primary(above: bool, first: f32) -> Self {
        if above {
            Self::Above(first)
        } else {
            Self::Below
        }
    }
}

/// EAN/UPC interpretation lines share a font and baseline. Positions are
/// relative to the data bars so the entire caption rotates with the symbol.
struct RetailCaption {
    mw: f32,
    line: RetailLine,
    data_height: i32,
    cell: f32,
    inset: f32,
    digits: Vec<(u8, f32)>,
    face: LayoutFont,
    scale: PxScale,
    baseline: i32,
}

impl RetailCaption {
    /// Primary captions above the bars use six-module cells. Other lines
    /// switch to OCR-B at a pitch that depends on the printhead density.
    fn new(dpmm: i32, module_width: i32, line: RetailLine, data_height: u32) -> Self {
        let mw = module_width.max(1) as f32;
        let data_height = data_height as i32;
        let threshold = match dpmm {
            ..=6 => 2,
            7..=8 => 3,
            9..=12 => 5,
            _ => 9,
        };
        let (face, scale, baseline, cell, inset) =
            if matches!(line, RetailLine::Above(_)) || module_width < threshold {
                let size = mw.min(10.0);
                let baseline = match line {
                    RetailLine::Above(_) => -8 - 2 * size as i32,
                    RetailLine::Below => data_height + 4 + 7 * size as i32,
                    RetailLine::Supplement => -2 * size as i32,
                };
                (
                    LayoutFont::Resident(FontFace::Mono),
                    mono_cell_scale(size),
                    baseline,
                    6.0 * mw,
                    2.5 * mw,
                )
            } else {
                // Measured digit cells and baseline offsets in printer dots.
                // The wide cut starts at eight modules where OCR-B is available.
                let wide = module_width >= 8;
                let (size, cell, inset, below, above) = match (dpmm, wide) {
                    (..=6, false) => (26.5, 15.0, 5.6, 20, 2),
                    (..=6, true) => (53.0, 30.0, 11.2, 36, 4),
                    (7..=8, false) => (35.4, 20.0, 7.45, 27, 3),
                    (7..=8, true) => (70.8, 40.0, 14.9, 50, 6),
                    (_, false) => (51.5, 26.0, 10.0, 36, 4),
                    (_, true) => (103.0, 52.0, 20.0, 68, 8),
                };
                let baseline = if matches!(line, RetailLine::Supplement) {
                    -above
                } else {
                    data_height + below
                };
                (
                    LayoutFont::Supplied(crate::assets::FONT_OCR_B_DIGITS.clone()),
                    PxScale::from(size),
                    baseline,
                    cell,
                    inset,
                )
            };
        Self {
            mw,
            line,
            data_height,
            cell,
            inset,
            digits: Vec::with_capacity(13),
            face,
            scale,
            baseline,
        }
    }

    /// An add-on above the bars uses the same digit cells as the groups
    /// below a primary EAN/UPC symbol, centered without guard offsets.
    fn supplement(dpmm: i32, digits: &str, module: u32, image: &RgbaImage) -> Self {
        let mut caption = Self::new(dpmm, module as i32, RetailLine::Supplement, image.height());
        let left = (image.width() as f32 - digits.len() as f32 * caption.cell) / 2.0;
        for (i, digit) in digits.bytes().enumerate() {
            caption.push(digit - b'0', left + caption.inset + i as f32 * caption.cell);
        }
        caption
    }

    fn push(&mut self, digit: u8, below: f32) {
        let center = match self.line {
            RetailLine::Above(first) => (first + 6.0 * self.digits.len() as f32) * self.mw,
            _ => below,
        };
        self.digits.push((digit, center));
    }

    fn number_system(&mut self, digit: u8) {
        self.push(digit, -5.0 * self.mw + self.inset - self.cell);
    }

    /// Spread one group between the guards, rounding offsets independently
    /// so fractional pitches don't accumulate a shift across the group.
    fn group(&mut self, digits: &[u8], modules: std::ops::Range<u32>) {
        let first = modules.start as f32 * self.mw + self.inset;
        let pitch = (modules.len() as f32 * self.mw - self.cell) / (digits.len() - 1) as f32;
        for (i, &digit) in digits.iter().enumerate() {
            self.push(digit, first + (i as f32 * pitch).round());
        }
    }

    fn check_digit(&mut self, digit: u8, module: u32) {
        self.push(digit, module as f32 * self.mw + self.inset);
    }

    fn draw(
        self,
        canvas: &mut BarcodeLayout,
        pos: &LabelPosition,
        data_width: u32,
        orientation: FieldOrientation,
    ) -> Result<(), String> {
        let [(_, first), .., (_, last)] = self.digits.as_slice() else {
            return Err("EAN/UPC caption requires a group of digits".into());
        };
        let font = FontRef::try_from_slice(self.face.ttf_data()).map_err(|e| e.to_string())?;
        let scaled = font.as_scaled(self.scale);
        let half_cell = scaled.h_advance(font.glyph_id('0')) / 2.0;
        let left = (first - half_cell).floor() as i32;
        let width = (last + half_cell).ceil() as i32 - left;
        let ascent = scaled.ascent().ceil();
        let top = self.baseline - ascent as i32;
        let height = (ascent - scaled.descent()).ceil() as i32;
        let glyphs = self
            .digits
            .into_iter()
            .map(|(digit, center)| {
                caption_glyph(
                    &font,
                    char::from(b'0' + digit),
                    self.scale,
                    center - left as f32,
                    ascent,
                )
            })
            .collect();
        let text = TextImage::from_glyphs(width as u32, height as u32, self.face, glyphs)?;

        place_caption(
            canvas,
            text,
            pos,
            (data_width as i32, self.data_height),
            orientation,
            left,
            top,
        );
        Ok(())
    }
}

fn draw_barcode_2of5(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_2of5::Barcode2of5WithData,
) -> Result<(), String> {
    use crate::elements::barcode_2of5::CheckDigitHandling;
    let (img, mut content) = barcodes::twooffive::encode_with_caption(
        &bc.data,
        bc.barcode.height,
        bc.width_ratio,
        bc.width,
        bc.barcode.check_digit && bc.check_handling != CheckDigitHandling::Supplied,
    )?;
    if bc.barcode.check_digit && bc.check_handling == CheckDigitHandling::HideInCaption {
        content.pop();
    }
    let pos =
        adjust_image_typeset_position(&img, &bc.position, bc.barcode.orientation, canvas.height());
    overlay_with_rotation(canvas, &img, &pos, bc.barcode.orientation);

    if bc.barcode.line {
        draw_barcode_interpretation_line(
            canvas,
            &content,
            &pos,
            &img,
            bc.barcode.orientation,
            bc.barcode.line_above,
            bc.width,
            bc.caption_style,
            bc.line_alignment,
        )?;
    }
    Ok(())
}

fn draw_barcode_39(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_39::Barcode39WithData,
) -> Result<(), String> {
    let (img, display_text) = barcodes::code39::encode_with_caption(
        &bc.data,
        bc.barcode.height,
        bc.width_ratio,
        bc.width,
        bc.barcode.check_digit,
    )?;
    let pos =
        adjust_image_typeset_position(&img, &bc.position, bc.barcode.orientation, canvas.height());
    overlay_with_rotation(canvas, &img, &pos, bc.barcode.orientation);

    if bc.barcode.line {
        draw_barcode_interpretation_line(
            canvas,
            &display_text,
            &pos,
            &img,
            bc.barcode.orientation,
            bc.barcode.line_above,
            bc.width,
            bc.caption_style,
            bc.line_alignment,
        )?;
    }
    Ok(())
}

fn draw_barcode_pdf417(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_pdf417::BarcodePdf417WithData,
) -> Result<(), String> {
    let scaled = barcodes::pdf417::encode_bytes(bc.payload(), &bc.barcode)?;
    let pos = adjust_image_typeset_position(
        &scaled,
        &bc.position,
        bc.barcode.orientation,
        canvas.height(),
    );
    overlay_with_rotation(canvas, &scaled, &pos, bc.barcode.orientation);
    Ok(())
}

fn draw_barcode_aztec(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_aztec::BarcodeAztecWithData,
) -> Result<(), String> {
    let mag = bc.barcode.magnification.max(1);
    let img = barcodes::aztec::encode(&bc.data, mag, bc.barcode.size)?;
    let pos =
        adjust_image_typeset_position(&img, &bc.position, bc.barcode.orientation, canvas.height());
    overlay_with_rotation(canvas, &img, &pos, bc.barcode.orientation);
    Ok(())
}

fn draw_barcode_datamatrix(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_datamatrix::BarcodeDatamatrixWithData,
) -> Result<(), String> {
    // In ZPL, omitted quality is
    // ECC 000, not permission to substitute a different symbology.
    match bc.barcode.quality {
        0 | 50 | 80 | 100 | 140 | 200 => {}
        quality => {
            return Err(crate::error::LabelizeError::Render(format!(
                "Invalid DataMatrix quality {quality}: expected 0, 50, 80, 100, 140, or 200."
            ))
            .to_string());
        }
    }
    // The field bytes include any byte escapes decoded by the frontend.
    let input = bc.data_bytes.as_deref().unwrap_or(bc.data.as_bytes());
    if input.is_empty() {
        return Ok(());
    }
    let scale = bc.barcode.height.max(1);
    let img_raw = if bc.barcode.quality != 200 {
        // Legacy g (ECC 200 escapes) has no effect. Consume preserved field
        // bytes instead of attempting to reverse the display text decoding.
        if bc.data_bytes.is_none() && !bc.data.is_ascii() {
            return Err("Legacy DataMatrix: non-ASCII data requires explicit data_bytes".into());
        }
        // ZD421 CI13/CI27 probes preserve backslashes and pipes after FH.
        // Do not apply the PDF417 substitutions suggested by the BX prose.
        if bc.barcode.ratio
            == Some(crate::elements::barcode_datamatrix::DatamatrixRatio::Rectangular)
        {
            return Err("Legacy DataMatrix: rectangular symbols are not supported".into());
        }
        let format = u8::try_from(bc.barcode.format)
            .map_err(|_| "Legacy DataMatrix: format must be 1 through 6")?;
        let size =
            barcodes::datamatrix_legacy::legacy_symbol_size(bc.barcode.rows, bc.barcode.columns)?;
        barcodes::datamatrix_legacy::encode_with_ecc(
            input,
            format,
            bc.barcode.quality as u16,
            size,
        )?
        .to_image(scale as usize, scale as usize)
    } else {
        let image = barcodes::datamatrix::render_field(
            input,
            scale,
            bc.barcode.rows,
            bc.barcode.columns,
            bc.barcode.escape,
            bc.barcode.ratio,
        )?;
        let Some(image) = image else {
            return Ok(());
        };
        image
    };

    let pos = adjust_image_typeset_position(
        &img_raw,
        &bc.position,
        bc.barcode.orientation,
        canvas.height(),
    );
    overlay_with_rotation(canvas, &img_raw, &pos, bc.barcode.orientation);
    Ok(())
}

fn draw_barcode_qr(
    canvas: &mut BarcodeLayout,
    bc: &crate::elements::barcode_qr::BarcodeQrWithData,
    _options: &DrawerOptions,
) -> Result<(), String> {
    // Labelary draws nothing for a QR field whose payload is empty
    // (`^FD^FS`, or a prefix-only ^FD like `^FDQA,` that parses to no
    // data) — skip the field instead of failing the whole label.
    if bc.data.is_empty() && bc.barcode.encoding.segments.is_empty() {
        return Ok(());
    }
    let img = barcodes::qrcode::encode_with_options(
        &bc.data,
        bc.barcode.magnification,
        bc.error_correction,
        &bc.barcode.encoding,
    )?;

    let quiet_zone_px = 4 * bc.barcode.magnification;

    let orientation = bc.barcode.orientation;
    let side = img.width() - 2 * quiet_zone_px as u32;
    let mut origin =
        adjust_typeset_position((side, side), &bc.position, orientation, canvas.height());
    if bc.position.right_anchored {
        // Apply the byte padding after clamping the module area. Waiting
        // until here preserves a continued X coordinate and its direction.
        let module = bc.barcode.magnification.max(1);
        let padding = (8 - (side as i32 / module) % 8) % 8 * module;
        origin.x = origin.x.saturating_sub(padding);
    }
    if bc.position.calculate_from_bottom {
        origin.y = origin.y.saturating_sub(bc.height);
    } else {
        origin.y = origin.y.saturating_add(bc.height);
    }
    // The field origin locates the symbol modules. The transparent border
    // extends four modules beyond them on every side in every orientation.
    origin.x = origin.x.saturating_sub(quiet_zone_px);
    origin.y = origin.y.saturating_sub(quiet_zone_px);
    overlay_with_rotation(canvas, &img, &origin, orientation);
    Ok(())
}

fn draw_maxicode(
    canvas: &mut BarcodeLayout,
    mc: &crate::elements::maxicode::MaxicodeWithData,
    dpmm: i32,
) -> Result<(), String> {
    // Labelary draws nothing for an empty MaxiCode field (^FD^FS) — skip
    // instead of failing the whole label. The encoder keeps rejecting
    // empty input.
    if mc.data.is_empty() {
        return Ok(());
    }
    let mut img =
        barcodes::maxicode::encode_at_density(&mc.data, mc.code.mode, dpmm, mc.appearance)?;
    // Curved and hexagonal modules may carry fractional coverage. Snap
    // the ink before compositing so preview edges remain black or clear.
    for pixel in img.pixels_mut() {
        pixel[3] = if pixel[3] >= 127 { 255 } else { 0 };
    }
    let pos = adjust_image_typeset_position(
        &img,
        &mc.position,
        FieldOrientation::Normal,
        canvas.height(),
    );
    overlay_at(canvas, &img, pos.x, pos.y);
    Ok(())
}
fn draw_symbol_caption(
    canvas: &mut BarcodeLayout,
    spec: &BarcodeSymbol,
    caption: &str,
    pos: &LabelPosition,
    img: &RgbaImage,
) -> Result<(), String> {
    use BarcodeKind::*;
    let style = match spec.kind {
        EanSupplement if spec.caption_above => {
            return RetailCaption::supplement(canvas.dpmm, caption, spec.module, img).draw(
                canvas,
                pos,
                img.width(),
                spec.orientation,
            );
        }
        Postal(PostalCode::IntelligentMail) => {
            let text = mail_caption(caption, spec.module)?;
            // Left aligned on the first bar with a constant eight-dot cap.
            let y = if spec.caption_above {
                -21
            } else {
                img.height() as i32 + 3
            };
            place_caption(
                canvas,
                text,
                pos,
                (img.width() as i32, img.height() as i32),
                spec.orientation,
                0,
                y,
            );
            return Ok(());
        }
        Code11 { .. }
        | Code93
        | Codabar { .. }
        | Plessey
        | Postal(_)
        | Industrial2of5
        | Standard2of5
        | Msi { .. }
        | Logmars
        | EanSupplement => CaptionStyle::SixModule,
        _ => CaptionStyle::Monospace,
    };
    draw_barcode_interpretation_line(
        canvas,
        caption,
        pos,
        img,
        spec.orientation,
        spec.caption_above,
        spec.module as i32,
        style,
        spec.caption_alignment,
    )
}

/// Intelligent Mail uses short bold figures even for large modules.
/// Match the horizontal scale and the narrower spaces between digit groups
/// in both the bitmap and the searchable glyph run.
fn mail_caption(display: &str, module: u32) -> Result<TextImage, String> {
    let face = LayoutFont::Resident(FontFace::BitmapBold);
    let font = FontRef::try_from_slice(face.ttf_data()).map_err(|e| e.to_string())?;
    let size = (module * 25 / 3).max(10) as f32;
    let scale = PxScale {
        x: size * 0.92,
        y: 12.5,
    };
    let mut glyphs = plain_glyphs(&font, scale, display, 0, 0);
    let mut pen = 0.0;
    for placed in &mut glyphs {
        placed.glyph.position.x = pen;
        pen += if placed.character == ' ' {
            0.315
        } else {
            0.475
        } * size;
    }
    TextImage::from_glyphs(pen.ceil() as u32 + 1, 13, face, glyphs)
}

/// Draw the human-readable interpretation line in the same coordinates as the bars.
#[allow(clippy::too_many_arguments)]
fn draw_barcode_interpretation_line(
    canvas: &mut BarcodeLayout,
    text: &str,
    pos: &LabelPosition,
    barcode_img: &RgbaImage,
    orientation: FieldOrientation,
    line_above: bool,
    module_width: i32,
    style: CaptionStyle,
    line_alignment: crate::elements::field_alignment::FieldAlignment,
) -> Result<(), String> {
    let display: String = text
        .chars()
        .filter(|c| !c.is_control() && *c != barcodes::code128::ESCAPE_FNC_1)
        .collect();
    if display.is_empty() {
        return Ok(());
    }
    let bw = barcode_img.width() as i32;
    let bh = barcode_img.height() as i32;
    let (buf, advance, y) = match style {
        CaptionStyle::SixModule => six_module_caption(&display, module_width, bh, line_above)?,
        CaptionStyle::FitWidth | CaptionStyle::Monospace => {
            let (buf, advance, above) = if style == CaptionStyle::FitWidth {
                gs1_caption(&display, bw)?
            } else {
                mono_caption(&display, module_width)?
            };
            (buf, advance, if line_above { -above } else { bh + 2 })
        }
    };
    use crate::elements::field_alignment::FieldAlignment as FA;
    let x = match line_alignment {
        FA::Left => 0,
        FA::Right => bw - advance,
        FA::Center if style == CaptionStyle::SixModule => (bw - advance - module_width + 1) / 2,
        _ => (bw - advance) / 2,
    };
    place_caption(canvas, buf, pos, (bw, bh), orientation, x, y);
    Ok(())
}

fn place_caption(
    canvas: &mut BarcodeLayout,
    buf: TextImage,
    pos: &LabelPosition,
    (bw, bh): (i32, i32),
    orientation: FieldOrientation,
    x: i32,
    y: i32,
) {
    // Rotate both the buffer and its origin about the bars. Alignment
    // follows the reading direction, including at 180 and 270 degrees.
    let w = buf.raster.width() as i32;
    let h = buf.raster.height() as i32;
    let (dx, dy) = match orientation {
        FieldOrientation::Normal => (x, y),
        FieldOrientation::Rotated90 => (bh - y - h, x),
        FieldOrientation::Rotated180 => (bw - x - w, bh - y - h),
        FieldOrientation::Rotated270 => (y, bw - x - w),
    };
    let buf = if orientation == FieldOrientation::Normal {
        buf
    } else {
        rotated(&buf, orientation)
    };
    overlay_at(
        canvas,
        &buf,
        pos.x.saturating_add(dx),
        pos.y.saturating_add(dy),
    );
}

/// Return the raster and glyph layout, pen advance, and distance above a symbol.
fn gs1_caption(display: &str, bar_width: i32) -> Result<(TextImage, i32, i32), String> {
    use crate::tuning::{FONT0_CAP_SCALE, FONT0_RATIO};
    let font = FontRef::try_from_slice(FONT_ZERO).map_err(|e| e.to_string())?;
    let metrics = SubstMetrics {
        f0: true,
        ..SubstMetrics::PLAIN
    };
    let unit = PxScale {
        x: FONT0_RATIO as f32,
        y: FONT0_CAP_SCALE as f32,
    };
    // Fit the complete caption, including parentheses and spaces omitted
    // from the bars. Measurements across 1–4 dot modules give a whole-dot
    // cell height and about 1.5% clear space at each end.
    let ems = measure_text_width(display, &font, unit, metrics);
    let cell = (bar_width as f32 * 0.972 / ems.max(0.01))
        .floor()
        .clamp(1.0, 100.0);
    let scale = PxScale {
        x: cell * unit.x,
        y: cell * unit.y,
    };
    let advance = measure_text_width(display, &font, scale, metrics);
    let w = advance.ceil() as u32 + 2;
    let h = (4.0 + 0.76 * scale.y).ceil() as u32 + 2;
    let mut raster = barcodes::checked_image(w, h)?;
    let mut glyphs = Vec::new();
    text_layout::draw_text_snapped(
        &mut glyphs,
        Rgba([0, 0, 0, 255]),
        0,
        4,
        scale,
        &font,
        display,
        metrics,
    );
    let mut layout = TextLayout {
        fonts: text_layout::PaintFonts::new(LayoutFont::Resident(FontFace::CondensedBold)),
        glyphs,
        buffer: None,
    };
    layout.calibrate_latin(&Default::default())?;
    // The interpretation font has shorter parentheses than the resident
    // substitute. Keep both backends on the same baseline and advances.
    for placed in &mut layout.glyphs {
        let g = &mut placed.glyph;
        if matches!(placed.character, '(' | ')') {
            g.scale.y *= 0.865;
            g.position.y -= 0.02 * scale.y;
        } else {
            g.scale.y *= 0.978;
        }
        g.position.y -= 0.75;
    }
    layout.draw_glyphs(&mut raster)?;
    for pixel in raster.pixels_mut() {
        pixel[3] = if pixel[3] > 127 { 255 } else { 0 };
    }
    let above = (0.72 * scale.y + 12.0).round() as i32;
    Ok((
        TextImage::with_layout(raster, layout),
        advance.round() as i32,
        above,
    ))
}

/// Use an exact six-module advance independently of the resident face's
/// natural width. The same glyph coordinates feed raster and PDF output.
fn six_module_caption(
    display: &str,
    module: i32,
    bar_height: i32,
    above: bool,
) -> Result<(TextImage, i32, i32), String> {
    let pitch = module.clamp(1, 10);
    let face = LayoutFont::Resident(FontFace::Mono);
    let font = FontRef::try_from_slice(face.ttf_data()).map_err(|e| e.to_string())?;
    let unit = pitch as f32;
    let scale = mono_cell_scale(unit);
    let scaled = font.as_scaled(scale);
    let ascent = scaled.ascent().ceil();
    let cell = 6 * pitch;
    let glyphs: Vec<_> = display
        .chars()
        .enumerate()
        .map(|(i, ch)| {
            // The asterisk guard and the dash both span five modules and
            // sit in the middle of the seven-module digit height.
            let (scale, baseline) = match ch {
                '*' => (PxScale::from(13.2 * unit), ascent + 2.3 * unit),
                '-' => (
                    PxScale {
                        x: 22.9 * unit,
                        y: 14.5 * unit,
                    },
                    ascent,
                ),
                _ => (scale, ascent),
            };
            caption_glyph(&font, ch, scale, (i as f32 + 0.5) * cell as f32, baseline)
        })
        .collect();
    let advance = glyphs.len() as u32 * cell as u32;
    let height = (ascent - scaled.descent()).ceil() as u32;
    let image = TextImage::from_glyphs(advance, height, face, glyphs)?;
    let baseline = if above {
        -8 - 2 * pitch
    } else {
        bar_height + 6 + 7 * pitch
    };
    Ok((image, advance as i32, baseline - ascent as i32))
}

fn mono_caption(display: &str, module_width: i32) -> Result<(TextImage, i32, i32), String> {
    let font = FontRef::try_from_slice(FONT_DEJAVU_MONO).map_err(|e| e.to_string())?;
    let mw = module_width.max(1) as f32;
    let height = (11.0 * mw).clamp(12.0, 72.0);
    let scale = PxScale::from(height);
    let advance = measure_text_width(display, &font, scale, SubstMetrics::PLAIN);
    let w = advance.ceil() as u32 + 2;
    let h = scale.y.ceil() as u32 + 2;
    let mut out = barcodes::checked_image(w, h)?;
    // Supersample the ink and threshold the box-filtered coverage.
    const SS: u32 = 3;
    let mut big = barcodes::checked_image(w * SS, h * SS)?;
    let ss_scale = PxScale {
        x: scale.x * SS as f32,
        y: scale.y * SS as f32,
    };
    drawing::draw_text_mut(
        &mut big,
        Rgba([0, 0, 0, 255]),
        0,
        0,
        ss_scale,
        &font,
        display,
    );
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let mut sum = 0u32;
        for dy in 0..SS {
            for dx in 0..SS {
                sum += big.get_pixel(x * SS + dx, y * SS + dy)[3] as u32;
            }
        }
        if sum / (SS * SS) > 127 {
            *pixel = Rgba([0, 0, 0, 255]);
        }
    }
    let image = TextImage::new(
        out,
        LayoutFont::Resident(FontFace::Mono),
        plain_glyphs(&font, scale, display, 0, 0),
    );
    Ok((image, advance.floor() as i32, scale.y as i32 + 8))
}

/// Compact captions for small modules in the twelve-dot guard layout.
fn draw_narrow_retail_caption(
    canvas: &mut BarcodeLayout,
    chars: &[char],
    centers: &[f32],
    pos: &LabelPosition,
    dimensions: (i32, i32),
    orientation: FieldOrientation,
    module_width: i32,
) {
    let mw = module_width.max(1) as f32;
    let font_size = 9.5 * mw;
    let font = match FontRef::try_from_slice(FONT_DEJAVU_MONO) {
        Ok(f) => f,
        Err(_) => return,
    };
    // Fit the narrower cells while preserving the original digit height.
    let scale = PxScale {
        x: font_size * 0.67,
        y: font_size * 1.17,
    };

    // Render each glyph crisply (3x supersample + threshold) into its own buffer.
    let render_glyph = |ch: char, w: u32, h: u32| -> RgbaImage {
        const SS: u32 = 3;
        let ss_scale = PxScale {
            x: scale.x * SS as f32,
            y: scale.y * SS as f32,
        };
        let mut big = RgbaImage::from_pixel((w * SS).max(1), (h * SS).max(1), Rgba([0, 0, 0, 0]));
        drawing::draw_text_mut(
            &mut big,
            Rgba([0, 0, 0, 255]),
            0,
            0,
            ss_scale,
            &font,
            &ch.to_string(),
        );
        let mut out = RgbaImage::from_pixel(w.max(1), h.max(1), Rgba([0, 0, 0, 0]));
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0u32;
                for dy in 0..SS {
                    for dx in 0..SS {
                        let sx = x * SS + dx;
                        let sy = y * SS + dy;
                        if sx < big.width() && sy < big.height() {
                            sum += big.get_pixel(sx, sy)[3] as u32;
                        }
                    }
                }
                if sum / (SS * SS) > 127 {
                    out.put_pixel(x, y, Rgba([0, 0, 0, 255]));
                }
            }
        }
        out
    };

    let buf_h = font_size.ceil() as u32 + 2;
    let mut glyphs: Vec<(RgbaImage, f32)> = Vec::with_capacity(chars.len());
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    for (ch, cx) in chars.iter().zip(centers.iter()) {
        // Measure the glyph's ink width to center it on the module group.
        let tw = measure_text_width(&ch.to_string(), &font, scale, SubstMetrics::PLAIN);
        let w = (tw.ceil() as i32).max(2) as u32;
        let gbuf = render_glyph(*ch, w, buf_h);
        let left = cx - tw / 2.0;
        min_x = min_x.min(left);
        max_x = max_x.max(left + tw);
        glyphs.push((gbuf, left));
    }

    let strip_w = (max_x - min_x).ceil() as i32 + 2;
    let mut strip = RgbaImage::from_pixel(strip_w.max(1) as u32, buf_h, Rgba([0, 0, 0, 0]));
    for (gbuf, left) in &glyphs {
        let ox = (left - min_x).round() as i32;
        for y in 0..gbuf.height() {
            for x in 0..gbuf.width() {
                if gbuf.get_pixel(x, y)[3] > 0 {
                    let px = ox + x as i32;
                    if px >= 0 && px < strip.width() as i32 {
                        strip.put_pixel(px as u32, y, Rgba([0, 0, 0, 255]));
                    }
                }
            }
        }
    }

    let mut positioned = Vec::new();
    for (ch, (_, left)) in chars.iter().zip(&glyphs) {
        let ox = (left - min_x).round() as i32;
        positioned.extend(plain_glyphs(&font, scale, &ch.to_string(), ox, 0));
    }
    let strip = TextImage::new(strip, LayoutFont::Resident(FontFace::Mono), positioned);

    place_caption(
        canvas,
        strip,
        pos,
        dimensions,
        orientation,
        min_x.round() as i32 - 1,
        dimensions.1,
    );
}

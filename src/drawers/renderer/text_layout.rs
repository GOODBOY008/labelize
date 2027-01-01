//! Shared glyph layout and its legacy raster consumer.
//!
//! Layout emits positioned glyphs and an optional offscreen-buffer transform.
//! It never rasterizes. The raster and vector backends consume the same result.
use super::*;
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::text_flow::TextFit;

#[derive(Clone, Debug)]
pub(crate) struct PlacedGlyph {
    pub alternate: bool,
    pub character: char,
    pub extracted: Option<String>,
    pub glyph: ab_glyph::Glyph,
    pub x: i32,
    pub y: i32,
    pub color: Rgba<u8>,
    pub dedot: bool,
    /// Begins another logical line within this text operation.
    pub line_start: bool,
    /// Wrapped-line identity, including lines that emitted no glyphs.
    pub logical_line: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct TextBuffer {
    pub width: u32,
    pub height: u32,
    pub orientation: FieldOrientation,
    pub x: i32,
    pub y: i32,
}

/// Bound temporary surfaces before allocating them. Even a very short
/// field can have a huge declared width or line advance.
fn oversized_buffer(width: i64, height: i64) -> bool {
    width > 32_000 || height > 32_000 || width * height > 16 * 1024 * 1024
}

/// Bounded text and fixed symbol cells anchor their entire rectangle. The
/// visible ink can occupy only part of it and may clip at the page edge.
fn fixed_text_buffer(
    text: &TextField,
    state: &mut DrawerState,
    width: u32,
    height: u32,
) -> TextBuffer {
    let orientation = text.font.orientation;
    let (mut x, y) = state.text_layout_origin(text);
    let (dx, dy) = field_anchor(
        width as i32,
        height as i32,
        orientation,
        text.position.calculate_from_bottom,
        text.alignment == FieldAlignment::Right,
    );
    if text.flow.origin == TextOrigin::TopLeft {
        // Apply alignment about the unrotated corner of the full box.
        let (px, py) = get_text_top_left_pos(text, width.into(), height.into(), 0., state, 0.);
        let (x, y) = match orientation {
            FieldOrientation::Rotated90 => (px - f64::from(height), py),
            FieldOrientation::Rotated180 => (px, py - f64::from(height)),
            _ => (px, py),
        };
        return TextBuffer {
            width,
            height,
            orientation,
            x: x as i32,
            y: y as i32,
        };
    }
    if text.alignment == FieldAlignment::Center {
        let displayed_width = match orientation {
            FieldOrientation::Rotated90 | FieldOrientation::Rotated270 => height,
            _ => width,
        };
        x -= f64::from(displayed_width) * 0.5;
    }
    state.update_automatic_text_position(
        text,
        continuation_width(text, &text.text, f64::from(width)),
    );
    TextBuffer {
        width,
        height,
        orientation,
        x: (x - f64::from(dx)) as i32,
        y: (y - f64::from(dy)) as i32,
    }
}

pub(crate) use crate::text::resolver::FontSource as LayoutFont;

#[derive(Clone, Debug)]
pub(crate) struct TextLayout {
    pub fonts: PaintFonts,
    pub glyphs: Vec<PlacedGlyph>,
    pub buffer: Option<TextBuffer>,
}

/// Keep one logical line and one rotation buffer even when two outline
/// fonts paint it. The original face remains the sole source of advances.
#[derive(Clone, Debug)]
pub(crate) struct PaintFonts {
    base: LayoutFont,
    alternate: Option<LayoutFont>,
}

impl PaintFonts {
    pub(super) fn new(base: LayoutFont) -> Self {
        Self {
            base,
            alternate: None,
        }
    }

    pub(super) fn runs<'a>(
        &'a self,
        glyphs: &'a [PlacedGlyph],
    ) -> impl Iterator<Item = (&'a LayoutFont, &'a [PlacedGlyph])> {
        glyphs
            .chunk_by(|a, b| a.alternate == b.alternate)
            .map(|run| {
                let face = if run[0].alternate {
                    self.alternate
                        .as_ref()
                        .expect("calibrated glyph requires its outline face")
                } else {
                    &self.base
                };
                (face, run)
            })
    }
}

// Both layout and the PDF writer need to distinguish this immutable outline
// face from a job's registered font, even if their character coverage matches.
pub(super) static FLEX: std::sync::LazyLock<std::sync::Arc<[u8]>> =
    std::sync::LazyLock::new(|| std::sync::Arc::from(crate::assets::FONT_ZERO_LATIN));

impl TextLayout {
    /// Apply after wrapping and shaping, before clipping or painting. The
    /// base glyph ID check excludes ligatures and alternate shaped glyphs.
    pub(super) fn calibrate_latin(&mut self, options: &crate::TextOptions) -> Result<(), String> {
        use crate::tuning::{condensed, FONT0_CAP_SCALE, FONT0_RATIO};
        if self.fonts.base != LayoutFont::Resident(FontFace::CondensedBold)
            || !self
                .glyphs
                .iter()
                .any(|g| g.character.is_ascii_alphanumeric())
        {
            return Ok(());
        }
        let (bytes, calibration, snap_small) = match options.fonts.helvetica_neue_condensed_bold() {
            Some(face) if options.is_unicode() => (face, &condensed::HELVETICA_NEUE, false),
            _ => (&*FLEX, &condensed::ROBOTO_FLEX, true),
        };
        let font = FontRef::try_from_slice(bytes).map_err(|e| e.to_string())?;
        let base =
            FontRef::try_from_slice(self.fonts.base.ttf_data()).map_err(|e| e.to_string())?;
        self.fonts.alternate = Some(LayoutFont::Supplied(bytes.clone()));
        for placed in &mut self.glyphs {
            let Some(i) = condensed::index(placed.character) else {
                continue;
            };
            let g = &mut placed.glyph;
            if g.id != base.glyph_id(placed.character)
                || placed.extracted.as_ref().is_some_and(|s| s.len() != 1)
            {
                continue;
            }
            let [sx, sy, dx, dy] = calibration[i];
            g.id = font.glyph_id(placed.character);
            g.position.x += g.scale.x / (FONT0_RATIO as f32 * 120.) * dx;
            g.position.y += g.scale.y / (FONT0_CAP_SCALE as f32 * 120.) * dy;
            // At small sizes align the cap-height ink (digits and capitals)
            // to whole dot rows. Keep the measured x-height and descender
            // placement for lowercase letters. See the font 0 probe notes.
            let h = (g.scale.y / FONT0_CAP_SCALE as f32).round();
            if snap_small && h < 20.0 && !placed.character.is_ascii_lowercase() {
                g.position.y -= (0.75 * h).fract() + crate::tuning::TEXT_Y_OFFSET as f32;
            }
            g.scale.x *= sx;
            g.scale.y *= sy;
            placed.alternate = true;
        }
        // The new ink may overhang the base face's measured extents.
        // Grow only the temporary rotation buffer, before explicit block clips.
        expand_buffer_for_face(self, &font, true)
    }

    pub(crate) fn draw(&self, canvas: &mut RgbaImage) -> Result<(), String> {
        if let Some(buffer) = &self.buffer {
            let mut image = RgbaImage::from_pixel(buffer.width, buffer.height, Rgba([0, 0, 0, 0]));
            self.draw_glyphs(&mut image)?;
            let image = match buffer.orientation {
                FieldOrientation::Rotated90 => rotate_90(&image),
                FieldOrientation::Rotated180 => rotate_180(&image),
                FieldOrientation::Rotated270 => rotate_270(&image),
                _ => image,
            };
            overlay_at(canvas, &image, buffer.x, buffer.y);
        } else {
            self.draw_glyphs(canvas)?;
        }
        Ok(())
    }

    pub(super) fn draw_glyphs(&self, canvas: &mut RgbaImage) -> Result<(), String> {
        for (face, glyphs) in self.fonts.runs(&self.glyphs) {
            let font = FontRef::try_from_slice(face.ttf_data()).map_err(|e| e.to_string())?;
            for placed in glyphs {
                if let Some(outline) = raster_outline(&font, placed) {
                    blit_glyph(canvas, placed.color, &outline, placed.x, placed.y);
                }
            }
        }
        Ok(())
    }
}

pub(crate) struct FieldLayout {
    /// Rows before clipping, including blank rows that emit no glyphs.
    pub wrapped_rows: usize,
    /// Solid backing of a reverse field, in rotated page coordinates.
    pub backing: Option<(i32, i32, i32, i32)>,
    #[cfg(feature = "vector")]
    pub prefer_native_runs: bool,
    pub runs: Vec<TextLayout>,
    /// Reading order of the visible block, shared across its lines and fonts.
    #[cfg_attr(not(feature = "vector"), allow(dead_code))]
    pub logical_text: Option<String>,
}

pub(crate) fn layouts(
    text: &TextField,
    state: &mut DrawerState,
    options: &crate::TextOptions,
) -> Result<FieldLayout, LabelizeError> {
    if let Some((block, height)) = text
        .block
        .as_ref()
        .and_then(|b| b.max_height.map(|h| (b, h)))
    {
        let width = block.max_width.max(1) as u32;
        let height = height.max(1) as u32;
        if oversized_buffer(width.into(), height.into()) {
            return Err(LabelizeError::Render(
                "Text block dimensions exceed the supported image size".into(),
            ));
        }
        let mut local = text.clone();
        local.font.orientation = FieldOrientation::Normal;
        local.alignment = FieldAlignment::Left;
        local.position = Default::default();
        let inner = local.block.as_mut().unwrap();
        inner.max_height = None;
        if local.flow.fit == TextFit::Natural
            && inner.alignment_only()
            && local.flow.direction == TextDirection::Vertical
        {
            // A fixed knockout rectangle clips the column as a unit. Its
            // width does not turn the column into a wrapped paragraph.
            local.block = None;
        }
        if local.flow.fit == TextFit::Shrink {
            fit_paragraph(&mut local, width, height, options)?;
        }
        let mut field = layouts(&local, &mut DrawerState::new(), options)?;
        if local.flow.fit == TextFit::Stretch {
            stretch_ink(&mut field, width, height)?;
        }
        let buffer = fixed_text_buffer(text, state, width, height);
        if text.is_knockout() {
            let (w, h) = match buffer.orientation {
                FieldOrientation::Rotated90 | FieldOrientation::Rotated270 => (height, width),
                _ => (width, height),
            };
            field.backing = Some((buffer.x, buffer.y, w as i32, h as i32));
            let column = text.flow.direction == TextDirection::Vertical;
            let inset = text.flow.reverse_inset.unwrap_or(0);
            knockout_ink(
                &mut field,
                column,
                if column { width } else { height },
                inset,
            )?;
        }
        for run in &mut field.runs {
            run.buffer = Some(buffer.clone());
        }
        return Ok(field);
    }
    let mut field = layout_unclipped(text, state, options)?;
    if text
        .font
        .resources
        .as_ref()
        .is_some_and(|r| r.calibrated_latin)
    {
        for run in &mut field.runs {
            run.calibrate_latin(options)
                .map_err(LabelizeError::Render)?;
        }
    }
    if text.flow.overstrike != 0 {
        overstrike(&mut field, text)?;
    }
    Ok(field)
}

/// Include actual accent and descender extents, using the outline
/// face that painted each run rather than the face that owns its pitch.
fn ink_bounds(field: &FieldLayout) -> Result<Option<[f32; 4]>, LabelizeError> {
    let (mut left, mut top) = (f32::INFINITY, f32::INFINITY);
    let (mut right, mut bottom) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for run in &field.runs {
        for (face, glyphs) in run.fonts.runs(&run.glyphs) {
            let font = FontRef::try_from_slice(face.ttf_data())
                .map_err(|e| LabelizeError::Render(e.to_string()))?;
            for g in glyphs {
                let Some(outline) = font.outline(g.glyph.id) else {
                    continue;
                };
                let bounds = outline.bounds;
                let scaled = font.as_scaled(g.glyph.scale);
                let x = g.x as f32 + g.glyph.position.x;
                let y = g.y as f32 + g.glyph.position.y;
                left = left.min(x + bounds.min.x * scaled.h_scale_factor());
                right = right.max(x + bounds.max.x * scaled.h_scale_factor());
                top = top.min(y - bounds.min.y * scaled.v_scale_factor());
                bottom = bottom.max(y - bounds.max.y * scaled.v_scale_factor());
            }
        }
    }
    Ok((right > left && bottom > top).then_some([left, top, right, bottom]))
}

/// Scale the actual ink, keeping each run's positions relative to the
/// entire line. A space-only line has no outlines to stretch.
fn stretch_ink(field: &mut FieldLayout, width: u32, height: u32) -> Result<(), LabelizeError> {
    if let Some([left, top, right, bottom]) = ink_bounds(field)? {
        let sx = width as f32 / (right - left);
        let sy = height as f32 / (bottom - top);
        for g in field.runs.iter_mut().flat_map(|r| &mut r.glyphs) {
            g.glyph.position.x = (g.x as f32 + g.glyph.position.x - left) * sx;
            g.glyph.position.y = (g.y as f32 + g.glyph.position.y - top) * sy;
            g.x = 0;
            g.y = 0;
            g.glyph.scale.x *= sx;
            g.glyph.scale.y *= sy;
        }
    }
    Ok(())
}

/// Fit the nominal cell and any overhanging outlines between two black
/// edges. Only the cross axis changes, so the character advance is stable.
fn knockout_ink(
    field: &mut FieldLayout,
    column: bool,
    extent: u32,
    inset: u16,
) -> Result<(), LabelizeError> {
    let extent = extent as f32;
    let inset = f32::from(inset).min((extent - 1.) / 2.);
    let Some([left, top, right, bottom]) = ink_bounds(field)? else {
        return Ok(());
    };
    let (lo, hi) = if column { (left, right) } else { (top, bottom) };
    let lo = lo.min(0.);
    let factor = (extent - 2. * inset) / (hi.max(extent) - lo);
    for g in field.runs.iter_mut().flat_map(|r| &mut r.glyphs) {
        g.color = Rgba([255; 4]);
        let (origin, pen, scale) = if column {
            (&mut g.x, &mut g.glyph.position.x, &mut g.glyph.scale.x)
        } else {
            (&mut g.y, &mut g.glyph.position.y, &mut g.glyph.scale.y)
        };
        *pen = inset + (*origin as f32 + *pen - lo) * factor;
        *origin = 0;
        *scale *= factor;
    }
    Ok(())
}

/// Additional impressions move right on the page, including when the
/// original cell is rotated. Keep one reading-order span for the PDF.
fn overstrike(field: &mut FieldLayout, text: &TextField) -> Result<(), LabelizeError> {
    let count = field.runs.len();
    let glyphs: usize = field.runs.iter().map(|r| r.glyphs.len()).sum();
    if glyphs == 0 {
        return Ok(());
    }
    // Bound the product, not just the input length: a short command can
    // request hundreds of impressions for a long field.
    let copies = text.flow.overstrike;
    if glyphs.saturating_mul(usize::from(copies) + 1) > 262_144 {
        return Err(LabelizeError::Render("Too many overprinted glyphs".into()));
    }
    for offset in 1..=copies {
        for i in 0..count {
            let mut run = field.runs[i].clone();
            if let Some(buffer) = &mut run.buffer {
                buffer.x = buffer.x.saturating_add(i32::from(offset));
            } else {
                for g in &mut run.glyphs {
                    g.x = g.x.saturating_add(i32::from(offset));
                }
            }
            field.runs.push(run);
        }
    }
    #[cfg(feature = "vector")]
    field.logical_text.get_or_insert_with(|| text.text.clone());
    Ok(())
}

/// Find the largest whole-dot cell height that keeps all the paragraph's
/// cells in the box. Measure with the same shaping and grapheme wrapping
/// used for painting, including empty rows between explicit line breaks.
fn fit_paragraph(
    local: &mut TextField,
    width: u32,
    height: u32,
    options: &crate::TextOptions,
) -> Result<(), LabelizeError> {
    let original = local.font.height.max(1.);
    let aspect = local.font.width / original;
    let cell = local.flow.cell;
    let adjust = |field: &mut TextField, h: u32| {
        field.font.height = f64::from(h);
        field.font.width = (aspect * f64::from(h)).max(1.);
        field.flow.cell = cell.map(|mut cell| {
            let factor = (f64::from(h) / original) as f32;
            cell.baseline *= factor;
            cell.cap_height *= factor;
            cell.proportional_unit *= factor;
            cell
        });
        let block = field.block.as_mut().unwrap();
        let pitch = (i64::from(h) + i64::from(block.line_spacing)).max(1);
        field.flow.line_height = Some((pitch - i64::from(block.line_spacing)) as f64);
        block.max_lines = 1 + (i64::from(height - h) / pitch) as i32;
        block.max_lines as usize
    };
    let mut low = 1;
    let mut high = height.min(original as u32);
    while low < high {
        let h = low + (high - low).div_ceil(2);
        let max_rows = adjust(local, h);
        let layout = layout_unclipped(local, &mut DrawerState::new(), options)?;
        if layout.wrapped_rows > max_rows {
            high = h - 1;
            continue;
        }
        let mut fits = true;
        for run in &layout.runs {
            let font = FontRef::try_from_slice(run.fonts.base.ttf_data())
                .map_err(|e| LabelizeError::Render(e.to_string()))?;
            if run
                .glyphs
                .iter()
                .any(|g| font.as_scaled(g.glyph.scale).h_advance(g.glyph.id) > width as f32 + 0.01)
            {
                fits = false;
                break;
            }
        }
        if fits {
            low = h;
        } else {
            high = h - 1;
        }
    }
    adjust(local, low);
    Ok(())
}

fn layout_unclipped(
    text: &TextField,
    state: &mut DrawerState,
    options: &crate::TextOptions,
) -> Result<FieldLayout, LabelizeError> {
    use unicode_normalization::{is_nfc_quick, IsNormalized, UnicodeNormalization};
    // Normalize only display text. Never rewrite printer data or barcode bytes.
    let mut normalized;
    let text = if options.is_unicode() && is_nfc_quick(text.text.chars()) != IsNormalized::Yes {
        normalized = text.clone();
        normalized.text = text.text.nfc().collect();
        &normalized
    } else {
        text
    };
    let empty = Default::default();
    let resources = text.font.resources.as_deref().unwrap_or(&empty);
    let props = &resources.properties;
    let simple = resources.primary.is_none()
        && resources.family.is_none()
        && !props.shape
        && !props.open_type
        && (!props.bidirectional || !unicode_bidi::BidiInfo::new(&text.text, None).has_rtl());
    if simple {
        // Keep the calibrated resident path when no font switch is needed.
        if !options.is_unicode()
            && !props.show_missing
            && resources.fallbacks.is_empty()
            && (text.font.face != FontFace::ResidentBitmap || text.text.is_ascii())
        {
            return resident_field(text, state).map_err(LabelizeError::Render);
        }
        let face = text.font.face;
        let font = FontRef::try_from_slice(face.ttf_data())
            .map_err(|e| LabelizeError::Render(e.to_string()))?;
        let ordinary = text.text.chars().all(|c| {
            let c = if face.uppercases_input() {
                c.to_ascii_uppercase()
            } else {
                c
            };
            (if options.is_unicode() {
                !crate::text::resolver::requires_glyph(c)
            } else {
                c.is_whitespace()
            }) || (!(text.flow.cell.is_some_and(|cell| cell.uppercase_ocr)
                && c.is_ascii_lowercase())
                && effective_glyph_id(&font, c, face == FontFace::CondensedBold).0 != 0)
        });
        if ordinary {
            return resident_field(text, state).map_err(LabelizeError::Render);
        }
    }
    super::advanced_text::layout(text, state, resources, options)
}

fn resident_field(text: &TextField, state: &mut DrawerState) -> Result<FieldLayout, String> {
    if let Some(block) = &text.block
        && text.flow.direction != TextDirection::Horizontal
    {
        return layout_directed_block(text, state, block);
    }
    // Only complete horizontal symbol fields use a fixed cell buffer.
    // The directed pen also calls layout() for an unbuffered glyph origin.
    let (run, lines) = if text.font.face == FontFace::Symbol
        && text.block.is_none()
        && text.flow.direction == TextDirection::Horizontal
    {
        (layout_symbols(text, state)?, Vec::new())
    } else {
        layout(text, state)?
    };
    // Alignment and a partial final word can reorder independently
    // positioned PDF lines. Tag the retained source only, never its
    // clipped suffix. Use the very same wrap as the painting pass.
    let logical_text = text.block.as_ref().and_then(|block| {
        if cfg!(feature = "vector")
            && block.wrap_long_words
            && !block.overwrite_last_line
            && lines.len().min(block.line_limit()) > 1
        {
            let end = lines[lines.len().min(block.line_limit()) - 1].source_end;
            Some(resident_text(text)[..end].to_owned())
        } else {
            None
        }
    });
    Ok(FieldLayout {
        wrapped_rows: lines.len().max(1),
        backing: None,
        #[cfg(feature = "vector")]
        prefer_native_runs: false,
        runs: vec![run],
        logical_text,
    })
}

#[derive(Clone, Copy)]
pub(super) struct ResidentMetrics {
    pub face: FontFace,
    pub scale: PxScale,
    pub subst: SubstMetrics,
    pub ascent: f32,
    pub bitmap_y_shift: f64,
    pub line_height_factor: f32,
}

impl ResidentMetrics {
    pub(super) fn new(text: &TextField, face: FontFace, font: &FontRef) -> Self {
        // The advance table and the vertical pen offset are calibrated for the scalable
        // font 0 only; the bitmap fonts are left on their existing metrics.
        let f0 = face == FontFace::CondensedBold;
        let font_size = text.font.get_size() as f32;
        let scale_x = if face == text.font.face {
            text.font.get_scale_x()
        } else if face == FontFace::BitmapSquare {
            // Last-resort Han glyphs occupy a full em even when the primary
            // font has a narrow Latin cell. Named faces keep their own scale.
            1.0
        } else if text.font.height != 0.0 {
            face.width_ratio() * text.font.width / text.font.height
        } else {
            1.0
        } as f32;
        let mut scale = PxScale {
            x: font_size * scale_x,
            y: font_size,
        };

        // Align the fixed mono matrix to the printer's body width. The
        // substitute's nominal width ratio can miss the next cell by
        // several dots on long rows. Field fonts retain their calibrated
        // advances. Keep the separator in the advance multiplier.
        let fixed_pitch = if matches!(face, FontFace::BitmapMono | FontFace::BitmapBoldWide)
            && face == text.font.face
            && text.flow.origin != TextOrigin::Field
        {
            let space = font.glyph_id(' ');
            scale.x =
                text.font.width as f32 * font.height_unscaled() / font.h_advance_unscaled(space);
            // The scale round trip can turn a 16-dot step into 15.999999.
            // Lay out whole cells using the printer's original pitch.
            Some((
                font.as_scaled(scale).h_advance(space),
                (text.font.width * text.font.advance_mult) as f32,
            ))
        } else {
            None
        };

        // Compute font ascent for ^FT baseline positioning.
        // Use a ZPL-proportional ascent (~76% of cell height) to match Zebra font metrics,
        // since our substitute TTF fonts have different ascent ratios.
        let ascent = if face == FontFace::BitmapBold {
            font_size
        } else {
            font_size * 0.76
        };

        // Bitmap fonts (A–H) correction:
        // Zebra's built-in bitmap Font A uses 7 of its 9 dot rows for capital letters (cap-height
        // = 7/9 of cell height).  DejaVu Mono, our TTF substitute, renders cap letters at ~6/9 of
        // the em-square.  To match Zebra's proportions we:
        //   1. Scale scale.y by 7/6 so the rendered cap-height becomes 7/9 × cell.
        //   2. Shift the draw-Y upward so the cap top aligns with the field origin (^FO y-coord)
        //      instead of being pushed down by the TTF ascender gap.
        // The shift is computed from the actual 'H' glyph bounds at the ORIGINAL scale so that
        // it remains correct for any font size or magnification.
        let mut subst = SubstMetrics {
            f0,
            fixed_pitch,
            left_align_ink: face == FontFace::BitmapBold,
            cell_offset: (0., 0.),
            ocr_body: if face == text.font.face && text.flow.cell.is_some_and(|c| c.uppercase_ocr) {
                text.font.width as f32
            } else {
                0.
            },
            proportional_unit: text
                .flow
                .cell
                .filter(|_| face == text.font.face)
                .map_or(0., |cell| cell.proportional_unit),
            adv_mult: if face == text.font.face {
                text.font.advance_mult as f32
            } else {
                1.0
            },
            dedot_zero: face == text.font.face && text.font.dedot_zero,
            character_spacing: text.flow.character_spacing as f32,
            wrap_spacing: text.flow.wrap_spacing as f32,
        };
        // A requested outline family measures its width and height in ems.
        // Keep that contract when the registry has no matching font. The
        // default fixed-cell width ratio would expand each letter to a full
        // cell and make Arabic and Latin words nearly twice as wide.
        if face == FontFace::Mono
            && text
                .font
                .resources
                .as_ref()
                .is_some_and(|r| r.family.is_some())
        {
            let factor =
                font.height_unscaled() / font.units_per_em().unwrap_or(font.height_unscaled());
            scale.x = text.font.width.max(1.) as f32 * factor;
            scale.y = font_size * factor;
            return Self {
                face,
                scale,
                subst,
                ascent,
                bitmap_y_shift: 0.,
                line_height_factor: factor.recip(),
            };
        }
        let resident_fallback =
            face == FontFace::BitmapBoldWide && text.font.face == FontFace::ResidentBitmap;
        if (face == text.font.face || resident_fallback)
            && let Some(cell) = text.flow.cell
        {
            if resident_fallback {
                // Preserve the mono substitute's advance for uncovered glyphs.
                scale.x = text.font.width as f32 * 0.8;
            }
            // Actual cap extent divided by the face's unscaled height.
            let cap = if face == FontFace::ResidentBitmap {
                1456. / 2701.
            } else {
                1493. / 2384.
            };
            scale.y = cell.cap_height / cap;
            let ascent = cell.baseline;
            let baseline_shift = ascent - font.as_scaled(scale).ascent();
            let bitmap_y_shift = f64::from(baseline_shift.round());
            if face == FontFace::BitmapMono && subst.adv_mult == 1. {
                // The six-dot matrix advances by the whole cell. Its ink
                // occupies the first five dots, with the gap on the right.
                // Keep the cap on the dot grid even at unit magnification.
                // A plain reverse-running line anchored at its far edge
                // counts the origin dot. Typeset and block anchors already
                // specify the pen. Right justification moves the page X
                // anchor only, so vertical text still counts that dot.
                let far_edge = !text.position.calculate_from_bottom
                    && text.block.is_none()
                    && text.flow.direction == TextDirection::Horizontal
                    && match text.font.orientation {
                        FieldOrientation::Rotated180 => text.alignment != FieldAlignment::Right,
                        FieldOrientation::Rotated270 => true,
                        _ => false,
                    };
                let half_gap = text.font.width as f32 / 12.;
                subst.cell_offset = (
                    if far_edge { 1. - half_gap } else { -half_gap },
                    baseline_shift - baseline_shift.round(),
                );
            }
            return Self {
                face,
                scale,
                ascent,
                bitmap_y_shift,
                line_height_factor: font_size / scale.y,
                subst,
            };
        }
        // Font 1 (mono substitute): DejaVu Sans Mono regular caps land at 1493/2384
        // ≈ 0.626 of the ab_glyph scale and must read as 0.73 of the height param.
        let line_height_factor: f32 = face.line_height_factor() as f32;
        // Font 0's substitute needs a cap-height correction like the bitmap
        // fonts (see tuning::FONT0_CAP_SCALE): inflate the em so caps land at
        // 0.75 of the cell, matching Labelary. The font-0 constants expressed
        // in scaled-em units (advance deltas, missing-glyph advance, the
        // size-proportional pen offset) already account for this factor.
        if f0 {
            scale.y = font_size * crate::tuning::FONT0_CAP_SCALE as f32;
        }
        let cap_scale: f32 = face.cap_scale() as f32;
        // Bitmap fonts (A-H, P-V) enlarge the em by cap_scale only to match glyph
        // size; the ^FB line pitch on the printer is still the font cell height
        // (+ line spacing). Without this, an 18-dot font C block advances 21 dots
        // per line instead of 18 and long blocks overflow into following fields.
        let line_height_factor: f32 = if face.divides_line_height_by_cap() {
            line_height_factor / cap_scale
        } else {
            line_height_factor
        };
        let bitmap_y_shift: f64 = if subst.left_align_ink {
            // The outline placement aligns the cap to the top of the cell.
            scale.y = font_size * cap_scale;
            0.0
        } else if face.uses_cell_shift() {
            scale.y = font_size * cap_scale;

            let orig_scale = PxScale {
                x: scale.x,
                y: font_size,
            };
            let orig_ascent = font.as_scaled(orig_scale).ascent();
            let orig_gap = font
                .outline_glyph(
                    font.glyph_id('H')
                        .with_scale_and_position(orig_scale, ab_glyph::point(0.0, orig_ascent)),
                )
                .map(|g| g.px_bounds().min.y as f64)
                .unwrap_or(font_size as f64 * 0.148);

            // With the cap-scaled em, the ascender gap also scales by the same factor.
            // Shift the draw origin UP by that new gap so cap_top = field y.
            // Labelary anchors P-V caps ~0.15x cell BELOW the field origin (measured:
            // P top is 3px below origin at 20-dot cell, Q 4px at 28-dot, S 6px at
            // 40-dot), so push the origin back down by that amount.
            let p_low_cap = font_size as f64 * face.cap_anchor_drop();
            -(orig_gap * cap_scale as f64) + p_low_cap
        } else {
            0.0
        };

        Self {
            face,
            scale,
            subst,
            ascent,
            bitmap_y_shift,
            line_height_factor,
        }
    }

    pub(super) fn letter(self, c: char) -> char {
        if self.face.uppercases_input() {
            c.to_ascii_uppercase()
        } else {
            c
        }
    }

    /// Keep OpenType substitutions and offsets while applying the resident
    /// pen advance and the calibrated outline for an ordinary resident glyph.
    pub(super) fn calibrate(
        self,
        font: &FontRef,
        glyph: &mut ab_glyph::Glyph,
        c: char,
        advance: f32,
    ) -> f32 {
        let c = self.letter(c);
        let base = self.subst.glyph_id(font, c);
        if self.subst.ocr_body > 0. && c.is_ascii_lowercase() {
            glyph.id = base;
        }
        let ordinary = glyph.id == font.glyph_id(c);
        let mut scale = self.scale;
        if ordinary && is_superscript_mark(c, self.subst.f0) {
            scale = PxScale {
                x: scale.x * REGISTERED_MARK_SCALE,
                y: scale.y * REGISTERED_MARK_SCALE,
            };
            glyph.position.y +=
                font.as_scaled(scale).ascent() - font.as_scaled(self.scale).ascent();
        }
        let ratio = self.subst.width_ratio(scale);
        glyph.position.x += self.face.pen_x_offset() as f32;
        glyph.position.y += self.subst.y_offset(scale);
        if glyph.id.0 == 0 && base.0 == 0 {
            return missing_glyph_advance(font, self.subst, scale, ratio);
        }
        if !ordinary {
            return advance * self.subst.adv_mult;
        }
        let (size, dx, dy, id) = outline_placement(font, base, c, self.subst, scale, ratio);
        let kerning = advance - font.as_scaled(self.scale).h_advance(glyph.id);
        glyph.id = id;
        glyph.scale = size;
        glyph.position.x += dx;
        glyph.position.y += dy;
        self.subst.advance(c, font.as_scaled(scale).h_advance(base))
            + kerning * self.subst.adv_mult
            + if self.subst.f0 {
                crate::tuning::font0_advance_delta(c) as f32 * scale.y * ratio
            } else {
                0.0
            }
    }
}

fn resident_text(text: &TextField) -> String {
    // Some bitmap faces carry no lowercase glyphs; the printer (and the
    // reference renderer) draw lowercase field data as uppercase. Match that
    // here so the TTF substitute doesn't produce mixed-case output real
    // hardware can't.
    if text.font.face.uppercases_input() {
        text.text.to_uppercase()
    } else {
        text.text.clone()
    }
}

/// The symbol face has fixed cells with ink aligned to the upper left.
/// Its substitute outlines have individual bearings and different ascenders.
fn layout_symbols(text: &TextField, state: &mut DrawerState) -> Result<TextLayout, String> {
    let font = FontRef::try_from_slice(FontFace::Symbol.ttf_data()).map_err(|e| e.to_string())?;
    let (cell, height) = (text.font.width, text.font.height);
    let pitch = cell + f64::from(text.flow.character_spacing);
    let width = pitch * text.text.chars().count() as f64;
    if width > 32000.0 || height > 32000.0 || width * height > 16.0 * 1024.0 * 1024.0 {
        return Err("Symbol field is too large".into());
    }
    let mut glyphs = Vec::new();
    for (index, character) in text.text.chars().enumerate() {
        let id = font.glyph_id(character);
        let Some(outline) = font.outline(id) else {
            continue;
        };
        let (w, h) = crate::tuning::symbol_ink_size(character, cell as f32, height as f32);
        let bounds = outline.bounds;
        // Outline coordinates point up. Scale to the ink rectangle and
        // remove both bearings so its upper-left corner lands on (0, 0).
        let sx = w / bounds.width();
        let sy = h / -bounds.height();
        let scale = PxScale {
            x: sx * font.height_unscaled(),
            y: sy * font.height_unscaled(),
        };
        let glyph = id.with_scale_and_position(
            scale,
            ab_glyph::point(-bounds.min.x * sx, bounds.min.y * sy),
        );
        glyphs.push(PlacedGlyph {
            alternate: false,
            character,
            extracted: None,
            glyph,
            x: (index as f64 * pitch) as i32,
            y: 0,
            color: Rgba([0, 0, 0, 255]),
            dedot: false,
            line_start: false,
            logical_line: 0,
        });
    }
    Ok(TextLayout {
        fonts: PaintFonts::new(LayoutFont::Resident(FontFace::Symbol)),
        glyphs,
        buffer: Some(fixed_text_buffer(text, state, width as u32, height as u32)),
    })
}

/// Unrotated advance for one resolved printer line, including the final
/// separator. Used for choosing a resident font and joining adjacent runs.
pub(crate) fn resident_advance(text: &TextField) -> Result<f64, String> {
    let face = text.font.face;
    let font = FontRef::try_from_slice(face.ttf_data()).map_err(|e| e.to_string())?;
    let m = ResidentMetrics::new(text, face, &font);
    Ok(line_advance(&resident_text(text), &font, m.scale, m.subst))
}

fn line_advance(value: &str, font: &FontRef, scale: PxScale, subst: SubstMetrics) -> f64 {
    if value.is_empty() {
        return 0.;
    }
    f64::from(
        measure_text_width_with_superscript(value, font, scale, subst) + subst.character_spacing,
    )
}

/// A fixed-cell run continues at its last dot in the direction of
/// writing. Quantize once per field, independently of the substitute
/// outline's fractional advances. In a positive direction a span of N
/// dots ends at N-1. In a negative direction the first dot is at -1.
fn continuation_width(text: &TextField, run: &str, measured: f64) -> f64 {
    if text.flow.origin != TextOrigin::Field
        || text.block.is_some()
        || !matches!(
            text.font.face,
            FontFace::BitmapMono | FontFace::BitmapBold | FontFace::Symbol
        )
        || run.contains(REGISTERED_MARK)
    {
        return measured;
    }
    let pitch =
        (text.font.width * text.font.advance_mult).round() + f64::from(text.flow.character_spacing);
    let width = pitch * run.chars().count() as f64;
    let reversed = matches!(
        text.font.orientation,
        FieldOrientation::Rotated180 | FieldOrientation::Rotated270
    );
    if reversed == (text.alignment == FieldAlignment::Right) {
        (width - 1.).max(0.)
    } else {
        width
    }
}

/// Size, paint and extract text from one shared set of wrap decisions.
fn layout(
    text: &TextField,
    state: &mut DrawerState,
) -> Result<(TextLayout, Vec<WrappedLine>), String> {
    let mut glyphs = Vec::new();
    let face = text.font.face;
    let drawn_text = resident_text(text);
    let font_data = face.ttf_data();
    let font =
        FontRef::try_from_slice(font_data).map_err(|e| format!("failed to load font: {}", e))?;

    let ResidentMetrics {
        scale,
        subst,
        ascent,
        bitmap_y_shift,
        line_height_factor,
        ..
    } = ResidentMetrics::new(text, face, &font);
    let font_size = text.font.get_size() as f32;
    let f0 = subst.f0;

    if text.flow.direction != TextDirection::Horizontal {
        return layout_directed(text, state, &drawn_text, &font, scale, subst)
            .map(|run| (run, Vec::new()));
    }

    let text_width = line_advance(&drawn_text, &font, scale, subst);

    // For field blocks, use block width for positioning instead of measured text width
    let pos_width = if let Some(ref block) = text.block {
        block.max_width as f64
    } else {
        text_width
    };

    let line_height_factor = text
        .flow
        .line_height
        .map_or(line_height_factor, |h| h as f32 / scale.y);
    // Effective between-line pitch actually drawn by draw_text_block. For
    // font 1 (fractional factor + cap-scaled em) this differs from the raw
    // height param, and multiline ^FT anchoring must span the drawn extent.
    let line_pitch = scale.y * line_height_factor
        + text
            .block
            .as_ref()
            .map(|b| b.line_spacing as f32)
            .unwrap_or(0.0);
    let (x, y) = get_text_top_left_pos(
        text,
        pos_width,
        font_size as f64,
        // Plain clockwise condensed text uses a three-quarter cell
        // baseline. Keep that calibration independent of buffer padding.
        if f0 && text.block.is_none() && text.font.orientation == FieldOrientation::Rotated90 {
            f64::from(font_size) * 0.75
        } else {
            f64::from(ascent)
        },
        state,
        line_pitch as f64,
    );
    // A cap correction belongs to the cell's local vertical axis.
    // Rotate it with the baseline, including for bitmap fonts.
    let (x, y) = match text.font.orientation {
        FieldOrientation::Normal => (x, y + bitmap_y_shift),
        FieldOrientation::Rotated90 => (x - bitmap_y_shift, y),
        FieldOrientation::Rotated180 => (x, y - bitmap_y_shift),
        FieldOrientation::Rotated270 => (x + bitmap_y_shift, y),
    };
    // Font 1's mono substitute lsb rounds one pixel wider than Labelary's
    // face. The nudge lives in LOCAL text space (pen axis) so it rotates
    // with the field instead of shifting page-space X for R/I/B.
    let pen_x_offset: f32 = face.pen_x_offset() as f32;
    state.advance_text(
        text,
        continuation_width(text, &drawn_text, pos_width),
        if f0 {
            // Quantize the baseline in local dots before reversal. For
            // example a 22-dot cell has 16 above and 6 below the pen.
            (f64::from(font_size) * 0.75).floor()
        } else {
            f64::from(ascent)
        },
    );

    let color = Rgba([0, 0, 0, 255]);

    // Render text to a buffer, then rotate if needed
    let orientation = text.font.orientation;
    // Overprinting blends glyph edges repeatedly. Use the same transparent
    // buffer for every orientation in that case: blending directly onto
    // white rounds coverage differently from accumulating alpha, which can
    // change the final monochrome mask after several overlapping lines.
    let lines = text.block.as_ref().map_or_else(Vec::new, |block| {
        word_wrap(&drawn_text, &font, scale, block, subst)
    });
    let buffer_overflow = orientation == FieldOrientation::Normal
        && text.block.as_ref().is_some_and(|block| {
            block.overwrite_last_line && lines.len() > block.max_lines.max(1) as usize
        });

    if orientation == FieldOrientation::Normal && !buffer_overflow {
        // Normal: draw directly onto canvas (no rotation needed)
        if let Some(ref block) = text.block {
            draw_text_block(
                &mut glyphs,
                &font,
                scale,
                0.0,
                color,
                x as f32 + pen_x_offset,
                y as f32,
                block,
                &drawn_text,
                &lines,
                subst,
                line_height_factor,
                0,
            );
        } else {
            draw_text_with_superscript(
                &mut glyphs,
                &font,
                scale,
                color,
                x as f32 + pen_x_offset,
                y as f32,
                &drawn_text,
                subst,
            );
        }
    } else {
        // Render to a transparent buffer, rotate as needed, then overlay.
        // Headroom above the ascent keeps marks that rise above it (Ä, É) from
        // being clipped at the buffer's top edge; a matching `bottom_pad`
        // below the descent keeps deep-extending glyphs (ˎ, j) from being
        // clipped at the bottom.
        //
        // The buffer's width must cover the laid-out INK, not just the
        // corrected advance, and must leave a left margin for ink that
        // reaches left of the pen: font-0 advance deltas can be negative
        // enough (Ā −0.41 em) that the corrected advance undercuts the
        // glyph's own ink, and negative left bearings (Ï, the Greek tonos
        // capitals, j) overhang the pen origin — both were silently
        // clipped at the buffer edges before. Growing the trailing side
        // (`delta_r`) and shifting the pen right by `left_pad` keep every
        // previously rendered pixel in place once the overlay anchors are
        // rebased per orientation (see below).
        let headroom = scale.y.ceil() as u32;
        // Baseline-to-buffer-bottom depth the draw needs: glyph point.y is
        // `ascent (+ yoff for f0)` below the pen top, `ink_max_y` below
        // that. The pen top is the first line's top: headroom alone for
        // blocks, headroom + f0's rotated pen bias (see below) for plain
        // fields — block drawing does not apply that bias.
        let f0_rot_pen_bias: f32 = if f0 { -1.0 - 0.0253 * font_size } else { 0.0 };
        let ascent = font.as_scaled(scale).ascent()
            + if f0 {
                crate::tuning::TEXT_Y_OFFSET as f32
                    + (crate::tuning::TEXT_Y_OFFSET_EM * scale.y as f64) as f32
            } else {
                0.0
            };
        let bottom_pad_for = |pen_top: f32, content_h: u32, ink_max_y: f32| -> u32 {
            if ink_max_y == f32::MIN {
                return 0;
            }
            // The deepest glyph hangs from the DEEPEST line's baseline
            // (the last one with positive pitch, line 1 with negative), so
            // the caller passes that line's top as `pen_top`; +1 for the
            // exclusive pixel edge, the ceil absorbs sub-pixel pitch and
            // the blit's independent rounding.
            let needed = pen_top + ascent + ink_max_y + 1.0;
            (needed.ceil() as i64 - i64::from(headroom) - i64::from(content_h)).max(0) as u32
        };
        let (buf_w, buf_h, left_pad, delta_r, bottom_pad, top_pad) = if let Some(ref block) =
            text.block
        {
            // Same pitch draw_text_block uses (cap-scaled em × factor).
            // ^FB line spacing may be negative: line tops are
            // (k−1)·pitch, so later lines then sit ABOVE the pen top and
            // the deepest line need not be the last — size both vertical
            // margins from the actual line-top extents.
            let pitch = scale.y * line_height_factor + block.line_spacing as f32;
            let max_lines = block.max_lines.max(1) as usize;
            let num_lines = lines.len().min(max_lines);
            let spread = num_lines.saturating_sub(1) as f32 * pitch;
            let (min_top, max_top) = (spread.min(0.0), spread.max(0.0));
            let top_pad = (-min_top).ceil().max(0.0) as u32;
            // Space above the first line is already in top_pad. Counting it
            // again in the depth moves the first line when extra rows wrap.
            let h = ((max_top + scale.y).ceil() as u32).saturating_add(2);
            // Per-line ink extents at the block origin cover unbreakable
            // words wider than max_width and per-character overhangs
            // past the advance edge. Centered and right-aligned lines
            // get draw_text_block's alignment offset —
            // negative for lines wider than max_width, which is exactly
            // the unbreakable-word case that must reach left of the
            // origin. Justified lines stay within [0, max_width].
            let mut ink_min = f32::MAX;
            let mut ink_max = f32::MIN;
            let mut ink_max_y = f32::MIN;
            let drawn_lines = if block.overwrite_last_line {
                lines.len()
            } else {
                num_lines
            };
            for (i, line) in lines.iter().take(drawn_lines).enumerate() {
                let (a, b, y) =
                    measure_text_ink_bounds_with_superscript(&line.text, &font, scale, subst);
                if a <= b {
                    let lw = block_alignment_width(line, &drawn_text, &font, scale, subst, block);
                    let lx_offset = block.line_offset(i, lw);
                    ink_min = ink_min.min(lx_offset + a);
                    ink_max = ink_max.max(lx_offset + b);
                    ink_max_y = ink_max_y.max(y);
                }
            }
            let (over_l, over_r) = block_ink_overhangs(&drawn_text, &font, scale, subst);
            let left_pad = if ink_min <= ink_max {
                (-(pen_x_offset + ink_min.min(over_l))).round().max(0.0) as u32
            } else {
                (-(pen_x_offset + over_l)).round().max(0.0) as u32
            };
            let old_w = block.max_width.max(0) as u32 + 2;
            let content_w = old_w.max(
                (ink_max.max(block.max_width as f32 + pen_x_offset + over_r) + 2.0)
                    .ceil()
                    .max(0.0) as u32,
            );
            // The deepest line's top: lines extend (k−1)·pitch from the
            // pen, so with negative spacing it is line 1, not the last
            // (draw_text_block accumulates `pitch` per line, snapping
            // later line tops — sub-pixel vs this unrounded value,
            // absorbed by the pad's ceil and +1).
            let deepest_top = headroom as f32 + max_top;
            (
                content_w.saturating_add(left_pad),
                h,
                left_pad,
                content_w - old_w,
                bottom_pad_for(deepest_top, h, ink_max_y),
                top_pad,
            )
        } else {
            let old_w = ((text_width as f32).ceil() as u32).saturating_add(2);
            let (ink_min, ink_max, ink_max_y) =
                measure_text_ink_bounds_with_superscript(&drawn_text, &font, scale, subst);
            let (left_pad, content_w) = if ink_min <= ink_max {
                let left_pad = (-(pen_x_offset + ink_min)).round().max(0.0) as u32;
                // +1 for the exclusive pixel edge, +1 to absorb the blit's
                // independent rounding of the glyph bounds.
                let content_w = old_w.max((pen_x_offset + ink_max + 2.0).ceil().max(0.0) as u32);
                (left_pad, content_w)
            } else {
                // Nothing outlines (blank/missing glyphs only).
                (0, old_w)
            };
            // Use scale.y (may be larger than font_size for bitmap fonts) for buffer height.
            // Rotated font 0 keeps the cell-height buffer the rotated anchors were
            // calibrated with — the cap-scaled em would shift the ink 0.37 em after
            // the flip (see the pen bias below).
            let h = (if f0 { font_size } else { scale.y }.ceil() as u32).saturating_add(2);
            (
                content_w.saturating_add(left_pad),
                h,
                left_pad,
                content_w - old_w,
                bottom_pad_for(headroom as f32 + f0_rot_pen_bias, h, ink_max_y),
                0,
            )
        };

        if buf_w == 0 || buf_h == 0 {
            return Ok((
                TextLayout {
                    fonts: PaintFonts::new(LayoutFont::Resident(face)),
                    glyphs,
                    buffer: None,
                },
                lines,
            ));
        }

        let buffer_height = buf_h
            .saturating_add(headroom)
            .saturating_add(bottom_pad)
            .saturating_add(top_pad);
        if oversized_buffer(buf_w.into(), buffer_height.into()) {
            return Err("Text field is too large".into());
        }

        if let Some(ref block) = text.block {
            draw_text_block(
                &mut glyphs,
                &font,
                scale,
                if orientation == FieldOrientation::Normal {
                    (y - y.trunc()) as f32
                } else {
                    0.0
                },
                color,
                pen_x_offset,
                headroom as f32 + top_pad as f32,
                block,
                &drawn_text,
                &lines,
                subst,
                line_height_factor,
                left_pad as i32,
            );
        } else {
            // Rotated font 0: place the ink where the previous substitute's
            // calibration put it (ink top at −0.8 − 0.02·cell), undoing the
            // cap-scale gap so the rotation anchors reproduce the old geometry.
            // The headroom offset keeps that above-origin ink — and any
            // diacritics rising above it — inside the buffer instead of
            // clipping it at the top edge.
            let pen_y = if f0 {
                headroom as f32 - 1.0 - 0.0253 * font_size
            } else {
                headroom as f32
            };
            draw_text_with_superscript(
                &mut glyphs,
                &font,
                scale,
                color,
                pen_x_offset + left_pad as f32,
                pen_y,
                &drawn_text,
                subst,
            );
        }

        // The trailing two columns are buffer padding, not pen advance.
        // Keep the first line fixed even with top padding for negative pitch.
        let trailing = crate::tuning::ROTATED_ADVANCE_OFFSET;
        let depth = f64::from(buf_h);
        let (ox, oy) = match orientation {
            FieldOrientation::Normal => (x, y),
            FieldOrientation::Rotated90 => (x - depth, y),
            FieldOrientation::Rotated180 => (x - trailing, y - depth),
            FieldOrientation::Rotated270 => (x - f64::from(headroom), y - trailing),
        };
        // #64's unclipping exposed (and probe-measured against Labelary at
        // 12–90 pt confirmed) a glyph-top anchor debt on rotated font-0
        // plain text: the glyph sits 1–4 px toward its cap side depending
        // on orientation — R +3..4 px along +x, I 3 px along +y, B 1..2 px
        // along −x. Shift each orientation back along its top axis.
        let (ox, oy) = if f0 && text.block.is_none() {
            match orientation {
                FieldOrientation::Rotated90 => (ox - 1.0, oy),
                FieldOrientation::Rotated180 => (
                    ox,
                    oy - if text.position.calculate_from_bottom {
                        2.
                    } else {
                        1.
                    },
                ),
                FieldOrientation::Rotated270 => (ox + 2.0, oy),
                _ => (ox, oy),
            }
        } else {
            (ox, oy)
        };
        // Rebase the anchors for the ink-extent buffer sizing above, so
        // previously rendered pixels stay exactly where they were and only
        // previously clipped ink appears. Which buffer edge each rotation
        // anchors on decides the correction:
        //   R:  buffer columns map to canvas rows — the left margin would
        //       push ink down one-for-one (trailing growth only extends it
        //       further down, away from the anchor); buffer rows map to
        //       canvas columns flipped, so the bottom pad pushes ink right.
        //   I:  buffer columns map to canvas columns, flipped — trailing
        //       growth pushes ink toward the anchor, while the left margin
        //       cancels itself against the flip; the bottom pad pushes ink
        //       down toward the anchor the same way.
        //   B:  buffer columns map to canvas rows, flipped — same as I on
        //       the other axis; rows map to columns directly, so both the
        //       left margin and the bottom pad extend away from the anchor
        //       (the top headroom is already rebased above).
        let (ox, oy) = match orientation {
            FieldOrientation::Normal => {
                // Snap before subtracting padding so crossing zero cannot
                // shift a near-edge field by a pixel.
                (
                    ox.trunc() - left_pad as f64,
                    oy.trunc() - (headroom + top_pad) as f64,
                )
            }
            FieldOrientation::Rotated90 => (ox - bottom_pad as f64, oy - left_pad as f64),
            FieldOrientation::Rotated180 => (ox - delta_r as f64, oy - bottom_pad as f64),
            FieldOrientation::Rotated270 => (ox - top_pad as f64, oy - delta_r as f64),
        };
        return Ok((
            TextLayout {
                fonts: PaintFonts::new(LayoutFont::Resident(face)),
                glyphs,
                buffer: Some(TextBuffer {
                    width: buf_w,
                    height: buffer_height,
                    orientation,
                    x: ox as i32,
                    y: oy as i32,
                }),
            },
            lines,
        ));
    }

    Ok((
        TextLayout {
            fonts: PaintFonts::new(LayoutFont::Resident(face)),
            glyphs,
            buffer: None,
        },
        lines,
    ))
}

/// Place upright characters along an explicitly directed pen. Starting from
/// the ordinary first-character layout retains the face's calibrated origin
/// and its baseline/rotation transform. Only placement changes; both output
/// backends keep consuming the same glyph outlines.
fn layout_directed_block(
    text: &TextField,
    state: &mut DrawerState,
    block: &crate::elements::field_block::FieldBlock,
) -> Result<FieldLayout, String> {
    let face = text.font.face;
    let font = &FontRef::try_from_slice(face.ttf_data()).map_err(|e| e.to_string())?;
    let ResidentMetrics { scale, subst, .. } = ResidentMetrics::new(text, face, font);
    let mut horizontal = text.clone();
    horizontal.flow.direction = TextDirection::Horizontal;
    if text.flow.direction == TextDirection::Reverse {
        horizontal.text = reverse_paragraphs(&resident_text(text));
    }
    let (mut result, lines) = layout(&horizontal, state)?;
    let logical_text = (cfg!(feature = "vector") && text.flow.direction == TextDirection::Reverse)
        .then(|| {
            let limit = block.line_limit();
            let end = if lines.len() > limit {
                lines[limit - 1].source_end
            } else {
                horizontal.text.len()
            };
            reverse_paragraphs(&horizontal.text[..end])
        });
    let reverse_offsets: Vec<f32> = if text.flow.direction == TextDirection::Reverse {
        lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                // The horizontal pass already added the alignment offset.
                // Reflect it about the starting pen for a reverse block.
                let advance =
                    block_alignment_width(line, &horizontal.text, font, scale, subst, block);
                let spacing = subst.character_spacing;
                let gap = measure_text_width(" ", font, scale, subst) + spacing;
                let justified = block.alignment
                    == crate::elements::text_alignment::TextAlignment::Justified
                    && i + 1 < lines.len().min(block.max_lines.max(1) as usize)
                    && line.text.contains(' ');
                let width = if justified {
                    block.wrap_width(i)
                } else {
                    measure_text_width_with_superscript(&line.text, font, scale, subst)
                };
                let tail = &horizontal.text[line.source_end..];
                2.0 * block.line_offset(i, advance)
                    + width
                    + spacing
                    + wrapped_spaces(tail) as f32 * gap
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut line_index = usize::MAX;
    let mut line_pen_x = result.glyphs.first().map(|g| g.x).unwrap_or(0);
    let width_ratio = if subst.f0 {
        (scale.x / scale.y) * (crate::tuning::FONT0_CAP_SCALE / crate::tuning::FONT0_RATIO) as f32
    } else {
        1.0
    };
    for placed in &mut result.glyphs {
        if placed.logical_line != line_index {
            line_index = placed.logical_line;
            line_pen_x = placed.x;
        }
        match text.flow.direction {
            TextDirection::Vertical => {
                let draw_scale = if is_superscript_mark(placed.character, subst.f0) {
                    PxScale {
                        x: scale.x * REGISTERED_MARK_SCALE,
                        y: scale.y * REGISTERED_MARK_SCALE,
                    }
                } else {
                    scale
                };
                let id = subst.glyph_id(font, placed.character);
                let (_, dx, _, _) =
                    outline_placement(font, id, placed.character, subst, draw_scale, width_ratio);
                placed.x = line_pen_x;
                placed.glyph.position.x = dx;
            }
            TextDirection::Reverse => {
                if let Some(offset) = reverse_offsets.get(line_index) {
                    // The separator that caused a wrap still advances the
                    // right-to-left pen, although it has no visible outline.
                    placed.glyph.position.x -= offset;
                }
            }
            TextDirection::Horizontal => unreachable!(),
        }
    }
    expand_buffer_to_ink(&mut result, font)?;
    Ok(FieldLayout {
        wrapped_rows: lines.len(),
        backing: None,
        #[cfg(feature = "vector")]
        prefer_native_runs: false,
        runs: vec![result],
        logical_text,
    })
}

fn layout_directed(
    text: &TextField,
    state: &mut DrawerState,
    drawn_text: &str,
    font: &FontRef,
    scale: PxScale,
    subst: SubstMetrics,
) -> Result<TextLayout, String> {
    let mut anchor = text.clone();
    anchor.flow.direction = TextDirection::Horizontal;
    anchor.flow.character_spacing = 0;
    anchor.block = None;
    anchor.alignment = FieldAlignment::Left;
    let orientation = text.font.orientation;
    if orientation != FieldOrientation::Normal {
        anchor.font.orientation = FieldOrientation::Normal;
        anchor.position = LabelPosition::default();
    }
    anchor.text = drawn_text
        .chars()
        .find(|&character| {
            let id = subst.glyph_id(font, character);
            id != ab_glyph::GlyphId(0)
                && font
                    .outline_glyph(id.with_scale_and_position(scale, ab_glyph::point(0.0, 0.0)))
                    .is_some()
        })
        .unwrap_or('H')
        .to_string();
    let mut anchor_state = state.clone();
    let (mut result, _) = layout(&anchor, &mut anchor_state)?;
    if result.glyphs.is_empty() {
        anchor.text = "H".to_owned();
        result = layout(&anchor, &mut state.clone())?.0;
    }
    let (pen_x, pen_y) = result.glyphs.first().map(|g| (g.x, g.y)).unwrap_or((0, 0));
    result.glyphs.clear();
    let metrics = SubstMetrics {
        character_spacing: 0.0,
        ..subst
    };
    let mut cursor = text.flow.origin_width as f32;
    for (index, character) in drawn_text.chars().enumerate() {
        let character = character.to_string();
        let (dx, dy) = match text.flow.direction {
            TextDirection::Reverse => {
                cursor -= measure_text_width_with_superscript(&character, font, scale, metrics)
                    + text.flow.character_spacing as f32;
                (cursor, 0.0)
            }
            TextDirection::Vertical => (0.0, index as f32 * text.vertical_pitch() as f32),
            TextDirection::Horizontal => unreachable!(),
        };
        draw_text_with_superscript(
            &mut result.glyphs,
            font,
            scale,
            Rgba([0, 0, 0, 255]),
            pen_x as f32 + dx,
            pen_y as f32 + dy,
            &character,
            metrics,
        );
    }
    let cells = drawn_text.chars().count();
    result.buffer = directed_buffer(text, state, cells, text.font.height * 0.76);
    expand_buffer_to_ink(&mut result, font)?;
    let advance = f64::from(text.flow.origin_width as f32 - cursor);
    align_directed(text, &mut result, advance);
    update_directed_position(text, state, advance, cells);
    Ok(result)
}

/// Rotate the nominal upright cells about the field's origin or baseline.
pub(super) fn directed_buffer(
    text: &TextField,
    state: &DrawerState,
    cells: usize,
    ascent: f64,
) -> Option<TextBuffer> {
    let orientation = text.font.orientation;
    if orientation == FieldOrientation::Normal {
        return None;
    }
    let (x, y) = state.text_layout_origin(text);
    let cell_width = text.flow.origin_width;
    let cell_height = text.font.height;
    let height = if text.flow.direction == TextDirection::Vertical {
        cells as f64 * text.vertical_pitch()
    } else {
        cell_height
    };
    // Baseline anchors rotate around the baseline point; top anchors
    // reserve the nominal cells rather than the outline's ink rectangle.
    let (tx, ty) = if text.flow.origin == TextOrigin::TopLeft {
        (x, y)
    } else if text.position.calculate_from_bottom {
        match orientation {
            FieldOrientation::Rotated90 => (x + ascent, y),
            FieldOrientation::Rotated180 => (x, y + ascent),
            FieldOrientation::Rotated270 => (x - ascent, y),
            FieldOrientation::Normal => unreachable!(),
        }
    } else {
        match orientation {
            FieldOrientation::Rotated90 => (
                x + height
                    - if text.flow.direction == TextDirection::Vertical {
                        cell_height * 0.25
                    } else {
                        0.0
                    },
                y,
            ),
            FieldOrientation::Rotated180 => (x + cell_width, y + height),
            FieldOrientation::Rotated270 => (x, y + cell_width),
            FieldOrientation::Normal => unreachable!(),
        }
    };
    let width = (cell_width.max(1.0).ceil() as u32).saturating_add(2);
    let height = (height.max(1.0).ceil() as u32).saturating_add(2);
    let (bx, by) = match orientation {
        FieldOrientation::Rotated90 => (tx - height as f64, ty),
        FieldOrientation::Rotated180 => (tx - width as f64, ty - height as f64),
        FieldOrientation::Rotated270 => (tx, ty - width as f64),
        FieldOrientation::Normal => unreachable!(),
    };
    Some(TextBuffer {
        width,
        height,
        orientation,
        x: bx as i32,
        y: by as i32,
    })
}

/// The reverse pen runs from +cell to +cell - advance. A right anchor
/// places the other end at -cell. Inverted page origins already include
/// one cell in their rotation transform.
fn right_reverse_offset(text: &TextField, advance: f64) -> f64 {
    use FieldOrientation::*;
    let cell = text.flow.origin_width;
    let inverted_origin = !text.position.calculate_from_bottom
        && matches!(text.font.orientation, Rotated180 | Rotated270);
    if inverted_origin {
        advance - cell
    } else {
        advance - 2.0 * cell
    }
}

pub(super) fn align_directed(text: &TextField, layout: &mut TextLayout, advance: f64) {
    use FieldOrientation::*;
    if text.alignment != FieldAlignment::Right {
        return;
    }
    let offset = if text.flow.direction == TextDirection::Reverse {
        right_reverse_offset(text, advance)
    } else {
        -text.font.height
    }
    .round() as i32;
    let (dx, dy) = match text.font.orientation {
        Normal => (offset, 0),
        Rotated90 => (0, offset),
        Rotated180 => (-offset, 0),
        Rotated270 => (0, -offset),
    };
    if let Some(buffer) = &mut layout.buffer {
        buffer.x += dx;
        buffer.y += dy;
    } else {
        for placed in &mut layout.glyphs {
            placed.x += dx;
            placed.y += dy;
        }
    }
}

pub(super) fn update_directed_position(
    text: &TextField,
    state: &mut DrawerState,
    width: f64,
    cells: usize,
) {
    if text.position.calculate_from_bottom {
        let (x, y) = state.get_text_position(text);
        let advance = match text.flow.direction {
            TextDirection::Reverse if text.alignment == FieldAlignment::Right => {
                (right_reverse_offset(text, width), 0.0)
            }
            TextDirection::Reverse => (-width, 0.0),
            TextDirection::Vertical if text.alignment == FieldAlignment::Right => {
                (-text.font.height, 0.0)
            }
            TextDirection::Vertical => (0.0, cells as f64 * text.vertical_pitch()),
            TextDirection::Horizontal => unreachable!(),
        };
        let (dx, dy) = match text.font.orientation {
            FieldOrientation::Normal => advance,
            FieldOrientation::Rotated90 => (-advance.1, advance.0),
            FieldOrientation::Rotated180 => (-advance.0, -advance.1),
            FieldOrientation::Rotated270 => (advance.1, -advance.0),
        };
        state.auto_pos_x = x + dx;
        state.auto_pos_y = y + dy;
    }
}

/// Grow a rotated text buffer in every direction without moving any glyph on
/// the page. Reverse pens can reach left of the origin; vertical pens can
/// extend far below it. Ink bounds include overhanging accents and descenders.
pub(super) fn expand_buffer_to_ink(layout: &mut TextLayout, font: &FontRef) -> Result<(), String> {
    expand_buffer_for_face(layout, font, false)
}

fn expand_buffer_for_face(
    layout: &mut TextLayout,
    font: &FontRef,
    alternate: bool,
) -> Result<(), String> {
    let Some(buffer) = &mut layout.buffer else {
        return Ok(());
    };
    let mut min_x = 0i64;
    let mut min_y = 0i64;
    let mut max_x = buffer.width as i64;
    let mut max_y = buffer.height as i64;
    for placed in layout.glyphs.iter().filter(|g| g.alternate == alternate) {
        if let Some(outline) = font.outline_glyph(placed.glyph.clone()) {
            let bounds = outline.px_bounds();
            min_x = min_x.min(placed.x as i64 + bounds.min.x.floor() as i64);
            min_y = min_y.min(placed.y as i64 + bounds.min.y.floor() as i64);
            max_x = max_x.max(placed.x as i64 + bounds.max.x.ceil() as i64);
            max_y = max_y.max(placed.y as i64 + bounds.max.y.ceil() as i64);
        }
    }
    let left = -min_x;
    let top = -min_y;
    let right = max_x - buffer.width as i64;
    let bottom = max_y - buffer.height as i64;
    let width = max_x - min_x;
    let height = max_y - min_y;
    if oversized_buffer(width, height) {
        return Err("Text field is too large".into());
    }
    for placed in &mut layout.glyphs {
        placed.x = placed.x.saturating_add(left as i32);
        placed.y = placed.y.saturating_add(top as i32);
    }
    buffer.width = width as u32;
    buffer.height = height as u32;
    let (dx, dy) = match buffer.orientation {
        FieldOrientation::Normal => (-left, -top),
        FieldOrientation::Rotated90 => (-bottom, -left),
        FieldOrientation::Rotated180 => (-right, -bottom),
        FieldOrientation::Rotated270 => (-top, -right),
    };
    buffer.x = buffer.x.saturating_add(dx as i32);
    buffer.y = buffer.y.saturating_add(dy as i32);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
/// Draw `text` replicating imageproc's `draw_text_mut` layout, with the calibrated
/// vertical offset applied to the pen before glyphs snap to the pixel grid, the
/// font-0 per-character advance corrections folded into the pen advance, and the
/// bitmap-font advance multiplier applied to the substitute's cell advance.
///
/// The font-0 corrections are calibrated for the scalable font 0 and applied only
/// when `m.f0` is set; the bitmap advance multiplier only rescales the pen (glyph
/// rasterization keeps the substitute's own shape width).
///
/// The layout quirks here are deliberate copies of imageproc's `layout_glyphs`
/// (advance added before kerning, kern arguments in `(current, prev)` order, kerning
/// only applied for glyphs that outline), so for a plain `SubstMetrics` this renders
/// exactly what the upstream helper renders.
pub(super) fn draw_text_snapped(
    glyphs: &mut Vec<PlacedGlyph>,
    color: Rgba<u8>,
    x: i32,
    y: i32,
    scale: PxScale,
    font: &FontRef,
    text: &str,
    m: SubstMetrics,
) {
    use ab_glyph::{Font, GlyphId, ScaleFont};

    let yoff = m.y_offset(scale);
    let scaled = font.as_scaled(scale);
    let width_ratio = m.width_ratio(scale);

    let mut w = 0.0f32;
    let mut prev: Option<GlyphId> = None;

    for (index, c) in text.chars().enumerate() {
        if index > 0 {
            w += m.character_spacing;
        }
        let glyph_id = m.glyph_id(font, c);
        if glyph_id == ab_glyph::GlyphId(0) {
            // Blank like Labelary: no glyph is drawn and no kerning applies on
            // either side (imageproc only kerns outlined glyphs), but the pen
            // still advances — see `missing_glyph_advance`.
            w += missing_glyph_advance(font, m, scale, width_ratio);
            prev = None;
            continue;
        }
        let (draw_scale, draw_dx, draw_dy, draw_id) =
            outline_placement(font, glyph_id, c, m, scale, width_ratio);
        let glyph = draw_id.with_scale_and_position(
            draw_scale,
            ab_glyph::point(w + draw_dx, scaled.ascent() + yoff + draw_dy),
        );
        w += m.advance(c, scaled.h_advance(glyph_id));
        if m.f0 {
            w += crate::tuning::font0_advance_delta(c) as f32 * scale.y * width_ratio;
        }
        glyphs.push(PlacedGlyph {
            alternate: false,
            character: c,
            extracted: None,
            glyph: glyph.clone(),
            x,
            y,
            color,
            dedot: m.dedot_zero && c == '0',
            line_start: false,
            logical_line: 0,
        });
        if font.outline_glyph(glyph).is_some() {
            if let Some(prev_id) = prev {
                w += scaled.kern(glyph_id, prev_id);
            }
            prev = Some(glyph_id);
        }
    }
}

#[allow(clippy::too_many_arguments)]
/// Draw text onto `canvas`, rendering ® (and, for font 0, ©) as a top-aligned
/// superscript at REGISTERED_MARK_SCALE.
fn draw_text_with_superscript(
    canvas: &mut Vec<PlacedGlyph>,
    font: &FontRef,
    scale: PxScale,
    color: Rgba<u8>,
    x: f32,
    y: f32,
    text: &str,
    m: SubstMetrics,
) {
    if !text.chars().any(|c| is_superscript_mark(c, m.f0)) {
        draw_text_snapped(canvas, color, x as i32, y as i32, scale, font, text, m);
        return;
    }
    let super_scale = PxScale {
        x: scale.x * REGISTERED_MARK_SCALE,
        y: scale.y * REGISTERED_MARK_SCALE,
    };
    let mut cx = x;
    let mut segments = 0usize;
    for (seg, mark) in superscript_segments(text, m.f0) {
        if !seg.is_empty() {
            if segments > 0 {
                cx += m.character_spacing;
            }
            draw_text_snapped(canvas, color, cx as i32, y as i32, scale, font, seg, m);
            cx += measure_text_width(seg, font, scale, m);
            segments += 1;
        }
        if let Some(mark) = mark {
            if segments > 0 {
                cx += m.character_spacing;
            }
            let mark_str = mark.to_string();
            draw_text_snapped(
                canvas,
                color,
                cx as i32,
                y as i32,
                super_scale,
                font,
                &mark_str,
                m,
            );
            cx += measure_text_width(&mark_str, font, super_scale, m);
            segments += 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_block(
    canvas: &mut Vec<PlacedGlyph>,
    font: &FontRef,
    scale: PxScale,
    line_y_phase: f32,
    color: Rgba<u8>,
    x: f32,
    y: f32,
    block: &crate::elements::field_block::FieldBlock,
    text: &str,
    lines: &[WrappedLine],
    m: SubstMetrics,
    line_height_factor: f32,
    pen_x_pad: i32,
) {
    let font_size = scale.y;
    let raw_line_height = font_size * line_height_factor + block.line_spacing as f32;
    // Bitmap fonts divide the cap-scaled em back down to the cell height, which
    // lands a float epsilon off an integer pitch; treat that as integral.
    let integral_pitch = (raw_line_height - raw_line_height.round()).abs() < 1e-3;
    let line_height = if integral_pitch {
        raw_line_height.round()
    } else {
        raw_line_height
    };

    let mut cy = y;
    let max_lines = block.max_lines.max(1) as usize;
    // A fractional line pitch (font 1's calibrated 0.7625 factor) accumulates
    // sub-pixel drift on wrapped lines; round those line tops. The first line
    // keeps the raw (truncating) pen — its anchor is already probe-calibrated
    // via bitmap_y_shift, and rounding it shifts single-line fields by 1px.
    let snap_y = |v: f32, first: bool| {
        if first || line_height_factor == 1.0 || integral_pitch {
            v
        } else {
            // Buffered normal fields subtract their integer page origin.
            // Retain its fractional phase when snapping later line tops.
            (v + line_y_phase).round()
        }
    };
    for (i, line) in lines.iter().take(block.line_limit()).enumerate() {
        let slot = i.min(max_lines - 1);
        let first_glyph = canvas.len();
        let first = slot == 0;
        let lx = match block.alignment {
            crate::elements::text_alignment::TextAlignment::Center
            | crate::elements::text_alignment::TextAlignment::Right => {
                let lw = block_alignment_width(line, text, font, scale, m, block);
                x + block.line_offset(i, lw)
            }
            // Justified (J): every line except the block's last is stretched to
            // the full block width by distributing the slack across the word
            // gaps; the last line stays left-aligned (ZPL ^FB d=J semantics).
            crate::elements::text_alignment::TextAlignment::Justified
                if i + 1 < lines.len().min(max_lines) =>
            {
                draw_justified_line(
                    canvas,
                    font,
                    scale,
                    color,
                    x + block.line_offset(i, 0.0),
                    snap_y(cy, first),
                    &line.text,
                    m,
                    block.wrap_width(i),
                    pen_x_pad,
                );
                for glyph in &mut canvas[first_glyph..] {
                    glyph.logical_line = i;
                }
                if let Some(glyph) = canvas.get_mut(first_glyph) {
                    glyph.line_start = i > 0;
                }
                if i + 1 < max_lines {
                    cy += line_height;
                }
                continue;
            }
            _ => x + block.line_offset(i, 0.0),
        };
        // The rotated-buffer caller passes its left margin as `pen_x_pad`
        // rather than in `x`: the per-line pen must be SNAPPED first and the
        // integer pad added afterwards, or `as i32` truncation of a
        // negative pen that crosses zero inside the padded value shifts one
        // line relative to the others instead of translating them all.
        let pen_x = if pen_x_pad == 0 {
            lx
        } else {
            lx.trunc() + pen_x_pad as f32
        };
        draw_text_with_superscript(
            canvas,
            font,
            scale,
            color,
            pen_x,
            snap_y(cy, first),
            &line.text,
            m,
        );
        for glyph in &mut canvas[first_glyph..] {
            glyph.logical_line = i;
        }
        if let Some(glyph) = canvas.get_mut(first_glyph) {
            glyph.line_start = i > 0;
        }
        if i + 1 < max_lines {
            cy += line_height;
        }
    }
}

#[allow(clippy::too_many_arguments)]
/// Draw one ^FB justified line: words at their natural advances with the
/// block's leftover width distributed evenly across the inter-word gaps.
fn draw_justified_line(
    canvas: &mut Vec<PlacedGlyph>,
    font: &FontRef,
    scale: PxScale,
    color: Rgba<u8>,
    x: f32,
    y: f32,
    line: &str,
    m: SubstMetrics,
    max_width: f32,
    pen_x_pad: i32,
) {
    let words: Vec<&str> = line.split(' ').collect();
    if words.len() < 2 {
        draw_text_with_superscript(
            canvas,
            font,
            scale,
            color,
            x.round() + pen_x_pad as f32,
            y,
            line,
            m,
        );
        return;
    }
    // Superscript-aware draw and measurement, matching every other text path:
    // a ® inside a justified word must render at REGISTERED_MARK_SCALE and its
    // width must not distort the distributed slack.
    let lw = measure_text_width_with_superscript(line, font, scale, m);
    let space_w = measure_text_width_with_superscript(" ", font, scale, m);
    let extra = (max_width - lw) / (words.len() - 1) as f32;
    let mut cx = x;
    for (k, word) in words.iter().enumerate() {
        // Keep the logical word separator even though its advance is set by
        // justification. A space has no ink and leaves legacy pixels unchanged.
        let word_with_space = if k + 1 < words.len() {
            format!("{word} ")
        } else {
            (*word).to_owned()
        };
        // round() commutes with integer shifts, so adding the rotated
        // buffer's pad here stays a pure translation (and matches the
        // normal-path word snapping).
        draw_text_with_superscript(
            canvas,
            font,
            scale,
            color,
            cx.round() + pen_x_pad as f32,
            y,
            &word_with_space,
            m,
        );
        cx += measure_text_width_with_superscript(word, font, scale, m);
        if k + 1 < words.len() {
            cx += space_w + extra + 2.0 * m.character_spacing;
        }
    }
}

/// Keep the left edge inside the coverage raster. At an integral bearing,
/// computing the pixel bounds and then subtracting the origin can round in
/// opposite directions. A slightly negative first edge gets skipped on row
/// zero, leaving an unbalanced winding count in all subsequent rows.
pub(super) fn raster_outline(
    font: &FontRef,
    placed: &PlacedGlyph,
) -> Option<ab_glyph::OutlinedGlyph> {
    let mut outline = glyphs::outline(font, placed)?;
    let glyph = &placed.glyph;
    let scale = font.as_scaled(glyph.scale).scale_factor();
    let bounds = outline.px_bounds(scale, glyph.position);
    let offset = glyph.position.x - bounds.min.x;
    if outline.bounds.min.x * scale.horizontal + offset < 0.0 {
        // Pad the raster only. Leave the outline, pen and advances unchanged.
        outline.bounds.min.x -= 1.0 / scale.horizontal;
    }
    Some(ab_glyph::OutlinedGlyph::new(glyph.clone(), outline, scale))
}

fn blit_glyph(
    canvas: &mut RgbaImage,
    color: Rgba<u8>,
    g: &ab_glyph::OutlinedGlyph,
    x: i32,
    y: i32,
) {
    use image::Pixel;
    let (cw, ch) = (canvas.width() as i32, canvas.height() as i32);
    visit_glyph(g, x, y, color[3], |px, py, a| {
        if (0..i64::from(cw)).contains(&px) && (0..i64::from(ch)).contains(&py) {
            let mut pixel = *canvas.get_pixel(px as u32, py as u32);
            let src = Rgba([color[0], color[1], color[2], a]);
            pixel.blend(&src);
            canvas.put_pixel(px as u32, py as u32, pixel);
        }
    });
}

/// Walk exactly the same calibrated coverage for preflight and painting,
/// including the punched-out zero and before the destination page clips it.
pub(super) fn visit_glyph(
    g: &ab_glyph::OutlinedGlyph,
    x: i32,
    y: i32,
    alpha: u8,
    mut visit: impl FnMut(i64, i64, u8),
) {
    let bb = g.px_bounds();
    let x_shift = i64::from(x) + bb.min.x.round() as i64;
    let y_shift = i64::from(y) + bb.min.y.round() as i64;
    g.draw(|gx, gy, gv| {
        let px = i64::from(gx) + x_shift;
        let py = i64::from(gy) + y_shift;
        let gv = gv.clamp(0.0, 1.0);
        // imageproc's Clamp<f32> for u8 truncates rather than rounds;
        // match it exactly so a zero offset is bit-identical to upstream.
        let a = alpha as f32 * gv;
        let a = if a < 255.0 {
            if a > 0.0 {
                a as u8
            } else {
                0
            }
        } else {
            255
        };
        visit(px, py, a);
    });
}

//! Glyph layout for supplied typefaces, fallback faces and complex scripts.
use super::text_layout::ResidentMetrics;
use super::text_layout::{
    align_directed, directed_buffer, expand_buffer_to_ink, update_directed_position, FieldLayout,
    LayoutFont, PlacedGlyph, TextBuffer, TextLayout,
};
use super::*;
use crate::elements::font::FontResources;
use crate::text::{resolver::FontResolver, script};
use unicode_segmentation::UnicodeSegmentation;

struct Run {
    face: usize,
    start: usize,
    // Logical byte offset and visual cluster index for each glyph.
    glyphs: Vec<(usize, usize, PlacedGlyph)>,
}
struct Cluster {
    start: f32,
    whitespace: bool,
}

struct Line {
    missing: Option<String>,
    runs: Vec<Run>,
    clusters: Vec<Cluster>,
    width: f32,
}
impl Line {
    /// Distribute unused width across the gaps between words in visual order.
    /// Painted glyphs and pen positions share the same offsets, including
    /// when several shaping or fallback runs contribute to a line.
    fn justify(&mut self, width: f32, spacing: f32) {
        let mut gaps = 0usize;
        let mut seen_word = false;
        let mut in_gap = false;
        let gaps_before: Vec<_> = self
            .clusters
            .iter()
            .map(|c| {
                if c.whitespace {
                    in_gap = seen_word;
                } else {
                    gaps += usize::from(in_gap);
                    seen_word = true;
                    in_gap = false;
                }
                gaps
            })
            .collect();
        if gaps == 0 {
            return;
        }
        // The pen includes the trailing inter-character gap. Align the end
        // of the last word with the block edge.
        let extra = (width + spacing - self.width) / gaps as f32;
        for (c, n) in self.clusters.iter_mut().zip(&gaps_before) {
            c.start += *n as f32 * extra;
        }
        for run in &mut self.runs {
            for (_, cluster, glyph) in &mut run.glyphs {
                glyph.glyph.position.x += gaps_before[*cluster] as f32 * extra;
            }
        }
        self.width = width + spacing;
    }
}
struct Faces<'a> {
    options: &'a crate::TextOptions,
    shapers: Vec<rustybuzz::Face<'a>>,
    fonts: Vec<FontRef<'a>>,
    scales: Vec<PxScale>,
    resident: Vec<Option<ResidentMetrics>>,
    family_baseline: Option<f32>,
    native_family_runs: bool,
    resources: &'a FontResources,
    spacing: f32,
}

impl Faces<'_> {
    fn choose(&self, cluster: &str) -> Option<usize> {
        FontResolver::select(
            cluster,
            self.fonts.len(),
            self.options.is_unicode() || self.resources.family.is_some(),
            |index, c| {
                let font = &self.fonts[index];
                self.resident[index]
                    .map_or_else(|| font.glyph_id(c), |m| m.subst.glyph_id(font, m.letter(c)))
                    .0
                    != 0
            },
        )
    }
    fn line(&self, text: &str) -> Line {
        let mut line = Line {
            missing: None,
            runs: Vec::new(),
            clusters: Vec::new(),
            width: 0.0,
        };
        if text.is_empty() {
            return line;
        }
        let properties = &self.resources.properties;
        let bidi = unicode_bidi::BidiInfo::new(text, None);
        let ranges = if properties.bidirectional {
            let paragraph = &bidi.paragraphs[0];
            bidi.visual_runs(paragraph, paragraph.range.clone()).1
        } else {
            std::iter::once(0..text.len()).collect()
        };
        for range in ranges {
            let rtl = properties.bidirectional && bidi.levels[range.start].is_rtl();
            let mut groups = Vec::new();
            for (i, cluster) in text[range.clone()].grapheme_indices(true) {
                let font = self.choose(cluster).unwrap_or_else(|| {
                    if self.options.is_strict() && line.missing.is_none() {
                        line.missing = Some(cluster.into());
                    }
                    0
                });
                script::append(&mut groups, font, range.start + i, cluster);
            }
            if rtl {
                groups.reverse()
            }
            for script::TextRun { face, span, .. } in groups {
                let value = &text[span.clone()];
                let font = &self.fonts[face];
                let scale = self.scales[face];
                let scaled = font.as_scaled(scale);
                let mut run = Run {
                    face,
                    start: span.start,
                    glyphs: Vec::new(),
                };
                let mut last_cluster = None;
                let mut emit =
                    |start: usize, gid: u16, dx: f32, dy: f32, advance: f32, actual: &str| {
                        if last_cluster != Some(start) {
                            if !line.clusters.is_empty() {
                                line.width += self.spacing;
                            }
                            line.clusters.push(Cluster {
                                start: line.width,
                                whitespace: actual.chars().all(char::is_whitespace),
                            });
                            last_cluster = Some(start);
                        }
                        let ch = actual.chars().next().unwrap_or(' ');
                        let mut glyph = ab_glyph::GlyphId(gid).with_scale_and_position(
                            scale,
                            ab_glyph::point(
                                line.width + dx,
                                self.family_baseline.unwrap_or_else(|| scaled.ascent()) - dy,
                            ),
                        );
                        let resident = self.resident[face];
                        let advance = resident
                            .map_or(advance, |m| m.calibrate(font, &mut glyph, ch, advance));
                        if glyph.id.0 != 0 || properties.show_missing {
                            run.glyphs.push((
                                start,
                                line.clusters.len() - 1,
                                PlacedGlyph {
                                    alternate: false,
                                    character: ch,
                                    extracted: Some(actual.to_owned()),
                                    glyph,
                                    x: 0,
                                    y: 0,
                                    color: Rgba([0, 0, 0, 255]),
                                    dedot: resident
                                        .is_some_and(|m| m.subst.dedot_zero && ch == '0'),
                                    line_start: false,
                                    logical_line: 0,
                                },
                            ));
                        }
                        line.width += advance;
                    };
                if properties.shape || properties.open_type {
                    if let Some(hb) = self.shapers.get(face) {
                        let mut buffer = rustybuzz::UnicodeBuffer::new();
                        if self.resident[face].is_some_and(|m| m.face.uppercases_input()) {
                            buffer.push_str(&value.to_ascii_uppercase());
                        } else {
                            buffer.push_str(value);
                        }
                        buffer.set_direction(if rtl {
                            rustybuzz::Direction::RightToLeft
                        } else {
                            rustybuzz::Direction::LeftToRight
                        });
                        if let Some(lang) = self.options.locale().and_then(|tag| tag.parse().ok()) {
                            buffer.set_language(lang);
                        }
                        buffer.guess_segment_properties();
                        let features = if properties.open_type {
                            Vec::new()
                        } else {
                            ["kern=0", "liga=0", "clig=0"]
                                .into_iter()
                                .filter_map(|s| s.parse().ok())
                                .collect()
                        };
                        let shaped = rustybuzz::shape(hb, &features, buffer);
                        let mut boundaries: Vec<_> = shaped
                            .glyph_infos()
                            .iter()
                            .map(|i| i.cluster as usize)
                            .collect();
                        boundaries.push(value.len());
                        boundaries.sort_unstable();
                        boundaries.dedup();
                        let mut previous = None;
                        for (g, p) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                            let i = g.cluster as usize;
                            let j = boundaries.partition_point(|c| *c <= i);
                            let end = boundaries.get(j).copied().unwrap_or(value.len());
                            let actual = if previous == Some(i) {
                                ""
                            } else {
                                &value[i..end]
                            };
                            emit(
                                i,
                                g.glyph_id as u16,
                                p.x_offset as f32 * scaled.h_scale_factor(),
                                p.y_offset as f32 * scaled.v_scale_factor(),
                                p.x_advance as f32 * scaled.h_scale_factor(),
                                actual,
                            );
                            previous = Some(i);
                        }
                    }
                } else {
                    let mut clusters: Vec<_> = value.grapheme_indices(true).collect();
                    if rtl {
                        clusters.reverse();
                    }
                    for (start, cluster) in clusters {
                        for (i, ch) in cluster.char_indices() {
                            let id =
                                font.glyph_id(self.resident[face].map_or(ch, |m| m.letter(ch)));
                            emit(
                                start,
                                id.0,
                                0.0,
                                0.0,
                                scaled.h_advance(id),
                                &cluster[i..i + ch.len_utf8()],
                            );
                        }
                    }
                }
                // Native PDF runs advance left to right on the page. The
                // shaper already emitted RTL clusters in that visual order.
                // Sorting those by byte offset reverses Arabic in PDFium.
                // Directed blocks still use logical order and ActualText.
                if !rtl || !self.native_family_runs {
                    run.glyphs.sort_by_key(|g| g.0);
                }
                line.runs.push(run);
            }
        }
        if !line.clusters.is_empty() {
            line.width += self.spacing;
        }
        line.runs.sort_by_key(|r| r.start);
        line
    }

    fn wrap<'a>(
        &self,
        text: &'a str,
        block: &crate::elements::field_block::FieldBlock,
    ) -> Vec<&'a str> {
        let mut lines = Vec::new();
        if block.alignment_only() {
            return vec![text];
        }
        let limit = |i| block.wrap_width(i).max(1.);
        for para in text.split('\n') {
            let para = if block.overwrite_last_line {
                para.trim_start_matches(' ')
            } else {
                para
            };
            let mut start = 0;
            let mut width = 0.0;
            for (at, word) in para.split_word_bound_indices() {
                let measured = self.line(word).width;
                if width + measured > limit(lines.len()) && at > start && !word.trim().is_empty() {
                    lines.push(para[start..at].trim_end());
                    start = at;
                    width = 0.0;
                }
                if measured > limit(lines.len()) && block.wrap_long_words && !word.trim().is_empty()
                {
                    for (offset, g) in word.grapheme_indices(true) {
                        let w = self.line(g).width;
                        if width + w > limit(lines.len()) && at + offset > start {
                            lines.push(&para[start..at + offset]);
                            start = at + offset;
                            width = 0.0;
                        }
                        width += w;
                    }
                } else {
                    width += measured;
                }
            }
            lines.push(para[start..].trim_end());
        }
        lines
    }
}

pub(super) fn layout(
    text: &TextField,
    state: &mut DrawerState,
    resources: &FontResources,
    options: &crate::TextOptions,
) -> Result<FieldLayout, LabelizeError> {
    let assets = FontResolver::sources(text, resources, options)?;
    let fonts = assets
        .iter()
        .map(|a| FontRef::try_from_slice(a.ttf_data()).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(LabelizeError::Render)?;
    let h = text.font.height.max(1.0) as f32;
    let family = resources.family;
    let family_baseline = family.map(|request| (h * request.baseline_ratio).round());
    let mut w = text.font.width.max(1.0) as f32;
    if let Some((cw, ch)) = resources.native_cell {
        w *= f32::from(ch) / f32::from(cw)
    }
    let resident: Vec<_> = assets
        .iter()
        .zip(&fonts)
        .map(|(asset, font)| match asset {
            LayoutFont::Resident(face) => Some(ResidentMetrics::new(text, *face, font)),
            LayoutFont::Supplied(_) => None,
        })
        .collect();
    let scales = fonts
        .iter()
        .zip(&resident)
        .enumerate()
        .map(|(index, (font, calibration))| {
            calibration.map_or_else(
                || {
                    let factor = font.height_unscaled()
                        / font.units_per_em().unwrap_or(font.height_unscaled());
                    PxScale {
                        // General fallback uses one full em. An explicitly
                        // selected family retains the requested cell width,
                        // even when several regional faces supply glyphs.
                        x: if index > resources.fallbacks.len() && family.is_none() {
                            h
                        } else {
                            w
                        } * factor,
                        y: h * factor,
                    }
                },
                |m| m.scale,
            )
        })
        .collect();
    let faces = Faces {
        options,
        shapers: if resources.properties.shape || resources.properties.open_type {
            assets
                .iter()
                .map(|a| {
                    rustybuzz::Face::from_slice(a.ttf_data(), 0)
                        .ok_or_else(|| "Could not load font shaping tables".to_string())
                })
                .collect::<Result<_, _>>()
                .map_err(LabelizeError::Render)?
        } else {
            Vec::new()
        },
        fonts,
        scales,
        resident,
        family_baseline,
        native_family_runs: family.is_some() && text.flow.direction == TextDirection::Horizontal,
        resources,
        spacing: text.flow.character_spacing as f32,
    };
    let block = text.block.as_ref();
    let direction = text.flow.direction;
    let directed_field = block.is_none() && direction != TextDirection::Horizontal;
    // Shape the original graphemes within each selected line so marks
    // stay with their base, even at a reverse soft wrap.
    let reversed = (block.is_some() && direction == TextDirection::Reverse)
        .then(|| reverse_paragraphs(&text.text));
    let source = reversed.as_deref().unwrap_or(&text.text);
    let lines = if let Some(b) = block {
        faces.wrap(source, b)
    } else {
        source.split('\n').collect()
    };
    let limit = block.map_or(usize::MAX, |b| b.line_limit());
    let wrapped_rows = lines.len();
    let retained = wrapped_rows.min(limit);
    let bounded = block.is_some_and(|b| b.wrap_long_words && !b.overwrite_last_line);
    let shaped: Vec<_> = lines
        .iter()
        .copied()
        .take(limit)
        .map(|line| {
            if reversed.is_some() {
                faces.line(&line.graphemes(true).rev().collect::<String>())
            } else {
                faces.line(line)
            }
        })
        .collect();
    // Native cell spacing at a fallback face boundary can make PDF readers
    // insert a word break inside a mixed-script word.
    let resident_switch = (text.font.face == FontFace::ResidentBitmap
        || text.font.advance_mult != 1.)
        && shaped.iter().flat_map(|l| &l.runs).any(|r| r.face != 0);
    let logical_text = (cfg!(feature = "vector")
        && (reversed.is_some() || (bounded && retained > 1) || resident_switch))
        .then(|| {
            if lines.len() <= limit {
                return text.text.clone();
            }
            let end = source_range(source, lines[limit - 1]).end;
            if reversed.is_some() {
                reverse_paragraphs(&source[..end])
            } else {
                source[..end].to_owned()
            }
        });
    let tails: Vec<_> = lines
        .iter()
        .take(limit)
        .map(|s| &source[source_range(source, s).end..])
        .collect();
    let mut lines = shaped;
    // Wrapping measures discarded text too. Only retained lines can fail
    // strict rendering or change how the PDF writer emits mixed font runs.
    if let Some(cluster) = lines.iter().find_map(|line| line.missing.as_deref()) {
        return Err(FontResolver::missing(options, cluster));
    }
    #[cfg(feature = "vector")]
    let prefer_native_runs = faces.native_family_runs
        || (options.is_unicode() && lines.iter().flat_map(|l| &l.runs).any(|r| r.face != 0));
    let width = block.map_or_else(
        || lines.iter().map(|l| l.width).fold(0.0, f32::max),
        |b| b.max_width.max(1) as f32,
    );
    let natural_height = faces.resident[0].map_or(h, |m| m.scale.y * m.line_height_factor);
    let pitch = text.flow.line_height.map_or(natural_height, |h| h as f32)
        + block.map_or(0, |b| b.line_spacing) as f32;
    let slots = block
        .map_or(lines.len(), |b| {
            lines.len().min(b.max_lines.max(1) as usize)
        })
        .max(1);
    let height = h + (slots - 1) as f32 * pitch;
    let ascent = f64::from(family_baseline.unwrap_or_else(|| {
        faces.resident[0].map_or_else(
            || faces.fonts[0].as_scaled(faces.scales[0]).ascent(),
            |m| m.ascent,
        )
    }));
    let rotated = text.font.orientation != FieldOrientation::Normal;
    let cells = lines
        .iter()
        .map(|line| line.clusters.len())
        .max()
        .unwrap_or(0);
    let (x, y) = if directed_field {
        let (x, y) = state.get_text_position(text);
        (
            x,
            if text.position.calculate_from_bottom {
                y - ascent
            } else {
                y
            },
        )
    } else {
        get_text_top_left_pos(text, width.into(), h.into(), ascent, state, pitch.into())
    };
    let buffer = if directed_field {
        directed_buffer(text, state, cells, ascent)
    } else {
        let height = height.ceil().max(1.0) as u32;
        let (x, y) = match text.font.orientation {
            FieldOrientation::Rotated90 => (x - f64::from(height), y),
            FieldOrientation::Rotated180 => (x, y - f64::from(height)),
            _ => (x, y),
        };
        rotated.then(|| TextBuffer {
            width: width.ceil().max(1.0) as u32,
            height,
            orientation: text.font.orientation,
            x: x as i32,
            y: y as i32,
        })
    };
    if directed_field {
        update_directed_position(text, state, width.into(), cells);
    } else {
        state.update_automatic_text_position(text, f64::from(width));
    }
    let mut out = Vec::new();
    let mut space = None;
    for (n, line) in lines.iter_mut().enumerate() {
        let left = block.map_or(0., |b| {
            if n + 1 < slots
                && b.alignment == crate::elements::text_alignment::TextAlignment::Justified
            {
                line.justify(b.wrap_width(n), faces.spacing);
            }
            // A full-width Unicode fallback wraps at character boundaries.
            // Do not invent a final space in the unrelated primary font.
            // Explicit separators still participate in the normal alignment.
            let square_end = family.is_none()
                && options.is_unicode()
                && tails[n].is_empty()
                && line.runs.last().is_some_and(|r| {
                    faces.resident[r.face].is_some_and(|m| m.face == FontFace::BitmapSquare)
                });
            let advance = if b.overwrite_last_line && b.wrap_long_words && !square_end {
                aligned_advance(
                    b,
                    line.width,
                    *space.get_or_insert_with(|| faces.line(" ").width),
                    tails[n],
                )
            } else {
                line.width
            };
            let offset = b.line_offset(n, advance);
            if direction == TextDirection::Reverse {
                let gap = *space.get_or_insert_with(|| faces.line(" ").width);
                -offset - wrapped_spaces(tails[n]) as f32 * gap
            } else {
                offset
            }
        });
        for run in &mut line.runs {
            let mut glyphs = Vec::new();
            for (_, cluster, mut g) in run.glyphs.drain(..) {
                let start = line.clusters[cluster].start;
                match direction {
                    TextDirection::Horizontal => {}
                    TextDirection::Reverse => {
                        let end = line
                            .clusters
                            .get(cluster + 1)
                            .map_or(line.width, |cluster| cluster.start);
                        let origin = if directed_field {
                            text.flow.origin_width as f32
                        } else {
                            0.0
                        };
                        g.glyph.position.x += origin - end - start;
                    }
                    TextDirection::Vertical => {
                        g.glyph.position.x -= start;
                        if directed_field {
                            g.glyph.position.y += cluster as f32 * text.vertical_pitch() as f32;
                        }
                    }
                }
                g.x = if rotated { 0 } else { x as i32 };
                let shift = faces.resident[run.face].map_or(0.0, |m| m.bitmap_y_shift);
                g.y = ((if rotated { 0.0 } else { y }) + shift) as i32;
                g.glyph.position.x += left;
                g.glyph.position.y += n.min(slots - 1) as f32 * pitch;
                g.line_start = glyphs.is_empty();
                g.logical_line = n;
                glyphs.push(g);
            }
            if !glyphs.is_empty() {
                let mut layout = TextLayout {
                    fonts: super::text_layout::PaintFonts::new(assets[run.face].clone()),
                    glyphs,
                    buffer: buffer.clone(),
                };
                expand_buffer_to_ink(&mut layout, &faces.fonts[run.face])
                    .map_err(LabelizeError::Render)?;
                if directed_field {
                    align_directed(text, &mut layout, width.into());
                }
                out.push(layout);
            }
        }
    }
    Ok(FieldLayout {
        wrapped_rows,
        backing: None,
        #[cfg(feature = "vector")]
        prefer_native_runs,
        runs: out,
        logical_text,
    })
}

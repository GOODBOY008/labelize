//! Direct CID subsets for single pages with individually positioned font 0
//! text. More general scenes go through krilla. Both use the same printer
//! geometry, TrueType subsetter and PDF writer.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, TextRenderingMode, UnicodeCmap};
use pdf_writer::{
    Content, Filter, Finish, Name, Pdf, Rect as PdfRect, Ref, Settings, Str, TextStr,
};
use rustybuzz::ttf_parser::{name_id, Face, GlyphId as Gid};
use siphasher::sip128::{Hasher128, SipHasher13};
use sirocco::{
    deflate::{compress_bound, Encoder, Flush, Level},
    Format,
};
use std::hash::Hasher;
use subsetter::GlyphRemapper;
use xmp_writer::{RenditionClass, XmpWriter};

const SETTINGS: Settings = Settings { pretty: false };
const IDENTITY: SystemInfo = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

// Each PDF stream is a complete zlib member. Reuse the encoder tables and
// the output allocation across the page's font programs, maps and content.
struct Streams {
    encoder: Encoder,
    buffer: Vec<u8>,
}

impl Streams {
    fn compress(&mut self, data: &[u8]) -> Option<&[u8]> {
        let capacity = compress_bound(Format::Zlib, data.len());
        if self.buffer.len() < capacity {
            self.buffer.resize(capacity, 0);
        }
        let result = self.encoder.compress(data, &mut self.buffer, Flush::Finish);
        result.done.then_some(result.output)
    }

    fn finish_page(mut self, commands: &[u8]) -> Option<Vec<u8>> {
        // Past one DEFLATE window, short match searches make repeated
        // positioned text much larger. Use the document writer's compression
        // setting for long pages and release the font scratch space first.
        if commands.len() > 32 * 1024 {
            drop(self);
            let mut encoder =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            std::io::Write::write_all(&mut encoder, commands).ok()?;
            return encoder.finish().ok();
        }
        let len = self.compress(commands)?.len();
        self.buffer.truncate(len);
        Some(self.buffer)
    }
}

struct Subset {
    bytes: &'static [u8],
    metrics: Face<'static>,
    factor: f32,
    glyphs: GlyphRemapper,
    characters: Vec<char>,
}

impl Subset {
    fn new(bytes: &'static [u8]) -> Option<Self> {
        let metrics = Face::parse(bytes, 0).ok()?;
        let factor = f32::from(metrics.units_per_em()) / f32::from(metrics.height());
        Some(Self {
            bytes,
            metrics,
            factor,
            glyphs: GlyphRemapper::new(),
            characters: Vec::new(),
        })
    }

    // CIDs follow first use. CID zero is always .notdef. Only accept
    // one-to-one mappings, so copy/paste cannot confuse two source strings.
    fn cid(&mut self, g: &text_layout::PlacedGlyph) -> Option<u16> {
        let id = g.glyph.id.0;
        if g.dedot
            || g.extracted.is_some()
            || !(' '..='~').contains(&g.character)
            || id == 0
            || self.metrics.glyph_index(g.character)? != Gid(id)
        {
            return None;
        }
        let cid = self.glyphs.remap(id);
        let index = usize::from(cid) - 1;
        if index == self.characters.len() {
            self.characters.push(g.character);
        }
        (self.characters[index] == g.character).then_some(cid)
    }

    fn write(&self, pdf: &mut Pdf, next: &mut Ref, streams: &mut Streams) -> Option<Ref> {
        let root = next.bump();
        let cid = next.bump();
        let descriptor = next.bump();
        let file = next.bump();
        let map = next.bump();
        let cid_set = next.bump();
        // The source faces are static TrueType. Keep the original programs,
        // hinting and license records. No instancing or outline conversion.
        let data = subsetter::subset(self.bytes, 0, &self.glyphs).ok()?;
        let face = &self.metrics;
        let postscript = face
            .names()
            .into_iter()
            .find(|n| n.name_id == name_id::POST_SCRIPT_NAME && n.is_unicode())?
            .to_string()?;
        // Match krilla's subset tags, including its fixed-width length on
        // 32-bit targets. Only the ordered source glyph IDs enter the tag.
        let mut ids = SipHasher13::new();
        ids.write_u64(u64::from(self.glyphs.num_gids()));
        for id in self.glyphs.remapped_gids() {
            ids.write_u16(id);
        }
        let mut hash = ids.finish128().as_u128();
        let mut prefix = String::with_capacity(6);
        for _ in 0..6 {
            prefix.push((b'A' + (hash % 26) as u8) as char);
            hash /= 26;
        }
        let full_name = format!("{prefix}+{postscript}");
        let name = Name(full_name.as_bytes());
        pdf.type0_font(root)
            .base_font(name)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cid)
            .to_unicode(map);

        let scale = 1000.0 / f32::from(face.units_per_em());
        let em = |x: i16| f32::from(x) * scale;
        let mut font = pdf.cid_font(cid);
        font.subtype(CidFontType::Type2)
            .base_font(name)
            .system_info(IDENTITY)
            .font_descriptor(descriptor)
            .default_width(0.0)
            .cid_to_gid_map_predefined(Name(b"Identity"));
        let widths = self
            .glyphs
            .remapped_gids()
            .map(|id| f32::from(face.glyph_hor_advance(Gid(id)).unwrap_or(0)) * scale);
        font.widths().consecutive(0, widths);
        font.finish();
        // Use the final subset: composite glyphs may bring in components
        // outside the original CID range. Both faces have static outlines,
        // so the glyf headers already contain the required extents.
        let subset = Face::parse(&data, 0).ok()?;
        let count = subset.number_of_glyphs();
        let outlines = subset.tables().glyf?;
        let bbox = (0..count)
            .filter_map(|id| outlines.bbox(Gid(id)))
            .reduce(|mut bounds, other| {
                bounds.x_min = bounds.x_min.min(other.x_min);
                bounds.y_min = bounds.y_min.min(other.y_min);
                bounds.x_max = bounds.x_max.max(other.x_max);
                bounds.y_max = bounds.y_max.max(other.y_max);
                bounds
            })
            .unwrap_or_else(|| subset.global_bounding_box());
        pdf.font_descriptor(descriptor)
            .name(name)
            .flags(FontFlags::SYMBOLIC | FontFlags::SMALL_CAP)
            .bbox(PdfRect::new(
                em(bbox.x_min),
                em(bbox.y_min),
                em(bbox.x_max),
                em(bbox.y_max),
            ))
            .italic_angle(0.)
            .ascent(em(face.typographic_ascender()?))
            .descent(em(face.typographic_descender()?))
            .cap_height(em(face.capital_height()?))
            .stem_v(10.0 + 0.244 * (f32::from(face.weight().to_number()) - 50.0))
            .cid_set(cid_set)
            .font_file2(file);

        // Include component glyphs added by the subsetter. All CIDs are
        // contiguous and the high bit of the first byte represents CID 0.
        let count = usize::from(count);
        let mut mask = vec![0xffu8; count.div_ceil(8)];
        let padding = mask.len() * 8 - count;
        *mask.last_mut()? <<= padding;
        pdf.stream(cid_set, &mask);

        pdf.stream(file, streams.compress(&data)?)
            .filter(Filter::FlateDecode)
            .pair(Name(b"Length1"), i32::try_from(data.len()).ok()?);
        let mut unicode = UnicodeCmap::<u16>::new(Name(b"Custom"), IDENTITY);
        for (code, &ch) in (1u16..).zip(&self.characters) {
            unicode.pair(code, ch);
        }
        pdf.cmap(map, streams.compress(&unicode.finish())?)
            .filter(Filter::FlateDecode);
        Some(root)
    }
}

struct Page {
    content: Content,
    root: Transform,
    transform: Transform,
    subsets: Vec<Subset>,
    mcid: i32,
}

const FONTS: [Name; 2] = [Name(b"f0"), Name(b"f1")];

fn matrix(t: Transform) -> [f32; 6] {
    [t.sx, t.ky, t.kx, t.sy, t.tx, t.ty]
}

impl Page {
    fn path(&mut self, path: &Path) -> Result<(), ()> {
        use tiny_skia::PathSegment;
        for seg in path.segments() {
            match seg {
                PathSegment::MoveTo(p) => self.content.move_to(p.x, p.y),
                PathSegment::LineTo(p) => self.content.line_to(p.x, p.y),
                PathSegment::Close => self.content.close_path(),
                _ => return Err(()),
            };
        }
        Ok(())
    }
}

impl Painter<'_> for Page {
    type Error = ();
    type Saved = (Transform, bool);

    fn fill(&mut self, path: &Path, color: u8, rule: FillRule) -> Result<(), ()> {
        if path.bounds().width() == 0.0 || path.bounds().height() == 0.0 {
            return Ok(());
        }
        let value = f32::from(color) / 255.0;
        self.content
            .save_state()
            .transform(matrix(self.root.pre_concat(self.transform)))
            .set_fill_rgb(value, value, value);
        self.path(path)?;
        match rule {
            FillRule::EvenOdd => self.content.fill_even_odd(),
            FillRule::Winding => self.content.fill_nonzero(),
        }
        .restore_state();
        Ok(())
    }

    fn image(&mut self, _: &RgbaImage, _: f32, _: f32) -> Result<(), ()> {
        Err(())
    }

    fn push(&mut self, t: Transform, clip: Option<Rect>) -> Result<Self::Saved, ()> {
        let saved = (self.transform, clip.is_some());
        self.transform = self.transform.pre_concat(t);
        if let Some(bounds) = clip {
            let clip = PathBuilder::from_rect(bounds)
                .transform(self.root.pre_concat(self.transform))
                .ok_or(())?;
            self.content.save_state();
            self.path(&clip)?;
            self.content.clip_nonzero().end_path();
        }
        Ok(saved)
    }

    fn pop(&mut self, (previous, clipped): Self::Saved) {
        if clipped {
            self.content.restore_state();
        }
        self.transform = previous;
    }

    fn begin_span(&mut self, text: &str) {
        self.content
            .begin_marked_content_with_properties(Name(b"Span"))
            .properties()
            .identify(self.mcid)
            .actual_text(TextStr(text));
        self.mcid += 1;
    }

    fn end_span(&mut self) {
        self.content.end_marked_content();
    }

    fn run(
        &mut self,
        face: &text_layout::LayoutFont,
        glyphs: &[text_layout::PlacedGlyph],
        native: bool,
    ) -> Result<(), ()> {
        if native {
            return Err(());
        }
        let bytes = match face {
            text_layout::LayoutFont::Resident(FontFace::CondensedBold) => {
                crate::assets::FONT_ZERO_SUBSTITUTE
            }
            text_layout::LayoutFont::Supplied(bytes) if Arc::ptr_eq(bytes, &text_layout::FLEX) => {
                crate::assets::FONT_ZERO_LATIN
            }
            _ => return Err(()),
        };
        let index = match self
            .subsets
            .iter()
            .position(|f| std::ptr::eq(f.bytes, bytes))
        {
            Some(i) => i,
            None => {
                self.subsets.push(Subset::new(bytes).ok_or(())?);
                self.subsets.len() - 1
            }
        };
        let name = *FONTS.get(index).ok_or(())?;
        let subset = &mut self.subsets[index];
        for g in glyphs {
            let cid = subset.cid(g).ok_or(())?;
            let sx = g.glyph.scale.x * subset.factor;
            let sy = g.glyph.scale.y * subset.factor;
            if sx <= 0.0 || sy <= 0.0 {
                return Err(());
            }
            let x = (g.x as f32 + g.glyph.position.x) / sx;
            let y = (g.y as f32 + g.glyph.position.y) / sy;
            let t = self.root.pre_concat(self.transform.pre_scale(sx, sy));
            let ink = |i: usize| f32::from(g.color[i]) / 255.0;
            self.content
                .save_state()
                .transform(matrix(t))
                .set_fill_rgb(ink(0), ink(1), ink(2))
                .begin_text()
                .set_text_rendering_mode(TextRenderingMode::Fill)
                .set_font(name, 1.0)
                .set_text_matrix([1.0, 0.0, 0.0, -1.0, x, y])
                .show(Str(&cid.to_be_bytes()))
                .end_text()
                .restore_state();
        }
        Ok(())
    }
}

// The direct writer either handles the entire page or gives it back to
// krilla. Never return a partially written PDF.
pub(super) fn encode(scene: &LabelScene) -> Option<Vec<u8>> {
    if scene.stats.glyphs == 0 || scene.stats.images != 0 {
        return None;
    }
    let w = page_extent(scene.width_mm);
    let h = page_extent(scene.height_mm);
    let scale = (72.0 / (25.4 * scene.dpmm as f64)) as f32;
    let mut writer = Page {
        content: Content::with_settings(SETTINGS),
        root: Transform::from_row(1.0, 0.0, 0.0, -1.0, 0.0, h),
        transform: Transform::from_scale(scale, scale),
        subsets: Vec::with_capacity(2),
        mcid: 0,
    };
    draw_ops(&scene.ops, &mut writer, false, Some(scene.width)).ok()?;

    let mut pdf = Pdf::with_settings_and_capacity(SETTINGS, 16384);
    let mut next = Ref::new(1);
    let catalog = next.bump();
    let pages = next.bump();
    let page = next.bump();
    let contents = next.bump();
    let metadata = next.bump();
    pdf.catalog(catalog).pages(pages).metadata(metadata);
    pdf.pages(pages).kids([page]).count(1);

    // Level 3 keeps font programs compact without searching long match chains.
    let mut streams = Streams {
        encoder: Encoder::new(Format::Zlib, Level::new(3)),
        buffer: Vec::new(),
    };
    let mut fonts = Vec::with_capacity(writer.subsets.len());
    for (name, subset) in FONTS.into_iter().zip(writer.subsets) {
        fonts.push((name, subset.write(&mut pdf, &mut next, &mut streams)?));
    }
    let mut p = pdf.page(page);
    p.parent(pages)
        .media_box(PdfRect::new(0.0, 0.0, w, h))
        .struct_parents(0)
        .contents(contents);
    p.resources().fonts().pairs(fonts);
    p.finish();
    pdf.stream(contents, &streams.finish_page(&writer.content.finish())?)
        .filter(Filter::FlateDecode);

    let id = STANDARD.encode(u128::from(SipHasher13::new().hash(pdf.as_bytes())).to_be_bytes());
    let mut xmp = XmpWriter::new();
    xmp.num_pages(1)
        .format("application/pdf")
        .instance_id(&id)
        .document_id(&id)
        .rendition_class(RenditionClass::Proof)
        .pdf_version("1.7");
    pdf.metadata(metadata, xmp.finish(None).as_bytes());
    pdf.set_file_id((id.as_bytes().to_vec(), id.into_bytes()));
    Some(pdf.finish())
}

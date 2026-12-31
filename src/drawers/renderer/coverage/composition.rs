//! Compare encoder output with the final printer-dot surface. Geometry only
//! selects candidates. Overlap alone is never evidence of damaged modules.
use super::*;
use crate::elements::barcode_symbol::BarcodeKind;
use crate::margins::{MarginInspection, MarginPolicy};

type Rect = [i64; 4];

pub(crate) fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let r = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (r[0] < r[2] && r[1] < r[3]).then_some(r)
}

pub(crate) fn contains([l, t, r, b]: Rect, x: i64, y: i64) -> bool {
    (l..r).contains(&x) && (t..b).contains(&y)
}

pub(crate) fn area([l, t, r, b]: Rect) -> u64 {
    (r - l) as u64 * (b - t) as u64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Damage {
    Symbol,
    QuietZone,
    Caption,
    Uncertain,
}

#[derive(Debug)]
pub(crate) struct Impact {
    pub element: usize,
    pub kind: Damage,
    pub symbology: &'static str,
    pub bounds: Rect,
    pub zone: Rect,
    pub affected: Rect,
    pub count: u64,
    pub other: Option<usize>,
    pub intersection: Option<Rect>,
}

#[derive(Debug, Default)]
pub(crate) struct Proof {
    pub checked: usize,
    pub margins: usize,
    pub impacts: Vec<Impact>,
    pub placements: Vec<Placement>,
}

#[derive(Debug)]
pub(crate) struct Placement {
    pub element: usize,
    pub bounds: [i64; 4],
    pub quiet: Option<[i64; 4]>,
    pub margins: Option<(MarginPolicy, MarginInspection)>,
}

/// Work is bounded across copies as well as within a page. Masks use one
/// bit per dot and are dropped together with the page's proof surface.
pub(crate) struct Work {
    dots: u64,
    comparisons: usize,
    objects: usize,
    pub exhausted: bool,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            dots: 256 * 1024 * 1024,
            comparisons: 1_000_000,
            objects: 100_000,
            exhausted: false,
        }
    }
}

impl Work {
    pub(crate) fn charge(
        &mut self,
        dots: u64,
        comparisons: usize,
        objects: usize,
    ) -> Result<(), LabelizeError> {
        if dots > self.dots || comparisons > self.comparisons || objects > self.objects {
            self.exhausted = true;
            return Err(LabelizeError::Render(
                "Print quality inspection limit exceeded".into(),
            ));
        }
        self.dots -= dots;
        self.comparisons -= comparisons;
        self.objects -= objects;
        Ok(())
    }
}

struct Probe {
    page: Page,
    element: usize,
    symbology: &'static str,
    caption: bool,
    reverse: bool,
    bounds: Rect,
    zone: Rect,
    visible: Rect,
    bits: Vec<u64>,
    light_strokes: Vec<u64>,
}

impl Probe {
    fn index(&self, x: i64, y: i64) -> usize {
        ((y - self.visible[1]) * (self.visible[2] - self.visible[0]) + x - self.visible[0]) as usize
    }
    // Reverse printing flips the background at each individual stroke.
    // Capture that polarity at the original paint step, before later marks.
    fn remember_strokes(&mut self, canvas: &RgbaImage) {
        let page = self.page;
        let [l, _, r, _] = page.physical([0, 0, page.width, page.height]);
        self.light_strokes.resize(self.bits.len(), 0);
        for y in self.visible[1]..self.visible[3] {
            for x in self.visible[0]..self.visible[2] {
                if self.ink(x, y) {
                    let px = if page.inverted ^ page.mirrored {
                        r - x - 1
                    } else {
                        x - l
                    };
                    let py = if page.inverted {
                        page.height - y - 1
                    } else {
                        y
                    };
                    if canvas.get_pixel(px as u32, py as u32)[0] >= 128 {
                        let bit = self.index(x, y);
                        self.light_strokes[bit / 64] |= 1 << (bit % 64);
                    }
                }
            }
        }
    }
    fn ink(&self, x: i64, y: i64) -> bool {
        let index = self.index(x, y);
        (self.bits[index / 64] & (1 << (index % 64))) != 0
    }
}

struct Candidate {
    element: usize,
    at_print: bool,
    bounds: Rect,
    ink: Option<Rect>,
}

#[derive(Clone, Copy)]
pub(super) struct BitmapExtent {
    bounds: Option<Rect>,
    ink: Option<Rect>,
}

pub(crate) struct Review<'a> {
    work: &'a mut Work,
    candidates: Vec<Candidate>,
    probes: Vec<Probe>,
    proof: Proof,
    track_fields: bool,
}

// The shape and pitch come from the actual placed element. Requirements
// belong to the same symbol policy used during encoding and measurement.
fn geometry(item: &LabelElement) -> (MarginPolicy, i64) {
    use crate::margins::*;
    use LabelElement::*;
    let (policy, pitch) = match item {
        Barcode128(b) => (CODE128, b.width),
        Barcode39(b) => (CODE39, b.width),
        Barcode2of5(b) => (ITF, b.width),
        BarcodeEan13(b) => (EAN13, b.width),
        BarcodeEan8(b) => (EAN8, b.width),
        BarcodeUca(b) => (UPCA, b.width),
        BarcodeUcpe(b) => (UPCE, b.width),
        BarcodePdf417(b) => (PDF417, b.barcode.module_width),
        BarcodeQr(b) => (QR, b.barcode.magnification),
        BarcodeDatamatrix(b) => (DATAMATRIX, b.barcode.height),
        BarcodeAztec(_) => (AZTEC, 1),
        Maxicode(_) => (unsupported("maxicode"), 1),
        BarcodeSymbol(b) => (
            match b.symbol.kind {
                BarcodeKind::Aztec { .. } => AZTEC,
                BarcodeKind::MicroPdf417 { .. } => MICRO_PDF417,
                BarcodeKind::Code93
                | BarcodeKind::Code11 { .. }
                | BarcodeKind::Codabar { .. }
                | BarcodeKind::Industrial2of5
                | BarcodeKind::Standard2of5
                | BarcodeKind::Msi { .. }
                | BarcodeKind::Logmars
                | BarcodeKind::Plessey => LINEAR,
                _ => unsupported("symbol"),
            },
            b.symbol.module as i32,
        ),
        _ => unreachable!("only placed symbols have module geometry"),
    };
    (policy, i64::from(pitch.max(1)))
}

impl<'a> Review<'a> {
    pub(crate) fn new(work: &'a mut Work, track_fields: bool) -> Self {
        Self {
            work,
            candidates: Vec::new(),
            probes: Vec::new(),
            proof: Proof::default(),
            track_fields,
        }
    }

    pub(super) fn bitmap(
        &mut self,
        page: Page,
        rows: BitmapRows<'_>,
        pos: &LabelPosition,
        mag: (i32, i32),
        overwrite: bool,
    ) -> Result<BitmapExtent, LabelizeError> {
        let (x, y, w, h, mx, my) = rows.placement(pos, mag, 0, page.height as u32);
        let mut ink = Ink::new(page);
        if rows.row_bytes != 0 {
            self.work.charge(rows.data.len() as u64 * 8, 0, 0)?;
            for (row, data) in rows.data.chunks_exact(rows.row_bytes).enumerate() {
                for (col, byte) in data.iter().enumerate() {
                    let v = if rows.zero_bits_black { !*byte } else { *byte };
                    if v == 0 {
                        continue;
                    }
                    let offset = col as i64 * 8 + i64::from(v.leading_zeros());
                    let len = 8 - v.leading_zeros() - v.trailing_zeros();
                    ink.rect(
                        x + offset * mx,
                        y + row as i64 * my,
                        i64::from(len) * mx,
                        my,
                    );
                }
            }
        }
        let dark = (ink.inside || ink.outside).then_some(ink.bounds);
        let bounds = if overwrite {
            Some([x, y, x + w * mx, y + h * my])
        } else {
            dark
        };
        Ok(BitmapExtent { bounds, ink: dark })
    }

    pub(super) fn text(&mut self, element: usize, ink: &Ink) -> Result<(), LabelizeError> {
        if self.track_fields && (ink.inside || ink.outside) && !ink.uncertain {
            self.work.charge(0, 0, 1)?;
            self.proof.placements.push(Placement {
                element,
                bounds: ink.page.physical(ink.bounds),
                quiet: None,
                margins: None,
            });
        }
        Ok(())
    }

    pub(super) fn extent(
        &mut self,
        element: usize,
        ink: &Ink,
        bitmap: Option<BitmapExtent>,
        at_print: bool,
    ) -> Result<(), LabelizeError> {
        let page = ink.page;
        let regular = (ink.inside || ink.outside).then_some(ink.bounds);
        let painted = bitmap.unwrap_or(BitmapExtent {
            bounds: regular,
            ink: regular,
        });
        let Some(bounds) = painted
            .bounds
            .and_then(|b| intersect(b, [0, 0, page.width, page.height]))
        else {
            return Ok(());
        };
        self.work.charge(0, 0, 1)?;
        self.candidates.push(Candidate {
            element,
            at_print,
            bounds: page.physical(bounds),
            ink: painted.ink.map(|r| page.physical(r)),
        });
        Ok(())
    }

    pub(super) fn symbol(
        &mut self,
        page: Page,
        element: usize,
        item: &LabelElement,
        image: &RgbaImage,
        pos: &LabelPosition,
        rotation: Rotation,
    ) -> Result<(), LabelizeError> {
        self.proof.checked += 1;
        self.place(page, element, item, image, (pos.x, pos.y), Some(rotation))
    }

    pub(super) fn caption(
        &mut self,
        page: Page,
        element: usize,
        item: &LabelElement,
        image: &RgbaImage,
        x: i32,
        y: i32,
    ) -> Result<(), LabelizeError> {
        self.place(page, element, item, image, (x, y), None)
    }

    fn place(
        &mut self,
        page: Page,
        element: usize,
        item: &LabelElement,
        image: &RgbaImage,
        (x, y): (i32, i32),
        rotation: Option<Rotation>,
    ) -> Result<(), LabelizeError> {
        let (policy, pitch) = geometry(item);
        let symbology = policy.symbology;
        let mut margins = policy
            .inspection_modules
            .unwrap_or_default()
            .map(|m| i64::from(m) * pitch);
        let mut pad = i64::from(policy.encoder_modules[0]) * pitch;
        if rotation.is_none() {
            margins = [0; 4];
            pad = 0
        }
        let turn = rotation.unwrap_or(Rotation::Normal);
        let (w, h) = image.dimensions();
        let (width, height) = match turn {
            Rotation::Rotated90 | Rotation::Rotated270 => (h, w),
            _ => (w, h),
        };
        let (x, y) = (i64::from(x), i64::from(y));
        let local = [
            x + pad,
            y + pad,
            x + i64::from(width) - pad,
            y + i64::from(height) - pad,
        ];
        self.work.charge(u64::from(w) * u64::from(h), 0, 1)?;
        if item
            .position()
            .is_some_and(|p| p.transform == FieldTransform::MirrorX)
        {
            match turn {
                Rotation::Rotated90 | Rotation::Rotated270 => margins.swap(1, 3),
                _ => margins.swap(0, 2),
            }
        }
        margins.rotate_right(match turn {
            Rotation::Normal => 0,
            Rotation::Rotated90 => 1,
            Rotation::Rotated180 => 2,
            Rotation::Rotated270 => 3,
        });
        let bounds = page.physical(local);
        let zone = page.physical([
            local[0] - margins[0],
            local[1] - margins[1],
            local[2] + margins[2],
            local[3] + margins[3],
        ]);
        // Printing clips the body before centering it on the paper.
        // Blank paper outside that window still contributes clear space.
        let visible = intersect(local, [0, 0, page.width, page.height]);
        if self.track_fields && rotation.is_some() {
            self.proof.placements.push(Placement {
                element,
                bounds,
                quiet: Some(zone),
                margins: Some((
                    policy,
                    match policy.unchecked_reason {
                        Some(reason) => reason.inspection(),
                        None => MarginInspection::measure(
                            bounds,
                            zone,
                            [0, 0, page.paper, page.height],
                            visible.map(|r| page.physical(r)),
                        ),
                    },
                )),
            });
        }
        let Some(visible) = visible else {
            return Ok(());
        };
        self.proof.margins += usize::from(margins != [0; 4]);
        let mut probe = Probe {
            page,
            light_strokes: Vec::new(),
            element,
            symbology,
            caption: rotation.is_none(),
            reverse: needs_inversion(item),
            bounds,
            zone,
            visible: page.physical(visible),
            bits: vec![0; area(visible).div_ceil(64) as usize],
        };
        for (u, v, p) in image.enumerate_pixels() {
            let threshold = if probe.caption && probe.reverse {
                30
            } else {
                127
            };
            if p[3] < threshold || p[0] >= 128 {
                continue;
            }
            let (dx, dy) = glyphs::rotate_dot(i64::from(u), i64::from(v), w, h, turn);
            let (xx, yy) = (x + dx, y + dy);
            if contains(visible, xx, yy) {
                let [px, py, _, _] = page.physical([xx, yy, xx + 1, yy + 1]);
                let bit = probe.index(px, py);
                probe.bits[bit / 64] |= 1 << (bit % 64);
            }
        }
        self.probes.push(probe);
        Ok(())
    }

    pub(crate) fn finish(
        mut self,
        label: &LabelInfo,
        options: &DrawerOptions,
        text: &crate::TextOptions,
        vector: bool,
        limit: usize,
    ) -> Result<Proof, LabelizeError> {
        let width = canvas_dots(options.label_width_mm, options.dpmm) as i64;
        let height = canvas_dots(options.label_height_mm, options.dpmm) as i64;
        let sheet = [0, 0, width, height];
        let mut frame = None;
        if self.probes.iter().any(|p| p.caption && p.reverse) {
            self.work.charge(area(sheet), 0, 0)?;
            // Both backends use this same compositor for reversed fields.
            // One pass supplies every caption, even on mixed backgrounds.
            let canvas = Renderer::new().compose_canvas(
                label,
                options,
                &mut RenderContext::new(text.clone()),
                None,
                |element, buffer| {
                    let first = self.probes.partition_point(|p| p.element < element);
                    for p in self.probes[first..]
                        .iter_mut()
                        .take_while(|p| p.element == element)
                    {
                        if p.caption && p.reverse {
                            p.remember_strokes(buffer);
                        }
                    }
                },
            )?;
            if !vector {
                frame = Some(canvas.pixels().map(|p| p[0]).collect::<Vec<u8>>());
            }
        }
        self.candidates.sort_unstable_by_key(|c| c.bounds[0]);
        for probe in &self.probes {
            let Some(region) = intersect(probe.zone, sheet) else {
                continue;
            };
            let end = self.candidates.partition_point(|c| c.bounds[0] < region[2]);
            self.work.charge(0, end, 0)?;
            let hits = self.candidates[..end]
                .iter()
                .filter(|c| c.element != probe.element && intersect(c.bounds, region).is_some())
                .collect::<Vec<_>>();
            if hits.is_empty() {
                continue;
            }
            self.work.charge(area(region), 0, 0)?;
            // Never rasterize the exported PDF. Sample the same laid-out
            // scene at printer resolution, independent of browser zoom.
            let pixels = if let Some(ref data) = frame {
                data
            } else {
                self.work.charge(area(sheet), 0, 0)?;
                let dots = surface(label, options, text, vector)?;
                if dots.len() as u64 != area(sheet) {
                    return Err(LabelizeError::Render(
                        "Unexpected composition surface size".into(),
                    ));
                }
                frame.insert(dots)
            };
            // A retail caption occupies transparent dots between guard
            // extensions. Group by the same placed element, never by text.
            let first = self.probes.partition_point(|p| p.element < probe.element);
            let end = self.probes.partition_point(|p| p.element <= probe.element);
            probe.compare(
                &hits,
                &self.probes[first..end],
                region,
                width,
                pixels,
                &mut self.proof.impacts,
            );
            if self.proof.impacts.len() > limit {
                self.work.exhausted = true;
                return Err(LabelizeError::Render("Too many affected symbols".into()));
            }
        }
        Ok(self.proof)
    }
}

fn surface(
    label: &LabelInfo,
    options: &DrawerOptions,
    text: &crate::TextOptions,
    vector: bool,
) -> Result<Vec<u8>, LabelizeError> {
    surface_at_scale(label, options, text, vector, 1.)
}

pub(crate) fn surface_at_scale(
    label: &LabelInfo,
    options: &DrawerOptions,
    text: &crate::TextOptions,
    vector: bool,
    scale: f64,
) -> Result<Vec<u8>, LabelizeError> {
    if !vector && scale != 1. {
        return Err(LabelizeError::Render(
            "Raster output requires unit scale".into(),
        ));
    }
    if vector {
        #[cfg(feature = "vector")]
        {
            let scene = scene::LabelScene::with_text_options(label, options.clone(), text.clone())?;
            return scene::samples(
                &scene,
                scene::ScenePngOptions {
                    scale,
                    antialias: options.antialias,
                },
            );
        }
        #[cfg(not(feature = "vector"))]
        return Err(LabelizeError::Render(
            "Vector inspection is unavailable".into(),
        ));
    }
    let raw =
        Renderer::new().draw_label_canvas(label, options, &mut RenderContext::new(text.clone()))?;
    Ok(raw.pixels().map(|p| p[0]).collect())
}

#[derive(Default)]
pub(crate) struct Difference {
    pub(crate) count: u64,
    pub(crate) bounds: Rect,
}

impl Difference {
    pub(crate) fn add(&mut self, x: i64, y: i64) {
        self.bounds = if self.count == 0 {
            [x, y, x + 1, y + 1]
        } else {
            let [l, t, r, b] = self.bounds;
            [l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)]
        };
        self.count += 1;
    }
}

impl Probe {
    fn compare(
        &self,
        hits: &[&Candidate],
        siblings: &[Probe],
        region: Rect,
        width: i64,
        pixels: &[u8],
        report: &mut Vec<Impact>,
    ) {
        let mut changed = Difference::default();
        let mut unchanged = Difference::default();
        let mut quiet = Difference::default();
        let mut light = Difference::default();
        let mut uncertain = Difference::default();
        for y in region[1]..region[3] {
            for x in region[0]..region[2] {
                let dot = pixels[(y * width + x) as usize];
                let dark = dot < 128;
                // The layout supplied this caption's actual ink. Do not
                // mistake it for another object, including in the margin.
                // A dark guard is always checked even under the caption.
                if !self.caption
                    && siblings.len() > 1
                    && (!contains(self.visible, x, y) || !self.ink(x, y))
                    && siblings
                        .iter()
                        .any(|p| p.caption && contains(p.visible, x, y) && p.ink(x, y))
                {
                    continue;
                }
                if contains(self.visible, x, y) {
                    let expected = self.ink(x, y);
                    // Captions have no fixed light modules. Only missing
                    // letters, never the space between them, count as loss.
                    if self.caption && !expected {
                        continue;
                    }
                    let bit = self.index(x, y);
                    let white = self
                        .light_strokes
                        .get(bit / 64)
                        .is_some_and(|word| word & (1 << (bit % 64)) != 0);
                    if (expected && !white) != dark {
                        changed.add(x, y);
                    } else {
                        unchanged.add(x, y);
                        if !self.caption && (16..240).contains(&dot) {
                            uncertain.add(x, y);
                        }
                    }
                } else if !contains(self.bounds, x, y) {
                    if dark {
                        quiet.add(x, y)
                    } else {
                        light.add(x, y)
                    }
                }
            }
        }
        let add = |diff: &Difference, kind: Damage, out: &mut Vec<Impact>| {
            if diff.count == 0 {
                return;
            }
            let mut origins = hits
                .iter()
                .filter(|c| intersect(c.bounds, diff.bounds) == Some(diff.bounds));
            let candidate = origins.next().filter(|_| origins.next().is_none());
            let region = if kind == Damage::QuietZone {
                self.zone
            } else {
                self.bounds
            };
            let intersection = candidate.and_then(|c| {
                let ink = c
                    .ink
                    .filter(|r| intersect(*r, diff.bounds) == Some(diff.bounds));
                intersect(region, ink.unwrap_or(c.bounds))
            });
            out.push(Impact {
                element: self.element,
                kind,
                symbology: self.symbology,
                bounds: self.bounds,
                zone: self.zone,
                affected: diff.bounds,
                count: diff.count,
                other: candidate.map(|c| c.element),
                intersection,
            });
        };
        if self.caption {
            // Compare only solid strokes that another mark could erase.
            if hits.iter().any(|c| {
                (c.at_print || c.element > self.element)
                    && intersect(c.bounds, changed.bounds).is_some()
            }) {
                add(&changed, Damage::Caption, report);
            }
            return;
        }
        // An entire symbol can be intentionally reversed, either by a
        // region or by painting a reverse field on a uniform black panel.
        // A solid black patch, in contrast, cannot preserve both polarities.
        let reverse = unchanged.count == 0 || (self.reverse && changed.count > unchanged.count);
        let loss = if reverse { &unchanged } else { &changed };
        if loss.count > 0 {
            add(loss, Damage::Symbol, report)
        } else {
            add(&uncertain, Damage::Uncertain, report)
        }
        if !reverse {
            add(&quiet, Damage::QuietZone, report)
        } else if quiet.count > 0 {
            add(&light, Damage::QuietZone, report)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable_window_clips_the_body_but_blank_paper_can_supply_the_margin() {
        use crate::elements::barcode_128::{Barcode128, Barcode128WithData};
        use crate::margins::MarginStatus::*;
        let page = Page {
            width: 400,
            height: 320,
            paper: 800,
            inverted: false,
            mirrored: false,
        };
        let item = LabelElement::Barcode128(Barcode128WithData {
            barcode: Barcode128 {
                orientation: Rotation::Normal,
                height: 60,
                line: false,
                line_above: false,
                check_digit: false,
                mode: Default::default(),
            },
            width: 1,
            position: Default::default(),
            reverse_print: Default::default(),
            line_alignment: Default::default(),
            caption_style: Default::default(),
            codewords: None,
            data: "A".into(),
        });
        let image = RgbaImage::new(46, 60);
        for (x, status) in [(420, Failed), (372, Clipped), (3, Checked)] {
            let mut work = Work::default();
            let mut review = Review::new(&mut work, true);
            review
                .place(page, 1, &item, &image, (x, 40), Some(Rotation::Normal))
                .unwrap();
            let inspection = review.proof.placements[0].margins.unwrap().1;
            assert_eq!(inspection.status, status);
            assert_eq!(inspection.widths_dots, (x != 420).then_some([10, 0, 10, 0]));
            assert_eq!(review.proof.margins, usize::from(x != 420));
        }
    }

    #[test]
    fn exact_job_limits_and_one_extra_are_distinct() {
        for (dots, comparisons, objects) in [(1, 0, 0), (0, 1, 0), (0, 0, 1)] {
            let mut work = Work::default();
            work.charge(256 * 1024 * 1024, 1_000_000, 100_000).unwrap();
            assert!(!work.exhausted);
            assert!(work.charge(dots, comparisons, objects).is_err());
            assert!(work.exhausted);
        }
    }
}

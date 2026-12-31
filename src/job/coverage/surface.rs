//! Inspect a consumer's own composited, greyscale printer surface.
//! The reference is collected before drawing other objects.
use super::{Body, MarginInspection, MarginStatus, SymbolCheck, SymbolId, MAX_SYMBOLS};
use crate::drawers::renderer::coverage::composition::{
    area, contains, intersect, Difference, Work,
};
use crate::{error::Result, LabelizeError};
use image::GrayImage;

type Rect = [i64; 4];

fn invalid() -> LabelizeError {
    LabelizeError::Render("Invalid symbol mask, extent or inspection scale".into())
}

fn dimensions(bounds: Rect) -> Result<(u32, u32)> {
    if bounds.iter().any(|&x| i32::try_from(x).is_err()) {
        return Err(invalid());
    }
    let [l, t, r, b] = bounds;
    if !(1..=32000).contains(&(r - l)) || !(1..=32000).contains(&(b - t)) {
        return Err(invalid());
    }
    let (w, h) = ((r - l) as u32, (b - t) as u32);
    if w * h > 16 * 1024 * 1024 {
        return Err(invalid());
    }
    Ok((w, h))
}

/// An unoccluded body or caption in physical printer coordinates. One
/// foreground bit per dot, MSB first, with zero padding at the end of each
/// row. Rotation and mirroring are already applied. No page-sized allocation
/// is necessary to represent a small barcode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolMask {
    bounds: Rect,
    bits: Vec<u8>,
}

impl SymbolMask {
    pub fn from_bits(bounds: Rect, bits: Vec<u8>) -> Result<Self> {
        let (w, h) = dimensions(bounds)?;
        let stride = w.div_ceil(8) as usize;
        let unused = 8 * stride - w as usize;
        if bits.len() != stride * h as usize
            || (unused != 0
                && bits
                    .chunks_exact(stride)
                    .any(|r| r[stride - 1] & ((1 << unused) - 1) != 0))
        {
            return Err(invalid());
        }
        Ok(Self { bounds, bits })
    }

    /// Sample an isolated foreground image at one pixel per printer dot.
    /// Values below 128 are ink. Apply reverse video on [SymbolIntent].
    pub fn from_pixels(left: i64, top: i64, image: &GrayImage) -> Result<Self> {
        let (w, h) = image.dimensions();
        let bounds = [
            left,
            top,
            left.checked_add(i64::from(w)).ok_or_else(invalid)?,
            top.checked_add(i64::from(h)).ok_or_else(invalid)?,
        ];
        dimensions(bounds)?;
        let stride = w.div_ceil(8) as usize;
        let mut bits = vec![0; stride * h as usize];
        for (x, y, p) in image.enumerate_pixels() {
            if p[0] < 128 {
                bits[y as usize * stride + x as usize / 8] |= 0x80 >> (x % 8);
            }
        }
        Ok(Self { bounds, bits })
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }
    pub fn bits(&self) -> &[u8] {
        &self.bits
    }

    fn ink(&self, x: i64, y: i64) -> bool {
        if !contains(self.bounds, x, y) {
            return false;
        }
        let [l, t, r, _] = self.bounds;
        let dx = (x - l) as usize;
        let stride = ((r - l) as usize).div_ceil(8);
        self.bits[(y - t) as usize * stride + dx / 8] & (0x80 >> (dx % 8)) != 0
    }
}

/// Required dots in the final frame, assembled from the source, never the
/// composited image. Supply only the quiet area actually required by the
/// symbol. Object padding can be larger.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SymbolIntent {
    pub id: SymbolId,
    pub body: SymbolMask,
    pub quiet: Option<Rect>,
    /// Check the glyphs and the spaces within their tight ink bounds.
    /// Leave the padding and any guard bars to their separate checks.
    pub caption: Option<SymbolMask>,
    pub reversed: bool,
}

impl SymbolIntent {
    pub fn new(id: SymbolId, body: SymbolMask) -> Self {
        Self {
            id,
            body,
            quiet: None,
            caption: None,
            reversed: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct DotChange {
    /// Tight half-open bounds of the differing dots, not the object box.
    pub bounds_dots: Rect,
    pub changed_dots: u64,
}

impl DotChange {
    fn measured(d: Difference) -> Option<Self> {
        (d.count > 0).then_some(Self {
            bounds_dots: d.bounds,
            changed_dots: d.count,
        })
    }
}

/// Supplementary facts never change the body count. Paper clipping is
/// reported separately from overwritten dots within the page.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct SymbolEvidence {
    pub check: SymbolCheck,
    pub bounds_dots: Rect,
    pub quiet_dots: Option<Rect>,
    /// Actual inspection of the caller-supplied mask, independent of
    /// any native symbology. No mask means the scope is unknown.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub inspection: MarginInspection,
    pub clipped: bool,
    pub body_change: Option<DotChange>,
    /// Foreground intruding on the available part of the quiet zone.
    pub quiet_change: Option<DotChange>,
    /// Required margin dots outside the page. Excludes the body itself.
    pub quiet_clipping: Option<DotChange>,
    pub caption_change: Option<DotChange>,
    pub uncertain: Option<DotChange>,
}

/// Inspect one physical page. Scale is an integer output multiplier, never
/// UI zoom. Missing and changed dots remain in printer units. The final
/// samples are read in place. Invalid masks, duplicate identities, mixed
/// pages and excessive work reject the operation, never a partial report.
pub fn inspect_composition(
    surface: &GrayImage,
    scale: u32,
    symbols: &[SymbolIntent],
) -> Result<Vec<SymbolEvidence>> {
    inspect_with_budget(surface, scale, symbols, &mut Work::default())
}

pub(super) fn inspect_with_budget(
    surface: &GrayImage,
    scale: u32,
    symbols: &[SymbolIntent],
    work: &mut Work,
) -> Result<Vec<SymbolEvidence>> {
    let (w, h) = surface.dimensions();
    if !(1..=4).contains(&scale)
        || w == 0
        || h == 0
        || !w.is_multiple_of(scale)
        || !h.is_multiple_of(scale)
        || u64::from(w) * u64::from(h) > 64 * 1024 * 1024
        || symbols.len() > MAX_SYMBOLS
    {
        return Err(invalid());
    }
    let sheet = [0, 0, (w / scale) as i64, (h / scale) as i64];
    dimensions(sheet)?;
    let mut ids = std::collections::BTreeSet::new();
    let mut output = Vec::with_capacity(symbols.len());
    for s in symbols {
        s.id.validate()?;
        if !ids.insert(s.id)
            || (s.id.page, s.id.format, s.id.copy)
                != (symbols[0].id.page, symbols[0].id.format, symbols[0].id.copy)
        {
            return Err(invalid());
        }
        output.push(s.inspect(sheet, surface, scale, work)?);
    }
    Ok(output)
}

fn sample(surface: &GrayImage, scale: u32, x: i64, y: i64) -> u8 {
    let (x, y) = (x as u32 * scale, y as u32 * scale);
    if scale == 1 {
        return surface.get_pixel(x, y)[0];
    }
    let mut total = 0u32;
    for dy in 0..scale {
        for dx in 0..scale {
            total += u32::from(surface.get_pixel(x + dx, y + dy)[0]);
        }
    }
    let n = scale * scale;
    ((total + n / 2) / n) as u8
}

// Partition only at the sheet and body edges. A tiny page with a very
// large required margin must not cause a pixel walk over empty space.
fn clipped_margin(region: Rect, body: Rect, sheet: Rect) -> Option<DotChange> {
    if region == body || intersect(region, sheet) == Some(region) {
        return None;
    }
    let edges = |i: usize| {
        let mut edges = [
            region[i],
            region[i + 2],
            body[i],
            body[i + 2],
            sheet[i],
            sheet[i + 2],
        ];
        edges.sort_unstable();
        edges
    };
    let mut cut = Difference::default();
    for x in edges(0).windows(2) {
        for y in edges(1).windows(2) {
            let (l, r, t, b) = (x[0], x[1], y[0], y[1]);
            if l < r
                && t < b
                && contains(region, l, t)
                && !contains(body, l, t)
                && !contains(sheet, l, t)
            {
                let n = cut.count + area([l, t, r, b]);
                cut.add(l, t);
                cut.add(r - 1, b - 1);
                cut.count = n;
            }
        }
    }
    DotChange::measured(cut)
}

impl SymbolIntent {
    fn inspect(
        &self,
        sheet: Rect,
        surface: &GrayImage,
        scale: u32,
        work: &mut Work,
    ) -> Result<SymbolEvidence> {
        let bounds = self.body.bounds;
        let visible = intersect(sheet, bounds);
        let region = self.quiet.unwrap_or(bounds);
        dimensions(region)?;
        if intersect(region, bounds) != Some(bounds) {
            return Err(invalid());
        }
        let caption_area = self.caption.as_ref().map_or(0, |c| area(c.bounds));
        work.charge(
            (area(region) + caption_area) * u64::from(scale * scale) + caption_area,
            1,
            1,
        )?;
        let black = self
            .body
            .bits
            .iter()
            .map(|b| u64::from(b.count_ones()))
            .sum::<u64>();
        if black == 0 || black == area(bounds) {
            return Err(invalid());
        }
        let mut changed = Difference::default();
        let mut margin = Difference::default();
        let mut uncertain = Difference::default();
        let mut caption = Difference::default();
        if let Some([l, t, r, b]) = intersect(sheet, region) {
            for y in t..b {
                for x in l..r {
                    let module = self.body.ink(x, y);
                    // Retail captions can occupy clear space between the
                    // guard bars. Never exempt an actual bar under a caption.
                    if !module && self.caption.as_ref().is_some_and(|c| c.ink(x, y)) {
                        continue;
                    }
                    let dot = sample(surface, scale, x, y);
                    let foreground = (dot < 128) != self.reversed;
                    if contains(bounds, x, y) {
                        if module != foreground {
                            changed.add(x, y);
                        } else if (16..240).contains(&dot) {
                            uncertain.add(x, y);
                        }
                    } else if foreground {
                        margin.add(x, y);
                    }
                }
            }
        }
        if let Some(c) = &self.caption {
            let [l, t, r, b] = c.bounds;
            // A solid overprint can obliterate the text without removing
            // a single foreground dot. Compare background inside the ink
            // bounds. Retail guard bars and their gaps are checked above.
            let mut glyphs = Difference::default();
            for y in t..b {
                for x in l..r {
                    if c.ink(x, y) {
                        glyphs.add(x, y);
                    }
                }
            }
            if glyphs.count > 0 {
                let [l, t, r, b] = glyphs.bounds;
                for y in t..b {
                    for x in l..r {
                        let expected = c.ink(x, y);
                        if !expected && contains(bounds, x, y) {
                            continue;
                        }
                        let actual = contains(sheet, x, y)
                            && ((sample(surface, scale, x, y) < 128) != self.reversed);
                        if expected != actual {
                            caption.add(x, y);
                        }
                    }
                }
            }
        }
        let clipped = visible != Some(bounds);
        let (body, reason) = if visible.is_none() {
            (Body::Missing, Some("barcode.outside"))
        } else if clipped {
            (Body::Damaged, Some("barcode.partial"))
        } else if changed.count > 0 {
            (Body::Damaged, Some("barcode.occluded"))
        } else if uncertain.count > 0 {
            (Body::Uncertain, Some("barcode.uncertain"))
        } else {
            (Body::Intact, None)
        };
        Ok(SymbolEvidence {
            check: SymbolCheck::new(self.id, body, reason),
            bounds_dots: bounds,
            quiet_dots: self.quiet,
            inspection: match self.quiet {
                Some(zone) if zone != bounds => {
                    let inspection = MarginInspection::measure(bounds, zone, sheet, visible);
                    if margin.count > 0 && inspection.widths_dots.is_some() {
                        inspection.intruded()
                    } else {
                        inspection
                    }
                }
                _ => MarginInspection::unavailable(MarginStatus::Unsupported, "quiet.no_mask"),
            },
            clipped,
            body_change: DotChange::measured(changed),
            quiet_change: DotChange::measured(margin),
            quiet_clipping: clipped_margin(region, bounds, sheet),
            caption_change: DotChange::measured(caption),
            uncertain: DotChange::measured(uncertain),
        })
    }
}

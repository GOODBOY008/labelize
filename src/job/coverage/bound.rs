//! Bind native printer commands and flattened design symbols to the same
//! physical output. Parser command spans also cover counted binary data.
use super::*;
use crate::drawers::renderer::coverage::composition;
use crate::job::{
    fields, AnalysisTarget, CheckedJob, CopyPolicy, ElementKind, FieldConstraint, FieldPlacement,
    IntegrityError, JobError, JobOptions, QualityFinding, Visibility,
};
use crate::template::NativeBarcode;
use crate::OutputMode;
use std::{collections::BTreeMap, ops::Range};

/// An independent, complete inventory in physical coordinates. Native
/// intervals are ordered by job byte offset. Artwork masks are ordered by
/// physical page and must include the transforms of the printed background.
#[derive(Default)]
pub struct IntentMap<'a> {
    pub inventory: &'a [SymbolId],
    pub native: &'a [NativeBarcode],
    pub artwork: &'a [SymbolIntent],
}

/// Association between a source object and the ordinary quality evidence.
/// A capacity omission has a source interval but no placed element.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct NativePlacement {
    pub id: SymbolId,
    pub element: Option<usize>,
    pub bytes: Range<usize>,
    /// Missing for a capacity omission. The original JSON shape remains
    /// unchanged. Consumers can opt into these fields separately.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub policy: Option<crate::native::MarginPolicy>,
    #[cfg_attr(feature = "serde", serde(skip))]
    pub inspection: MarginInspection,
}

/// The native reports on the checked job keep their established meaning.
/// Also inspect the artwork details for quiet zones and caption loss.
#[derive(Debug)]
#[non_exhaustive]
pub struct IntentJob {
    pub checked: CheckedJob,
    pub placements: Vec<FieldPlacement>,
    pub coverage: CoverageReport,
    pub native: Vec<NativePlacement>,
    pub artwork: Vec<SymbolEvidence>,
}

fn invalid() -> IntegrityError {
    IntegrityError {
        error: JobError::new(
            "layout.invalid",
            "Symbol sources and physical output disagree",
        ),
        context: Box::default(),
    }
}

fn locate(
    links: &[NativeBarcode],
    range: Range<usize>,
) -> std::result::Result<usize, IntegrityError> {
    let index = links.partition_point(|s| s.bytes.end <= range.start);
    let item = links.get(index).ok_or_else(invalid)?;
    if range.is_empty()
        || item.bytes.start >= range.end
        || links
            .get(index + 1)
            .is_some_and(|n| n.bytes.start < range.end)
    {
        return Err(invalid());
    }
    Ok(index)
}

fn outcome(checked: &CheckedJob, id: SymbolId, element: usize) -> SymbolCheck {
    for f in &checked.verified().layout().pages[id.page - 1].findings {
        if f.element != Some(element) || f.kind != Some(ElementKind::Barcode) {
            continue;
        }
        match f.visibility {
            Some(Visibility::Outside) => {
                return SymbolCheck::new(id, Body::Missing, Some("barcode.outside"))
            }
            Some(Visibility::Partial) => {
                return SymbolCheck::new(id, Body::Damaged, Some("barcode.partial"))
            }
            _ => {}
        }
    }
    let mut uncertain = false;
    for f in &checked.quality().pages[id.page - 1].findings {
        match f {
            QualityFinding::BarcodeOccluded(v) if v.element == element => {
                return SymbolCheck::new(id, Body::Damaged, Some("barcode.occluded"))
            }
            QualityFinding::Uncertain(v) if v.element == element => uncertain = true,
            _ => {}
        }
    }
    if uncertain {
        SymbolCheck::new(id, Body::Uncertain, Some("barcode.uncertain"))
    } else {
        SymbolCheck::new(id, Body::Intact, None)
    }
}

/// Prepare and check one job, including symbols rasterized by the caller.
/// This is for designs whose native commands and bitmap content have
/// attributable source identities. For arbitrary commands without an
/// inventory use [crate::job::prepare_with_quality] instead.
///
/// The byte intervals from [crate::PrintTemplate::bound_barcodes] refer to
/// the exact bound job. A caller persisting them must also verify the input
/// digest. A row cannot be silently skipped or counted twice.
pub fn prepare_with_intents(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
    copies: CopyPolicy,
    constraints: &[FieldConstraint],
    sources: IntentMap<'_>,
) -> std::result::Result<IntentJob, IntegrityError> {
    let limit = || IntegrityError {
        error: JobError::new("limit.exceeded", "Symbol inspection exceeds the job budget"),
        context: Box::default(),
    };
    if sources.inventory.len() > MAX_SYMBOLS
        || sources.native.len() > MAX_SYMBOLS
        || sources.artwork.len() > MAX_SYMBOLS
    {
        return Err(limit());
    }
    let mut end = 0;
    for entry in sources.native {
        if entry.object == 0
            || entry.bytes.is_empty()
            || entry.bytes.start < end
            || entry.bytes.end > bytes.len()
        {
            return Err(invalid());
        }
        end = entry.bytes.end;
    }
    let mut commands = Vec::new();
    let (checked, placements) = fields::prepare_tracking_symbols(
        bytes,
        options,
        target,
        copies,
        constraints,
        |page, element, span, margins| {
            if commands.len() <= MAX_SYMBOLS {
                commands.push((page, element, span, margins));
            }
        },
    )?;
    if commands.len() > MAX_SYMBOLS {
        return Err(limit());
    }
    let mut remaining = &commands[..];
    let mut checks = Vec::new();
    let mut native = Vec::new();
    let mut artwork = Vec::new();
    let mut masks = sources.artwork;
    let mut used = vec![false; sources.native.len()];
    let mut work = composition::Work::default();
    let pages = checked.verified().prepared().pages();
    let mut budget = target.detail_bytes.min(1024 * 1024);
    for (i, page) in pages.iter().enumerate() {
        let number = i + 1;
        let q = &checked.quality().pages[i];
        let layout = &checked.verified().layout().pages[i];
        let omissions = &checked.verified().report().pages[i].omissions;
        let (placed, rest) = remaining.split_at(remaining.partition_point(|c| c.0 == number));
        remaining = rest;
        if placed.len() != q.checked_barcodes {
            return Err(invalid());
        }
        let mut seen = BTreeSet::new();
        let mut instances = BTreeMap::<usize, usize>::new();
        let mut assign = |span: Range<usize>, element: Option<usize>, policy, inspection| {
            let n = locate(sources.native, span.clone())?;
            if !seen.insert(n) {
                return Err(invalid());
            }
            used[n] = true;
            let object = sources.native[n].object;
            let instance = instances.entry(object).or_default();
            *instance += 1;
            let id = SymbolId {
                page: number,
                format: q.format,
                copy: q.copy,
                source: object,
                instance: *instance,
            };
            native.push(NativePlacement {
                id,
                element,
                bytes: span,
                policy,
                inspection,
            });
            Ok(id)
        };
        for (_, element, span, (policy, margin)) in placed {
            let intrusion = q.findings.iter().any(
                |f| matches!(f, QualityFinding::QuietZoneIntrusion(v) if v.element == *element),
            );
            let inspection = if intrusion {
                margin.intruded()
            } else {
                *margin
            };
            let id = assign(span.clone(), Some(*element), Some(*policy), inspection)?;
            checks.push(outcome(&checked, id, *element));
        }
        for omission in omissions {
            let id = assign(
                omission.bytes.clone(),
                None,
                None,
                MarginInspection::unavailable(MarginStatus::Failed, omission.reason),
            )?;
            checks.push(SymbolCheck::new(id, Body::Missing, Some(omission.reason)));
        }
        let count = masks.iter().take_while(|s| s.id.page == number).count();
        let mut details = layout.findings.len() + q.findings.len() + omissions.len();
        if count > 0 {
            let (here, rest) = masks.split_at(count);
            masks = rest;
            if here
                .iter()
                .any(|s| (s.id.format, s.id.copy) != (q.format, q.copy))
            {
                return Err(invalid());
            }
            let scale = target.output.scale;
            if !(1.0..=4.0).contains(&scale) || scale.fract() != 0. {
                return Err(invalid());
            }
            let (w, h) = page.output_size(scale).map_err(|_| limit())?;
            let pixels = u64::from(w) * u64::from(h);
            if pixels > 64 * 1024 * 1024 {
                return Err(limit());
            }
            work.charge(pixels, 0, 0).map_err(|_| limit())?;
            let frame = composition::surface_at_scale(
                page.label(),
                &page.geometry().drawer_options(target.antialias),
                &options.text,
                target.output.mode == OutputMode::Vector,
                scale,
            )
            .map_err(|e| IntegrityError::at(page, pages.len(), "render.failed", &e.to_string()))?;
            let frame = image::GrayImage::from_raw(w, h, frame).ok_or_else(invalid)?;
            let measurements = surface::inspect_with_budget(&frame, scale as u32, here, &mut work)
                .map_err(|_| if work.exhausted { limit() } else { invalid() })?;
            for s in measurements {
                // Layout loss and overwritten modules can coexist, as can
                // paper-edge margin loss and foreground inside that margin.
                details += usize::from(s.clipped)
                    + usize::from(s.body_change.is_some())
                    + usize::from(s.check.body == Body::Uncertain)
                    + usize::from(s.quiet_change.is_some())
                    + usize::from(s.quiet_clipping.is_some())
                    + usize::from(s.caption_change.is_some());
                checks.push(s.check.clone());
                artwork.push(s);
            }
        }
        if details > target.max_details.min(super::super::MAX_DETAILS) {
            return Err(limit());
        }
        budget = budget.checked_sub(details * 512).ok_or_else(limit)?;
        if checks.len() > MAX_SYMBOLS {
            return Err(limit());
        }
    }
    if !remaining.is_empty() || !masks.is_empty() || used.contains(&false) {
        return Err(invalid());
    }
    let coverage = reconcile(Scope::Document, sources.inventory, &checks).map_err(|_| invalid())?;
    Ok(IntentJob {
        checked,
        placements,
        coverage,
        native,
        artwork,
    })
}

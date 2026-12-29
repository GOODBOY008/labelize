//! Opt-in, complete evidence for a consumer that can review an output.
//! The established layout and integrity reports keep their wire formats.
use super::report::ElementKind;
use super::*;
use crate::drawers::renderer::coverage::composition::{Damage, Impact};
use std::collections::BTreeSet;

/// Half-open physical coordinates in printer dots, independent of preview zoom.
/// The changed dots can be a sparse subset of the geometric intersection.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct BarcodeImpact {
    pub element: usize,
    pub symbology: &'static str,
    /// Exact source command, where the parser can map the placed symbol.
    /// Retained or rebound fields may have no unambiguous command.
    pub bytes: Option<Range<usize>>,
    pub bounds_dots: [i64; 4],
    pub quiet_dots: [i64; 4],
    pub affected_dots: [i64; 4],
    pub changed_dots: u64,
    /// Set only for a single identifiable overlapping candidate.
    pub other_element: Option<usize>,
    pub intersection_dots: Option<[i64; 4]>,
}

/// Additional evidence on a prepared page. The element number starts at one.
/// Reasons identify printer options, never the user's encoded data.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(tag = "code"))]
#[non_exhaustive]
pub enum QualityFinding {
    #[cfg_attr(feature = "serde", serde(rename = "barcode.occluded"))]
    BarcodeOccluded(BarcodeImpact),
    #[cfg_attr(feature = "serde", serde(rename = "barcode.quiet_zone_intrusion"))]
    QuietZoneIntrusion(BarcodeImpact),
    #[cfg_attr(feature = "serde", serde(rename = "barcode.caption_occluded"))]
    CaptionOccluded(BarcodeImpact),
    #[cfg_attr(feature = "serde", serde(rename = "barcode.uncertain"))]
    Uncertain(BarcodeImpact),
    /// The payload is known but its visible presentation is approximate.
    #[cfg_attr(feature = "serde", serde(rename = "command.approximate"))]
    CommandApproximate {
        element: usize,
        bytes: Range<usize>,
        reason: &'static str,
    },
}

impl PreparedPage {
    pub(super) fn command_range(&self, element: usize) -> Option<Range<usize>> {
        self.commands
            .binary_search_by_key(&element, |c| c.0)
            .ok()
            .map(|i| self.commands[i].1.clone())
    }
}

impl QualityFinding {
    fn impact(f: Impact, page: &PreparedPage) -> Self {
        let facts = BarcodeImpact {
            element: f.element,
            symbology: f.symbology,
            bytes: page.command_range(f.element),
            bounds_dots: f.bounds,
            quiet_dots: f.zone,
            affected_dots: f.affected,
            changed_dots: f.count,
            other_element: f.other,
            intersection_dots: f.intersection,
        };
        match f.kind {
            Damage::Symbol => Self::BarcodeOccluded(facts),
            Damage::QuietZone => Self::QuietZoneIntrusion(facts),
            Damage::Caption => Self::CaptionOccluded(facts),
            Damage::Uncertain => Self::Uncertain(facts),
        }
    }
}

impl Trace {
    // Element numbers are positions in the finished buffer. Never ask
    // the host to re-tokenize binary printer programs to locate a field.
    pub(crate) fn remember(&mut self, index: usize, slots: Range<usize>) {
        if self.verify_quality
            && let Some(bytes) = self.cursor.bytes.clone()
            && !slots.is_empty()
        {
            self.page(index).commands.extend(
                slots
                    .take_while(|s| *s < 100_000)
                    .map(|slot| (slot + 1, bytes.clone())),
            );
        }
    }
    pub(crate) fn discard_commands(&mut self, index: usize) {
        if let Some(p) = self.pages.get_mut(index) {
            p.commands.clear();
            p.quality.clear();
        }
    }

    pub(crate) fn approximate(&mut self, index: usize, element: usize, reason: &'static str) {
        if self.verify_quality
            && let Some(bytes) = self.cursor.bytes.clone()
        {
            let records = &mut self.page(index).quality;
            // Keep one overflow sentinel. Only a printed buffer spends budget.
            if records.len() <= report::MAX_DETAILS {
                records.push(QualityFinding::CommandApproximate {
                    element,
                    bytes,
                    reason,
                });
            }
        }
    }
}

/// Evidence for one physical output page. Format, page and copy are one-based.
/// Byte offsets are in the original job, with an exclusive end.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct QualityPage {
    pub page: usize,
    pub format: usize,
    pub copy: usize,
    pub copies: usize,
    pub source_bytes: Range<usize>,
    /// Excludes informational differences in paper size.
    pub layout_warnings: usize,
    /// Fields that did not reach layout and therefore have no ink bounds.
    pub omitted_barcodes: usize,
    pub findings: Vec<QualityFinding>,
    /// Placed symbols inspected, including those clipped by the paper.
    pub checked_barcodes: usize,
    /// Visible symbols with a known scanning margin, checked on the sheet.
    /// A zero count makes no claim about those margins.
    pub quiet_zones_checked: usize,
    /// Unique symbols losing printed dots through clipping or other artwork.
    pub damaged_barcodes: usize,
    /// A concrete unresolved conflict, distinct from proven damage.
    pub uncertain_barcodes: usize,
}

/// Review counts are per physical page, including all requested copies.
/// Consult the accompanying reports for the precise object and source facts.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct QualityReport {
    pub version: u32,
    pub pages: Vec<QualityPage>,
    pub warnings: usize,
    /// A whole off-sheet barcode is already counted as a layout warning.
    pub missing_barcodes: usize,
    pub damaged_barcodes: usize,
    pub uncertain_barcodes: usize,
}

/// All evidence and the immutable preparation used to produce it.
/// A successful check can still contain warnings. The caller owns consent.
#[derive(Debug)]
pub struct CheckedJob {
    verified: VerifiedJob,
    quality: QualityReport,
}

impl CheckedJob {
    pub fn verified(&self) -> &VerifiedJob {
        &self.verified
    }

    pub fn quality(&self) -> &QualityReport {
        &self.quality
    }

    pub fn into_parts(self) -> (VerifiedJob, QualityReport) {
        (self.verified, self.quality)
    }
}

/// Parse once with strict framing, reconcile every output page, and require
/// details for every warning. Never publish a partial batch on failure.
///
/// The input clock, paper policy, copy policy and output target must match
/// those used for delivery. The report does not certify physical scan quality.
///
/// ```
/// use labelize::job::{prepare_with_quality, CopyPolicy, JobOptions, AnalysisTarget};
/// let checked = prepare_with_quality(
///     b"N\nq384\nQ256,24\nLO16,16,80,24\nP2,2\n",
///     &JobOptions::default(), &AnalysisTarget::default(), CopyPolicy::Declared,
/// )?;
/// assert_eq!(checked.quality().pages.len(), 4);
/// assert_eq!(checked.quality().warnings, 0);
/// # Ok::<(), labelize::job::IntegrityError>(())
/// ```
pub fn prepare_with_quality(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
    copies: CopyPolicy,
) -> Result<CheckedJob, IntegrityError> {
    checked(
        verification::verify(bytes, options, target, copies, verification::Check::Quality)?,
        target,
    )
}

pub(super) fn checked(
    mut verified: VerifiedJob,
    target: &AnalysisTarget,
) -> Result<CheckedJob, IntegrityError> {
    let proofs = std::mem::take(&mut verified.analyzed.proofs);
    let mut detail_left = verified.analyzed.detail_left;
    let integrity = verified.report();
    if proofs.len() != integrity.expected_pages {
        return Err(IntegrityError::at(
            &verified.prepared().pages()[0],
            integrity.expected_pages,
            "layout.invalid",
            "Missing composition evidence for a printed page.",
        ));
    }
    let mut quality = QualityReport {
        version: 1,
        pages: Vec::with_capacity(integrity.expected_pages),
        warnings: 0,
        missing_barcodes: integrity.missing_barcodes,
        damaged_barcodes: 0,
        uncertain_barcodes: 0,
    };
    for (((page, layout), evidence), proof) in verified
        .prepared()
        .pages()
        .iter()
        .zip(&verified.layout().pages)
        .zip(&integrity.pages)
        .zip(proofs)
    {
        // Legacy reports may summarize repetitive layout warnings. A host
        // asking for complete evidence must not approve an unseen detail.
        if layout.summary.warnings
            != layout
                .findings
                .iter()
                .filter(|f| f.severity == Severity::Warning)
                .count()
        {
            return Err(IntegrityError::at(
                page,
                integrity.expected_pages,
                "limit.exceeded",
                "Output review needs more detail. Split the job before printing.",
            ));
        }
        let available = target
            .max_details
            .min(report::MAX_DETAILS)
            .saturating_sub(layout.findings.len() + evidence.omissions.len());
        // Bound the additional serialized data across the entire job,
        // including copies. Layout and omission details were charged first.
        let count = page.quality.len() + proof.impacts.len();
        let detail_bytes = count * 512;
        if count > available || detail_bytes > detail_left {
            return Err(IntegrityError::at(
                page,
                integrity.expected_pages,
                "limit.exceeded",
                "Too many quality findings. Split the job before printing.",
            ));
        }
        detail_left -= detail_bytes;
        let mut damaged: BTreeSet<_> = layout
            .findings
            .iter()
            .filter(|f| {
                f.kind == Some(ElementKind::Barcode) && f.visibility == Some(Visibility::Partial)
            })
            .filter_map(|f| f.element)
            .collect();
        let mut uncertain = BTreeSet::new();
        let mut findings = page.quality.to_vec();
        for impact in proof.impacts {
            match impact.kind {
                Damage::Symbol => {
                    damaged.insert(impact.element);
                }
                Damage::Uncertain => {
                    uncertain.insert(impact.element);
                }
                _ => {}
            }
            findings.push(QualityFinding::impact(impact, page));
        }
        let item = QualityPage {
            checked_barcodes: proof.checked,
            quiet_zones_checked: proof.margins,
            damaged_barcodes: damaged.len(),
            uncertain_barcodes: uncertain.len(),
            findings,
            page: page.number,
            format: page.format,
            copy: page.copy,
            copies: page.copies,
            source_bytes: evidence.source_bytes.clone(),
            layout_warnings: layout.summary.warnings,
            omitted_barcodes: evidence.omissions.len(),
        };
        quality.warnings += item.layout_warnings + item.omitted_barcodes + item.findings.len();
        quality.damaged_barcodes += item.damaged_barcodes;
        quality.uncertain_barcodes += item.uncertain_barcodes;
        quality.pages.push(item);
    }
    Ok(CheckedJob { verified, quality })
}

/// Compatibility bridge for clients limited to page diagnostics and a
/// version 2 layout report. Keep their framing, copy and capacity rules,
/// including explicitly incomplete editing previews. Reject any additional
/// composition or printer option finding their schema cannot express.
/// New output integrations should use [prepare_with_quality] instead.
///
/// The prepared pages retain the older fixed-paper clipping diagnostics.
/// Use the accompanying layout report for precise clipping information.
pub fn prepare_with_layout_guard(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
) -> Result<(PreparedJob, JobReportV2), JobError> {
    let mut trace = Trace {
        verify_quality: true,
        ..Trace::active()
    };
    let analysis = report::analyze(bytes, options, target, &mut trace)?;
    for (page, proof) in analysis.prepared().pages().iter().zip(&analysis.proofs) {
        let unsupported = page.quality.first();
        let impact = proof.impacts.first();
        if unsupported.is_some() || impact.is_some() {
            let span = match unsupported {
                Some(QualityFinding::CommandApproximate { bytes, .. }) => Some(bytes.clone()),
                _ => impact.and_then(|f| page.command_range(f.element)),
            };
            let mut error=JobError::new("job.invalid","This layout report cannot describe a print quality warning. Review the original barcode or command with a quality-aware client.");
            error.page = Some(page.number);
            error.bytes = span.or_else(|| page.source_bytes());
            return Err(error);
        }
    }
    let (mut job, report) = analysis.into_parts();
    if options.media == MediaPolicy::Fixed {
        for page in &mut job.pages {
            check_clipping(page);
        }
    }
    Ok((job, report))
}

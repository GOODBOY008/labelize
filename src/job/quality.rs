//! Opt-in, complete evidence for a consumer that can review an output.
//! The established layout and integrity reports keep their wire formats.
use super::*;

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
    let verified = prepare_with_integrity_and_copies(bytes, options, target, copies)?;
    let integrity = verified.report();
    let mut quality = QualityReport {
        version: 1,
        pages: Vec::with_capacity(integrity.expected_pages),
        warnings: 0,
        missing_barcodes: integrity.missing_barcodes,
    };
    for ((page, layout), evidence) in verified
        .prepared()
        .pages()
        .iter()
        .zip(&verified.layout().pages)
        .zip(&integrity.pages)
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
        let item = QualityPage {
            page: page.number,
            format: page.format,
            copy: page.copy,
            copies: page.copies,
            source_bytes: evidence.source_bytes.clone(),
            layout_warnings: layout.summary.warnings,
            omitted_barcodes: evidence.omissions.len(),
        };
        quality.warnings += item.layout_warnings + item.omitted_barcodes;
        quality.pages.push(item);
    }
    Ok(CheckedJob { verified, quality })
}

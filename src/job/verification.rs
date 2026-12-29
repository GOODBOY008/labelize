//! Opt-in evidence for jobs where a field may have disappeared before layout.
//! Keep this separate from the layout report, which only measures drawn objects.
use super::*;
use std::collections::BTreeSet;

/// One omitted field instance, in source order for this page. Repeated uses of
/// the same stored field share a byte range but count separately.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct BarcodeOmission {
    pub bytes: Range<usize>,
    pub reason: &'static str,
    pub symbology: &'static str,
}

/// One-based printable format, copy, expected page and matching output page.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct IntegrityPage {
    pub format: usize,
    pub source_bytes: Range<usize>,
    pub copy: usize,
    pub copies: usize,
    pub expected_page: usize,
    pub actual_page: usize,
    /// Includes both missing fields and whole off-sheet barcodes.
    pub missing_barcodes: usize,
    pub omissions: Vec<BarcodeOmission>,
    /// Checked only on pages affected by a capacity loss.
    pub remaining_ink: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct IntegrityReport {
    pub version: u32,
    pub input_complete: bool,
    pub expected_pages: usize,
    pub actual_pages: usize,
    pub missing_barcodes: usize,
    pub outside_barcodes: usize,
    pub capacity_barcodes: usize,
    /// Distinct byte ranges before expansion of copies and recalls.
    pub capacity_fields: usize,
    /// False if nonessential layout examples were summarized. Every missing
    /// barcode must be identifiable even when this is false.
    pub details_complete: bool,
    pub pages: Vec<IntegrityPage>,
}

/// The prepared output remains private to the caller until it reviews both reports.
#[derive(Debug)]
pub struct VerifiedJob {
    pub(super) analyzed: AnalyzedJob,
    report: IntegrityReport,
}

impl VerifiedJob {
    pub fn prepared(&self) -> &PreparedJob {
        self.analyzed.prepared()
    }
    pub fn layout(&self) -> &JobReportV2 {
        self.analyzed.report()
    }
    pub fn report(&self) -> &IntegrityReport {
        &self.report
    }
    pub fn into_parts(self) -> (PreparedJob, JobReportV2, IntegrityReport) {
        let (job, layout) = self.analyzed.into_parts();
        (job, layout, self.report)
    }
}

/// Additional facts on rejection. A completed input may still have missing
/// pages. No partially prepared job is returned with a failure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct FailureContext {
    pub input_complete: bool,
    pub expected_pages: Option<usize>,
    pub source_format: Option<usize>,
    pub format_start: Option<usize>,
    pub format_bytes: Option<Range<usize>>,
    pub expected_terminator: Option<String>,
    pub reason: Option<&'static str>,
    pub symbology: Option<&'static str>,
    pub missing_pages: Vec<usize>,
    /// Affected copy numbers for the first failing format.
    pub affected_copies: Vec<usize>,
}

#[derive(Debug, thiserror::Error)]
#[error("{error}")]
pub struct IntegrityError {
    #[source]
    pub error: JobError,
    pub context: Box<FailureContext>,
}

impl IntegrityError {
    fn from_parser(error: JobError, trace: Trace) -> Self {
        let cursor = trace.cursor;
        Self {
            error,
            context: Box::new(FailureContext {
                input_complete: trace.parsed_pages.is_some(),
                expected_pages: trace.parsed_pages,
                source_format: cursor.opened.map(|_| cursor.completed + 1),
                format_start: cursor.opened,
                expected_terminator: cursor.expected,
                ..Default::default()
            }),
        }
    }

    pub(super) fn at(
        page: &PreparedPage,
        expected: usize,
        code: &'static str,
        message: &str,
    ) -> Self {
        let mut error = JobError::new(code, message);
        error.page = Some(page.number);
        let omission = page.omissions.first();
        error.bytes = omission
            .map(|m| m.bytes.clone())
            .or_else(|| page.source_bytes());
        Self {
            error,
            context: Box::new(FailureContext {
                input_complete: true,
                expected_pages: Some(expected),
                source_format: Some(page.format),
                format_start: page.source_bytes.as_ref().map(|r| r.start),
                format_bytes: page.source_bytes(),
                reason: omission.map(|m| m.reason),
                symbology: omission.map(|m| m.symbology),
                ..Default::default()
            }),
        }
    }
}

/// Check the composited page, not just the number or bounding boxes of
/// remaining elements. White paint, spaces and completely clipped ink do not
/// make an otherwise blank label reviewable. Use the selected rendering mode.
fn remaining_ink(
    page: &PreparedPage,
    options: &JobOptions,
    target: &AnalysisTarget,
) -> Result<bool, LabelizeError> {
    if page.label().elements.is_empty() {
        return Ok(false);
    }
    let png = crate::render_label_with_text_options(
        page.label(),
        page.geometry().drawer_options(target.antialias),
        crate::OutputOptions {
            // Each proof is a single PNG, including for a multi-page PDF.
            all_pages: false,
            ..target.output
        },
        false,
        options.text.clone(),
    )?;
    let raster = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|e| LabelizeError::Render(e.to_string()))?
        .into_luma8();
    let data = raster.as_raw();
    Ok(data.iter().any(|v| *v < 128) && data.iter().any(|v| *v >= 128))
}

/// Resolve a complete input once, preserving field provenance through copies.
/// Requires strict framing even for preview. Inspect both the returned layout
/// report and the integrity report before using any prepared page. Existing
/// entry points still reject any missing PDF417 field.
pub fn prepare_with_integrity(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
) -> Result<VerifiedJob, IntegrityError> {
    prepare_with_integrity_and_copies(bytes, options, target, CopyPolicy::Compatible)
}

/// Check a complete job with an explicit repeat policy. Existing callers
/// keep the original desk/file behavior through [prepare_with_integrity].
pub fn prepare_with_integrity_and_copies(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
    copies: CopyPolicy,
) -> Result<VerifiedJob, IntegrityError> {
    verify(bytes, options, target, copies, Check::Integrity)
}

pub(super) enum Check {
    Integrity,
    Quality,
    Fields,
}

pub(super) fn verify(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
    copies: CopyPolicy,
    check: Check,
) -> Result<VerifiedJob, IntegrityError> {
    let mut trace = Trace {
        verify_quality: !matches!(check, Check::Integrity),
        track_fields: matches!(check, Check::Fields),
        quantities: quantity::Quantities::new(copies),
        verify_integrity: true,
        ..Trace::active()
    };
    let strict = JobOptions {
        framing: Framing::Complete,
        ..options.clone()
    };
    let analyzed = match report::analyze(bytes, &strict, target, &mut trace) {
        Ok(job) => job,
        Err(error) => return Err(IntegrityError::from_parser(error, trace)),
    };
    let expected = trace.parsed_pages.unwrap_or_default();
    let layout = analyzed.report();
    if expected != analyzed.prepared().pages().len() || expected != layout.pages.len() {
        return Err(IntegrityError::from_parser(
            JobError::new(
                "job.invalid",
                "Cannot reconcile the expected and prepared pages",
            ),
            trace,
        ));
    }
    let mut fields = BTreeSet::new();
    let mut pages = Vec::with_capacity(expected);
    let mut capacity_barcodes = 0;
    let mut missing = Vec::new();
    let mut pixels = options
        .limits
        .output_pixels
        .min(JobLimits::default().output_pixels);
    for (page, detail) in analyzed.prepared().pages().iter().zip(&layout.pages) {
        let failure = |code, message: &str| IntegrityError::at(page, expected, code, message);
        let Some(source_bytes) = page
            .source_bytes()
            .filter(|r| r.start < r.end && r.end <= bytes.len())
        else {
            return Err(failure("job.invalid", "Missing source format position"));
        };
        for m in &page.omissions {
            if m.reason != "barcode.capacity"
                || m.bytes.start >= m.bytes.end
                || m.bytes.end > bytes.len()
            {
                let mut e = failure(
                    "job.invalid",
                    "PDF417 cannot be verified. Check the field data.",
                );
                e.error.bytes = Some(m.bytes.clone());
                e.context.reason = Some(m.reason);
                return Err(e);
            }
            fields.insert((m.bytes.start, m.bytes.end));
        }
        let ink = if page.omissions.is_empty() {
            None
        } else {
            // A declaration such as ^PQ must not multiply the rasterization
            // budget without bound. Only one proof raster is live at a time.
            pixels = pixels
                .checked_sub(u64::from(detail.width) * u64::from(detail.height))
                .ok_or_else(|| {
                    failure(
                        "limit.exceeded",
                        "Page verification exceeds the job limit. Split the input.",
                    )
                })?;
            let visible = remaining_ink(page, options, target)
                .map_err(|_| failure("layout.invalid", "Cannot verify remaining label content"))?;
            if !visible {
                missing.push(page);
            }
            Some(visible)
        };
        capacity_barcodes += page.omissions.len();
        pages.push(IntegrityPage {
            source_bytes,
            format: page.format,
            copy: page.copy,
            copies: page.copies,
            expected_page: pages.len() + 1,
            actual_page: page.number,
            missing_barcodes: page.omissions.len() + detail.summary.outside_barcodes,
            omissions: page.omissions.clone(),
            remaining_ink: ink,
        });
    }
    if let Some(first) = missing.first() {
        let numbers: Vec<_> = missing.iter().map(|p| p.number).collect();
        let last = missing
            .iter()
            .take_while(|p| p.format == first.format)
            .enumerate()
            .take_while(|(n, p)| p.number == first.number + n)
            .last()
            .map_or(first.number, |(_, p)| p.number);
        let location = if last == first.number {
            format!("page {last}")
        } else {
            format!("pages {}-{last}", first.number)
        };
        let message = format!(
            "Label {} cannot fit PDF417 on {location} of {expected}. \
             No reviewable content remains. Adjust the rows, columns or data.",
            first.format
        );
        let mut e = IntegrityError::at(first, expected, "job.page_loss", &message);
        e.context.missing_pages = numbers;
        e.context.affected_copies = missing
            .iter()
            .filter(|p| p.format == first.format)
            .map(|p| p.copy)
            .collect();
        return Err(e);
    }
    let report = IntegrityReport {
        version: 3,
        input_complete: true,
        expected_pages: expected,
        actual_pages: pages.len(),
        missing_barcodes: layout.summary.outside_barcodes + capacity_barcodes,
        outside_barcodes: layout.summary.outside_barcodes,
        capacity_barcodes,
        capacity_fields: fields.len(),
        details_complete: layout.summary.omitted == 0,
        pages,
    };
    Ok(VerifiedJob { analyzed, report })
}

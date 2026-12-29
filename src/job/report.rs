//! Opt-in job analysis. Keep the original public structs constructible by
//! existing clients. No file, transport, session or approval state lives here.
use super::*;
use crate::drawers::renderer::coverage;
use crate::{OutputMode, OutputOptions};
pub use coverage::{ElementKind, Evidence, Visibility};

/// Target of the final export. Preview zoom is deliberately not an input.
#[derive(Clone, Copy, Debug)]
pub struct AnalysisTarget {
    pub output: OutputOptions,
    pub pdf: bool,
    pub antialias: bool,
    /// May narrow, never raise, the built-in limit of 64 details per page.
    pub max_details: usize,
    /// Upper bound on diagnostic detail storage, capped at one MiB.
    pub detail_bytes: usize,
}

pub(crate) const MAX_DETAILS: usize = 64;
const DETAIL_BUDGET: usize = 1024 * 1024;

impl Default for AnalysisTarget {
    fn default() -> Self {
        Self {
            output: OutputOptions::default(),
            pdf: false,
            antialias: false,
            max_details: MAX_DETAILS,
            detail_bytes: DETAIL_BUDGET,
        }
    }
}

/// One-based printable page and optional one-based IR element. Bounds are
/// [left, top, right, bottom) in signed source dots, after page transforms.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Finding {
    pub code: &'static str,
    pub severity: Severity,
    pub page: usize,
    pub bytes: Option<Range<usize>>,
    pub declaration: Option<String>,
    pub message: &'static str,
    pub element: Option<usize>,
    pub kind: Option<ElementKind>,
    pub visibility: Option<Visibility>,
    pub evidence: Option<Evidence>,
    pub bounds_dots: Option<[i64; 4]>,
    pub clip_dots: Option<[i64; 4]>,
}

impl Finding {
    fn from_parser(d: &Diagnostic) -> Self {
        Self {
            code: d.code,
            severity: d.severity,
            page: d.page,
            bytes: d.bytes.clone(),
            declaration: d.declaration.clone(),
            message: d.message,
            element: None,
            kind: None,
            visibility: None,
            evidence: None,
            bounds_dots: None,
            clip_dots: None,
        }
    }
    fn loss(page: usize, loss: coverage::Loss) -> Self {
        let (code, message) = match loss.visibility {
            Visibility::Inside => unreachable!(),
            Visibility::Outside => (
                "content.outside",
                "The whole object falls outside the printable area.",
            ),
            Visibility::Partial => (
                "media.clipped",
                "Part of the object falls outside the printable area.",
            ),
            Visibility::Unknown => (
                "media.clip_risk",
                "The object may extend beyond the printable area.",
            ),
        };
        Self {
            code,
            severity: Severity::Warning,
            page,
            bytes: None,
            declaration: None,
            message,
            element: Some(loss.element),
            kind: Some(loss.kind),
            visibility: Some(loss.visibility),
            evidence: Some(loss.evidence),
            bounds_dots: Some(loss.bounds),
            clip_dots: Some(loss.clip),
        }
    }

    fn barcode_lost(&self) -> bool {
        self.kind == Some(ElementKind::Barcode) && self.visibility == Some(Visibility::Outside)
    }
}

/// Counts include omitted details. A missing barcode is never counted as a
/// missing caption. A consumer can surface the risk even at the detail limit.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct ReportSummary {
    /// Number of pages containing at least one finding, including information.
    pub affected_pages: usize,
    pub info: usize,
    pub outside: usize,
    pub partial: usize,
    pub warnings: usize,
    pub outside_barcodes: usize,
    pub partial_barcodes: usize,
    pub unknown: usize,
    pub omitted: usize,
}
impl ReportSummary {
    fn count(&mut self, f: &Finding) {
        self.affected_pages = 1;
        self.outside += usize::from(f.visibility == Some(Visibility::Outside));
        self.partial += usize::from(f.visibility == Some(Visibility::Partial));
        match f.severity {
            Severity::Info => self.info += 1,
            Severity::Warning => self.warnings += 1,
        }
        self.outside_barcodes += usize::from(f.barcode_lost());
        self.partial_barcodes += usize::from(
            f.kind == Some(ElementKind::Barcode) && f.visibility == Some(Visibility::Partial),
        );
        self.unknown += usize::from(f.visibility == Some(Visibility::Unknown));
    }
    fn add(&mut self, o: Self) {
        self.affected_pages += o.affected_pages;
        self.outside += o.outside;
        self.partial += o.partial;
        self.info += o.info;
        self.warnings += o.warnings;
        self.outside_barcodes += o.outside_barcodes;
        self.partial_barcodes += o.partial_barcodes;
        self.unknown += o.unknown;
        self.omitted += o.omitted;
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct PageReport {
    pub number: usize,
    pub format: usize,
    pub copy: usize,
    pub copies: usize,
    pub geometry: PageGeometry,
    pub width: u32,
    pub height: u32,
    pub findings: Vec<Finding>,
    pub summary: ReportSummary,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct JobReportV2 {
    pub version: u32,
    pub language: Language,
    /// True only when the selected framing required strict completion for
    /// this language. File-compatible and editing rules may accept a prefix.
    pub complete: bool,
    pub pages: Vec<PageReport>,
    pub summary: ReportSummary,
}

#[derive(Debug)]
pub struct AnalyzedJob {
    pub(super) detail_left: usize,
    pub(super) proofs: Vec<coverage::composition::Proof>,
    job: PreparedJob,
    report: JobReportV2,
}
impl AnalyzedJob {
    pub fn prepared(&self) -> &PreparedJob {
        &self.job
    }
    pub fn report(&self) -> &JobReportV2 {
        &self.report
    }
    pub fn into_parts(self) -> (PreparedJob, JobReportV2) {
        (self.job, self.report)
    }
}

// Reserve a conservative serialized slot per detail. Keep original declaration
// locations and excerpts: aggregating those would lose information needed for review.
struct Budget {
    per_page: usize,
    remaining: usize,
    require_all_missing: bool,
}
impl Budget {
    fn push(&mut self, p: &mut PageReport, f: Finding) -> bool {
        p.summary.count(&f);
        let cost = 640 + f.declaration.as_ref().map_or(0, |s| s.len() * 6);
        if p.findings.len() < self.per_page && self.remaining >= cost {
            self.remaining -= cost;
            p.findings.push(f);
            return true;
        }
        // All layout findings occupy the same slot. Retain the first example
        // of a lost barcode even when preceding losses filled the page.
        p.summary.omitted += 1;
        if f.barcode_lost()
            && (self.require_all_missing || p.summary.outside_barcodes == 1)
            && let Some(slot) = p
                .findings
                .iter_mut()
                .rev()
                .find(|x| x.element.is_some() && !x.barcode_lost())
        {
            *slot = f;
            return true;
        }
        false
    }
}

/// Prepare once and inspect unclipped content for a specific export target.
/// Consume the report (including its summary), not just the first finding.
/// The caller owns delivery policy. Existing conversion defaults are unchanged.
///
/// ```
/// use labelize::job::{prepare_with_report, AnalysisTarget, JobOptions};
/// let result=prepare_with_report(b"N\nq384\nQ256,24\nLO2,2,10,10\nP1\n",
///     &JobOptions::default(), &AnalysisTarget::default())?;
/// assert_eq!(result.report().pages[0].width,384);
/// assert_eq!(result.report().summary.warnings,0);
/// # Ok::<(),labelize::job::JobError>(())
/// ```
pub fn prepare_with_report(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
) -> Result<AnalyzedJob, JobError> {
    analyze(bytes, options, target, &mut Trace::active())
}

pub(super) fn analyze(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
    trace: &mut Trace,
) -> Result<AnalyzedJob, JobError> {
    target
        .output
        .validate(target.pdf)
        .map_err(|source| JobError {
            code: "options.invalid",
            page: None,
            bytes: None,
            source,
        })?;
    if target.max_details == 0 || target.detail_bytes == 0 {
        return Err(JobError::new(
            "options.invalid",
            "Diagnostic limits must be positive",
        ));
    }
    let job = prepare_traced(bytes, options, false, trace)?;
    // Reject invalid sizes anywhere in a job before laying out the first label.
    let sizes = job
        .pages()
        .iter()
        .map(|p| p.output_size(target.output.scale))
        .collect::<Result<Vec<_>, _>>()?;
    let mut report = JobReportV2 {
        version: 2,
        language: job.language(),
        complete: options.framing.requires_complete(job.language()),
        pages: Vec::with_capacity(job.pages.len()),
        summary: ReportSummary::default(),
    };
    let mut budget = Budget {
        per_page: target.max_details.min(MAX_DETAILS),
        remaining: target.detail_bytes.min(DETAIL_BUDGET),
        require_all_missing: trace.verify_integrity,
    };
    let mut proofs = Vec::new();
    let mut work = coverage::composition::Work::default();
    for (source, (width, height)) in job.pages().iter().zip(sizes) {
        let g = *source.geometry();
        let mut page = PageReport {
            number: source.number,
            format: source.format,
            copy: source.copy,
            copies: source.copies,
            geometry: g,
            width,
            height,
            findings: Vec::new(),
            summary: ReportSummary::default(),
        };
        // Reserve part of the same detail budget for lost source fields.
        // They cannot be inferred from layout, even if the page has other ink.
        let omissions = source.omissions.len();
        if trace.verify_integrity {
            budget.per_page = target
                .max_details
                .min(MAX_DETAILS)
                .checked_sub(omissions)
                .ok_or_else(|| insufficient(source))?;
            budget.remaining = budget
                .remaining
                .checked_sub(omissions * 256)
                .ok_or_else(|| insufficient(source))?;
        }
        for d in source.diagnostics() {
            if !budget.push(&mut page, Finding::from_parser(d)) && d.severity == Severity::Warning {
                let mut err = JobError::new(
                    "limit.exceeded",
                    "Review details exceed the job limit. Split the input.",
                );
                err.page = Some(page.number);
                err.bytes = d.bytes.clone();
                return Err(err);
            }
        }
        let before = page.summary.warnings;
        let drawer = g.drawer_options(target.antialias);
        let vector = target.output.mode == OutputMode::Vector;
        let mut review = trace
            .verify_quality
            .then(|| coverage::composition::Review::new(&mut work, trace.track_fields));
        coverage::inspect(
            source.label(),
            &drawer,
            &options.text,
            vector,
            review.as_mut(),
            |loss| {
                budget.push(&mut page, Finding::loss(source.number, loss));
            },
        )
        .and_then(|()| {
            if let Some(check) = review {
                proofs.push(check.finish(
                    source.label(),
                    &drawer,
                    &options.text,
                    vector,
                    MAX_DETAILS,
                )?);
            }
            Ok(())
        })
        .map_err(|source_error| JobError {
            code: if work.exhausted {
                "limit.exceeded"
            } else {
                "layout.invalid"
            },
            page: Some(source.number),
            bytes: if trace.verify_quality {
                source.source_bytes()
            } else {
                None
            },
            source: source_error,
        })?;
        if trace.verify_integrity
            && (page.summary.outside_barcodes
                != page.findings.iter().filter(|f| f.barcode_lost()).count()
                || (page.summary.warnings > 0 && page.findings.is_empty()))
        {
            return Err(insufficient(source));
        }
        if options.media == MediaPolicy::Fixed
            && omissions == 0
            && page.summary.warnings == before
            && (g.declared_width_mm.is_some_and(|w| w > g.width_mm)
                || g.declared_height_mm.is_some_and(|h| h > g.height_mm))
        {
            budget.push(
                &mut page,
                Finding::from_parser(&Diagnostic {
                    code: "media.size_difference",
                    severity: Severity::Info,
                    page: source.number,
                    bytes: None,
                    declaration: None,
                    message: "The declared media exceeds the fixed paper. All content fits.",
                }),
            );
        }
        report.summary.add(page.summary);
        report.pages.push(page);
    }
    Ok(AnalyzedJob {
        job,
        report,
        detail_left: budget.remaining,
        proofs,
    })
}

fn insufficient(page: &PreparedPage) -> JobError {
    let mut e = JobError::new(
        "limit.exceeded",
        "Review details exceed the job limit. Split the input.",
    );
    e.page = Some(page.number);
    e.bytes = page
        .omissions
        .first()
        .map(|o| o.bytes.clone())
        .or_else(|| page.source_bytes());
    e
}

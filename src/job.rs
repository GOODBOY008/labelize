//! Prepare complete printer jobs for an embedded consumer or a capture server.
//!
//! This API has no network or file system dependencies. Each call owns a fresh
//! printer. The caller decides how to display diagnostics and commit output.
//!
//! ```
//! use labelize::job::{prepare, JobOptions, Source};
//! let job = prepare(b"N\nq384\nQ256,24\nLO16,16,80,24\nP1\n", &JobOptions::default())?;
//! let page = &job.pages()[0];
//! assert_eq!(page.geometry().width_source, Source::Declared);
//! assert_eq!(page.geometry().size(), (384, 256));
//! # Ok::<(), labelize::job::JobError>(())
//! ```
use crate::elements::label_element::LabelElement;
use crate::parsers::ParsePolicy;
use crate::{DrawerOptions, LabelInfo, LabelizeError, Language, TextOptions};
use std::ops::Range;

pub mod coverage;
mod reasons;
mod source;
pub use reasons::MediaReason;
pub(crate) use source::ScanError;
mod verification;
pub(crate) use report::MAX_DETAILS;
pub use verification::{
    prepare_with_integrity, prepare_with_integrity_and_copies, BarcodeOmission, FailureContext,
    IntegrityError, IntegrityPage, IntegrityReport, VerifiedJob,
};
mod fields;
mod integrity;
mod quality;
pub use fields::{prepare_with_field_layout, FieldConstraint, FieldPlacement};
mod quantity;
pub(crate) use integrity::PrintPlan;
pub use quality::{
    prepare_with_layout_guard, prepare_with_quality, BarcodeImpact, CheckedJob, QualityFinding,
    QualityPage, QualityReport,
};
pub use quantity::{Batch, CopyPolicy};
use std::sync::Arc;
mod report;
pub use report::{
    prepare_with_report, AnalysisTarget, AnalyzedJob, ElementKind, Evidence, Finding, JobReportV2,
    PageReport, ReportSummary, Visibility,
};

/// How to treat a format left open at the end of the input.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Framing {
    #[default]
    Complete,
    /// Use the language's normal file-preview rules.
    Preview,
    /// Preserve the historical desktop policy (strict ZPL, file rules elsewhere).
    Compatible,
}

impl Framing {
    fn requires_complete(self, language: Language) -> bool {
        match self {
            Self::Complete => true,
            Self::Preview => false,
            Self::Compatible => language == Language::Zpl,
        }
    }
}

/// How the effective canvas is selected. This does not change field coordinates.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MediaPolicy {
    #[default]
    Follow,
    /// Override both axes. Inspect warnings before delivering output.
    Fixed,
    /// Use the historical desktop rules, ignoring EPL paper commands.
    Compatible,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobLimits {
    pub input_bytes: usize,
    /// Includes copies expanded by the parser.
    pub pages: usize,
    pub page_pixels: u64,
    pub output_pixels: u64,
}

impl Default for JobLimits {
    fn default() -> Self {
        Self {
            input_bytes: 64 * 1024 * 1024,
            pages: 1000,
            page_pixels: 16 * 1024 * 1024,
            output_pixels: 64 * 1024 * 1024,
        }
    }
}

/// The configured dimensions are fallbacks in follow mode and overrides in fixed mode.
#[derive(Clone)]
pub struct JobOptions {
    pub language: Option<Language>,
    pub dpmm: i32,
    pub width_mm: f64,
    pub height_mm: f64,
    pub framing: Framing,
    pub media: MediaPolicy,
    pub limits: JobLimits,
    /// Pin the virtual printer clock for repeatable preview, delivery and recovery.
    /// Milliseconds since the Unix epoch, UTC. Omit for live printer time.
    pub clock_unix_ms: Option<i64>,
    pub text: TextOptions,
}

impl Default for JobOptions {
    fn default() -> Self {
        Self {
            language: None,
            dpmm: 8,
            width_mm: crate::DEFAULT_LABEL_WIDTH_MM,
            height_mm: crate::DEFAULT_LABEL_HEIGHT_MM,
            framing: Framing::Complete,
            media: MediaPolicy::Follow,
            limits: JobLimits::default(),
            text: TextOptions::default(),
            clock_unix_ms: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum Source {
    Declared,
    Inherited,
    Fallback,
    Fixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum Severity {
    Info,
    Warning,
}

/// Page numbers start at one. Byte ranges are zero-based and end-exclusive.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub page: usize,
    pub bytes: Option<Range<usize>>,
    pub message: &'static str,
    /// Only present for a malformed media declaration, truncated to a bounded excerpt.
    pub declaration: Option<String>,
}

#[derive(Debug, thiserror::Error)]
#[error("{source}")]
pub struct JobError {
    pub code: &'static str,
    pub page: Option<usize>,
    pub bytes: Option<Range<usize>>,
    #[source]
    pub source: LabelizeError,
}

impl JobError {
    fn new(code: &'static str, reason: &str) -> Self {
        Self {
            code,
            page: None,
            bytes: None,
            source: LabelizeError::Parse(reason.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct PageGeometry {
    pub dpmm: i32,
    pub width_mm: f64,
    pub height_mm: f64,
    pub width_source: Source,
    pub height_source: Source,
    pub declared_width_mm: Option<f64>,
    pub declared_height_mm: Option<f64>,
    pub width_dots: u32,
    pub height_dots: u32,
}

impl PageGeometry {
    pub fn size(&self) -> (u32, u32) {
        (self.width_dots, self.height_dots)
    }
    pub fn drawer_options(&self, antialias: bool) -> DrawerOptions {
        DrawerOptions {
            label_width_mm: self.width_mm,
            label_height_mm: self.height_mm,
            dpmm: self.dpmm,
            antialias,
            ..Default::default()
        }
    }
}

/// A page in print order, already expanded exactly once where supported.
#[derive(Clone, Debug)]
pub struct PreparedPage {
    pub number: usize,
    /// One-based index of the printable format before copy expansion.
    pub format: usize,
    pub copy: usize,
    pub copies: usize,
    source_bytes: Option<Range<usize>>,
    omissions: Vec<BarcodeOmission>,
    quality: Arc<[QualityFinding]>,
    commands: Arc<[(usize, Range<usize>)]>,
    geometry: PageGeometry,
    label: Arc<LabelInfo>,
    batch: Batch,
    diagnostics: Vec<Diagnostic>,
    media_reason: Option<(usize, MediaReason)>,
    limits: JobLimits,
}

impl PreparedPage {
    /// Original format bytes, shared by all copies. End offsets are exclusive.
    pub fn source_bytes(&self) -> Option<Range<usize>> {
        self.source_bytes.clone()
    }
    /// Grouping of a declared batch. ZPL retains the copies already
    /// expanded by its parser and is never multiplied again.
    pub fn batch(&self) -> Batch {
        self.batch
    }

    pub fn geometry(&self) -> &PageGeometry {
        &self.geometry
    }
    pub fn label(&self) -> &LabelInfo {
        &self.label
    }
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
    /// Validate a scaled raster before allocating a buffer. PDF keeps the source size.
    pub fn output_size(&self, scale: f64) -> Result<(u32, u32), JobError> {
        let (w, h) = self.geometry.size();
        let width = (f64::from(w) * scale).ceil();
        let height = (f64::from(h) * scale).ceil();
        if !scale.is_finite()
            || width < 1.
            || height < 1.
            || width > 32000.
            || height > 32000.
            || width * height > self.limits.output_pixels as f64
        {
            let mut error = JobError::new(
                "limit.exceeded",
                "canvas exceeds source or output pixel limits",
            );
            error.page = Some(self.number);
            error.bytes = self.source_bytes();
            return Err(error);
        }
        Ok((width as u32, height as u32))
    }
    pub fn into_label(self) -> LabelInfo {
        Arc::unwrap_or_clone(self.label)
    }
}

#[derive(Debug)]
pub struct PreparedJob {
    language: Language,
    pages: Vec<PreparedPage>,
}

impl PreparedJob {
    pub fn language(&self) -> Language {
        self.language
    }
    pub fn pages(&self) -> &[PreparedPage] {
        &self.pages
    }
    pub fn into_pages(self) -> Vec<PreparedPage> {
        self.pages
    }
    pub fn diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        self.pages.iter().flat_map(|p| p.diagnostics())
    }
}

// Parsers record provenance as they consume commands. Re-scanning bytes would
// misinterpret embedded images, custom command delimiters and stored formats.
#[derive(Default)]
pub(crate) struct PageTrace {
    pub batch: Option<Batch>,
    /// Set-specific printer fields. Identical copies within a set still share one IR.
    pub additional_sets: Vec<LabelInfo>,
    pub source_bytes: Option<Range<usize>>,
    /// One-based printable format for parsers with an explicit print plan.
    pub format: usize,
    pub omitted_pdf417: Vec<BarcodeOmission>,
    pub quality: Vec<QualityFinding>,
    pub commands: Vec<(usize, Range<usize>)>,
    pub width_inherited: bool,
    pub height_inherited: bool,
    pub copy: usize,
    pub copies: usize,
    pub diagnostics: Vec<Diagnostic>,
    media_reason: Option<(usize, MediaReason)>,
}

#[derive(Default)]
pub(crate) struct Trace {
    quantities: quantity::Quantities,
    pub enabled: bool,
    pub detailed_preview: bool,
    pub verify_integrity: bool,
    pub verify_quality: bool,
    pub track_fields: bool,
    pub parsed_pages: Option<usize>,
    // A barcode command may be accepted but produce no element. Keep only
    // the first unresolved field in the current printer buffer.
    pub omitted_barcode: Option<Range<usize>>,
    pub clock: Option<chrono::DateTime<chrono::Utc>>,
    pub pages: Vec<PageTrace>,
    pub cursor: source::Cursor,
}

impl Trace {
    pub fn active() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }
    /// Freeze a single virtual time for all fields in a printer stream.
    pub fn timestamp(&self) -> chrono::NaiveDateTime {
        self.clock.unwrap_or_else(chrono::Utc::now).naive_utc()
    }
    pub fn page(&mut self, index: usize) -> &mut PageTrace {
        if self.pages.len() <= index {
            self.pages.resize_with(index + 1, PageTrace::default);
        }
        &mut self.pages[index]
    }
    pub fn warn(
        &mut self,
        index: usize,
        code: &'static str,
        bytes: Option<Range<usize>>,
        message: &'static str,
    ) {
        if self.enabled {
            self.page(index).diagnostics.push(Diagnostic {
                page: index + 1,
                code,
                bytes,
                severity: Severity::Warning,
                message,
                declaration: None,
            });
        }
    }
}

fn axis(declared: Option<f64>, configured: f64, inherited: bool, fixed: bool) -> (f64, Source) {
    match (fixed, declared) {
        (true, _) => (configured, Source::Fixed),
        (_, Some(value)) => (
            value,
            if inherited {
                Source::Inherited
            } else {
                Source::Declared
            },
        ),
        (_, None) => (configured, Source::Fallback),
    }
}

fn page_geometry(
    label: &LabelInfo,
    meta: &PageTrace,
    opts: &JobOptions,
) -> Result<PageGeometry, JobError> {
    let fixed = opts.media == MediaPolicy::Fixed;
    let (width_mm, width_source) = axis(
        label.label_width_mm,
        opts.width_mm,
        meta.width_inherited,
        fixed,
    );
    let (height_mm, height_source) = axis(
        label.label_height_mm,
        opts.height_mm,
        meta.height_inherited,
        fixed,
    );
    let (width_dots, height_dots) =
        crate::output::checked_canvas(width_mm, height_mm, opts.dpmm, 1.).map_err(|source| {
            JobError {
                code: "limit.exceeded",
                page: None,
                bytes: None,
                source,
            }
        })?;
    if u64::from(width_dots) * u64::from(height_dots) > opts.limits.page_pixels {
        return Err(JobError::new(
            "limit.exceeded",
            "canvas exceeds job pixel limit",
        ));
    }
    Ok(PageGeometry {
        dpmm: opts.dpmm,
        width_mm,
        height_mm,
        width_source,
        height_source,
        declared_width_mm: label.label_width_mm,
        declared_height_mm: label.label_height_mm,
        width_dots,
        height_dots,
    })
}

fn check_clipping(page: &mut PreparedPage) {
    let g = &page.geometry;
    let risk = g.declared_width_mm.is_some_and(|w| w > g.width_mm)
        || g.declared_height_mm.is_some_and(|h| h > g.height_mm);
    // Report a definite clip only for primitives whose bounds are unambiguous.
    let clipped = page.label.elements.iter().any(|el| match el {
        LabelElement::GraphicBox(b)
            if !b.position.automatic_position
                && !b.position.calculate_from_bottom
                && !b.position.from_bottom =>
        {
            b.position.x < 0
                || b.position.y < 0
                || i64::from(b.position.x) + i64::from(b.width.max(b.border_thickness))
                    > i64::from(g.width_dots)
                || i64::from(b.position.y) + i64::from(b.height.max(b.border_thickness))
                    > i64::from(g.height_dots)
        }
        _ => false,
    });
    if risk || clipped {
        let (code, message) = if clipped {
            ("media.clipped", "A graphic extends outside the fixed page.")
        } else {
            (
                "media.clip_risk",
                "The declared media exceeds the fixed page. Check for clipping.",
            )
        };
        page.diagnostics.push(Diagnostic {
            code,
            severity: Severity::Warning,
            page: page.number,
            bytes: None,
            message,
            declaration: None,
        });
    }
}

/// Parse a self-contained job, resolve each page and check limits before painting.
/// Existing file/HTTP entry points retain their previous parsing defaults.
pub fn prepare(bytes: &[u8], options: &JobOptions) -> Result<PreparedJob, JobError> {
    prepare_impl(bytes, options, true)
}

fn prepare_impl(
    bytes: &[u8],
    options: &JobOptions,
    legacy_clipping: bool,
) -> Result<PreparedJob, JobError> {
    prepare_traced(bytes, options, legacy_clipping, &mut Trace::active())
}

fn prepare_traced(
    bytes: &[u8],
    options: &JobOptions,
    legacy_clipping: bool,
    trace: &mut Trace,
) -> Result<PreparedJob, JobError> {
    let limits = options.limits;
    let hard = JobLimits::default();
    if bytes.len() > limits.input_bytes.min(hard.input_bytes) {
        return Err(JobError::new(
            "limit.exceeded",
            "Print job exceeds input byte limit",
        ));
    }
    if options.dpmm <= 0
        || [options.width_mm, options.height_mm]
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.)
        || limits.pages == 0
        || limits.page_pixels == 0
        || limits.output_pixels == 0
    {
        return Err(JobError::new(
            "options.invalid",
            "Invalid job limits, dimensions or resolution",
        ));
    }
    let language = options
        .language
        .unwrap_or_else(|| crate::detect_language(bytes));
    trace.detailed_preview = !legacy_clipping && options.framing == Framing::Preview;
    if let Some(ms) = options.clock_unix_ms {
        trace.clock =
            Some(chrono::DateTime::from_timestamp_millis(ms).ok_or_else(|| {
                JobError::new("options.invalid", "Invalid virtual clock timestamp")
            })?);
    }
    let policy = ParsePolicy {
        zpl_fields: crate::ZplFieldMode::Printer,
        max_labels: Some(limits.pages.min(hard.pages)),
        require_complete: options.framing.requires_complete(language),
        epl_origin: if options.media == MediaPolicy::Compatible {
            crate::EplOrigin::Legacy
        } else {
            crate::EplOrigin::Centered
        },
        use_declared_dimensions: options.media != MediaPolicy::Compatible
            || language != Language::Epl,
        ignore_invalid_media: options.media == MediaPolicy::Fixed,
    };
    let labels = language
        .parse_with_policy(bytes, options.dpmm, options.text.clone(), policy, trace)
        .map_err(|source| JobError {
            code: trace.cursor.code.unwrap_or("job.invalid"),
            page: trace.cursor.page.map(|page| page + trace.quantities.extra),
            bytes: trace.cursor.bytes.clone(),
            source,
        })?;
    // ZPL has already reconciled its batches. The other frontends record
    // quantity at each actual print boundary, independently of rendering.
    let expected = trace.cursor.completed + trace.quantities.extra;
    trace.parsed_pages.get_or_insert(expected);
    if labels.is_empty() {
        return Err(JobError::new("job.empty", "No labels found"));
    }
    if labels.len() + trace.quantities.extra > limits.pages.min(hard.pages) {
        return Err(JobError::new(
            "limit.exceeded",
            "Print job exceeds label limit",
        ));
    }
    let mut pages = Vec::with_capacity(labels.len());
    let mut format = 0;
    for (i, mut label) in labels.into_iter().enumerate() {
        let meta = trace
            .pages
            .get_mut(i)
            .map(std::mem::take)
            .unwrap_or_default();
        if meta.format != 0 {
            format = meta.format;
        } else if meta.copy <= 1 {
            format += 1;
        }
        let geometry = page_geometry(&label, &meta, options).map_err(|mut e| {
            e.page = Some(pages.len() + 1);
            e.bytes = meta.source_bytes.clone();
            e
        })?;
        if options.media == MediaPolicy::Fixed {
            label.print_width = 0;
        }
        let batch = meta.batch.unwrap_or(Batch {
            sets: 1,
            copies_per_set: meta.copies.max(1),
        });
        let copies = batch.sets * batch.copies_per_set;
        let repeat = if meta.batch.is_some() { copies } else { 1 };
        let mut page = PreparedPage {
            number: pages.len() + 1,
            format,
            copy: meta.copy.max(1),
            copies,
            batch,
            source_bytes: meta.source_bytes,
            omissions: meta.omitted_pdf417,
            quality: meta.quality.into(),
            commands: meta.commands.into(),
            diagnostics: meta.diagnostics,
            media_reason: meta.media_reason,
            geometry,
            label: Arc::new(label),
            limits: JobLimits {
                output_pixels: limits.output_pixels.min(hard.output_pixels),
                ..limits
            },
        };
        page.output_size(1.)?;
        if legacy_clipping && options.media == MediaPolicy::Fixed {
            check_clipping(&mut page);
        }
        // Share the actual field data even for image-heavy labels.
        for diagnostic in &mut page.diagnostics {
            diagnostic.page = page.number;
        }
        pages.push(page);
        let mut sets = meta.additional_sets.into_iter();
        for copy in 2..=repeat {
            let mut next = pages.last().unwrap().clone();
            if (copy - 1) % batch.copies_per_set == 0
                && let Some(mut set) = sets.next()
            {
                if options.media == MediaPolicy::Fixed {
                    set.print_width = 0;
                }
                next.label = Arc::new(set);
            }
            next.copy = copy;
            next.number = pages.len() + 1;
            for diagnostic in &mut next.diagnostics {
                diagnostic.page = next.number;
            }
            pages.push(next);
        }
    }
    Ok(PreparedJob { language, pages })
}

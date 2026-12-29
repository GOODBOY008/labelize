//! Optional network printer for `labelize serve --printer-port`.
//!
//! Applications send raw printer jobs over TCP, as they would to a label
//! printer on port 9100. Recent labels are kept in memory for the
//! `/printer` page and its JSON API. Nothing is written to disk, and jobs do
//! not share downloaded fonts, graphics or stored formats.

use std::collections::{HashSet, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use labelize::job::{self, JobLimits, JobOptions};
use labelize::{
    detect_language, render_label_with_text_options, Language, OutputOptions, TextOptions,
};
use tokio::{
    io::AsyncReadExt,
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::timeout,
};

/// Silence that ends a job when the sender keeps the connection open.
const JOB_IDLE: Duration = Duration::from_secs(3);
/// Silence between jobs that closes the connection.
const CONNECTION_IDLE: Duration = Duration::from_secs(300);
const MAX_JOB_BYTES: usize = 8 * 1024 * 1024;
const MAX_JOB_LABELS: usize = 500;
const MAX_CONNECTIONS: usize = 8;
const MAX_HISTORY_BYTES: usize = 128 * 1024 * 1024;

#[derive(clap::Args)]
pub struct PrinterArgs {
    /// Accept raw printer jobs on this TCP port and show them at /printer (off by default)
    #[arg(long, value_name = "PORT", value_parser = clap::value_parser!(u16).range(1..))]
    printer_port: Option<u16>,

    /// Dots per mm of the network printer: 6, 8, 12, or 24
    #[arg(long, value_name = "N", default_value_t = 8, requires = "printer_port",
          value_parser = parse_dpmm)]
    printer_dpmm: i32,

    /// Media width in mm for jobs that do not declare one
    #[arg(long, value_name = "MM", default_value_t = labelize::DEFAULT_LABEL_WIDTH_MM,
          requires = "printer_port", value_parser = parse_mm)]
    printer_width: f64,

    /// Media height in mm for jobs that do not declare one
    #[arg(long, value_name = "MM", default_value_t = labelize::DEFAULT_LABEL_HEIGHT_MM,
          requires = "printer_port", value_parser = parse_mm)]
    printer_height: f64,

    /// Maximum recent labels (1-500), also limited to 128 MiB including source, PNGs and diagnostics
    #[arg(long, value_name = "N", default_value_t = 50, requires = "printer_port",
          value_parser = clap::value_parser!(u16).range(1..=500))]
    printer_history: u16,
    /// Expand declared EPL, TSPL, CPCL and DPL copies before capture
    #[arg(long, requires = "printer_port")]
    printer_declared_copies: bool,
}

fn parse_dpmm(value: &str) -> Result<i32, String> {
    match value.parse() {
        Ok(dpmm @ (6 | 8 | 12 | 24)) => Ok(dpmm),
        _ => Err("must be 6, 8, 12, or 24".into()),
    }
}

fn parse_mm(value: &str) -> Result<f64, String> {
    match value.parse::<f64>() {
        Ok(mm) if mm.is_finite() && mm > 0.0 => Ok(mm),
        _ => Err("must be a positive number".into()),
    }
}

impl PrinterArgs {
    /// The printer to run, or `None` unless `--printer-port` was given.
    pub fn into_printer(self, fonts: Option<labelize::FontRegistry>) -> Option<Printer> {
        let text = TextOptions::default();
        Some(Printer {
            port: self.printer_port?,
            copy_policy: if self.printer_declared_copies {
                job::CopyPolicy::Declared
            } else {
                job::CopyPolicy::Compatible
            },
            dpmm: self.printer_dpmm,
            width_mm: self.printer_width,
            height_mm: self.printer_height,
            keep: usize::from(self.printer_history),
            text: match fonts {
                Some(fonts) => text.with_font_registry(fonts),
                None => text,
            },
            history: Mutex::default(),
            rendering: Mutex::default(),
        })
    }
}

pub struct Printer {
    port: u16,
    copy_policy: job::CopyPolicy,
    dpmm: i32,
    width_mm: f64,
    height_mm: f64,
    keep: usize,
    text: TextOptions,
    history: Mutex<History>,
    /// Held while a job renders, so labels keep the order of their jobs.
    rendering: Mutex<()>,
}

#[derive(Default)]
struct History {
    last_job: u64,
    last_label: u64,
    /// Newest first.
    labels: VecDeque<Entry>,
    /// Only the renderer writes this queue. HTTP readers only see labels.
    pending: VecDeque<Entry>,
}

struct Entry {
    summary: Summary,
    summary_bytes: usize,
    png: Option<Bytes>,
    source: Bytes,
}

impl Entry {
    fn measure(&mut self) {
        // Charge serialized metadata outside the eviction scan. Fail closed
        // if the measurement fails.
        self.summary_bytes =
            serde_json::to_vec(&self.summary).map_or(MAX_HISTORY_BYTES + 1, |json| json.len());
    }
}

impl History {
    fn stage(&mut self, mut entry: Entry) {
        // Charge the maximum ID sizes before allocating public IDs.
        entry.summary.id = u64::MAX;
        entry.summary.job = u64::MAX;
        entry.measure();
        self.pending.push_front(entry);
        self.enforce_budget(MAX_HISTORY_BYTES);
    }

    fn publish(&mut self, keep: usize) {
        self.last_job += 1;
        while let Some(entry) = self.pending.pop_back() {
            self.insert(entry);
        }
        self.labels.truncate(keep);
    }

    fn insert(&mut self, mut entry: Entry) {
        self.last_label += 1;
        entry.summary.id = self.last_label;
        entry.summary.job = self.last_job;
        entry.measure();
        self.labels.push_front(entry);
    }

    fn enforce_budget(&mut self, budget: usize) {
        // Pending previews share the history budget. A transport failure
        // on a different connection can be published during rendering.
        let mut jobs = HashSet::new();
        let mut bytes = 0;
        for (index, entry) in self.pending.iter().chain(&self.labels).enumerate() {
            if jobs.insert(entry.summary.job) {
                bytes += entry.source.len();
            }
            bytes += entry.summary_bytes;
            bytes += entry.png.as_ref().map_or(0, Bytes::len);
            if bytes > budget {
                self.labels
                    .truncate(index.saturating_sub(self.pending.len()));
                self.pending.truncate(index);
                break;
            }
        }
    }
}

#[derive(Clone, serde::Serialize)]
struct Analysis {
    version: u32,
    #[serde(flatten)]
    page: job::PageReport,
}

/// Store just this page's evidence alongside job totals. Never duplicate a
/// whole multi-page report in every history entry.
#[derive(Clone, serde::Serialize)]
struct PageIntegrity {
    version: u32,
    input_complete: bool,
    expected_pages: usize,
    actual_pages: usize,
    missing_barcodes: usize,
    capacity_fields: usize,
    capacity_barcodes: usize,
    outside_barcodes: usize,
    details_complete: bool,
    page: job::IntegrityPage,
}

#[derive(Clone, serde::Serialize)]
struct PageQuality {
    version: u32,
    warnings: usize,
    missing_barcodes: usize,
    damaged_barcodes: usize,
    uncertain_barcodes: usize,
    page: job::QualityPage,
}

impl PageQuality {
    fn warnings(&self, messages: &mut Vec<&'static str>) {
        use job::QualityFinding::*;
        for finding in &self.page.findings {
            let message = match finding {
                BarcodeOccluded(_) => "Artwork changed a printed barcode. It may not scan.",
                QuietZoneIntrusion(_) => "Another mark enters a barcode's quiet zone.",
                CaptionOccluded(_) => "Part of a barcode caption was erased.",
                Uncertain(_) => "Check a possible conflict with a printed barcode.",
                CommandApproximate { .. } => "A printer command is only approximated.",
                _ => "Review this page's print quality details.",
            };
            if !messages.contains(&message) {
                messages.push(message);
            }
        }
        if self.damaged_barcodes > self.page.damaged_barcodes {
            messages.push("Another page contains a damaged barcode.");
        }
        if self.uncertain_barcodes > self.page.uncertain_barcodes {
            messages.push("Another page has a possible barcode conflict.");
        }
    }
}

#[derive(Clone, serde::Serialize)]
struct Rejection {
    version: u32,
    code: &'static str,
    #[serde(flatten)]
    context: Box<job::FailureContext>,
}

#[derive(Clone, serde::Serialize)]
struct Failure {
    #[serde(skip_serializing_if = "Option::is_none")]
    integrity: Option<Rejection>,
    error_code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_page: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_bytes: Option<std::ops::Range<usize>>,
}

impl Failure {
    fn new(code: &'static str, page: Option<usize>) -> Self {
        Self {
            integrity: None,
            error_code: code,
            error_page: page,
            error_bytes: None,
        }
    }
}

/// One received label, or a whole job that could not be drawn.
#[derive(Clone, serde::Serialize)]
struct Summary {
    id: u64,
    job: u64,
    /// Position within the job, starting at 1.
    label: usize,
    /// Labels in the job; 0 when the job could not be read.
    labels: usize,
    /// Unix time in milliseconds.
    received_at: u64,
    sender: String,
    language: &'static str,
    width_mm: Option<f64>,
    height_mm: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    geometry: Option<job::PageGeometry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    diagnostics: Vec<job::Diagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    copy: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    copies: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    batch: Option<job::Batch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    analysis: Option<Analysis>,
    #[serde(skip_serializing_if = "Option::is_none")]
    integrity: Option<PageIntegrity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quality: Option<PageQuality>,
    #[serde(flatten)]
    failure: Option<Failure>,
    error: Option<String>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Printer {
    pub async fn bind(&self, ip: IpAddr) -> std::io::Result<TcpListener> {
        TcpListener::bind((ip, self.port)).await
    }

    /// Accept connections until the process stops.
    pub async fn listen(self: Arc<Self>, listener: TcpListener) {
        let connections = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        loop {
            let permit = connections
                .clone()
                .acquire_owned()
                .await
                .expect("semaphore is never closed");
            match listener.accept().await {
                Ok((stream, peer)) => {
                    let printer = self.clone();
                    tokio::spawn(async move {
                        printer.receive(stream, peer.ip().to_string()).await;
                        drop(permit);
                    });
                }
                Err(e) => {
                    eprintln!("Printer: failed to accept a connection: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    }

    /// A job ends when the sender closes the connection or goes silent.
    async fn receive(self: Arc<Self>, mut stream: TcpStream, sender: String) {
        let mut job = Vec::new();
        let mut chunk = vec![0; 64 * 1024];
        loop {
            let idle = if job.is_empty() {
                CONNECTION_IDLE
            } else {
                JOB_IDLE
            };
            match timeout(idle, stream.read(&mut chunk)).await {
                Ok(Ok(0)) => {
                    self.print(job, &sender).await;
                    return;
                }
                Ok(Ok(read)) => {
                    if job.len() + read > MAX_JOB_BYTES {
                        let message = format!("Print job exceeds {} MiB", MAX_JOB_BYTES >> 20);
                        self.reject(&sender, detect_language(&job), &message);
                        return;
                    }
                    job.extend_from_slice(&chunk[..read]);
                }
                Ok(Err(error)) => {
                    // A reset can follow one or more valid labels. Do not
                    // publish the prefix as a successfully received job.
                    if !job.trim_ascii().is_empty() {
                        self.store_failed_job(
                            &sender,
                            detect_language(&job),
                            format!("Print job interrupted: {error}"),
                            job,
                            Failure::new("transport.interrupted", None),
                        );
                    }
                    return;
                }
                Err(_) if job.is_empty() => return,
                Err(_) => self.clone().print(std::mem::take(&mut job), &sender).await,
            }
        }
    }

    async fn print(self: Arc<Self>, job: Vec<u8>, sender: &str) {
        if job.trim_ascii().is_empty() {
            return;
        }
        let sender = sender.to_string();
        if let Err(e) = tokio::task::spawn_blocking(move || self.render(job, &sender)).await {
            eprintln!("Printer: job failed: {e}");
        }
    }

    fn render(&self, job: Vec<u8>, sender: &str) {
        self.render_with(job, sender, |label| {
            render_label_with_text_options(
                label.label(),
                label.geometry().drawer_options(false),
                OutputOptions::default(),
                false,
                self.text.clone(),
            )
        });
    }

    fn render_with(
        &self,
        job: Vec<u8>,
        sender: &str,
        mut draw: impl FnMut(&job::PreparedPage) -> Result<Vec<u8>, labelize::LabelizeError>,
    ) {
        let _one_at_a_time = lock(&self.rendering);
        // Discard any uncommitted entries if a renderer previously unwound.
        lock(&self.history).pending.clear();
        let language = detect_language(&job);
        let options = JobOptions {
            language: Some(language),
            dpmm: self.dpmm,
            text: self.text.clone(),
            width_mm: self.width_mm,
            height_mm: self.height_mm,
            limits: JobLimits {
                input_bytes: MAX_JOB_BYTES,
                pages: MAX_JOB_LABELS,
                ..Default::default()
            },
            ..Default::default()
        };
        let (verified, quality) = match job::prepare_with_quality(
            &job,
            &options,
            &job::AnalysisTarget::default(),
            self.copy_policy,
        ) {
            Ok(analyzed) => analyzed.into_parts(),
            Err(rejected) => {
                let e = rejected.error;
                return self.store_failed_job(
                    sender,
                    language,
                    diagnostic(e.source),
                    job,
                    Failure {
                        integrity: Some(Rejection {
                            version: 3,
                            code: e.code,
                            context: rejected.context,
                        }),
                        error_code: if e.code == "job.page_loss" {
                            "job.invalid"
                        } else {
                            e.code
                        },
                        error_page: e.page,
                        error_bytes: e.bytes,
                    },
                );
            }
        };
        let (prepared, report, integrity) = verified.into_parts();
        let labels = prepared.pages();
        println!(
            "Printer: {} label(s) from {sender} ({}, {} bytes)",
            labels.len(),
            language.name(),
            job.len()
        );

        let source = Bytes::from(job.into_boxed_slice());
        let received_at = unix_millis();
        // Encoding failures on a page beyond the history window still
        // invalidate the batch. Only stage the newest requested previews.
        let skip = labels.len().saturating_sub(self.keep);
        for (((label, page), facts), check) in labels
            .iter()
            .zip(report.pages)
            .zip(integrity.pages)
            .zip(quality.pages)
        {
            let geometry = *label.geometry();
            let png = match draw(label) {
                Ok(png) => Bytes::from(png),
                Err(e) => {
                    lock(&self.history).pending.clear();
                    return self.store_failed_job(
                        sender,
                        language,
                        diagnostic(e),
                        source,
                        Failure::new("render.failed", Some(label.number)),
                    );
                }
            };
            if label.number <= skip {
                continue;
            }
            let review = PageQuality {
                version: quality.version,
                warnings: quality.warnings,
                missing_barcodes: quality.missing_barcodes,
                damaged_barcodes: quality.damaged_barcodes,
                uncertain_barcodes: quality.uncertain_barcodes,
                page: check,
            };
            // Keep old media diagnostics intact. The readable list also
            // includes layout warnings, once per distinct message.
            let mut warnings: Vec<_> = label.diagnostics().iter().map(|d| d.message).collect();
            if !facts.omissions.is_empty() {
                warnings.push("Missing PDF417 barcode. The data did not fit the requested symbol.");
            } else if integrity.capacity_barcodes > 0 {
                warnings.push("Other pages in this job have missing PDF417 barcodes.");
            }
            for finding in &page.findings {
                if finding.severity == job::Severity::Warning
                    && !warnings.contains(&finding.message)
                {
                    warnings.push(finding.message);
                }
            }
            review.warnings(&mut warnings);
            if page.summary.omitted > 0 && page.summary.warnings > 0 {
                warnings.push("Additional warnings are included in the page totals.");
            }
            lock(&self.history).stage(Entry {
                summary_bytes: 0,
                summary: Summary {
                    id: 0,
                    job: 0,
                    label: label.number,
                    labels: labels.len(),
                    received_at,
                    sender: sender.to_string(),
                    language: language.name(),
                    width_mm: Some(geometry.width_mm),
                    height_mm: Some(geometry.height_mm),
                    warnings,
                    geometry: Some(geometry),
                    diagnostics: label.diagnostics().to_vec(),
                    copy: Some(label.copy),
                    copies: Some(label.copies),
                    batch: (self.copy_policy == job::CopyPolicy::Declared).then(|| label.batch()),
                    integrity: Some(PageIntegrity {
                        version: integrity.version,
                        input_complete: integrity.input_complete,
                        expected_pages: integrity.expected_pages,
                        actual_pages: integrity.actual_pages,
                        missing_barcodes: integrity.missing_barcodes,
                        capacity_fields: integrity.capacity_fields,
                        capacity_barcodes: integrity.capacity_barcodes,
                        outside_barcodes: integrity.outside_barcodes,
                        details_complete: integrity.details_complete,
                        page: facts,
                    }),
                    quality: Some(review),
                    analysis: Some(Analysis {
                        version: report.version,
                        page,
                    }),
                    failure: None,
                    error: None,
                },
                png: Some(png),
                source: source.clone(),
            });
        }
        lock(&self.history).publish(self.keep);
    }

    fn reject(&self, sender: &str, language: Language, message: &str) {
        self.store_failed_job(
            sender,
            language,
            message.to_string(),
            Vec::new(),
            Failure::new("limit.exceeded", None),
        );
    }

    fn store_failed_job(
        &self,
        sender: &str,
        language: Language,
        error: String,
        source: impl Into<Bytes>,
        failure: Failure,
    ) {
        // Parser errors may quote private data. Log only stable codes.
        println!(
            "Printer: job from {sender} not drawn ({}) {}",
            language.name(),
            failure.error_code
        );
        let mut history = lock(&self.history);
        history.last_job += 1;
        history.insert(Entry {
            summary_bytes: 0,
            summary: Summary {
                id: 0,
                job: 0,
                label: 1,
                labels: 0,
                received_at: unix_millis(),
                sender: sender.to_string(),
                language: language.name(),
                width_mm: None,
                height_mm: None,
                warnings: Vec::new(),
                geometry: None,
                diagnostics: vec![],
                copy: None,
                copies: None,
                batch: None,
                integrity: None,
                analysis: None,
                quality: None,
                failure: Some(failure),
                error: Some(error),
            },
            png: None,
            source: source.into(),
        });
        history.labels.truncate(self.keep);
        history.enforce_budget(MAX_HISTORY_BYTES);
    }

    /// The `/printer` page and its API.
    pub fn routes(self: Arc<Self>) -> Router {
        Router::new()
            .route("/printer", get(page))
            .route("/printer/labels", get(list).delete(clear))
            .route("/printer/labels/{id}/image", get(image))
            .route("/printer/labels/{id}/source", get(source))
            .with_state(self)
    }
}

// Some errors quote input fields. Keep the polled JSON list small even
// when a job contains a very large invalid field.
fn diagnostic(error: labelize::LabelizeError) -> String {
    let message = error.to_string();
    if message.len() > 1024 {
        format!("{}…", &message[..message.floor_char_boundary(1024)])
    } else {
        message
    }
}

fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

const NO_STORE: (header::HeaderName, &str) = (header::CACHE_CONTROL, "no-store");
const NO_SNIFF: (header::HeaderName, &str) = (header::X_CONTENT_TYPE_OPTIONS, "nosniff");

async fn page() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        include_str!("printer.html"),
    )
}

async fn list(State(printer): State<Arc<Printer>>) -> impl IntoResponse {
    // Serialize the typed pages directly, avoiding a second tree of JSON values.
    #[derive(serde::Serialize)]
    struct Listing {
        port: u16,
        dpmm: i32,
        history: usize,
        labels: Vec<Summary>,
    }
    let labels = lock(&printer.history)
        .labels
        .iter()
        .map(|entry| entry.summary.clone())
        .collect();
    (
        [NO_STORE],
        Json(Listing {
            port: printer.port,
            dpmm: printer.dpmm,
            history: printer.keep,
            labels,
        }),
    )
}

async fn clear(State(printer): State<Arc<Printer>>) -> StatusCode {
    lock(&printer.history).labels.clear();
    StatusCode::NO_CONTENT
}

async fn image(State(printer): State<Arc<Printer>>, Path(id): Path<u64>) -> Response {
    let png = lock(&printer.history)
        .labels
        .iter()
        .find(|entry| entry.summary.id == id)
        .and_then(|entry| entry.png.clone());
    match png {
        Some(png) => ([(header::CONTENT_TYPE, "image/png"), NO_STORE], png).into_response(),
        None => (StatusCode::NOT_FOUND, "Label not found").into_response(),
    }
}

/// The exact bytes of the job that contained the label.
async fn source(State(printer): State<Arc<Printer>>, Path(id): Path<u64>) -> Response {
    let source = lock(&printer.history)
        .labels
        .iter()
        .find(|entry| entry.summary.id == id)
        .map(|entry| entry.source.clone());
    match source {
        Some(source) => (
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                NO_STORE,
                NO_SNIFF,
            ],
            source,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "Label not found").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cli, Commands};
    use clap::Parser;

    fn serve(options: &[&str]) -> (String, Option<Printer>) {
        let cli = Cli::try_parse_from(
            ["labelize", "serve"]
                .into_iter()
                .chain(options.iter().copied()),
        )
        .unwrap();
        let Commands::Serve { host, printer, .. } = cli.command else {
            unreachable!()
        };
        (host, printer.into_printer(None))
    }

    #[test]
    fn only_printer_mode_changes_the_default_bind_address() {
        assert_eq!(serve(&[]).0, "0.0.0.0");
        assert_eq!(serve(&["--printer-port", "9100"]).0, "127.0.0.1");
        assert_eq!(
            serve(&["--host", "0.0.0.0", "--printer-port", "9100"]).0,
            "0.0.0.0"
        );
    }

    #[test]
    fn a_late_encoding_failure_cannot_publish_a_successful_prefix() {
        let printer = serve(&["--printer-port", "9100"]).1.unwrap();
        let data = b"^XA^PW64^LL64^FO4,4^GB8,8,2^FS^PQ2^XZ";
        printer.render_with(data.to_vec(), "sender", |page| {
            let history = lock(&printer.history);
            assert!(history.labels.is_empty());
            assert_eq!(history.pending.len(), page.number - 1);
            if page.number == 2 {
                return Err(labelize::LabelizeError::Parse("injected failure".into()));
            }
            Ok(vec![1, 2, 3])
        });
        {
            let history = lock(&printer.history);
            assert!(history.pending.is_empty());
            assert_eq!(history.labels.len(), 1);
            let failure = &history.labels[0];
            assert_eq!(failure.summary.id, 1);
            assert_eq!(failure.summary.labels, 0);
            assert!(failure.png.is_none());
            assert_eq!(failure.source.as_ref(), data);
            assert_eq!(
                failure.summary.failure.as_ref().unwrap().error_page,
                Some(2)
            );
        }
        printer.render(data.to_vec(), "sender");
        let history = lock(&printer.history);
        assert_eq!(history.labels.len(), 3);
        assert_eq!(history.labels[0].summary.label, 2);
        assert_eq!(history.labels[1].summary.label, 1);
    }

    #[test]
    fn failure_on_a_page_older_than_the_window_also_prevents_publication() {
        let printer = serve(&["--printer-port", "9100", "--printer-history", "1"])
            .1
            .unwrap();
        printer.render_with(
            b"^XA^PW64^LL64^FO4,4^GB8,8,2^FS^PQ2^XZ".to_vec(),
            "sender",
            |page| {
                if page.number == 1 {
                    return Err(labelize::LabelizeError::Render("injected failure".into()));
                }
                Ok(vec![1])
            },
        );
        let h = lock(&printer.history);
        assert_eq!(h.labels.len(), 1);
        assert!(h.labels[0].png.is_none());
        assert!(h.labels[0].summary.quality.is_none());
        assert_eq!(
            h.labels[0].summary.failure.as_ref().unwrap().error_page,
            Some(1)
        );
    }

    #[test]
    fn staged_pages_and_published_entries_share_one_limit() {
        let printer = serve(&["--printer-port", "9100"]).1.unwrap();
        let job = b"^XA^PW64^LL64^FO4,4^GB8,8,2^FS^PQ3^XZ";
        printer.render(b"^XA^FDold^FS".to_vec(), "sender");
        printer.render_with(job.to_vec(), "sender", |page| {
            if page.number == 3 {
                let mut h = lock(&printer.history);
                assert_eq!((h.pending.len(), h.labels.len()), (2, 1));
                let staged = job.len()
                    + h.pending
                        .iter()
                        .map(|e| e.summary_bytes + e.png.as_ref().unwrap().len())
                        .sum::<usize>();
                h.enforce_budget(staged);
                assert_eq!((h.pending.len(), h.labels.len()), (2, 0));
                h.enforce_budget(staged - 1);
                assert_eq!(h.pending.len(), 1);
                assert_eq!(h.pending[0].summary.label, 2);
            }
            Ok(vec![0; 256])
        });
        let h = lock(&printer.history);
        assert!(h.pending.is_empty());
        assert_eq!(
            h.labels.iter().map(|e| e.summary.label).collect::<Vec<_>>(),
            [3, 2]
        );
    }

    #[test]
    fn history_charges_each_png_but_only_one_source_per_job() {
        let printer = serve(&["--printer-port", "9100"]).1.unwrap();
        let job = b"^XA^PW64^LL64^FO4,4^GB8,8,2^FS^PQ2^XZ";
        printer.render(b"^XA^FDpartial^FS".to_vec(), "sender");
        printer.render(job.to_vec(), "sender");
        let mut history = lock(&printer.history);
        assert_eq!(history.labels.len(), 3);
        let png = history.labels[0].png.as_ref().unwrap().len();
        let metadata = history
            .labels
            .iter()
            .take(2)
            .map(|entry| {
                assert!(entry.summary.analysis.is_some());
                assert_eq!(
                    entry.summary_bytes,
                    serde_json::to_vec(&entry.summary).unwrap().len()
                );
                entry.summary_bytes
            })
            .sum::<usize>();
        let both = job.len() + 2 * png + metadata;
        history.enforce_budget(both);
        // The failed job has no PNG but its captured bytes still cost space.
        assert_eq!(history.labels.len(), 2);
        history.enforce_budget(both - 1);
        assert_eq!(history.labels.len(), 1);
        assert_eq!(history.labels[0].summary.label, 2);
        assert_eq!(history.labels[0].source.as_ref(), job);
    }
}

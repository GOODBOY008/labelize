//! Optional network printer for `labelize serve --printer-port`.
//!
//! Applications send raw printer jobs over TCP, as they would to a label
//! printer on port 9100. Every label is rendered and kept in memory for the
//! `/printer` page and its JSON API. Nothing is written to disk, and jobs do
//! not share downloaded fonts, graphics or stored formats.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use labelize::{
    detect_language, parse_labels_with_text_options, render_label_with_text_options, DrawerOptions,
    LabelInfo, LabelizeError, Language, OutputOptions, TextOptions, ZplParseOptions, ZplParser,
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
const MAX_CONNECTIONS: usize = 32;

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

    /// Number of recent labels kept in memory (1-500)
    #[arg(long, value_name = "N", default_value_t = 50, requires = "printer_port",
          value_parser = clap::value_parser!(u16).range(1..=500))]
    printer_history: u16,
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
}

struct Entry {
    summary: Summary,
    png: Option<Vec<u8>>,
    source: Arc<Vec<u8>>,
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
    error: Option<String>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Printer {
    pub async fn bind(&self, host: &str) -> std::io::Result<TcpListener> {
        TcpListener::bind(format!("{host}:{}", self.port)).await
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
                Ok(Ok(read)) if read > 0 => {
                    if job.len() + read > MAX_JOB_BYTES {
                        let message = format!("Print job exceeds {} MiB", MAX_JOB_BYTES >> 20);
                        self.reject(&sender, detect_language(&job), &message);
                        return;
                    }
                    job.extend_from_slice(&chunk[..read]);
                }
                Err(_) if !job.is_empty() => {
                    self.clone().print(std::mem::take(&mut job), &sender).await;
                }
                // Closed, reset or silent for too long: print what arrived.
                _ => {
                    self.print(job, &sender).await;
                    return;
                }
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
        let _one_at_a_time = lock(&self.rendering);
        let language = detect_language(&job);
        let labels = match self.parse(language, &job) {
            Ok(labels) => labels,
            Err(e) => return self.store_failed_job(sender, language, e.to_string(), job),
        };
        println!(
            "Printer: {} label(s) from {sender} ({}, {} bytes)",
            labels.len(),
            language.name(),
            job.len()
        );

        let source = Arc::new(job);
        let received_at = unix_millis();
        let number = self.next_job();
        // Older labels of a long job would leave the history straight away.
        for (index, label) in labels
            .iter()
            .enumerate()
            .skip(labels.len().saturating_sub(self.keep))
        {
            let drawer = DrawerOptions {
                label_width_mm: label.label_width_mm.unwrap_or(self.width_mm),
                label_height_mm: label.label_height_mm.unwrap_or(self.height_mm),
                dpmm: self.dpmm,
                // A thermal head prints black dots only.
                antialias: false,
                ..Default::default()
            };
            let (width_mm, height_mm) = (drawer.label_width_mm, drawer.label_height_mm);
            let rendered = render_label_with_text_options(
                label,
                drawer,
                OutputOptions::default(),
                false,
                self.text.clone(),
            );
            let (png, error) = match rendered {
                Ok(png) => (Some(png), None),
                Err(e) => (None, Some(e.to_string())),
            };
            self.store(Entry {
                summary: Summary {
                    id: 0,
                    job: number,
                    label: index + 1,
                    labels: labels.len(),
                    received_at,
                    sender: sender.to_string(),
                    language: language.name(),
                    width_mm: Some(width_mm),
                    height_mm: Some(height_mm),
                    error,
                },
                png,
                source: source.clone(),
            });
        }
    }

    fn parse(&self, language: Language, job: &[u8]) -> Result<Vec<LabelInfo>, LabelizeError> {
        let labels = if language == Language::Zpl {
            // Unlike /convert, a printer takes its media size from ^PW and ^LL.
            ZplParser::with_dpmm_and_text_options(self.dpmm, self.text.clone())
                .parse_with_options(
                    job,
                    ZplParseOptions {
                        use_declared_dimensions: true,
                        max_labels: Some(MAX_JOB_LABELS),
                        require_complete_formats: false,
                    },
                )
                .map_err(LabelizeError::Parse)?
        } else {
            parse_labels_with_text_options(language, job, self.dpmm, self.text.clone())?
        };
        match labels.len() {
            0 => Err(LabelizeError::Parse("No labels found".into())),
            count if count > MAX_JOB_LABELS => Err(LabelizeError::Parse(format!(
                "Print job exceeds the {MAX_JOB_LABELS} label limit"
            ))),
            _ => Ok(labels),
        }
    }

    fn reject(&self, sender: &str, language: Language, message: &str) {
        self.store_failed_job(sender, language, message.to_string(), Vec::new());
    }

    fn store_failed_job(&self, sender: &str, language: Language, error: String, source: Vec<u8>) {
        println!(
            "Printer: job from {sender} not drawn ({}): {error}",
            language.name()
        );
        let job = self.next_job();
        self.store(Entry {
            summary: Summary {
                id: 0,
                job,
                label: 1,
                labels: 0,
                received_at: unix_millis(),
                sender: sender.to_string(),
                language: language.name(),
                width_mm: None,
                height_mm: None,
                error: Some(error),
            },
            png: None,
            source: Arc::new(source),
        });
    }

    fn next_job(&self) -> u64 {
        let mut history = lock(&self.history);
        history.last_job += 1;
        history.last_job
    }

    fn store(&self, mut entry: Entry) {
        let mut history = lock(&self.history);
        history.last_label += 1;
        entry.summary.id = history.last_label;
        history.labels.push_front(entry);
        history.labels.truncate(self.keep);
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
    let labels: Vec<Summary> = lock(&printer.history)
        .labels
        .iter()
        .map(|entry| entry.summary.clone())
        .collect();
    (
        [NO_STORE],
        Json(serde_json::json!({
            "port": printer.port,
            "dpmm": printer.dpmm,
            "history": printer.keep,
            "labels": labels,
        })),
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
            source.to_vec(),
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "Label not found").into_response(),
    }
}

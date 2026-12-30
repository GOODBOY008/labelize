#[cfg(feature = "cli")]
use std::fs;
#[cfg(feature = "cli")]
use std::path::{Path, PathBuf};

#[cfg(feature = "cli")]
use clap::{Parser, Subcommand, ValueEnum};
#[cfg(feature = "cli")]
mod cli_text;
#[cfg(feature = "serve")]
mod printer;
#[cfg(feature = "cli")]
mod template_cli;
#[cfg(feature = "serve")]
use labelize::TextOptions;
#[cfg(any(feature = "cli", feature = "serve"))]
use labelize::{DrawerOptions, Language, ReverseLanguage};

/// Historical default label dimensions, used when neither an explicit
/// override nor the label's own declared size (TSPL SIZE) is available.
#[cfg(any(feature = "cli", feature = "serve"))]
const DEFAULT_LABEL_WIDTH_MM: f64 = 102.0;
#[cfg(any(feature = "cli", feature = "serve"))]
const DEFAULT_LABEL_HEIGHT_MM: f64 = 152.0;

#[cfg(feature = "cli")]
#[derive(Parser)]
#[command(
    name = "labelize",
    version,
    about = "Turn ZPL/EPL/TSPL/CPCL/DPL into pixels — label rendering, simplified."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[cfg(feature = "cli")]
#[derive(Clone, Copy, ValueEnum)]
enum InputFormat {
    Zpl,
    Epl,
    Tspl,
    Cpcl,
    Dpl,
}

#[cfg(feature = "cli")]
#[derive(Clone, Copy, ValueEnum)]
enum OutputType {
    Png,
    Pdf,
}

#[cfg(feature = "cli")]
#[derive(clap::Args)]
struct AntialiasArgs {
    /// Preserve grayscale edges (default for PNG)
    #[arg(long, conflicts_with = "no_antialias")]
    antialias: bool,

    /// Render in pure black and white
    #[arg(long)]
    no_antialias: bool,
}

#[cfg(feature = "cli")]
impl AntialiasArgs {
    fn enabled(self, output: OutputType) -> bool {
        self.antialias || (!self.no_antialias && matches!(output, OutputType::Png))
    }
}

#[cfg(feature = "cli")]
#[derive(Subcommand)]
enum Commands {
    /// Fill a Labelize Studio printer template or render its filled bytes
    Template {
        #[command(subcommand)]
        command: template_cli::TemplateCommand,
    },
    /// Convert a ZPL/EPL/TSPL/CPCL/DPL file to PNG or PDF
    Convert {
        /// Input file path (.zpl, .epl, .tspl, .cpcl, or .dpl)
        input: PathBuf,

        /// Output file path (default: input stem + .png/.pdf)
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Input format (auto-detected from extension if omitted)
        #[arg(short, long)]
        format: Option<InputFormat>,

        /// Output type
        #[arg(short = 't', long = "type", default_value = "png")]
        output_type: OutputType,

        /// Label width override in mm (defaults to the label's own SIZE
        /// for TSPL, else 102)
        #[arg(long)]
        width: Option<f64>,

        /// Position an EPL q buffer on the configured canvas (legacy or centered)
        #[arg(long, default_value = "legacy")]
        epl_origin: labelize::EplOrigin,

        /// Bind ZPL numbered fields for printing (printer) or local comparison (labelary).
        /// Labelary order can omit a barcode supplied before its recall.
        #[arg(long, default_value = "printer")]
        zpl_fields: labelize::ZplFieldMode,

        /// Label height override in mm (defaults to the label's own SIZE
        /// for TSPL, else 152)
        #[arg(long)]
        height: Option<f64>,

        /// Dots per mm (6, 8, 12, or 24)
        #[arg(long, default_value_t = 8)]
        dpmm: i32,

        #[command(flatten)]
        quality: AntialiasArgs,

        #[command(flatten)]
        text: cli_text::TextArgs,

        /// Output backend: raster (default) or vector (requires the vector feature)
        #[arg(long, default_value = "raster")]
        mode: labelize::OutputMode,

        /// PNG pixels per source dot, with --mode vector (does not change dpmm)
        #[arg(long, default_value_t = 1.0)]
        scale: f64,

        /// Combine all labels into one vector PDF
        #[arg(long)]
        all_pages: bool,
    },

    /// Convert a raster image into ZPL or TSPL printer code (reverse rendering)
    Encode {
        /// Input image file path (PNG, JPEG, GIF, BMP, …)
        input: PathBuf,

        /// Output file path (default: input stem + .zpl/.tspl)
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Target printer language (default: from the output extension, else ZPL)
        #[arg(short, long)]
        language: Option<ReverseLanguage>,

        /// Positive dots per millimetre; one image pixel = one dot
        #[arg(long, default_value_t = 8)]
        dpmm: i32,

        /// Luminance threshold (0-255): pixels darker than this print as ink
        #[arg(long, default_value_t = 128)]
        threshold: u8,
    },

    /// Start HTTP server for label conversion
    #[cfg(feature = "serve")]
    Serve {
        /// Bind address for both ports (default: 127.0.0.1 with --printer-port, otherwise 0.0.0.0)
        #[arg(
            long,
            default_value = "0.0.0.0",
            hide_default_value = true,
            default_value_if("printer_port", clap::builder::ArgPredicate::IsPresent, "127.0.0.1")
        )]
        host: String,

        /// Port to listen on
        #[arg(short, long, default_value_t = 8080)]
        port: u16,

        #[command(flatten)]
        fonts: cli_text::FontArgs,

        #[command(flatten)]
        printer: printer::PrinterArgs,
    },
}

#[cfg(feature = "cli")]
fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Template { command } => {
            if let Err(e) = command.run() {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
        }
        Commands::Convert {
            input,
            output,
            format,
            output_type,
            width,
            epl_origin,
            zpl_fields,
            height,
            dpmm,
            quality,
            text,
            mode,
            scale,
            all_pages,
        } => {
            if let Err(e) = convert_file(
                &input,
                output.as_deref(),
                format,
                output_type,
                width,
                labelize::InputOptions::new(epl_origin, zpl_fields),
                height,
                dpmm,
                quality.enabled(output_type),
                labelize::OutputOptions {
                    mode,
                    scale,
                    all_pages,
                },
                text,
            ) {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }
        Commands::Encode {
            input,
            output,
            language,
            dpmm,
            threshold,
        } => {
            if let Err(e) = encode_file(&input, output.as_deref(), language, dpmm, threshold) {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }
        #[cfg(feature = "serve")]
        Commands::Serve {
            host,
            port,
            fonts,
            printer,
        } => {
            let registry = fonts.load().unwrap_or_else(|e| {
                eprintln!("Error: {e}");
                std::process::exit(1);
            });
            let rt = tokio::runtime::Runtime::new().expect("Failed to create runtime");
            let printer = printer.into_printer(registry.clone());
            rt.block_on(serve(host, port, registry, printer));
        }
    }
}

#[cfg(not(feature = "cli"))]
fn main() {
    eprintln!("CLI not available. Rebuild with: cargo build --features cli");
    std::process::exit(1);
}

#[cfg(feature = "cli")]
impl InputFormat {
    fn language(self) -> Language {
        match self {
            InputFormat::Zpl => Language::Zpl,
            InputFormat::Epl => Language::Epl,
            InputFormat::Tspl => Language::Tspl,
            InputFormat::Cpcl => Language::Cpcl,
            InputFormat::Dpl => Language::Dpl,
        }
    }
}

#[cfg(feature = "cli")]
fn detect_format(path: &Path, override_fmt: Option<InputFormat>, content: &[u8]) -> InputFormat {
    if let Some(fmt) = override_fmt {
        return fmt;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext.to_lowercase().as_str() {
        "zpl" => InputFormat::Zpl,
        "epl" => InputFormat::Epl,
        "tspl" => InputFormat::Tspl,
        "cpcl" => InputFormat::Cpcl,
        "dpl" => InputFormat::Dpl,
        // Unknown extension: sniff the content instead of assuming ZPL.
        _ => match labelize::detect_language(content) {
            Language::Epl => InputFormat::Epl,
            Language::Tspl => InputFormat::Tspl,
            Language::Cpcl => InputFormat::Cpcl,
            Language::Dpl => InputFormat::Dpl,
            Language::Zpl => InputFormat::Zpl,
        },
    }
}

#[cfg(feature = "cli")]
fn output_extension(output_type: OutputType) -> &'static str {
    match output_type {
        OutputType::Png => "png",
        OutputType::Pdf => "pdf",
    }
}

#[cfg(feature = "cli")]
fn default_output_path(input: &Path, ext: &str, index: Option<usize>) -> PathBuf {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    match index {
        Some(i) => parent.join(format!("{}_{}.{}", stem, i + 1, ext)),
        None => parent.join(format!("{}.{}", stem, ext)),
    }
}

#[cfg(feature = "cli")]
fn encode_file(
    input: &Path,
    output: Option<&Path>,
    language: Option<ReverseLanguage>,
    dpmm: i32,
    threshold: u8,
) -> Result<(), String> {
    let image_bytes = fs::read(input).map_err(|e| format!("Failed to read input file: {}", e))?;

    // Language resolves from the flag, else the output extension, else ZPL.
    let language = language.or_else(|| {
        let ext = output
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        match ext.as_str() {
            "tspl" | "tsc" => Some(ReverseLanguage::Tspl),
            "zpl" => Some(ReverseLanguage::Zpl),
            _ => None,
        }
    });
    let language = language.unwrap_or(ReverseLanguage::Zpl);
    let options = labelize::ReverseOptions { dpmm, threshold };
    let data = labelize::encode_image_bytes(&image_bytes, &options, language)
        .map_err(|e| e.to_string())?;
    let out_path = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_output_path(input, language.file_extension(), None));

    fs::write(&out_path, data).map_err(|e| format!("Failed to write output file: {}", e))?;
    println!("Encoded {} -> {}", input.display(), out_path.display());
    Ok(())
}

#[cfg(feature = "cli")]
#[allow(clippy::too_many_arguments)]
fn convert_file(
    input: &Path,
    output: Option<&Path>,
    format: Option<InputFormat>,
    output_type: OutputType,
    width: Option<f64>,
    input_options: labelize::InputOptions,
    height: Option<f64>,
    dpmm: i32,
    antialias: bool,
    output_options: labelize::OutputOptions,
    text: cli_text::TextArgs,
) -> Result<(), String> {
    let text_options = text.options()?;
    output_options
        .validate(matches!(output_type, OutputType::Pdf))
        .map_err(|e| e.to_string())?;
    let content = fs::read(input).map_err(|e| format!("Failed to read input file: {}", e))?;

    let fmt = detect_format(input, format, &content);
    if output_options.all_pages {
        let rendered = input_options
            .render_pdf(
                &content,
                labelize::RenderOptions {
                    language: Some(fmt.language()),
                    width_mm: width,
                    height_mm: height,
                    dpmm,
                    antialias,
                },
                output_options,
                text_options,
            )
            .map_err(|e| e.to_string())?;
        let path = output
            .map(Path::to_path_buf)
            .unwrap_or_else(|| default_output_path(input, "pdf", None));
        fs::write(&path, rendered.bytes)
            .map_err(|e| format!("Failed to write output file: {e}"))?;
        println!("Converted {} labels -> {}", rendered.labels, path.display());
        return Ok(());
    }
    let labels = input_options
        .parse_labels(fmt.language(), &content, dpmm, text_options.clone())
        .map_err(|e| e.to_string())?;

    if labels.is_empty() {
        return Err("No labels found in input".to_string());
    }

    let multi = labels.len() > 1;
    // Strict jobs must finish checking every label before replacing any
    // destination. Keep the encoded files on disk and close each handle.
    let mut pending = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let options = DrawerOptions {
            label_width_mm: width
                .or(label.label_width_mm)
                .unwrap_or(DEFAULT_LABEL_WIDTH_MM),
            label_height_mm: height
                .or(label.label_height_mm)
                .unwrap_or(DEFAULT_LABEL_HEIGHT_MM),
            dpmm,
            antialias,
            ..Default::default()
        };

        let out_path = match output {
            Some(p) if !multi => p.to_path_buf(),
            Some(p) => {
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("output");
                let ext = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or(output_extension(output_type));
                let parent = p.parent().unwrap_or_else(|| Path::new("."));
                parent.join(format!("{}_{}.{}", stem, i + 1, ext))
            }
            None => default_output_path(
                input,
                output_extension(output_type),
                if multi { Some(i) } else { None },
            ),
        };

        let data = labelize::render_label_with_text_options(
            label,
            options,
            output_options,
            matches!(output_type, OutputType::Pdf),
            text_options.clone().with_label_number(i + 1),
        )
        .map_err(|e| e.to_string())?;
        if multi && text_options.is_strict() {
            let staged = template_cli::stage_output(&out_path, &data)
                .map_err(|e| format!("Failed to stage {}: {e}", out_path.display()))?;
            pending.push((staged, out_path));
            continue;
        }
        fs::write(&out_path, data).map_err(|e| format!("Failed to write output file: {}", e))?;
        println!("Converted {} -> {}", input.display(), out_path.display());
    }
    for (staged, out_path) in pending {
        staged
            .persist(&out_path)
            .map_err(|e| format!("Failed to write {}: {e}", out_path.display()))?;
        println!("Converted {} -> {}", input.display(), out_path.display());
    }

    Ok(())
}

#[cfg(feature = "serve")]
async fn serve(
    host: String,
    port: u16,
    registry: Option<labelize::FontRegistry>,
    printer: Option<printer::Printer>,
) {
    use axum::{
        body::Bytes,
        extract::{rejection::BytesRejection, DefaultBodyLimit, Query, State},
        http::{header, HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, post},
        Router,
    };

    // Playground deployment config (LABELIZE_* env vars; see README).
    let config = labelize::playground::PlaygroundConfig::from_env();
    // Resolve the page once at startup; Box::leak hands the router a
    // &'static str without copying the default (borrowed) page.
    let page: &'static str = match labelize::playground::page_html(&config) {
        std::borrow::Cow::Borrowed(html) => html,
        std::borrow::Cow::Owned(html) => Box::leak(html.into_boxed_str()),
    };
    let playground_html: Option<&'static str> = config.enabled.then_some(page);
    // Canonical origin for robots.txt/sitemap.xml (LABELIZE_PUBLIC_BASE_URL).
    let base: &'static str = Box::leak(config.public_base_url.clone().into_boxed_str());

    let robots = move || async move {
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (header::CACHE_CONTROL, "max-age=86400"),
            ],
            labelize::playground::robots_txt(base),
        )
            .into_response()
    };

    let sitemap = move || async move {
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/xml; charset=utf-8"),
                (header::CACHE_CONTROL, "max-age=86400"),
            ],
            labelize::playground::sitemap_xml(base),
        )
            .into_response()
    };

    let root = move || async move {
        match playground_html {
            Some(html) => (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                    (header::CACHE_CONTROL, "no-cache"),
                ],
                html,
            )
                .into_response(),
            // API-only mode: no web UI, just a self-describing endpoint list.
            None => (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "application/json"),
                    (header::CACHE_CONTROL, "no-cache"),
                ],
                format!(
                    "{{\"service\":\"labelize\",\"version\":\"{}\",\"playground\":false,\
                     \"endpoints\":{{\"health\":\"GET /health\",\"convert\":\"POST /convert\",\
                     \"validate\":\"POST /validate\",\"format\":\"POST /format\",\
                     \"encode\":\"POST /encode\",\"template_fill\":\"POST /template/fill\",\"openapi\":\"GET /openapi.json\"}}}}",
                    env!("CARGO_PKG_VERSION")
                ),
            )
                .into_response(),
        }
    };

    async fn health() -> impl IntoResponse {
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            r#"{"status":"ok"}"#,
        )
    }

    #[derive(serde::Deserialize)]
    struct ConvertParams {
        epl_origin: Option<String>,
        zpl_fields: Option<String>,
        #[serde(default)]
        width: Option<f64>,
        #[serde(default)]
        height: Option<f64>,
        #[serde(default = "default_dpmm")]
        dpmm: i32,
        #[serde(default)]
        output: Option<String>,
        /// Omit for the output format's default or set false for black and white.
        antialias: Option<bool>,
        #[serde(default)]
        text_mode: Option<String>,
        #[serde(default)]
        locale: Option<String>,
        #[serde(default)]
        strict_glyphs: bool,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default = "default_scale")]
        scale: f64,
        #[serde(default)]
        pages: Option<String>,
    }

    fn default_scale() -> f64 {
        1.0
    }

    fn default_dpmm() -> i32 {
        8
    }

    async fn convert_handler(
        State(registry): State<Option<labelize::FontRegistry>>,
        headers: HeaderMap,
        Query(params): Query<ConvertParams>,
        body: Bytes,
    ) -> impl IntoResponse {
        // Language comes from the Content-Type when it names one, otherwise
        // the body itself is sniffed (inside render, when left unset).
        let content_type = headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let language = if content_type.contains("epl") {
            Some(Language::Epl)
        } else if content_type.contains("tspl") {
            Some(Language::Tspl)
        } else if content_type.contains("cpcl") {
            Some(Language::Cpcl)
        } else if content_type.contains("dpl") {
            Some(Language::Dpl)
        } else if content_type.contains("zpl") {
            Some(Language::Zpl)
        } else {
            None
        };

        let pdf = params.output.as_deref() == Some("pdf");
        let options = labelize::RenderOptions {
            language,
            width_mm: params.width,
            height_mm: params.height,
            dpmm: params.dpmm,
            antialias: params.antialias.unwrap_or(!pdf),
        };

        let origin = match params.epl_origin.as_deref().unwrap_or("legacy").parse() {
            Ok(origin) => origin,
            Err(e) => return (StatusCode::BAD_REQUEST, format!("{e}")).into_response(),
        };
        let fields = match params.zpl_fields.as_deref().unwrap_or("printer").parse() {
            Ok(mode) => mode,
            Err(e) => return (StatusCode::BAD_REQUEST, format!("{e}")).into_response(),
        };
        let input = labelize::InputOptions::new(origin, fields);
        let output_mode = match params.mode.as_deref().unwrap_or("raster").parse() {
            Ok(mode) => mode,
            Err(e) => return (StatusCode::BAD_REQUEST, format!("{e}")).into_response(),
        };
        let all_pages = match params.pages.as_deref().unwrap_or("first") {
            "first" => false,
            "all" => true,
            _ => return (StatusCode::BAD_REQUEST, "pages must be first or all").into_response(),
        };
        if !matches!(params.output.as_deref(), None | Some("png" | "pdf")) {
            return (StatusCode::BAD_REQUEST, "output must be png or pdf").into_response();
        }
        let output = labelize::OutputOptions {
            mode: output_mode,
            scale: params.scale,
            all_pages,
        };
        let text_options = match TextOptions::from_params(
            params.text_mode.as_deref().unwrap_or("printer"),
            params.locale.as_deref(),
            params.strict_glyphs,
        ) {
            Ok(text) => match registry {
                Some(fonts) => text.with_font_registry(fonts),
                _ => text,
            },
            Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        };

        // Parse failures are user input (400); render/encode failures are
        // engine-side (500) — LabelizeError's variants carry that split.
        let rendered = if pdf {
            input.render_pdf(&body, options, output, text_options)
        } else {
            input.render_png(&body, options, output, text_options)
        };

        match rendered {
            Ok(out) => {
                let content = if pdf { "application/pdf" } else { "image/png" };
                (StatusCode::OK, [(header::CONTENT_TYPE, content)], out.bytes).into_response()
            }
            Err(labelize::LabelizeError::Parse(msg)) => {
                (StatusCode::BAD_REQUEST, msg).into_response()
            }
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }

    #[derive(serde::Deserialize)]
    struct LanguageParams {
        /// Force the language (`zpl` | `epl` | `tspl`); absent = auto-detect
        /// from the body, matching `/convert`'s Content-Type sniffing.
        #[serde(default)]
        language: Option<String>,
        #[serde(default = "default_dpmm")]
        dpmm: i32,
    }

    // Shared `?language=` resolution for /validate and /format: absent means
    // auto-detect, an unknown name is a 400.
    fn forced_language(name: Option<&str>) -> Result<Option<Language>, String> {
        match name {
            None => Ok(None),
            Some(name) => Language::from_name(name).map(Some).ok_or_else(|| {
                format!("unknown language {name:?} — expected zpl, epl, tspl, cpcl or dpl")
            }),
        }
    }

    async fn validate_handler(
        Query(params): Query<LanguageParams>,
        body: Bytes,
    ) -> impl IntoResponse {
        let forced = match forced_language(params.language.as_deref()) {
            Ok(forced) => forced,
            Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
        };
        let report = labelize::validate(&body, params.dpmm, forced);
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            serde_json::to_string(&report).unwrap_or_default(),
        )
            .into_response()
    }

    async fn format_handler(
        Query(params): Query<LanguageParams>,
        body: Bytes,
    ) -> impl IntoResponse {
        let forced = match forced_language(params.language.as_deref()) {
            Ok(forced) => forced,
            Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
        };
        // Formatting never fails and never changes what the source renders;
        // unknown commands are reflowed, not rejected.
        let (_language, formatted) = labelize::format_source(&body, forced);
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            formatted,
        )
            .into_response()
    }

    #[derive(serde::Deserialize)]
    struct EncodeParams {
        #[serde(default = "default_dpmm")]
        dpmm: i32,
        #[serde(default = "default_threshold")]
        threshold: u8,
        /// Target language: `zpl` (ASCII text) or `tspl` (binary bytes)
        #[serde(default = "default_encode_language")]
        language: String,
    }

    fn default_threshold() -> u8 {
        128
    }

    fn default_encode_language() -> String {
        "zpl".to_string()
    }

    // Reverse rendering: raster image in, printer code out. Image-decode
    // and option failures are user input → 400.
    async fn encode_handler(Query(params): Query<EncodeParams>, body: Bytes) -> impl IntoResponse {
        let language = match params.language.parse::<ReverseLanguage>() {
            Ok(language) => language,
            Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        };
        let options = labelize::ReverseOptions {
            dpmm: params.dpmm,
            threshold: params.threshold,
        };
        let result = tokio::task::spawn_blocking(move || {
            labelize::encode_image_bytes(&body, &options, language)
        })
        .await;
        match result {
            Ok(Ok(bytes)) => (
                StatusCode::OK,
                [(header::CONTENT_TYPE, language.content_type())],
                bytes,
            )
                .into_response(),
            Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }

    async fn template_fill_handler(
        headers: HeaderMap,
        body: Result<Bytes, BytesRejection>,
    ) -> impl IntoResponse {
        use labelize::template::{fill_json_job, TemplateRequestError};
        let media_type = headers
            .get(header::CONTENT_TYPE)
            .and_then(|h| h.to_str().ok())
            .and_then(|value| value.split(';').next())
            .unwrap_or("")
            .trim();
        if !media_type.eq_ignore_ascii_case("application/json") {
            return (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Expected Content-Type: application/json",
            )
                .into_response();
        }
        let body = match body {
            Ok(bytes) => bytes,
            Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                return (e.status(), "Template fill request exceeds 2 MiB").into_response()
            }
            Err(e) => return e.into_response(),
        };
        match tokio::task::spawn_blocking(move || fill_json_job(&body)).await {
            Ok(Ok(job)) => (
                [
                    (header::CONTENT_TYPE, "application/octet-stream"),
                    (header::CONTENT_DISPOSITION, job.content_disposition()),
                ],
                job.bytes,
            )
                .into_response(),
            Ok(Err(TemplateRequestError::TooLarge(message))) => {
                (StatusCode::PAYLOAD_TOO_LARGE, message).into_response()
            }
            Ok(Err(TemplateRequestError::Invalid(message))) => {
                (StatusCode::BAD_REQUEST, message).into_response()
            }
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }

    let mut app = Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route(
            "/openapi.json",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "application/json")],
                    labelize::playground::OPENAPI_JSON,
                )
            }),
        )
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap))
        .route("/convert", post(convert_handler).with_state(registry))
        .route("/validate", post(validate_handler))
        .route("/format", post(format_handler))
        .route(
            "/template/fill",
            post(template_fill_handler).layer(DefaultBodyLimit::max(
                labelize::template::MAX_TEMPLATE_REQUEST_BYTES,
            )),
        )
        .route("/encode", post(encode_handler));

    let addr = format!("{}:{}", host, port);
    println!("Starting server on {}", addr);
    if config.enabled {
        println!(
            "Playground: enabled (Labelary compare: {})",
            if config.labelary_compare {
                "enabled"
            } else {
                "disabled"
            }
        );
    } else {
        println!("Playground: disabled — API-only mode (GET /health, POST /convert, POST /validate, POST /format, POST /encode, POST /template/fill)");
    }
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("Failed to bind");
    if let Some(printer) = printer {
        let printer = std::sync::Arc::new(printer);
        let ip = listener.local_addr().expect("HTTP listener address").ip();
        let jobs = printer.bind(ip).await.unwrap_or_else(|e| {
            eprintln!("Error: failed to open the printer port: {e}");
            std::process::exit(1);
        });
        if !ip.is_loopback() {
            eprintln!("Warning: printer input, label history and job source are accessible without authentication. Restrict both ports to a trusted network.");
        }
        println!(
            "Network printer: raw jobs on {}, labels at /printer",
            jobs.local_addr().map_or(host, |addr| addr.to_string())
        );
        app = app.merge(printer.clone().routes());
        tokio::spawn(printer.listen(jobs));
    }
    axum::serve(listener, app).await.expect("Server failed");
}

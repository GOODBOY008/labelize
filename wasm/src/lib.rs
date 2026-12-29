//! labelize compiled to wasm32-unknown-unknown, exposed through wasm-bindgen.

mod text;

use labelize::template::{
    fill_json_job, fill_json_request, FilledTemplateJob, TemplateRequestError,
};
use labelize::Language;
use wasm_bindgen::prelude::*;

/// Failure stage, which maps to HTTP status in the JS worker:
/// Parse → 400 (bad input), Render → 500 (internal).
#[derive(Debug, PartialEq, Eq)]
pub enum Stage {
    Parse,
    Render,
}

fn render_payload_lang(
    bytes: &[u8],
    width_mm: f64,
    height_mm: f64,
    dpmm: i32,
    antialias: bool,
    want_pdf: bool,
    language: Language,
) -> Result<Vec<u8>, (Stage, String)> {
    // The crate's one-call render path; JS always passes explicit dimensions
    // (the browser playground knows its canvas size), so width/height are
    // Some(...) and the 102×152 fallback never engages here.
    let options = labelize::RenderOptions {
        language: Some(language),
        width_mm: if width_mm > 0.0 { Some(width_mm) } else { None },
        height_mm: if height_mm > 0.0 {
            Some(height_mm)
        } else {
            None
        },
        dpmm,
        antialias,
    };
    let stage = |err: labelize::LabelizeError| match err {
        labelize::LabelizeError::Parse(msg) => (Stage::Parse, msg),
        e => (Stage::Render, e.to_string()),
    };
    let rendered = if want_pdf {
        labelize::render_pdf(bytes, options)
    } else {
        labelize::render_png(bytes, options)
    };
    rendered.map(|out| out.bytes).map_err(stage)
}

/// Error surfaced to JS as a thrown string prefixed with the stage code:
/// `1:<msg>` → HTTP 400, `2:<msg>` → HTTP 500. A plain String keeps the
/// wasm-bindgen surface minimal (exported structs must be Copy).
fn render_error(stage: &Stage, msg: String) -> String {
    match stage {
        Stage::Parse => format!("1:{msg}"),
        Stage::Render => format!("2:{msg}"),
    }
}

/// Parse ZPL/EPL and render to PNG (or PDF when `want_pdf`). Copies all data
/// across the JS boundary automatically via wasm-bindgen.
/// Pass `antialias = true` for grayscale previews or `false` for black and white.
///
/// Legacy boolean-language variant kept for backwards compatibility — prefer
/// `lz_render_lang`, which names all five languages.
#[wasm_bindgen]
pub fn lz_render(
    src: &[u8],
    width_mm: f64,
    height_mm: f64,
    dpmm: i32,
    antialias: bool,
    want_pdf: bool,
    is_epl: bool,
) -> Result<Vec<u8>, String> {
    let language = if is_epl { Language::Epl } else { Language::Zpl };
    render_payload_lang(
        src, width_mm, height_mm, dpmm, antialias, want_pdf, language,
    )
    .map_err(|(stage, msg)| render_error(&stage, msg))
}

/// Language-explicit variant: `lang` is `"zpl"`, `"epl"`, `"tspl"`,
/// `"cpcl"` or `"dpl"`. Unknown values fall back to ZPL, matching the
/// CLI's sniff fallback.
#[wasm_bindgen]
pub fn lz_render_lang(
    src: &[u8],
    width_mm: f64,
    height_mm: f64,
    dpmm: i32,
    antialias: bool,
    want_pdf: bool,
    lang: &str,
) -> Result<Vec<u8>, String> {
    let language = match lang.to_ascii_lowercase().as_str() {
        "epl" => Language::Epl,
        "tspl" => Language::Tspl,
        "cpcl" => Language::Cpcl,
        "dpl" => Language::Dpl,
        _ => Language::Zpl,
    };
    render_payload_lang(
        src, width_mm, height_mm, dpmm, antialias, want_pdf, language,
    )
    .map_err(|(stage, msg)| render_error(&stage, msg))
}

/// Explicit backend and output scale. Zero width/height selects label-declared
/// dimensions. Source `dpmm` is never changed by output scaling.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn lz_render_output(
    src: &[u8],
    width_mm: f64,
    height_mm: f64,
    dpmm: i32,
    antialias: bool,
    want_pdf: bool,
    lang: &str,
    mode: &str,
    scale: f64,
    all_pages: bool,
) -> Result<Vec<u8>, String> {
    render_output(
        src,
        width_mm,
        height_mm,
        dpmm,
        antialias,
        want_pdf,
        lang,
        mode,
        scale,
        all_pages,
        Default::default(),
        Default::default(),
    )
}

/// Render with the same controls as `lz_render_output` and per-call text options.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn lz_render_output_with_text_options(
    src: &[u8],
    width_mm: f64,
    height_mm: f64,
    dpmm: i32,
    antialias: bool,
    want_pdf: bool,
    lang: &str,
    mode: &str,
    scale: f64,
    all_pages: bool,
    options: &text::JsTextOptions,
) -> Result<Vec<u8>, String> {
    render_output(
        src,
        width_mm,
        height_mm,
        dpmm,
        antialias,
        want_pdf,
        lang,
        mode,
        scale,
        all_pages,
        text::options(options)?,
        text::epl_origin(options)?,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_output(
    src: &[u8],
    width_mm: f64,
    height_mm: f64,
    dpmm: i32,
    antialias: bool,
    want_pdf: bool,
    lang: &str,
    mode: &str,
    scale: f64,
    all_pages: bool,
    text_options: labelize::TextOptions,
    origin: labelize::EplOrigin,
) -> Result<Vec<u8>, String> {
    let language = if lang.is_empty() {
        None
    } else {
        Some(Language::from_name(lang).ok_or_else(|| "1:unknown label language".to_owned())?)
    };
    let options = labelize::RenderOptions {
        language,
        width_mm: (width_mm != 0.0).then_some(width_mm),
        height_mm: (height_mm != 0.0).then_some(height_mm),
        dpmm,
        antialias,
    };
    let output = labelize::OutputOptions {
        mode: mode.parse().map_err(|e| format!("1:{e}"))?,
        scale,
        all_pages,
    };
    let result = if want_pdf {
        labelize::render_pdf_with_origin(src, options, output, text_options, origin)
    } else {
        labelize::render_png_with_origin(src, options, output, text_options, origin)
    };
    result.map(|out| out.bytes).map_err(|e| match e {
        labelize::LabelizeError::Parse(msg) => format!("1:{msg}"),
        e => format!("2:{e}"),
    })
}

/// The playground HTML page — single source of truth in labelize's
/// `src/playground.rs`, exported so the axum server and the worker serve
/// identical markup.
#[wasm_bindgen]
pub fn lz_playground_html() -> String {
    labelize::playground::page_html(&Default::default()).into_owned()
}

/// Validate label source without rendering (the worker's POST /validate):
/// detect the language unless `lang` names one, parse, and return a JSON
/// report string `{"language":"zpl","ok":true,"labels":1}` or
/// `{"language":"epl","ok":false,"labels":0,"error":"..."}`. Never throws —
/// parse failures travel inside the report.
#[wasm_bindgen]
pub fn lz_validate(src: &[u8], dpmm: i32, lang: &str) -> String {
    let report = labelize::validate(src, dpmm, labelize::Language::from_name(lang));
    let mut out = String::with_capacity(160);
    out.push_str("{\"language\":\"");
    out.push_str(report.language.name());
    out.push_str("\",\"ok\":");
    out.push_str(if report.ok { "true" } else { "false" });
    out.push_str(",\"labels\":");
    out.push_str(&report.labels.to_string());
    if let Some(err) = report.error {
        out.push_str(",\"error\":\"");
        out.push_str(&json_escape(&err));
        out.push('"');
    }
    out.push('}');
    out
}

/// Pretty-print label source (the worker's POST /format): one command per
/// line, `GW`/`BITMAP` binary payloads byte-exact. `lang` optionally forces
/// the language ("" = auto-detect). Returns raw bytes; non-payload source
/// is ASCII text, so JS consumers can TextDecoder it.
#[wasm_bindgen]
pub fn lz_format(src: &[u8], lang: &str) -> Vec<u8> {
    labelize::format_source(src, labelize::Language::from_name(lang)).1
}

/// Reverse rendering (the worker's POST /encode): binarize a raster image
/// (PNG/JPEG/GIF/BMP) and emit printer code — `lang` `"zpl"` returns ASCII
/// text (a `^GFA` graphic field), `"tspl"` returns binary `SIZE`+`BITMAP`
/// bytes. Failures (undecodable image, bad dpmm) carry the stage-1 prefix
/// like parse errors: the worker maps them to HTTP 400.
#[wasm_bindgen]
pub fn lz_encode(src: &[u8], dpmm: i32, threshold: u8, lang: &str) -> Result<Vec<u8>, String> {
    let options = labelize::ReverseOptions { dpmm, threshold };
    let language = lang
        .parse::<labelize::ReverseLanguage>()
        .map_err(encode_error)?;
    labelize::encode_image_bytes(src, &options, language).map_err(encode_error)
}

/// Encode failures mean the caller handed us a non-image or an invalid
/// option — user input, so the "1:" (400) prefix.
fn encode_error(err: labelize::LabelizeError) -> String {
    format!("1:{err}")
}

/// Fill a Studio export from the UTF-8 JSON body used by POST /template/fill.
/// Returns native printer bytes. Stage 1 reports invalid input, stage 3 a size limit.
#[wasm_bindgen]
pub fn lz_template_fill(body: &[u8]) -> Result<Vec<u8>, String> {
    fill_json_request(body).map_err(template_error)
}

/// Filled printer data and its download header for the Worker HTTP adapter.
#[wasm_bindgen]
pub struct TemplateFillAttachment {
    job: FilledTemplateJob,
}

#[wasm_bindgen]
impl TemplateFillAttachment {
    pub fn content_disposition(&self) -> String {
        self.job.content_disposition().to_owned()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.job.bytes
    }
}

#[wasm_bindgen]
pub fn lz_template_fill_attachment(body: &[u8]) -> Result<TemplateFillAttachment, String> {
    fill_json_job(body)
        .map(|job| TemplateFillAttachment { job })
        .map_err(template_error)
}

fn template_error(error: TemplateRequestError) -> String {
    match error {
        TemplateRequestError::Invalid(_) => format!("1:{error}"),
        TemplateRequestError::TooLarge(_) => format!("3:{error}"),
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_ZPL: &str = "^XA^FO50,50^A0N,40,40^FDHELLO WORLD^FS^XZ";
    const SAMPLE_EPL: &str = include_str!("../../testdata/labels/dpduk.epl");
    const PNG_MAGIC: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

    fn png(bytes: &[u8]) -> bool {
        bytes.len() >= 8 && bytes[..8] == PNG_MAGIC
    }

    fn render_payload(
        bytes: &[u8],
        width_mm: f64,
        height_mm: f64,
        dpmm: i32,
        antialias: bool,
        want_pdf: bool,
        is_epl: bool,
    ) -> Result<Vec<u8>, (Stage, String)> {
        render_payload_lang(
            bytes,
            width_mm,
            height_mm,
            dpmm,
            antialias,
            want_pdf,
            if is_epl { Language::Epl } else { Language::Zpl },
        )
    }

    #[test]
    fn renders_zpl_to_png() {
        let out = render_payload(SAMPLE_ZPL.as_bytes(), 102.0, 152.0, 8, false, false, false)
            .expect("render ok");
        assert!(png(&out), "expected PNG magic");
    }

    #[test]
    fn explicit_png_quality_is_preserved_by_the_render_exports() {
        let job = b"^XA^FO10,10^A0N,40,40^FDAb8^FS^XZ";
        for aa in [false, true] {
            let png = lz_render(job, 24.0, 10.0, 8, aa, false, false).unwrap();
            assert_eq!(
                png,
                lz_render_lang(job, 24.0, 10.0, 8, aa, false, "zpl").unwrap()
            );
            assert_eq!(
                png,
                lz_render_output(job, 24.0, 10.0, 8, aa, false, "zpl", "raster", 1.0, false)
                    .unwrap()
            );
            let pixels = image::load_from_memory(&png).unwrap().into_luma8();
            assert!(pixels.contains(&0) && pixels.contains(&255));
            assert_eq!(pixels.iter().any(|&v| v != 0 && v != 255), aa);
        }
    }

    #[test]
    fn renders_epl_to_png() {
        let out = render_payload(SAMPLE_EPL.as_bytes(), 102.0, 152.0, 8, false, false, true)
            .expect("render ok");
        assert!(png(&out), "expected PNG magic");
    }

    #[test]
    fn tspl_bitmap_hex_matches_binary_across_the_export_boundary() {
        let hex = include_bytes!("../../testdata/unit/tspl_bitmap_hex.tspl");
        let mut raw = b"SIZE 4 mm,1 mm\nDIRECTION 1\nCLS\nBITMAP 0,0,4,8,0,".to_vec();
        raw.extend_from_slice(&[0xff, 0, 0xff, 0].repeat(8));
        raw.extend_from_slice(b"\nPRINT 1,1\n");
        let from_hex = lz_render_lang(hex, 4.0, 1.0, 8, false, false, "tspl").unwrap();
        let from_raw = lz_render_lang(&raw, 4.0, 1.0, 8, false, false, "tspl").unwrap();
        assert_eq!(from_hex, from_raw);
        let pixels = image::load_from_memory(&from_hex).unwrap().to_luma8();
        assert_eq!(pixels.dimensions(), (32, 8));
        for (x, _, pixel) in pixels.enumerate_pixels() {
            assert_eq!(pixel[0], if (x / 8) % 2 == 0 { 255 } else { 0 });
        }
    }

    #[test]
    fn renders_to_pdf() {
        let out = render_payload(SAMPLE_ZPL.as_bytes(), 102.0, 152.0, 8, false, true, false)
            .expect("render ok");
        assert!(out.starts_with(b"%PDF"), "expected PDF header");
    }

    #[test]
    fn parse_error_is_reported() {
        let err = render_payload(b"this is not a label", 102.0, 152.0, 8, false, false, false)
            .expect_err("garbage input must fail");
        assert_eq!(err.0, Stage::Parse);
    }

    #[test]
    fn empty_input_yields_no_labels_error() {
        let err = render_payload(b"", 102.0, 152.0, 8, false, false, false)
            .expect_err("empty input must fail");
        assert_eq!(err.1, "No labels found".to_string());
    }

    #[test]
    fn exports_roundtrip_zpl() {
        let out = lz_render(SAMPLE_ZPL.as_bytes(), 102.0, 152.0, 8, false, false, false)
            .expect("render ok");
        assert!(png(&out), "expected PNG magic");
    }

    #[test]
    fn unicode_mode_draws_ink_only_when_requested() {
        let src = "^XA^CI28^FO20,20^A0N,32,32^FD中文^FS^XZ".as_bytes();
        let render = |mode| {
            render_output(
                src,
                20.0,
                10.0,
                8,
                false,
                false,
                "zpl",
                "raster",
                1.0,
                false,
                labelize::TextOptions::from_params(mode, None, false).unwrap(),
                Default::default(),
            )
            .unwrap()
        };
        let has_ink = |png: &[u8]| {
            image::load_from_memory(png)
                .unwrap()
                .to_luma8()
                .iter()
                .any(|&p| p < 128)
        };
        assert!(has_ink(&render("unicode")));
        let old = lz_render_output(
            src, 20.0, 10.0, 8, false, false, "zpl", "raster", 1.0, false,
        )
        .unwrap();
        assert!(!has_ink(&old));
        assert_eq!(render("printer"), old);
    }

    #[test]
    fn exports_report_parse_error() {
        let err =
            lz_render(b"NOPE", 102.0, 152.0, 8, false, false, false).expect_err("parse must fail");
        assert!(err.starts_with("1:"), "parse error carries code 1: {err}");
    }

    #[test]
    fn exports_playground_html() {
        let html = lz_playground_html();
        assert!(html.contains("<textarea"), "playground page has editor");
        assert!(
            html.contains("compare-btn"),
            "playground page has compare tool"
        );
    }

    #[test]
    fn lz_validate_reports_ok_json() {
        let json = lz_validate(SAMPLE_ZPL.as_bytes(), 8, "");
        assert_eq!(
            json, r#"{"language":"zpl","ok":true,"labels":1}"#,
            "got: {json}"
        );
    }

    #[test]
    fn lz_validate_detects_and_forces_language() {
        // EPL sample detected from content; `lang` left empty = auto-detect.
        let json = lz_validate(b"N\nq812\nB10,10,0,J,2,4,80,B,\"oops\"\nP1\n", 8, "");
        assert!(
            json.starts_with(r#"{"language":"epl","ok":false,"labels":0,"error":"#),
            "got: {json}"
        );
        assert!(json.ends_with('}'));

        // Forced language beats detection.
        let json = lz_validate(b"A50,50,0,1,1,1,N,\"Hi\"\nP1\n", 8, "epl");
        assert_eq!(
            json, r#"{"language":"epl","ok":true,"labels":1}"#,
            "got: {json}"
        );
    }

    #[test]
    fn lz_format_reflows_each_language() {
        let zpl = lz_format(b"^XA^FDHi^FS^XZ", "");
        assert_eq!(zpl, b"^XA\n  ^FDHi\n^FS\n^XZ\n".to_vec());

        let tspl = lz_format(b"SIZE 60 mm,30 mm\r\nCLS\r\nPRINT 1\r\n", "");
        assert_eq!(tspl, b"SIZE 60 mm,30 mm\nCLS\nPRINT 1\n".to_vec());

        // Forced language beats detection.
        let epl = lz_format(b"A50,50,0,1,1,1,N,\"Hi\"\nP1\n", "epl");
        assert_eq!(epl, b"A50,50,0,1,1,1,N,\"Hi\"\nP1\n".to_vec());
    }

    #[test]
    fn json_escape_handles_specials() {
        assert_eq!(json_escape("a\"b\\c\nd\te"), "a\\\"b\\\\c\\nd\\te");
        assert_eq!(json_escape("\u{1}"), "\\u0001");
        assert_eq!(json_escape("plain text"), "plain text");
    }

    #[test]
    fn lz_encode_emits_printer_code_from_a_png() {
        use image::RgbaImage;
        let img = RgbaImage::from_pixel(16, 8, image::Rgba([0, 0, 0, 255]));
        let mut png = Vec::new();
        labelize::encode_png(&img, &mut png).expect("PNG encode");

        let zpl = lz_encode(&png, 8, 128, "zpl").expect("ZPL encode");
        let text = String::from_utf8(zpl).expect("ZPL is ASCII text");
        assert!(text.contains("^GFA,16,16,2,"), "got: {text}");
        assert!(text.contains("FFFF"), "black rows pack to FF bytes: {text}");

        let tspl = lz_encode(&png, 8, 128, "tspl").expect("TSPL encode");
        let head = String::from_utf8_lossy(&tspl[..tspl.len().min(40)]).to_string();
        assert!(head.starts_with("SIZE 2 mm,1 mm"), "got: {head:?}");
        assert!(tspl.windows(6).any(|w| w == b"BITMAP"), "has BITMAP header");
    }

    #[test]
    fn lz_encode_rejects_garbage_with_stage1() {
        let err = lz_encode(b"x", 8, 128, "epl").expect_err("unsupported target");
        assert!(err.contains("expected zpl or tspl"), "got: {err}");
        let err = lz_encode(b"not an image", 8, 128, "zpl").expect_err("must fail");
        assert!(err.starts_with("1:"), "input errors carry code 1: {err}");
        let err = lz_encode(b"x", 0, 128, "zpl").expect_err("dpmm 0 must fail");
        assert!(err.starts_with("1:"), "got: {err}");
    }
}

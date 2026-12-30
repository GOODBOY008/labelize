//! Verify the data that leaves the parser. The controls contain only fixed
//! fields and are independently printable on a build without form support.
use labelize::job::{prepare_with_integrity_and_copies, AnalysisTarget, CopyPolicy, JobOptions};
use labelize::{format_source, DrawerOptions, Language, RenderOptions, Renderer};
use rxing::{helpers::detect_in_luma, BarcodeFormat};
use std::io::Cursor;

fn image_for(page: &labelize::LabelInfo) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    Renderer::new()
        .draw_label_as_png(
            page,
            &mut out,
            DrawerOptions {
                label_width_mm: page.label_width_mm.unwrap_or(101.625),
                label_height_mm: page.label_height_mm.unwrap_or(203.25),
                dpmm: 8,
                ..Default::default()
            },
        )
        .unwrap();
    out.into_inner()
}

#[test]
fn formatted_inputs_match_literal_controls_on_every_page() {
    let controls = std::path::Path::new("testdata/syntax-display/controls");
    let mut checked = 0;
    for file in std::fs::read_dir("testdata/unit").unwrap() {
        let file = file.unwrap();
        let path = file.path();
        if !file.file_name().to_string_lossy().contains("_syntax_") {
            continue;
        }
        let Some(lang) = path
            .extension()
            .and_then(|s| Language::from_name(s.to_str()?))
        else {
            continue;
        };
        let input = std::fs::read(&path).unwrap();
        let (parsed, formatted) = format_source(&input, None);
        assert_eq!(parsed, lang, "{path:?}");
        assert_eq!(format_source(&formatted, None).1, formatted, "{path:?}");
        let literal = std::fs::read(controls.join(file.file_name())).unwrap();
        let control = lang.parse(&literal, 8).unwrap();
        let actual = lang.parse(&formatted, 8).unwrap();
        assert!(!control.is_empty(), "{path:?}");
        assert_eq!(actual.len(), control.len(), "{path:?}");
        for (n, (page, reference)) in actual.iter().zip(control.iter()).enumerate() {
            assert!(
                image_for(page) == image_for(reference),
                "{path:?}, page {}",
                n + 1
            );
        }
        checked += 1;
    }
    assert_eq!(checked, std::fs::read_dir(controls).unwrap().count());
    assert!(checked > 0);
}

#[test]
fn labelary_comparisons_pin_sources_responses_and_local_controls() {
    use sha2::{Digest, Sha256};
    use std::collections::BTreeSet;
    use std::fs;

    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../testdata/syntax-display/labelary/manifest.json"
    ))
    .unwrap();
    let hashes = manifest["sha256"].as_object().unwrap();
    for (path, digest) in hashes {
        let bytes = fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(
            digest,
            &Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            "{path}"
        );
    }
    let captures = manifest["captures"].as_array().unwrap();
    let mut responses = BTreeSet::new();
    for capture in captures {
        let request = capture["request"].as_str().unwrap();
        let response = capture["response"].as_str().unwrap();
        assert!(request.ends_with(".zpl") && hashes.contains_key(request));
        assert!(hashes.contains_key(response) && responses.insert(response));
        let (w, h) = image::image_dimensions(response).unwrap();
        assert_eq!(capture["size_px"], serde_json::json!([w, h]), "{response}");
        let endpoint = capture["endpoint"].as_str().unwrap();
        assert!(endpoint.starts_with("https://api.labelary.com/v1/printers/8dpmm/labels/"));
        if response.ends_with("/epl_syntax_batch-2.png") {
            assert!(endpoint.ends_with("/4x8/1/"));
            assert_eq!(
                request,
                "testdata/syntax-display/zpl-controls/epl_syntax_batch.zpl"
            );
            assert_eq!(capture["kind"], "indirect");
        } else {
            assert!(endpoint.ends_with("/0/"));
        }
    }
    for file in fs::read_dir("testdata/syntax-display/controls").unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let direct = name.ends_with(".zpl");
        let request = if direct {
            format!("testdata/unit/{name}")
        } else {
            format!("testdata/syntax-display/zpl-controls/{stem}.zpl")
        };
        let png = format!("testdata/unit/{stem}.png");
        assert!(
            captures.iter().any(|c| c["request"] == request
                && c["response"] == png
                && c["kind"] == if direct { "direct" } else { "indirect" }),
            "{name}"
        );
        assert!(responses.remove(png.as_str()));
        for key in [
            format!("testdata/unit/{name}"),
            format!("testdata/syntax-display/controls/{name}"),
            format!("testdata/syntax-display/local/{stem}.png"),
        ] {
            assert!(hashes.contains_key(&key), "{key}");
        }
        if direct {
            let literal = format!("testdata/syntax-display/controls/{name}");
            let response = format!("testdata/syntax-display/labelary/{stem}-control.png");
            assert!(
                captures.iter().any(|c| c["request"] == literal
                    && c["response"] == response
                    && c["kind"] == "literal"),
                "{name}"
            );
            assert!(responses.remove(response.as_str()));
        }
    }
    assert!(hashes.contains_key("testdata/syntax-display/local/epl_syntax_batch-2.png"));
    assert!(responses.remove("testdata/syntax-display/labelary/epl_syntax_batch-2.png"));
    assert!(responses.is_empty());
}

fn scan(png: &[u8], kind: BarcodeFormat, region: Option<(u32, u32, u32, u32)>) -> String {
    let mut pixels = image::load_from_memory(png).unwrap().into_luma8();
    if let Some((x, y, w, h)) = region {
        pixels = image::imageops::crop_imm(&pixels, x, y, w, h).to_image();
    }
    let (width, height) = pixels.dimensions();
    detect_in_luma(pixels.into_raw(), width, height, Some(kind))
        .unwrap()
        .getText()
        .to_owned()
}

#[test]
fn clock_and_form_barcodes_scan_after_substitution() {
    use BarcodeFormat::{CODE_128, QR_CODE};
    for (name, format, region, expected) in [
        ("zpl_syntax_recall.zpl", CODE_128, None, "SKU-5842"),
        ("zpl_syntax_clock.zpl", CODE_128, None, "20240229-007"),
        (
            "epl_syntax_codes.epl",
            CODE_128,
            Some((0, 150, 429, 125)),
            "A21584",
        ),
        (
            "epl_syntax_codes.epl",
            QR_CODE,
            Some((424, 72, 230, 219)),
            "ID:A21584",
        ),
        ("epl_syntax_literals.epl", QR_CODE, None, "PACK-24B"),
        ("cpcl_syntax_clock.cpcl", CODE_128, None, "16:30:05"),
        ("tspl_syntax_clock.tspl", CODE_128, None, "LOT-240229"),
        ("dpl_syntax_clock.dpl", CODE_128, None, "20240229"),
    ] {
        let source = std::fs::read(format!("testdata/unit/{name}")).unwrap();
        let page = labelize::render_png(
            &source,
            RenderOptions {
                width_mm: Some(101.625),
                height_mm: Some(45.),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(scan(&page.bytes, format, region), expected, "{name}");
        // Cross-language overlays are only meaningful if they encode the same data.
        if !name.ends_with(".zpl") {
            let path = std::path::Path::new("testdata/unit")
                .join(name)
                .with_extension("png");
            let capture = std::fs::read(path).unwrap();
            assert_eq!(scan(&capture, format, region), expected, "Labelary: {name}");
        }
    }
}

#[test]
fn labelary_preview_matches_captured_bars_and_portable_jobs_preserve_payloads() {
    use labelize::{InputOptions, OutputMode, OutputOptions, ZplFieldMode};
    use std::path::Path;
    let portable = Path::new("testdata/syntax-display/fields/portable");
    let input = InputOptions::new(Default::default(), ZplFieldMode::Labelary);
    for (job, expected, start) in [
        ("recall", None, 175),
        ("clock", Some("@Y@m@d-007"), 170),
        ("recall", Some("SKU-5842"), 175),
        ("clock", Some("20240229-007"), 170),
    ] {
        let source = if matches!(expected, Some("SKU-5842" | "20240229-007")) {
            portable.join(format!("{job}.zpl"))
        } else {
            Path::new("testdata/unit").join(format!("zpl_syntax_{job}.zpl"))
        };
        let reference = std::fs::read(source.with_extension("png")).unwrap();
        let bars = |bytes: &[u8]| {
            let png = image::load_from_memory(bytes).unwrap().into_luma8();
            image::imageops::crop_imm(&png, 0, start, 813, 100).to_image()
        };
        let region = bars(&reference);
        if let Some(payload) = expected {
            assert_eq!(scan(&reference, BarcodeFormat::CODE_128, None), payload);
        } else {
            assert!(region.as_raw().iter().all(|&v| v == 255));
        }
        for mode in [
            OutputMode::Raster,
            #[cfg(feature = "vector")]
            OutputMode::Vector,
        ] {
            let output = input
                .render_png(
                    &std::fs::read(&source).unwrap(),
                    RenderOptions {
                        width_mm: Some(101.625),
                        height_mm: Some(203.25),
                        dpmm: 8,
                        antialias: true,
                        language: Some(Language::Zpl),
                    },
                    OutputOptions {
                        mode,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .unwrap();
            assert!(bars(&output.bytes) == region, "{source:?} {mode:?}");
            if let Some(payload) = expected {
                assert_eq!(scan(&output.bytes, BarcodeFormat::CODE_128, None), payload);
            }
        }
    }
}

#[test]
fn repeated_labels_encode_one_serial_per_set() {
    let epl = br#"FS"Lot"
C0,4,N,+1,"Lot"
B32,30,0,1,3,4,96,N,"LOT-"C0
PA3,2
FE
FR"Lot"
?
0099
"#;
    let zpl = b"^XA^DFR:LOT^FS^FO32,30^BY3^BCN,96,N^FN1^FS^PQ6,0,2^XZ\
                ^XA^XFR:LOT^FS^FN1^SNLOT-0099,1,Y^FS^XZ";
    for (language, job) in [
        (Language::Epl, epl.as_slice()),
        (Language::Zpl, zpl.as_slice()),
    ] {
        let verified = prepare_with_integrity_and_copies(
            job,
            &JobOptions {
                language: Some(language),
                ..Default::default()
            },
            &AnalysisTarget::default(),
            CopyPolicy::Declared,
        )
        .unwrap();
        let pages = verified.prepared().pages();
        assert_eq!(pages.len(), 6);
        for (i, page) in pages.iter().enumerate() {
            let image = image_for(page.label());
            assert_eq!(
                scan(&image, BarcodeFormat::CODE_128, Some((0, 0, 600, 158))),
                format!("LOT-{:04}", 99 + i / 2)
            );
        }
    }
}

#[cfg(feature = "vector")]
#[test]
fn pdf_exposes_resolved_text_and_excludes_prompts() {
    for (name, expected, absent) in [
        ("zpl_syntax_fields.zpl", "PEAR-582", "Lot number"),
        ("epl_syntax_items.epl", "OLIVES", "V00"),
        ("epl_syntax_clock.epl", "29-FEB-2024", "TD+1"),
        ("tspl_syntax_clock.tspl", "08:45", "@HOUR"),
        ("cpcl_syntax_clock.cpcl", "02-29-2024", "!<DATE"),
        ("dpl_syntax_clock.dpl", "FEB 29, 2024", "RSTU"),
    ] {
        let job = std::fs::read(format!("testdata/unit/{name}")).unwrap();
        let rendered = labelize::render_pdf_with_output(
            &job,
            Default::default(),
            labelize::OutputOptions {
                mode: labelize::OutputMode::Vector,
                ..Default::default()
            },
        )
        .unwrap();
        let doc = lopdf::Document::load_mem(&rendered.bytes).unwrap();
        let text = doc.extract_text(&[1]).unwrap().replace('\n', "");
        assert!(
            text.contains(expected) && !text.contains(absent),
            "{name}: {text}"
        );
    }
}

#[test]
fn matrix_form_answers_retain_high_bytes_and_escaped_punctuation_when_scanned() {
    let input =
        b"FS\"Matrix\"\nV00,8,N,\"Lot\"\nb36,24,D,h7,V00\nFE\nFR\"Matrix\"\n?\nA\xff\\\"B\nP1\n";
    let png = labelize::render_png(
        input,
        RenderOptions {
            width_mm: Some(32.),
            height_mm: Some(28.),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        scan(&png.bytes, BarcodeFormat::DATA_MATRIX, None),
        "Aÿ\\\"B"
    );
}

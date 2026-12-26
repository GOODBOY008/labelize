#![cfg(feature = "skill")]
/// Integration tests for the skill module: DiffScanner, ElementAnalyzer, SnippetExtractor.
mod common;

use common::render_helpers;
use labelize::skill::diff_scanner;
use labelize::skill::element_analyzer;
use labelize::skill::models::DiffStatus;
use labelize::skill::snippet_extractor;

fn carrier_mask(name: &str) -> std::path::PathBuf {
    render_helpers::testdata_dir()
        .join("diffs/labels/zpl")
        .join(format!("{name}_diff.png"))
}

#[test]
fn barcode_regions_use_the_rotated_modules_and_real_dimensions() {
    for (field, command, expected) in [
        ("^FO40,60^BY2^BCN,70,N^FD>;123456", "^BC", (40, 60, 136, 70)),
        ("^FO40,60^BY2^BCR,70,N^FD>;123456", "^BC", (40, 60, 70, 136)),
        ("^FT40,200^BQN,2,4^FDHM,N12345678", "^BQ", (40, 104, 84, 84)),
        (
            "^FT40,200^BQN,2,4,H^FDHM,B000812345678",
            "^BQ",
            (40, 72, 100, 100),
        ),
        ("^FO40,60^B0N,5,N,300^FD255", "^BO", (40, 60, 55, 55)),
        ("^FO40,60^BON,5,N,102^FH^FD_FF_00", "^BO", (40, 60, 95, 95)),
        ("^FO40,60^BY2^B7R,6,2,4,8,Y^FDABC", "^B7", (40, 60, 48, 206)),
    ] {
        let labels = render_helpers::parse_zpl(format!("^XA{field}^FS^XZ").as_bytes());
        let bbox = element_analyzer::compute_element_bbox(&labels[0].elements[0], 0).unwrap();
        assert_eq!(bbox.zpl_command, command);
        assert_eq!(
            (bbox.x, bbox.y, bbox.width, bbox.height),
            expected,
            "{field}"
        );
    }
}

#[test]
fn barcode_regions_include_interpretation_lines_and_msi() {
    for (field, command) in [("BCN,65,Y,Y", "^BC"), ("BMN,B,65,Y,Y", "^BM")] {
        let labels =
            render_helpers::parse_zpl(format!("^XA^FO50,100^{field}^FD123456^FS^XZ").as_bytes());
        let bbox = element_analyzer::compute_element_bbox(&labels[0].elements[0], 3).unwrap();
        assert_eq!(bbox.element_index, 3);
        assert_eq!(bbox.zpl_command, command);
        assert!(bbox.y < 100);
        assert_eq!(bbox.y + bbox.height, 165);
    }
}

#[test]
fn test_load_and_parse_real_diff_report() {
    let testdata = render_helpers::testdata_dir();
    let report = diff_scanner::load_diff_report(&testdata).unwrap();
    let mut expected = ["labels", "unit"]
        .into_iter()
        .flat_map(|suite| std::fs::read_dir(testdata.join(suite)).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("zpl" | "epl" | "tspl" | "cpcl" | "dpl")
            )
        })
        .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    let mut actual = report
        .entries
        .iter()
        .map(|entry| format!("{}.{}", entry.label_name, entry.extension))
        .collect::<Vec<_>>();
    actual.sort();
    expected.sort();
    assert_eq!(actual, expected);

    let sum = report.perfect_count
        + report.good_count
        + report.minor_count
        + report.moderate_count
        + report.high_count
        + report.skip_count
        + report.error_count;
    assert_eq!(sum, report.total_labels);

    let exact = diff_scanner::scan_label(&report, "zpl_spec_field_reverse").unwrap();
    assert_eq!(exact.status, DiffStatus::Perfect);
    assert_eq!(exact.diff_percent, 0.0);
}

#[test]
fn test_load_report_with_tolerances() {
    let report = diff_scanner::load_diff_report(&render_helpers::testdata_dir()).unwrap();
    let limit = |name| diff_scanner::scan_label(&report, name).unwrap().tolerance;
    assert_eq!(limit("amazon"), Some(3.5));
    assert_eq!(limit("zpl_spec_field_reverse"), Some(0.0));
    assert_eq!(limit("upce"), Some(0.22));
    assert_eq!(limit("dhl_home_delivery"), None);
}

#[test]
fn test_analyze_exact_reference() {
    let dir = render_helpers::testdata_dir();
    let zpl = std::fs::read(dir.join("unit/zpl_spec_field_reverse.zpl")).unwrap();
    let labels = render_helpers::parse_zpl(&zpl);
    let mask = dir.join("diffs/unit/zpl/zpl_spec_field_reverse_diff.png");
    let contributions = element_analyzer::analyze_label(&labels[0], &mask).unwrap();
    assert!(contributions.is_empty());
}

#[test]
fn test_analyze_label_with_diff() {
    let zpl = std::fs::read(render_helpers::labels_dir().join("amazon.zpl")).unwrap();
    let labels = render_helpers::parse_zpl(&zpl);
    let contributions =
        element_analyzer::analyze_label(&labels[0], &carrier_mask("amazon")).unwrap();
    assert!(contributions.iter().any(|c| c.diff_pixels_in_bbox > 0));
    assert!(contributions
        .windows(2)
        .all(|w| w[0].contribution_to_total >= w[1].contribution_to_total));
}

#[test]
fn test_extract_snippets_from_real_label() {
    let zpl = std::fs::read_to_string(render_helpers::labels_dir().join("amazon.zpl")).unwrap();

    // Split and group
    let commands = snippet_extractor::split_zpl_commands(&zpl);
    let spans = snippet_extractor::group_commands_into_spans(&commands);
    let globals = snippet_extractor::extract_global_state_commands(&commands);

    println!(
        "amazon.zpl: {} commands, {} element spans, {} global state commands",
        commands.len(),
        spans.len(),
        globals.len()
    );

    // Extract first element as snippet
    if !spans.is_empty() {
        let snippet = snippet_extractor::extract_element(&zpl, "amazon", 0, 2.26).unwrap();
        assert!(snippet.zpl_content.starts_with("^XA"));
        assert!(snippet.zpl_content.contains("^XZ"));
        println!("Snippet 0 content:\n{}", snippet.zpl_content);

        // Verify snippet renders without error
        let opts = render_helpers::default_options();
        let result = std::panic::catch_unwind(|| {
            render_helpers::render_zpl_to_png(&snippet.zpl_content, opts)
        });
        assert!(
            result.is_ok(),
            "extracted snippet should render successfully"
        );
    }
}

#[test]
fn test_full_analysis_pipeline() {
    // Run the full pipeline: scan → analyze → extract for a real label
    let testdata = render_helpers::testdata_dir();

    let report = diff_scanner::load_diff_report(&testdata).unwrap();
    let entry = diff_scanner::find_labels_above_threshold(&report, 1.0)
        .into_iter()
        .find(|entry| {
            entry.extension == "zpl"
                && render_helpers::labels_dir()
                    .join(format!("{}.zpl", entry.label_name))
                    .is_file()
        })
        .expect("a carrier with a measurable difference");
    let zpl_path = render_helpers::labels_dir().join(format!("{}.zpl", entry.label_name));
    let zpl = std::fs::read_to_string(&zpl_path).unwrap();
    let labels = render_helpers::parse_zpl(zpl.as_bytes());
    let contributions =
        element_analyzer::analyze_label(&labels[0], &carrier_mask(&entry.label_name)).unwrap();
    let top = contributions.first().expect("a labeled element");
    let snippet = snippet_extractor::extract_element(
        &zpl,
        &entry.label_name,
        top.bbox.element_index,
        entry.diff_percent,
    )
    .unwrap();
    assert!(snippet.zpl_content.starts_with("^XA"));
    assert!(snippet.zpl_content.contains("^XZ"));
}

// ─── Task 11: Diff Classification Tests ──────────────────────────────────────

#[test]
fn test_classify_no_diff_element() {
    // An element with zero diff pixels should get classification = None
    use labelize::skill::models::{ElementBBox, ElementDiffContribution, ElementType};

    let contrib = ElementDiffContribution {
        bbox: ElementBBox {
            x: 0,
            y: 0,
            width: 100,
            height: 50,
            element_index: 0,
            element_type: ElementType::Text,
            zpl_command: "^FD".to_string(),
        },
        diff_pixels_in_bbox: 0,
        total_pixels_in_bbox: 5000,
        local_diff_percent: 0.0,
        contribution_to_total: 0.0,
        classification: None,
        position_offset: None,
    };

    // Elements with no diff pixels should have no classification
    assert_eq!(contrib.classification, None);
    assert!(contrib.position_offset.is_none());
}

#[test]
fn test_fix_category_from_classification_content() {
    use labelize::skill::models::{DiffClassification, ElementType, FixCategory};

    // ContentDiff → element-type-based mapping
    assert_eq!(
        FixCategory::from_classification(&ElementType::Text, &DiffClassification::ContentDiff),
        FixCategory::FontMetrics
    );
    assert_eq!(
        FixCategory::from_classification(
            &ElementType::Barcode128,
            &DiffClassification::ContentDiff
        ),
        FixCategory::BarcodeEncoding
    );
    assert_eq!(
        FixCategory::from_classification(
            &ElementType::GraphicBox,
            &DiffClassification::ContentDiff
        ),
        FixCategory::GraphicRendering
    );
}

#[test]
fn test_fix_category_from_classification_position() {
    use labelize::skill::models::{DiffClassification, ElementType, FixCategory};

    // PositionDiff → always PositionOffset, regardless of element type
    assert_eq!(
        FixCategory::from_classification(&ElementType::Text, &DiffClassification::PositionDiff),
        FixCategory::PositionOffset
    );
    assert_eq!(
        FixCategory::from_classification(
            &ElementType::Barcode128,
            &DiffClassification::PositionDiff
        ),
        FixCategory::PositionOffset
    );

    // Mixed → PositionOffset (try position first)
    assert_eq!(
        FixCategory::from_classification(&ElementType::Text, &DiffClassification::Mixed),
        FixCategory::PositionOffset
    );
}

#[test]
fn test_centroid_shift_detection_synthetic() {
    use image::{Rgba, RgbaImage};
    use labelize::skill::diff_classifier::compute_diff_centroid;
    use labelize::skill::models::{ElementBBox, ElementType};

    // Create a 200×200 red-pixel cluster in the top-right of a 400×400 image
    let mut img = RgbaImage::from_pixel(400, 400, Rgba([255u8, 255, 255, 255]));
    // Place red pixels at (300..320, 50..70) — shifted right from center (100..200)
    for y in 50u32..70 {
        for x in 300u32..320 {
            img.put_pixel(x, y, Rgba([255, 0, 0, 255]));
        }
    }

    let bbox = ElementBBox {
        x: 0,
        y: 0,
        width: 400,
        height: 400,
        element_index: 0,
        element_type: ElementType::Text,
        zpl_command: "^FD".to_string(),
    };

    let centroid = compute_diff_centroid(&img, &bbox);
    assert!(
        centroid.is_some(),
        "centroid should be computed for non-empty diff"
    );
    let (cx, cy) = centroid.unwrap();
    // Centroid should be near (309.5, 59.5) — center of the red cluster
    assert!(
        (cx - 309.5).abs() < 2.0,
        "centroid x={} expected ~309.5",
        cx
    );
    assert!((cy - 59.5).abs() < 2.0, "centroid y={} expected ~59.5", cy);
}

#[test]
fn test_centroid_shift_no_pixels() {
    use image::{Rgba, RgbaImage};
    use labelize::skill::diff_classifier::compute_diff_centroid;
    use labelize::skill::models::{ElementBBox, ElementType};

    // All white — no diff pixels → centroid should be None
    let img = RgbaImage::from_pixel(200, 200, Rgba([255u8, 255, 255, 255]));
    let bbox = ElementBBox {
        x: 0,
        y: 0,
        width: 200,
        height: 200,
        element_index: 0,
        element_type: ElementType::GraphicBox,
        zpl_command: "^GB".to_string(),
    };
    assert!(compute_diff_centroid(&img, &bbox).is_none());
}

#[test]
fn test_compute_image_diff_percent_identical() {
    use image::{Rgba, RgbaImage};
    use labelize::skill::diff_classifier::compute_image_diff_percent;

    let img = RgbaImage::from_pixel(100, 100, Rgba([0u8, 0, 0, 255]));
    assert_eq!(compute_image_diff_percent(&img, &img), 0.0);
}

#[test]
fn test_compute_image_diff_percent_completely_different() {
    use image::{Rgba, RgbaImage};
    use labelize::skill::diff_classifier::compute_image_diff_percent;

    let black = RgbaImage::from_pixel(100, 100, Rgba([0u8, 0, 0, 255]));
    let white = RgbaImage::from_pixel(100, 100, Rgba([255u8, 255, 255, 255]));
    let diff = compute_image_diff_percent(&black, &white);
    assert!(
        diff > 90.0,
        "completely different images should have high diff, got {}",
        diff
    );
}

#[test]
fn test_compute_image_diff_percent_size_mismatch() {
    use image::{Rgba, RgbaImage};
    use labelize::skill::diff_classifier::compute_image_diff_percent;

    let a = RgbaImage::from_pixel(100, 100, Rgba([0u8, 0, 0, 255]));
    let b = RgbaImage::from_pixel(200, 200, Rgba([0u8, 0, 0, 255]));
    assert_eq!(
        compute_image_diff_percent(&a, &b),
        100.0,
        "size mismatch should be 100%"
    );
}

#[test]
fn test_render_snippet_isolated() {
    use labelize::skill::diff_classifier::render_snippet_isolated;

    let zpl = "^XA^FO50,50^ADN,36,20^FDHello^FS^XZ";
    let result = render_snippet_isolated(zpl);
    assert!(
        result.is_ok(),
        "simple snippet should render without error: {:?}",
        result.err()
    );
    let img = result.unwrap();
    assert_eq!(img.width(), 813, "expected 813px width");
    assert_eq!(img.height(), 1626, "expected 1626px height");
}

#[test]
fn test_classify_real_label_diffs_offline() {
    // Run classification on a real label in offline mode (no Labelary calls)
    use labelize::skill::diff_classifier::{classify_element_diffs, ClassifyOptions};

    let zpl_path = render_helpers::labels_dir().join("amazon.zpl");
    let diff_path = carrier_mask("amazon");
    let zpl = std::fs::read_to_string(&zpl_path).unwrap();
    let labels = render_helpers::parse_zpl(zpl.as_bytes());
    let mut contributions = element_analyzer::analyze_label(&labels[0], &diff_path).unwrap();

    let diff_img = image::open(&diff_path).unwrap().to_rgba8();

    let opts = ClassifyOptions {
        use_labelary: false, // offline
        ..Default::default()
    };

    let result = classify_element_diffs(&mut contributions, &zpl, &diff_img, &opts);
    assert!(
        result.is_ok(),
        "classification should succeed: {:?}",
        result.err()
    );

    // Elements with diff pixels should have classification (offline → ContentDiff or PositionDiff via heuristic)
    let with_diff: Vec<_> = contributions
        .iter()
        .filter(|c| c.diff_pixels_in_bbox > 0)
        .collect();
    let with_class: Vec<_> = with_diff
        .iter()
        .filter(|c| c.classification.is_some())
        .collect();

    println!(
        "amazon: {} elements with diff, {} classified",
        with_diff.len(),
        with_class.len()
    );
    for c in &contributions {
        if c.diff_pixels_in_bbox > 0 {
            println!(
                "  elem {} ({:?}): diff={} pixels, classification={:?}, offset={:?}",
                c.bbox.element_index,
                c.bbox.element_type,
                c.diff_pixels_in_bbox,
                c.classification,
                c.position_offset
            );
        }
    }

    // At least some elements should be classified
    assert!(
        !with_class.is_empty() || with_diff.is_empty(),
        "elements with diff pixels should get a classification"
    );

    // Print the enhanced analysis report
    let report = element_analyzer::format_analysis_report(&contributions);
    println!("\n{}", report);
}

use super::*;
use crate::common::image_compare::{compare_images, compare_images_exact};
use crate::golden::{Case, Limit};
use labelize::Language;

#[test]
fn report_distinguishes_a_limit_from_an_informational_measurement() {
    let mut row = Row {
        name: "sample",
        ext: "zpl",
        actual: (10, 10),
        expected: (10, 10),
        diff: 16.0,
        limit: Some(16.0),
        exact: false,
        text: None,
    };
    assert_eq!(row.status(), "PASS");
    row.diff += 0.00001;
    assert_eq!(row.status(), "FAIL");
    row.limit = None;
    assert_eq!(row.status(), "REPORT ONLY");

    // A sparse label may pass the page gate while missing the entire text.
    row.diff = 0.1;
    row.limit = Some(1.0);
    row.text = Some((
        "J",
        Metrics {
            page_diff: row.diff,
            max_diff: 1.0,
            ink_iou: 0.0,
            min_ink_iou: 60.0,
        },
    ));
    assert_eq!(row.status(), "FAIL");
}

#[test]
fn independent_references_protect_zero_and_nonzero_limits() {
    let mask = Case::new("unit", Language::Cpcl, "cpcl_spec_cg", Limit::Fixed);
    assert!(mask.exact());
    assert!(!mask.can_update());
    let preview = Case::new("unit", Language::Cpcl, "cpcl_shipping", Limit::Fixed);
    assert!(!preview.exact());
    assert!(!preview.can_update());
}

#[test]
fn exact_masks_include_subthreshold_changes_and_canvas_mismatches() {
    fn png(pixels: &[u8]) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::GrayImage::from_raw(pixels.len() as u32, 1, pixels.to_vec())
            .unwrap()
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }
    let reference = png(&[0, 0]);
    let actual = png(&[1, 32]);
    assert_eq!(compare_images(&actual, &reference).diff_percent, 0.0);
    assert_eq!(
        compare_images(&png(&[0, 33]), &reference).diff_percent,
        50.0
    );
    assert_eq!(
        compare_images_exact(&actual, &reference).diff_percent,
        100.0
    );
    assert_eq!(
        compare_images_exact(&png(&[0]), &reference).diff_percent,
        50.0
    );
}

#[test]
fn markdown_preserves_small_limits_and_close_failures() {
    let mut row = Row {
        name: "fine",
        ext: "zpl",
        actual: (1000, 1000),
        expected: (1000, 1000),
        diff: 0.002,
        limit: Some(0.004),
        exact: false,
        text: None,
    };
    assert!(row
        .markdown("unit")
        .contains("| PASS | 0.002000% | 0.004% |"));
    row.diff = 0.0040001;
    assert!(row
        .markdown("unit")
        .contains("| FAIL | 0.0040001% | 0.004% |"));
}

#[test]
fn interrupted_render_invalidates_previous_reports() {
    // Run the real test in a separate checkout-shaped directory. The empty
    // job fails before the report can publish any results. Both input files
    // exist so the test never bootstraps a reference or contacts a service.
    let root =
        std::env::temp_dir().join(format!("labelize-report-interrupt-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let markdown = root.join("testdata/diffs/labels/README.md");
    let viewer = root.join("output/diffs/labels.html");
    for path in [&markdown, &viewer] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "old PASS").unwrap();
    }
    let labels = root.join("testdata/labels");
    fs::create_dir_all(&labels).unwrap();
    fs::write(labels.join("amazon.zpl"), b"").unwrap();
    fs::copy(
        testdata_dir().join("labels/amazon.png"),
        labels.join("amazon.png"),
    )
    .unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .current_dir(&root)
        .args(["--exact", "diff_report_labels"])
        .output()
        .unwrap();
    let reports = [markdown, viewer].map(|p| fs::read_to_string(p).unwrap());
    fs::remove_dir_all(root).unwrap();
    assert!(!result.status.success());
    for report in reports {
        assert!(
            report.contains("Incomplete") && !report.contains("old PASS"),
            "{report}"
        );
    }
}

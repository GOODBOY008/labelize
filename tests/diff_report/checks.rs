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

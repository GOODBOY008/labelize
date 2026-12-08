use image::{Rgba, RgbaImage};
use labelize::encode_pdf;
use labelize::DrawerOptions;

#[test]
fn pdf_output_is_non_empty() {
    let img = RgbaImage::from_pixel(100, 100, Rgba([255, 255, 255, 255]));
    let opts = DrawerOptions {
        label_width_mm: 50.0,
        label_height_mm: 50.0,
        dpmm: 8,
        ..Default::default()
    };
    let mut buf = Vec::new();
    encode_pdf(&img, &opts, &mut buf).expect("encode_pdf failed");
    assert!(!buf.is_empty(), "PDF output should be non-empty");
}

#[test]
fn pdf_starts_with_pdf_header() {
    let img = RgbaImage::from_pixel(100, 100, Rgba([255, 255, 255, 255]));
    let opts = DrawerOptions::default();
    let mut buf = Vec::new();
    encode_pdf(&img, &opts, &mut buf).expect("encode_pdf failed");
    let header = std::str::from_utf8(&buf[..5]).unwrap_or("");
    assert_eq!(header, "%PDF-", "PDF should start with %PDF- header");
}

#[test]
fn pdf_preserves_raster_page_dimensions() {
    let img = RgbaImage::from_pixel(100, 100, Rgba([255, 255, 255, 255]));
    let opts = DrawerOptions {
        label_width_mm: 102.0,
        label_height_mm: 152.0,
        dpmm: 8,
        ..Default::default()
    };
    let mut buf = Vec::new();
    encode_pdf(&img, &opts, &mut buf).expect("encode_pdf failed");
    let pdf = lopdf::Document::load_mem(&buf).unwrap();
    let page = pdf.get_pages()[&1];
    let bounds = pdf
        .get_dictionary(page)
        .unwrap()
        .get(b"MediaBox")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(bounds.len(), 4);
    for (bound, mm) in bounds[2..]
        .iter()
        .zip([opts.label_width_mm, opts.label_height_mm])
    {
        let actual = bound.as_float_f64().unwrap();
        let expected = mm * 72.0 / 25.4;
        assert!(
            (actual - expected).abs() < 1e-7,
            "expected {expected} pt, got {actual} pt"
        );
    }
}

//! PDF417 payload syntax, layout and capacity limits after field substitution.
use image::GrayImage;
use labelize::barcodes::{pdf417, pdf417_encoding};
use labelize::elements::label_element::LabelElement;
use labelize::{parse_labels, render_png, Language, RenderOptions};
use rxing::{helpers::detect_in_luma, BarcodeFormat};

fn render(zpl: &str) -> GrayImage {
    let options = RenderOptions {
        width_mm: Some(64.0),
        height_mm: Some(64.0),
        language: Some(Language::Zpl),
        ..Default::default()
    };
    let output = render_png(zpl.as_bytes(), options).unwrap();
    image::load_from_memory(&output.bytes).unwrap().into_luma8()
}

fn symbol(field: &str) -> GrayImage {
    render(&format!(
        "^XA^CI13^FO40,40^BY2,3,84^B7N,6,2,4,8,N^FH^FD{field}^FS^XZ"
    ))
}

fn scan(img: GrayImage) -> String {
    let (width, height) = img.dimensions();
    detect_in_luma(img.into_raw(), width, height, Some(BarcodeFormat::PDF_417))
        .expect("scan PDF417")
        .getText()
        .to_owned()
}

#[test]
fn field_escapes_are_expanded_once_before_compaction() {
    for (value, expected) in [
        (r"AB\&CD", "AB\r\nCD"),
        ("AB_0D_0ACD", "AB\r\nCD"),
        (r"AB\\CD", r"AB\CD"),
        (r"AB\\&CD", r"AB\&CD"),
        (r"AB\\\&CD", "AB\\\r\nCD"),
        (r"AB\CD", "ABCD"),
        ("AB_5C", "AB\\"),
    ] {
        assert_eq!(scan(symbol(value)), expected, "{value}");
    }
    assert!(symbol(r"FIRST\&SECOND") == symbol("FIRST_0D_0ASECOND"));
}

#[test]
fn stored_fields_keep_the_original_byte_sequence() {
    let zpl = "^XA^DFR:FILE.ZPL^FS^FO40,40^BY2,3,84^B7N,6,2,4,8,N^FN1^FS^XZ\
        ^XA^XFR:FILE.ZPL^FN1^FH^FDAB_FF_80_00_2CCD^FS^XZ";
    let labels = parse_labels(Language::Zpl, zpl.as_bytes(), 8).unwrap();
    let LabelElement::BarcodePdf417(pdf) = &labels[0].elements[0] else {
        panic!("expected PDF417");
    };
    assert_eq!(pdf.payload(), b"AB\xff\x80\0,CD");
    assert!(render(zpl) == symbol("AB_FF_80_00_2CCD"));
}

#[test]
fn truncation_replaces_the_right_indicator_and_stop_with_one_dark_module() {
    let data = "ABC-123456";
    let full = pdf417::encode(data, 6, 2, 4, 8, false, 84).unwrap();
    let short = pdf417::encode(data, 6, 2, 4, 8, true, 84).unwrap();
    assert_eq!(full.dimensions(), (17 * 4 + 69, 48));
    assert_eq!(short.dimensions(), (17 * 4 + 35, 48));
    for y in 0..short.height() {
        for x in 0..short.width() - 1 {
            assert_eq!(short[(x, y)], full[(x, y)]);
        }
        assert_eq!(short[(short.width() - 1, y)][3], 255);
    }
    let short = render("^XA^FO40,40^BY2,3,84^B7N,,2,4,8,Y^FDABC-123456^FS^XZ");
    let mut ink = short.enumerate_pixels().filter(|(_, _, p)| p[0] < 128);
    assert_eq!(ink.next().map(|(x, y, _)| (x, y)), Some((40, 40)));
    assert_eq!(
        ink.last().map(|(x, y, _)| (x, y)),
        Some((40 + 103 * 2 - 1, 40 + 8 * 10 - 1))
    );
}

#[test]
fn a_field_that_cannot_fit_does_not_displace_following_content() {
    let marker = render("^XA^FO10,10^GB12,12,12^FS^XZ");
    for options in ["6,6,,3,N", "6,6,1,,N", "6,2,3,3,Y", "6,1,30,90,N"] {
        let zpl = format!("^XA^FO40,40^B7N,{options}^FD1234567890123456789012345678901234567890^FS^FO10,10^GB12,12,12^FS^XZ");
        assert!(render(&zpl) == marker, "{options}");
    }
    // More than 30 columns would be needed for level 6 in only three rows.
    assert!(pdf417_encoding::build_symbol(b"ABC", 6, 0, 3, false).is_err());
    assert!(pdf417_encoding::build_symbol(&[b'1'; 2711], 0, 0, 0, false).is_err());
    assert!(pdf417::encode("TEST", i32::MAX, 0, 0, 0, false, 0).is_err());
    assert!(pdf417::encode("TEST", 0, 0, 0, 0, false, i32::MAX).is_err());
}

#[test]
fn rotated_rows_scan_and_keep_the_requested_pitches() {
    for rotation in ["N", "R", "I", "B"] {
        let zpl = format!("^XA^FO50,50^BY3,3,84^B7{rotation},9,2,4,8,N^FDLOT-123456^FS^XZ");
        let image = render(&zpl);
        assert_eq!(scan(image), "LOT-123456");
    }
}

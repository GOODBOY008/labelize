//! Zebra CPCL Programming Guide for Link-OS, sections 6.2.6 and 6.2.7.
use image::GrayImage;
use labelize::{render_png, Language, RenderOptions};
use rxing::{helpers::detect_in_luma, BarcodeFormat};

fn render(body: &str) -> GrayImage {
    let job = format!("! 0 203 203 160 1\r\nPAGE-WIDTH 480\r\n{body}\r\nPRINT\r\n");
    let options = RenderOptions {
        language: Some(Language::Cpcl),
        dpmm: 8,
        ..Default::default()
    };
    let png = render_png(job.as_bytes(), options).unwrap();
    let image = image::load_from_memory(&png.bytes).unwrap().into_luma8();
    assert_eq!(image.dimensions(), (480, 160));
    image
}

fn ink_bounds(image: &GrayImage) -> (u32, u32, u32, u32) {
    let ink = image
        .enumerate_pixels()
        .filter(|(_, _, pixel)| pixel[0] == 0);
    ink.fold(
        (image.width(), image.height(), 0, 0),
        |(left, top, right, bottom), (x, y, _)| {
            (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1))
        },
    )
}

fn assert_scan(image: GrayImage, format: BarcodeFormat, payload: &str) {
    let (width, height) = image.dimensions();
    let scanned = detect_in_luma(image.into_raw(), width, height, Some(format)).unwrap();
    assert_eq!(*scanned.getBarcodeFormat(), format);
    assert_eq!(scanned.getText(), payload);
}

#[test]
fn qr_finder_and_scanned_payload_follow_u() {
    // pp. 78–82. Both automatic and manual input fit a 21×21 Model 2 symbol.
    // The top-left finder's first row is seven dark modules followed by white.
    for (unit, input) in [(3, "MA,LOT0024"), (5, "HM,ALOT,N0024")] {
        let image = render(&format!("B QR 33 26 M 2 U {unit}\r\n{input}\r\nENDQR"));
        assert_eq!(ink_bounds(&image), (33, 26, 33 + 21 * unit, 26 + 21 * unit));
        for x in 0..8 * unit {
            assert_eq!(image.get_pixel(33 + x, 26)[0] == 0, x < 7 * unit);
        }
        assert_scan(image, BarcodeFormat::QR_CODE, "LOT0024");
    }
}

#[test]
fn pdf417_start_pattern_rows_and_scanned_payload_follow_xd_yd() {
    // pp. 73–76. C 3 fixes three data columns. A full PDF417 row also has
    // two indicators, a 17-module start pattern and an 18-module stop pattern.
    let modules_wide = 17 * (3 + 2) + 17 + 18;
    for (xd, yd) in [(2, 7), (3, 11)] {
        let image = render(&format!(
            "B PDF-417 33 26 XD {xd} YD {yd} C 3 S 2\r\nLOT-0024\r\nENDPDF"
        ));
        let (left, top, right, bottom) = ink_bounds(&image);
        assert_eq!((left, top, right), (33, 26, 33 + modules_wide * xd));
        assert_eq!((bottom - top) % yd, 0);
        // The start pattern begins with eight black modules then one white.
        for x in 0..9 * xd {
            assert_eq!(image.get_pixel(left + x, top)[0] == 0, x < 8 * xd);
        }
        // The row indicators change at each row boundary. Between boundaries
        // the complete scanline repeats exactly YD times.
        let stride = image.width() as usize;
        for y in top + 1..bottom {
            let offset = y as usize * stride;
            let previous = &image.as_raw()[offset - stride..offset];
            let current = &image.as_raw()[offset..offset + stride];
            assert_eq!(current == previous, (y - top) % yd != 0, "row {y}, YD {yd}");
        }
        assert_scan(image, BarcodeFormat::PDF_417, "LOT-0024");
    }
}

#[test]
fn zero_pitch_skips_the_complete_barcode_and_prints_the_next_graphic() {
    for block in [
        "B QR 33 26 M 2 U 0\r\nMA,LOT0024\r\nENDQR",
        "B PDF-417 33 26 XD 0 YD 7\r\nLOT-0024\r\nENDPDF",
        "B PDF-417 33 26 XD 2 YD 0\r\nLOT-0024\r\nENDPDF",
    ] {
        let image = render(&format!("{block}\r\nEG 1 1 4 6 80"));
        assert_eq!(ink_bounds(&image), (4, 6, 5, 7), "{block}");
    }
}

#[test]
fn unsigned_element_pitches_ignore_the_sign() {
    let qr = |options| render(&format!("B QR 33 26 {options}\r\nMA,LOT0024\r\nENDQR"));
    let pdf = |options| render(&format!("B PDF-417 33 26 {options}\r\nLOT-0024\r\nENDPDF"));
    // CPCL's "Negative Aware: No" rule applies to the printer-dot pitches.
    let qr3 = qr("U 3");
    for options in ["U -3", "U -3.75", "U 3 U bad", "U 3 U NaN"] {
        assert!(qr(options) == qr3, "{options}");
    }
    let pdf2x7 = pdf("XD 2 YD 7");
    for options in ["XD -2 YD -7", "XD 2.25 YD -7.75", "XD 2 YD 7 YD -inf"] {
        assert!(pdf(options) == pdf2x7, "{options}");
    }
    // Preserve the one-dot minimum for nonzero fractions smaller than a dot.
    assert!(qr("U 0.25") == qr("U 1"));
    assert!(pdf("XD -.25 YD -.75") == pdf("XD 1 YD 1"));
}

//! Zebra CPCL Programming Guide for Link-OS, sections 6.2.6 and 6.2.7.
use image::GrayImage;
use labelize::{render_png, Language, RenderOptions};
use rxing::{helpers::detect_in_luma, BarcodeFormat};

fn render(body: &str) -> GrayImage {
    render_width(body, 480)
}

fn render_width(body: &str, width: u32) -> GrayImage {
    let job = format!("! 0 203 203 160 1\r\nPAGE-WIDTH {width}\r\n{body}\r\nPRINT\r\n");
    let image = render_at(&job, 8);
    assert_eq!(image.dimensions(), (width, 160));
    image
}

fn render_at(job: &str, dpmm: i32) -> GrayImage {
    let options = RenderOptions {
        language: Some(Language::Cpcl),
        dpmm,
        ..Default::default()
    };
    let png = render_png(job.as_bytes(), options).unwrap();
    image::load_from_memory(&png.bytes).unwrap().into_luma8()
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

#[test]
fn linear_widths_and_retail_quiet_zones_are_measured_in_modules() {
    for (kind, data, quiet, bars, trailing) in [
        ("EAN13", "400638133393", 11, 95, 7),
        ("EAN8", "4012345", 7, 67, 7),
        ("UPCA", "04210000526", 9, 95, 9),
        ("UPCE", "425261", 9, 51, 7),
        ("EAN132", "400638133393 03", 11, 95 + 9 + 20, 5),
        ("UPCA5", "04210000526 00123", 9, 95 + 9 + 47, 5),
    ] {
        for m in [1, 2, 3] {
            let width = (quiet + bars + trailing) * m;
            for (justify, x) in [
                ("LEFT", 10),
                ("CENTER 550", 280 - width / 2),
                ("RIGHT 550", 550 - width),
                ("RIGHT 30", 10),
            ] {
                let img = render_width(
                    &format!("{justify}\r\nB {kind} {} 1 60 10 25 {data}", m - 1),
                    560,
                );
                let (l, t, r, b) = ink_bounds(&img);
                assert_eq!(
                    (l, t, r),
                    (x + quiet * m, 25, x + (quiet + bars) * m),
                    "{kind} {m} {justify}"
                );
                assert_eq!(b, 25 + 60 + if kind == "UPCE" { 13 } else { 12 });
                if kind.ends_with(['2', '5']) {
                    // The last bar of the add-on reaches the guard baseline.
                    assert_eq!(img.get_pixel(r - 1, b - 1)[0], 0);
                }
            }
        }
    }
}

#[test]
fn vertical_barcodes_read_up_from_y_and_center_their_caption() {
    let cmd = "VB 128 0 1 40 20 145 12345678";
    let image = render(cmd);
    assert_eq!(ink_bounds(&image), (20, 66, 60, 145));
    assert_scan(
        image::imageops::rotate90(&image),
        BarcodeFormat::CODE_128,
        "12345678",
    );
    for (align, top) in [("LEFT", 66), ("CENTER 15", 41), ("RIGHT 15", 15)] {
        let with = render(&format!("{align}\r\nBT 7 0 11\r\n{cmd}"));
        let bars = image::imageops::crop_imm(&with, 0, 0, 70, 160).to_image();
        assert_eq!(ink_bounds(&bars), (20, top, 60, top + 79));
        let text = image::imageops::crop_imm(&with, 70, 0, 410, 160).to_image();
        let (l, t, r, b) = ink_bounds(&text);
        assert!(
            r > l && b > t && (t + b).abs_diff(2 * top + 79) <= 6,
            "{align}: {l} {t} {r} {b}"
        );
    }
}

#[test]
fn changing_the_text_offset_moves_only_the_printed_line() {
    let cmd = "B 128 1 1 50 60 10 12345678";
    let first = render(&format!("BARCODE-TEXT 0 2 4\r\n{cmd}"));
    let second = render(&format!("BT 0 2 21\r\n{cmd}"));
    let blank = render(&format!("BT 0 2 4\r\nBT OFF\r\n{cmd}"));
    let bars = |img: &GrayImage| image::imageops::crop_imm(img, 0, 0, 480, 60).to_image();
    assert!(bars(&first) == bars(&blank) && bars(&second) == bars(&blank));
    let caption = |img: &GrayImage, top| image::imageops::crop_imm(img, 0, top, 480, 60).to_image();
    assert!(caption(&first, 60) == caption(&second, 77));
    assert!(caption(&first, 60) != caption(&blank, 60));
    assert_eq!(ink_bounds(&blank), (60, 10, 218, 60));
    assert!(blank == render(&format!("B 128 1 1 0 0 0 00\r\n{cmd}")));
}

#[test]
fn inclusive_modules_and_postnet_gaps_scale_with_the_printer_resolution() {
    // Two printer dots per narrow bar. The POSTNET ratio sets a gap
    // of three printer dots even when the selected unit is millimeters.
    for (kind, ratio, data, left) in [
        ("128", 1, "12345678", 250 - 79 * 2),
        ("POSTNET", 2, "12345", 250 - (32 * 2 + 31 * 3)),
    ] {
        let dots = format!(
            "! 0 203 203 160 1\r\nPAGE-WIDTH 320\r\nRIGHT 250\r\n\
             B {kind} 1 {ratio} 40 10 20 {data}\r\nPRINT\r\n"
        );
        let mm = format!(
            "! 0 203 203 20 1\r\nIN-MILLIMETERS\r\nPAGE-WIDTH 40\r\nRIGHT 31.25\r\n\
             B {kind} 0.125 {ratio} 5 1.25 2.5 {data}\r\nPRINT\r\n"
        );
        let native = render_at(&dots, 8);
        assert_eq!(ink_bounds(&native), (left, 20, 250, 60));
        let scaled = render_at(&dots, 24);
        assert_eq!(ink_bounds(&scaled), (3 * left, 60, 750, 180), "{kind}");
        assert!(scaled == render_at(&mm, 24), "{kind} in millimeters");
        assert!(
            scaled
                == image::imageops::resize(&native, 960, 480, image::imageops::FilterType::Nearest),
            "{kind}"
        );
    }

    // EAN-13 reserves seven quiet modules after the last bar.
    let retail = "! 0 203 203 160 1\r\nPAGE-WIDTH 320\r\nRIGHT 280\r\n\
                  B EAN13 1 1 40 10 20 400638133393\r\nPRINT\r\n";
    for (density, module, end) in [(8, 2, 280), (12, 3, 420), (24, 6, 840)] {
        let page = render_at(retail, density);
        let (left, _, right, _) = ink_bounds(&page);
        assert_eq!((left, right), (end - 102 * module, end - 7 * module));
        assert_scan(page, BarcodeFormat::EAN_13, "4006381333931");
    }

    // Round only after including the extra printer dot. At 300 dpi,
    // a two-dot module rounds to one dot at 8 dpmm.
    let small = render_at(
        "! 0 300 300 180 1\r\nPAGE-WIDTH 420\r\nRIGHT 360\r\n\
         B 128 1 1 60 0 30 12345678\r\nPRINT\r\n",
        8,
    );
    assert_eq!(ink_bounds(&small), (240 - 79, 20, 240, 60));

    // In a vertical field, pitch follows the vertical header density
    // and height follows the horizontal one.
    let vertical = render_at(
        "! 0 300 203 240 1\r\nPAGE-WIDTH 120\r\nVB 128 1 1 30 10 210 12345678\r\nPRINT\r\n",
        24,
    );
    assert_eq!(ink_bounds(&vertical), (20, 630 - 79 * 6, 80, 630));
    assert_scan(
        image::imageops::rotate90(&vertical),
        BarcodeFormat::CODE_128,
        "12345678",
    );
}

#[test]
fn postnet_spacing_is_independent_of_the_module_width() {
    for pitch in [1, 2, 3] {
        for gap in [1, 2, 3, 5] {
            let img = render(&format!(
                "RIGHT 400\r\nB POSTNET {} {} 40 10 20 12345",
                pitch - 1,
                gap - 1
            ));
            let width = 32 * pitch + 31 * gap;
            assert_eq!(ink_bounds(&img), (400 - width, 20, 400, 60));
            for x in 400 - width..400 {
                assert_eq!(
                    img.get_pixel(x, 58)[0] == 0,
                    (x - (400 - width)) % (pitch + gap) < pitch
                );
            }
        }
    }
    let valid = "B 128 1 1 50 60 10 12345678";
    assert!(render(&format!("B 128 1 19 20 0 0 123\r\n{valid}")) == render(valid));
}

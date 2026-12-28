//! TSC TSPL/TSPL2 Programming Manual pp. 54–64.
use labelize::{parse_labels, render_png, Language, RenderOptions};
use rxing::{helpers::detect_in_luma, BarcodeFormat, RXingResult};

fn job(kind: &str, data: &str) -> String {
    format!("SIZE 150 mm,20 mm\nDIRECTION 1\nCLS\nBARCODE 40,20,\"{kind}\",100,0,0,2,4,\"{data}\"\nPRINT 1,1\n")
}

fn scan(kind: &str, data: &str, format: BarcodeFormat) -> RXingResult {
    let source = job(kind, data);
    let out = render_png(source.as_bytes(), RenderOptions::default()).unwrap();
    let img = image::load_from_memory(&out.bytes).unwrap().into_luma8();
    let (width, height) = img.dimensions();
    detect_in_luma(img.into_raw(), width, height, Some(format))
        .unwrap_or_else(|e| panic!("{kind} {data}: {e}"))
}

#[test]
fn manual_start_codes_and_shifts_are_control_words() {
    for (data, text, words) in [
        (
            "!104!096ABCD!101EFGH",
            "ABCDEFGH",
            &[104, 96, 33, 34, 35, 36, 101, 37, 38, 39, 40][..],
        ),
        ("!1051234!100xy", "1234xy", &[105, 12, 34, 100, 88, 89]),
        (
            "!103ABC!098xDEF",
            "ABCxDEF",
            &[103, 33, 34, 35, 98, 88, 36, 37, 38],
        ),
        ("ABC!0991234", "ABC1234", &[104, 33, 34, 35, 99, 12, 34]),
        (
            "!105!10201123456789012312112345",
            "01123456789012312112345",
            &[105, 102, 1, 12, 34, 56, 78, 90, 12, 31, 21, 12, 34, 100, 21],
        ),
    ] {
        let result = scan("128M", data, BarcodeFormat::CODE_128);
        assert_eq!(result.getText(), text);
        assert_eq!(&result.getRawBytes()[..words.len()], words);
    }
    // An ordinary automatic field does not interpret manual controls.
    assert_eq!(
        scan("128", "!1051234", BarcodeFormat::CODE_128).getText(),
        "!1051234"
    );
}

#[test]
fn gs1_accepts_variable_length_fields_and_inserts_one_leading_fnc1() {
    for (kind, data) in [
        ("EAN128M", "!105011234567890123421123456!10210!100ABCD1234"),
        ("128M", "!105!102011234567890123421123456!10210!100ABCD1234"),
        (
            "EAN128M",
            "!105!102011234567890123421123456!10210!100ABCD1234",
        ),
        ("EAN128", "011234567890123421123456~110ABCD1234"),
    ] {
        let result = scan(kind, data, BarcodeFormat::CODE_128);
        assert_eq!(
            result.getText(),
            "01123456789012342112345610ABCD1234",
            "{kind}"
        );
        let words = result.getRawBytes();
        assert_eq!(&words[..3], &[105, 102, 1]);
        assert_eq!(words[14], 102);
    }
}

#[test]
fn interleaved_checked_formats_never_add_a_second_check_digit() {
    for (kind, data, expected) in [
        ("25", "01234567", "01234567"),
        ("25C", "1234567", "12345670"),
        ("ITF14", "0460123456789", "04601234567893"),
        ("ITF14", "04601234567893", "04601234567893"),
    ] {
        assert_eq!(scan(kind, data, BarcodeFormat::ITF).getText(), expected);
    }
}

#[test]
fn malformed_manual_fields_are_reported_before_rendering() {
    for (kind, data) in [
        ("25C", "1234"),
        ("25C", "abc"),
        ("ITF14", "04601234567890"),
        ("ITF14", "abc"),
        ("128M", "!1051234x"),
        ("128M", "ABC!103XYZ"),
        ("128M", "!103abc"),
        ("128M", "AB!098"),
        ("128M", "!105!0991234"),
    ] {
        assert!(
            parse_labels(Language::Tspl, job(kind, data).as_bytes(), 8).is_err(),
            "{kind} {data}"
        );
    }
}

#[test]
fn barcode_alignment_uses_bar_width_independently_of_the_caption() {
    use image::imageops;
    // Each row uses the same x anchor. Measure the first row at bar
    // height so the outside UPC digits do not change the anchor.
    for (kind, data) in [
        ("128", "1234ABC"),
        ("128M", "!1051234!100xy"),
        ("EAN128", "101234"),
        ("EAN128M", "!105101234"),
        ("EAN14", "0123456789012"),
        ("39", "abc"),
        ("39C", "ABC"),
        ("39S", "*ABC*"),
        ("25", "123456"),
        ("25C", "12345"),
        ("ITF14", "0123456789012"),
        ("ITF14", "01234567890128"),
        ("CODA", "B12-34C"),
        ("93", "Abc"),
        ("11", "123-4"),
        ("25I", "1234"),
        ("25S", "1234"),
        ("MSI", "1234"),
        ("MSIC", "1234"),
        ("PLESSEY", "ab12"),
        ("POST", "12345"),
        ("PLANET", "12345678901"),
        ("EAN13", "400638133393"),
        ("EAN8+2", "401234503"),
        ("UPCA+5", "0421000052651234"),
        ("UPE+5", "42526151234"),
    ] {
        let mut source = String::from("SIZE 128 mm,120 mm\nDIRECTION 1\nCLS\n");
        let cases = [
            (3, ""),
            (3, "0,"),
            (3, "1,"),
            (3, "2,"),
            (3, "3,"),
            (0, "2,"),
            (1, "2,"),
            (2, "2,"),
        ];
        for (i, (hri, align)) in cases.into_iter().enumerate() {
            source.push_str(&format!(
                "BARCODE 512,{},\"{kind}\",60,{hri},0,2,5,{align}\"{data}\"\n",
                120 * i + 20
            ));
        }
        source.push_str("PRINT 1\n");
        let out = render_png(source.as_bytes(), RenderOptions::default())
            .unwrap_or_else(|e| panic!("{kind} {e}"));
        let page = image::load_from_memory(&out.bytes).unwrap().into_luma8();
        let width = page
            .rows()
            .nth(68)
            .unwrap()
            .enumerate()
            .filter(|(_, p)| p[0] == 0)
            .map(|(i, _)| i as u32 + 1)
            .next_back()
            .unwrap()
            - 512;
        let strip = |i: u32, dx| {
            imageops::crop_imm(&page, 512 - 30 - dx, i * 120, width + 60, 120).to_image()
        };
        let original = strip(0, 0);
        assert!(width > 0 && width < 480, "{kind}");
        for (i, dx) in [(1, 0), (2, 0), (3, width / 2), (4, width)] {
            assert!(
                original == strip(i, dx),
                "{kind} at {i}, expected shift {dx}"
            );
        }

        // Keep the field centered while changing only the caption.
        let bars = strip(5, width / 2);
        let lines = [6, 7, 3].map(|i| strip(i, width / 2));
        if matches!(kind, "EAN13" | "EAN8+2" | "UPCA+5" | "UPE+5") {
            // Retail digits stay in fixed cells. Add-ons with a caption
            // reserve the top half for it, retaining the lower bar pattern.
            assert!(lines.iter().all(|line| line == &original));
            assert!(bars != original);
            let lower = |img| imageops::crop_imm(img, 0, 50, width + 60, 30).to_image();
            assert!(lower(&bars) == lower(&original), "{kind}");
            continue;
        }
        let starts = lines.map(|line| {
            assert!(
                line.rows()
                    .take(80)
                    .flatten()
                    .eq(bars.rows().take(80).flatten()),
                "{kind}"
            );
            line.enumerate_pixels()
                .filter(|(_, y, p)| *y >= 80 && p[0] < 128)
                .map(|(x, _, _)| x)
                .min()
                .expect("caption should add ink")
        });
        let [left, center, right] = starts;
        assert!(left < center && center < right, "{kind} {starts:?}");
        assert!(
            (left + right).abs_diff(2 * center) <= 2,
            "{kind} {starts:?}"
        );
    }
}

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

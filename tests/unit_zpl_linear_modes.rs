//! Check decoded data and actual codewords in addition to full-page golden distances.
use labelize::barcodes::code128::{self, ESCAPE_FNC_1};
use labelize::{Language, RenderOptions};
use rxing::{helpers::detect_in_luma, BarcodeFormat, RXingResult};

fn scan(source: &str, format: BarcodeFormat) -> RXingResult {
    let png = labelize::render_png(
        source.as_bytes(),
        RenderOptions {
            width_mm: Some(101.625),
            height_mm: Some(17.0),
            language: Some(Language::Zpl),
            ..Default::default()
        },
    )
    .unwrap();
    let img = image::load_from_memory(&png.bytes).unwrap().into_luma8();
    let (w, h) = img.dimensions();
    detect_in_luma(img.into_raw(), w, h, Some(format))
        .unwrap_or_else(|e| panic!("scan {source}: {e}"))
}

fn barcode(command: &str, data: &str, format: BarcodeFormat) -> RXingResult {
    scan(
        &format!("^XA^FO40,20^BY2,2.5,80^{command}^FD{data}^FS^XZ"),
        format,
    )
}

#[test]
fn guards_and_displayed_checks_do_not_enter_the_scanned_data() {
    for (command, data, format) in [
        ("BAN,80,Y,N,N", "12345ABC", BarcodeFormat::CODE_93),
        ("BAN,80,Y,N,Y", "12345ABC", BarcodeFormat::CODE_93),
        ("BKN,N,80,Y,N,B,D", "123456", BarcodeFormat::CODABAR),
    ] {
        assert_eq!(barcode(command, data, format).getText(), data);
    }
}

#[test]
fn retail_bodies_and_checks_reach_the_scanner_after_substitution() {
    use BarcodeFormat::*;
    for (cmd, input, format, expected) in [
        ("BEN,65,Y,N", "1234567", EAN_13, "0000012345670"),
        ("B8N,65,Y,Y", "123", EAN_8, "00001236"),
        ("BUN,65,Y,N,N", "1234567890", UPC_A, "012345678905"),
        ("BUN,65,Y,Y,N", "012345678900", UPC_A, "012345678905"),
        ("BUN,65,N", "1234567890123", UPC_A, "345678901236"),
        ("BEN,65,N", "99400638133393", EAN_13, "4006381333931"),
        ("B8N,65,N", "999638507", EAN_8, "96385074"),
        ("B9N,65,Y,N,N", "12345", UPC_E, "00123457"),
        ("B9N,65,Y,N", "02345100", UPC_E, "02345109"),
        ("B9N,65,N", "12345678", UPC_E, "12345670"),
        ("BRN,7,2", "01234567890", UPC_A, "012345678905"),
        ("BRN,8,2", "2300000451", UPC_E, "02345109"),
        ("BRN,8,2", "2345000007|101234567", UPC_E, "02345749"),
        ("BRN,8,2", "234510|101234567", UPC_E, "02345109"),
        ("BRN,8,2", "02345109|101234567", UPC_E, "02345109"),
        ("BRN,8,2", "12345", UPC_E, "00123457"),
        ("BRN,9,2", "400638133393", EAN_13, "4006381333931"),
        ("BRN,10,2", "9638507|101234567", EAN_8, "96385074"),
        ("BLN,65,N", "abc12", CODE_39, "ABC12-"),
        ("BKN,N,65,Y,N,B,D", "A1234C", CODABAR, "1234"),
    ] {
        assert_eq!(
            barcode(cmd, input, format).getText(),
            expected,
            "{cmd} {input}"
        );
    }
    let recalled = "^XA^DFR:UPC.ZPL^FS^FO40,20^BUN,65,Y,N,N^FN1^FS^XZ\
                    ^XA^XFR:UPC.ZPL^FN1^FH^FD_31234567890^FS^XZ";
    assert_eq!(scan(recalled, UPC_A).getText(), "012345678905");
}

#[test]
fn interleaving_pads_only_after_the_requested_check() {
    for (check, digits, expected) in [
        ("N", "1234567", "01234567"),
        ("N", "12345678", "12345678"),
        ("Y", "1234567", "12345670"),
        ("Y", "12345678", "0123456782"),
        ("y", "01234567890", "012345678905"),
    ] {
        let scanned = barcode(&format!("B2N,,N,N,{check}"), digits, BarcodeFormat::ITF);
        assert_eq!(scanned.getText(), expected, "{check} {digits}");
    }
}

#[test]
fn code39_generates_its_sentinels_and_checks_the_encoded_alphabet() {
    for (check, data, expected) in [
        ("N", "*Code39*", "CODE39"),
        ("Y", "CODE39", "CODE39W"),
        ("y", "part-42", "PART-424"),
        ("N", "AB+$ab-$YZ", "AB+A+BYZ"),
        ("N", "+$a!+*-$", "+A/A/K/J"),
    ] {
        let result = barcode(&format!("B3N,{check},,N"), data, BarcodeFormat::CODE_39);
        assert_eq!(result.getText(), expected);
    }
    let recalled =
        "^XA^DFR:BAR.ZPL^FS^FO40,20^B3N,Y,70,N^FN1^FS^XZ^XA^XFR:BAR.ZPL^FN1^FDCODE39^FS^XZ";
    assert_eq!(scan(recalled, BarcodeFormat::CODE_39).getText(), "CODE39W");
    let escaped = "^XA^FO40,20^B3N,N,70,N^FH^FD+$A_0D_0A-$Z^FS^XZ";
    assert_eq!(scan(escaped, BarcodeFormat::CODE_39).getText(), "A$M$JZ");
}

#[test]
fn manual_code128_uses_numeric_pairs_and_one_character_shifts() {
    for (input, expected) in [
        (">0A><B>=", ">A^B~"),
        (">9333435", "ABC"),
        (">933>4j35", "AjC"),
        (">;12345>6Z", "1234Z"),
        (">;12A342D56", "123456"),
        (">;979899>6Q", "979899Q"),
        ("AB>465cd", "AB\x01cd"),
        ("AB>1cd", "AB\x7fcd"),
    ] {
        let result = barcode("BCN,,N", input, BarcodeFormat::CODE_128);
        assert_eq!(result.getText(), expected, "{input}");
        let (_, caption) = code128::encode_no_mode(input, 10, 1).unwrap();
        assert_eq!(
            caption,
            expected
                .chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
        );
    }
}

#[test]
fn function_invocations_emit_codewords_not_caption_characters() {
    for (invocation, word) in [("2", 96), ("3", 97), ("6", 100), ("8", 102)] {
        let field = format!("A>{invocation}B");
        let result = barcode("BCN,,N", &field, BarcodeFormat::CODE_128);
        assert_eq!(&result.getRawBytes()[..4], &[104, 33, word, 34]);
        assert_eq!(code128::encode_no_mode(&field, 10, 1).unwrap().1, "AB");
    }
}

#[test]
fn automatic_code128_preserves_controls_and_printable_bytes() {
    for (value, data) in [
        ("a_01b12345", "a\x01b12345"),
        ("_00_01_1D1234567abc_7F", "\0\x01\x1d1234567abc\x7f"),
        ("1234_0D_0Axyz", "1234\r\nxyz"),
        (">;123456", ">;123456"),
    ] {
        let s = format!("^XA^FO40,20^BCN,80,N,N,N,A^FH^FD{value}^FS^XZ");
        assert_eq!(scan(&s, BarcodeFormat::CODE_128).getText(), data);
    }
}

#[test]
fn ucc_check_digit_and_mode_d_use_the_correct_gs1_body() {
    let sscc = "00123456789012345675";
    for (cmd, field) in [
        ("BCN,,N,N,Y,N", ">;>80012345678901234567"),
        ("BCN,,N,N,Y,N", ">;>800123456789012345675"),
        ("BCN,,N,N,N,U", "0012345678901234567"),
        ("BCN,,N,N,Y,U", "00123456789012345670123"),
        ("BCN,,N,N,N,D", "(00)123456789012345670"),
    ] {
        let scan = barcode(cmd, field, BarcodeFormat::CODE_128);
        assert_eq!(scan.getText(), sscc, "{cmd} {field}");
        assert_eq!(&scan.getRawBytes()[..2], &[105, 102]);
    }
    let f = ESCAPE_FNC_1;
    assert_eq!(
        code128::prepare_ucc_mode_data("0012"),
        format!("{f}00120000000000000005")
    );
    assert_eq!(
        code128::prepare_ean_mode_data(">8(01) 0950 1101 5300 00(10)LOT>8(21)SN"),
        (
            format!("{f}010950110153000310LOT{f}21SN"),
            "(01) 0950 1101 5300 03(10)LOT(21)SN".into(),
        )
    );
    // An incomplete field must not use the next identifier as a check placeholder.
    assert_eq!(
        code128::prepare_ean_mode_data("(01)1234567890123(17)201030").1,
        "(01)1234567890123(17)201030"
    );
}

#[test]
fn gs1_pairs_can_span_function_separators() {
    for (field, words) in [
        ("(21)ABC", &[105, 102, 21, 100, 33, 34, 35][..]),
        (
            "(10)A>8(21)X",
            &[105, 102, 10, 100, 33, 99, 102, 21, 100, 56],
        ),
        (
            "(10)A12>8(21)X",
            &[105, 102, 10, 100, 33, 99, 12, 102, 21, 100, 56],
        ),
        (
            "(10)A1>8(21)X",
            &[105, 102, 10, 100, 33, 17, 102, 18, 17, 56],
        ),
    ] {
        let scan = barcode("BCN,,N,N,N,D", field, BarcodeFormat::CODE_128);
        assert_eq!(&scan.getRawBytes()[..words.len()], words, "{field}");
    }
    let scan = barcode("BCN,,N,N,N,A", "12", BarcodeFormat::CODE_128);
    assert_eq!(&scan.getRawBytes()[..2], &[105, 12]);
}

#[test]
fn linear_dimensions_are_checked_before_allocation() {
    use labelize::barcodes::{code39, twooffive};
    assert!(code39::encode("ABC", 40, 3.0, i32::MAX).is_err());
    assert!(twooffive::encode("123", 45, f64::INFINITY, 3, false).is_err());
    assert!(code128::encode_auto("ABC", i32::MAX, 2).is_err());
    assert!(code128::encode_no_mode("abc", 5, i32::MAX).is_err());
}

#[test]
fn fractional_wide_bars_use_whole_dots_without_changing_the_saved_ratio() {
    let job = b"^XA^BY3,2.5,30^FO30,5^B3N,N,,N^FDABC^FS\
                 ^BY4^FO30,45^B2N,,N^FD123456^FS\
                 ^BY5^FO30,85^BMN,B,,N^FD123456^FS^XZ";
    let png = labelize::render_png(
        job,
        RenderOptions {
            width_mm: Some(100.0),
            height_mm: Some(16.0),
            ..Default::default()
        },
    )
    .unwrap();
    let image = image::load_from_memory(&png.bytes).unwrap().into_luma8();
    for (row, expected) in [(15, vec![3, 7]), (55, vec![4, 10]), (95, vec![5, 12])] {
        let pixels: Vec<_> = image
            .rows()
            .nth(row)
            .unwrap()
            .map(|px| px[0] < 128)
            .collect();
        let mut runs: Vec<_> = pixels
            .chunk_by(|a, b| a == b)
            .filter(|run| run[0])
            .map(<[bool]>::len)
            .collect();
        runs.sort_unstable();
        runs.dedup();
        assert_eq!(runs, expected, "row {row}");
    }
}

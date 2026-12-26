use labelize::elements::barcode_128::BarcodeMode;
use labelize::elements::barcode_qr::QrErrorCorrectionLevel;
use labelize::elements::barcode_symbol::BarcodeKind;
use labelize::elements::field_orientation::FieldOrientation;
use labelize::elements::font_face::FontFace;
use labelize::elements::label_element::LabelElement;
use labelize::{DplParser, Language};

fn parse(dpl: &[u8]) -> Vec<LabelInfo> {
    DplParser::new().parse(dpl).expect("DPL parse failed")
}

fn parse_one(dpl: &[u8]) -> LabelInfo {
    let labels = parse(dpl);
    assert!(!labels.is_empty(), "expected one label, got none");
    labels.into_iter().next().unwrap()
}

use labelize::LabelInfo;

fn rec(rot: u8, b: &str, c: u8, d: u8, eee: u32, row: u32, col: u32, data: &str) -> String {
    format!(
        "{}{}{}{}{:03}{:04}{:04}{}",
        rot as char, b, c as char, d as char, eee, row, col, data
    )
}

fn dpl(records: &[&str]) -> Vec<u8> {
    let mut out = vec![0x02];
    out.extend_from_slice(records.join("\r").as_bytes());
    out.push(b'\r');
    out
}

fn text_at(label: &LabelInfo, idx: usize) -> &labelize::elements::text_field::TextField {
    match &label.elements[idx] {
        LabelElement::Text(t) => t,
        other => panic!("expected Text, got {other:?}"),
    }
}

#[test]
fn bitmap_fonts_map_cells_multipliers_and_rotations() {
    let label = parse_one(&dpl(&[
        "L",
        "D11",
        &rec(b'1', "0", b'1', b'1', 0, 100, 10, "F0"),
        &rec(b'1', "4", b'2', b'3', 0, 200, 10, "F4"),
        &rec(b'2', "2", b'1', b'1', 0, 300, 10, "ROT2"),
        &rec(b'3', "2", b'1', b'1', 0, 400, 10, "ROT3"),
        &rec(b'4', "2", b'1', b'1', 0, 500, 10, "ROT4"),
        "Q0001",
        "E",
    ]));

    let f0 = text_at(&label, 0);
    // Font 0 cell: 5x7 dots at 1x → 5x7 at the engine's 8 dpmm.
    assert_eq!(f0.font.width, 5.0);
    assert_eq!(f0.font.height, 7.0);
    assert_eq!(f0.font.face, FontFace::BitmapMono);
    assert_eq!(f0.position.from_bottom, true);

    let f4 = text_at(&label, 1);
    assert_eq!(f4.font.width, 36.0); // 18 × 2
    assert_eq!(f4.font.height, 108.0); // 36 × 3

    assert_eq!(
        text_at(&label, 2).font.orientation,
        FieldOrientation::Rotated90
    );
    assert_eq!(
        text_at(&label, 3).font.orientation,
        FieldOrientation::Rotated180
    );
    assert_eq!(
        text_at(&label, 4).font.orientation,
        FieldOrientation::Rotated270
    );
}

#[test]
fn positions_convert_hundredths_of_an_inch_from_bottom() {
    // 100 units = 1 inch = 203.2 dots at 8 dpmm (mm→dots rounds).
    let label = parse_one(&dpl(&[
        "L",
        &rec(b'1', "0", b'1', b'1', 0, 100, 50, "X"),
        "E",
    ]));
    let t = text_at(&label, 0);
    assert_eq!(t.position.x, 102); // 0.5 in = 12.7 mm × 8 = 101.6 → 102
    assert_eq!(t.position.y, 203); // 1.0 in = 25.4 mm × 8 = 203.2 → 203
    assert!(t.position.from_bottom);
    assert!(!t.position.calculate_from_bottom);
}

#[test]
fn metric_mode_uses_tenths_of_a_millimetre() {
    let label = parse_one(&dpl(&[
        "L",
        "m",
        &rec(b'1', "0", b'1', b'1', 0, 100, 100, "MM"),
        "E",
    ]));
    let t = text_at(&label, 0);
    // 100 units = 10.0 mm → 80 dots at 8 dpmm.
    assert_eq!(t.position.x, 80);
    assert_eq!(t.position.y, 80);
}

#[test]
fn column_and_row_offsets_apply() {
    let label = parse_one(&dpl(&[
        "L",
        "C0050",
        "R0037",
        &rec(b'1', "0", b'1', b'1', 0, 100, 100, "OFF"),
        "E",
    ]));
    let t = text_at(&label, 0);
    // col 100+50=150 units, row 100+37=137 units.
    assert_eq!(
        t.position.x,
        (150.0_f64 * 25.4 / 100.0 * 8.0).round() as i32
    );
    assert_eq!(
        t.position.y,
        (137.0_f64 * 25.4 / 100.0 * 8.0).round() as i32
    );
}

#[test]
fn metric_offsets_and_the_inch_reset_position_subsequent_graphics() {
    let source = include_bytes!("../testdata/unit/dpl_spec_offsets.dpl");
    for (dpmm, expected) in [
        (
            8,
            [(80, 140, 120, 20), (80, 160, 20, 80), (508, 406, 102, 51)],
        ),
        (
            12,
            [
                (120, 210, 180, 30),
                (120, 240, 30, 120),
                (762, 610, 152, 76),
            ],
        ),
    ] {
        let labels = Language::Dpl.parse(source, dpmm).unwrap();
        assert_eq!(labels.len(), 1);
        let elements = &labels[0].elements;
        assert_eq!(elements.len(), expected.len());
        for (element, bounds) in elements.iter().zip(expected) {
            let LabelElement::GraphicBox(line) = element else {
                panic!("expected filled line, got {element:?}");
            };
            assert!(line.position.from_bottom);
            assert_eq!(
                (line.position.x, line.position.y, line.width, line.height),
                bounds
            );
        }
    }
}

#[test]
fn smooth_font9_point_sizes() {
    let label = parse_one(&dpl(&[
        "L",
        &rec(b'1', "9", b'1', b'1', 6, 100, 10, "SMALL"),
        &rec(b'1', "9", b'1', b'1', 1, 300, 10, "SIX"),
        &rec(b'1', "9", b'1', b'1', 2, 500, 10, "EIGHT"),
        "E",
    ]));
    // eee=006 is the 0nn form of A18 (18 pt); 001 = A06; 002 = A08.
    let heights: Vec<f64> = (0..3).map(|i| text_at(&label, i).font.height).collect();
    let dots = |pts: f64| pts / 72.307 * 25.4 * 8.0;
    assert_eq!(heights[0], dots(18.0));
    assert_eq!(heights[1], dots(6.0));
    assert_eq!(heights[2], dots(8.0));
    assert_eq!(text_at(&label, 0).font.face, FontFace::CondensedBold);
}

#[test]
fn scalable_font_record_parses_point_sizes() {
    let label = parse_one(&dpl(&[
        "L",
        &format!("1911S0100010000P015P015SCALABLE"),
        "E",
    ]));
    let t = text_at(&label, 0);
    let dots = 15.0 / 72.307 * 25.4 * 8.0;
    assert_eq!(t.font.height, dots);
    assert_eq!(t.font.width, dots);
    assert_eq!(t.text, "SCALABLE");
}

#[test]
fn linear_barcodes_map_types_hri_and_defaults() {
    let label = parse_one(&dpl(&[
        "L",
        &rec(b'1', "E", b'2', b'1', 40, 30, 26, "1234567890"), // 128 + HRI
        &rec(b'1', "e", b'2', b'1', 40, 30, 260, "1234567890"), // 128, no HRI
        &rec(b'1', "A", b'0', b'0', 0, 200, 26, "ACME-991"),   // 39 defaults
        &rec(b'1', "j", b'0', b'0', 0, 300, 26, "12345"),      // I2of5 + mod10
        &rec(b'1', "F", b'2', b'1', 80, 400, 26, "4006381333931"), // EAN-13
        &rec(b'1', "B", b'2', b'1', 80, 500, 26, "40123456784"), // UPC-A
        &rec(b'1', "G", b'2', b'1', 40, 600, 26, "4012345"),   // EAN-8
        &rec(b'1', "Q", b'2', b'1', 140, 700, 26, "001234567890123456"), // UCC128
        "E",
    ]));
    match &label.elements[0] {
        LabelElement::Barcode128(bc) => {
            assert!(bc.barcode.line, "uppercase E prints the HRI line");
            assert_eq!(bc.barcode.height, 81); // 0.40 in = 81 dots
        }
        other => panic!("expected Barcode128, got {other:?}"),
    }
    match &label.elements[1] {
        LabelElement::Barcode128(bc) => assert!(!bc.barcode.line),
        other => panic!("expected Barcode128, got {other:?}"),
    }
    match &label.elements[2] {
        LabelElement::Barcode39(bc) => {
            assert!(!bc.barcode.check_digit);
            assert_eq!(bc.width_ratio, 3.0, "default 6:2 ratio");
        }
        other => panic!("expected Barcode39, got {other:?}"),
    }
    match &label.elements[3] {
        LabelElement::Barcode2of5(bc) => assert!(bc.barcode.check_digit),
        other => panic!("expected Barcode2of5, got {other:?}"),
    }
    assert!(matches!(&label.elements[4], LabelElement::BarcodeEan13(_)));
    assert!(matches!(&label.elements[5], LabelElement::BarcodeUca(_)));
    assert!(matches!(&label.elements[6], LabelElement::BarcodeEan8(_)));
    match &label.elements[7] {
        LabelElement::Barcode128(bc) => assert_eq!(bc.barcode.mode, BarcodeMode::Ucc),
        other => panic!("expected Barcode128, got {other:?}"),
    }
}

#[test]
fn unsupported_barcode_types_error_explicitly() {
    for bad in ["T", "v"] {
        let src = dpl(&["L", &rec(b'1', bad, b'2', b'1', 40, 10, 10, "X"), "E"]);
        let err = DplParser::new()
            .parse(&src)
            .err()
            .unwrap_or_else(|| panic!("expected an error for bar code {bad}"));
        assert!(err.contains("unsupported DPL bar code"), "{bad} → {err}");
    }
}

#[test]
fn graphics_lines_and_boxes_map_to_filled_boxes() {
    let label = parse_one(&dpl(&[
        "L",
        &rec(b'1', "X", b'1', b'1', 0, 60, 0, "L600001"),
        &rec(b'1', "X", b'1', b'1', 0, 60, 600, "B600100005005"),
        "E",
    ]));
    match &label.elements[0] {
        LabelElement::GraphicBox(b) => {
            // 6.00 in wide, 0.01 in tall (in dots at 8 dpmm).
            assert_eq!(b.width, (600.0_f64 * 25.4 / 100.0 * 8.0).round() as i32);
            assert_eq!(b.height, (1.0_f64 * 25.4 / 100.0 * 8.0).round() as i32);
            assert!(b.position.from_bottom);
        }
        other => panic!("expected GraphicBox, got {other:?}"),
    }
    match &label.elements[1] {
        LabelElement::GraphicBox(b) => {
            assert_eq!(b.width, (600.0_f64 * 25.4 / 100.0 * 8.0).round() as i32);
            assert_eq!(b.height, (100.0_f64 * 25.4 / 100.0 * 8.0).round() as i32);
        }
        other => panic!("expected GraphicBox, got {other:?}"),
    }
}

#[test]
fn unsupported_graphics_error_explicitly() {
    for data in ["P 001 0001 0010 0001 0040 0025", "C 001 0010 0010 0040"] {
        let src = dpl(&["L", &rec(b'1', "X", b'1', b'1', 0, 10, 10, data), "E"]);
        let err = DplParser::new()
            .parse(&src)
            .err()
            .unwrap_or_else(|| panic!("expected an error for {data:?}"));
        assert!(err.contains("not supported"), "{data} → {err}");
    }
}

#[test]
fn qr_auto_and_manual_forms_resolve() {
    let label = parse_one(&dpl(&[
        "L",
        &rec(
            b'1',
            "W1d",
            b'4',
            b'4',
            0,
            100,
            10,
            "This is the data portion",
        ),
        "",
        &rec(b'1', "W1D", b'4', b'4', 0, 300, 10, "H0M,N0123456789012345"),
        &rec(
            b'1',
            "W1D",
            b'4',
            b'4',
            0,
            500,
            10,
            "2,HM,AHTTPS://EXAMPLE.COM",
        ),
        "E",
    ]));
    match &label.elements[0] {
        LabelElement::BarcodeQr(qr) => {
            assert_eq!(qr.data, "This is the data portion");
            assert_eq!(qr.error_correction, QrErrorCorrectionLevel::M);
            // c=4 → 4 × 0.01 in = 1.016 mm → 8 dots at 8 dpmm.
            assert_eq!(qr.barcode.magnification, 8);
        }
        other => panic!("expected BarcodeQr, got {other:?}"),
    }
    match &label.elements[1] {
        LabelElement::BarcodeQr(qr) => {
            assert_eq!(qr.data, "0123456789012345");
            assert_eq!(qr.error_correction, QrErrorCorrectionLevel::H);
        }
        other => panic!("expected BarcodeQr, got {other:?}"),
    }
    match &label.elements[2] {
        LabelElement::BarcodeQr(qr) => {
            // Model prefix `2,` accepted and skipped.
            assert_eq!(qr.data, "HTTPS://EXAMPLE.COM");
            assert_eq!(qr.error_correction, QrErrorCorrectionLevel::H);
        }
        other => panic!("expected BarcodeQr, got {other:?}"),
    }
}

#[test]
fn pdf417_options_map_and_datamatrix_autosizes() {
    let label = parse_one(&dpl(&[
        "L",
        &rec(b'1', "z", b'0', b'0', 0, 150, 200, "F1000000PDF417 DATA"),
        &rec(b'1', "W1c", b'3', b'3', 0, 150, 20, "2000000000DM DATA"),
        "E",
    ]));
    match &label.elements[0] {
        LabelElement::BarcodePdf417(bc) => {
            assert_eq!(bc.barcode.module_width, 2, "0 multiplier → 2-dot default");
            assert_eq!(bc.barcode.row_height, 6, "0 multiplier → 6-dot default");
            assert!(!bc.barcode.truncate);
            assert_eq!(bc.barcode.security, 1);
            assert_eq!(bc.data, "PDF417 DATA");
        }
        other => panic!("expected BarcodePdf417, got {other:?}"),
    }
    match &label.elements[1] {
        LabelElement::BarcodeDatamatrix(bc) => {
            assert_eq!(bc.barcode.height, 3, "module multiplier");
            assert_eq!(bc.barcode.rows, 0, "000 = auto size");
            assert_eq!(bc.data, "DM DATA");
        }
        other => panic!("expected BarcodeDatamatrix, got {other:?}"),
    }
}

#[test]
fn maxicode_fixed_field_form_builds_structured_payload() {
    let label = parse_one(&dpl(&[
        "L",
        &rec(
            b'1',
            "u",
            b'0',
            b'0',
            0,
            10,
            10,
            "327895555840611THIS PACKAGE IS GOING TO DATAMAXCORP",
        ),
        "E",
    ]));
    match &label.elements[0] {
        LabelElement::Maxicode(m) => {
            assert_eq!(m.code.mode, 2);
            // class + country + zip9, then the structured message header.
            assert!(m.data.starts_with("611840327895555"), "{}", m.data);
            assert!(
                m.data
                    .ends_with("[)>\x1e\x1dTHIS PACKAGE IS GOING TO DATAMAXCORP"),
                "{}",
                m.data
            );
            assert!(labelize::barcodes::maxicode::encode(&m.data, m.code.mode).is_ok());
        }
        other => panic!("expected Maxicode, got {other:?}"),
    }

    // The [)>RS… structured form is rejected explicitly.
    let src = dpl(&["L", &rec(b'1', "u", b'0', b'0', 0, 10, 10, "[)> data"), "E"]);
    let err = DplParser::new().parse(&src).unwrap_err();
    assert!(err.contains("structured"), "{err}");
}

#[test]
fn terminator_command_reassigns_record_end() {
    // The two hexadecimal digits in T7E select '~' for one field only.
    let src = b"\x02L\rT7E\r191100000000100A~B\rE\r".to_vec();
    let label = parse_one(&src);
    match &label.elements[0] {
        LabelElement::Text(t) => assert_eq!(t.text, "A"),
        other => panic!("expected Text, got {other:?}"),
    }
}

#[test]
fn short_records_return_errors_instead_of_panicking() {
    for len in 1..15 {
        let record = "100000000000000"[..len].to_string();
        assert!(DplParser::new().parse(&dpl(&["L", &record, "E"])).is_err());
    }
    for len in 2..17 {
        let record = "1W1c1100000000000"[..len].to_string();
        assert!(DplParser::new().parse(&dpl(&["L", &record, "E"])).is_err());
    }
}

#[test]
fn alternate_terminator_is_hex_one_shot_and_preserves_newlines() {
    let src = b"\x02L\rT00\rD11\r191100200000000A\r\nB  \0\r\n191100200100000NEXT\rE\r";
    let (_, formatted) = labelize::format_source(src, Some(Language::Dpl));
    for input in [src.as_slice(), formatted.as_slice()] {
        let label = parse_one(input);
        assert_eq!(label.elements.len(), 2);
        assert_eq!(text_at(&label, 0).text, "A\r\nB  ");
        assert_eq!(text_at(&label, 1).text, "NEXT");
    }
    for term in ["T", "T~", "TGG", "T000"] {
        assert!(DplParser::new().parse(&dpl(&["L", term, "E"])).is_err());
    }
}

#[test]
fn scalable_fonts_apply_rotation_and_multipliers() {
    let label = parse_one(&dpl(&["L", "2923S0100010000P015P010HELLO  ", "E"]));
    let text = text_at(&label, 0);
    assert_eq!(text.text, "HELLO  ");
    assert_eq!(text.font.orientation, FieldOrientation::Rotated90);
    assert_eq!(text.font.width, 10.0 / 72.307 * 25.4 * 8.0 * 2.0);
    assert_eq!(text.font.height, 15.0 / 72.307 * 25.4 * 8.0 * 3.0);
}

#[test]
fn counted_datamatrix_preserves_binary_options_and_following_fields() {
    let payload: Vec<u8> = (0..=255).collect();
    let mut src = dpl(&["L"]);
    src.extend_from_slice(rec(b'1', "W1C", b'3', b'3', 0, 10, 10, "02662000000000").as_bytes());
    src.extend_from_slice(&payload);
    src.extend_from_slice(b"\r191100200100000NEXT\rE\r");
    let (_, formatted) = labelize::format_source(&src, Some(Language::Dpl));
    for input in [&src, &formatted] {
        let label = parse_one(input);
        assert_eq!(label.elements.len(), 2);
        match &label.elements[0] {
            LabelElement::BarcodeDatamatrix(dm) => {
                assert_eq!(dm.data_bytes.as_deref(), Some(payload.as_slice()))
            }
            other => panic!("expected DataMatrix, got {other:?}"),
        }
        assert_eq!(text_at(&label, 1).text, "NEXT");
    }
}

#[test]
fn aztec_options_preserve_the_business_prefix_and_select_the_symbol_size() {
    for size in [0, 1, 99, 101, 104, 201, 232, 300] {
        let payload = if size == 300 { "042" } else { "0000SO-00123" };
        let options_and_data = format!("0{size:03}{payload}");
        let src = dpl(&[
            "L",
            "m",
            &rec(b'2', "W1f", b'5', b'5', 0, 100, 20, &options_and_data),
            "E",
        ]);
        let label = parse_one(&src);
        let LabelElement::BarcodeSymbol(bc) = &label.elements[0] else {
            panic!("expected byte-oriented Aztec");
        };
        assert!(
            matches!(bc.symbol.kind, BarcodeKind::Aztec { size: actual, inverted: false } if actual == size)
        );
        assert_eq!(bc.data, payload.as_bytes());
        assert_eq!(bc.symbol.module, 4);
        assert_eq!(bc.symbol.orientation, FieldOrientation::Rotated90);
        assert_eq!((bc.position.x, bc.position.y), (16, 80));
        assert!(bc.position.from_bottom);
    }
}

#[test]
fn counted_aztec_preserves_all_bytes_and_resets_the_field_terminator() {
    let payload: Vec<u8> = (0..=255).collect();
    let mut src = dpl(&["L", "T7E"]);
    src.extend_from_slice(b"1W1F550000100010002600000");
    src.extend_from_slice(&payload);
    src.extend_from_slice(b"~\r\n191100200100000NEXT\rE\r");
    let (_, formatted) = labelize::format_source(&src, Some(Language::Dpl));
    for input in [&src, &formatted] {
        let label = parse_one(input);
        assert_eq!(label.elements.len(), 2);
        let LabelElement::BarcodeSymbol(bc) = &label.elements[0] else {
            panic!("expected byte-oriented Aztec");
        };
        assert!(matches!(
            bc.symbol.kind,
            BarcodeKind::Aztec {
                size: 0,
                inverted: false
            }
        ));
        assert_eq!(bc.data, payload);
        assert_eq!(text_at(&label, 1).text, "NEXT");
    }
}

#[test]
fn malformed_aztec_options_and_counts_are_diagnosed() {
    for (kind, tail, error) in [
        (
            "W1f",
            "000",
            "requires an ECI digit and three EC/size digits",
        ),
        (
            "W1F",
            "0003000",
            "requires an ECI digit and three EC/size digits",
        ),
        ("W1f", "1000DATA", "ECI mode 1 is unsupported"),
        ("W1f", "2000DATA", "ECI mode must be 0 or 1"),
        ("W1f", "0+01DATA", "EC/size must be three digits"),
        ("W1f", "0100DATA", "invalid DPL Aztec EC/size 100"),
        ("W1f", "0233DATA", "invalid DPL Aztec EC/size 233"),
    ] {
        let src = dpl(&["L", &rec(b'1', kind, b'5', b'5', 0, 0, 0, tail), "E"]);
        let err = DplParser::new().parse(&src).unwrap_err();
        assert!(err.contains(error), "{kind} {tail}: {err}");
    }
    for (tail, error) in [
        ("00x40000", "four-digit byte count"),
        ("01", "four-digit byte count"),
        ("00120000ABC", "shorter than declared"),
    ] {
        let src = dpl(&["L", &rec(b'1', "W1F", b'5', b'5', 0, 0, 0, tail)]);
        let err = DplParser::new().parse(&src).unwrap_err();
        assert!(err.contains(error), "{tail}: {err}");
        assert_eq!(labelize::format_source(&src, Some(Language::Dpl)).1, src);
    }
}

#[test]
fn counted_pdf417_includes_options_in_count_and_keeps_embedded_cr() {
    let src = b"\x02L\r1Z00000001501000015F1000000pdf\r417\r191100200100000NEXT\rE\r";
    let (_, formatted) = labelize::format_source(src, Some(Language::Dpl));
    for input in [src.as_slice(), formatted.as_slice()] {
        let label = parse_one(input);
        match &label.elements[0] {
            LabelElement::BarcodePdf417(pdf) => assert_eq!(pdf.data, "pdf\r417"),
            other => panic!("expected PDF417, got {other:?}"),
        }
        assert_eq!(text_at(&label, 1).text, "NEXT");
    }
}

#[test]
fn malformed_non_ascii_fixed_fields_do_not_panic() {
    for (kind, data) in [("X", "é123456"), ("u", "12345678é840001MSG")] {
        let src = dpl(&["L", &rec(b'1', kind, b'1', b'1', 0, 10, 10, data), "E"]);
        assert!(DplParser::new().parse(&src).is_err());
    }
}

#[test]
fn qr_binary_counts_preserve_commas_and_reject_unrepresentable_modes() {
    use labelize::parsers::dpl::qr_payload::resolve_dpl_qr_payload as resolve;
    for (source, expected) in [
        ("M,hello  ", "hello  "),
        ("2,HM,B0005a,b c,N12", "a,b c12"),
        ("MM,B0002é,AEND", "éEND"),
        ("Ma,4142", "AB"),
        ("Mm,B00024142", "AB"),
        ("a384A384B384C384D384E384F", "8J8K8L8M8N8O"),
    ] {
        assert_eq!(resolve(source).unwrap().0, expected);
    }
    for bad in [
        "MM,B0008short",
        "MM,B0001é",
        "D010203,MA,x",
        "Ma,4F3",
        "Ma,GG",
        "Mm,B00034142",
        "Mm,K81",
        "Ma,FF",
    ] {
        assert!(resolve(bad).is_err(), "{bad}");
    }
}

#[test]
fn unsupported_datamatrix_options_fail_instead_of_changing_the_symbol() {
    for (c, d, options) in [
        (b'3', b'3', "0000000000DATA"),
        (b'2', b'3', "2000000000DATA"),
        (b'3', b'3', "2000xxx000DATA"),
    ] {
        let src = dpl(&["L", &rec(b'1', "W1c", c, d, 0, 10, 10, options), "E"]);
        assert!(DplParser::new().parse(&src).is_err());
    }
}

#[test]
fn counted_maxicode_and_truncated_counts_are_handled_explicitly() {
    let data = "327895555840611MSG\rNEXT";
    let counted = format!("{:04}{data}", data.len());
    let src = dpl(&["L", &rec(b'1', "U", b'0', b'0', 0, 10, 10, &counted), "E"]);
    let (_, formatted) = labelize::format_source(&src, Some(Language::Dpl));
    for input in [&src, &formatted] {
        let label = parse_one(input);
        match &label.elements[0] {
            LabelElement::Maxicode(code) => assert!(code.data.ends_with("MSG\rNEXT")),
            other => panic!("expected MaxiCode, got {other:?}"),
        }
    }
    for record in [
        "1W1C33000000000009999short",
        "1Z0000000000000abcdF1000000",
        "1U00000000000009999short",
    ] {
        let src = dpl(&["L", record]);
        assert!(DplParser::new().parse(&src).is_err());
        assert_eq!(labelize::format_source(&src, Some(Language::Dpl)).1, src);
    }
}

#[test]
fn sessions_e_prints_x_renders_and_stx_l_opens() {
    let labels = parse(&dpl(&[
        "L",
        &rec(b'1', "0", b'1', b'1', 0, 10, 10, "one"),
        "E",
    ]));
    assert_eq!(labels.len(), 1);

    // X terminates without printing; the image is the same, so both flush.
    let labels = parse(&dpl(&[
        "L",
        &rec(b'1', "0", b'1', b'1', 0, 10, 10, "two"),
        "X",
    ]));
    assert_eq!(labels.len(), 1);
}

#[test]
fn system_level_commands_between_formats_are_ignored() {
    let mut src = b"\x02D10\r\x02S1\r\x02L\r".to_vec();
    src.extend_from_slice(rec(b'1', "0", b'1', b'1', 0, 10, 10, "kept").as_bytes());
    src.extend_from_slice(b"\rQ0001\rE\r");
    let label = parse_one(&src);
    assert_eq!(label.elements.len(), 1);
    assert_eq!(text_at(&label, 0).text, "kept");
}

#[test]
fn language_detection_and_front_door() {
    let src = dpl(&["L", &rec(b'1', "0", b'1', b'1', 0, 10, 10, "X"), "E"]);
    assert_eq!(labelize::detect_language(&src), Language::Dpl);
    let labels = labelize::parse_labels(Language::Dpl, &src, 8).unwrap();
    assert_eq!(labels.len(), 1);
}

#[test]
fn formatter_round_trips_fixtures() {
    let src = std::fs::read("testdata/unit/dpl_shipping.dpl").unwrap();
    let before = DplParser::with_dpmm(8).parse(&src).unwrap();
    let (_, formatted) = labelize::format_source(&src, Some(Language::Dpl));
    let after = DplParser::with_dpmm(8).parse(&formatted).unwrap();
    assert_eq!(before.len(), after.len());
    assert_eq!(before[0].elements.len(), after[0].elements.len());
}

#[test]
fn native_stored_images_expand_bottom_up_repeat_rows_and_survive_between_formats() {
    let job = concat!(
        "\x02Q\x02qD\x02IDAFMy Logo\r\n8002FFFE\r\n80027FDF\r\n0000FF02\r\nFFFF\r\n",
        "\x02L\r1Y1100000000000My Logo\rE\r",
        "\x02L\r1Y2100000000000My Logo\rE\r",
        "\x02IDFMy Logo\r8001FC\rFFFF\r",
        "\x02L\r1Y1100000000000My Logo\rE\r",
    )
    .as_bytes();
    let labels = parse(job);
    assert_eq!(labels.len(), 3);
    for (label, expected) in labels.iter().zip([
        [0x80, 0x20, 0x80, 0x20, 0x80, 0x20, 0, 1].as_slice(),
        &[0x80, 0x20, 0x80, 0x20, 0x80, 0x20, 0, 1],
        &[3],
    ]) {
        let LabelElement::GraphicField(image) = &label.elements[0] else {
            panic!("expected image");
        };
        assert_eq!(image.data, expected);
    }
}

#[test]
fn native_image_recalls_preserve_artwork_with_independent_field_magnifications() {
    let label = parse_one(include_bytes!("../testdata/unit/dpl_spec_recall.dpl"));
    let expected = [(120, 200, 10, 3), (780, 600, 3, 8)];
    assert_eq!(label.elements.len(), expected.len());
    for (element, placement) in label.elements.iter().zip(expected) {
        let LabelElement::GraphicField(field) = element else {
            panic!("expected stored graphic, got {element:?}");
        };
        assert_eq!(
            (
                field.position.x,
                field.position.y,
                field.magnification_x,
                field.magnification_y
            ),
            placement
        );
        assert!(field.position.from_bottom);
        assert_eq!(field.row_bytes, 2);
        // Top-down ink rows. Right-edge clipping is resolved during rendering.
        assert_eq!(
            field.data,
            [0xc0, 1, 0x20, 14, 0x20, 14, 0x20, 14, 0x41, 0x80, 0x80, 0x83]
        );
    }
}

#[test]
fn unresolved_images_report_the_name_and_downloads_are_scoped_to_the_job() {
    let parser = DplParser::new();
    parser.parse(b"\x02IDFLOGO\r800100\rFFFF\r").unwrap();
    let recall = b"\x02L\r1Y1100000100010LOGO\rE\r";
    for prefix in [
        b"".as_slice(),
        b"\x02IDFlogo\r800100\rFFFF\r",
        b"\x02IDFLOGO\r800100\rFFFF\r\x02qD",
        b"\x02IDFLOGO\r800100\rFFFF\r\x02Q",
        b"\x02IDFLOGO\r800100\rFFFF\r\x02xDGLOGO\r",
    ] {
        let err = parser.parse(&[prefix, recall].concat()).unwrap_err();
        assert!(err.contains("unresolved DPL image \"LOGO\""), "{err}");
    }
}

#[test]
fn malformed_downloads_report_errors_without_parsing_payload_as_a_label() {
    for job in [
        b"\x02IDFLOGO\r8001FF\r".as_slice(),
        b"\x02IDFLOGO\r8002FF\rFFFF\r",
        b"\x02IDFLOGO\r0000FF04\rFFFF\r",
        b"\x02IDFLOGO\r8001XY\rFFFF\r",
        b"\x02IDFLOGO\r8001FF\r8002FFFF\rFFFF\r",
        b"\x02IDbLOGO\rBM\xff\xff\xff\x7f\x02L\r",
        b"\x02IDpLOGO\r\x02L\r",
    ] {
        assert!(DplParser::new().parse(job).is_err());
        assert_eq!(labelize::format_source(job, Some(Language::Dpl)).1, job);
    }
}

#[test]
fn physical_records_distinguish_300_dpi_from_12_dots_per_mm() {
    let component = include_bytes!("../testdata/unit/dpl_real_manual_component.dpl");
    for (parser, x, height) in [
        (DplParser::new(), 102, 203),
        (DplParser::with_dpmm(12), 152, 305),
        (DplParser::with_dpi(300), 150, 300),
    ] {
        let label = parser.parse(component).unwrap().remove(0);
        let LabelElement::Barcode39(code) = &label.elements[1] else {
            panic!("expected Code 39");
        };
        assert_eq!((code.position.x, code.position.y), (x, 0));
        assert_eq!(code.barcode.height, height);
        // Physical dimensions scale. The two bar widths are already dots.
        assert_eq!((code.width, code.width_ratio), (2, 3.0));
        assert!(!code.barcode.line);
    }

    let order = include_bytes!("../testdata/unit/dpl_real_manual_order.dpl");
    let label = DplParser::with_dpi(300).parse(order).unwrap().remove(0);
    let LabelElement::Barcode39(code) = &label.elements[1] else {
        panic!("expected order barcode");
    };
    assert_eq!((code.position.x, code.position.y), (360, 1260));
    assert_eq!(code.barcode.height, 150);
    assert_eq!(
        (text_at(&label, 2).position.x, text_at(&label, 2).position.y),
        (30, 1080)
    );
}

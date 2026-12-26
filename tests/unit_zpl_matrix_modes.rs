//! Read back the mode bits and payload independently of the encoders used to render.
use anyd::{codes::aztec::scan, GrayFrame};
use image::GrayImage;
use labelize::barcodes::{aztec, qrcode};
use labelize::elements::barcode_qr::{QrEncoding, QrErrorCorrectionLevel as Ec};
use labelize::{render_png, Language, RenderOptions};
use rxing::qrcode::decoder::qrcode_decoder::decode_bool_array;

fn render(zpl: &str, dpmm: i32) -> Result<GrayImage, labelize::LabelizeError> {
    let rendered = render_png(
        zpl.as_bytes(),
        RenderOptions {
            language: Some(Language::Zpl),
            width_mm: Some(280.0 / f64::from(dpmm)),
            height_mm: Some(280.0 / f64::from(dpmm)),
            dpmm,
            ..Default::default()
        },
    )?;
    Ok(image::load_from_memory(&rendered.bytes)
        .unwrap()
        .into_luma8())
}

fn bounds(img: &GrayImage) -> (u32, u32, u32) {
    let mut left = u32::MAX;
    let mut top = u32::MAX;
    let mut right = 0;
    let mut bottom = 0;
    for (x, y, _) in img.enumerate_pixels().filter(|(_, _, p)| p[0] < 128) {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    assert!(left <= right && top <= bottom);
    assert_eq!(right - left, bottom - top);
    (left, top, right - left + 1)
}

fn matrix(source: &str) -> Vec<Vec<bool>> {
    let img = render(source, 8).unwrap();
    let (left, top, side) = bounds(&img);
    assert_eq!(side % 4, 0);
    (0..side / 4)
        .map(|y| {
            (0..side / 4)
                .map(|x| img.get_pixel(left + x * 4 + 2, top + y * 4 + 2)[0] < 128)
                .collect()
        })
        .collect()
}

// rxing exposes the two format bits as a decimal string.
fn ec_bits(level: &str) -> &'static str {
    match level {
        "M" => "0",
        "L" => "1",
        "H" => "2",
        "Q" => "3",
        _ => unreachable!(),
    }
}

fn qr(field: &str) -> Vec<Vec<bool>> {
    matrix(&format!("^XA^CI28^FO20,20^BQN,2,4^FH^FD{field}^FS^XZ"))
}

#[test]
fn omitted_magnification_tracks_printer_resolution() {
    for (dpmm, scale) in [(6, 1), (8, 2), (12, 3), (24, 6)] {
        for (cmd, y, modules) in [
            ("BQ^FDMA,A", 30, 21),
            ("BQN,2,0^FDMA,A", 30, 21),
            ("BO^FD1", 20, 15),
            ("B0N,,N,300^FD1", 20, 11),
        ] {
            let img = render(&format!("^XA^FO20,20^{cmd}^FS^XZ"), dpmm).unwrap();
            assert_eq!(
                bounds(&img),
                (20, y, modules * scale),
                "{cmd} at {dpmm} dpmm"
            );
        }
    }
}

#[test]
fn all_eight_explicit_masks_are_in_the_format_information() {
    // H-level format words in mask order, including their BCH check bits.
    let formats = [
        0x1689, 0x13be, 0x1ce7, 0x19d0, 0x0762, 0x0255, 0x0d0c, 0x083b,
    ];
    for (index, word) in formats.into_iter().enumerate() {
        let rows = matrix(&format!("^XA^FO20,20^BQN,2,4,L,{index}^FDHA,hello^FS^XZ"));
        let coords = (0..6)
            .map(|x| (x, 8))
            .chain([(7, 8), (8, 8), (8, 7)])
            .chain((0..6).rev().map(|y| (8, y)));
        let actual = coords.fold(0u16, |bits, (x, y)| bits << 1 | u16::from(rows[y][x]));
        assert_eq!(actual, word, "mask {index}");
        let decoded = decode_bool_array(&rows).unwrap();
        assert_eq!(decoded.getText(), "hello");
        assert_eq!(decoded.getECLevel(), ec_bits("H"));
    }
    for (command, ec) in [("L", "L"), ("H", "H"), ("", "Q"), ("X", "M")] {
        let source = format!("^XA^FO20,20^BQN,2,4,{command},3^FDA,hello^FS^XZ");
        assert_eq!(
            decode_bool_array(&matrix(&source)).unwrap().getECLevel(),
            ec_bits(ec)
        );
    }
}

#[test]
fn manual_modes_keep_the_requested_mode_bits_and_error_correction() {
    for (field, data, mode, ec, side) in [
        ("HM,N12345678", "12345678", 1, "H", 21),
        ("LM,A12345678", "12345678", 2, "L", 21),
        ("HM,B000812345678", "12345678", 4, "H", 25),
        ("HM,K漢字", "漢字", 8, "H", 21),
    ] {
        let rows = matrix(&format!("^XA^CI28^FO20,20^BQN,2,4,H^FH^FD{field}^FS^XZ"));
        assert_eq!(rows.len(), side, "{field}");
        let decoded = decode_bool_array(&rows).unwrap();
        assert_eq!(decoded.getRawBytes()[0] >> 4, mode);
        assert_eq!(decoded.getECLevel(), ec_bits(ec));
        assert_eq!(decoded.getText(), data);
    }
    let jis = "^XA^FO20,20^BQN,2,4^FH^FDHM,K_8A_BF_8E_9A^FS^XZ";
    assert_eq!(matrix(jis), qr("HM,K漢字"));

    // The byte-forced version 2 has a 32-module baseline, versus 24 in numeric mode.
    let preview = render("^XA^FT20,200^BQN,2,4^FDHM,B000812345678^FS^XZ", 8).unwrap();
    assert_eq!(bounds(&preview), (20, 104, 84));
    assert_eq!(qr("HM,B000812345678"), qr("HM,N12345678"));
    let img = render("^XA^FT20,200^BQN,2,4,H^FDHM,B000812345678^FS^XZ", 8).unwrap();
    assert_eq!(bounds(&img), (20, 72, 100));
}

#[test]
fn counted_byte_segments_keep_binary_data_after_field_recall() {
    let input = "^XA^DFR:QR.ZPL^FS^FO20,20^BQN,2,4^FN1^FS^XZ\
        ^XA^XFR:QR.ZPL^FN1^FH^FDQM,B0004_FF_00_7C_2Cignored^FS^XZ";
    let bytes = [0xff, 0x00, b'|', b','];
    let rows = matrix(input);
    assert_eq!(rows, qr("QM,B0004_FF_00_7C_2C"));
    assert_eq!(
        decode_bool_array(&rows).unwrap().getByteSegments(),
        &[bytes.to_vec()]
    );
}

#[test]
fn structured_append_keeps_sequence_parity_and_mixed_segment_boundaries() {
    for (field, text) in [
        (
            "D03040C,LM,N0123456789,A12AABB,B0006qrcode",
            "012345678912AABBqrcode",
        ),
        (
            "D03040C,LA,012345678912AABBqrcode",
            "012345678912AABBqrcode",
        ),
        ("D03040C,LM,B0003a,b,N123", "a,b123"),
    ] {
        let decoded = decode_bool_array(&qr(field)).unwrap();
        assert!(decoded.hasStructuredAppend());
        assert_eq!(decoded.getStructuredAppendSequenceNumber(), 0x23);
        assert_eq!(decoded.getStructuredAppendParity(), 0x0c);
        assert_eq!(decoded.getText(), text);
        assert_eq!(decoded.getECLevel(), ec_bits("L"));
    }
    let decoded = decode_bool_array(&qr("D1616FF,LM,B0003a,b,N123")).unwrap();
    assert_eq!(decoded.getByteSegments(), &[b"a,b".to_vec()]);
    assert_eq!(decoded.getStructuredAppendSequenceNumber(), 255);
    assert_eq!(decoded.getStructuredAppendParity(), 255);
}

#[test]
fn invalid_data_and_excessive_dimensions_return_errors() {
    for field in [
        "HM,N12!3",
        "HM,Aabc",
        "HM,KA",
        "HM,K😀",
        "HM,BABCD1234",
        "D02010C,LM,N123",
        "D00020C,LM,N123",
        "D03020C,LM,N1",
        "D0117FF,LM,N1",
        "D0102ZZ,LM,N1",
        "D0102FF,LM,B0004a,b",
        "D0102FF,LM,B0001aX,N1",
        "D0102FF,LM,N123,",
        "D0102FF,LM,N1,X123",
    ] {
        let zpl = format!("^XA^CI28^FO20,20^BQN,2,4^FD{field}^FS^XZ");
        assert!(render(&zpl, 8).is_err(), "{field}");
    }
    let too_many = ["N1"; 201].join(",");
    assert!(render(&format!("^XA^BQN,2,4^FDD0102FF,LM,{too_many}^FS^XZ"), 8).is_err());
    assert!(qrcode::encode("ABC", i32::MAX, Ec::H).is_err());
    assert!(qrcode::encode(&"1".repeat(7090), 1, Ec::L).is_err());
    let options = QrEncoding {
        mask: Some(8),
        ..Default::default()
    };
    assert!(qrcode::encode_with_options("ABC", 1, Ec::L, &options).is_err());
    assert!(aztec::encode("1", i32::MAX, 300).is_err());
    assert!(aztec::encode("", i32::MAX, 0).is_err());
    for invalid in ["256", "ABC", "-1", ""] {
        assert!(aztec::encode(invalid, 4, 300).is_err(), "{invalid}");
    }
}

#[test]
fn aztec_runes_fixed_layers_and_raw_bytes_scan_in_both_command_spellings() {
    for (command, modules, data) in [
        ("BON,5,N,300^FD0", 11, &[0][..]),
        ("B0N,5,N,300^FD255", 11, &[255]),
        ("BOR,5,N,101^FDABC", 15, b"ABC"),
        ("B0B,5,N,201^FDABC", 19, b"ABC"),
        ("BON,5,N,102^FH^FD_FF_00_7C_2C_80", 19, b"\xff\0|,\x80"),
    ] {
        let img = render(&format!("^XA^FO40,40^{command}^FS^XZ"), 8).unwrap();
        assert_eq!(bounds(&img), (40, 40, modules * 5), "{command}");
        let frame =
            GrayFrame::new(img.as_raw(), img.width() as usize, img.height() as usize).unwrap();
        assert_eq!(
            scan(&frame).expect("Aztec scan").payload_bytes(),
            data,
            "{command}"
        );
    }
}

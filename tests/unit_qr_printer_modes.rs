//! Manual QR mode controls differ among printer languages. Compare encoded
//! segments and decode complete rendered symbols with rxing.
use labelize::elements::barcode_qr::{BarcodeQrWithData, QrCharacterMode as Mode};
use labelize::elements::label_element::LabelElement;
use labelize::{CpclParser, DplParser, LabelInfo, Language, RenderOptions};
use rxing::qrcode::decoder::qrcode_decoder::decode_bool_array;

fn first(labels: Vec<LabelInfo>) -> BarcodeQrWithData {
    let el = labels
        .into_iter()
        .next()
        .unwrap()
        .elements
        .into_iter()
        .next()
        .unwrap();
    let LabelElement::BarcodeQr(qr) = el else {
        panic!("expected QR")
    };
    qr
}

fn read(job: &[u8], lang: Language) -> rxing::common::DecoderRXingResult {
    let out = labelize::render_png(
        job,
        RenderOptions {
            width_mm: Some(60.0),
            height_mm: Some(60.0),
            language: Some(lang),
            ..Default::default()
        },
    )
    .unwrap();
    let img = image::load_from_memory(&out.bytes).unwrap().into_luma8();
    let (x, y, xmax, ymax) = img.enumerate_pixels().filter(|(_, _, p)| p[0] < 128).fold(
        (img.width(), img.height(), 0, 0),
        |(l, t, r, b), (x, y, _)| (l.min(x), t.min(y), r.max(x), b.max(y)),
    );
    assert_eq!(xmax - x, ymax - y);
    assert_eq!((xmax - x + 1) % 4, 0);
    let side = (xmax - x + 1) / 4;
    let matrix = (0..side)
        .map(|j| {
            (0..side)
                .map(|i| img.get_pixel(x + i * 4, y + j * 4)[0] < 128)
                .collect()
        })
        .collect::<Vec<Vec<bool>>>();
    decode_bool_array(&matrix).unwrap()
}

fn cpcl(field: &[u8]) -> Vec<u8> {
    [
        b"! 0 200 200 480 1\r\nB QR 40 40 U 4\r\n".as_slice(),
        field,
        b"\r\nENDQR\r\nPRINT\r\n",
    ]
    .concat()
}

fn dpl(field: &[u8]) -> Vec<u8> {
    // W1D record, two 0.01 inch units = four printer dots at 8 dpmm.
    [b"\x02L\r1W1D2200000250025".as_slice(), field, b"\rE\r"].concat()
}

#[test]
fn counted_bytes_and_append_metadata_survive_mobile_and_datamax_records() {
    let field = b"D0203AF,LM,N123,B0004\xff,\x80x,AEND";
    for (job, lang) in [(cpcl(field), Language::Cpcl), (dpl(field), Language::Dpl)] {
        let qr = first(labelize::parse_labels(lang, &job, 8).unwrap());
        let parts = &qr.barcode.encoding.segments;
        assert_eq!(
            parts.iter().map(|s| s.mode).collect::<Vec<_>>(),
            [Mode::Numeric, Mode::Binary, Mode::Alphanumeric]
        );
        assert_eq!(parts[1].bytes, b"\xff,\x80x");
        let result = read(&job, lang);
        assert_eq!(result.getStructuredAppendSequenceNumber(), 0x12);
        assert_eq!(result.getStructuredAppendParity(), 0xaf);
        assert_eq!(result.getByteSegments(), &[b"\xff,\x80x".to_vec()]);
    }
}

#[test]
fn optional_mask_controls_do_not_change_legacy_preview_defaults() {
    for index in 0..8 {
        let field = format!("H{index}M,N0123456789012345");
        let cp = cpcl(field.as_bytes());
        let dp = dpl(field.as_bytes());
        for qr in [
            first(CpclParser::new().parse(&cp).unwrap()),
            first(DplParser::new().parse(&dp).unwrap()),
        ] {
            assert_eq!(qr.barcode.encoding.mask, None);
            assert_eq!(qr.barcode.encoding.segments[0].mode, Mode::Numeric);
        }
        for qr in [
            first(
                CpclParser::new()
                    .with_explicit_qr_masks()
                    .parse(&cp)
                    .unwrap(),
            ),
            first(
                DplParser::new()
                    .with_explicit_qr_masks()
                    .parse(&dp)
                    .unwrap(),
            ),
        ] {
            assert_eq!(qr.barcode.encoding.mask, Some(index));
        }
    }
}

#[test]
fn tspl_manual_switches_are_ignored_inside_counted_bytes() {
    for (value, text, first_mode) in [
        (
            "N123456!ATHE FIRMWARE HAS BEEN UPDATED",
            "123456THE FIRMWARE HAS BEEN UPDATED",
            1,
        ),
        ("B0012Product name", "Product name", 4),
        ("B0005A!N,B!N0123", "A!N,B0123", 4),
        ("A123456", "123456", 2),
        ("K漢字", "漢字", 8),
    ] {
        let job = format!("SIZE 60 mm,60 mm\nDIRECTION 1\nCLS\nQRCODE 40,40,M,4,M,0,M2,S3,\"{value}\"\nPRINT 1,1\n");
        let qr = first(labelize::parse_labels(Language::Tspl, job.as_bytes(), 8).unwrap());
        assert_eq!(qr.data, text);
        assert_eq!(qr.barcode.encoding.mask, Some(3));
        let result = read(job.as_bytes(), Language::Tspl);
        assert_eq!(result.getRawBytes()[0] >> 4, first_mode);
        assert_eq!(result.getText(), text);
    }
    let automatic =
        b"SIZE 60 mm,60 mm\nDIRECTION 1\nCLS\nQRCODE 40,40,M,4,A,0,M2,S0,\"N12!AABC\"\nPRINT 1,1";
    assert_eq!(read(automatic, Language::Tspl).getText(), "N12!AABC");
}

#[test]
fn automatic_binary_and_counted_fields_do_not_encode_replacement_characters() {
    let bytes = b"\xff,\0!A";
    let tspl = |prefix: &[u8]| [prefix, bytes, b"\"\nPRINT 1\n"].concat();
    for (lang, job) in [
        (Language::Tspl, tspl(b"QRCODE 40,40,M,4,M,0,\"B0005")),
        (Language::Tspl, tspl(b"QRCODE 40,40,M,4,A,0,\"")),
        (Language::Cpcl, cpcl(b"MA,\xff,\0!A")),
        (Language::Dpl, dpl(b"MA,\xff,\0!A")),
        (
            Language::Zpl,
            b"^XA^FO40,40^BQN,2,4^FH^FDMA,_FF,_00!A^FS^XZ".to_vec(),
        ),
    ] {
        let (_, formatted) = labelize::format_source(&job, Some(lang));
        for source in [&job, &formatted] {
            assert_eq!(
                read(source, lang).getByteSegments(),
                &[bytes.to_vec()],
                "{lang:?}"
            );
        }
    }
}

#[test]
fn datamax_hex_input_only_converts_binary_and_kanji_segments_in_manual_mode() {
    let mixed = dpl(b"2,H3m,N012,AHEX,B0004fF2c8000,AEND");
    let qr = first(
        DplParser::new()
            .with_explicit_qr_masks()
            .parse(&mixed)
            .unwrap(),
    );
    assert_eq!(qr.barcode.encoding.mask, Some(3));
    let parts = &qr.barcode.encoding.segments;
    assert_eq!(parts[0].bytes, b"012");
    assert_eq!(parts[1].bytes, b"HEX");
    assert_eq!(parts[2].bytes, b"\xff,\x80\0");
    assert_eq!(parts[3].bytes, b"END");
    assert_eq!(
        read(&mixed, Language::Dpl).getByteSegments(),
        &[b"\xff,\x80\0".to_vec()]
    );

    for field in [
        b"L8mK814081418142".as_slice(),
        b"L8MK\x81\x40\x81\x41\x81\x42",
    ] {
        let job = dpl(field);
        let qr = first(DplParser::new().parse(&job).unwrap());
        assert_eq!(qr.barcode.encoding.segments[0].mode, Mode::Kanji);
        assert_eq!(
            qr.barcode.encoding.segments[0].bytes,
            b"\x81\x40\x81\x41\x81\x42"
        );
        assert_eq!(read(&job, Language::Dpl).getText(), "\u{3000}、。");
    }

    let automatic = b"\x02L\r1W1d2200000250025\xff,\0!A\r\rE\r".to_vec();
    for job in [
        automatic,
        dpl(b"aFF2c002141"),
        dpl(b"Ha,FF2c002141"),
        dpl(b"2H3\xff,\0!A"),
    ] {
        assert_eq!(
            read(&job, Language::Dpl).getByteSegments(),
            &[b"\xff,\0!A".to_vec()]
        );
    }
}

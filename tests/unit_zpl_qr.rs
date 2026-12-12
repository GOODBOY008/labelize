use labelize::elements::barcode_qr::QrErrorCorrectionLevel as Ec;
use labelize::elements::label_element::LabelElement;
use rxing::qrcode::decoder::qrcode_decoder::decode_bool_array;

#[allow(dead_code)]
#[path = "common/render_helpers.rs"]
mod render_helpers;

fn render(zpl: &str) -> image::GrayImage {
    let png = render_helpers::render_zpl_to_png(zpl, render_helpers::default_options());
    image::load_from_memory(&png).unwrap().to_luma8()
}

#[test]
fn isolated_fields_match_labelary_pixel_for_pixel() {
    for name in ["inpost_qr", "qr_ft_test", "qr_ft_by100", "qr_ft_600"] {
        let source = std::fs::read_to_string(format!("testdata/unit/{name}.zpl")).unwrap();
        let actual = render(&source);
        let expected = image::open(format!("testdata/unit/{name}.png"))
            .unwrap()
            .to_luma8();
        assert!(actual == expected, "{name}");
    }
}

#[test]
fn inpost_keeps_all_data_when_only_two_terminator_bits_fit() {
    let image = render(include_str!("../testdata/unit/inpost_qr.zpl"));
    let matrix: Vec<Vec<bool>> = (0..29)
        .map(|y| {
            (0..29)
                .map(|x| image.get_pixel(30 + x * 6, 1115 + y * 6)[0] < 128)
                .collect()
        })
        .collect();
    let decoded = decode_bool_array(&matrix).unwrap();
    assert_eq!(
        decoded.getText(),
        "62001234567890123456789098WAR01AANNAKOWALSKA+48600123456"
    );
    // Version 3-Q has 34 data codewords (272 bits), versus 44 for 3-M.
    assert_eq!(decoded.getRawBytes().len(), 34);
}

#[test]
fn correction_only_increases_within_the_selected_version() {
    for (field, expected) in [
        ("LA,123", Ec::H),
        ("MA,HELLO WORLD", Ec::Q),
        ("QA,HELLO WORLD", Ec::Q),
        ("HA,HELLO WORLD", Ec::H),
        ("MA,ABCDEFGHIJKLMNO", Ec::Q),
        ("MA,ABCDEFGHIJKLMNOP", Ec::Q),
        ("MA,ABCDEFGHIJKLMNOPQ", Ec::M),
        ("LA,https://labelize.dev", Ec::L),
    ] {
        let source = format!("^XA^FO20,30^BQN,2,3^FD{field}^FS^XZ");
        let labels = render_helpers::parse_zpl(source.as_bytes());
        let LabelElement::BarcodeQr(qr) = &labels[0].elements[0] else {
            panic!("QR missing");
        };
        assert_eq!(qr.error_correction, expected, "{field}");
    }
}

#[test]
fn typeset_origin_uses_whole_bytes_of_modules_and_clips_at_the_top() {
    // Labelary places a 21-module symbol in 24 rows, 25 and 29 in 32 rows.
    for (data, scale, baseline, first, last) in [
        ("HELLO", 5, 400, 280, 384),
        ("HELLO WORLD", 5, 400, 240, 364),
        ("1234567890123456789012345678901234567890", 5, 400, 240, 384),
        ("HELLO", 3, 52, 0, 53),
    ] {
        let zpl = format!("^XA^FT30,{baseline}^BQN,2,{scale}^FDHA,{data}^FS^XZ");
        let img = render(&zpl);
        let mut ys = img
            .enumerate_rows()
            .filter_map(|(y, mut row)| row.any(|(_, _, p)| p[0] < 128).then_some(y));
        assert_eq!(ys.next(), Some(first), "{data}");
        assert_eq!(ys.last(), Some(last), "{data}");
    }
}

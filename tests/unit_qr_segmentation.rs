use labelize::barcodes::qrcode::encode;
use labelize::elements::barcode_qr::QrErrorCorrectionLevel as Ec;
use rxing::qrcode::decoder::qrcode_decoder::decode_bool_array;

#[allow(dead_code)]
#[path = "common/render_helpers.rs"]
mod render_helpers;

#[test]
fn porterbuddy_qrs_match_labelary_at_both_magnifications() {
    let zpl = include_str!("../testdata/labels/porterbuddy.zpl");
    let payload = zpl
        .split_once("^FDLA,")
        .unwrap()
        .1
        .split_once("^FS")
        .unwrap()
        .0;
    let png = render_helpers::render_zpl_to_png(zpl, render_helpers::default_options());
    let actual = image::load_from_memory(&png).unwrap().to_luma8();
    let reference = image::open("testdata/labels/porterbuddy.png")
        .unwrap()
        .to_luma8();

    // Both fields are version 5-L. Check the complete symbols independently of
    // the text and white space included in the full-label golden percentage.
    for (x, y, scale) in [(50, 50, 5), (250, 830, 8)] {
        let side = 37 * scale;
        let crop =
            |img: &image::GrayImage| image::imageops::crop_imm(img, x, y, side, side).to_image();
        let symbol = crop(&actual);
        let matrix: Vec<Vec<bool>> = (0..37)
            .map(|row| {
                (0..37)
                    .map(|col| symbol.get_pixel(col * scale, row * scale)[0] < 128)
                    .collect()
            })
            .collect();
        let decoded = decode_bool_array(&matrix).unwrap();
        assert_eq!(decoded.getText(), payload);
        let mismatches = symbol
            .pixels()
            .zip(crop(&reference).pixels())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(mismatches, 0, "QR at {scale} dots per module");
    }
}

#[test]
fn mixed_runs_keep_the_byte_boundaries_observed_in_labelary() {
    // Isolated ^FDHA fields. Changing the separator or the neighbouring digit
    // run lengths can move either boundary, or even change the symbol version.
    for (data, left, right, side) in [
        ("abc123/4567/89xyz", "abc", "/89xyz", 29),
        ("a123A4567Z89e", "a", "Z89e", 25),
        ("a12-3456-78b", "a12-", "-78b", 25),
        ("a123-4567-8901b", "a", "b", 25),
        ("aLS-2025-0001b", "aLS-", "b", 25),
    ] {
        let image = encode(data, 1, Ec::H).unwrap();
        assert_eq!(image.width(), side + 8, "{data}");
        let matrix: Vec<Vec<bool>> = (0..side)
            .map(|y| {
                (0..side)
                    .map(|x| image.get_pixel(x + 4, y + 4)[3] != 0)
                    .collect()
            })
            .collect();
        let decoded = decode_bool_array(&matrix).unwrap();
        assert_eq!(decoded.getText(), data);
        assert_eq!(
            decoded.getByteSegments(),
            &[left.as_bytes(), right.as_bytes()],
            "{data}"
        );
    }
}

#[test]
fn alternative_segmentation_must_not_force_a_larger_symbol() {
    // The original 127 bits fit version 2-H (128 bits). Absorbing "-90"
    // into the final Byte segment would take 135 bits.
    let image = encode("a1234-5678-90bb", 1, Ec::H).unwrap();
    assert_eq!(image.width(), 25 + 8);
}

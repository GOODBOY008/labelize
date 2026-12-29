use labelize::barcodes::datamatrix;
use labelize::{DrawerOptions, EplParser, Renderer, ZplParser};
use proptest::prelude::*;
use rxing::common::{BitMatrix, DecoderRXingResult};
use rxing::datamatrix::decoder::Decoder;
use std::io::Cursor;

fn decode_image(image: &image::RgbaImage, scale: u32) -> DecoderRXingResult {
    let mut bits = BitMatrix::new(image.width() / scale, image.height() / scale).unwrap();
    for y in 0..bits.getHeight() {
        for x in 0..bits.getWidth() {
            let pixel = image.get_pixel(x * scale, y * scale);
            bits.set_bool(x, y, pixel[0] == 0 && pixel[3] != 0);
        }
    }
    Decoder::new()
        .decode(&bits)
        .expect("independent RXing decode")
}

fn encode(data: &[u8], escape: u8) -> DecoderRXingResult {
    decode_image(&datamatrix::encode_zpl(data, 1, 0, 0, escape).unwrap(), 1)
}

#[test]
fn independent_decoder_sees_gs1_identifier_and_internal_fnc1() {
    // The previous renderer used the literal API: escapes survived as text.
    // Keep that API literal for EPL and callers, but route ZPL through encode_zpl.
    let literal = decode_image(
        &datamatrix::encode("_1010950110153000310ABC_121XYZ", 1, 0, 0).unwrap(),
        1,
    );
    assert_eq!(literal.getText(), "_1010950110153000310ABC_121XYZ");
    assert_eq!(literal.getSymbologyModifier(), 1);
    let decoded = encode(b"_1010950110153000310ABC_121XYZ", b'_');
    assert_eq!(
        decoded.getText().as_bytes(),
        b"010950110153000310ABC\x1d21XYZ"
    );
    assert_eq!(
        decoded.getSymbologyModifier(),
        2,
        "GS1 DataMatrix must report ]d2"
    );
    let words = decoded.getRawBytes();
    assert_eq!(words[0], 232);
    assert_eq!(words.iter().filter(|&&word| word == 232).count(), 2);
}

#[test]
fn decimal_gs_does_not_impersonate_fnc1() {
    let decoded = encode(b"_d029ABC_d029XYZ", b'_');
    assert_eq!(decoded.getText().as_bytes(), b"\x1dABC\x1dXYZ");
    assert_eq!(
        decoded.getSymbologyModifier(),
        1,
        "literal GS is not a GS1 marker"
    );
    let gs1 = encode(b"_1ABC_d029XYZ", b'_');
    assert_eq!(gs1.getText().as_bytes(), b"ABC\x1dXYZ");
    assert_eq!(gs1.getSymbologyModifier(), 2);
}

#[test]
fn custom_escape_literal_escape_and_control_bytes_decode() {
    let decoded = encode(b"#1A##B#@#G#d029#199", b'#');
    assert_eq!(decoded.getText().as_bytes(), b"A#B\0\x07\x1d\x1d99");
    assert_eq!(decoded.getSymbologyModifier(), 2);
    let literal = encode(b"A__B", b'_');
    assert_eq!(literal.getText(), "A_B");
}

#[test]
fn plain_data_uses_existing_auto_encoder_unchanged() {
    for data in ["AB12", "12345678901234567890", "hello world"] {
        assert_eq!(
            datamatrix::encode_zpl(data.as_bytes(), 4, 0, 0, b'_').unwrap(),
            datamatrix::encode(data, 4, 0, 0).unwrap()
        );
    }
}

#[test]
fn fixed_mixed_case_uses_complete_triplets_after_escape_processing() {
    let data = "A|Ingrid Tester";
    let field = datamatrix::encode_zpl(b"A#d124Ingrid Tester", 1, 18, 18, b'#').unwrap();
    let scanned = decode_image(&field, 1);
    assert_eq!(scanned.getText(), data);
    // The leading A and separator stay in ASCII. Uppercase I and lowercase n
    // fill the first Text triplet. The first 129 belongs to the packed data.
    assert_eq!(
        scanned.getRawBytes(),
        &[66, 125, 239, 14, 4, 129, 239, 106, 187, 127, 241, 209, 48, 254, 129, 237, 133, 28]
    );
}

#[test]
fn automatic_space_padding_leaves_one_ascii_space_after_a_complete_triplet() {
    // The fourth space comes from a decimal escape. The last triplet encodes
    // three spaces, followed by unlatch, an ASCII space and the original PAD.
    let text = encode(b"X|Test Example   #d032", b'#');
    assert_eq!(text.getText(), "X|Test Example    ");
    assert_eq!(
        text.getRawBytes(),
        &[89, 125, 85, 239, 117, 162, 19, 22, 233, 139, 185, 59, 19, 60, 254, 33, 129, 28]
    );

    // Here the C40 plan uses one more word. PAD moves one place and the
    // remaining randomized padding stays at its original positions.
    let data = format!("AAAbbCCCddd12345{}", " ".repeat(13));
    let raw = datamatrix::encode(&data, 1, 0, 0).unwrap();
    let field = datamatrix::encode_zpl(data.as_bytes(), 1, 0, 0, b'#').unwrap();
    assert_eq!(field.dimensions(), raw.dimensions());
    assert_eq!(
        &decode_image(&raw, 1).getRawBytes()[24..],
        &[129, 209, 104, 254, 150, 45]
    );
    let c40 = decode_image(&field, 1);
    assert_eq!(c40.getText(), data);
    assert_eq!(c40.getRawBytes()[0], 230);
    assert_eq!(&c40.getRawBytes()[23..], &[254, 33, 129, 104, 254, 150, 45]);
}

#[test]
fn automatic_space_padding_respects_tight_symbols_and_partial_dimensions() {
    let data = "X|Test Example    ";
    for (rows, cols, escape) in [(18, 0, b'#'), (0, 18, b'#'), (0, 0, 0)] {
        assert_eq!(
            datamatrix::encode_zpl(data.as_bytes(), 1, rows, cols, escape).unwrap(),
            datamatrix::encode(data, 1, rows, cols).unwrap()
        );
    }
    // Six spaces leave only a single PAD. Seven fill the symbol.
    for data in [
        "X|Test Example      ",
        "X|Test Example       ",
        "X|Test Example\x1d    ",
    ] {
        assert_eq!(
            datamatrix::encode_zpl(data.as_bytes(), 1, 0, 0, b'#').unwrap(),
            datamatrix::encode(data, 1, 0, 0).unwrap()
        );
    }
}

#[test]
fn mixed_case_keeps_automatic_sizes_literal_bytes_and_tight_symbols() {
    let data = "A|Ingrid Tester";
    for (rows, cols, escape) in [(0, 0, b'#'), (18, 0, b'#'), (0, 18, b'#'), (18, 18, 0)] {
        assert_eq!(
            datamatrix::encode_zpl(data.as_bytes(), 1, rows, cols, escape).unwrap(),
            datamatrix::encode(data, 1, rows, cols).unwrap()
        );
    }
    // Four trailing separators fill the 18×18 symbol with no room for a PAD.
    for payload in [
        "A|Ingrid Tester||||",
        "A|Ingrid Tester\x1d",
        "A|Ingrid Testerα",
    ] {
        assert_eq!(
            datamatrix::encode_zpl(payload.as_bytes(), 1, 18, 18, b'#').unwrap(),
            datamatrix::encode(payload, 1, 18, 18).unwrap()
        );
    }
    assert!(datamatrix::encode_zpl(b"A|Ingrid Tester|||||", 1, 18, 18, b'#').is_err());
}

proptest! {
    #[test]
    fn automatic_space_padding_preserves_size_and_bytes(
        data in "[A-Z]{1,16}[0-9]{1,24}[a-z]{1,16}[ -~]{0,15} {4,64}"
    ) {
        let raw = datamatrix::encode(&data, 1, 0, 0).unwrap();
        let field = datamatrix::encode_zpl(data.as_bytes(), 1, 0, 0, 0x1f).unwrap();
        prop_assert_eq!(field.dimensions(), raw.dimensions());
        let scanned = decode_image(&field, 1);
        prop_assert_eq!(scanned.getText(), data.as_str());
        prop_assert_eq!(scanned.getSymbologyModifier(), 1);
    }

    #[test]
    fn fixed_mixed_case_preserves_every_byte(
        data in "[A-Z]{7,16}[0-9]{1,9}[|]{1,5}[a-z]{7,16}[ -~]{0,15}"
    ) {
        // At most 61 printable bytes in a 62-codeword symbol. Use an escape
        // outside that alphabet so punctuation stays literal.
        let field = datamatrix::encode_zpl(data.as_bytes(), 1, 32, 32, 0x1f).unwrap();
        prop_assert_eq!(field.dimensions(), (32, 32));
        let scanned = decode_image(&field, 1);
        prop_assert_eq!(scanned.getText(), data.as_str());
        prop_assert_eq!(scanned.getSymbologyModifier(), 1);
    }
}

#[test]
fn macro_envelopes_preserve_all_payload_bytes() {
    for payload in [
        "[)>\x1e05\x1d010950110153000310AB\x1e\x04",
        "[)>\x1e06\x1dABC123\x1e\x04",
        "[)>\x1e05\x1d010950110153000310AB",
    ] {
        let literal = datamatrix::encode(payload, 1, 0, 0).unwrap();
        assert_eq!(decode_image(&literal, 1).getText(), payload);
        assert_eq!(encode(payload.as_bytes(), b'_').getText(), payload);
    }
}

fn render_zpl(source: &str) -> image::RgbaImage {
    let label = ZplParser::new().parse(source.as_bytes()).unwrap().remove(0);
    let mut png = Cursor::new(Vec::new());
    let options = DrawerOptions {
        label_width_mm: 50.0,
        label_height_mm: 25.0,
        dpmm: 8,
        ..Default::default()
    };
    Renderer::new()
        .draw_label_as_png(&label, &mut png, options)
        .unwrap();
    let image = image::load_from_memory(png.get_ref()).unwrap().to_rgba8();
    crop_symbol(&image)
}

fn assert_serialized_symbols(job: &[u8], expected: &[&[u8]]) {
    let pages = ZplParser::new().parse(job).unwrap();
    assert_eq!(pages.len(), expected.len());
    for (page, &payload) in pages.iter().zip(expected) {
        let barcode = page
            .elements
            .iter()
            .find_map(|element| match element {
                labelize::elements::LabelElement::BarcodeDatamatrix(b) => Some(b),
                _ => None,
            })
            .unwrap();
        assert_eq!(barcode.data_bytes.as_deref(), Some(payload));
        let mut output = Cursor::new(Vec::new());
        Renderer::new()
            .draw_label_as_png(
                page,
                &mut output,
                DrawerOptions {
                    label_width_mm: 40.0,
                    label_height_mm: 20.0,
                    ..Default::default()
                },
            )
            .unwrap();
        let image = image::load_from_memory(output.get_ref())
            .unwrap()
            .to_rgba8();
        let decoded = decode_image(&crop_symbol(&image), 4);
        assert_eq!(decoded.getRawBytes(), encode(payload, b'_').getRawBytes());
    }
}

#[test]
fn serialized_datamatrix_preserves_escaped_and_literal_binary_payloads() {
    for job in [
        b"^XA^BXN,4,200^FH^FD_FF001^SF%ddd,1^FS^PQ2^XZ".as_slice(),
        b"^XA^BXN,4,200^FD\xff001^SF%ddd,1^FS^PQ2^XZ",
    ] {
        assert_serialized_symbols(job, &[b"\xff001", b"\xff002"]);
    }
    assert_serialized_symbols(
        b"^XA^BXN,4,200^SN\xff009\x80,1,N^FS^PQ2^XZ",
        &[b"\xff9\x80", b"\xff10\x80"],
    );
}

#[test]
fn serialized_datamatrix_retains_graphemes_and_binary_bytes_in_recalled_fields() {
    let job = b"^XA^DFR:M.ZPL^FS^BXN,4,200^FN1^FS^XZ^XA^XFR:M.ZPL^FN1^FH^FDA_CC_81_FF9^SFA%d,B%1^FS^PQ3,0,2^XZ";
    assert_serialized_symbols(
        job,
        &[b"A\xcc\x81\xff9", b"A\xcc\x81\xff9", b"C\xcc\x81\xff0"],
    );
}

#[test]
fn serialized_datamatrix_preserves_binary_reference_slices_and_clock_literals() {
    let job = b"^XA^ST11,18,2026,10,05,09,M^FN2^FH^FD_FFA_CC_81_8005^SFdd,1^FS^BXN,4,200^FC%^FH^FE#^FD_FE#2,f,1,2#:#2,b,1,3#:%Y:01_FF^SFdd%,1%^FS^PQ2^XZ";
    assert_serialized_symbols(
        job,
        &[
            b"\xfe\xffA\xcc\x81:\x8005:2026:01\xff",
            b"\xfe\xffA\xcc\x81:\x8006:2026:02\xff",
        ],
    );
}

fn crop_symbol(image: &image::RgbaImage) -> image::RgbaImage {
    let dark: Vec<_> = image
        .enumerate_pixels()
        .filter(|(_, _, p)| p[0] == 0 && p[3] != 0)
        .collect();
    let min_x = dark.iter().map(|(x, _, _)| *x).min().unwrap();
    let min_y = dark.iter().map(|(_, y, _)| *y).min().unwrap();
    let max_x = dark.iter().map(|(x, _, _)| *x).max().unwrap();
    let max_y = dark.iter().map(|(_, y, _)| *y).max().unwrap();
    image::imageops::crop_imm(image, min_x, min_y, max_x - min_x + 1, max_y - min_y + 1).to_image()
}

#[test]
fn field_hex_runs_before_escape_processing_and_preserves_gs() {
    // ^FH creates both the FNC1 escape and a literal GS, in that order.
    let source = "^XA^FO20,20^BXN,4,200^FH_^FD_5F1AB12_1DXYZ^FS^XZ";
    let decoded = decode_image(&render_zpl(source), 4);
    assert_eq!(decoded.getText().as_bytes(), b"AB12\x1dXYZ");
    assert_eq!(decoded.getSymbologyModifier(), 2);
}

#[test]
fn custom_escape_and_modern_default_are_field_local() {
    for parameters in ["N,4,200", "N,4,200,0,0,6,_", "N,4,200,0,0,6,"] {
        let source = format!("^XA^FO20,20^BX{parameters}^FD_1AB12^FS^XZ");
        assert_eq!(
            decode_image(&render_zpl(&source), 4).getSymbologyModifier(),
            2
        );
    }
    let source = "^XA^FO20,20^BXN,4,200,0,0,6,#^FD#1AB12^FS^XZ";
    assert_eq!(
        decode_image(&render_zpl(source), 4).getSymbologyModifier(),
        2
    );
    let labels = ZplParser::new()
        .parse(b"^XA^FO20,20^BXN,4,200,0,0,6,#^FD#1AB12^FS^XZ^XA^FO20,20^BXN,4,200^FD_1AB12^FS^XZ")
        .unwrap();
    for (label, escape) in labels.iter().zip(*b"#_") {
        match &label.elements[0] {
            labelize::elements::label_element::LabelElement::BarcodeDatamatrix(bc) => {
                assert_eq!(bc.barcode.escape, escape)
            }
            _ => panic!("expected DataMatrix"),
        }
    }
}

#[test]
fn epl_disables_zpl_escape_processing_even_when_quality_is_ecc200() {
    let mut label = EplParser::new()
        .parse(b"N\nb20,20,D,h4,\"A_1B~1\"\nP1\n")
        .unwrap()
        .remove(0);
    match &mut label.elements[0] {
        labelize::elements::label_element::LabelElement::BarcodeDatamatrix(bc) => {
            assert_eq!(bc.barcode.escape, 0);
            bc.barcode.quality = 200; // Also covers the explicit EPL quality in PR #54.
        }
        _ => panic!("expected DataMatrix"),
    }
    let mut output = Cursor::new(Vec::new());
    Renderer::new()
        .draw_label_as_png(&label, &mut output, DrawerOptions::default())
        .unwrap();
    let image = image::load_from_memory(output.get_ref())
        .unwrap()
        .to_rgba8();
    let decoded = decode_image(&crop_symbol(&image), 4);
    assert_eq!(decoded.getText(), "A_1B~1");
    assert_eq!(decoded.getSymbologyModifier(), 1);
}

#[test]
fn only_the_configured_escape_is_active() {
    let underscore = encode(b"_1AB~1CD", b'_');
    assert_eq!(underscore.getText(), "AB~1CD");
    let tilde = encode(b"~1AB_1CD", b'~');
    assert_eq!(tilde.getText(), "AB_1CD");
    assert_eq!(tilde.getSymbologyModifier(), 2);
    // Free the tilde from its role as the ZPL command prefix with ^CT.
    let source = "^CT!^XA^FO20,20^BXN,4,200,0,0,6,~^FD~1AB12^FS^XZ";
    let decoded = decode_image(&render_zpl(source), 4);
    assert_eq!(decoded.getText(), "AB12");
    assert_eq!(decoded.getSymbologyModifier(), 2);
}

#[test]
fn upper_shift_numeric_pairs_and_padding_survive_independent_decoding() {
    // Six codewords cannot fit a fixed 12x12 symbol (five data codewords).
    // The old encoder silently widened it; dimensions are now binding.
    assert!(datamatrix::encode_zpl(b"_1_d128_d25599", 1, 12, 12, b'_').is_err());
    for size in [0, 14, 16, 22, 32] {
        let image = datamatrix::encode_zpl(b"_1_d128_d25599", 1, size, size, b'_').unwrap();
        if size != 0 {
            assert_eq!(image.dimensions(), (size as u32, size as u32));
        }
        let decoded = decode_image(&image, 1);
        assert_eq!(decoded.getSymbologyModifier(), 2);
        assert_eq!(&decoded.getRawBytes()[..6], &[232, 235, 1, 235, 128, 229]);
    }
}

#[test]
fn terminal_explicit_pad_starts_randomized_padding_immediately() {
    // Decoded text alone misses duplicate PAD: readers stop at the first 129.
    for (size, expected) in [
        (10, vec![66, 129, 70]),
        (12, vec![66, 129, 70, 220, 115]),
        (14, vec![66, 129, 70, 220, 115, 11, 161, 56]),
    ] {
        for (data, escape) in [(&b"A_0"[..], b'_'), (&b"A#0"[..], b'#')] {
            let image = datamatrix::encode_zpl(data, 1, size, size, escape).unwrap();
            let decoded = decode_image(&image, 1);
            assert_eq!(decoded.getText(), "A");
            assert_eq!(decoded.getRawBytes(), &expected);
        }
    }
    // Explicit PAD at exact capacity must not grow the symbol.
    let exact = datamatrix::encode_zpl(b"AB_0", 1, 10, 10, b'_').unwrap();
    assert_eq!(exact.width(), 10);
    assert_eq!(decode_image(&exact, 1).getRawBytes(), &[66, 67, 129]);
    // Without an explicit PAD, the initial unrandomized PAD is still required.
    let implicit = datamatrix::encode_zpl(b"_1A", 1, 12, 12, b'_').unwrap();
    assert_eq!(
        decode_image(&implicit, 1).getRawBytes(),
        &[232, 66, 129, 220, 115]
    );
}

#[test]
fn uppercase_identifiers_prefer_c40_without_changing_symbol_size() {
    // Labelary ^BXN,4,200 captures. Two final C40 values use a zero shift
    // before unlatching. The first case also has an internal punctuation shift.
    let data = b"A@ABCDEF123ABCDEFZZ";
    let scanned = encode(data, b'_');
    assert_eq!(
        scanned.getRawBytes(),
        &[230, 87, 190, 89, 233, 109, 36, 32, 56, 89, 233, 109, 36, 249, 217, 254, 129, 28]
    );
    for payload in [
        "A@ABCDEF123ABCDEFZZ",
        "ABCDEF",
        "ABCDEFGHIJK",
        "ABCDEF!ABCDEF?F12",
        "TEST CODE 39 STOCK",
    ] {
        let raw = datamatrix::encode(payload, 1, 0, 0).unwrap();
        let field = datamatrix::encode_zpl(payload.as_bytes(), 1, 0, 0, b'_').unwrap();
        assert_eq!(raw.dimensions(), field.dimensions());
        let decoded = decode_image(&field, 1);
        assert_eq!(decoded.getText(), payload);
        assert_eq!(decoded.getRawBytes()[0], 230, "{payload}");
        assert_eq!(
            datamatrix::encode_zpl(payload.as_bytes(), 1, 0, 0, 0).unwrap(),
            raw
        );
    }
}

#[test]
fn compact_edifact_survives_when_c40_does_not_fit() {
    // EDIFACT packs four characters in three bytes. C40 needs two values
    // per punctuation character, which cannot fit this fixed square.
    let payload = b"@@@@@@@@@@@@@@@@@@@@";
    let field = datamatrix::encode_zpl(payload, 1, 18, 18, b'_').unwrap();
    assert_eq!(field.dimensions(), (18, 18));
    let decoded = decode_image(&field, 1);
    assert_eq!(decoded.getText().as_bytes(), payload);
    assert_eq!(decoded.getRawBytes()[0], 240);
}

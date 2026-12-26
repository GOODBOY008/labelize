//! Cross-printer checks of the symbols, including types that have no
//! general-purpose decoder in rxing.
use image::GrayImage;
use labelize::{parse_labels, render_png, Language, RenderOptions};
use rxing::{helpers::detect_in_luma, BarcodeFormat};

fn image(lang: Language, kind: &str, data: &str) -> GrayImage {
    let job = match lang {
        Language::Tspl => format!("SIZE 100 mm,20 mm\nDIRECTION 1\nCLS\nBARCODE 40,20,\"{kind}\",80,0,0,2,4,\"{data}\"\nPRINT 1\n"),
        Language::Cpcl => format!("! 0 200 200 160 1\r\nB {kind} 2 1 80 40 20 {data}\r\nPRINT\r\n"),
        Language::Epl => format!("N\nB40,20,0,{kind},2,4,80,N,\"{data}\"\nP1\n"),
        Language::Zpl => format!("^XA^FO40,20^BY2,2,80^{kind}^FD{data}^FS^XZ"),
        Language::Dpl => format!("\x02L\rm\r1{kind}4210000750050{data}\rE\r"),
    };
    let options = RenderOptions {
        language: Some(lang),
        width_mm: Some(100.0),
        height_mm: Some(20.0),
        ..Default::default()
    };
    let out = render_png(job.as_bytes(), options).unwrap_or_else(|e| panic!("{kind}: {e}"));
    image::load_from_memory(&out.bytes).unwrap().into_luma8()
}

fn scan(image: GrayImage, format: BarcodeFormat) -> String {
    let (w, h) = image.dimensions();
    detect_in_luma(image.into_raw(), w, h, Some(format))
        .unwrap()
        .getText()
        .to_string()
}

#[test]
fn extended_and_guarded_alphabets_scan() {
    use BarcodeFormat::*;
    use Language::*;
    for (language, kind) in [(Tspl, "93"), (Cpcl, "93"), (Epl, "9"), (Dpl, "o")] {
        assert_eq!(scan(image(language, kind, "Ab+123!"), CODE_93), "Ab+123!");
    }
    for (language, kind) in [
        (Tspl, "CODA"),
        (Cpcl, "CODABAR"),
        (Cpcl, "NW7"),
        (Epl, "K"),
        (Dpl, "i"),
    ] {
        assert_eq!(scan(image(language, kind, "B1234-56C"), CODABAR), "1234-56");
    }
    assert_eq!(scan(image(Tspl, "39", "a+b"), CODE_39), "+A/K+B");
    assert_eq!(scan(image(Tspl, "39S", "A+B"), CODE_39), "A+B");
    assert_eq!(
        scan(image(Tspl, "EAN14", "0460123456789"), CODE_128),
        "0104601234567893"
    );
    assert_eq!(scan(image(Tspl, "UPCE", "425261"), UPC_E), "04252614");
    for (kind, expected) in [("INDUST2OF5", "12345678"), ("INDUST2OF5C", "12345670")] {
        let value = if kind.ends_with('C') {
            "1234567"
        } else {
            "12345678"
        };
        assert_eq!(scan(image(Cpcl, kind, value), ITF), expected);
    }
}

#[test]
fn codabar_mod16_counts_both_guards_and_inserts_before_the_stop() {
    use Language::Cpcl;
    for (input, checked) in [
        ("A123B", "A1239B"),
        ("B123C", "B1237C"),
        ("D123C", "D1235C"),
        ("123", "A123-A"),
        ("A1A", "A1+A"),
        ("A79A", "A790A"),
    ] {
        let result = image(Cpcl, "CODABAR16", input);
        assert!(result == image(Cpcl, "CODABAR", checked), "{input}");
        assert_eq!(
            scan(result, BarcodeFormat::CODABAR),
            &checked[1..checked.len() - 1]
        );
    }
}

// Read MSI as four binary bar/space pairs per digit between its two guards.
fn msi_digits(img: GrayImage) -> String {
    let mut runs = Vec::new();
    let mut ink = true;
    let mut width = 0;
    for x in 40..img.width() {
        let bit = img.get_pixel(x, 50)[0] == 0;
        if bit != ink {
            runs.push(width);
            width = 0;
            ink = bit;
        }
        width += 1;
    }
    assert_eq!(&runs[..2], &[4, 2]);
    assert_eq!(&runs[runs.len() - 3..], &[2, 4, 2]);
    let (digits, rest) = runs[2..runs.len() - 3].as_chunks::<8>();
    assert!(rest.is_empty());
    digits
        .iter()
        .map(|digit| {
            let mut value = 0;
            for pair in digit.chunks_exact(2) {
                value = 2 * value
                    + match pair {
                        [2, 4] => 0,
                        [4, 2] => 1,
                        _ => panic!("invalid MSI run {pair:?}"),
                    };
            }
            assert!(value < 10);
            char::from(b'0' + value)
        })
        .collect()
}

#[test]
fn msi_checks_are_encoded_once_in_the_selected_order() {
    use Language::*;
    for (language, kind, expected) in [
        (Cpcl, "MSI", "123456"),
        (Tspl, "MSI", "123456"),
        (Cpcl, "MSI10", "1234566"),
        (Tspl, "MSIC", "1234566"),
        (Epl, "L", "1234566"),
        (Dpl, "k", "1234566"),
        (Cpcl, "PLESSEY", "1234566"),
        (Cpcl, "MSI1010", "12345666"),
        (Cpcl, "MSI1110", "12345609"),
    ] {
        assert_eq!(
            msi_digits(image(language, kind, "123456")),
            expected,
            "{kind}"
        );
    }
    // These digits distinguish all three pairs of check algorithms.
    assert_eq!(msi_digits(image(Dpl, "k", "246810")), "2468106");
    assert_eq!(msi_digits(image(Dpl, "k", "246810+")), "24681068");
    assert_eq!(msi_digits(image(Cpcl, "MSI1110", "246810")), "24681074");
    assert_eq!(msi_digits(image(Cpcl, "MSI1010", "246810")), "24681066");
}

#[test]
fn different_commands_select_the_same_logical_modules() {
    use Language::*;
    for (language, kind, cmd, data) in [
        (Dpl, "W1g", "B1N,N,80,N", "1234-5"),
        (Dpl, "m", "BSN,80,N", "42"),
        (Dpl, "n", "BSN,80,N", "12345"),
        (Dpl, "p", "BZN,80,N", "12345"),
        (Tspl, "25I", "BIN,80,N", "12345"),
        (Tspl, "25S", "BJN,80,N", "12345"),
        (Tspl, "PLESSEY", "BPN,N,80,N", "123456"),
        (Tspl, "11", "B1N,Y,80,N", "1234-5"),
        (Cpcl, "PLUS2", "BSN,80,N", "42"),
        (Cpcl, "PLUS5", "BSN,80,N", "12345"),
        (Cpcl, "POSTNET", "BZN,80,N", "12345"),
        (Epl, "P", "BZN,80,N", "12345"),
        (Tspl, "POST", "BZN,80,N", "12345"),
        (Epl, "PL", "B5N,80,N", "12345678901"),
        (Tspl, "PLANET", "B5N,80,N", "12345678901"),
    ] {
        let actual = image(language, kind, data);
        assert!(actual.pixels().any(|p| p[0] == 0));
        assert!(actual == image(Zpl, cmd, data), "{language:?} {kind}");
    }
}

#[test]
fn invalid_linear_symbols_return_errors() {
    for (lang, job) in [
        (Language::Dpl, "\x02L\r1I420400025002512345\rE\r"),
        (Language::Dpl, "\x02L\r1O4204000250025é\rE\r"),
        (Language::Dpl, "\x02L\r1K420400025002512X45\rE\r"),
        (Language::Dpl, "\x02L\r1K420400025002512X45+\rE\r"),
        // After the M-10 digit 6, this M-11 would be 10.
        (Language::Dpl, "\x02L\r1K420400025002516+\rE\r"),
        (Language::Dpl, "\x02L\r1M420400025002512345\rE\r"),
        (Language::Epl, "N\nB40,20,0,PL,2,4,80,N,\"12345\"\nP1\n"),
        (Language::Epl, "N\nB40,20,0,L,2,4,80,N,\"12X45\"\nP1\n"),
        (
            Language::Cpcl,
            "! 0 200 200 160 1\nB CODABAR16 2 1 80 40 20 A12XB\nPRINT\n",
        ),
        (
            Language::Cpcl,
            "! 0 200 200 160 1\nB MSI 2 1 80 40 20 12X4\nPRINT\n",
        ),
        (
            Language::Cpcl,
            "! 0 200 200 160 1\nB PLUS2 2 1 80 40 20 12345\nPRINT\n",
        ),
        (
            Language::Tspl,
            "BARCODE 40,20,\"CODA\",80,0,0,2,4,\"A123x\"\nPRINT 1\n",
        ),
        (
            Language::Tspl,
            "BARCODE 40,20,\"EAN14\",80,0,0,2,4,\"123\"\nPRINT 1\n",
        ),
    ] {
        assert!(parse_labels(lang, job.as_bytes(), 8).is_err());
    }
}

#[test]
fn epl_interleaved_check_is_encoded_even_when_hidden_from_the_caption() {
    let render = |kind| {
        let job = format!("N\nB40,20,0,{kind},2,4,80,B,\"1234567\"\nP1\n");
        let out = render_png(
            job.as_bytes(),
            RenderOptions {
                language: Some(Language::Epl),
                width_mm: Some(65.0),
                height_mm: Some(20.0),
                ..Default::default()
            },
        )
        .unwrap();
        image::load_from_memory(&out.bytes).unwrap().into_luma8()
    };
    let hidden = render("2C");
    let shown = render("2D");
    let rows =
        |img: &GrayImage, y, h| image::imageops::crop_imm(img, 0, y, img.width(), h).to_image();
    assert!(rows(&hidden, 0, 100) == rows(&shown, 0, 100));
    assert!(rows(&hidden, 100, 60) != rows(&shown, 100, 60));
    for img in [hidden, shown] {
        assert_eq!(scan(img, BarcodeFormat::ITF), "12345670");
    }
}

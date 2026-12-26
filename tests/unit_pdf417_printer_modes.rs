//! PDF417 printer payloads stay byte-exact across parsing, formatting and rendering.
use labelize::elements::barcode_pdf417::BarcodePdf417WithData;
use labelize::elements::label_element::LabelElement;
use labelize::{format_source, parse_labels, render_png, Language, RenderOptions};
use rxing::{helpers::detect_in_luma, BarcodeFormat};

fn parse(source: &[u8], language: Language) -> BarcodePdf417WithData {
    let mut labels = parse_labels(language, source, 8).unwrap();
    let LabelElement::BarcodePdf417(code) = labels[0].elements.remove(0) else {
        panic!("expected PDF417")
    };
    code
}

fn read(source: &[u8], language: Language) -> (String, Vec<u8>) {
    let options = RenderOptions {
        width_mm: Some(80.0),
        height_mm: Some(60.0),
        language: Some(language),
        ..Default::default()
    };
    let output = render_png(source, options).unwrap();
    let image = image::load_from_memory(&output.bytes).unwrap().into_luma8();
    let (w, h) = image.dimensions();
    let result = detect_in_luma(image.into_raw(), w, h, Some(BarcodeFormat::PDF_417)).unwrap();
    (result.getText().to_owned(), output.bytes)
}

#[test]
fn original_octets_survive_counted_and_block_payloads() {
    for (language, source) in [
        (Language::Tspl, b"PDF417 40,40,400,90,0,P1E2C4W2H8L7,\xff,AB\0CD\r\nPRINT 1\r\n".as_slice()),
        (Language::Cpcl, b"! 0 200 200 480 1\r\nB PDF-417 40 40 XD 2 YD 8 C 4 S 2\r\n\xff,AB\0CD\r\nENDPDF\r\nPRINT\r\n"),
        (Language::Dpl, b"\x02L\r1Z28000001501000015F2000004\xff,AB\0CD\rE\r"),
    ] {
        let (_, formatted) = format_source(source, Some(language));
        for job in [source, &formatted] {
            let pdf = parse(job, language);
            assert_eq!(pdf.payload(), b"\xff,AB\0CD", "{language:?}");
            assert_eq!(pdf.barcode.binary_compaction, language == Language::Tspl);
            assert_eq!(read(job, language).0, "ÿ,AB\0CD", "{language:?}");
        }
    }
}

#[test]
fn binary_compaction_also_applies_to_printable_text() {
    let job =
        |mode: &str| format!("PDF417 40,40,400,90,0,E2,C4,H8,{mode},\"ABC123DEF456\"\nPRINT 1\n");
    let auto = read(job("P0").as_bytes(), Language::Tspl);
    let binary = read(job("P1").as_bytes(), Language::Tspl);
    assert_eq!(auto.0, "ABC123DEF456");
    assert_eq!(auto.0, binary.0);
    assert!(auto.1 != binary.1);
    assert!(read(job("P1P0").as_bytes(), Language::Tspl).1 == auto.1);
    let epl = |mode| format!("N\nb40,40,P,s2,x2,y8,l4,c{mode},\"ABC123DEF456\"\nP1\n");
    assert!(read(epl(0).as_bytes(), Language::Epl).1 == auto.1);
    assert!(read(epl(1).as_bytes(), Language::Epl).1 == binary.1);
}

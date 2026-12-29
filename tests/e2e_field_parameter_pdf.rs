//! Public-API exports for the independent native-text/viewer regressions.
//! Python checks structure, search and geometry in e2e/vector/test_field_parameters.py.
#![cfg(feature = "vector")]

use labelize::{Language, OutputMode, OutputOptions, RenderOptions};
use std::path::Path;

#[test]
fn export_field_parameter_native_pdf_probes() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("output/vector-golden");
    std::fs::create_dir_all(&directory).unwrap();
    for (name, command, text, origin) in [
        ("h", "^FPH,15", "FIELDGAP", "80,80"),
        ("r", "^FPR,10", "REVERSE", "400,160"),
        ("v", "^FPV,30", "VERTICAL", "80,240"),
        ("shaped-r", "^PA1,1,1,1^FPR,10", "REVERSE", "400,160"),
        ("shaped-v", "^PA1,1,1,1^FPV,30", "VERTICAL", "80,240"),
        ("r-block", "^FPR,10^FB300,1,0,L,0", "REVERSE", "400,160"),
        ("r-wrapped", "^FPR,10^FB100,5,0,L,0", "REVERSE", "400,160"),
        (
            "r-words",
            "^FPR,10^FB150,5,0,L,0",
            "FIRST SECOND THIRD",
            "400,160",
        ),
        (
            "shaped-r-words",
            "^PA1,1,1,1^FPR,10^FB150,5,0,L,0",
            "FIRST SECOND THIRD",
            "400,160",
        ),
        (
            "r-clipped",
            "^FPR,0^TBN,150,40",
            "HIDDEN OMITTED KEEP",
            "400,160,1",
        ),
        (
            "shaped-r-clipped",
            "^PA1,1,1,1^FPR,0^TBN,150,40",
            "HIDDEN OMITTED KEEP",
            "400,160,1",
        ),
        (
            "r-clipped-word",
            "^CI28^FPR,0^TBN,150,95",
            "HIDDEN ABCDEFGHIJK CAFÉ",
            "400,160,1",
        ),
        (
            "shaped-r-clipped-word",
            "^CI28^PA1,1,1,1^FPR,0^TBN,150,95",
            "HIDDEN ABCDEFGHIJK CAFÉ",
            "400,160,1",
        ),
    ] {
        let source = format!("^XA^PW640^LL640^FO{origin}^A0N,40,32{command}^FD{text}^FS^XZ\n");
        export(&directory, name, Language::Zpl, "zpl", &source);
    }
    for (name, language, extension, source) in [
        ("bold", Language::Cpcl, "cpcl", "! 0 203 203 640 1\nPAGE-WIDTH 640\nSETBOLD 3\nT 7 0 40 120 SAVE17\nPRINT\n"),
        ("fit", Language::Cpcl, "cpcl", "! 0 203 203 640 1\nPAGE-WIDTH 640\nSTF Shop.TTF 200 62 60 80 PRICE49\nPRINT\n"),
        ("shrink", Language::Tspl, "tspl", "SIZE 80 mm,80 mm\nDIRECTION 1\nBLOCK 50,60,180,39,\"5\",0,2,2,0,1,1,\"ROAST\"\nPRINT 1\n"),
        ("column", Language::Epl, "epl", "N\ni4\nA60,80,4,8,2,2,N,\"有机绿茶\"\nP1\n"),
        ("route", Language::Epl, "epl", "N\nA105,390,0,2,2,6,N,\"FR-EXP-0100-TST0\"\nP1\n"),
        ("route-reverse", Language::Epl, "epl", "N\nA48,80,0,3,1,4,R,\"75T00\"\nP1\n"),
        ("mixed", Language::Zpl, "zpl", "^XA^CI28^FO50,80^AUN^FDMāket^FS^XZ"),
    ] {
        export(&directory, name, language, extension, source);
    }
}

#[test]
fn export_reversed_epl_columns() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("output/vector-golden");
    std::fs::create_dir_all(&directory).unwrap();
    let pdf = labelize::render_pdf_with_output(
        include_bytes!("../testdata/unit/epl_text_columns.epl"),
        RenderOptions {
            language: Some(Language::Epl),
            width_mm: Some(101.5),
            height_mm: Some(203.0),
            dpmm: 8,
            antialias: false,
        },
        OutputOptions {
            mode: OutputMode::Vector,
            ..Default::default()
        },
    )
    .unwrap();
    std::fs::write(
        directory.join("field-parameter-reverse-column.pdf"),
        pdf.bytes,
    )
    .unwrap();
}

fn export(directory: &Path, name: &str, language: Language, extension: &str, source: &str) {
    let options = RenderOptions {
        language: Some(language),
        width_mm: Some(80.0),
        height_mm: Some(80.0),
        dpmm: 8,
        antialias: false,
    };
    let pdf = labelize::render_pdf_with_output(
        source.as_bytes(),
        options.clone(),
        OutputOptions {
            mode: OutputMode::Vector,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(pdf.labels, 1);
    assert!(pdf.bytes.starts_with(b"%PDF-"));
    let png = labelize::render_png_with_output(
        source.as_bytes(),
        options,
        OutputOptions {
            mode: OutputMode::Vector,
            scale: 3.0,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(png.labels, 1);
    let image = image::load_from_memory(&png.bytes).unwrap();
    assert_eq!((image.width(), image.height()), (1920, 1920));
    let stem = format!("field-parameter-{name}");
    std::fs::write(directory.join(format!("{stem}.{extension}")), source).unwrap();
    std::fs::write(directory.join(format!("{stem}.pdf")), pdf.bytes).unwrap();
    std::fs::write(directory.join(format!("{stem}-3x.png")), png.bytes).unwrap();
}

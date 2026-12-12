//! Per-instance font lookup, including real glyph and priority checks.
//! Generate two small test fonts in memory from distinct bitmap outlines.
use labelize::{
    elements::LabelElement, parse_labels, render_png_with_text_options, FontRegistry, Language,
    MissingGlyphPolicy, RenderOptions, TextMode, TextOptions,
};
use std::sync::Arc;

fn test_font(bits: &str) -> Arc<[u8]> {
    character_font('中', bits)
}

fn character_font(c: char, bits: &str) -> Arc<[u8]> {
    let codepoint = c as u32;
    let source = format!("~DBR:T.FNT,N,5,4,4,4,1,TEST,#{codepoint:04X}.5.4.0.4.4.{bits}^XA^CI28^FO0,0^A@N,32,32,R:T.FNT^FD{c}^FS^XZ");
    let labels = parse_labels(Language::Zpl, source.as_bytes(), 8).unwrap();
    let LabelElement::Text(field) = &labels[0].elements[0] else {
        panic!("text expected")
    };
    field
        .font
        .resources
        .as_ref()
        .unwrap()
        .primary
        .clone()
        .unwrap()
}

fn draw(job: &str, options: TextOptions) -> Result<Vec<u8>, labelize::LabelizeError> {
    render_png_with_text_options(
        job.as_bytes(),
        RenderOptions {
            width_mm: Some(50.0),
            height_mm: Some(30.0),
            language: Some(Language::Zpl),
            ..Default::default()
        },
        Default::default(),
        options,
    )
    .map(|r| r.bytes)
}
fn strict() -> TextOptions {
    TextOptions::unicode().with_missing_glyph_policy(MissingGlyphPolicy::Error)
}
const SAMPLE: &str = "^XA^FO10,10^A0N,32,32^FD中^FS^XZ";
const A: &str = "F090F09090";
const B: &str = "90909090F0";

#[test]
fn locale_lookup_follows_exact_parent_untagged_and_registration_order() {
    let first = test_font(A);
    let second = test_font(B);
    let snapshot = FontRegistry::builder()
        .with_embedded_fonts()
        .register_bytes("neutral", first.clone(), &[])
        .unwrap()
        .register_bytes("parent", second.clone(), &["ja"])
        .unwrap()
        .register_bytes("exact", first.clone(), &["ja-JP"])
        .unwrap()
        .register_bytes("also-ja", first, &["ja"])
        .unwrap()
        .build()
        .unwrap();
    assert!(snapshot.entries()[0].covers('中'));
    assert!(!snapshot.entries()[0].covers('文'));
    let opts = strict().with_font_registry(snapshot);
    let render = |tag: &str| draw(SAMPLE, opts.clone().with_locale(tag).unwrap()).unwrap();
    assert_ne!(render("ja"), render("ja-JP"));
    assert_eq!(render("ja-JP"), render("JA-jp-u-ca-japanese"));
    assert_eq!(render("ja"), render("ja-Hira-JP"));
    assert_eq!(render("zh-Hant"), render("ja-JP"));
    assert_eq!(draw(SAMPLE, opts.clone()).unwrap(), render("zh"));
    assert_ne!(draw(SAMPLE, strict()).unwrap(), render("ja"));
    // Resolve the same scalar concurrently in separate registry snapshots.
    std::thread::scope(|s| {
        let left = s.spawn(|| render("ja"));
        let other = strict().with_font_registry(
            FontRegistry::builder()
                .register_bytes("neutral", second, &[])
                .unwrap()
                .build()
                .unwrap(),
        );
        assert_eq!(draw(SAMPLE, other).unwrap(), left.join().unwrap());
        assert_ne!(render("ja"), render("zh"));
    });
}

#[test]
fn printer_fonts_and_explicit_links_always_beat_the_registry() {
    let options = strict().with_font_registry(
        FontRegistry::builder()
            .register_bytes("custom", test_font(A), &[])
            .unwrap()
            .build()
            .unwrap(),
    );
    for command in ["^A@N,32,32,R:T.FNT", "^FLR:T.FNT,Z:0.FNT,1^A0N,32,32"] {
        let job = format!(
            "~DBR:T.FNT,N,5,4,4,4,1,TEST,#4E2D.5.4.0.4.4.{B}^XA^CI28^FO10,10{command}^FD中^FS^XZ"
        );
        let original = draw(&job, Default::default()).unwrap();
        assert_eq!(draw(&job, options.clone()).unwrap(), original);
        assert_ne!(draw(SAMPLE, options.clone()).unwrap(), original);
    }
}

#[test]
fn validation_and_locale_preferences_are_job_scoped() {
    assert_eq!(TextOptions::default().mode(), TextMode::Printer);
    for tag in ["", "en_US", "zh--TW", "a", " ja", "ja-"] {
        assert!(TextOptions::unicode().with_locale(tag).is_err(), "{tag}");
    }
    for tag in [
        "zh-Hans-CN",
        "ja",
        "en-US-u-ca-gregory",
        "x-local",
        "i-klingon",
    ] {
        assert!(TextOptions::unicode().with_locale(tag).is_ok(), "{tag}");
    }
    assert!(TextOptions::from_params("printer", None, true).is_err());
    assert!(TextOptions::from_params("printer", Some("ja"), false).is_err());
    assert!(TextOptions::from_params("other", None, false).is_err());
    assert!(FontRegistry::builder()
        .register_bytes("broken", b"ttcf".as_slice(), &[])
        .is_err());
    let font = test_font(A);
    let builder = FontRegistry::builder()
        .register_bytes("id", font.clone(), &[])
        .unwrap();
    assert!(builder
        .clone()
        .register_bytes("id", font.clone(), &[])
        .is_err());
    assert!(builder
        .clone()
        .register_bytes("second", font, &["xx_YY"])
        .is_err());
    assert_eq!(builder.build().unwrap().entries().len(), 1);
}

#[test]
fn strict_errors_are_for_retained_graphemes_only() {
    let job = "^XA^FO10,10^A0N,32,32^FD秘密𠀀^FS^XZ";
    let error = draw(job, strict().with_label_number(7))
        .unwrap_err()
        .to_string();
    assert!(error.contains("label 7") && error.contains("U+20000") && !error.contains("秘密"));
    assert!(draw(job, TextOptions::unicode()).is_ok());
    let cropped = "^XA^FO10,10^A0N,32,32^TBN,100,32^FD東京\\&𠀀^FS^XZ";
    assert!(draw(cropped, strict()).is_ok());
    let hidden = "^XA^FO10,10^A0N,32,32^FD𠀀^FS^ISR:T.GRF,N^XZ^XA^ILR:T.GRF^XZ";
    assert!(draw(hidden, strict())
        .unwrap_err()
        .to_string()
        .contains("U+20000"));
    // The primary has the base but no combining mark. Never split the cluster.
    let partial = "^XA^FO10,10^A0N,32,32^FD中\u{0301}^FS^XZ";
    let text = strict().with_font_registry(
        FontRegistry::builder()
            .register_bytes("test", test_font(A), &[])
            .unwrap()
            .register_bytes("mark-only", character_font('\u{0301}', B), &[])
            .unwrap()
            .build()
            .unwrap(),
    );
    let err = draw(partial, text).unwrap_err().to_string();
    assert!(err.contains("U+4E2D U+0301"), "{err}");
}

#[test]
fn a_new_script_can_be_registered_without_global_state() {
    // A synthetic single-glyph font checks the extension point independently
    // of the host's installed fonts. It does not certify Korean typography.
    let job = "^XA^FO10,10^A0N,32,32^FD가^FS^XZ";
    let faces = FontRegistry::builder()
        .with_embedded_fonts()
        .register_bytes("hangul", character_font('가', A), &["ko"])
        .unwrap()
        .build()
        .unwrap();
    let opts = strict().with_font_registry(faces);
    assert!(draw(job, strict())
        .unwrap_err()
        .to_string()
        .contains("U+AC00"));
    let rendered = draw(job, opts.clone().with_locale("ko-KR").unwrap()).unwrap();
    assert_eq!(rendered, draw(job, opts.clone()).unwrap());
    assert!(image::load_from_memory(&rendered)
        .unwrap()
        .to_luma8()
        .iter()
        .any(|&p| p < 128));
    assert!(draw(job, opts.with_locale("ja").unwrap()).is_err());
    assert!(draw(job, strict()).is_err());
}

#[test]
fn only_selected_pages_participate_in_strict_validation() {
    let job = "^XA^FO12,12^FD東京^FS^XZ^XA^FO12,12^FD𠀀^FS^XZ";
    assert!(draw(job, strict()).is_ok());
    #[cfg(feature = "vector")]
    {
        let err = labelize::render_pdf_with_text_options(
            job.as_bytes(),
            Default::default(),
            labelize::OutputOptions {
                mode: labelize::OutputMode::Vector,
                all_pages: true,
                ..Default::default()
            },
            strict(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("label 2"), "{err}");
    }
}

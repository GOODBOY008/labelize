//! Per-instance font lookup, including real glyph and priority checks.
//! Generate two small test fonts in memory from distinct bitmap outlines.
use labelize::{
    elements::LabelElement, parse_labels, render_png_with_text_options, FontFamily, FontRegistry,
    Language, MissingGlyphPolicy, RenderOptions, TextMode, TextOptions,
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
fn international_j_has_an_embedded_chinese_substitute_without_a_manifest() {
    let job = "^XA\n^CI28\n^FO20,20^AJN,36,36\n^FD商品：保温杯^FS\n^XZ";
    for options in [TextOptions::default(), strict()] {
        let png = draw(job, options.clone()).unwrap();
        let pixels = image::load_from_memory(&png).unwrap().to_luma8();
        assert!(pixels.contains(&0));
        let default_j = job.replace("^FO20,20^AJN,36,36", "^CFJ,36,36^FO20,20");
        assert_eq!(png, draw(&default_j, options.clone()).unwrap());
        let named = job.replace("^AJN,36,36", "^A@N,36,36,Z:J.FNT");
        assert_eq!(png, draw(&named, options).unwrap());
    }
}

#[test]
fn international_designators_use_their_own_family_and_scalable_metrics() {
    for (id, family, ch) in [
        ("N", FontFamily::Sans, 'Ж'),
        ("J", FontFamily::Cjk, '中'),
        ("L", FontFamily::Arabic, 'ب'),
    ] {
        let registry = FontRegistry::builder()
            .register_bytes("generic", character_font(ch, A), &[])
            .unwrap()
            .register_family_bytes(family, "specific", character_font(ch, B), &[])
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(registry.entries()[1].family(), Some(family));
        assert!(registry.has_family_defaults());
        let printer = TextOptions::default().with_font_registry(registry.clone());
        let options = strict().with_font_registry(registry);
        let render =
            |cmd: &str| draw(&format!("^XA^CI28{cmd}^FD{ch}^FS^XZ"), options.clone()).unwrap();
        let field = format!("^FO20,20^A{id}N,40,28");
        let expected = render(&field);
        let raw = format!("^XA^CI28{field}^FD{ch}^FS^XZ");
        assert_eq!(expected, draw(&raw, printer.clone()).unwrap());
        let default_font = format!("^XA^CI28^CF{id},40,28^FO20,20^FD{ch}^FS^XZ");
        assert_eq!(expected, draw(&default_font, printer).unwrap());
        assert_ne!(expected, render(&format!("^FO20,20^A{id}N,40,40")));
        assert_eq!(expected, render(&format!("^CF{id},40,28^FO20,20")));
        assert_eq!(expected, render(&format!("^FO20,20^A@N,40,28,Z:{id}.FNT")));
        for size in ["", ",0,0", ",40", ",,28"] {
            assert_eq!(
                expected,
                render(&format!("^CF0,40,28^FO20,20^A{id}N{size}"))
            );
        }
        // Labelary uses a common baseline 3/4 of the requested height down
        // from the field origin, independent of the font's own ascender.
        assert_eq!(expected, render(&format!("^FT20,50^A{id}N,40,28")));
        let other = if id == "J" { "N" } else { "J" };
        assert_ne!(expected, render(&format!("^FO20,20^A{other}N,40,28")));
        assert_ne!(
            expected,
            draw(&format!("^XA^CI28{field}^FD{ch}^FS^XZ"), strict()).unwrap()
        );
    }
}

#[test]
fn explicit_family_in_printer_mode_does_not_enable_global_fallback() {
    let generic = FontRegistry::builder()
        .register_bytes("general", test_font(A), &[])
        .unwrap()
        .register_family_bytes(FontFamily::Cjk, "tagged", test_font(B), &["zh-CN"])
        .unwrap()
        .build()
        .unwrap();
    assert!(!generic.has_family_defaults());
    let printer = TextOptions::default().with_font_registry(generic.clone());
    let unicode = strict().with_font_registry(generic);
    for id in ["J", "0", "N"] {
        let field = format!("^XA^CI28^FO10,10^A{id}N,32,32^FD中^FS^XZ");
        let ordinary = draw(&field, TextOptions::default()).unwrap();
        assert_eq!(draw(&field, printer.clone()).unwrap(), ordinary, "{id}");
        assert_ne!(draw(&field, unicode.clone()).unwrap(), ordinary, "{id}");
    }
}

#[test]
fn family_locale_selection_is_per_cluster_and_preserves_explicit_overrides() {
    let registry = FontRegistry::builder()
        .register_family_bytes(FontFamily::Cjk, "tw", test_font(A), &["zh-Hant"])
        .unwrap()
        .register_family_bytes(FontFamily::Cjk, "hk", test_font(B), &["zh-Hant-HK"])
        .unwrap()
        .register_family_bytes(FontFamily::Cjk, "jp", test_font(B), &[])
        .unwrap()
        .register_family_bytes(FontFamily::Cjk, "another", test_font(A), &[])
        .unwrap()
        .register_family_bytes(FontFamily::Cjk, "kana", character_font('あ', B), &[])
        .unwrap()
        .build()
        .unwrap();
    let options = strict().with_font_registry(registry);
    let job = "^XA^CI28^FO10,20^AJN,32,32^FD中あ^FS^XZ";
    let render = |tag: &str| draw(job, options.clone().with_locale(tag).unwrap()).unwrap();
    let auto = draw(job, options.clone()).unwrap();
    assert_eq!(auto, render("ja-JP"));
    assert_eq!(auto, render("zh-Hant-HK-u-nu-latn"));
    assert_ne!(auto, render("zh-Hant-TW"));
    assert_eq!(render("zh-Hant"), render("zh-Hant-TW"));
    assert_eq!(
        auto,
        draw(&job.replace("^AJN", "^CWX,Z:J.FNT^AXN"), options.clone()).unwrap()
    );
    for cmd in [
        "^CWJ,R:T.FNT^AJN,32,32",
        "^CWJ,R:T.FNT^CFJ,32,32",
        "^FLR:T.FNT,Z:J.FNT,1^AJN,32,32",
    ] {
        let linked = format!(
            "~DBR:T.FNT,N,5,4,4,4,1,TEST,#4E2D.5.4.0.4.4.{A}^XA^CI28^FO10,20{cmd}^FD中^FS^XZ"
        );
        assert_eq!(
            draw(&linked, options.clone()).unwrap(),
            draw(&linked, strict()).unwrap(),
            "{cmd}"
        );
    }
    // A missing named file is still a request for the current default font.
    let named = job.replace("^AJN,32,32", "^CF0,32,32^A@N,32,32,R:J.TTF");
    let default = job.replace("^AJN,32,32", "^A0N,32,32");
    assert_eq!(
        draw(&named, strict()).unwrap(),
        draw(&default, strict()).unwrap()
    );
    assert!(draw(&job.replace("中あ", "𠀀"), options)
        .unwrap_err()
        .to_string()
        .contains("U+20000"));
}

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

use image::imageops::crop_imm;
use labelize::{render_png_with_output, Language, OutputMode, OutputOptions, RenderOptions};

const TEXT: &str = "A保温杯B𝚉C";
const FONTS: &[(Language, &str, u32)] = &[
    (Language::Cpcl, "GBUNSG16.CPF", 16),
    (Language::Cpcl, "GBUNSG24.CPF", 24),
    (Language::Tspl, "TSS16.BF2", 16),
    (Language::Tspl, "TSS24.BF2", 24),
];

fn job(language: Language, font: &str, dpmm: i32, fields: &[(u32, u32, &str)]) -> String {
    let dpi = if dpmm == 8 { 200 } else { 300 };
    let mut source = match language {
        Language::Cpcl => format!(
            "! 0 {dpi} {dpi} {} 1\r\nPAGE-WIDTH {}\r\nCOUNTRY UTF-8\r\n",
            30 * dpmm,
            50 * dpmm
        ),
        Language::Tspl => "SIZE 50 mm,30 mm\r\nDIRECTION 1\r\nCLS\r\nCODEPAGE UTF-8\r\n".into(),
        _ => unreachable!(),
    };
    for (x, y, text) in fields {
        source.push_str(&match language {
            Language::Cpcl => format!("TEXT {font} 0 {x} {y} {text}\r\n"),
            Language::Tspl => format!("TEXT {x},{y},\"{font}\",0,1,1,\"{text}\"\r\n"),
            _ => unreachable!(),
        });
    }
    source.push_str(if language == Language::Cpcl {
        "PRINT\r\n"
    } else {
        "PRINT 1\r\n"
    });
    source
}

fn options(language: Language, dpmm: i32) -> RenderOptions {
    RenderOptions {
        language: Some(language),
        dpmm,
        width_mm: Some(50.0),
        height_mm: Some(30.0),
        ..Default::default()
    }
}

fn check_cells(mode: OutputMode) {
    for &(language, font, cell) in FONTS {
        for dpmm in [8, 12] {
            // Place a second copy of each glyph at its expected pen position.
            // Comparing rows checks actual advances through the output backend.
            let first_han = 20 + cell / 2;
            let fields = [
                (20, 20, TEXT),
                (20, 80, "A"),
                (first_han, 80, "保"),
                (first_han + cell, 80, "温"),
                (first_han + 2 * cell, 80, "杯"),
                (first_han + 3 * cell, 80, "B"),
                (20 + 4 * cell, 80, "𝚉"),
                (20 + 5 * cell, 80, "C"),
            ];
            let source = job(language, font, dpmm, &fields);
            let output = OutputOptions {
                mode,
                ..Default::default()
            };
            let png =
                render_png_with_output(source.as_bytes(), options(language, dpmm), output).unwrap();
            let pixels = image::load_from_memory(&png.bytes).unwrap().to_luma8();
            let row = |y| crop_imm(&pixels, 0, y, pixels.width(), cell).to_image();
            assert_eq!(row(20), row(80), "{font} at {dpmm} dpmm ({mode:?})");

            let math = crop_imm(&pixels, 20 + 4 * cell, 20, cell, cell).to_image();
            assert!(math.as_raw().iter().any(|&p| p < 128), "{font} lost 𝚉");
            let glyphs: Vec<_> = (0..3)
                .map(|i| crop_imm(&pixels, first_han + i * cell, 20, cell, cell).to_image())
                .collect();
            assert!(
                glyphs.iter().all(|g| g.as_raw().iter().any(|&p| p < 128)),
                "{font} has a blank Chinese glyph at {dpmm} dpmm ({mode:?})"
            );
            assert!(
                glyphs[0] != glyphs[1] && glyphs[1] != glyphs[2] && glyphs[0] != glyphs[2],
                "{font} repeats a glyph at {dpmm} dpmm ({mode:?})"
            );
        }
    }
}

#[test]
fn raster_named_chinese_fonts_use_distinct_glyphs_and_device_cells() {
    check_cells(OutputMode::Raster);
}

#[cfg(feature = "vector")]
#[test]
fn vector_named_chinese_fonts_use_distinct_glyphs_and_device_cells() {
    check_cells(OutputMode::Vector);
}

#[cfg(feature = "vector")]
#[test]
fn named_chinese_fonts_have_searchable_unicode_pdf_text() {
    let output = OutputOptions {
        mode: OutputMode::Vector,
        ..Default::default()
    };
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("output/vector-golden");
    std::fs::create_dir_all(&directory).unwrap();
    for &(language, font, _) in FONTS {
        for dpmm in [8, 12] {
            let mixed = "A保温杯B𝚉CΩβЖāǎě€";
            let source = job(language, font, dpmm, &[(20, 20, mixed)]);
            let rendered = labelize::render_pdf_with_output(
                source.as_bytes(),
                options(language, dpmm),
                output,
            )
            .unwrap();
            std::fs::write(
                directory.join(format!("{font}-{dpmm}.pdf")),
                &rendered.bytes,
            )
            .unwrap();
            // lopdf inserts a newline at every ET. The independent Poppler
            // regression checks the complete line with all inner whitespace intact.
            let pdf = lopdf::Document::load_mem(&rendered.bytes).unwrap();
            let extracted = pdf.extract_text(&[1]).unwrap().replace('\n', "");
            assert_eq!(extracted, mixed, "{font} at {dpmm} dpmm");
        }
    }
}

#[test]
fn cp936_symbols_have_glyphs_in_the_named_face() {
    use ab_glyph::{Font, FontRef};
    use labelize::elements::font_face::FontFace;

    let font = FontRef::try_from_slice(FontFace::BitmapSquare.ttf_data()).unwrap();
    let mut missing = std::collections::BTreeSet::new();
    for lead in 0x81..=0xfe {
        for trail in (0x40..=0x7e).chain(0x80..=0xfe) {
            let bytes = [lead, trail];
            if let Some(decoded) =
                encoding_rs::GBK.decode_without_bom_handling_and_without_replacement(&bytes)
            {
                for c in decoded.chars() {
                    // CP936's user-defined areas have no universal glyph.
                    if !('\u{e000}'..='\u{f8ff}').contains(&c) && font.glyph_id(c).0 == 0 {
                        missing.insert(c);
                    }
                }
            }
        }
    }
    assert!(missing.is_empty(), "missing CP936 characters: {missing:?}");
    assert_ne!(font.glyph_id('€').0, 0); // CP936's single-byte 0x80 extension
}

const MIXED: &str = "A保温杯，臺灣B123";
const LANGUAGES: [Language; 5] = [
    Language::Zpl,
    Language::Epl,
    Language::Tspl,
    Language::Cpcl,
    Language::Dpl,
];

fn ordinary_job(lang: Language, text: &str, dpmm: i32) -> String {
    let dpi = if dpmm == 8 { 200 } else { 300 };
    match lang {
        Language::Zpl => format!("^XA^FO20,20^A0N,32,32^FD{text}^FS^XZ"),
        Language::Epl => format!("N\nA20,20,0,4,1,1,N,\"{text}\"\nP1\n"),
        Language::Tspl => format!(
            "SIZE 50 mm,30 mm\nDIRECTION 1\nCLS\nTEXT 20,20,\"3\",0,1,1,\"{text}\"\nPRINT 1,1\n"
        ),
        Language::Cpcl => format!("! 0 {dpi} {dpi} 240 1\nTEXT 0 5 20 20 {text}\nPRINT\n"),
        Language::Dpl => format!("\x02L\r131100000300010{text}\rE\r"),
    }
}

fn png(
    data: &[u8],
    lang: Language,
    dpmm: i32,
    mode: OutputMode,
    enabled: bool,
) -> image::GrayImage {
    let out = labelize::render_png_with_text_options(
        data,
        options(lang, dpmm),
        OutputOptions {
            mode,
            ..Default::default()
        },
        if enabled {
            labelize::TextOptions::unicode()
        } else {
            Default::default()
        },
    )
    .unwrap();
    image::load_from_memory(&out.bytes).unwrap().to_luma8()
}

fn check_fallback(mode: OutputMode) {
    for lang in LANGUAGES {
        for dpmm in [8, 12] {
            let render = |text: &str, enabled| {
                png(
                    ordinary_job(lang, text, dpmm).as_bytes(),
                    lang,
                    dpmm,
                    mode,
                    enabled,
                )
            };
            let blank = render("保", false);
            let han = render("保", true);
            let other = render("灣", true);
            let hiragana = render("あ", true);
            let katakana = render("ア", true);
            assert_ne!(hiragana, katakana);
            assert_eq!(render("が", true), render("か\u{3099}", true));
            for img in [&han, &other, &hiragana, &katakana] {
                assert!(
                    img.as_raw().iter().filter(|&&p| p < 128).count() > 30,
                    "{lang:?} {dpmm} {mode:?}"
                );
            }
            assert_ne!(han, other, "repeated replacement glyph for {lang:?}");
            assert_ne!(blank, han);
            assert_eq!(render("AB123", false), render("AB123", true));
            let mixed = render(MIXED, true);
            assert_ne!(mixed, render("A保温杯臺灣B123", true));
            assert_ne!(mixed, render("A保温杯，臺灣", true));
        }
    }
}

#[test]
fn five_language_raster_fallback() {
    check_fallback(OutputMode::Raster);
}

#[cfg(feature = "vector")]
#[test]
fn international_families_keep_mixed_script_and_rtl_pdf_runs_searchable() {
    use labelize::{assets, FontFamily, FontRegistry, TextOptions};

    // Exercise the same family and script boundaries offline. The supplied
    // CJK face lacks Han, so the second line also switches fonts.
    let fonts = FontRegistry::builder()
        .with_embedded_fonts()
        .register_family_bytes(FontFamily::Sans, "sans", assets::FONT_DEJAVU_SANS_MONO, &[])
        .unwrap()
        .register_family_bytes(
            FontFamily::Cjk,
            "latin",
            assets::FONT_DEJAVU_SANS_MONO_BOLD,
            &[],
        )
        .unwrap()
        .register_family_bytes(
            FontFamily::Arabic,
            "arabic",
            assets::FONT_DEJAVU_SANS_MONO,
            &[],
        )
        .unwrap()
        .build()
        .unwrap();
    let rows = concat!(
        "^XA^CI28^FO20,20^ANN,28,28^FDМосква Αθήνα ABC^FS",
        "^FO20,82^AJN,28,28^FD東京 A123^FS",
        "^PA,1,1^FO20,144^ALN,32,32^FDمرحبا بالعالم^FS^XZ"
    );
    let sample = labelize::render_pdf_with_text_options(
        rows.as_bytes(),
        options(Language::Zpl, 8),
        OutputOptions {
            mode: OutputMode::Vector,
            ..Default::default()
        },
        TextOptions::from_params("unicode", None, true)
            .unwrap()
            .with_font_registry(fonts),
    )
    .unwrap();
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("output/vector-golden");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("international-families.pdf"), sample.bytes).unwrap();
}

#[cfg(feature = "vector")]
#[test]
fn five_language_vector_fallback() {
    check_fallback(OutputMode::Vector);
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("output/vector-golden");
    std::fs::create_dir_all(&directory).unwrap();
    let rows = concat!(
        "^XA^FO20,20^A0N,40,40^FD商品名称：保温杯 A12^FS",
        "^FO20,80^A0N,40,40^FD繁體中文：臺北市^FS",
        "^FO20,140^A0N,40,40^FD東京倉庫 ステンレス A123^FS^XZ"
    );
    let sample = labelize::render_pdf_with_text_options(
        rows.as_bytes(),
        Default::default(),
        OutputOptions {
            mode: OutputMode::Vector,
            ..Default::default()
        },
        labelize::TextOptions::unicode(),
    )
    .unwrap();
    std::fs::write(directory.join("fallback-multiline.pdf"), sample.bytes).unwrap();
    for language in LANGUAGES {
        for dpmm in [8, 12] {
            for (tag, text) in [("zh", MIXED), ("ja", "A東京かなカナB12")] {
                let settings =
                    labelize::TextOptions::from_params("unicode", Some(tag), true).unwrap();
                let input = ordinary_job(language, text, dpmm);
                let output = OutputOptions {
                    mode: OutputMode::Vector,
                    ..Default::default()
                };
                let pdf = labelize::render_pdf_with_text_options(
                    input.as_bytes(),
                    options(language, dpmm),
                    output,
                    settings.clone(),
                )
                .unwrap();
                let stem = format!("fallback-{tag}-{}-{dpmm}", language.name());
                std::fs::write(directory.join(format!("{stem}.pdf")), &pdf.bytes).unwrap();
                let extracted = lopdf::Document::load_mem(&pdf.bytes)
                    .unwrap()
                    .extract_text(&[1])
                    .unwrap();
                // lopdf inserts whitespace for TJ offsets and text objects.
                // The PDFium and Poppler tests check exact extraction and search.
                assert_eq!(extracted.split_whitespace().collect::<String>(), text);
                let scaled = labelize::render_png_with_text_options(
                    input.as_bytes(),
                    options(language, dpmm),
                    OutputOptions {
                        scale: 3.,
                        ..output
                    },
                    settings.clone(),
                )
                .unwrap();
                std::fs::write(directory.join(format!("{stem}-3x.png")), &scaled.bytes).unwrap();
            }
        }
    }
}

#[test]
fn fallback_preserves_named_fonts_and_legacy_encoding() {
    for &(language, font, _) in FONTS {
        let source = job(language, font, 8, &[(20, 20, MIXED)]);
        let render = |enabled| png(source.as_bytes(), language, 8, OutputMode::Raster, enabled);
        assert_eq!(render(true), render(false));
    }
    for (lang, prefix, suffix) in [
        (
            Language::Tspl,
            "CLS\nCODEPAGE 936\nTEXT 20,20,\"3\",0,1,1,\"",
            "\"\nPRINT 1\n",
        ),
        (
            Language::Cpcl,
            "! 0 200 200 240 1\nENCODING GB18030\nT 0 5 20 20 ",
            "\nPRINT\n",
        ),
    ] {
        let legacy = [
            prefix.as_bytes(),
            b"\xb1\xa3\xce\xc2\xb1\xad",
            suffix.as_bytes(),
        ]
        .concat();
        let utf8 = format!("{prefix}保温杯{suffix}")
            .replace("936", "UTF-8")
            .replace("GB18030", "UTF-8");
        let render = |bytes| png(bytes, lang, 8, OutputMode::Raster, true);
        assert_eq!(render(&legacy), render(utf8.as_bytes()));
    }
}

#[test]
fn full_width_advance_alignment_wrapping_and_rotation() {
    let render = |fields: &str| {
        png(
            format!("^XA^CI28{fields}^XZ").as_bytes(),
            Language::Zpl,
            8,
            OutputMode::Raster,
            true,
        )
    };
    let pair = render("^FO20,20^A0N,32,24^FD中文^FS");
    assert_eq!(
        pair,
        render("^FO20,20^A0N,32,24^FD中^FS^FO52,20^A0N,32,24^FD文^FS")
    );
    assert_eq!(pair, render("^FO4,20^A0N,32,24^FB96,1,0,C^FD中文^FS"));
    let row = crop_imm(&pair, 20, 20, 64, 32).to_image();
    for (orientation, expected) in [
        ('R', image::imageops::rotate90(&row)),
        ('I', image::imageops::rotate180(&row)),
        ('B', image::imageops::rotate270(&row)),
    ] {
        let rotated = render(&format!("^FO20,20^A0{orientation},32,24^FD中文^FS"));
        assert_eq!(
            crop_imm(&rotated, 20, 20, expected.width(), expected.height()).to_image(),
            expected
        );
    }
    let wrapped = render("^FO20,20^A0N,32,32^FB64,2,0,L^FD中文中文^FS");
    assert_eq!(
        render("^FO20,20^A0N,32,32^FB64,2,0,L^FDカナカナ^FS"),
        render("^FO20,20^A0N,32,32^FB64,2,0,L^FDカナ\\&カナ^FS")
    );
    assert_eq!(crop_imm(&wrapped, 20, 20, 64, 32).to_image(), row);
    assert!(crop_imm(&wrapped, 20, 52, 64, 48)
        .to_image()
        .as_raw()
        .iter()
        .any(|&p| p < 128));
    let clipped = render("^FO20,20^A0N,32,32^TBN,64,16^FD中文中文^FS");
    assert_eq!(
        crop_imm(&clipped, 20, 20, 64, 16).to_image(),
        crop_imm(&row, 0, 0, 64, 16).to_image()
    );
    assert!(crop_imm(&clipped, 0, 36, 400, 204)
        .to_image()
        .as_raw()
        .iter()
        .all(|&p| p == 255));
}

#[test]
fn downloaded_glyphs_and_explicit_links_take_priority() {
    // A deliberately different five-row glyph for 中, both primary and linked.
    for font in ["^A@N,32,32,R:T.FNT", "^FLR:T.FNT,Z:0.FNT,1^A0N,32,32"] {
        let source = format!("~DBR:T.FNT,N,5,4,4,4,1,TEST,#4E2D.5.4.0.4.4.F090F09090^XA^CI28^FO10,10{font}^FD中^FS^XZ");
        let render = |enabled| {
            png(
                source.as_bytes(),
                Language::Zpl,
                8,
                OutputMode::Raster,
                enabled,
            )
        };
        let normal = render(false);
        assert!(normal.as_raw().iter().any(|&p| p < 128));
        assert_eq!(normal, render(true));
    }
}

#[test]
fn fallback_leaves_opaque_fields_and_uncovered_glyphs_alone() {
    for input in [
        "^XA^FO10,10^BQN,2,3^FDLA,中文^FS^XZ",
        "^XA^FO10,10^BXN,3,200^FH^FD_E4_B8_AD_FF^FS^XZ",
        "^XA^FO10,10^GFA,3,3,1,E4B8AD^FS^XZ",
        "^XA^CI28^FO20,20^A0N,32,32^FDABC𠀀123^FS^XZ",
    ] {
        let render = |enabled| {
            png(
                input.as_bytes(),
                Language::Zpl,
                8,
                OutputMode::Raster,
                enabled,
            )
        };
        assert_eq!(render(true), render(false), "{input}");
    }
}

#[test]
fn fallback_follows_saved_images_and_reversed_ink() {
    let render = |s: &str| png(s.as_bytes(), Language::Zpl, 8, OutputMode::Raster, true);
    let ordinary = render("^XA^FO20,20^A0N,32,32^FD中文^FS^XZ");
    let saved = render("^XA^FO20,20^A0N,32,32^FD中文^FS^ISR:T.GRF,N^XZ^XA^ILR:T.GRF^XZ");
    assert_eq!(saved, ordinary);
    let reverse = render("^XA^FO0,0^GB180,90,90^FS^FO20,20^FR^A0N,32,32^FD中文^FS^XZ");
    for y in 20..52 {
        for x in 20..84 {
            assert_eq!(reverse[(x, y)][0], 255 - ordinary[(x, y)][0]);
        }
    }
}

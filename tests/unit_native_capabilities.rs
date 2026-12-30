//! The published constraints must agree with executable commands. Expected
//! edge values are independent of the code that enumerates the capabilities.
use image::{GrayImage, Luma};
use labelize::{
    elements::{barcode_qr::QrErrorCorrectionLevel, field_orientation::FieldOrientation::*},
    job::{prepare_with_quality, CopyPolicy, JobOptions, MediaReason},
    native::{Barcode::*, InkBox, Media, Target, ZplText},
    template::{Binding, FieldProblemReason},
    Language::*,
    TemplateValues,
};

fn area() -> InkBox {
    InkBox {
        x: 180,
        y: 48,
        width: 240,
        height: 100,
        orientation: Normal,
    }
}

#[test]
fn writer_and_binder_accept_advertised_options_at_both_densities() {
    let cases = [
        (Code128, "ABC123", 10),
        (Code39, "A123", 10),
        (Ean13, "5901234123457", 11),
        (Ean8, "12345670", 7),
        (Upca, "036000291452", 9),
        (Itf, "123456", 10),
        (Qr(QrErrorCorrectionLevel::M), "ABC123", 4),
        (DataMatrix { rectangular: false }, "ABC123", 1),
        (
            Pdf417 {
                columns: 4,
                security: 2,
            },
            "ABC123",
            2,
        ),
        (Aztec, "ABC123", 2),
    ];
    let mut checks = 0;
    for dpmm in [8, 12] {
        for lang in [Zpl, Epl, Tspl, Cpcl, Dpl] {
            let target = Target::new(lang, dpmm, 600).unwrap();
            let caps = target.capabilities();
            assert_eq!(
                (caps.language, caps.dpmm, caps.page_height),
                (lang, dpmm as u32, 600)
            );
            assert_eq!(caps.symbols.len(), cases.len());
            for (symbol, sample, quiet) in cases {
                let name = symbol.name();
                let cap = caps.symbols.iter().find(|s| s.kind == name).unwrap();
                assert_eq!(&target.symbol_capabilities(symbol), cap);
                assert_eq!(cap.symmetric_quiet, quiet);
                assert_eq!(cap.quiet.into_iter().max(), Some(quiet));
                assert!(cap.requires_binding);
                assert_eq!(symbol.resolve_quiet(0).unwrap(), quiet);
                assert_eq!(symbol.resolve_quiet(quiet).unwrap(), quiet);
                if quiet > 1 {
                    assert!(symbol.resolve_quiet(quiet - 1).is_err());
                }
                let encoded = symbol.encode(sample).unwrap();
                let kind = encoded.for_target(target);
                let pitch = cap.module_dots[0].min;
                assert_eq!(
                    pitch,
                    // At 12 dots/mm one unit on the DPL 8-unit grid is 1.5 dots.
                    if (lang == Epl && name == "pdf417")
                        || (lang == Dpl && dpmm == 12 && matches!(name, "pdf417" | "datamatrix"))
                    {
                        2
                    } else {
                        1
                    }
                );
                for range in &cap.module_dots {
                    for v in [range.min - 1, range.min, range.max, range.max + 1] {
                        assert_eq!(
                            target.module(kind, v, false).is_ok(),
                            (range.min..=range.max).contains(&v),
                            "{lang:?} {name} {v}"
                        );
                    }
                }
                for turn in [Normal, Rotated90, Rotated180, Rotated270] {
                    let field = InkBox {
                        orientation: turn,
                        ..area()
                    };
                    let cmd = target.barcode(kind, field, pitch, false);
                    let angle = turn as u16 * 90;
                    assert_eq!(
                        cmd.is_ok(),
                        cap.rotations.contains(&angle),
                        "{lang:?} {name} {angle}"
                    );
                    if let Ok(cmd) = cmd {
                        let mut writer = if lang == Zpl {
                            target.zpl_template()
                        } else {
                            target.template(false)
                        }
                        .unwrap();
                        writer.push(1, name, cmd, Some("{{id}}"), sample).unwrap();
                        let template = writer
                            .finish_with_origins(
                                Media::Printer,
                                &GrayImage::from_pixel(600, 600, Luma([255])),
                            )
                            .unwrap();
                        let values = TemplateValues::from([("id".into(), sample.into())]);
                        assert!(matches!(
                            template.bind(&values, 65536).unwrap(),
                            Binding::Bound { .. }
                        ));
                        for (values, kind) in [
                            (TemplateValues::new(), FieldProblemReason::MissingValue),
                            (
                                TemplateValues::from([("id".into(), String::new())]),
                                FieldProblemReason::EmptyBarcode,
                            ),
                        ] {
                            let Binding::Invalid { problems } =
                                template.bind(&values, 65536).unwrap()
                            else {
                                panic!()
                            };
                            assert_eq!(problems[0].reason, kind);
                        }
                    }
                    checks += 1;
                }
                assert_eq!(
                    target.barcode(symbol, area(), pitch, true).is_ok(),
                    caps.reverse
                );
                if let Some(yes) = cap.rectangular {
                    assert_eq!(
                        yes,
                        target
                            .barcode(DataMatrix { rectangular: true }, area(), pitch, false)
                            .is_ok()
                    );
                }
                if let Some(p) = cap.pdf417 {
                    for level in 0..=9 {
                        for cols in [0, 1, 30, 31] {
                            let pdf = Pdf417 {
                                columns: cols,
                                security: level,
                            };
                            assert_eq!(
                                target.barcode(pdf, area(), pitch, false).is_ok(),
                                (p.min_security..=p.max_security).contains(&level)
                                    && cols <= p.max_columns
                                    && (cols != 0 || p.automatic_at_bind)
                            );
                        }
                    }
                }
            }
        }
    }
    assert_eq!(checks, 400);
}

#[test]
fn page_media_fonts_and_encoding_have_real_boundaries() {
    for dpmm in [8, 12] {
        for lang in [Zpl, Epl, Tspl, Cpcl, Dpl] {
            let t = Target::new(lang, dpmm, 600).unwrap();
            let caps = t.capabilities();
            for width in [0, 1, 2, 32000, 32001] {
                assert_eq!(
                    t.page(width, Media::Printer).is_ok(),
                    (caps.page_width.min..=caps.page_width.max).contains(&width)
                );
            }
            assert_eq!(t.page(600, Media::EplContinuous).is_ok(), caps.continuous);
            assert_eq!(caps.gap_dots.is_some(), lang == Epl);
            for gap in [0, 15, 16, 17, 18, 240, 241] {
                let accepted =
                    lang == Epl && (if dpmm == 8 { 16 } else { 18 }..=240).contains(&gap);
                assert_eq!(accepted, t.page(600, Media::EplGap(gap)).is_ok());
                assert_eq!(
                    accepted,
                    caps.gap_dots
                        .is_some_and(|r| (r.min..=r.max).contains(&u32::from(gap)))
                );
            }
            assert_eq!(
                caps.encodings.contains(&"utf8"),
                t.zpl_template().is_ok() || t.template(true).is_ok()
            );
            assert_eq!(caps.encodings.contains(&"ascii"), t.template(false).is_ok());
            assert_eq!(caps.text_blocks, t.zpl_template().is_ok());
            assert_eq!(caps.fonts.is_empty(), lang == Zpl);
            assert!(t.font("invalid", false).is_err());
            for font in &caps.fonts {
                let f = t.font(font.id, false).unwrap();
                assert_eq!(font.utf8, t.font(font.id, true).is_ok());
                assert_eq!(font.default, font.id == t.font("", false).unwrap().id());
                let mut extent = f.measure("ABC", 1, false).unwrap();
                for factor in [0, 1, font.max_magnification, font.max_magnification + 1] {
                    extent.factor = factor;
                    for turn in [Normal, Rotated90, Rotated180, Rotated270] {
                        assert_eq!(
                            f.command(50, 200, turn, extent).is_ok(),
                            caps.text_rotations.contains(&(turn as u16 * 90))
                                && (1..=font.max_magnification).contains(&factor)
                        );
                    }
                }
            }
            if let Some(rule) = caps.font_path {
                for name in [
                    "E:FONT.TTF",
                    "Z:Test-1",
                    "X:Unknown",
                    "B:",
                    "R:Bad^XZ",
                    "R:A,1",
                    &format!("R:{}", "A".repeat(126)),
                    &format!("R:{}", "A".repeat(127)),
                ] {
                    assert_eq!(
                        rule.accepts(name),
                        t.zpl_text(
                            area(),
                            ZplText {
                                font: name,
                                ..Default::default()
                            },
                            "A"
                        )
                        .is_ok()
                    );
                }
            } else {
                assert_ne!(lang, Zpl);
            }
        }
    }
}

#[test]
fn media_reasons_and_signed_arguments_survive_copy_expansion() {
    use MediaReason::*;
    for (lang, command, expected) in [
        (Epl, "Q128,0", Continuous { feed_dots: 128 }),
        (Epl, "Q256,24,-7", Offset { offset_dots: -7 }),
        (
            Epl,
            "Q256,B25+5",
            BlackMark {
                mark_dots: Some(25),
                offset_dots: Some(5),
            },
        ),
        (Zpl, "^MNV", VariableLength),
        (Zpl, "^MNA", Calibration),
        (
            Zpl,
            "^MNM,-3",
            BlackMark {
                mark_dots: None,
                offset_dots: Some(-3),
            },
        ),
    ] {
        let bytes = if lang == Epl {
            format!("N\nq384\n{command}\nLO10,10,2,2\nP2\n")
        } else {
            format!("^XA{command}^FO20,20^GB10,10,2^FS^PQ2^XZ")
        };
        let opts = JobOptions {
            language: Some(lang),
            width_mm: 48.,
            height_mm: 32.,
            ..Default::default()
        };
        let checked = prepare_with_quality(
            bytes.as_bytes(),
            &opts,
            &Default::default(),
            CopyPolicy::Declared,
        )
        .unwrap();
        assert_eq!(checked.quality().warnings, 2);
        for page in checked.verified().prepared().pages() {
            let d = page.diagnostics();
            assert_eq!(d.len(), 1);
            assert_eq!(d[0].code, "media.approximate");
            assert_eq!(page.media_reason(0), Some(expected));
            assert_eq!(page.media_reason(1), None);
            #[cfg(feature = "serde")]
            {
                assert!(serde_json::to_value(&d[0]).unwrap().get("reason").is_none());
                let wire = serde_json::to_value(expected).unwrap();
                assert!(wire["code"].as_str().unwrap().starts_with("media."));
            }
        }
    }
}

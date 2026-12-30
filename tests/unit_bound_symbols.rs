use image::{GrayImage, Luma};
use labelize::{
    elements::field_orientation::FieldOrientation::Normal,
    job::{
        coverage::{prepare_with_intents, Body, IntentMap, SymbolId, SymbolIntent, SymbolMask},
        AnalysisTarget, CopyPolicy, FieldConstraint, JobOptions, MediaPolicy,
    },
    native::{Barcode::Code128, InkBox, Media, Target},
    template::Binding,
    Language::{self, *},
    PrintTemplate, TemplateValues,
};

fn make(lang: Language, fixed: bool, black: bool) -> PrintTemplate {
    let target = Target::new(lang, 8, 320).unwrap();
    let mut writer = if lang == Zpl {
        target.zpl_template().unwrap()
    } else {
        target.template(false).unwrap()
    };
    for (id, x, expr, sample) in [
        (1, 79, None, "ABC123"),
        (3, 408, Some("{{side}}"), "D56789"),
        (4, 79, None, "END123"),
    ] {
        if id != 3 && !fixed {
            continue;
        }
        let area = InkBox {
            x,
            y: if id == 4 { 190 } else { 24 },
            width: 220,
            height: 80,
            orientation: Normal,
        };
        let cmd = target
            .barcode(Code128, area.locate(0, 0, 202, 80).unwrap(), 2, false)
            .unwrap();
        writer.push(id, "code128", cmd, expr, sample).unwrap();
    }
    let bg = GrayImage::from_fn(800, 320, |x, y| {
        let ink = !fixed && (24..104).contains(&y) && (x == 79 || (black && x == 80));
        Luma([if ink { 0 } else { 255 }])
    });
    writer.finish_with_origins(Media::Printer, &bg).unwrap()
}

fn settings(lang: Language) -> JobOptions {
    JobOptions {
        language: Some(lang),
        dpmm: 8,
        width_mm: 100.,
        height_mm: 40.,
        media: MediaPolicy::Fixed,
        ..Default::default()
    }
}

#[test]
fn fixed_records_on_both_sides_of_a_variable_follow_encoded_lengths() {
    for lang in [Dpl, Epl, Cpcl, Tspl] {
        let template = make(lang, true, false);
        for side in ["A", "D56789", "ABCDEFGHIJK"] {
            let values = TemplateValues::from([("side".into(), side.into())]);
            let Binding::Bound { bytes, fields } = template.bind(&values, 1024 * 1024).unwrap()
            else {
                panic!()
            };
            let native = template.bound_barcodes(&fields).unwrap();
            assert_eq!(
                native.iter().map(|v| v.object).collect::<Vec<_>>(),
                [1, 3, 4]
            );
            assert!(bytes[native[0].bytes.clone()]
                .windows(6)
                .any(|w| w == b"ABC123"));
            assert!(bytes[native[2].bytes.clone()]
                .windows(6)
                .any(|w| w == b"END123"));
            let file = PrintTemplate::load(lang, template.as_bytes()).unwrap();
            assert_eq!(file.fill(&values).unwrap(), bytes);
            let Binding::Bound { fields: again, .. } = file.bind(&values, 1024 * 1024).unwrap()
            else {
                panic!()
            };
            assert_eq!(file.bound_barcodes(&again).unwrap().len(), 1);
            let constraints = fields.iter().map(FieldConstraint::from).collect::<Vec<_>>();
            let inventory = [1, 3, 4].map(SymbolId::single);
            let inspect = |links| {
                prepare_with_intents(
                    &bytes,
                    &settings(lang),
                    &AnalysisTarget::default(),
                    CopyPolicy::Compatible,
                    &constraints,
                    IntentMap {
                        inventory: &inventory,
                        native: links,
                        artwork: &[],
                    },
                )
            };
            let result = inspect(&native).unwrap_or_else(|e| panic!("{lang:?} {e:?}"));
            assert_eq!(result.native.len(), 3);
            assert_eq!(result.coverage.checked, 3);
            assert_eq!(result.placements.len(), 1);
            assert!(inspect(&native[1..]).is_err());
            let mut bad = fields;
            bad[0].bytes.start += 1;
            assert!(template.bound_barcodes(&bad).is_err());
        }
    }
}

#[test]
fn all_languages_preserve_fixed_artwork_and_native_symbols_without_double_counting() {
    for lang in [Zpl, Epl, Tspl, Cpcl, Dpl] {
        for black in [false, true] {
            let template = make(lang, false, black);
            let values = TemplateValues::from([("side".into(), "D56789".into())]);
            let Binding::Bound { bytes, fields } = template.bind(&values, 1024 * 1024).unwrap()
            else {
                panic!()
            };
            let native = template.bound_barcodes(&fields).unwrap();
            let inventory = [1, 3].map(SymbolId::single);
            let pattern = SymbolMask::from_bits([79, 24, 81, 104], vec![0x80; 80]).unwrap();
            let artwork = [SymbolIntent::new(inventory[0], pattern)];
            let constraints = fields.iter().map(FieldConstraint::from).collect::<Vec<_>>();
            let mut targets = vec![AnalysisTarget::default()];
            if cfg!(feature = "vector") {
                let mut scaled = targets[0];
                scaled.output.mode = labelize::OutputMode::Vector;
                scaled.output.scale = 2.;
                targets.push(scaled);
            }
            for target in targets {
                let inspect = |a| {
                    prepare_with_intents(
                        &bytes,
                        &settings(lang),
                        &target,
                        CopyPolicy::Compatible,
                        &constraints,
                        IntentMap {
                            inventory: &inventory,
                            native: &native,
                            artwork: a,
                        },
                    )
                };
                let result = inspect(&artwork).unwrap_or_else(|e| panic!("{lang:?} {e:?}"));
                assert_eq!(result.coverage.checked, 2);
                assert_eq!(result.checked.quality().pages[0].checked_barcodes, 1);
                assert_eq!(
                    result.coverage.symbols[0].body,
                    if black { Body::Damaged } else { Body::Intact },
                    "{lang:?}"
                );
                assert_eq!(
                    result.artwork[0].body_change.map_or(0, |d| d.changed_dots),
                    if black { 80 } else { 0 }
                );
                assert!(inspect(&[]).is_err());
                let mut duplicate = artwork.clone();
                duplicate[0].id = inventory[1];
                assert!(inspect(&duplicate).is_err());
            }
        }
    }
}

#[test]
fn independent_fixed_proofs_are_printer_programs_and_reject_variables() {
    for lang in [Zpl, Epl, Tspl, Cpcl, Dpl] {
        let target = Target::new(lang, 8, 320).unwrap();
        let writer = || {
            if lang == Zpl {
                target.zpl_template().unwrap()
            } else {
                target.template(false).unwrap()
            }
        };
        let mut bg = GrayImage::from_pixel(800, 320, Luma([255]));
        bg.put_pixel(1, 1, Luma([0]));
        assert!(writer().finish(Media::Printer, &bg).is_err());
        let cmd = || {
            target
                .barcode(
                    Code128,
                    InkBox {
                        x: 79,
                        y: 24,
                        width: 220,
                        height: 80,
                        orientation: Normal,
                    }
                    .locate(0, 0, 202, 80)
                    .unwrap(),
                    2,
                    false,
                )
                .unwrap()
        };
        let mut variable = writer();
        variable
            .push(3, "code128", cmd(), Some("{{side}}"), "D56789")
            .unwrap();
        assert!(variable.finish_fixed(Media::Printer, &bg).is_err());
        let mut fixed = writer();
        let mut ids = vec![];
        if lang == Dpl {
            fixed.push(1, "code128", cmd(), None, "ABC123").unwrap();
            ids.push(SymbolId::single(1));
        }
        let (program, native) = fixed.finish_fixed(Media::Printer, &bg).unwrap();
        assert!(!program.starts_with(b"LABELIZE-TPL"));
        assert_eq!(native.len(), ids.len());
        let job = prepare_with_intents(
            &program,
            &settings(lang),
            &AnalysisTarget::default(),
            CopyPolicy::Compatible,
            &[],
            IntentMap {
                inventory: &ids,
                native: &native,
                artwork: &[],
            },
        )
        .unwrap();
        assert_eq!(job.coverage.checked, ids.len());
        assert!(job.coverage.symbols.iter().all(|s| s.body == Body::Intact));
    }
}

#[test]
fn clipped_and_intruded_margins_each_consume_the_detail_budget() {
    let mut bg = GrayImage::from_pixel(800, 320, Luma([255]));
    bg.put_pixel(1, 2, Luma([0]));
    bg.put_pixel(3, 2, Luma([0]));
    let (bytes, native) = Target::new(Zpl, 8, 320)
        .unwrap()
        .zpl_template()
        .unwrap()
        .finish_fixed(Media::Printer, &bg)
        .unwrap();
    let id = SymbolId::single(1);
    let mut mask = SymbolIntent::new(id, SymbolMask::from_bits([1, 2, 3, 3], vec![0x80]).unwrap());
    mask.quiet = Some([-2, 2, 5, 3]);
    let run = |max_details, detail_bytes| {
        let target = AnalysisTarget {
            max_details,
            detail_bytes,
            ..Default::default()
        };
        prepare_with_intents(
            &bytes,
            &settings(Zpl),
            &target,
            CopyPolicy::Compatible,
            &[],
            IntentMap {
                inventory: &[id],
                native: &native,
                artwork: std::slice::from_ref(&mask),
            },
        )
    };
    let job = run(2, 1024).unwrap();
    assert_eq!(job.artwork[0].check.body, Body::Intact);
    assert_eq!(job.artwork[0].quiet_clipping.unwrap().changed_dots, 2);
    assert_eq!(job.artwork[0].quiet_change.unwrap().changed_dots, 1);
    assert!(run(1, 1024).is_err());
    assert!(run(2, 1023).is_err());
    assert!(run(2, 1024).is_ok());
}

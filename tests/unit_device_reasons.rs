//! Typed errors and the measured, physical scope of the native job.
use image::{GrayImage, Luma};
use labelize::{
    elements::{barcode_qr::QrErrorCorrectionLevel, field_orientation::FieldOrientation::*},
    job::{
        coverage::{prepare_with_intents, IntentMap, MarginStatus, SymbolId},
        AnalysisTarget, CopyPolicy, FieldConstraint, JobOptions, MediaPolicy,
    },
    native::{Barcode::*, Disposition, InkBox, Media, Target, Unit},
    template::Binding,
    Language::*,
    TemplateValues,
};

#[test]
fn the_resolved_margin_and_failure_do_not_depend_on_english_text() {
    for lang in [Zpl, Epl, Tspl, Cpcl, Dpl] {
        let t = Target::new(lang, 8, 320).unwrap();
        for (value, expected) in [(0, 10), (10, 10), (11, 11)] {
            assert_eq!(Code128.resolve_quiet_checked(value).unwrap(), expected);
        }
        let mut e = Code128.resolve_quiet_checked(9).unwrap_err().at(t);
        assert_eq!(
            e.to_string(),
            Code128.resolve_quiet(9).unwrap_err().to_string()
        );
        e.detail.clear();
        assert_eq!(
            (e.code, e.language, e.symbology),
            ("barcode.quiet_too_small", Some(lang), Some("code128"))
        );
        assert_eq!(
            (e.actual, e.minimum, e.maximum, e.unit),
            (Some(9), Some(10), None, Some(Unit::Modules))
        );
        assert_eq!(e.disposition, Disposition::Invalid);
        assert!(!e.permits_fixed_artwork());
        assert!(!Code39
            .encode_checked("")
            .err()
            .unwrap()
            .permits_fixed_artwork());
        assert!(!t
            .module_checked(Code128, 0, false)
            .unwrap_err()
            .permits_fixed_artwork());
        let caps = t.symbol_capabilities(Ean13);
        assert_eq!(caps.margins.inspection_modules, Some([11, 0, 7, 0]));
        assert_eq!(caps.margins.design_modules, caps.quiet);
        #[cfg(feature = "serde")]
        assert!(serde_json::to_value(caps).unwrap().get("margins").is_none());
    }
    let t = Target::new(Dpl, 8, 320).unwrap();
    let mut w = t.template_checked(false).unwrap();
    for issue in [
        w.dpl_rectangle_checked(0, 0, 1, 0, None),
        w.dpl_rectangle_checked(0, 320, 4, 4, None),
    ] {
        assert_eq!(issue.unwrap_err().disposition, Disposition::Invalid);
    }
    assert_eq!(
        w.dpl_rectangle_checked(u32::MAX, 0, 8, 8, None)
            .unwrap_err()
            .disposition,
        Disposition::Invalid
    );
    assert!(w
        .dpl_rectangle_checked(9000, 0, 8, 8, None)
        .unwrap_err()
        .permits_fixed_artwork());
}

#[test]
fn native_policy_and_observed_ink_across_five_languages() {
    let mut cases = 0;
    for lang in [Zpl, Epl, Tspl, Cpcl, Dpl] {
        let t = Target::new(lang, 8, 320).unwrap();
        let settings = JobOptions {
            language: Some(lang),
            dpmm: 8,
            width_mm: 100.,
            height_mm: 40.,
            media: MediaPolicy::Fixed,
            ..Default::default()
        };
        let qr = Qr(QrErrorCorrectionLevel::M);
        for (kind, x, y, module) in [(Aztec, 157, 77, 10), (qr, 148, 68, 8), (Code128, 97, 32, 3)] {
            let encoded = kind.encode_checked("D56789").unwrap();
            let width = encoded.modules.width() * module;
            let height = if kind == Code128 {
                240
            } else {
                encoded.modules.height() * module
            };
            let ink = InkBox {
                x,
                y,
                width,
                height,
                orientation: Normal,
            };
            for mark in [560, x - 3, x + 2] {
                let mut writer = if lang == Zpl {
                    t.zpl_template().unwrap()
                } else {
                    t.template_checked(false).unwrap()
                };
                let command = t.barcode_checked(kind, ink, module, false).unwrap();
                writer
                    .push(2, kind.name(), command, Some("{{side}}"), "D56789")
                    .unwrap();
                // Two dots of solid ink, including the case where both
                // already belong to a black bar. Never score a box overlap.
                let bg = GrayImage::from_fn(800, 320, |u, v| {
                    Luma(
                        [if (mark..mark + 2).contains(&u) && (96..136).contains(&v) {
                            0
                        } else {
                            255
                        }],
                    )
                });
                let template = writer
                    .finish_with_origins_checked(Media::Printer, &bg)
                    .unwrap();
                let values = TemplateValues::from([("side".into(), "D56789".into())]);
                let Binding::Bound { bytes, fields } = template.bind(&values, 1024 * 1024).unwrap()
                else {
                    panic!()
                };
                let links = template.bound_barcodes(&fields).unwrap();
                let constraints = fields.iter().map(FieldConstraint::from).collect::<Vec<_>>();
                let result = prepare_with_intents(
                    &bytes,
                    &settings,
                    &AnalysisTarget::default(),
                    CopyPolicy::Compatible,
                    &constraints,
                    IntentMap {
                        inventory: &[SymbolId::single(2)],
                        native: &links,
                        artwork: &[],
                    },
                )
                .unwrap_or_else(|e| panic!("{lang:?} {kind:?} {e:?}"));
                let placement = &result.native[0];
                let policy = placement.policy.unwrap();
                assert_eq!(policy, t.symbol_capabilities(kind).margins);
                let check = placement.inspection;
                let q = &result.checked.quality().pages[0];
                assert_eq!(q.quiet_zones_checked, usize::from(kind != Aztec));
                assert_eq!(
                    q.damaged_barcodes,
                    usize::from(kind != Code128 && mark == x + 2),
                    "{lang:?} {kind:?} {mark} {q:?}"
                );
                if kind == Aztec {
                    assert_eq!(policy.design_modules, [2; 4]);
                    assert_eq!(policy.inspection_modules, None);
                    assert_eq!(check.status, MarginStatus::NotRequired);
                    assert_eq!(check.reason, Some("quiet.not_required"));
                    assert_eq!(check.widths_dots, None);
                } else {
                    assert_eq!(
                        policy.encoder_modules,
                        if kind == qr { [4; 4] } else { [0; 4] }
                    );
                    assert_eq!(
                        check.widths_dots,
                        Some(if kind == qr { [32; 4] } else { [30, 0, 30, 0] })
                    );
                    assert_eq!(
                        check.status,
                        if mark == x - 3 {
                            MarginStatus::Intruded
                        } else {
                            MarginStatus::Checked
                        },
                        "{lang:?} {kind:?} {mark}"
                    );
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 45);
}

#[test]
fn margin_review_reports_missing_partial_and_edge_clipping_on_declared_paper() {
    use labelize::template::NativeBarcode;
    let settings = JobOptions {
        language: Some(Zpl),
        dpmm: 8,
        width_mm: 100.,
        height_mm: 40.,
        media: MediaPolicy::Compatible,
        ..Default::default()
    };
    for x in [420, 372, 3] {
        let data = format!("^XA^PW400^FO{x},40^BY1^BCN,60,N,N,N^FDA^FS^XZ");
        let native = [NativeBarcode {
            object: 1,
            bytes: 0..data.len(),
        }];
        let result = prepare_with_intents(
            data.as_bytes(),
            &settings,
            &AnalysisTarget::default(),
            CopyPolicy::Compatible,
            &[],
            IntentMap {
                inventory: &[SymbolId::single(1)],
                native: &native,
                artwork: &[],
            },
        )
        .unwrap();
        let inspected = result.native[0].inspection;
        match x {
            420 => {
                assert_eq!(result.checked.quality().pages[0].quiet_zones_checked, 0);
                assert_eq!(inspected.status, MarginStatus::Failed);
                assert_eq!(inspected.widths_dots, None);
            }
            372 => {
                assert_eq!(inspected.status, MarginStatus::Clipped);
                assert!(inspected.clipped);
            }
            _ => {
                assert_eq!(inspected.status, MarginStatus::Clipped);
                assert_eq!(inspected.widths_dots, Some([3, 0, 10, 0]));
            }
        }
    }
}

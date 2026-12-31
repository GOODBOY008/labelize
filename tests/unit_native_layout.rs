//! Device measurement, command construction and actual binding share one
//! sample. The expected orientation table is independent of the planner.
use labelize::{
    elements::{barcode_qr::QrErrorCorrectionLevel, field_orientation::FieldOrientation::*},
    native::{
        Align, Barcode::*, CaptionSpace, Disposition, InkBox, ModuleSize, SymbolOptions, Target,
        Unit,
    },
    template::FieldOrigin,
    Language::*,
};

fn area() -> InkBox {
    InkBox {
        x: 97,
        y: 83,
        width: 576,
        height: 256,
        orientation: Normal,
    }
}

#[test]
fn measured_fields_and_writers_agree_across_all_target_rotations() {
    let qr = Qr(QrErrorCorrectionLevel::M);
    let dm = DataMatrix { rectangular: false };
    let cases = [
        (Code128, "ABC123"),
        (Code39, "A123"),
        (Ean13, "5901234123457"),
        (Ean8, "12345670"),
        (Upca, "036000291452"),
        (Itf, "123456"),
        (qr, "ABC123"),
        (dm, "ABC123"),
        (
            Pdf417 {
                columns: 0,
                security: 2,
            },
            "ABC123",
        ),
        (Aztec, "ABC123"),
    ];
    let (mut accepted, mut rejected) = (0, 0);
    for dpmm in [8, 12] {
        for lang in [Zpl, Epl, Tspl, Cpcl, Dpl] {
            let t = Target::new(lang, dpmm, 1200).unwrap();
            for (kind, sample) in cases {
                let s = kind.encode_checked(sample).unwrap();
                for turn in [Normal, Rotated90, Rotated180, Rotated270] {
                    let a = InkBox {
                        orientation: turn,
                        ..area()
                    };
                    let o = SymbolOptions {
                        module: ModuleSize::Dots(2),
                        horizontal: Align::Center,
                        vertical: Align::End,
                        ..Default::default()
                    };
                    let measure = t.measure_symbol(&s, a, o);
                    let plan = t.plan_native_field(&s, a, o);
                    let supported = match lang {
                        Cpcl => matches!(turn, Normal | Rotated270),
                        Zpl if kind == qr => turn == Normal,
                        Epl if [qr, dm, Aztec].contains(&kind) => turn == Normal,
                        _ => true,
                    };
                    assert_eq!(
                        measure.is_ok(),
                        supported,
                        "{lang:?} {kind:?} {dpmm} {turn:?}: {measure:?}"
                    );
                    if !supported {
                        let issue = measure.unwrap_err();
                        assert_eq!(issue, plan.unwrap_err());
                        assert!(issue.permits_fixed_artwork());
                        assert_eq!(
                            (issue.code, issue.unit, issue.actual),
                            (
                                "barcode.rotation",
                                Some(Unit::Degrees),
                                Some((turn as i64) * 90)
                            )
                        );
                        rejected += 1;
                        continue;
                    }
                    let m = measure.unwrap();
                    let field = plan.unwrap();
                    assert_eq!(m, field.measured);
                    assert_eq!(m.layout.module_dots, 2);
                    let cmd = t
                        .barcode_checked(s.for_target(t), m.layout.ink, 2, false)
                        .unwrap();
                    assert_eq!(
                        (&cmd.head, &cmd.parameters, &cmd.codec),
                        (
                            &field.command.head,
                            &field.command.parameters,
                            &field.command.codec
                        )
                    );
                    let b = m.layout.ink.displayed().unwrap();
                    let p = m.placement.ink;
                    for delta in [
                        p.left - b.left,
                        p.right - b.right,
                        p.top - b.top,
                        p.bottom - b.bottom,
                    ] {
                        assert!(
                            delta.abs() <= i32::from(lang == Dpl),
                            "{kind:?} {turn:?} {p:?} {b:?}"
                        );
                    }
                    let mut writer = if lang == Zpl {
                        t.zpl_template_checked()
                    } else {
                        t.template_checked(false)
                    }
                    .unwrap();
                    writer
                        .push_field_checked(
                            FieldOrigin {
                                object: Some(2),
                                expected: Some(a.displayed().unwrap()),
                            },
                            kind.name(),
                            field.command,
                            Some("{{value}}"),
                            sample,
                        )
                        .unwrap();
                    accepted += 1;
                }
            }
        }
    }
    assert_eq!((accepted, rejected), (336, 64));
}

#[test]
fn manual_modules_never_follow_automatic_rounding_on_a_metric_grid() {
    let dm = DataMatrix { rectangular: false }.encode("ABC123").unwrap();
    assert_eq!(dm.caption_space(24, 12), None);
    let t = Target::new(Dpl, 12, 1200).unwrap();
    let a = InkBox {
        width: (dm.modules.width() + 2) * 4,
        ..area()
    };
    let o = SymbolOptions::default();
    let direct = dm.measure_symbol(a, 12, o).unwrap();
    assert_eq!(direct.module_dots, 4);
    let native = t.measure_symbol(&dm, a, o).unwrap();
    assert_eq!(
        (native.layout.fitting_module_dots, native.layout.module_dots),
        (4, 3)
    );
    assert_eq!(native.placement.module, 2);
    for module in [ModuleSize::Dots(4), ModuleSize::Millimeters(0.333)] {
        let opts = SymbolOptions { module, ..o };
        let issue = t.measure_symbol(&dm, a, opts).unwrap_err();
        assert_eq!(issue, t.plan_native_field(&dm, a, opts).unwrap_err());
        assert_eq!(
            (issue.code, issue.actual),
            ("barcode.module_unavailable", Some(4))
        );
        assert!(issue.permits_fixed_artwork());
        assert_eq!(dm.measure_symbol(a, 12, opts).unwrap().module_dots, 4);
    }
    for module in [
        ModuleSize::Dots(0),
        ModuleSize::Dots(5),
        ModuleSize::Millimeters(0.001),
        ModuleSize::Millimeters(f64::NAN),
        ModuleSize::Millimeters(f64::INFINITY),
    ] {
        let opts = SymbolOptions { module, ..o };
        let issue = t.plan_native_field(&dm, a, opts).unwrap_err();
        assert_eq!(issue.disposition, Disposition::Invalid);
        assert_eq!(issue.language, Some(Dpl));
    }
}

#[test]
fn captions_alignment_padding_and_ink_are_independently_located() {
    let code = Code128.encode("ABC123").unwrap();
    assert_eq!(
        code.caption_space(24, 8),
        Some(CaptionSpace { height: 24, gap: 4 })
    );
    assert_eq!(
        code.caption_space(32, 12),
        Some(CaptionSpace { height: 32, gap: 6 })
    );
    let t = Target::new(Tspl, 8, 1200).unwrap();
    let a = InkBox {
        orientation: Rotated90,
        ..area()
    };
    let opts = SymbolOptions {
        module: ModuleSize::Millimeters(0.25),
        quiet_modules: 11,
        horizontal: Align::End,
        caption: Some(CaptionSpace { height: 24, gap: 4 }),
        ..Default::default()
    };
    let m = t.measure_symbol(&code, a, opts).unwrap();
    let s = m.layout;
    assert_eq!(s, code.measure_symbol(a, 8, opts).unwrap());
    assert_eq!(
        (s.available_height, s.module_dots, s.minimum_dots),
        (228, 2, [246, 29])
    );
    assert_eq!(
        (s.body.x, s.body.y, s.body.width, s.body.height),
        (352, 0, 202, 228)
    );
    assert_eq!((s.ink.x, s.ink.y), (125, 435));
    assert_eq!((s.with_quiet.top, s.with_quiet.bottom), (413, 659));
    assert_eq!(
        (m.placement.with_quiet.top, m.placement.with_quiet.bottom),
        (415, 657)
    );
    let line = s.caption.unwrap();
    assert_eq!((line.y, line.height, line.width), (232, 24, 576));
    for cap in [
        CaptionSpace { height: 0, gap: 0 },
        CaptionSpace {
            height: 252,
            gap: 4,
        },
        CaptionSpace {
            height: u32::MAX,
            gap: u32::MAX,
        },
    ] {
        let bad = SymbolOptions {
            caption: Some(cap),
            ..opts
        };
        let issue = t.measure_symbol(&code, a, bad).unwrap_err();
        assert_eq!(issue.code, "barcode.caption_height");
        assert_eq!(issue, t.plan_native_field(&code, a, bad).unwrap_err());
    }
    let bad = SymbolOptions {
        quiet_modules: 9,
        ..opts
    };
    let issue = t.measure_symbol(&code, a, bad).unwrap_err();
    assert_eq!(
        (issue.actual, issue.minimum, issue.language),
        (Some(9), Some(10), Some(Tspl))
    );
    assert_eq!(issue, t.plan_native_field(&code, a, bad).unwrap_err());
}

#[test]
fn insufficient_height_and_native_only_constraints_have_distinct_actions() {
    let t = Target::new(Cpcl, 8, 1200).unwrap();
    let s = Ean13.encode("5901234123457").unwrap();
    let o = SymbolOptions {
        module: ModuleSize::Dots(2),
        ..Default::default()
    };
    let a = InkBox {
        height: 12,
        ..area()
    };
    let issue = t.measure_symbol(&s, a, o).unwrap_err();
    assert_eq!(issue.code, "barcode.guard_height");
    assert!(!issue.permits_fixed_artwork());
    let minimum = InkBox { height: 13, ..a };
    assert_eq!(
        t.measure_symbol(&s, minimum, o)
            .unwrap()
            .layout
            .minimum_dots,
        [234, 13]
    );
    let reverse = SymbolOptions { reverse: true, ..o };
    let issue = t.measure_symbol(&s, area(), reverse).unwrap_err();
    assert!(issue.permits_fixed_artwork());
    assert_eq!(issue.code, "field.reverse");
    assert_eq!(issue, t.plan_native_field(&s, area(), reverse).unwrap_err());
}

#[test]
fn changed_sample_geometry_or_style_cannot_bypass_validation() {
    use labelize::native::ResidentText;
    let t = Target::new(Dpl, 8, 1200).unwrap();
    let mut s = Code128.encode("ABC123").unwrap();
    let opts = SymbolOptions::default();
    let small = InkBox {
        width: 120,
        ..area()
    };
    let issue = t.measure_symbol(&s, small, opts).unwrap_err();
    assert_eq!(
        (issue.code, issue.minimum),
        ("barcode.object_width", Some(121))
    );
    s.resolved = Aztec;
    assert_eq!(
        t.plan_native_field(&s, area(), opts).unwrap_err().code,
        "barcode.sample_changed"
    );
    s.resolved = Code128;
    s.modules = image::RgbaImage::new(10, 1);
    assert_eq!(
        s.measure_symbol(area(), 8, opts).unwrap_err().code,
        "barcode.sample_changed"
    );
    let font = t.font_checked("", false).unwrap();
    let style = ResidentText {
        height_dots: 24,
        ..Default::default()
    };
    font.plan_line(area(), "ABC", style).unwrap();
    let wrapped = ResidentText {
        wrap: true,
        ..style
    };
    assert!(font
        .plan_line(area(), "ABC", wrapped)
        .unwrap_err()
        .permits_fixed_artwork());
    let outside = ResidentText {
        caption_top: Some(area().height),
        ..wrapped
    };
    assert!(!font
        .plan_line(area(), "ABC", outside)
        .unwrap_err()
        .permits_fixed_artwork());
}

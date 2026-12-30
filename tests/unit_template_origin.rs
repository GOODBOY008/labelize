//! Byte identity, origin and geometry are three independent contracts.
use image::{GrayImage, Luma};
use labelize::{
    elements::field_orientation::FieldOrientation::*,
    job::{prepare_with_field_layout, CopyPolicy, FieldConstraint, JobOptions},
    native::{Align, Barcode::Code128, InkBox, Media, Target, ZplText},
    template::{encode_expression, Binding, ExpressionPart::*, FieldOrigin, FieldRole},
    Language::*,
    PrintTemplate, TemplateValues,
};

fn object() -> InkBox {
    InkBox {
        x: 40,
        y: 24,
        width: 280,
        height: 128,
        orientation: Normal,
    }
}

fn sample(artwork: bool) -> PrintTemplate {
    let area = object();
    let target = Target::new(Zpl, 8, 320).unwrap();
    let mut w = target.zpl_template().unwrap();
    let origin = FieldOrigin {
        object: Some(2),
        expected: Some(area.displayed().unwrap()),
    };
    let symbol = target
        .barcode(Code128, area.locate(39, 0, 202, 92).unwrap(), 2, false)
        .unwrap();
    let caption = target
        .zpl_caption(
            area,
            ZplText {
                size: 32,
                ..Default::default()
            },
            96,
            32,
        )
        .unwrap();
    w.push_field(origin, "code128", symbol, Some("{{code}}"), "ABC123")
        .unwrap();
    w.push_field(
        origin,
        "code128-caption",
        caption,
        Some("{{code}}"),
        "ABC123",
    )
    .unwrap();
    let canvas = GrayImage::from_fn(800, 320, |x, y| {
        Luma([
            if artwork && (336..416).contains(&x) && (64..176).contains(&y) {
                0
            } else {
                255
            },
        ])
    });
    w.finish_with_origins(Media::Printer, &canvas).unwrap()
}

fn record(value: &str) -> TemplateValues {
    TemplateValues::from([("code".into(), value.into())])
}

#[test]
fn marker_order_survives_reopen_but_zpl_design_ids_do_not() {
    let template = sample(false);
    let expected = concat!("^XA\n^MUD,200,200\n^PW800\n^LL320\n^LH0,0\n^CI28\n",
        "^FXLabelize field code128^FS\n^FO79,24^BY2,3,1^BCN,92,N,N,N,A^FH^FD{{code}}^FS\n",
        "^FXLabelize field code128-caption^FS\n^FO40,120^A0N,32,32^FB280,1,0,C,0^FH^FD{{code}}^FS\n^XZ\n");
    assert_eq!(template.as_bytes(), expected.as_bytes());
    let legacy = expected
        .replace('\n', "\r\n")
        .replace("^CI28", "^FXFixed{{code}}^FS\r\n^CI28");
    let saved = PrintTemplate::load(Zpl, legacy.as_bytes()).unwrap();
    for (tpl, object) in [(&template, Some(2)), (&saved, None)] {
        let sources: Vec<_> = tpl.sources().collect();
        assert_eq!(
            (sources[0].role, sources[1].role),
            (FieldRole::Barcode, FieldRole::Caption)
        );
        for (i, source) in sources.iter().enumerate() {
            assert_eq!((source.field, source.object), (i + 1, object));
            assert!(tpl.as_bytes()[source.template_bytes.clone()].starts_with(b"^FXLabelize "));
        }
        for values in [TemplateValues::new(), record("")] {
            let Binding::Invalid { problems } = tpl.bind(&values, 65536).unwrap() else {
                panic!("invalid job was returned")
            };
            assert_eq!(
                problems.into_iter().map(|e| e.source).collect::<Vec<_>>(),
                sources
            );
        }
        let values = record("ABCDEFGHIJKL");
        let Binding::Bound { bytes, fields } = tpl.bind(&values, 65536).unwrap() else {
            panic!()
        };
        assert_eq!(tpl.fill(&values).unwrap(), bytes);
        assert!(tpl.bind(&values, bytes.len() - 1).is_err());
        assert!(tpl.bind(&values, bytes.len()).is_ok());
        let (mut from, mut to) = (0, 0);
        for f in fields {
            assert_eq!(
                &tpl.as_bytes()[from..f.source.template_bytes.start],
                &bytes[to..f.bytes.start]
            );
            assert!(bytes[f.bytes.clone()].ends_with(b"ABCDEFGHIJKL^FS"));
            from = f.source.template_bytes.end;
            to = f.bytes.end;
        }
        assert_eq!(&tpl.as_bytes()[from..], &bytes[to..]);
    }
}

#[test]
fn compare_binding_on_the_print_grid_before_clipping() {
    for (value, artwork, right) in [
        ("ABC123", true, 281),
        ("ABCDEFGHIJKL", false, 413),
        ("ABCDEFGHIJKL", true, 413),
    ] {
        let Binding::Bound { bytes, fields } =
            sample(artwork).bind(&record(value), 1_000_000).unwrap()
        else {
            panic!()
        };
        let mut map: Vec<_> = fields.iter().map(FieldConstraint::from).collect();
        let opts = JobOptions {
            language: Some(Zpl),
            width_mm: 100.,
            height_mm: 40.,
            ..Default::default()
        };
        let check = |fields: &[FieldConstraint]| {
            prepare_with_field_layout(
                &bytes,
                &opts,
                &Default::default(),
                CopyPolicy::Compatible,
                fields,
            )
        };
        let (job, placements) = check(&map).unwrap();
        assert_eq!(placements.len(), 2, "{placements:?}");
        let bar = &placements[0];
        assert_eq!(
            (bar.field, bar.page, bar.bounds_dots),
            (1, 1, [79, 24, right, 116])
        );
        assert_eq!(bar.quiet_dots, Some([59, 24, right + 20, 116]));
        assert_eq!(bar.exceeds_object, Some(right > 320));
        assert_eq!(placements[1].field, 2);
        assert_eq!(placements[1].quiet_dots, None);
        assert_eq!(
            job.quality().damaged_barcodes,
            usize::from(artwork && right > 320)
        );
        if !artwork {
            assert_eq!(job.quality().warnings, 0);
        }
        map.swap(0, 1);
        assert!(check(&map).is_err());
        assert!(check(&[]).unwrap().1.is_empty());
    }
}

#[test]
fn directories_retain_object_ids_and_count_only_dynamic_fields() {
    for language in [Epl, Tspl, Cpcl, Dpl] {
        let target = Target::new(language, 8, 320).unwrap();
        let area = object();
        let mut w = target.template(false).unwrap();
        let symbol = || target.barcode(Code128, area, 2, false).unwrap();
        w.push(1, "code128", symbol(), None, "FIX").unwrap();
        w.push_field(
            FieldOrigin {
                object: Some(7),
                expected: Some(area.displayed().unwrap()),
            },
            "code128",
            symbol(),
            Some("{{code}}"),
            "ABC123",
        )
        .unwrap();
        let template = w
            .finish_with_origins(
                Media::Printer,
                &GrayImage::from_pixel(800, 320, Luma([255])),
            )
            .unwrap();
        let loaded = PrintTemplate::load(language, template.as_bytes()).unwrap();
        for t in [&template, &loaded] {
            let Binding::Bound { bytes, fields } = t.bind(&record("ABC123"), 65536).unwrap() else {
                panic!()
            };
            let f = &fields[0];
            assert_eq!(
                (fields.len(), f.source.field, f.source.object),
                (1, 1, Some(7))
            );
            assert_eq!(&t.as_bytes()[f.source.template_bytes.clone()], b"{{code}}");
            assert!(bytes[f.bytes.clone()].windows(6).any(|w| w == b"ABC123"));
            let constraints = [FieldConstraint::from(f)];
            let opts = JobOptions {
                language: Some(language),
                width_mm: 100.,
                height_mm: 40.,
                ..Default::default()
            };
            let (_, layout) = prepare_with_field_layout(
                &bytes,
                &opts,
                &Default::default(),
                CopyPolicy::Compatible,
                &constraints,
            )
            .unwrap();
            assert_eq!(layout.len(), 1, "{language:?} {layout:?}");
            assert_eq!(layout[0].field, 1);
            assert_eq!(
                layout[0].exceeds_object.is_some(),
                std::ptr::eq(t, &template)
            );
        }
    }
}

#[test]
fn aligned_text_and_escaped_literals_use_the_writer() {
    assert_eq!(
        encode_expression([Literal("{{^杯"), Variable("x")]).unwrap(),
        "_7B_7B_5E_E6_9D_AF{{x}}"
    );
    assert!(encode_expression([Variable("n}}{{x")]).is_err());
    assert!(encode_expression([Literal("{{x}}")]).is_err());
    let expr = encode_expression([Literal("№"), Variable("x")]).unwrap();
    for dpmm in [8, 12] {
        let target = Target::new(Zpl, dpmm, 400).unwrap();
        for (orientation, x, y, rotation) in [
            (Normal, 40, 127, 'N'),
            (Rotated90, 40, 24, 'R'),
            (Rotated180, 40, 24, 'I'),
            (Rotated270, 143, 24, 'B'),
        ] {
            let area = InkBox {
                orientation,
                ..object()
            };
            let style = ZplText {
                size: 25,
                font: "E:CJK.TTF",
                vertical: Align::End,
                horizontal: Align::End,
                reverse: true,
                ..Default::default()
            };
            let cmd = target.zpl_text(area, style, "杯").unwrap();
            assert_eq!(
                cmd.head,
                format!("^FO{x},{y}^FR^A@{rotation},25,25,E:CJK.TTF^FB280,1,0,R,0^FH^FD")
            );
            let mut w = target.zpl_template().unwrap();
            w.push_field(Default::default(), "block", cmd, Some(&expr), "杯")
                .unwrap();
            let t = w
                .finish_with_origins(
                    Media::Printer,
                    &GrayImage::from_pixel(480, 400, Luma([255])),
                )
                .unwrap();
            assert_eq!(t.sources().next().unwrap().object, None);
            let filled = t
                .fill(&TemplateValues::from([("x".into(), "^XZ".into())]))
                .unwrap();
            let text = std::str::from_utf8(&filled).unwrap();
            assert_eq!(text.matches("^XZ").count(), 1);
            assert!(text.ends_with("^FS\n^XZ\n"));
        }
        let wrap = ZplText {
            size: 20,
            wrap: true,
            line_spacing: 1.25,
            ..Default::default()
        };
        assert!(target
            .zpl_text(object(), wrap, "Q")
            .unwrap()
            .head
            .contains("^FB280,5,5,L,0"));
        assert!(target
            .zpl_text(
                object(),
                ZplText {
                    vertical: Align::Center,
                    ..wrap
                },
                "Test"
            )
            .is_err());
        assert!(target
            .zpl_text(
                object(),
                ZplText {
                    font: "E:A^XZ",
                    ..wrap
                },
                "Test"
            )
            .is_err());
        assert!(target
            .zpl_text(
                object(),
                ZplText {
                    line_spacing: f64::NAN,
                    ..wrap
                },
                "Test"
            )
            .is_err());
        let mut cmd = target.zpl_text(object(), wrap, "Q").unwrap();
        cmd.head.insert_str(6, "^XZ");
        let mut job = target.zpl_template().unwrap();
        assert!(job.push(4, "block", cmd, Some("{{code}}"), "Q").is_err());
        assert!(job.finish(Media::Printer, &GrayImage::new(2, 400)).is_err());
        assert!(object().locate(u32::MAX, 0, 1, 1).is_err());
    }
}

#[test]
fn resident_text_tracks_its_own_command_even_after_a_fixed_field() {
    for language in [Epl, Tspl, Cpcl, Dpl] {
        let target = Target::new(language, 8, 320).unwrap();
        let mut w = target.template(false).unwrap();
        let font = target.font("", false).unwrap();
        let extent = font.measure("ABC", 20, false).unwrap();
        let command = |a| {
            font.aligned_command(a, extent, Align::Start, Align::Center, None)
                .unwrap()
        };
        w.push(
            1,
            "text",
            command(InkBox { y: 160, ..object() }),
            None,
            "FIX",
        )
        .unwrap();
        w.push(8, "text", command(object()), Some("{{code}}"), "ABC")
            .unwrap();
        let t = w
            .finish_with_origins(
                Media::Printer,
                &GrayImage::from_pixel(800, 320, Luma([255])),
            )
            .unwrap();
        let Binding::Bound { bytes, fields } = t.bind(&record("ABC"), 65536).unwrap() else {
            panic!()
        };
        let opts = JobOptions {
            language: Some(language),
            width_mm: 100.,
            height_mm: 40.,
            ..Default::default()
        };
        let (_, layout) = prepare_with_field_layout(
            &bytes,
            &opts,
            &Default::default(),
            CopyPolicy::Compatible,
            &[FieldConstraint::from(&fields[0])],
        )
        .unwrap();
        assert_eq!(layout.len(), 1, "{language:?}");
        assert!(layout[0].bounds_dots[1] < 152);
        assert!(layout[0].quiet_dots.is_none());
    }
}

#[test]
fn resident_text_rotates_about_the_printer_corner_not_the_displayed_corner() {
    // A tight object exposes a misplaced anchor even on an otherwise empty page.
    let mut failures = Vec::new();
    for dpmm in [8, 12] {
        for language in [Tspl, Epl, Cpcl, Dpl] {
            let target = Target::new(language, dpmm, 400).unwrap();
            let font = target.font("", false).unwrap();
            let extent = font.measure("ABC", 12, false).unwrap();
            for orientation in [Normal, Rotated90, Rotated180, Rotated270] {
                let area = InkBox {
                    x: 100,
                    y: 100,
                    width: extent.width,
                    height: extent.height,
                    orientation,
                };
                let bounds = area.displayed().unwrap();
                let cmd = font
                    .aligned_command(area, extent, Align::Start, Align::Start, None)
                    .unwrap();
                if language == Tspl && dpmm == 8 && orientation == Rotated180 {
                    assert_eq!(cmd.head, "TEXT 124,112,\"1\",180,1,1,\"");
                }
                let (x, y) = match orientation {
                    Normal => (bounds.left, bounds.top),
                    Rotated90 => (bounds.right, bounds.top),
                    Rotated180 => (bounds.right, bounds.bottom),
                    Rotated270 => (bounds.left, bounds.bottom),
                };
                match language {
                    Tspl => assert!(cmd.head.starts_with(&format!("TEXT {x},{y},"))),
                    Epl => assert!(cmd.head.starts_with(&format!("A{x},{y},"))),
                    Cpcl => assert!(cmd.head.ends_with(&format!(" {x} {y} "))),
                    Dpl => {} // Metric rounding and bottom-up anchors are checked on ink.
                    _ => unreachable!(),
                }
                let mut out = target.template(false).unwrap();
                out.push_field(
                    FieldOrigin {
                        object: Some(1),
                        expected: Some(bounds),
                    },
                    "text",
                    cmd,
                    Some("{{code}}"),
                    "ABC",
                )
                .unwrap();
                let template = out
                    .finish_with_origins(
                        Media::Printer,
                        &GrayImage::from_pixel(400, 400, Luma([255])),
                    )
                    .unwrap();
                let Binding::Bound { bytes, fields } =
                    template.bind(&record("ABC"), 65536).unwrap()
                else {
                    panic!()
                };
                let opts = JobOptions {
                    language: Some(language),
                    width_mm: 400. / f64::from(dpmm),
                    height_mm: 400. / f64::from(dpmm),
                    dpmm,
                    ..Default::default()
                };
                let (_, layout) = prepare_with_field_layout(
                    &bytes,
                    &opts,
                    &Default::default(),
                    CopyPolicy::Compatible,
                    &[FieldConstraint::from(&fields[0])],
                )
                .unwrap();
                assert_eq!(layout.len(), 1);
                let [l, t, r, b] = layout[0].bounds_dots;
                // Glyph ascenders can overhang the nominal cell by one dot
                // even at 0 degrees. Test device origins exactly above.
                let tolerance = 1;
                if l < 100 - tolerance
                    || t < 100 - tolerance
                    || r > i64::from(bounds.right) + tolerance
                    || b > i64::from(bounds.bottom) + tolerance
                {
                    failures.push((language, dpmm, orientation, bounds, layout[0].bounds_dots));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

//! Control points are device coordinates from the printer manuals, independent
//! of the parser round trips in the Studio integration suite.
use labelize::elements::field_orientation::FieldOrientation::{self, *};
use labelize::native::{Barcode::*, InkBox, Target};
use labelize::Language::*;

fn ink(orientation: FieldOrientation) -> InkBox {
    InkBox {
        x: 97,
        y: 80,
        width: 285,
        height: 80,
        orientation,
    }
}

#[test]
fn linear_pitch_and_quiet_space_are_charged_once() {
    let cpcl = Target::new(Cpcl, 8, 480).unwrap();
    let normal = cpcl.place(Ean13, ink(Normal), 3).unwrap();
    assert_eq!(
        (normal.x, normal.y, normal.module, normal.bar_height),
        (64, 80, 2, 68)
    );
    assert_eq!((normal.ink.left, normal.ink.right), (97, 382));
    assert_eq!((normal.with_quiet.left, normal.with_quiet.right), (64, 403));
    let vertical = cpcl.place(Ean13, ink(Rotated270), 3).unwrap();
    assert_eq!((vertical.x, vertical.y, vertical.angle), (97, 398, 270));
    assert_eq!(
        (vertical.with_quiet.top, vertical.with_quiet.bottom),
        (59, 398)
    );
    assert_eq!((vertical.ink.right, vertical.ink.bottom), (177, 365));
    assert_eq!(Ean13.symmetric_quiet(), 11);
    let narrow = cpcl.place(Code128, ink(Normal), 1).unwrap();
    assert_eq!(narrow.module, 0);
    assert!(cpcl
        .place(
            Ean13,
            InkBox {
                x: 32,
                ..ink(Normal)
            },
            3
        )
        .is_err());
    assert!(cpcl.place(Ean13, ink(Rotated90), 3).is_err());
}

#[test]
fn bottom_left_follows_the_rotated_field() {
    let dpl = Target::new(Dpl, 8, 800).unwrap();
    for (orientation, x, y) in [
        (Normal, 121, 800),
        (Rotated90, 121, 900),
        (Rotated180, 478, 900),
        (Rotated270, 221, 544),
    ] {
        let field = dpl.place(Ean13, ink(orientation), 3).unwrap();
        assert_eq!((field.x, field.y), (x, y));
        assert_eq!(field.bar_height, 85);
    }
    let printer = Target::new(Dpl, 12, 800).unwrap();
    let near_edge = printer
        .place(
            Ean13,
            InkBox {
                x: 3,
                y: 1,
                ..ink(Normal)
            },
            3,
        )
        .unwrap();
    assert_eq!(near_edge.ink.left, 4);
    assert_eq!(near_edge.with_quiet.left, -29);
    assert!(printer
        .module(DataMatrix { rectangular: false }, 4, false)
        .is_err());
    assert_eq!(
        printer
            .module(DataMatrix { rectangular: false }, 4, true)
            .unwrap(),
        3
    );
}

#[test]
fn retail_guards_fit_inside_the_selected_ink_box() {
    for (lang, guard) in [(Zpl, 13), (Epl, 12), (Tspl, 12)] {
        let target = Target::new(lang, 8, 320).unwrap();
        for kind in [Ean8, Ean13, Upca] {
            let b = target.place(kind, ink(Rotated90), 3).unwrap();
            assert_eq!((b.x, b.y, b.bar_height), (97 + guard, 80, 80 - guard));
            assert!(target
                .place(
                    kind,
                    InkBox {
                        height: guard,
                        ..ink(Normal)
                    },
                    3
                )
                .is_err());
        }
    }
}

#[test]
fn explicit_modules_and_invalid_sizes_never_silently_change() {
    assert!(Target::new(Tspl, 0, 100).is_err());
    let printer = Target::new(Tspl, 12, 360).unwrap();
    assert_eq!(printer.module(Code39, 100, true).unwrap(), 10);
    assert!(printer.module(Code39, 100, false).is_err());
    assert!(printer
        .place(
            Code128,
            InkBox {
                width: u32::MAX,
                ..ink(Normal)
            },
            3
        )
        .is_err());
    assert_eq!(
        printer
            .place(
                Pdf417 {
                    security: 2,
                    columns: 3
                },
                ink(Rotated90),
                3
            )
            .unwrap()
            .angle,
        270
    );
}

#[test]
fn pdf417_uses_real_compaction_and_never_widens_a_fixed_template() {
    use labelize::barcodes::pdf417_encoding::text_layout;
    use labelize::PrintTemplate;
    let mixed = "aA".repeat(70);
    let straight = "A".repeat(140);
    assert!(text_layout(&mixed, 1, 2).is_err());
    let fits = text_layout(&straight, 1, 2).unwrap();
    assert_eq!(fits.correction_words, 8);
    assert_eq!(fits.columns, 1);
    assert_eq!(
        usize::from(fits.rows),
        fits.data_words + 1 + fits.correction_words
    );
    let automatic = text_layout(&mixed, 0, 2).unwrap();
    assert!(automatic.columns > 1 && automatic.rows <= 90);
    let tpl = PrintTemplate::load(
        Zpl,
        b"^XA\n^FXLabelize field pdf417^FS\n^FO68,24^BY4,3,1^B7N,12,2,1,,N^FH^FD{{value}}^FS\n^XZ",
    )
    .unwrap();
    let errors = tpl.fill(&[("value".into(), mixed)].into()).unwrap_err();
    assert!(errors.to_string().contains("PDF417"));
    assert!(tpl.fill(&[("value".into(), straight)].into()).is_ok());
    assert!(text_layout(&"9".repeat(2711), 0, 2).is_err());
}

#[test]
fn epl_media_round_trips_without_consuming_the_gap() {
    use labelize::job::{prepare_with_integrity, AnalysisTarget, JobOptions};
    use labelize::native::Media;
    for dpmm in [8, 12] {
        let t = Target::new(Epl, dpmm, 320).unwrap();
        let opts = JobOptions {
            dpmm,
            width_mm: 100.,
            height_mm: 60.,
            ..Default::default()
        };
        let job = |media| {
            let page = t.page(480, media).unwrap();
            let data = format!("{}LO10,10,30,5\r\n{}", page.start, page.end);
            prepare_with_integrity(data.as_bytes(), &opts, &AnalysisTarget::default()).unwrap()
        };
        let gap = job(Media::EplGap(24));
        assert_eq!(gap.prepared().pages()[0].geometry().size(), (480, 320));
        assert_eq!(gap.layout().summary.warnings, 0);
        let continuous = job(Media::EplContinuous);
        assert_eq!(
            continuous.prepared().pages()[0].geometry().size(),
            (480, 60 * dpmm as u32)
        );
        assert_eq!(continuous.layout().summary.warnings, 1);
        let printer = job(Media::Printer);
        assert_eq!(printer.layout().summary.warnings, 0);
        assert!(t.page(480, Media::EplGap(1)).is_err());
        assert!(t.page(480, Media::EplGap(241)).is_err());
    }
}

#[test]
fn binary_rows_keep_polarity_and_padding() {
    let rows = [0x0a, 0xff, 0x0d, 0x00];
    for (lang, start, payload) in [
        (Tspl, "BITMAP 0,0,2,2,0,", [0xf5, 0x7f, 0xf2, 0xff]),
        (Epl, "GW0,0,2,2,", [0xf5, 0x7f, 0xf2, 0xff]),
        (Cpcl, "CG 2 2 0 0 ", [0x0a, 0x80, 0x0d, 0x00]),
    ] {
        let target = Target::new(lang, 8, 2).unwrap();
        let field = target.bitmap(9, &rows).unwrap();
        assert_eq!(field, [start.as_bytes(), &payload, b"\r\n"].concat());
        assert!(target.bitmap(9, &rows[..3]).is_err());
    }
}

#[test]
fn commands_use_actual_geometry_and_never_interpolate_a_sample() {
    let t = Target::new(Cpcl, 8, 320).unwrap();
    let v = Ean13.encode("590123412345").unwrap();
    assert_eq!(v.caption, "5901234123457");
    assert!(Ean13.encode("5901234123451").is_err());
    let field = t.barcode(Ean13, ink(Normal), 3, false).unwrap();
    assert_eq!(field.head, "BARCODE EAN13 2 3 68 64 80 ");
    let t = Target::new(Zpl, 8, 320).unwrap();
    let field = t.barcode(Ean13, ink(Normal), 3, false).unwrap();
    assert_eq!(field.head, "^FO97,80^BY3,3,1^BEN,67,N,N^FH^FD");
    let pdf = Pdf417 {
        columns: 0,
        security: 2,
    };
    let v = pdf.encode("ABC").unwrap();
    assert!(matches!(
        v.resolved,
        Pdf417 {
            columns: 1..=30,
            ..
        }
    ));
}

#[test]
fn resident_fonts_use_verified_ids_native_cells_and_separator_widths() {
    for (lang, id, dpmm, advance, cell) in [
        (Epl, "1", 8, 10, 12),
        (Epl, "1", 12, 12, 20),
        (Tspl, "6", 12, 14, 19),
        (Cpcl, "0", 8, 8, 9),
        (Cpcl, "7", 12, 12, 24),
        (Dpl, "1", 12, 13, 19),
        (Dpl, "2", 8, 12, 18),
    ] {
        let t = Target::new(lang, dpmm, 480).unwrap();
        let font = t.font(id, false).unwrap();
        let e = font.measure("AB", cell, false).unwrap();
        assert_eq!((e.width, e.height, e.factor), (2 * advance, cell, 1));
        assert!(t.font("unsupported", false).is_err());
        assert!(t.font(id, true).is_err());
        assert!(font.measure("A\nB", cell, false).is_err());
    }
    let chinese = Target::new(Cpcl, 8, 480)
        .unwrap()
        .font("GBUNSG24.CPF", true)
        .unwrap();
    assert_eq!(chinese.measure("A保B温", 24, false).unwrap().width, 72);
}

#[test]
fn writer_and_binder_share_the_same_field_codec_and_byte_offsets() {
    use image::{GrayImage, Luma};
    use labelize::{native::Media, PrintTemplate, TemplateValues};

    for language in [Cpcl, Tspl, Epl, Dpl] {
        let t = Target::new(language, 8, 320).unwrap();
        let mut out = t.template(false).unwrap();
        let command = || t.barcode(Code128, ink(Normal), 2, false).unwrap();
        // A rejected field must leave neither an offset nor a command behind.
        assert!(out
            .push(1, "code128", command(), Some("{{bad}}"), "A\nB")
            .is_err());
        assert!(out
            .push(1, "code128", command(), Some("{{bad}}"), "中文")
            .is_err());
        assert!(out
            .push(1, "text", command(), Some("{{bad}}"), "A")
            .is_err());
        assert!(out
            .push(1, "code128", command(), Some("{{bad"), "A")
            .is_err());
        out.push(2, "code128", command(), None, "KEEP").unwrap();
        out.push(3, "code128", command(), Some("{{id}}"), "ABC")
            .unwrap();
        // Variable data after a binary graphic must not shift the fixed bytes.
        let mut image = GrayImage::from_pixel(480, 320, Luma([255]));
        image.put_pixel(9, 17, Luma([0]));
        let bytes = out.finish(Media::Printer, &image).unwrap();
        let template = PrintTemplate::load(language, &bytes).unwrap();
        assert_eq!(template.fields().len(), 1);
        let values = TemplateValues::from([("id".into(), "123".into())]);
        let filled = template.fill(&values).unwrap();
        assert!(!filled.windows(2).any(|pair| pair == b"{{"));
        assert!(filled.windows(4).any(|bytes| bytes == b"KEEP"));
        let job = labelize::job::prepare(
            &filled,
            &labelize::job::JobOptions {
                language: Some(language),
                width_mm: 60.,
                height_mm: 40.,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(job.pages().len(), 1);
        assert!(job.pages()[0].label().elements.len() >= 3, "{language:?}");
        let bad = TemplateValues::from([("id".into(), "A\nB".into())]);
        assert_eq!(template.validate(&bad).len(), 1);
    }
}

#[test]
fn writer_rejects_mixed_targets_and_unsafe_control_records() {
    use image::GrayImage;
    use labelize::native::Media;
    let t = Target::new(Cpcl, 8, 320).unwrap();
    let mut out = t.template(true).unwrap();
    assert!(Target::new(Epl, 8, 320).unwrap().template(true).is_err());
    assert!(Target::new(Dpl, 8, 320).unwrap().template(true).is_err());
    assert!(Target::new(Zpl, 8, 320).unwrap().template(false).is_err());
    let pdf = Pdf417 {
        columns: 3,
        security: 2,
    };
    for value in ["endpdf", "  ENDPDF   ", "ENDPDF\nPRINT"] {
        let cmd = t.barcode(pdf, ink(Normal), 2, false).unwrap();
        assert!(out
            .push(1, "pdf417", cmd, Some("{{value}}"), value)
            .is_err());
    }
    let cmd = Target::new(Cpcl, 12, 320)
        .unwrap()
        .barcode(Code128, ink(Normal), 2, false)
        .unwrap();
    assert!(out
        .push(1, "code128", cmd, Some("{{value}}"), "ABC")
        .is_err());
    assert!(out
        .finish(Media::Printer, &GrayImage::new(480, 320))
        .is_err());
}

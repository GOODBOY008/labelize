//! Contract tests for the opt-in, backend-aware job report.
use labelize::job::{
    prepare, prepare_with_report, AnalysisTarget, ElementKind, JobOptions, JobReportV2,
    MediaPolicy, Severity, Visibility,
};

fn fixed() -> JobOptions {
    JobOptions {
        width_mm: 60.,
        height_mm: 40.,
        media: MediaPolicy::Fixed,
        ..Default::default()
    }
}
fn report(data: &[u8]) -> JobReportV2 {
    prepare_with_report(data, &fixed(), &AnalysisTarget::default())
        .unwrap()
        .into_parts()
        .1
}
fn epl(command: &str) -> JobReportV2 {
    report(format!("N\nq480\nQ320,24\n{command}\nP1\n").as_bytes())
}
#[test]
fn paper_size_information_never_bypasses_other_warnings() {
    let data = b"N\nq640\nQ320,24\nLO10,10,80,24\nP1\nN\nQbad,0\nQ320,24\nLO10,10,80,24\nP1\n";
    let r = report(data);
    assert_eq!((r.summary.warnings, r.summary.info), (1, 2));
    assert_eq!(r.pages[0].findings[0].code, "media.size_difference");
    assert_eq!(r.pages[0].findings[0].severity, Severity::Info);
    let bad = &r.pages[1].findings[0];
    assert_eq!(bad.code, "media.invalid_ignored");
    assert_eq!(bad.declaration.as_deref(), Some("Qbad,0"));
    assert_eq!(bad.severity, Severity::Warning);
    assert_eq!(
        prepare(data, &fixed()).unwrap().pages()[0].diagnostics()[0].code,
        "media.clip_risk"
    );
}

#[test]
fn measured_text_and_barcode_loss_is_independent_of_media_and_other_ink() {
    for (xs, kind) in [
        ([20, 450, 520], ElementKind::Text),
        ([10, 440, 520], ElementKind::Barcode),
    ] {
        for (i, x) in xs.into_iter().enumerate() {
            let content = if kind == ElementKind::Text {
                format!("A{x},35,0,3,1,1,N,\"VISIBLE\"")
            } else {
                format!("B{x},30,0,1,2,2,50,N,\"A123\"")
            };
            let r = epl(&format!("LO10,10,80,24\n{content}"));
            assert_eq!(r.summary.warnings, usize::from(i != 0), "{r:?}");
            if i == 0 {
                continue;
            }
            let f = &r.pages[0].findings[0];
            assert_eq!((f.kind, f.element), (Some(kind), Some(2)));
            let visibility = if i == 1 {
                Visibility::Partial
            } else {
                Visibility::Outside
            };
            assert_eq!(f.visibility, Some(visibility));
            assert_eq!(f.clip_dots, Some([0, 0, 480, 320]));
            assert_eq!(
                r.summary.outside_barcodes,
                usize::from(i == 2 && kind == ElementKind::Barcode)
            );
            assert_eq!(
                r.summary.partial_barcodes,
                usize::from(i == 1 && kind == ElementKind::Barcode)
            );
        }
    }
}

#[test]
fn body_and_caption_are_distinct_and_rotations_use_final_coordinates() {
    let r = epl("B520,30,0,1,2,2,50,B,\"A123\"");
    assert_eq!(r.summary.outside_barcodes, 1);
    assert!(r.pages[0]
        .findings
        .iter()
        .any(|f| f.kind == Some(ElementKind::Caption)));
    for rot in 0..4 {
        let r = epl(&format!(
            "A900,900,{rot},3,1,1,N,\"ABC\"\nB900,900,{rot},1,2,2,50,N,\"A123\""
        ));
        assert_eq!(r.summary.outside_barcodes, 1, "rotation {rot}: {r:?}");
        assert!(r.pages[0].findings.iter().any(
            |d| d.kind == Some(ElementKind::Text) && d.visibility == Some(Visibility::Outside)
        ));
    }
}

#[test]
fn check_exact_dot_edges_and_skip_white_bitmap_padding() {
    assert_eq!(epl("LO400,0,80,24").summary.warnings, 0);
    let r = epl("LO401,0,80,24");
    assert_eq!(r.pages[0].findings[0].bounds_dots, Some([401, 0, 481, 24]));
    assert_eq!(r.pages[0].findings[0].visibility, Some(Visibility::Partial));
    let padded = report(b"N\nq640\nQ320,24\nGW479,5,1,1,\x7f\nP1\n");
    assert_eq!((padded.summary.warnings, padded.summary.info), (0, 1));
    let lost = report(b"N\nq640\nQ320,24\nGW479,5,1,1,\xbf\nP1\n");
    assert_eq!(lost.pages[0].findings[0].kind, Some(ElementKind::Bitmap));
    assert_eq!(
        lost.pages[0].findings[0].visibility,
        Some(Visibility::Outside)
    );
}

#[test]
fn a_late_missing_barcode_survives_the_detail_limit() {
    let r = epl(&format!(
        "{}B520,30,0,1,2,2,50,N,\"A123\"",
        "LO470,3,20,4\n".repeat(64)
    ));
    assert_eq!(
        (
            r.summary.warnings,
            r.summary.omitted,
            r.summary.outside_barcodes
        ),
        (65, 1, 1)
    );
    assert_eq!(r.pages[0].findings.len(), 64);
    assert!(r.pages[0]
        .findings
        .iter()
        .any(|d| d.element == Some(65) && d.kind == Some(ElementKind::Barcode)));
    let target = AnalysisTarget {
        detail_bytes: 1,
        ..Default::default()
    };
    let e = prepare_with_report(b"N\nQbad,24\nLO2,2,2,3\nP1\n", &fixed(), &target).unwrap_err();
    assert_eq!(e.code, "limit.exceeded");
}

#[test]
fn five_frontends_keep_page_order_and_source_dimensions() {
    let samples: &[&[u8]] = &[
        include_bytes!("../testdata/page-order/two_pages.epl"),
        include_bytes!("../testdata/page-order/two_pages.zpl"),
        include_bytes!("../testdata/page-order/two_pages.tspl"),
        include_bytes!("../testdata/page-order/two_pages.cpcl"),
        include_bytes!("../testdata/page-order/two_pages.dpl"),
    ];
    for data in samples {
        let a =
            prepare_with_report(data, &JobOptions::default(), &AnalysisTarget::default()).unwrap();
        assert_eq!(a.report().pages.len(), 2);
        for (i, (page, p)) in a
            .report()
            .pages
            .iter()
            .zip(a.prepared().pages())
            .enumerate()
        {
            assert_eq!(page.number, i + 1);
            assert_eq!(page.geometry, *p.geometry());
            assert_eq!(page.geometry.size(), (page.width, page.height));
            assert_eq!(page.copies, p.copies);
        }
    }
}

#[cfg(feature = "vector")]
#[test]
fn diagonal_clipping_respects_the_last_row_in_previews_and_prints() {
    for mode in [labelize::OutputMode::Raster, labelize::OutputMode::Vector] {
        for antialias in [false, true] {
            let target = AnalysisTarget {
                output: labelize::OutputOptions {
                    mode,
                    ..Default::default()
                },
                antialias,
                ..Default::default()
            };
            let check = |field: &str| {
                let data = format!("^XA^FO30,260{field}^FS^XZ");
                prepare_with_report(data.as_bytes(), &fixed(), &target)
                    .unwrap()
                    .report()
                    .summary
                    .warnings
            };
            // A 320-dot page ends at the outer edge of row 319.
            assert_eq!(check("^GD100,59,5,B,L"), 0);
            assert_eq!(check("^GD100,60,5,B,L"), if antialias { 0 } else { 1 });
            assert_eq!(check("^GD100,61,5,B,L"), 1);
            assert_eq!(check("^FR^GD100,60,5,B,L"), check("^GD100,60,5,B,L"));
        }
    }
}

#[cfg(feature = "vector")]
#[test]
fn vector_scaling_does_not_move_source_dots_or_change_diagnostics() {
    let target = AnalysisTarget {
        output: labelize::OutputOptions {
            mode: labelize::OutputMode::Vector,
            scale: 2.,
            all_pages: false,
        },
        ..Default::default()
    };
    let input = b"N\nq480\nQ320,24\nLO10,10,80,24\nB520,30,0,1,2,2,50,N,\"A123\"\nP1\n";
    let result = prepare_with_report(input, &fixed(), &target).unwrap();
    let p = &result.report().pages[0];
    assert_eq!((p.width, p.height), (960, 640));
    assert_eq!(p.findings, report(input).pages[0].findings);
    assert_eq!(p.summary.outside_barcodes, 1);
}

#[test]
fn preview_keeps_incomplete_last_page_and_strict_checks_reject_it() {
    let input = b"N\nq640\nQ320,24\nLO2,1,3,4\nP2,1\nN\nLO4,5,3,2\n";
    let mut opts = fixed();
    opts.framing = labelize::job::Framing::Preview;
    let preview = prepare_with_report(input, &opts, &AnalysisTarget::default()).unwrap();
    let r = preview.report();
    assert!(!r.complete);
    assert_eq!(r.pages.len(), 2);
    let d = &r.pages[1].findings[0];
    assert_eq!(d.code, "job.incomplete");
    assert_eq!(d.bytes, Some(input.len()..input.len()));
    assert_eq!(r.summary.affected_pages, 2);
    let e = prepare_with_report(input, &fixed(), &AnalysisTarget::default()).unwrap_err();
    assert_eq!((e.code, e.page), ("job.incomplete", Some(2)));
}

#[test]
fn inversion_and_compositing_follow_the_physical_page() {
    let inverted = report(b"SIZE 60 mm,40 mm\nDIRECTION 0\nCLS\nBAR 470,4,20,8\nPRINT 1,1\n");
    let loss = &inverted.pages[0].findings[0];
    assert_eq!(loss.visibility, Some(Visibility::Partial));
    assert_eq!(loss.bounds_dots, Some([-10, 308, 10, 316]));
    let uncertain = report(
        b"SIZE 80 mm,40 mm\nDIRECTION 1\nCLS\nBAR 50,4,20,8\nREVERSE 470,4,20,8\nPRINT 1,1\n",
    );
    assert_eq!(
        (uncertain.summary.info, uncertain.summary.unknown),
        (0, 1),
        "{uncertain:?}"
    );
    assert_eq!(uncertain.pages[0].findings[0].code, "media.clip_risk");
    let bottom = report(b"\x02L\rD11\rm\r1X1100000400595L020005\rE\r");
    assert_eq!(bottom.summary.partial, 1, "{bottom:?}");
    let rect = bottom.pages[0].findings[0].bounds_dots.unwrap();
    assert!(rect[1] > 260 && rect[3] <= 320, "{rect:?}");
}

#[test]
fn follow_checks_content_and_summary_counts_even_when_no_layout_examples_fit() {
    let data = b"N\nq480\nQ320,24\nLO401,0,80,24\nB520,30,0,1,2,2,50,N,\"A123\"\nP1\n";
    let a = prepare_with_report(
        data,
        &JobOptions::default(),
        &AnalysisTarget {
            detail_bytes: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let p = &a.report().pages[0];
    assert!(p.findings.is_empty());
    assert_eq!(
        (
            p.summary.affected_pages,
            p.summary.outside,
            p.summary.partial,
            p.summary.outside_barcodes,
            p.summary.warnings,
            p.summary.omitted
        ),
        (1, 1, 1, 1, 2, 2)
    );
    let declaration = b"N\nQbad,24\nLO2,2,2,3\nP1\n";
    let mut t = AnalysisTarget {
        detail_bytes: 640 + 7 * 6,
        ..Default::default()
    };
    assert!(prepare_with_report(declaration, &fixed(), &t).is_ok());
    t.detail_bytes -= 1;
    assert_eq!(
        prepare_with_report(declaration, &fixed(), &t)
            .unwrap_err()
            .code,
        "limit.exceeded"
    );
}

#[test]
fn missing_body_is_detected_even_if_other_ink_yields_the_same_png() {
    let inputs: [&[u8]; 2] = [
        b"N\nq480\nQ320,24\nLO10,10,80,24\nP1\n",
        b"N\nq480\nQ320,24\nLO10,10,80,24\nB520,30,0,1,2,2,50,N,\"ABC\"\nP1\n",
    ];
    let mut outputs = Vec::new();
    for (i, input) in inputs.into_iter().enumerate() {
        let job = prepare_with_report(input, &fixed(), &AnalysisTarget::default()).unwrap();
        assert_eq!(job.report().summary.outside_barcodes, i);
        let p = &job.prepared().pages()[0];
        let mut png = vec![];
        labelize::Renderer::new()
            .draw_label_as_png(p.label(), &mut png, p.geometry().drawer_options(false))
            .unwrap();
        outputs.push(png);
    }
    assert!(outputs[0] == outputs[1]);
}

#[test]
fn caption_only_loss_and_partial_frame_do_not_report_a_missing_barcode() {
    let r = epl("B10,270,0,1,2,2,50,B,\"A123\"");
    assert_eq!(r.summary.outside_barcodes, 0);
    assert_eq!(r.summary.partial_barcodes, 0);
    assert!(
        r.pages[0]
            .findings
            .iter()
            .any(|f| f.kind == Some(ElementKind::Caption)),
        "{r:?}"
    );
    let r = epl("X450,20,5,490,80");
    assert_eq!(r.summary.partial, 1, "{r:?}");
}

#[test]
fn a_bad_tail_rejects_all_pages_including_existing_warnings() {
    let pages =
        b"N\nq640\nQ320,24\nLO10,10,80,24\nP1\nN\nQbad,24\nB520,30,0,1,2,2,50,N,\"ABC\"\nP1\n";
    let r = report(pages);
    assert_eq!(r.pages[0].summary.info, 1);
    assert_eq!(r.pages[1].summary.outside_barcodes, 1);
    assert_eq!(
        r.pages[1].findings[0].declaration.as_deref(),
        Some("Qbad,24")
    );
    assert_eq!(r.summary.affected_pages, 2);
    let broken = [pages.as_slice(), b"N\nGW15,10,4,6,short"].concat();
    let err = prepare_with_report(&broken, &fixed(), &AnalysisTarget::default()).unwrap_err();
    assert_eq!((err.code, err.page), ("data.truncated", Some(3)));
}

#[test]
fn compatible_framing_only_certifies_languages_it_parses_strictly() {
    use labelize::job::Framing;
    let opts = JobOptions {
        framing: Framing::Compatible,
        ..fixed()
    };
    for data in [
        b"N\nq480\nQ320,24\nLO1,2,3,4\n".as_slice(),
        b"N\nq480\nQ320,24\nLO1,2,3,4\nP1\n",
        include_bytes!("../testdata/page-order/two_pages.tspl"),
        include_bytes!("../testdata/page-order/two_pages.cpcl"),
        include_bytes!("../testdata/page-order/two_pages.dpl"),
    ] {
        let analyzed = prepare_with_report(data, &opts, &AnalysisTarget::default()).unwrap();
        assert!(
            !analyzed.report().complete,
            "{:?}",
            analyzed.report().language
        );
    }
    let zpl = include_bytes!("../testdata/page-order/two_pages.zpl");
    assert!(
        prepare_with_report(zpl, &opts, &AnalysisTarget::default())
            .unwrap()
            .report()
            .complete
    );
}

#[test]
fn bitmap_paper_can_erase_but_a_white_inversion_mask_cannot() {
    let job = |mode| {
        report(
            &[
                format!("SIZE 60 mm,40 mm\nCLS\nBITMAP 479,5,1,1,{mode},").as_bytes(),
                b"\x7f\nPRINT 1\n",
            ]
            .concat(),
        )
    };
    let erase = job(0);
    let clipped = &erase.pages[0].findings[0];
    assert_eq!(clipped.kind, Some(ElementKind::Bitmap));
    assert_eq!(clipped.bounds_dots, Some([479, 5, 487, 6]));
    assert_eq!(clipped.visibility, Some(Visibility::Unknown));
    for mode in [1, 2] {
        assert_eq!(job(mode).summary.warnings, 0);
    }
    let no_ink = report(b"^XA^FO0,0^GB1,1,1^FS^FO478,318^FR^GC40,5,W^FS^XZ");
    assert_eq!(no_ink.summary.warnings, 0);
}

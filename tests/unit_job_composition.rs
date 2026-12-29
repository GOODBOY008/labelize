//! Quality checks must reason about actual dots, including white paint.
use labelize::{
    job::{
        prepare_with_quality, AnalysisTarget, CopyPolicy, JobOptions, MediaPolicy, QualityFinding,
        QualityReport,
    },
    Language, OutputMode,
};

const BAR: &str = "B60,60,0,1,2,4,40,N,\"ABC123\"";

fn report(program: &str, lang: Language, dpmm: i32, mode: OutputMode, scale: f64) -> QualityReport {
    let options = JobOptions {
        language: Some(lang),
        media: MediaPolicy::Fixed,
        width_mm: 100.,
        height_mm: 100.,
        dpmm,
        ..Default::default()
    };
    let mut target = AnalysisTarget::default();
    target.output.mode = mode;
    target.output.scale = scale;
    prepare_with_quality(program.as_bytes(), &options, &target, CopyPolicy::Declared)
        .unwrap()
        .into_parts()
        .1
}

fn modes() -> impl Iterator<Item = OutputMode> {
    [OutputMode::Raster, OutputMode::Vector]
        .into_iter()
        .filter(|m| cfg!(feature = "vector") || *m == OutputMode::Raster)
}

#[test]
fn recalled_barcodes_keep_their_definition_spans_on_each_copy() {
    let zpl = "^XA^DFR:ITEM.ZPL^FS^FO12,20^A0N,20,20^FN9^FS\
               ^FO60,60^BY2^BCN,40,N,N,N^FN1^FS^XZ\
               ^XA^FN1^FDABC123^FS^XFR:ITEM.ZPL^FS\
               ^FO80,60^GB30,40,30^FS^PQ2^XZ";
    let epl = "FS\"Item\"\nV00,10,N,\"SKU\"\nB60,60,0,1,2,4,40,N,V00\nFE\n\
               N\nB20,20,0,1,2,4,40,N,\"CLEARED\"\nN\n\
               FR\"Item\"\n?\nABC123\nLO80,60,30,40\nP2\n";
    for mode in modes() {
        for (lang, program, command) in [
            (Language::Zpl, zpl, "^BCN,40,N,N,N^FN1^FS"),
            (Language::Epl, epl, "B60,60,0,1,2,4,40,N,V00"),
        ] {
            let q = report(program, lang, 8, mode, 1.);
            assert_eq!(q.damaged_barcodes, 2, "{q:?}");
            assert_eq!(q.pages.len(), 2);
            for page in q.pages {
                let QualityFinding::BarcodeOccluded(impact) = &page.findings[0] else {
                    panic!("{page:?}");
                };
                assert_eq!(impact.element, 1);
                let bytes = impact
                    .bytes
                    .clone()
                    .unwrap_or_else(|| panic!("{lang:?}: {page:?}"));
                assert_eq!(&program[bytes], command);
            }
        }
    }
}

#[test]
fn three_distinct_outcomes_for_touching_quiet_zone_and_body() {
    for mode in modes() {
        for (x, expected) in [(282, 0), (281, 1), (262, 1), (240, 2)] {
            let q = report(
                &format!("N\n{BAR}\nLO{x},60,20,40\nP1\n"),
                Language::Epl,
                8,
                mode,
                1.,
            );
            assert_eq!(q.missing_barcodes, 0);
            assert_eq!(q.damaged_barcodes, usize::from(expected == 2), "{x}: {q:?}");
            assert_eq!(q.warnings, usize::from(expected != 0), "{x}: {q:?}");
            if expected == 1 {
                let [QualityFinding::QuietZoneIntrusion(e)] = &q.pages[0].findings[..] else {
                    panic!("{q:?}")
                };
                assert_eq!(e.bounds_dots, [60, 60, 262, 100]);
                assert_eq!(e.quiet_dots, [40, 60, 282, 100]);
                assert_eq!(e.changed_dots, (282 - x) * 40);
            }
        }
    }
}

#[test]
fn envelopes_erasure_and_unchanged_ink_do_not_imply_occlusion() {
    for mode in modes() {
        for commands in [
            format!("{BAR}\nX20,20,1,320,140"),
            format!("LO70,70,30,10\nLW70,70,30,10\n{BAR}"),
            format!("LW60,60,202,40\n{BAR}"),
            format!("{BAR}\nLO60,60,2,40"),
            format!("{BAR}\nLE60,60,202,40"),
            format!("{BAR}\n{BAR}"),
        ] {
            let q = report(&format!("N\n{commands}\nP1\n"), Language::Epl, 8, mode, 1.);
            assert_eq!(q.warnings, 0, "{commands} {q:?}");
        }
        for commands in [
            format!("LO70,70,30,10\n{BAR}"),
            format!("{BAR}\nLO70,70,30,10"),
            format!("{BAR}\nLW70,70,30,10"),
            format!("{BAR}\nLE70,70,30,10"),
            format!("{BAR}\nA70,70,0,2,1,1,N,\"INK\""),
            format!("{BAR}\nLW60,60,202,40"),
        ] {
            let q = report(
                &format!("N\n{commands}\nP2,2\n"),
                Language::Epl,
                8,
                mode,
                1.,
            );
            assert_eq!(q.damaged_barcodes, 4, "{commands} {q:?}");
            assert_eq!(q.missing_barcodes, 0);
            assert!(q
                .pages
                .iter()
                .all(|p| p.damaged_barcodes == 1 && p.checked_barcodes == 1));
        }
    }
}

#[test]
fn the_caption_and_symbol_have_independent_evidence() {
    for mode in modes() {
        let job = format!("N\n{}\nLW10,100,340,60\nP1\n", BAR.replace(",N,", ",B,"));
        let q = report(&job, Language::Epl, 8, mode, 1.);
        assert_eq!(q.damaged_barcodes, 0, "{q:?}");
        assert!(
            q.pages[0]
                .findings
                .iter()
                .any(|f| matches!(f, QualityFinding::CaptionOccluded(_))),
            "{q:?}"
        );
    }
}

#[test]
fn turns_mirroring_resolution_and_zoom_keep_print_dot_coordinates() {
    for mode in modes() {
        for dpmm in [8, 12] {
            for turn in 0..4 {
                let job =
                    format!("N\nB360,360,{turn},1,2,4,40,N,\"ABC123\"\nLO90,90,560,560\nP1\n");
                let q = report(&job, Language::Epl, dpmm, mode, 1.);
                assert_eq!(q.damaged_barcodes, 1, "{turn} {q:?}");
                let QualityFinding::BarcodeOccluded(f) = &q.pages[0].findings[0] else {
                    panic!("{q:?}")
                };
                let [l, t, r, b] = f.bounds_dots;
                assert_eq!(
                    (r - l, b - t),
                    if turn % 2 == 0 { (202, 40) } else { (40, 202) }
                );
                if mode == OutputMode::Vector {
                    assert_eq!(q, report(&job, Language::Epl, dpmm, mode, 2.));
                }
            }
            for direction in ["1", "0", "1,1", "0,1"] {
                let job=format!("SIZE 100 mm,100 mm\nDIRECTION {direction}\nCLS\nBARCODE 60,60,\"128\",40,0,0,2,4,\"ABC123\"\nBAR 80,60,30,40\nPRINT 1\n");
                let q = report(&job, Language::Tspl, dpmm, mode, 1.);
                assert_eq!(q.damaged_barcodes, 1, "{direction} {q:?}");
                let QualityFinding::BarcodeOccluded(f) = &q.pages[0].findings[0] else {
                    panic!("{q:?}")
                };
                let edge = i64::from(dpmm) * 100;
                let x = match direction {
                    "1" | "0,1" => 80,
                    _ => edge - 110,
                };
                let y = if direction.starts_with('0') {
                    edge - 100
                } else {
                    60
                };
                assert_eq!(
                    f.intersection_dots,
                    Some([x, y, x + 30, y + 40]),
                    "{direction} {q:?}"
                );
            }
        }
    }
}

#[test]
fn quiet_qr_pixels_and_full_page_blank_bitmap_do_not_count_as_damage() {
    for mode in modes() {
        let q = report(
            "N\nLO0,0,1,1\nb10,10,Q,m2s4eHiA,\"123\"\nP1\n",
            Language::Epl,
            8,
            mode,
            1.,
        );
        assert_eq!(q.damaged_barcodes, 0);
        assert!(
            matches!(&q.pages[0].findings[..],[QualityFinding::QuietZoneIntrusion(e)] if e.changed_dots==1)
        );
        let mut bytes = b"SIZE 100 mm,100 mm\nDIRECTION 1\nCLS\nBITMAP 0,0,100,800,0,".to_vec();
        bytes.extend([255; 80_000]);
        bytes.extend(b"\nBARCODE 60,60,\"128\",40,0,0,2,4,\"ABC123\"\nPRINT 1\n");
        let mut target = AnalysisTarget::default();
        target.output.mode = mode;
        let checked = prepare_with_quality(
            &bytes,
            &JobOptions::default(),
            &target,
            CopyPolicy::Declared,
        )
        .unwrap();
        assert_eq!(checked.quality().warnings, 0, "{:?}", checked.quality());
    }
}

#[test]
fn partial_paper_loss_is_high_risk_without_inventing_an_overlapping_element() {
    let input = "N\nB700,60,0,1,2,4,40,N,\"ABC123\"\nP1\n";
    let q = report(input, Language::Epl, 8, OutputMode::Raster, 1.);
    assert_eq!(
        (q.damaged_barcodes, q.missing_barcodes, q.warnings),
        (1, 0, 1)
    );
    assert!(q.pages[0].findings.is_empty());
}

#[test]
fn evidence_budget_includes_damage_and_rejects_the_entire_job() {
    let job = format!("N\nLO0,0,1,1\nP1\nN\n{BAR}\nLO220,60,50,40\nP1\n");
    for (max, bytes, ok) in [(2, 1024, true), (2, 1023, false), (1, 1024, false)] {
        let target = AnalysisTarget {
            max_details: max,
            detail_bytes: bytes,
            ..Default::default()
        };
        let result = prepare_with_quality(
            job.as_bytes(),
            &JobOptions::default(),
            &target,
            CopyPolicy::Declared,
        );
        if ok {
            assert_eq!(result.unwrap().quality().pages[1].findings.len(), 2);
        } else {
            let e = result.unwrap_err();
            assert_eq!((e.error.code, e.error.page), ("limit.exceeded", Some(2)))
        }
    }
}

#[test]
fn a_mixed_batch_never_approves_off_sheet_or_silently_truncated_details() {
    let mut jobs = String::from("N\nLO2,2,10,10\nP1\nN\n");
    let settings = JobOptions {
        language: Some(Language::Epl),
        height_mm: 300.,
        ..Default::default()
    };
    for i in 0..65 {
        jobs += &format!(
            "B60,{},0,1,2,4,20,N,\"ABC123\"\nLO75,{},16,20\n",
            30 * i,
            30 * i
        );
        if i >= 63 {
            let result = prepare_with_quality(
                format!("{jobs}P1\n").as_bytes(),
                &settings,
                &AnalysisTarget::default(),
                CopyPolicy::Declared,
            );
            if i == 63 {
                let q = result.unwrap().into_parts().1;
                assert_eq!(q.damaged_barcodes, 64);
                assert_eq!(q.pages[1].findings.len(), 64);
                assert_eq!(q.pages[1].quiet_zones_checked, 64);
            } else {
                let e = result.unwrap_err();
                assert_eq!((e.error.code, e.error.page), ("limit.exceeded", Some(2)));
            }
        }
    }
}

#[test]
fn a_retail_caption_in_the_guard_band_belongs_to_its_own_symbol() {
    for mode in modes() {
        for (name, data) in [
            ("BE", "400638133393"),
            ("BU", "01234567890"),
            ("B8", "1234567"),
            ("B9", "2300000451"),
        ] {
            for orientation in ["N", "R", "I", "B"] {
                let job=format!("^XA^FO10,10^GB760,760,2^FS^BY3^FO140,140^{name}{orientation},80,Y,N^FD{data}^FS^XZ");
                let q = report(&job, Language::Zpl, 8, mode, 1.);
                assert_eq!(q.warnings, 0, "{job} {mode:?} {q:?}");
            }
        }
        // Only the dark guard extends below the eighty data rows here.
        let job = "^XA^BY3^FO140,140^BEN,80,Y,N^FD400638133393^FS^FO140,220^GB3,6,3,W^FS^XZ";
        let q = report(job, Language::Zpl, 8, mode, 1.);
        assert_eq!(q.damaged_barcodes, 1, "{mode:?} {q:?}");
        assert!(q.pages[0].findings.iter().any(
            |f| matches!(f,QualityFinding::BarcodeOccluded(b) if b.affected_dots==[140,220,143,226])
        ));
    }
}

#[test]
fn caption_inversion_is_applied_at_print_time_in_both_orders() {
    let code = "BARCODE 60,60,\"128\",40,1,0,2,4,\"ABC123\"";
    let inverse = "REVERSE 90,100,80,40";
    for mode in modes() {
        let mut evidence = Vec::new();
        for commands in [format!("{inverse}\n{code}"), format!("{code}\n{inverse}")] {
            let input = format!("SIZE 100 mm,100 mm\nDIRECTION 1\nCLS\n{commands}\nPRINT 1\n");
            let q = report(&input, Language::Tspl, 8, mode, 1.);
            assert_eq!(q.damaged_barcodes, 0);
            let [QualityFinding::CaptionOccluded(c)] = &q.pages[0].findings[..] else {
                panic!("{mode:?} {commands} {q:?}")
            };
            evidence.push((c.affected_dots, c.changed_dots));
        }
        assert_eq!(evidence[0], evidence[1]);
    }
}

#[test]
fn reverse_text_backing_can_obscure_bars_without_a_single_glyph() {
    for mode in modes() {
        let input = format!("N\n{BAR}\nA70,70,0,2,1,1,R,\"   \"\nP1\n");
        let q = report(&input, Language::Epl, 8, mode, 1.);
        assert_eq!(q.damaged_barcodes, 1, "{q:?}");
        let clean = input.replace(",R,", ",N,");
        assert_eq!(report(&clean, Language::Epl, 8, mode, 1.).warnings, 0);
    }
}

#[test]
fn caption_ink_tracks_the_actual_panel_behind_a_reverse_field() {
    for mode in modes() {
        for (panel, erase) in [
            ("^FO40,40^GB500,200,200^FS", "B"),
            ("", "W"),
            ("^FO40,100^GB500,140,140^FS", "B"),
        ] {
            let source = format!("^XA{panel}^BY2^FO60,60^FR^BCN,40,Y,N^FDABC123^FS");
            let clean = report(&format!("{source}^XZ"), Language::Zpl, 8, mode, 1.);
            assert_eq!(clean.warnings, 0, "{mode:?} {source} {clean:?}");
            let same = if erase == "B" { "W" } else { "B" };
            let redraw = |color| {
                report(
                    &format!("{source}^FO40,100^GB500,140,140,{color}^FS^XZ"),
                    Language::Zpl,
                    8,
                    mode,
                    1.,
                )
            };
            let erased = redraw(erase);
            assert_eq!(erased.damaged_barcodes, 0);
            assert!(
                matches!(&erased.pages[0].findings[..],[QualityFinding::CaptionOccluded(f)] if f.changed_dots>0),
                "{mode:?} {source} {erased:?}"
            );
            // No change to the actual letter strokes on a nonintersecting frame.
            let frame = report(
                &format!("{source}^FO40,100^GB500,140,1,{same}^FS^XZ"),
                Language::Zpl,
                8,
                mode,
                1.,
            );
            assert_eq!(frame.warnings, 0, "{frame:?}");
        }
    }
}

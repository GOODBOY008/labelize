use labelize::job::{
    prepare, prepare_with_integrity, prepare_with_report, AnalysisTarget, Framing, JobOptions,
    MediaPolicy,
};
use labelize::Language;

const TEXT: &str = "^FO60,220^A0N,42,42^FDVisible text^FS";
const VALUE: &str = "344566700123456789012345678901234567890123456789";
const BAD: &str = "^B7N,5,2,3,3,Y";
const AUTO: &str = "^B7N,5,2,,,Y";
fn batch(extra: &str) -> Vec<u8> {
    format!("^XA^BY2,3,84{TEXT}^XZ^XA^BY2,3,84^FO30,30{BAD}^FD{VALUE}^FS{extra}^PQ2^XZ^XA^BY2,3,84^FO30,30{AUTO}^FD{VALUE}^FS{TEXT}^XZ").into_bytes()
}
fn fixed() -> JobOptions {
    JobOptions {
        width_mm: 60.,
        height_mm: 40.,
        media: MediaPolicy::Fixed,
        ..Default::default()
    }
}

#[test]
fn blank_copies_fail_before_any_output_is_exposed() {
    let input = batch("");
    assert_eq!(input.len(), 273);
    for framing in [Framing::Preview, Framing::Complete, Framing::Compatible] {
        let error = prepare_with_integrity(
            &input,
            &JobOptions { framing, ..fixed() },
            &AnalysisTarget::default(),
        )
        .unwrap_err();
        assert_eq!(
            (error.error.code, error.error.page, error.error.bytes),
            ("job.page_loss", Some(2), Some(72..140))
        );
        let c = error.context;
        assert!(c.input_complete);
        assert_eq!(c.expected_pages, Some(4));
        assert_eq!(c.source_format, Some(2));
        assert_eq!(c.format_bytes, Some(52..147));
        assert_eq!(c.missing_pages, [2, 3]);
        assert_eq!(c.affected_copies, [1, 2]);
        assert_eq!(c.reason, Some("barcode.capacity"));
        assert_eq!(c.symbology, Some("pdf417"));
    }
}

#[test]
fn an_element_is_not_proof_of_visible_ink() {
    for other in [
        "^FO0,0^A0N,40,40^FD    ^FS",
        "^FO600,20^GB10,10,5^FS",
        "^FO12,12^GB40,40,40,W^FS",
    ] {
        let e = prepare_with_integrity(&batch(other), &fixed(), &AnalysisTarget::default())
            .unwrap_err();
        assert_eq!(e.error.code, "job.page_loss", "{other}");
    }
}

fn check_reviewable(target: AnalysisTarget) {
    let data = batch(TEXT);
    let options = fixed();
    assert_eq!(prepare(&data, &options).unwrap_err().code, "job.invalid");
    assert_eq!(
        prepare_with_report(&data, &options, &target)
            .unwrap_err()
            .code,
        "job.invalid"
    );
    let job = prepare_with_integrity(&data, &options, &target).unwrap();
    let facts = job.report();
    assert_eq!(
        (facts.version, facts.expected_pages, facts.actual_pages),
        (3, 4, 4)
    );
    assert!(facts.input_complete && facts.details_complete);
    assert_eq!(
        (
            facts.capacity_fields,
            facts.capacity_barcodes,
            facts.outside_barcodes,
            facts.missing_barcodes
        ),
        (1, 2, 0, 2)
    );
    assert_eq!(job.layout().summary.omitted, 0);
    assert_eq!(job.layout().version, 2);
    for (i, (expected, format, copy, copies)) in
        [(1, 1, 1, 1), (2, 2, 1, 2), (3, 2, 2, 2), (4, 3, 1, 1)]
            .into_iter()
            .enumerate()
    {
        let p = &facts.pages[i];
        assert_eq!(
            (p.expected_page, p.actual_page, p.format, p.copy, p.copies),
            (expected, expected, format, copy, copies)
        );
        if format == 2 {
            assert_eq!(p.missing_barcodes, 1);
            assert_eq!(p.remaining_ink, Some(true));
            assert_eq!(p.omissions[0].bytes, 72..140);
            assert_eq!(p.omissions[0].reason, "barcode.capacity");
        } else {
            assert_eq!(p.remaining_ink, None);
            assert!(p.omissions.is_empty());
        }
    }
    let good = String::from_utf8(data).unwrap().replace(BAD, AUTO);
    let corrected = prepare_with_integrity(good.as_bytes(), &options, &target).unwrap();
    assert_eq!(corrected.report().missing_barcodes, 0);
    assert_eq!(corrected.prepared().pages().len(), 4);
}
#[test]
fn a_single_field_can_affect_several_copies() {
    check_reviewable(AnalysisTarget::default());
    #[cfg(feature = "vector")]
    for pdf in [false, true] {
        check_reviewable(AnalysisTarget {
            output: labelize::OutputOptions {
                mode: labelize::OutputMode::Vector,
                scale: if pdf { 1. } else { 2. },
                ..Default::default()
            },
            pdf,
            ..Default::default()
        });
    }
}

#[test]
fn mixed_reasons_are_disjoint_and_never_claim_all_content_fits() {
    let off = "^FO620,20^BCN,76,N,N,N^FDABC^FS";
    let bad = format!("{BAD}^FD{VALUE}^FS");
    let data = format!("^XA^PW640^LL320{bad}{TEXT}{off}{bad}^PQ2^XZ");
    let checked =
        prepare_with_integrity(data.as_bytes(), &fixed(), &AnalysisTarget::default()).unwrap();
    let facts = checked.report();
    assert_eq!(
        (
            facts.capacity_fields,
            facts.capacity_barcodes,
            facts.outside_barcodes,
            facts.missing_barcodes
        ),
        (2, 4, 2, 6)
    );
    assert_eq!(checked.layout().summary.outside_barcodes, 2);
    for page in &facts.pages {
        assert_eq!(page.omissions.len(), 2);
        assert_ne!(page.omissions[0].bytes, page.omissions[1].bytes);
    }
    let data = format!("^XA^PW640^LL320{bad}{TEXT}^XZ");
    let checked =
        prepare_with_integrity(data.as_bytes(), &fixed(), &AnalysisTarget::default()).unwrap();
    assert_eq!(checked.layout().summary.info, 0);
}

#[test]
fn substitution_recall_and_sequence_keep_their_source_and_copy_identity() {
    let declaration = "^B7N,5,1,3,3,N^FN7^FS";
    let source = format!("^XA^DFR:ITEM.ZPL^FS^FO20,20{declaration}{TEXT}^XZ");
    let good = "^XA^XFR:ITEM.ZPL^FN7^FDAB^FS^XZ";
    let bad = format!("^XA^XFR:ITEM.ZPL^FN7^FD{VALUE}^FS^XZ");
    let all = format!("{source}{good}{bad}{bad}");
    let job = prepare_with_integrity(all.as_bytes(), &fixed(), &AnalysisTarget::default()).unwrap();
    let r = job.report();
    assert_eq!((r.capacity_fields, r.capacity_barcodes), (1, 2));
    assert!(r.pages[0].omissions.is_empty());
    assert_ne!(r.pages[1].source_bytes, r.pages[2].source_bytes);
    assert_eq!(&all[r.pages[1].omissions[0].bytes.clone()], declaration);
    let sequence = format!("^XA^B7N,5,1,3,3,N^SN1,123456789,N^FS{TEXT}^PQ4,0,2^XZ");
    let checked =
        prepare_with_integrity(sequence.as_bytes(), &fixed(), &AnalysisTarget::default()).unwrap();
    assert_eq!(
        checked
            .report()
            .pages
            .iter()
            .map(|p| p.missing_barcodes)
            .collect::<Vec<_>>(),
        [0, 0, 1, 1]
    );
}

#[test]
fn input_boundaries_and_invalid_values_take_priority_over_review() {
    let mut input = batch(TEXT);
    let opened = input.len();
    input.extend_from_slice(b"^XA^FDunfinished^FS");
    let e = prepare_with_integrity(&input, &fixed(), &AnalysisTarget::default()).unwrap_err();
    assert_eq!(e.error.code, "job.incomplete");
    assert_eq!(e.error.page, Some(5));
    assert_eq!(e.error.bytes, Some(input.len()..input.len()));
    assert!(!e.context.input_complete);
    assert_eq!(e.context.expected_terminator.as_deref(), Some("^XZ"));
    assert_eq!(e.context.format_start, Some(opened));
    assert_eq!(e.context.source_format, Some(4));
    let data = format!("^XA{TEXT}{BAD}^FD^FS^XZ");
    let error =
        prepare_with_integrity(data.as_bytes(), &fixed(), &AnalysisTarget::default()).unwrap_err();
    assert_eq!(error.error.code, "job.invalid");
    assert_ne!(error.context.reason, Some("barcode.capacity"));
}

#[test]
fn missing_barcodes_have_priority_and_excess_mandatory_evidence_fails() {
    let outside = "^FO620,20^BCN,76,N,N,N^FDABC^FS";
    let bad = format!("{BAD}^FD{VALUE}^FS");
    let other = "^FO600,20^GB20,20,5^FS".repeat(64);
    let data = format!("^XA{TEXT}{other}{outside}{outside}{bad}^XZ");
    let job =
        prepare_with_integrity(data.as_bytes(), &fixed(), &AnalysisTarget::default()).unwrap();
    assert_eq!(job.report().missing_barcodes, 3);
    assert!(!job.report().details_complete);
    assert_eq!(job.layout().pages[0].findings.len(), 63);
    assert_eq!(job.layout().summary.omitted, 3);
    assert_eq!(job.layout().summary.outside_barcodes, 2);
    for data in [
        format!("^XA{TEXT}{}^XZ", bad.repeat(65)),
        format!("^XA{TEXT}{}^XZ", outside.repeat(65)),
    ] {
        let e = prepare_with_integrity(data.as_bytes(), &fixed(), &AnalysisTarget::default())
            .unwrap_err();
        assert_eq!(e.error.code, "limit.exceeded");
    }
    let e = prepare_with_integrity(
        &batch(TEXT),
        &fixed(),
        &AnalysisTarget {
            detail_bytes: 256,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert_eq!(e.error.code, "limit.exceeded");
}

#[test]
fn explicit_blank_and_discarded_formats_do_not_claim_missing_pages() {
    for (language, data) in [
        (
            Language::Tspl,
            b"CLS\nBAR 0,0,4,4\nCLS\nPRINT 1\nBAR 1,1,3,3\nPRINT 1\n".as_slice(),
        ),
        (Language::Epl, b"N\nLO1,1,3,3\nN\nP1\nLO1,1,3,3\nP1\n"),
        (
            Language::Dpl,
            b"\x02L\rD11\rE\r\x02L\r1X1100000400005L020005\rE\r",
        ),
        (
            Language::Cpcl,
            b"! 0 203 203 40 1\nABORT\n! 0 203 203 40 1\nLINE 0 0 3 3 1\nPRINT\n",
        ),
        (
            Language::Zpl,
            b"^XA^DFR:NAME.ZPL^FS^FO5,6^FDhi^FS^XZ^XA^XZ^XA^FDx^FS^XZ",
        ),
    ] {
        let job = prepare_with_integrity(
            data,
            &JobOptions {
                language: Some(language),
                ..fixed()
            },
            &AnalysisTarget::default(),
        )
        .unwrap();
        assert_eq!(
            (
                job.report().expected_pages,
                job.report().actual_pages,
                job.report().missing_barcodes
            ),
            (1, 1, 0)
        );
    }
}

#[cfg(feature = "vector")]
#[test]
fn multi_page_vector_pdf_uses_a_per_page_ink_proof() {
    check_reviewable(AnalysisTarget {
        output: labelize::OutputOptions {
            mode: labelize::OutputMode::Vector,
            scale: 1.,
            all_pages: true,
        },
        pdf: true,
        ..Default::default()
    });
}

#[test]
fn retained_static_evidence_tracks_the_bitmap_until_cleared() {
    let loss = format!("{BAD}^FD{VALUE}^FS");
    let rect = "^FO2,2^GB40,40,40^FS";
    // An earlier variable field changes the slot of every retained field.
    let start = format!("^XA^MCN^FO1,1^FVVARIABLE^FS{loss}{rect}^XZ");
    let retained = format!("{start}^XA{TEXT}^PQ2^XZ^XA^MCY{TEXT}^XZ");
    let job =
        prepare_with_integrity(retained.as_bytes(), &fixed(), &AnalysisTarget::default()).unwrap();
    let r = job.report();
    assert_eq!((r.capacity_fields, r.capacity_barcodes), (1, 3));
    assert_eq!(
        r.pages
            .iter()
            .map(|p| p.missing_barcodes)
            .collect::<Vec<_>>(),
        [1, 1, 1, 0]
    );
    assert_eq!(&retained[r.pages[2].omissions[0].bytes.clone()], loss);
    let erased = format!("{start}^XA^FO2,2^GB40,40,40,W^FS^XZ");
    let err = prepare_with_integrity(erased.as_bytes(), &fixed(), &AnalysisTarget::default())
        .unwrap_err();
    assert_eq!(err.error.code, "job.page_loss");
    assert_eq!(err.context.missing_pages, [2]);
    assert_eq!(&erased[err.error.bytes.unwrap()], loss);
    let saved = format!("{start}^XA^ISR:SAVED.GRF,N^FS^XZ^XA^MCY^ILR:SAVED.GRF^FS^XZ");
    let job =
        prepare_with_integrity(saved.as_bytes(), &fixed(), &AnalysisTarget::default()).unwrap();
    assert_eq!(job.report().capacity_barcodes, 2);
    let variable = format!("^XA^MCN{BAD}^FV{VALUE}^FS{rect}^XZ^XA{TEXT}^XZ");
    let job =
        prepare_with_integrity(variable.as_bytes(), &fixed(), &AnalysisTarget::default()).unwrap();
    assert_eq!(job.report().capacity_barcodes, 1);
    assert_eq!(job.report().pages[1].missing_barcodes, 0);
}

#[test]
fn a_dropped_field_is_not_an_empty_buffer_or_a_safe_partial_delivery() {
    const FIRST: &str = "! 0 200 200 320 1\r\nTEXT 0 0 20 24 A\r\nPRINT\r\n";
    const BAD_CODE: &str = "BARCODE 128 2 5 60 30 80 ABC123";
    let opts = JobOptions {
        language: Some(Language::Cpcl),
        ..fixed()
    };
    for other in ["", "TEXT 0 0 20 24 B\r\n"] {
        let middle = format!("! 0 200 200 320 1\r\n{other}");
        let raw = format!("{FIRST}{middle}{BAD_CODE}\r\nPRINT\r\n{FIRST}");
        let bytes = raw.as_bytes();
        // Keep device-compatible rendering independent from strict jobs.
        assert_eq!(
            Language::Cpcl.parse(bytes, 8).unwrap().len(),
            if other.is_empty() { 2 } else { 3 }
        );
        let start = FIRST.len() + middle.len();
        let v3 = prepare_with_integrity(bytes, &opts, &AnalysisTarget::default()).unwrap_err();
        assert_eq!(v3.context.source_format, Some(2));
        for e in [
            prepare(bytes, &opts).err().unwrap(),
            prepare_with_report(bytes, &opts, &AnalysisTarget::default())
                .err()
                .unwrap(),
            v3.error,
        ] {
            assert_eq!(
                (e.code, e.page, e.bytes),
                ("job.invalid", Some(2), Some(start..start + BAD_CODE.len()))
            );
            assert!(!e.source.to_string().contains("ABC123"));
        }
        let valid = raw.replace("2 5 60", "2 3 60");
        assert_eq!(
            prepare_with_integrity(valid.as_bytes(), &opts, &AnalysisTarget::default())
                .unwrap()
                .prepared()
                .pages()
                .len(),
            3
        );
    }
}

#[test]
fn omitting_a_barcode_is_deferred_until_the_buffer_is_printed() {
    for (lang, input) in [
        (Language::Cpcl, "! 0 200 200 320 1\nVB 128 1 7 30 0 0 X\nABORT\n! 0 200 200 320 1\nTEXT 0 0 20 24 A\nPRINT\n"),
        (Language::Cpcl, "! 0 200 200 320 1\nB 128 1 0 0 0 0 X\nPERSIST OFF\nTEXT 0 0 20 24 A\nPRINT\n"),
        (Language::Epl, "N\nB1,1,0,1,2,2,50,N,V01\nN\nLO1,1,10,10\nP1\n"),
        (Language::Tspl, "CLS\nDMATRIX 10,10,40,40,\"\"\nCLS\nBAR 1,1,10,10\nPRINT 1,1\n"),
    ] {
        let opts = JobOptions {language:Some(lang),..fixed()};
        assert_eq!(prepare_with_integrity(input.as_bytes(), &opts,&AnalysisTarget::default()).unwrap().prepared().pages().len(),1);
    }
    for (lang, input) in [
        (
            Language::Cpcl,
            "! 0 200 200 320 1\nB 128 1 0 0 0 0 X\nPRINT\n",
        ),
        (
            Language::Cpcl,
            "! 0 200 200 320 1\nB QR 0 0 M 2 U 0\nMA,ABC\nENDQR\nPRINT\n",
        ),
        (
            Language::Cpcl,
            "! 0 200 200 320 1\nB AZTEC 0 0\nENDAZTEC\nEND\n",
        ),
        (Language::Epl, "N\nB1,1,0,1,2,2,50,N,V01\nP1\n"),
        (Language::Tspl, "CLS\nDMATRIX 10,10,40,40,\"\"\nPRINT 1,1\n"),
        (Language::Dpl, "\x02L\r1E1106000100010\rE\r"),
    ] {
        let opts = JobOptions {
            language: Some(lang),
            ..fixed()
        };
        let err = prepare_with_integrity(input.as_bytes(), &opts, &AnalysisTarget::default())
            .unwrap_err();
        assert_eq!(err.error.code, "job.invalid", "{lang:?} {err:?}");
        assert_eq!(err.error.page, Some(1));
        assert!(err.error.bytes.unwrap().start > 0);
    }
}

#[test]
fn discarded_buffers_do_not_taint_a_later_job_in_file_modes() {
    let prefix = b"\x02L\r1E1106000100010\r\x02Q\r";
    let good = b"\x02L\rD11\rm\r1X1100000400005L020005\rE\r";
    let data = [prefix.as_slice(), good].concat();
    for framing in [Framing::Preview, Framing::Compatible] {
        let options = JobOptions {
            language: Some(Language::Dpl),
            framing,
            ..fixed()
        };
        let job = prepare(&data, &options).unwrap();
        assert_eq!(job.pages().len(), 1);
        assert_eq!(
            job.pages()[0].source_bytes(),
            Some(prefix.len()..data.len() - 1)
        );
    }
    assert_eq!(
        prepare_with_integrity(&data, &fixed(), &AnalysisTarget::default())
            .unwrap_err()
            .error
            .code,
        "job.incomplete"
    );

    let ts = b"DMATRIX 10,10,40,40,\"\"\nCLS\nBAR 1,1,10,10\nPRINT 1,1\n";
    let job = prepare(
        ts,
        &JobOptions {
            language: Some(Language::Tspl),
            ..fixed()
        },
    )
    .unwrap();
    assert_eq!(
        job.pages()[0].source_bytes().unwrap().start,
        ts.iter().position(|b| *b == b'\n').unwrap() + 1
    );
}

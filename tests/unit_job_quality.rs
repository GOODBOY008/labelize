use labelize::job::{
    prepare_with_integrity_and_copies, prepare_with_quality, AnalysisTarget, CopyPolicy,
    JobOptions, MediaPolicy,
};

fn fixed() -> JobOptions {
    JobOptions {
        media: MediaPolicy::Fixed,
        width_mm: 60.,
        height_mm: 40.,
        ..JobOptions::default()
    }
}

#[test]
fn quality_is_attached_to_physical_pages_and_does_not_replace_prior_reports() {
    let bytes = b"N\nq640\nQ320,24\nLO1,1,10,10\nP1\nN\nB520,30,0,1,2,2,50,N,\"ABC\"\nP2,2\n";
    let target = AnalysisTarget::default();
    let checked = prepare_with_quality(bytes, &fixed(), &target, CopyPolicy::Declared).unwrap();
    let legacy =
        prepare_with_integrity_and_copies(bytes, &fixed(), &target, CopyPolicy::Declared).unwrap();
    assert_eq!(checked.verified().layout(), legacy.layout());
    assert_eq!(checked.verified().report(), legacy.report());
    let (verified, review) = checked.into_parts();
    assert_eq!(verified.prepared().pages().len(), 5);
    assert_eq!(review.version, 1);
    assert_eq!(review.missing_barcodes, 4);
    assert_eq!(review.warnings, 4);
    assert_eq!(review.pages[0].layout_warnings, 0);
    assert_eq!(verified.layout().pages[0].summary.info, 1);
    for (index, page) in review.pages[1..].iter().enumerate() {
        assert_eq!(
            (page.page, page.format, page.copy, page.copies),
            (index + 2, 2, index + 1, 4)
        );
        assert_eq!(page.layout_warnings, 1);
        assert_eq!(page.omitted_barcodes, 0);
        assert_eq!(page.source_bytes, review.pages[1].source_bytes);
        assert!(bytes[page.source_bytes.clone()].ends_with(b"P2,2"));
    }
}

#[test]
fn a_capacity_loss_counts_once_per_copy_even_with_visible_text() {
    let bytes =
        b"^XA^FO10,10^B7N,5,2,3,3,Y^FD123456789012345^FS^FO10,100^A0N,42,42^FDText^FS^PQ2^XZ";
    let checked = prepare_with_quality(
        bytes,
        &fixed(),
        &AnalysisTarget::default(),
        CopyPolicy::Compatible,
    )
    .unwrap();
    assert_eq!(checked.quality().warnings, 2);
    assert_eq!(checked.quality().missing_barcodes, 2);
    for page in &checked.quality().pages {
        assert_eq!((page.layout_warnings, page.omitted_barcodes), (0, 1));
    }
}

#[test]
fn unreviewable_or_incomplete_jobs_never_produce_a_checked_prefix() {
    let policy = CopyPolicy::Compatible;
    let bytes = b"N\nLO1,1,8,8\nP1\nN\nLO499,20,10,10\nLO505,60,10,10\nP1\n";
    let target = AnalysisTarget {
        max_details: 1,
        ..Default::default()
    };
    let summary = prepare_with_integrity_and_copies(bytes, &fixed(), &target, policy).unwrap();
    assert_eq!(summary.layout().summary.omitted, 1);
    let error = prepare_with_quality(bytes, &fixed(), &target, policy).unwrap_err();
    assert_eq!(
        (error.error.page, error.error.code),
        (Some(2), "limit.exceeded")
    );
    assert_eq!(error.context.expected_pages, Some(2));
    let tail = prepare_with_quality(
        &bytes[..bytes.len() - 3],
        &fixed(),
        &AnalysisTarget::default(),
        policy,
    )
    .unwrap_err();
    assert_eq!(tail.error.code, "job.incomplete");
}

#[test]
fn epl_options_distinguish_presentation_from_payload_and_ignored_device_settings() {
    use labelize::job::QualityFinding;
    let target = AnalysisTarget::default();
    let review = |job: &[u8]| prepare_with_quality(job, &fixed(), &target, CopyPolicy::Declared);
    for (token, reason) in [
        ("D,vh3", "datamatrix.inverse"),
        ("Q,m1s4eHiA", "qr.model"),
        ("P,f0x2y4w300", "pdf417.print_box"),
        ("P,f1x2y4", "pdf417.center"),
    ] {
        let b = format!("b10,10,{token},\"123\"");
        let job = format!("N\r\nLO410,0,1,1\r\n   {b}\r\nP2\r\n");
        let checked = review(job.as_bytes()).unwrap();
        assert_eq!(checked.quality().warnings, 2, "{token}: {checked:?}");
        assert_eq!(checked.verified().layout().summary.warnings, 0);
        for p in &checked.quality().pages {
            let [QualityFinding::CommandApproximate {
                element: 2,
                bytes,
                reason: got,
            }] = &p.findings[..]
            else {
                panic!("{p:?}")
            };
            assert_eq!(*got, reason);
            assert_eq!(&job[bytes.clone()], b);
        }
    }
    for token in ["A,m", "A,fd4", "Q,iM", "Q,D01", "M,m6", "A,d999", "D,z1"] {
        let line = format!("b30,30,{token},\"123\"");
        let job = format!("N\nLO2,3,4,5\nP1\nN\n{line}\nP1\n");
        let e = review(job.as_bytes()).unwrap_err();
        assert_eq!(e.error.code, "job.invalid");
        assert_eq!(e.error.page, Some(2));
        assert_eq!(&job[e.error.bytes.unwrap()], line);
    }
    let job = b"N\nb8,8,D,v,\"1\"\nN\nS3\nb30,30,Q,m2s3eMiA,\"X\"\nP1\n";
    assert_eq!(review(job).unwrap().quality().warnings, 0);
    let data = b"\nb1,1,D,v,\"123\"\n";
    let mut job = format!("N\nGW0,0,{},1,", data.len()).into_bytes();
    job.extend_from_slice(data);
    job.extend_from_slice(b"\nP1\n");
    assert_eq!(review(&job).unwrap().quality().warnings, 0);
}

#[test]
fn approximation_details_share_the_job_budget_across_copies_and_layout() {
    for (bytes, slots, budget) in [
        (&b"N\nb10,10,D,v,\"123\"\nP2\n"[..], 2, 512),
        (&b"N\nLO501,20,10,10\nb10,10,D,v,\"123\"\nP1\n"[..], 1, 4096),
    ] {
        let target = AnalysisTarget {
            max_details: slots,
            detail_bytes: budget,
            ..Default::default()
        };
        let err = prepare_with_quality(bytes, &fixed(), &target, CopyPolicy::Declared).unwrap_err();
        assert_eq!(err.error.code, "limit.exceeded");
    }
}

#[test]
fn legacy_layout_consumers_keep_editing_and_never_hide_additional_findings() {
    use labelize::job::{prepare_with_layout_guard, Framing};
    let target = AnalysisTarget::default();
    let opts = JobOptions {
        framing: Framing::Preview,
        ..fixed()
    };
    let (_, layout) = prepare_with_layout_guard(b"N\nq384\nLO10,10,8,8\n", &opts, &target).unwrap();
    assert!(!layout.complete);
    assert!(layout.pages[0]
        .findings
        .iter()
        .any(|f| f.code == "job.incomplete"));
    for bytes in [
        &b"N\nb20,30,D,v,\"123\"\nP1\n"[..],
        b"N\nB60,60,0,1,2,4,40,N,\"ABC123\"\nLO80,60,20,40\nP1\n",
        b"N\nB60,60,0,1,2,4,40,N,\"ABC123\"\nLO80,60,20,40\n",
    ] {
        let e = prepare_with_layout_guard(bytes, &opts, &target).unwrap_err();
        assert_eq!(e.code, "job.invalid");
        assert_eq!(e.page, Some(1));
        assert!(e.bytes.is_some());
    }
}

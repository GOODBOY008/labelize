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

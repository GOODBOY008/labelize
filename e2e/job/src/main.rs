//! Standalone client with no CLI, HTTP, serde or runtime dependency.
use labelize::job::{
    prepare, prepare_with_integrity, prepare_with_report, AnalysisTarget, JobOptions, MediaPolicy,
    Source,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let job = prepare(
        b"N\nq384\nQ256,24\nLO16,16,80,24\nP1\n",
        &JobOptions::default(),
    )?;
    let proof = labelize::job::prepare_with_quality(
        b"N\nq384\nQ256,24\nLO16,16,80,24\nP2,2\n",
        &JobOptions::default(),
        &AnalysisTarget::default(),
        labelize::job::CopyPolicy::Declared,
    )?;
    assert_eq!(proof.quality().warnings, 0);
    assert_eq!(proof.quality().pages[3].copy, 4);
    assert_eq!(proof.verified().prepared().pages().len(), 4);
    let historical = include_bytes!("../../../testdata/quality/bytes/cpcl-legacy-mark.job");
    let quality = labelize::job::prepare_with_quality(
        historical,
        &JobOptions::default(),
        &AnalysisTarget::default(),
        labelize::job::CopyPolicy::Compatible,
    )?;
    assert_eq!(quality.quality().damaged_barcodes, 1);
    assert_eq!(quality.quality().missing_barcodes, 0);
    let labelize::job::QualityFinding::BarcodeOccluded(damage) =
        &quality.quality().pages[0].findings[0]
    else {
        panic!("Expected damage at the original coordinates");
    };
    assert_eq!(damage.intersection_dots, Some([336, 80, 382, 160]));
    assert!(damage.changed_dots > 0);
    let page = &job.pages()[0];
    let geometry = page.geometry();
    assert_eq!(geometry.size(), (384, 256));
    assert_eq!(geometry.width_source, Source::Declared);
    assert!(job.diagnostics().next().is_none());
    let png = labelize::render_label_with_output(
        page.label(),
        geometry.drawer_options(false),
        labelize::OutputOptions::default(),
        false,
    )?;
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    #[cfg(feature = "vector")]
    {
        let scene = labelize::LabelScene::new(page.label(), geometry.drawer_options(false))?;
        assert!(scene.to_pdf()?.starts_with(b"%PDF"));
    }
    // Inspect before exporting. The symbol is gone even though the page
    // still contains a rectangle and the paper declaration fits exactly.
    let opts = JobOptions {
        media: MediaPolicy::Fixed,
        width_mm: 60.,
        height_mm: 40.,
        ..Default::default()
    };
    let target = AnalysisTarget {
        #[cfg(feature = "vector")]
        output: labelize::OutputOptions {
            mode: labelize::OutputMode::Vector,
            scale: 2.,
            all_pages: false,
        },
        ..Default::default()
    };
    let checked = prepare_with_report(
        b"N\nq480\nQ320,24\nLO10,10,80,24\nB520,30,0,1,2,2,50,N,\"A123\"\nP1\n",
        &opts,
        &target,
    )?;
    let report = checked.report();
    assert!(report.complete);
    assert_eq!(report.summary.outside_barcodes, 1);
    assert_eq!(
        report.pages[0].width,
        if cfg!(feature = "vector") { 960 } else { 480 }
    );
    assert_eq!(report.pages[0].findings[0].code, "content.outside");
    assert_eq!(checked.prepared().pages()[0].geometry().size(), (480, 320));
    // A symbol that never reaches layout must not be certified as intact.
    let data =
        b"^XA^FO0,0^FDfirst^FS^XZ^XA^B7N,5,2,3,3,Y^FD123456789012345^FS^PQ2^XZ^XA^FDlast^FS^XZ";
    let error = prepare_with_report(data, &opts, &target)
        .err()
        .expect("missing PDF417");
    assert_eq!(error.code, "job.invalid");
    assert_eq!(error.page, Some(2));
    assert_eq!(
        &data[error.bytes.unwrap()],
        b"^B7N,5,2,3,3,Y^FD123456789012345^FS"
    );
    let loss = prepare_with_integrity(data, &opts, &target).unwrap_err();
    assert_eq!(loss.error.code, "job.page_loss");
    assert_eq!(loss.context.expected_pages, Some(4));
    assert_eq!(loss.context.missing_pages, [2, 3]);
    let visible = b"^XA^FO20,10^B7N,5,2,3,3,Y^FD123456789012345^FS^FO1,1^GB40,40,5^FS^PQ2^XZ";
    let reviewed = prepare_with_integrity(visible, &opts, &target)?;
    assert_eq!(reviewed.report().capacity_fields, 1);
    assert_eq!(reviewed.report().missing_barcodes, 2);
    assert_eq!(
        reviewed.report().pages[0].omissions[0].reason,
        "barcode.capacity"
    );
    assert_eq!(reviewed.layout().summary.outside_barcodes, 0);
    println!("{} x {} dots", geometry.width_dots, geometry.height_dots);
    Ok(())
}

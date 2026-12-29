//! Physical order is an independent oracle, not inferred from the output.
use labelize::job::{
    prepare_with_integrity, prepare_with_integrity_and_copies, AnalysisTarget, Batch, CopyPolicy,
    IntegrityError, JobOptions, VerifiedJob,
};
use labelize::Language::{self, *};

fn declared(lang: Language, data: &[u8], limit: usize) -> Result<VerifiedJob, IntegrityError> {
    let mut options = JobOptions {
        language: Some(lang),
        ..Default::default()
    };
    options.limits.pages = limit;
    prepare_with_integrity_and_copies(
        data,
        &options,
        &AnalysisTarget::default(),
        CopyPolicy::Declared,
    )
}

#[test]
fn repeated_formats_keep_order_geometry_source_and_shared_ink() {
    let cases: &[(Language, &[u8], &[u8])] = &[
        (
            Epl,
            b"N\r\nq384\r\nQ256,24\r\nLO10,10,30,15\r\nP2,3\r\n",
            b"N\nq640\nLO10,10,30,15\nP1\n",
        ),
        (
            Tspl,
            b"SIZE 60 mm,40 mm\nCLS\nBAR 4,4,12,12\nPRINT 2,3\n",
            b"CLS\nBAR 2,2,4,4\nPRINT 1,1\n",
        ),
        (
            Cpcl,
            b"! 0 203 203 240 6\r\nPAGE-WIDTH 384\r\nLINE 4 4 19 4 3\r\nPRINT\r\n",
            b"! 0 203 203 120 1\nTEXT 0 0 8 8 C\nPRINT\n",
        ),
        (
            Dpl,
            b"\x02L\rD11\rm\r1X1100000400005L020005\rQ0006\rE\r",
            b"\x02L\rm\r1X1100000100005L030003\rE\r",
        ),
        (
            Zpl,
            b"^XA^FO12,8^GB48,28,4^FS^PQ6^XZ",
            b"^XA^FO10,10^GB20,10,4^FS^XZ",
        ),
    ];
    for &(lang, a, b) in cases {
        let data = [a, b].concat();
        let basic = prepare_with_integrity(
            &data,
            &JobOptions {
                language: Some(lang),
                ..Default::default()
            },
            &AnalysisTarget::default(),
        )
        .unwrap();
        assert_eq!(
            basic.report().expected_pages,
            if lang == Zpl { 7 } else { 2 }
        );
        let job = declared(lang, &data, 7).unwrap();
        let pages = job.prepared().pages();
        assert_eq!(
            (
                job.report().expected_pages,
                job.report().actual_pages,
                pages.len()
            ),
            (7, 7, 7),
            "{lang:?}"
        );
        for (i, p) in pages.iter().enumerate() {
            assert_eq!(
                (p.number, p.format, p.copy, p.copies),
                if i < 6 {
                    (i + 1, 1, i + 1, 6)
                } else {
                    (7, 2, 1, 1)
                }
            );
            assert_eq!(
                p.source_bytes().unwrap(),
                job.report().pages[i].source_bytes
            );
            assert_eq!(p.copy, job.layout().pages[i].copy);
            assert!(p.diagnostics().iter().all(|d| d.page == p.number));
            if i < 6 {
                assert_eq!(p.source_bytes(), pages[0].source_bytes());
                assert_eq!(p.geometry(), pages[0].geometry());
                assert_eq!(
                    p.batch(),
                    if matches!(lang, Epl | Tspl) {
                        Batch {
                            sets: 2,
                            copies_per_set: 3,
                        }
                    } else {
                        Batch {
                            sets: 1,
                            copies_per_set: 6,
                        }
                    }
                );
                if lang != Zpl {
                    assert!(std::ptr::eq(p.label(), pages[0].label()));
                }
            } else {
                assert!(p.source_bytes().unwrap().start >= a.len());
                assert_eq!(
                    p.batch(),
                    Batch {
                        sets: 1,
                        copies_per_set: 1
                    }
                );
            }
        }
        let e = declared(lang, &data, 6).unwrap_err();
        assert_eq!(e.error.code, "limit.exceeded", "{lang:?}");
        assert_eq!(e.error.page, Some(7), "{lang:?}");
    }
}

#[test]
fn reject_excess_and_dynamic_copies_before_delivery() {
    for (lang, input) in [
        (Epl, "N\nLO1,1,8,8\nP65535,65535\n"),
        (Tspl, "CLS\nBAR 1,1,8,8\nPRINT 999999999,999999999\n"),
        (Cpcl, "! 0 200 200 320 1024\nTEXT 0 0 1 1 A\nPRINT\n"),
        (Dpl, "\x02L\rm\r1X1100000400005L020005\rQ9999\rE\r"),
    ] {
        let e = declared(lang, input.as_bytes(), 1000).unwrap_err();
        assert_eq!(e.error.code, "limit.exceeded", "{lang:?} {e:?}");
        assert_eq!(e.error.page, Some(1));
        assert!(e.error.bytes.is_some());
    }
    for (lang, input) in [
        (Epl, "N\nLO1,1,8,8\nP0\n"),
        (Tspl, "CLS\nBAR 1,1,8,8\nPRINT 1,bad\n"),
        (
            Tspl,
            "SET COUNTER @1 1\nCLS\nBAR 1,1,8,8\nPRINT 1,1\nCLS\nBAR 2,2,4,4\nPRINT 3,2\n",
        ),
        (Cpcl, "! 0 200 200 320 3\nTEXT 0 0 1 1 A\nCOUNT 1\nPRINT\n"),
        (Dpl, "\x02L\rm\r1X1100000400005L020005\r+01\rQ0002\rE\r"),
    ] {
        let e = declared(lang, input.as_bytes(), 1000).unwrap_err();
        assert_eq!(e.error.code, "job.invalid", "{lang:?} {e:?}");
        assert_eq!(
            e.error.page,
            Some(if input.starts_with("SET") { 2 } else { 1 })
        );
        assert!(e.error.bytes.is_some());
    }
}

#[test]
fn cancellation_and_data_that_looks_like_quantity_have_no_effect() {
    let epl = b"N\nGW1,1,1,4,P99\n\nP1\n";
    assert_eq!(declared(Epl, epl, 2).unwrap().report().expected_pages, 1);
    let cpcl=b"! 0 200 200 240 999\nTEXT 0 0 20 20 X\nABORT\n! 0 200 200 240 2\nTEXT 0 0 10 10 A\nPRINT\n";
    assert_eq!(declared(Cpcl, cpcl, 2).unwrap().report().expected_pages, 2);
    let dpl = b"\x02L\rQ9999\r1X1100000400005L020005\rX\r\x02L\rm\r1X1100000100005L030003\rE\r";
    assert_eq!(declared(Dpl, dpl, 2).unwrap().report().expected_pages, 1);
    let bad=b"! 0 200 200 240 3\nTEXT 0 0 10 10 A\nPRINT\n! 0 200 200 240 2\nB 128 2 5 60 30 80 ABC123\nPRINT\n";
    let failure = declared(Cpcl, bad, 5).unwrap_err();
    assert_eq!(failure.error.page, Some(4));
    assert_eq!(failure.context.source_format, Some(2));
}

use labelize::job::{prepare, Framing, JobLimits, JobOptions, MediaPolicy, Source};
use labelize::{parse_labels, Language};

fn options() -> JobOptions {
    JobOptions {
        width_mm: 60.,
        height_mm: 40.,
        ..Default::default()
    }
}

#[test]
fn epl_axis_provenance_distinguishes_a_repeated_declaration_from_inheritance() {
    let input = b"q384\nN\nLO4,4,20,10\nP1\nN\nQ256,24\nLO4,4,20,10\nP1\nq384\nLO4,4,20,10\nP1";
    let job = prepare(input, &options()).unwrap();
    let pages = job.pages();
    assert_eq!(job.language(), Language::Epl);
    assert_eq!(pages.len(), 3);
    let g = pages[0].geometry();
    assert_eq!(g.size(), (384, 320));
    assert_eq!(
        (g.width_source, g.height_source),
        (Source::Declared, Source::Fallback)
    );
    let g = pages[1].geometry();
    assert_eq!(g.size(), (384, 256));
    assert_eq!(
        (g.width_source, g.height_source),
        (Source::Inherited, Source::Declared)
    );
    let g = pages[2].geometry();
    assert_eq!(
        (g.width_source, g.height_source),
        (Source::Declared, Source::Inherited)
    );
    assert_eq!(pages[1].output_size(2.).unwrap(), (768, 512));
    let other = prepare(b"N\nLO4,4,20,10\nP1", &options()).unwrap();
    assert_eq!(other.pages()[0].geometry().size(), (480, 320));
}

#[test]
fn fixed_media_keeps_bad_declarations_visible_until_replaced() {
    let input = b"N\nq384\nQabc,24\nLO1,1,12,12\nP1\nN\nLO4,4,20,10\nP1\nQ256,24\nLO4,4,20,10\nP1";
    let error = prepare(input, &options()).unwrap_err();
    assert_eq!((error.code, error.page), ("media.invalid", Some(1)));
    assert_eq!(&input[error.bytes.unwrap()], b"Qabc,24");
    let fixed = JobOptions {
        media: MediaPolicy::Fixed,
        ..options()
    };
    let job = prepare(input, &fixed).unwrap();
    let warnings = job.diagnostics().collect::<Vec<_>>();
    assert_eq!(warnings.len(), 2);
    for (n, diag) in warnings.into_iter().enumerate() {
        assert_eq!((diag.page, diag.code), (n + 1, "media.invalid_ignored"));
        assert_eq!(diag.declaration.as_deref(), Some("Qabc,24"));
    }
    for page in job.pages() {
        assert_eq!(page.geometry().width_source, Source::Fixed);
        assert_eq!(page.geometry().size(), (480, 320));
    }
    for job in [
        b"N\nQabc,24\nGW0,0,1,99,abc\nP1".as_slice(),
        b"N\nQabc,24\nLO4,4,5,5",
    ] {
        assert!(prepare(job, &fixed).is_err());
    }
}

#[test]
fn fixed_media_does_not_rescale_or_hide_clip_risk() {
    let job = prepare(
        b"q640\nQ320,24\nLO4,4,20,10\nP1\nLO450,4,100,10\nP1",
        &JobOptions {
            media: MediaPolicy::Fixed,
            ..options()
        },
    )
    .unwrap();
    assert_eq!(job.pages()[0].diagnostics()[0].code, "media.clip_risk");
    assert_eq!(job.pages()[1].diagnostics()[0].code, "media.clipped");
    assert_eq!(job.pages()[1].geometry().declared_width_mm, Some(80.0));
}

#[test]
fn framing_is_independent_of_paper_and_legacy_parsing() {
    let partial = b"N\nq384\nQ256,24\nLO4,4,20,10";
    assert_eq!(
        prepare(partial, &options()).unwrap_err().code,
        "job.incomplete"
    );
    let preview = JobOptions {
        framing: Framing::Preview,
        ..options()
    };
    assert_eq!(
        prepare(partial, &preview).unwrap().pages()[0]
            .geometry()
            .size(),
        (384, 256)
    );
    let legacy = JobOptions {
        media: MediaPolicy::Compatible,
        framing: Framing::Compatible,
        ..options()
    };
    assert_eq!(
        prepare(partial, &legacy).unwrap().pages()[0]
            .geometry()
            .size(),
        (480, 320)
    );
    assert!(prepare(b"^XA^FDunfinished^FS", &legacy).is_err());
    assert!(parse_labels(Language::Epl, partial, 8).unwrap()[0]
        .label_width_mm
        .is_none());
}

#[test]
fn zpl_provenance_uses_the_command_stream_and_print_quantity() {
    let job = prepare(
        b"^XA^PW384^LL256^FO1,1^FDx^FS^LL320^PQ2^XZ^XA^FO1,1^FDy^FS^XZ^XA^FO1,1^FDz^FS^XZ",
        &options(),
    )
    .unwrap();
    let p = job.pages();
    assert_eq!(
        p.iter()
            .map(|x| (x.number, x.format, x.copy, x.copies))
            .collect::<Vec<_>>(),
        vec![(1, 1, 1, 2), (2, 1, 2, 2), (3, 2, 1, 1), (4, 3, 1, 1)]
    );
    assert_eq!(p[1].geometry().size(), (384, 256));
    assert_eq!(p[1].geometry().height_source, Source::Declared);
    assert_eq!(p[2].geometry().size(), (384, 320));
    assert_eq!(p[2].geometry().height_source, Source::Declared);
    assert_eq!(p[3].geometry().height_source, Source::Inherited);
}

#[test]
fn tspl_media_survives_cls_and_is_resolved_per_axis() {
    let job = prepare(
        b"SIZE 48 mm,32 mm\nCLS\nBAR 1,1,2,2\nPRINT 1\nSIZE 50 mm\nCLS\nBAR 1,1,3,3\nPRINT 1\n",
        &options(),
    )
    .unwrap();
    let g = job.pages()[1].geometry();
    assert_eq!(g.size(), (400, 256));
    assert_eq!(
        (g.width_source, g.height_source),
        (Source::Declared, Source::Inherited)
    );
}

#[test]
fn limits_are_checked_before_expansion_and_before_painting() {
    let page = b"N\nq384\nQ256,24\nLO4,4,20,10\nP1";
    let opts = JobOptions {
        limits: JobLimits {
            pages: 2,
            output_pixels: 100_000,
            ..Default::default()
        },
        ..options()
    };
    assert_eq!(
        prepare(b"^XA^FDCopies^FS^PQ99999^XZ", &opts)
            .unwrap_err()
            .code,
        "limit.exceeded"
    );
    let job = prepare(page, &opts).unwrap();
    assert!(job.pages()[0].output_size(2.).is_err());
    for scale in [0., -1., f64::INFINITY, f64::NAN, 10000.] {
        assert!(job.pages()[0].output_size(scale).is_err());
    }
    for limits in [
        JobLimits {
            input_bytes: page.len() - 1,
            ..Default::default()
        },
        JobLimits {
            page_pixels: 98_303,
            ..Default::default()
        },
    ] {
        assert_eq!(
            prepare(
                page,
                &JobOptions {
                    limits,
                    ..options()
                }
            )
            .unwrap_err()
            .code,
            "limit.exceeded"
        );
    }
    assert!(prepare(
        page,
        &JobOptions {
            dpmm: 0,
            ..options()
        }
    )
    .is_err());
}

#[test]
fn printer_clock_is_pinned_and_unsupported_tracking_is_scoped() {
    let options = JobOptions {
        clock_unix_ms: Some(0),
        ..options()
    };
    let job = prepare(
        b"^XA^MNV^LL400^FC%^FD%Y-%m-%d^FS^PQ2^XZ^XA^MNN^FDok^FS^XZ",
        &options,
    )
    .unwrap();
    assert_eq!(
        job.diagnostics().map(|d| d.page).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(job.pages()[0].diagnostics()[0].code, "media.approximate");
    let labelize::elements::label_element::LabelElement::Text(field) =
        &job.pages()[0].label().elements[0]
    else {
        panic!("clock field missing");
    };
    assert_eq!(field.text, "1970-01-01");
    assert!(prepare(
        b"^XA^FDx^FS^XZ",
        &JobOptions {
            clock_unix_ms: Some(i64::MAX),
            ..options
        }
    )
    .is_err());
}

#[test]
fn implicit_page_limits_precede_errors_in_later_sessions() {
    let cases:&[&[u8]]=&[
        b"! 0 203 203 40 1\nLINE 0 0 3 3 1\n! 0 203 203 40 1\nLINE 0 0 3 3 1\n! 0 203 203 40 1\nCONCAT\n",
        b"\x02L\r1X1100000400005L020005\r\x02L\r1X1100000400005L020005\r\x02L\r1X1100000400005Pbroken\r",
    ];
    for framing in [Framing::Preview, Framing::Compatible] {
        let opts = JobOptions {
            framing,
            limits: JobLimits {
                pages: 1,
                ..Default::default()
            },
            ..options()
        };
        for bytes in cases {
            assert_eq!(prepare(bytes, &opts).unwrap_err().code, "limit.exceeded");
            let last = bytes
                .iter()
                .rposition(|b| matches!(b, 0x02 | b'!'))
                .unwrap();
            assert_eq!(
                prepare(&bytes[..last], &opts).unwrap_err().code,
                "limit.exceeded"
            );
        }
    }
}

#[test]
fn counted_zpl_payload_reports_truncation() {
    assert_eq!(
        prepare(b"^XA^GFB,100,100,1,\x80", &options())
            .unwrap_err()
            .code,
        "data.truncated"
    );
}

#[test]
fn thick_borders_can_extend_past_a_fixed_page_on_either_axis() {
    let fixed = JobOptions {
        media: MediaPolicy::Fixed,
        ..options()
    };
    for bytes in [
        b"N\nX475,4,20,476,5\nP1".as_slice(),
        b"N\nX4,315,20,5,316\nP1",
    ] {
        let job = prepare(bytes, &fixed).unwrap();
        assert_eq!(job.diagnostics().next().unwrap().code, "media.clipped");
    }
}

#[test]
fn fixed_epl_preserves_each_ignored_record_even_after_a_same_page_correction() {
    let input = b"N\nq384\nQ256,24\nLO1,2,3,4\nP1\nN\nQabc,24\nQdef,24\nQ256,24\nqbad\nN\nq384\nLO1,2,3,4\nP1\nN\nLO1,2,3,4\nP1\n";
    let error = prepare(input, &options()).unwrap_err();
    assert_eq!((error.code, error.page), ("media.invalid", Some(2)));
    assert_eq!(&input[error.bytes.unwrap()], b"Qabc,24");
    let fixed = JobOptions {
        media: MediaPolicy::Fixed,
        ..options()
    };
    let job = prepare(input, &fixed).unwrap();
    let pages = job.pages();
    assert_eq!(pages.len(), 3);
    assert!(pages[0].diagnostics().is_empty());
    assert!(pages[2].diagnostics().is_empty());
    for page in pages {
        let g = page.geometry();
        assert_eq!(g.size(), (480, 320));
        assert_eq!(
            (g.declared_width_mm, g.declared_height_mm),
            (Some(48.), Some(32.))
        );
    }
    let actual: Vec<_> = job
        .diagnostics()
        .map(|d| {
            assert_eq!((d.page, d.code), (2, "media.invalid_ignored"));
            let declared = d.declaration.as_deref().unwrap();
            assert_eq!(&input[d.bytes.clone().unwrap()], declared.as_bytes());
            declared
        })
        .collect();
    assert_eq!(actual, ["Qabc,24", "Qdef,24", "qbad"]);
}

#[test]
fn fixed_epl_does_not_scan_graphics_or_quoted_text_for_declarations() {
    let bytes = b"N\nq384\nQ256,24\nGW0,0,1,9,\nQbad,2\nP\nA3,3,0,3,1,1,N,\"Qabc,24\"\nP1\n";
    let job = prepare(
        bytes,
        &JobOptions {
            media: MediaPolicy::Fixed,
            ..options()
        },
    )
    .unwrap();
    assert_eq!(job.pages().len(), 1);
    assert_eq!(job.diagnostics().count(), 0);
}

#[test]
fn fixed_epl_never_silently_truncates_ignored_declarations() {
    let fixed = JobOptions {
        media: MediaPolicy::Fixed,
        ..options()
    };
    for n in [64, 65] {
        let bytes = format!("N\n{}q384\nLO1,1,12,12\nP1\n", "qbad\n".repeat(n));
        let result = prepare(bytes.as_bytes(), &fixed);
        if n == 64 {
            assert_eq!(result.unwrap().diagnostics().count(), 64);
        } else {
            let e = result.unwrap_err();
            assert_eq!((e.code, e.page), ("limit.exceeded", Some(1)));
        }
    }
}

#[test]
fn epl_tail_errors_locate_the_unfinished_page_and_cannot_be_approved() {
    for (tail, expected) in [
        (&b"LO1,2,3,4\n"[..], "job.incomplete"),
        (b"GW0,0,2,2,\xff", "data.truncated"),
    ] {
        let head = b"N\nLO1,1,20,30\nP1\nN\nqbad\nq384\n";
        let bytes = [head.as_slice(), tail].concat();
        let fixed = JobOptions {
            media: MediaPolicy::Fixed,
            ..options()
        };
        let error = prepare(&bytes, &fixed).unwrap_err();
        assert_eq!((error.code, error.page), (expected, Some(2)));
        let offset = if expected == "data.truncated" {
            head.len()
        } else {
            bytes.len()
        };
        assert_eq!(error.bytes, Some(offset..bytes.len()));
    }
}

#[test]
fn legacy_desktop_stock_preserves_the_origin_but_file_previews_still_center_q() {
    use labelize::job::{prepare, JobOptions, MediaPolicy};
    use labelize::Language;
    let bytes = b"N\nq384\nQ256,24\nLO16,16,80,24\nP1\n";
    let legacy = prepare(
        bytes,
        &JobOptions {
            language: Some(Language::Epl),
            width_mm: 100.,
            height_mm: 60.,
            media: MediaPolicy::Compatible,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(legacy.pages()[0].geometry().size(), (800, 480));
    assert_eq!(legacy.pages()[0].label().print_width, 0);
    assert_eq!(Language::Epl.parse(bytes, 8).unwrap()[0].print_width, 384);
}

//! Offsets refer to the original bytes, even for non-UTF-8 printer input.
use labelize::job::{prepare, prepare_with_report, AnalysisTarget, JobOptions, MediaPolicy};
use labelize::Language;
use std::ops::Range;

fn check(lang: Language, input: &[u8], code: &str, page: usize, bytes: Range<usize>) {
    for media in [MediaPolicy::Follow, MediaPolicy::Fixed] {
        let options = JobOptions {
            language: Some(lang),
            media,
            ..Default::default()
        };
        for e in [
            prepare(input, &options).err(),
            prepare_with_report(input, &options, &AnalysisTarget::default()).err(),
        ] {
            let e = e.expect("partial output");
            assert_eq!(
                (e.code, e.page, e.bytes.as_ref()),
                (code, Some(page), Some(&bytes)),
                "{lang:?} {e}"
            );
        }
    }
}

#[test]
fn second_unclosed_format_points_to_original_eof() {
    let cases: &[(Language, &[u8], usize)] = &[
        (
            Language::Epl,
            b"N\nq384\nQ256,24\nLO10,10,80,24\nP1\n\
                         N\nq384\nQ256,24\nLO10,10,80,24\n",
            61,
        ),
        (
            Language::Zpl,
            b"^XA^FO10,10^A0N,30,30^FDOK^FS^XZ\
                        ^XA^FO10,10^A0N,30,30^FDtruncated^FS",
            68,
        ),
        (
            Language::Tspl,
            b"SIZE 60 mm,40 mm\nDIRECTION 1\nCLS\nBAR 4,4,12,12\nPRINT 1,1\n\
                         SIZE 60 mm, 40 mm\nCLS\nBAR 10,10,30,10\n",
            95,
        ),
        (
            Language::Cpcl,
            b"! 0 203 203 40 1\nPAGE-WIDTH 64\nLINE 4 4 19 4 3\nPRINT\n\
                         ! 0 203 203 240 1\r\nPAGE-WIDTH 400\r\nTEXT 4 0 10 10 Hello\r\n",
            110,
        ),
        (
            Language::Dpl,
            b"\x02L\rD11\rm\r1X1100000400005L020005\rE\r\
                        \x02L\rD11\r1911A1000100010Hello\r",
            62,
        ),
    ];
    for &(language, data, len) in cases {
        assert_eq!(data.len(), len);
        check(language, data, "job.incomplete", 2, len..len);
    }
}

#[test]
fn conflicting_headers_and_prior_copies_use_the_input_boundary() {
    for (lang, prefix, next, page) in [
        (
            Language::Zpl,
            b"^XA^FD\xff^FS^PQ3^XZ\r\n^XA^FDx^FS\n".as_slice(),
            b"^XA".as_slice(),
            4,
        ),
        (
            Language::Cpcl,
            b"! 0 203 203 40 1\r\nLINE 0 0 3 3 1\n",
            b"! 0 203 203 40 1",
            1,
        ),
        (
            Language::Dpl,
            b"\x02L\rD11\r1911A1000100010\xff\r\n",
            b"\x02L",
            1,
        ),
    ] {
        check(
            lang,
            prefix,
            "job.incomplete",
            page,
            prefix.len()..prefix.len(),
        );
        check(
            lang,
            &[prefix, next, b"\r\n"].concat(),
            "job.incomplete",
            page,
            prefix.len()..prefix.len() + next.len(),
        );
    }
}

#[test]
fn short_binary_records_are_located_at_the_command_after_the_last_complete_page() {
    for (lang, start, broken) in [
        (
            Language::Zpl,
            b"^XA^FDx^FS^XZ\r\n^XA".as_slice(),
            b"^GFB,12,12,1,\x80^XZ".as_slice(),
        ),
        (
            Language::Epl,
            b"N\nLO1,1,5,6\nP1\r\nN\n",
            b"GW0,0,4,5,\xff\r\nP1\n",
        ),
        (
            Language::Tspl,
            b"CLS\rBAR 2,3,5,6\nPRINT 1\r\nCLS\n",
            b"BITMAP 0,0,4,9,0,\x80\r\nPRINT 1",
        ),
        (
            Language::Tspl,
            b"CLS\nBAR 2,3,5,6\nPRINT 1\n",
            b"PDF417 2,2,50,40,0,L40,\x80\r\nPRINT 1",
        ),
        (
            Language::Cpcl,
            b"! 0 203 203 40 1\rLINE 0 0 3 3 1\nEND\r\n! 0 203 203 40 1\n",
            b"CG 4 6 0 0 \xff\nPRINT",
        ),
        (
            Language::Dpl,
            b"\x02L\r1X1100000400005L020005\rE\r\n\x02L\r",
            b"1Z11000004000050040\xff\rE\r",
        ),
    ] {
        let data = [start, broken].concat();
        check(lang, &data, "data.truncated", 2, start.len()..data.len());
    }
}

#[test]
fn raw_bytes_and_cleared_sessions_do_not_create_extra_pages() {
    let cases: &[(Language, &[u8], usize)] = &[
        (
            Language::Zpl,
            b"^XA^FO0,0^GFB,7,7,1,^XA^XZ\xff^FS^PQ2^XZ^XA^FDx^FS",
            3,
        ),
        (
            Language::Tspl,
            b"CLS\nBAR 0,0,2,2\nCLS\nBITMAP 0,0,8,1,0,\xffPRINT\r\n\nPRINT 1\nBAR 1,1,3,3\n",
            2,
        ),
        (
            Language::Cpcl,
            b"! U1 setvar x\r\n! 0 203 203 40 1\nLINE 0 0 3 3 1\nABORT\r\
                          ! 0 203 203 40 1\nCG 7 1 0 0 \xffPRINT\n\nPRINT\n! 0 203 203 40 1\n",
            2,
        ),
        (
            Language::Dpl,
            b"\x02L\r1X1100000400005L020005\rX\r\n\x02L\rD11\r",
            2,
        ),
        (
            Language::Epl,
            b"N\rGW0,0,1,5\r\n\xffP1\n\r\r\nP1\rN\nLO0,1,1,1\n",
            2,
        ),
    ];
    for &(language, data, page) in cases {
        check(
            language,
            data,
            "job.incomplete",
            page,
            data.len()..data.len(),
        );
    }
}

#[test]
fn invalid_records_and_over_budget_copies_have_source_positions() {
    for data in [b"BITMAP 0,0,z,4,0,x".as_slice(), b"BITMAP 0,0,1,0,0,x"] {
        check(Language::Tspl, data, "job.invalid", 1, 0..data.len());
    }
    let dpl = b"\x02L\r1X1100000400005Pbad\rE\r";
    check(Language::Dpl, dpl, "job.invalid", 1, 3..22);
    let data = b"^XA^PQ8^FDx^FS^XZ";
    let error = prepare(
        data,
        &JobOptions {
            limits: labelize::job::JobLimits {
                pages: 7,
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        (error.code, error.page, error.bytes),
        ("limit.exceeded", Some(1), Some(14..17))
    );
}

#[test]
fn each_copy_retains_the_unmodified_format_range() {
    let first = b"^XA^FO10,20^FD\xff^FS^PQ2^XZ";
    let second = b"^XA^FO20,30^FDx^FS^XZ";
    let input = [b"\n".as_slice(), first, b"\r\n", second, b"\n"].concat();
    let job = prepare(&input, &JobOptions::default()).unwrap();
    let formats = job
        .pages()
        .iter()
        .map(|p| (&input[p.source_bytes().unwrap()], p.format))
        .collect::<Vec<_>>();
    assert_eq!(
        formats,
        [
            (first.as_slice(), 1),
            (first.as_slice(), 1),
            (second.as_slice(), 2)
        ]
    );
}

#[test]
fn no_guessed_page_for_a_bad_download_outside_a_format() {
    let data = b"\x02IDbX\rBM\x40\x00\x00\x00";
    let e = prepare(
        data,
        &JobOptions {
            language: Some(Language::Dpl),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        (e.code, e.page, e.bytes),
        ("data.truncated", None, Some(0..data.len()))
    );
}

#[test]
fn invalid_parameters_cannot_spoof_failure_kinds() {
    for word in ["exceeds", "truncated", "incomplete", "unmatched"] {
        let body = format!("! 0 203 203 40 1\nBARCODE {word} 2 1 40 0 0 abc\nPRINT\n");
        let end = body.find("\nPRINT").unwrap();
        check(Language::Cpcl, body.as_bytes(), "job.invalid", 1, 17..end);
    }
}

#[test]
fn resource_failures_keep_the_typed_code_and_the_framed_command() {
    for (command, code) in [
        (
            "~DBR:T.FNT,N,5,4,4,4,1,TEST,#0041.5000.5000.0.0.4.00",
            "limit.exceeded",
        ),
        ("~DYR:X.GRF,A,G,16777217,1,00", "limit.exceeded"),
        ("~DYR:X.GRF,B,G,16777217,1,00", "limit.exceeded"),
        ("~DYR:X.GRF,A,G,2,1,00", "data.truncated"),
        ("~DYR:X.GRF,A,G,1,1,XY", "job.invalid"),
    ] {
        let job = format!("^XA{command}^XZ");
        let end = if command.contains(",B,") {
            job.len()
        } else {
            job.len() - 3
        };
        check(Language::Zpl, job.as_bytes(), code, 1, 3..end);
    }
    let command = format!("b10,20,Q,s4,eH,\"{}\"", "X".repeat(10000));
    let data = format!("N\n{command}\nP1\n");
    check(
        Language::Epl,
        data.as_bytes(),
        "limit.exceeded",
        1,
        2..2 + command.len(),
    );
}

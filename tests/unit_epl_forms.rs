//! EPL Programming Guide, A/B/b, C, FE/FK/FR/FS, P/PA, V and ?.
use labelize::elements::LabelElement;
use labelize::job::{
    prepare_with_integrity_and_copies, AnalysisTarget, Batch, CopyPolicy, JobOptions,
};
use labelize::{format_source, EplParser, Language};

fn texts(source: &[u8]) -> Vec<Vec<String>> {
    EplParser::new()
        .parse(source)
        .unwrap()
        .into_iter()
        .map(|page| {
            page.elements
                .into_iter()
                .filter_map(|el| {
                    if let LabelElement::Text(t) = el {
                        Some(t.text)
                    } else {
                        None
                    }
                })
                .collect()
        })
        .collect()
}

#[test]
fn form_storage_does_not_draw_or_apply_settings() {
    let stored = b"FS\"Tag\"\nR40,90\nA20,15,0,3,1,1,N,\"RED\"\nFE\n";
    assert!(EplParser::new().parse(stored).unwrap().is_empty());
    let job = [
        &stored[..],
        b"A12,8,0,3,1,1,N,\"BLUE\"\nP1\nFR\"Tag\"\nP1\nFR\"Tag\"\nP1\n",
    ]
    .concat();
    let labels = EplParser::new().parse(&job).unwrap();
    let fields: Vec<_> = labels
        .iter()
        .map(|p| {
            let [LabelElement::Text(t)] = p.elements.as_slice() else {
                panic!("one field per form")
            };
            (t.position.x, t.position.y, t.text.as_str())
        })
        .collect();
    assert_eq!(
        fields,
        [(12, 8, "BLUE"), (60, 105, "RED"), (60, 105, "RED")]
    );
}

#[test]
fn prompts_fill_text_linear_and_matrix_codes_from_the_same_data() {
    let form = br#"FS"Item"
V00,24,N,"Product, item"
V01,8,N,"Stock"
A20,10,0,3,1,1,N,"SKU "V00"/"V01
B20,40,0,1,2,3,60,N,V00
b20,130,Q,s4,eH,"ID:"V00
FE
FR"Item"
?
A"B\C
42
P1
FR"Item"
?
P1
N
P1
"#;
    for (i, (sku, stock)) in [(r#"A"B\C"#, "42"), ("P1", "N")].iter().enumerate() {
        let pages = EplParser::new().parse(form).unwrap();
        assert_eq!(pages.len(), 2);
        let [LabelElement::Text(t), LabelElement::Barcode128(b), LabelElement::BarcodeQr(q)] =
            pages[i].elements.as_slice()
        else {
            panic!("missing form fields")
        };
        assert_eq!(t.text, format!("SKU {sku}/{stock}"));
        assert_eq!(b.data, *sku);
        assert_eq!(q.data, format!("ID:{sku}"));
    }
}

#[test]
fn form_answers_are_opaque_lines_even_when_formatted() {
    let input = concat!(
        r#"FS"Line"
V00,15,N,"A"
V01,15,N,"B"
V02,15,N,"C"
A10,10,0,2,1,1,N,"["V00"]["V01"]["V02"]"
PA1
FE
FR"Line"
?
"#,
        "  a  \n",
        r#"
GM"FILE"5
?
GW
FE
P123
"#
    );
    for eol in ["\n", "\r", "\r\n"] {
        let job = input.replace('\n', eol);
        let (lang, formatted) = format_source(job.as_bytes(), None);
        assert_eq!(lang, Language::Epl);
        assert_eq!(format_source(&formatted, None).1, formatted);
        for bytes in [job.as_bytes(), formatted.as_slice()] {
            assert_eq!(
                texts(bytes),
                [[r#"[  a  ][][GM"FILE"5]"#], ["[GW][FE][P123]"]]
            );
        }
    }
}

#[test]
fn justification_and_bounded_expressions_use_the_first_field_width() {
    let job = br#"FS"Price"
V00,5,R,"Price"
V01,3,L,"Tax"
V02,5,C,"Unit"
C0,4,N,+1,"Serial"
A10,10,0,2,1,1,N,"|"V00"|"V01"|"V02"|"C0"|"
A10,50,0,2,1,1,N,V00+V01-10" / "V01+999" / "V02+2" / "C0+1
FE
FR"Price"
?
900
20
L
09
P1
"#;
    assert_eq!(
        texts(job),
        [["|  900|20 |  L  |0009|", "  910 / XXX / XXXXX / 0010"]]
    );
}

#[test]
fn deleting_forms_is_case_sensitive_and_scoped_to_one_stream() {
    let source = br#"FS"H"
LO10,12,10,4
FE
FS"h"
LO50,12,10,4
FE
FK"H"
FR"H"
P1
FK"H"
FR"h"
P1
"#;
    let parser = EplParser::new();
    assert_eq!(parser.parse(source).unwrap().len(), 2);
    assert!(parser.parse(b"FR\"h\"\nP1\n").is_err());
    for end in [
        b"FR\"H\"\nP1\n".as_slice(),
        b"FK\"*\"\nFR\"h\"\nP1\n",
        b"FS\"h\"\nFE\n",
    ] {
        assert!(parser.parse(&[source.as_slice(), end].concat()).is_err());
    }
}

#[test]
fn binary_graphic_inside_a_form_cannot_end_it_or_consume_the_next_print() {
    for sep in [",", "\n", "\r\n", "\r"] {
        // CR followed by LF is one delimiter. A leading LF byte needs
        // the comma or an explicit LF/CRLF separator.
        let raw = if sep == "\r" {
            b"!FE\n?\nP1"
        } else {
            b"\nFE\n?\nP1"
        };
        let mut job = format!("FS\"Logo\"\r\nGW12,14,1,8{sep}").into_bytes();
        job.extend_from_slice(raw);
        job.extend_from_slice(b"\r\nFE\r\nFR\"Logo\"\r\nP1\r\nFR\"Logo\"\r\nP1\r\n");
        let pages = EplParser::new()
            .parse(&format_source(&job, None).1)
            .unwrap();
        assert_eq!(pages.len(), 2);
        for p in pages {
            let [LabelElement::GraphicField(f)] = p.elements.as_slice() else {
                panic!("GW missing")
            };
            assert_eq!(f.data, raw);
        }
    }
}

#[test]
fn malformed_forms_and_missing_answers_do_not_print_partial_jobs() {
    for s in [
        "FS\"X\"\nLO1,2,3,4\n",
        "FS\"T\"\nFR\"T\"\nFE",
        "FS\"A\"\nP1\nFE",
        // EPL guide p. 104 excludes NUL even in counted data stored in a form.
        "FS\"A\"\nGW10,10,1,1,\0\nFE",
        "FS\"A\"\nA10,10,0,3,1,1,N,\"x\0y\"\nFE",
        "FS\"A\"\nPA1\nLO10,10,20,20\nFE",
        "FS\"A\"\nV01,2,N,\"X\"\nFE",
        "FS\"A\"\nC0,2,N,+1,\"Y\"\nV00,2,N,\"X\"\nFE",
        "FS\"A\"\nV00,2,N,\"X\"\nFE\nFR\"A\"\n?\n",
        "FS\"A\"\nV00,2,N,\"X\"\nFE\nFR\"A\"\n?\n123",
        "FS\"A\"\nA1,1,0,1,1,1,N,V99\nFE\nFR\"A\"\nP1\n",
        "FS\"A\"\nLO10,10,20,20\nPA10000\nFE\nFR\"A\"\n",
        "FS\"A\"\nLO10,10,20,20\nPAV00\nFE\nFR\"A\"\n",
    ] {
        assert!(EplParser::new().parse(s.as_bytes()).is_err(), "{s:?}");
    }
}

#[test]
fn both_print_parameters_separate_file_pages_at_every_line_ending() {
    for eol in ["\n", "\r\n", "\r"] {
        let job = "N\nA10,10,0,3,1,1,N,\"FIRST\"\nP2,3\nN\nA10,10,0,3,1,1,N,\"SECOND\"\nP1\n"
            .replace('\n', eol);
        assert_eq!(texts(job.as_bytes()), [["FIRST"], ["SECOND"]]);
        assert_eq!(
            texts(&format_source(job.as_bytes(), None).1),
            [["FIRST"], ["SECOND"]]
        );
    }
}

#[test]
fn automatic_quantity_uses_answer_values_and_the_original_invocation_span() {
    let form = b"FS\"Q\"\nV00,2,N,\"sets\"\nV01,2,N,\"copies\"\nLO1,1,8,8\nPAV00,V01\nFE\n";
    let call = b"FR\"Q\"\n?\n2\n3";
    let job = [form.as_slice(), call].concat();
    let run = |limit| {
        let mut opt = JobOptions {
            language: Some(Language::Epl),
            ..Default::default()
        };
        opt.limits.pages = limit;
        prepare_with_integrity_and_copies(
            &job,
            &opt,
            &AnalysisTarget::default(),
            CopyPolicy::Declared,
        )
    };
    assert_eq!(EplParser::new().parse(&job).unwrap().len(), 1);
    let verified = run(6).unwrap();
    let pages = verified.prepared().pages();
    assert_eq!(pages.len(), 6);
    for page in pages {
        assert_eq!(
            page.batch(),
            Batch {
                sets: 2,
                copies_per_set: 3
            }
        );
        assert_eq!(&job[page.source_bytes().unwrap()], call);
    }
    assert!(run(5).is_err());
}

#[test]
fn adjoining_literals_and_escapes_are_one_field() {
    assert_eq!(
        texts(
            br#"N
A12,20,0,2,1,1,N,"a""b\"c""\\"
P1"#
        ),
        [[r#"ab"c\"#]]
    );
}

#[test]
fn clock_layouts_follow_the_printer_year_window_leap_days_and_midnight() {
    let job = br#"TS02,28,24,23,58,09
A12,10,0,3,1,1,N,TD" "TT
TDdd-me-y4
TTh:m:s+
A12,50,0,3,1,1,N,"NEXT "TD+1" "TT+5" / "TD+2
P1
N
TS01,01,90,00,30,09
A12,10,0,3,1,1,N,TD" "TT
TS12,31,89,12,10,59
A12,50,0,3,1,1,N,TD" "TT
P1"#;
    assert_eq!(
        texts(job),
        [
            vec![
                "02-28-2024 23:58:09",
                "NEXT 29-FEB-2024 12:03:09AM / 01-MAR-2024"
            ],
            vec!["01-JAN-1990 12:30:09AM", "31-DEC-2089 12:10:59PM"]
        ]
    );
}

#[test]
fn the_job_clock_is_shared_by_text_and_barcodes_and_literal_tokens_stay_literal() {
    let job = br#"FS"Clock"
V00,5,N,"Name"
TDy2/mn/dd
TTh,m
A12,10,0,3,1,1,N,"TD "V00" "TD" "TT
B12,45,0,1,2,3,62,N,TD
b12,124,Q,s3,"TT:"TT+61
PA1
FE
FR"Clock"
?
TT
"#;
    let options = JobOptions {
        clock_unix_ms: Some(0),
        ..Default::default()
    };
    let verified = prepare_with_integrity_and_copies(
        job,
        &options,
        &AnalysisTarget::default(),
        CopyPolicy::Declared,
    )
    .unwrap();
    let [LabelElement::Text(t), LabelElement::Barcode128(b), LabelElement::BarcodeQr(q)] =
        verified.prepared().pages()[0].label().elements.as_slice()
    else {
        panic!("missing printer clock fields")
    };
    assert_eq!(t.text, "TD TT 70/01/01 00,00");
    assert_eq!(b.data, "70/01/01");
    assert_eq!(q.data, "TT:01,01");
}

#[test]
fn advancing_counters_change_each_set_and_share_the_copies_within_it() {
    let job = br#"FS"Bins"
C0,4,N,+2,"Bin"
C1,3,R,-1,"Shelf"
A12,10,0,3,1,1,N,"BIN "C0"/"C1
B12,45,0,1,2,3,55,N,"X"C0
b12,120,Q,s3,C0+1
FE
FR"Bins"
?
09
20
P3,2
N
LO20,20,10,4
P1"#;
    assert_eq!(texts(job)[0], ["BIN 0009/ 20"]);
    let verified = prepare_with_integrity_and_copies(
        job,
        &JobOptions::default(),
        &AnalysisTarget::default(),
        CopyPolicy::Declared,
    )
    .unwrap();
    let pages = verified.prepared().pages();
    assert_eq!(pages.len(), 7);
    for (i, page) in pages[..6].iter().enumerate() {
        let [LabelElement::Text(t), LabelElement::Barcode128(b), LabelElement::BarcodeQr(q)] =
            page.label().elements.as_slice()
        else {
            panic!("missing counter fields")
        };
        assert_eq!((page.format, page.copy, page.copies), (1, i + 1, 6));
        let set = i / 2;
        assert_eq!(t.text, format!("BIN {:04}/{:3}", 9 + set * 2, 20 - set));
        assert_eq!(b.data, format!("X{:04}", 9 + set * 2));
        assert_eq!(q.data, format!("{:04}", 10 + set * 2));
        assert!(std::ptr::eq(page.label(), pages[set * 2].label()));
        assert_eq!(page.source_bytes(), pages[0].source_bytes());
    }
    assert_eq!((pages[6].format, pages[6].copy), (2, 1));
}

#[test]
fn raw_form_bytes_survive_escapes_and_code_page_changes_in_two_dimensional_codes() {
    let answers = b"L\xff\x80\"\\Z";
    let form = b"FS\"Octets\"\nV00,20,N,\"Data\"\nI8,A,001\nA10,20,0,3,1,1,N,V00\n\
                 b10,80,Q,s4,V00\nb180,80,D,h5,V00\nb10,280,P,c1,V00\nFE\nFR\"Octets\"\n?\n";
    let input = [form.as_slice(), answers, b"\nP1\n"].concat();
    for job in [&input, &format_source(&input, None).1] {
        let pages = EplParser::new().parse(job).unwrap();
        let [LabelElement::Text(t), LabelElement::BarcodeQr(q), LabelElement::BarcodeDatamatrix(dm), LabelElement::BarcodePdf417(pdf)] =
            pages[0].elements.as_slice()
        else {
            panic!("missing data fields")
        };
        assert_eq!(t.text, "Lÿ€\"\\Z");
        assert_eq!(
            q.barcode
                .encoding
                .segments
                .first()
                .map(|s| s.bytes.as_slice()),
            Some(answers.as_slice())
        );
        assert_eq!(dm.data_bytes.as_deref(), Some(answers.as_slice()));
        assert_eq!(pdf.data_bytes.as_deref(), Some(answers.as_slice()));
    }
}

#[test]
fn spaced_literals_and_embedded_function_names_stay_in_data() {
    let form = br#"FS"Tokens"
V00,10,N,"Item"
A10,10,0,3,1,1,N,"SKU " V00 " / ""FCN1"
B10,60,0,1,2,3,60,N,"X"FCN1V00
FE
FR"Tokens"
?
FCN1
P1
"#;
    let pages = EplParser::new().parse(form).unwrap();
    let [LabelElement::Text(t), LabelElement::Barcode128(b)] = pages[0].elements.as_slice() else {
        panic!("missing B")
    };
    assert_eq!(t.text, "SKU FCN1 / FCN1");
    assert_eq!(b.data, "XFCN1");
}

#[test]
fn counter_overflow_identifies_the_first_bad_copy_in_the_failing_set() {
    let input = b"FS\"Count\"\nC0,2,N,+1,\"Count\"\nA12,20,0,3,1,1,N,C0\nPA4,3\nFE\n\
                  N\nLO12,12,9,9\nP2\nFR\"Count\"\n?\n98\n";
    let err = prepare_with_integrity_and_copies(
        input,
        &JobOptions::default(),
        &AnalysisTarget::default(),
        CopyPolicy::Declared,
    )
    .unwrap_err();
    assert_eq!(err.error.code, "job.invalid");
    assert_eq!(err.error.page, Some(9)); // 2 preceding labels + 2 valid sets of 3
    assert_eq!(err.context.source_format, Some(2));
    assert_eq!(&input[err.error.bytes.unwrap()], b"A12,20,0,3,1,1,N,C0");
}

#[test]
fn counter_batch_rejects_static_barcode_copies_before_validation() {
    let input = format!(
        "FS\"Batch\"\nC0,4,N,+1,\"Count\"\nB1,1,0,0,2,2,40,N,\"{}\"\n\
         A12,60,0,3,1,1,N,C0\nPA130\nFE\nFR\"Batch\"\n?\n0001\n",
        "A".repeat(1024 * 1024)
    );
    let error = prepare_with_integrity_and_copies(
        input.as_bytes(),
        &JobOptions::default(),
        &AnalysisTarget::default(),
        CopyPolicy::Declared,
    )
    .err()
    .expect("counter copies must be bounded");
    assert!(
        error
            .error
            .source
            .to_string()
            .contains("EPL counter batch exceeds expansion limit"),
        "{error:?}"
    );
}

#[test]
fn cr_delimited_gw_preserves_leading_crlf_and_following_print() {
    for prefix in [b"".as_slice(), b"N\r", b"N\n", b"N\r\n"] {
        let input = [prefix, b"GW0,0,1,2\r\r\n\nP1\n"].concat();
        let (_, formatted) = format_source(&input, Some(Language::Epl));
        for bytes in [&input, &formatted] {
            let job = prepare_with_integrity_and_copies(
                bytes,
                &JobOptions {
                    language: Some(Language::Epl),
                    ..Default::default()
                },
                &AnalysisTarget::default(),
                CopyPolicy::Declared,
            )
            .unwrap();
            assert_eq!(job.prepared().pages().len(), 1);
            let [LabelElement::GraphicField(g)] =
                job.prepared().pages()[0].label().elements.as_slice()
            else {
                panic!("missing GW graphic")
            };
            assert_eq!(g.data, [13, 10]);
        }
    }
}

#[test]
fn checked_forms_report_option_findings_once_per_copy_at_the_stored_field() {
    use labelize::job::{prepare_with_quality, QualityFinding};
    let job = b"FS\"Batch\"\nC0,4,N,+1,\"Count\"\n\
                LO4,4,5,5\nb20,20,D,vh3,C0\nb120,20,A,rd3,C0\n\
                PA3,2\nFE\nb8,8,D,v,\"DROP\"\nN\nFR\"Batch\"\n?\n0001\n";
    let checked = prepare_with_quality(
        job,
        &JobOptions::default(),
        &AnalysisTarget::default(),
        CopyPolicy::Declared,
    )
    .unwrap();
    let quality = checked.quality();
    assert_eq!(quality.pages.len(), 6);
    assert_eq!(quality.warnings, 6);
    for (i, page) in quality.pages.iter().enumerate() {
        let [QualityFinding::CommandApproximate {
            element: 2,
            bytes,
            reason: "datamatrix.inverse",
        }] = page.findings.as_slice()
        else {
            panic!("unexpected findings on {page:?}");
        };
        assert_eq!(&job[bytes.clone()], b"b20,20,D,vh3,C0");
        let label = checked.verified().prepared().pages()[i].label();
        let [_, LabelElement::BarcodeDatamatrix(dm), LabelElement::BarcodeSymbol(aztec)] =
            label.elements.as_slice()
        else {
            panic!("missing counter barcode")
        };
        let number = format!("{:04}", i / 2 + 1);
        assert_eq!(dm.data, number);
        assert_eq!(aztec.data, number.as_bytes());
    }
}

#[test]
fn aztec_form_retains_binary_answers_in_both_polarities() {
    use labelize::elements::barcode_symbol::BarcodeKind;
    let job = b"FS\"Raw\"\nV00,10,N,\"Data\"\nb20,20,A,d4,V00\n\
                b120,20,A,rd4,V00\nFE\nFR\"Raw\"\n?\nA\xff\\\"B\nP1\n";
    let labels = EplParser::new().parse(job).unwrap();
    assert_eq!(labels[0].elements.len(), 2);
    for (index, element) in labels[0].elements.iter().enumerate() {
        let LabelElement::BarcodeSymbol(b) = element else {
            panic!("missing byte symbol")
        };
        assert_eq!(b.data, b"A\xff\\\"B");
        assert!(
            matches!(b.symbol.kind, BarcodeKind::Aztec { inverted, .. } if inverted == (index == 1))
        );
    }
}

#[test]
fn empty_command_lines_before_question_mark_are_not_answers() {
    let input =
        b"FS\"T\"\nV00,5,N,\"Title\"\nA1,2,0,3,1,1,N,\"[\"V00\"]\"\nFE\nFR\"T\"\n \n\n?\n\nP1";
    assert_eq!(texts(input), [["[]"]]);
}

#[test]
fn graphic_name_is_resolved_at_recall_after_the_counted_downloads() {
    // Two PCX files with different palettes. Their payloads include commands.
    let downloads = include_bytes!("../testdata/unit/epl_graphic_files.epl");
    let boundary = downloads
        .windows(5)
        .rposition(|s| s == b"\r\nN\r\n")
        .unwrap()
        + 2;
    let form =
        b"FS\"Shelf\"\nV00,8,N,\"Logo\"\nGG22,45,V00\nPA1\nFE\nFR\"Shelf\"\n?\nTAG\n?\nMONO\n";
    let result = EplParser::new()
        .parse(&[&downloads[..boundary], form].concat())
        .unwrap();
    let direct = b"GG22,45,\"TAG\"\nP1\nGG22,45,\"MONO\"\nP1\n";
    let control = EplParser::new()
        .parse(&[&downloads[..boundary], direct].concat())
        .unwrap();
    assert_eq!((result.len(), control.len()), (2, 2));
    for (page, expected) in result.iter().zip(&control) {
        let ([LabelElement::GraphicField(a)], [LabelElement::GraphicField(b)]) =
            (&page.elements[..], &expected.elements[..])
        else {
            panic!("Expected a single logo");
        };
        assert_eq!((a.position.x, a.position.y), (22, 45));
        assert_eq!(a.data, b.data);
        assert!(!a.data.is_empty());
    }
}

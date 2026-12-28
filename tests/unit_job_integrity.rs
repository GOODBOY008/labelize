//! A field can be intentionally omitted by the printer without making a
//! printer job safe to deliver. File rendering keeps the printer's behavior.
use labelize::job::{
    prepare, prepare_with_report, AnalysisTarget, Framing, JobOptions, MediaPolicy,
};
use labelize::{parse_labels, Language};

const TEXT: &str = "^FO60,220^A0N,42,42^FDVisible text^FS";
const VALUE: &str = "344566700123456789012345678901234567890123456789";
const BAD: &str = "^B7N,5,2,3,3,Y";
const AUTO: &str = "^B7N,5,2,,,Y";

fn label(field: &str, copies: usize) -> String {
    format!("^XA^BY2,3,84^FO30,30{field}^PQ{copies}^XZ")
}

fn field(spec: &str) -> String {
    format!("{spec}^FD{VALUE}^FS")
}

fn assert_rejected(data: &[u8], options: &JobOptions, page: usize, span: &[u8]) {
    let first = prepare(data, options)
        .err()
        .expect("job accepted a missing symbol");
    let second = prepare_with_report(data, options, &AnalysisTarget::default())
        .err()
        .expect("analysis certified a missing symbol");
    for e in [first, second] {
        assert_eq!(e.code, "job.invalid", "{e}");
        assert_eq!(e.page, Some(page), "{e}");
        assert_eq!(&data[e.bytes.expect("original input position")], span);
        let reason = e.source.to_string();
        assert!(reason.contains("PDF417"), "{reason}");
        assert!(!reason.contains(VALUE));
    }
}

#[test]
fn missing_field_is_not_masked_by_other_ink_or_fixed_paper() {
    let bad = field(BAD);
    let mixed = label(&format!("{bad}{TEXT}"), 1).replace("^XA", "^XA^PW640^LL320");
    for paper in [
        MediaPolicy::Fixed,
        MediaPolicy::Follow,
        MediaPolicy::Compatible,
    ] {
        for framing in [Framing::Complete, Framing::Compatible, Framing::Preview] {
            let opts = JobOptions {
                framing,
                media: paper,
                width_mm: 60.,
                height_mm: 40.,
                ..Default::default()
            };
            assert_rejected(mixed.as_bytes(), &opts, 1, bad.as_bytes());
        }
    }
    let ordinary = parse_labels(Language::Zpl, mixed.as_bytes(), 8).unwrap();
    assert_eq!(ordinary.len(), 1);
    assert_eq!(ordinary[0].elements.len(), 1);
}

#[test]
fn sole_field_is_checked_before_an_empty_format_can_disappear() {
    let good = label(TEXT, 1);
    let bad = field(BAD);
    let two = label(&bad, 2);
    for (prefix, suffix, page) in [
        ("", "", 1),
        ("", good.as_str(), 1),
        (&good, "", 2),
        (&good, &good, 2),
    ] {
        let data = format!("{prefix}{two}{suffix}");
        assert_rejected(
            data.as_bytes(),
            &JobOptions::default(),
            page,
            bad.as_bytes(),
        );
    }
    let prior = format!("{good}{two}{good}");
    assert_eq!(
        parse_labels(Language::Zpl, prior.as_bytes(), 8)
            .unwrap()
            .len(),
        2
    );
    let fixed = prior.replace(BAD, AUTO);
    let job = prepare(fixed.as_bytes(), &JobOptions::default()).unwrap();
    assert_eq!(
        job.pages()
            .iter()
            .map(|p| (p.format, p.copy, p.copies))
            .collect::<Vec<_>>(),
        [(1, 1, 1), (2, 1, 2), (2, 2, 2), (3, 1, 1)]
    );
}

#[test]
fn field_source_uses_original_bytes_with_non_utf8_and_alternate_syntax() {
    let input =
        b"^XA^FO0,0^FD\xff^FS^XZ\r\n^CC!!XA!CD;!FO2;2!b7N;5;2;3;3;Y\r\n!FD\xffABCD!FS\r\n!XZ";
    assert_rejected(
        input,
        &JobOptions::default(),
        2,
        b"!b7N;5;2;3;3;Y\r\n!FD\xffABCD!FS",
    );
}

#[test]
fn implicit_separator_keeps_the_final_pdf417_source_in_job_diagnostics() {
    let bad = format!("{BAD}^FD{VALUE}");
    let job = format!("^XA{TEXT}{bad}\r\n^XZ");
    assert_rejected(job.as_bytes(), &JobOptions::default(), 1, bad.as_bytes());
}

#[test]
fn stored_format_is_checked_on_use_after_substitution() {
    let config = "^B7N,5,1,3,3,N^FN7^FS";
    let download = format!("^XA^DFR:ITEM.ZPL^FS^FO20,20{config}^XZ");
    let small = "^XA^XFR:ITEM.ZPL^FN7^FDAB^FS^PQ2^XZ";
    let large = format!("^XA^XFR:ITEM.ZPL^FN7^FD{VALUE}^FS^XZ");
    let good = format!("{download}{small}");
    assert_eq!(
        prepare(good.as_bytes(), &JobOptions::default())
            .unwrap()
            .pages()
            .len(),
        2
    );
    assert_rejected(
        format!("{good}{large}").as_bytes(),
        &JobOptions::default(),
        3,
        config.as_bytes(),
    );
}

#[test]
fn stored_literal_cannot_fail_an_unrelated_page_or_hide_a_loss_on_recall() {
    let bad = field(BAD);
    let download = format!("^XA^DFR:ITEM.ZPL^FS{bad}{TEXT}^XZ");
    let data = format!("{download}^XA{TEXT}^XZ");
    let opts = JobOptions::default();
    assert_eq!(prepare(data.as_bytes(), &opts).unwrap().pages().len(), 1);
    assert_rejected(
        format!("{data}^XA^XFR:ITEM.ZPL^XZ").as_bytes(),
        &opts,
        2,
        bad.as_bytes(),
    );
    let replaced = format!("{data}^XA^DFR:ITEM.ZPL^FS{TEXT}^XZ^XA^XFR:ITEM.ZPL^XZ");
    assert_eq!(
        prepare(replaced.as_bytes(), &opts).unwrap().pages().len(),
        2
    );
}

#[test]
fn saving_without_printing_defers_loss_until_the_image_is_printed() {
    let bad = field(BAD);
    let source = format!("^XA^ISR:IMG.GRF,N{TEXT}{bad}^XZ^XA{TEXT}^XZ");
    let opts = JobOptions::default();
    assert_eq!(prepare(source.as_bytes(), &opts).unwrap().pages().len(), 1);
    for op in ["^IL", "^IM", "^XG"] {
        let recalled = format!("{source}^XA{op}R:IMG.GRF^FS^XZ");
        assert_rejected(recalled.as_bytes(), &opts, 2, bad.as_bytes());
    }
    let replaced = format!("{source}^XA^ISR:IMG.GRF,N{TEXT}^XZ^XA^ILR:IMG.GRF^XZ");
    assert_eq!(
        prepare(replaced.as_bytes(), &opts).unwrap().pages().len(),
        2
    );
}

#[test]
fn the_first_failing_substitution_is_located_after_replication() {
    let serial = "^B7N,5,1,3,3,N^SN1,123456789,N^FS";
    let source = format!("^XA{serial}{TEXT}^PQ4,0,2^XZ");
    // With two replicas, copies 1 and 2 fit and copy 3 is the first loss.
    let ordinary = parse_labels(Language::Zpl, source.as_bytes(), 8).unwrap();
    assert_eq!(
        ordinary
            .iter()
            .map(|l| l.elements.len())
            .collect::<Vec<_>>(),
        [2, 2, 1, 1]
    );
    assert_rejected(
        source.as_bytes(),
        &JobOptions::default(),
        3,
        serial.as_bytes(),
    );
}

#[test]
fn counted_data_and_field_text_do_not_define_symbol_origins() {
    let mut source = b"^XA^FO0,0^GFB,12,12,1,^B7^FS^PQ100^FS^XZ".to_vec();
    source.extend_from_slice(label(&field(AUTO), 1).as_bytes());
    let job = prepare(&source, &JobOptions::default()).unwrap();
    assert_eq!(job.pages().len(), 2);
}

#[test]
fn encoder_limit_and_excess_fixed_area_also_have_a_source() {
    for spec in ["^B7N,6,1,30,90,N", "^B7N,6,6,,3,N", "^B7N,6,6,1,,N"] {
        let part = field(spec);
        assert_rejected(
            label(&part, 1).as_bytes(),
            &JobOptions::default(),
            1,
            part.as_bytes(),
        );
    }
}

#[test]
fn planned_copies_count_toward_the_limit_even_when_the_only_symbol_is_lost() {
    let text = label(TEXT, 1);
    let two = label(&field(BAD), 2);
    let source = format!("{text}{two}{text}");
    let mut opts = JobOptions::default();
    opts.limits.pages = 3;
    let err = prepare(source.as_bytes(), &opts).err().unwrap();
    assert_eq!(err.code, "limit.exceeded");
    opts.limits.pages = 4;
    let err = prepare(source.as_bytes(), &opts).err().unwrap();
    assert_eq!(err.code, "job.invalid");
    assert_eq!(err.page, Some(2));
    assert!(err.to_string().contains("pages 2-3 of 4"), "{err}");
    let broken = format!("{source}^XA^FDunfinished^FS");
    assert_eq!(
        prepare(broken.as_bytes(), &opts).err().unwrap().code,
        "job.incomplete"
    );
}

#[test]
fn the_affected_copy_range_stops_at_the_format_boundary() {
    let source = format!(
        "^XA^DFR:L.ZPL^FS{}^XZ^XA^XFR:L.ZPL^PQ2^XZ^XA^XFR:L.ZPL^XZ",
        field(BAD)
    );
    let err = prepare(source.as_bytes(), &JobOptions::default())
        .err()
        .unwrap();
    assert_eq!(err.page, Some(1));
    assert!(err.to_string().contains("pages 1-2 of 3"), "{err}");
}

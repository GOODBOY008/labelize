//! Numbered fields describe a whole label, including every recalled format.
use labelize::elements::LabelElement;
use labelize::parsers::zpl::format::format_zpl;
use labelize::{ZplParseOptions, ZplParser};

fn texts(job: &[u8]) -> Vec<Vec<(i32, i32, String)>> {
    ZplParser::new()
        .parse(job)
        .unwrap()
        .iter()
        .map(|p| {
            p.elements
                .iter()
                .filter_map(|el| match el {
                    LabelElement::Text(t) => Some((t.position.x, t.position.y, t.text.clone())),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

#[test]
fn default_storage_and_search_priority_do_not_override_explicit_devices() {
    let mut p = ZplParser::new();
    let mut run = |s: &str| {
        let pages = p.parse(s.as_bytes()).unwrap();
        pages
            .into_iter()
            .flat_map(|l| l.elements)
            .map(|e| match e {
                LabelElement::Text(t) => t.text,
                _ => panic!("unexpected element"),
            })
            .collect::<Vec<_>>()
    };
    for device in ["A:", "B:", "E:", ""] {
        assert!(run(&format!(
            "^XA^DF{device}TAG^FS^FO8,8^FD{}^FS^XZ",
            if device.is_empty() { "RAM" } else { device }
        ))
        .is_empty());
    }
    assert_eq!(run("^XA^XFTAG.ZPL^FS^XFA:TAG^FS^XZ"), ["RAM", "A:"]);
    for (device, next) in [("R", "E:"), ("E", "B:"), ("B", "A:")] {
        assert_eq!(
            run(&format!("^ID{device}:TAG.ZPL^FS^XA^XFTAG^FS^XZ")),
            [next]
        );
    }
    assert!(run("^XA^XFR:TAG^FS^XZ").is_empty());
    assert!(ZplParser::new().parse(b"^XA^DFQ:BAD^XZ").is_err());
}

#[test]
fn explicit_prompts_and_defaults_use_the_number_and_keep_placement() {
    let job = b"^XA^DFR:T.ZPL^FS^FO22,35^FN17\"Lot number\"^FS^FO32,90^FN17^FS^FO33,155^FN^FS^XZ\
                ^XA^XFR:T^FS^FN17^FDAB-1^FS^FN0^FDZERO^XZ";
    let expected = vec![vec![
        (22, 35, "AB-1".to_owned()),
        (32, 90, "AB-1".to_owned()),
        (33, 155, "ZERO".to_owned()),
    ]];
    assert_eq!(texts(job), expected);
    assert_eq!(texts(&format_zpl(job)), expected);
}

#[test]
fn direct_numbered_positions_share_data_but_assignments_are_not_extra_text() {
    let job = b"^XA^FO0,0^FN7^FS^FO42,67^FN7^FDPEAR^FS^FO22,86^FE^FD#7#^FS^XZ";
    assert_eq!(
        texts(job),
        [vec![
            (0, 0, "PEAR".into()),
            (42, 67, "PEAR".into()),
            (22, 86, "PEAR".into())
        ]]
    );
}

#[test]
fn assignments_may_precede_or_follow_multiple_recalls() {
    let forms = "^XA^DFR:A^FS^FO11,21^FN7^FS^XZ^XA^DFR:B^FS^FO31,41^FN7^FS^FO51,61^FN8^FS^XZ";
    for body in [
        "^FN7^FDFIRST^FS^XFR:A^FS^XFR:B^FS",
        "^XFR:A^FS^XFR:B^FS^FN7^FDFIRST^FS",
        "^XFR:A^FS^FN7^FDFIRST^FS^XFR:B^FS",
    ] {
        let job = format!("{forms}^XA{body}^FN8^FDSECOND^FS^XZ");
        assert_eq!(
            texts(job.as_bytes()),
            [vec![
                (11, 21, "FIRST".into()),
                (31, 41, "FIRST".into()),
                (51, 61, "SECOND".into())
            ]],
            "{body}"
        );
    }
}

#[test]
fn replacement_assignment_updates_every_copy_without_ghost_ink() {
    let job = b"^XA^DFR:ROW^FS^FO12,34^FN4^FS^XZ^XA^XFR:ROW^FS^FN4^FDOLD^FS^FN4^FDNEW^FS^XZ";
    assert_eq!(texts(job), [vec![(12, 34, "NEW".into())]]);
}

#[test]
fn quantity_and_clock_configuration_belong_to_the_recalled_format() {
    let job = b"^XA^ST01,01,2001,12,00,00,M^DFR:T^FS^ST12,31,2024,12,30,00,M\
                ^FO30,12^FC^FD%Y^FS^FO30,54^FN5^FS^PQ3,0,2^XZ\
                ^XA^FO10,10^FC^FD%Y^FS^XZ\
                ^XA^XFR:T^FS^FN5^SN007,1,Y^FS^XZ\
                ^XA^XFR:T^FS^FN5^SN009,1,Y^FS^PQ2,0,0^XZ";
    let pages = texts(job);
    assert_eq!(pages[0], [(10, 10, "2001".into())]);
    let serials: Vec<_> = pages[1..]
        .iter()
        .map(|p| {
            assert_eq!(p[0], (30, 12, "2024".into()));
            p[1].2.as_str()
        })
        .collect();
    assert_eq!(serials, ["007", "007", "008", "009", "010"]);
    let too_many = ZplParser::new().parse_with_options(
        job,
        ZplParseOptions {
            max_labels: Some(3),
            ..Default::default()
        },
    );
    assert!(too_many.is_err());
}

#[test]
fn concatenation_reads_the_expanded_clock_and_serial_values() {
    let job = b"^XA^ST11,24,2026,08,00,00,M^FN1^FC^FD%Y%m%d^FS^FN2^SN07,1,Y^FS\
                ^FO12,24^FE^FD#1#-#2#^FS^PQ2^XZ";
    assert_eq!(
        texts(job),
        [
            vec![(12, 24, "20261124-07".into())],
            vec![(12, 24, "20261124-08".into())]
        ]
    );
}

#[test]
fn form_data_does_not_leak_or_replace_barcode_bytes() {
    let job = b"^XA^DFR:ITEM^FS^FO12,30^BXN,4,200^FN3\"Byte data\"^FS^XZ\
                ^XA^FN3^FH^FD_41_FF_00_42^FS^XFR:ITEM^XZ";
    let labels = ZplParser::new().parse(job).unwrap();
    let [LabelElement::BarcodeDatamatrix(b)] = &labels[0].elements[..] else {
        panic!("expected a single matrix")
    };
    assert_eq!(b.data_bytes.as_deref(), Some(&b"A\xff\0B"[..]));
}

#[test]
fn download_does_not_change_the_callers_charset_or_character_map() {
    let job = b"^XA^CI13,66,65^DFR:MAP^FS^CI27^FO20,20^FH^FD_80_41^FS^XZ\
              ^XA^FO10,10^FDAB^FS^XZ^XA^XFR:MAP^FS^FO30,30^FH^FD_80_41^FS^XZ";
    assert_eq!(
        texts(job),
        [
            vec![(10, 10, "BB".into())],
            vec![(20, 20, "€A".into()), (30, 30, "€A".into())]
        ]
    );
}

#[test]
fn recall_inherits_active_charset_before_an_explicit_switch_in_the_format() {
    let job = b"^XA^DFR:PL^FS^FO10,20^FH^FD_C3_A9^FS^FO10,50^FN1^FS^CI13^FO10,85^FH^FD_C3_A9^FS^XZ\
              ^XA^CI28^XFR:PL^FS^FN1^FH^FD_C3_A9^FS^XZ";
    assert_eq!(
        texts(job),
        [vec![
            (10, 20, "é".into()),
            (10, 50, "é".into()),
            (10, 85, "├®".into())
        ]]
    );
}

#[test]
fn serialization_skips_embedded_control_bytes_without_advancing_the_mask() {
    let job = b"^XA^FO30,10^BXN,4,200^FH^FD09_1D9^SFddd,001^FS^PQ3^XZ";
    let labels = ZplParser::new().parse(job).unwrap();
    let values = labels
        .iter()
        .map(|p| {
            let [LabelElement::BarcodeDatamatrix(b)] = p.elements.as_slice() else {
                panic!("missing matrix")
            };
            b.data_bytes.as_deref().unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(values, [b"09\x1d9", b"10\x1d0", b"10\x1d1"]);
}

#[test]
fn nested_form_keeps_its_quantity_delimiter_and_does_not_clear_the_live_image_on_download() {
    let job = b"^XA^MCN^FO10,20^FDbase^FS^XZ\
              ^XA^DFR:A^FS^MCY^CD;^FO40;15^FN3^FS^PQ3;0;2^CD,^XZ\
              ^XA^DFR:B^FS^XFR:A^FS^XZ\
              ^XA^FO12,18^FVnext^FS^XZ^XA^XFR:B^FS^FN3^SN001,1,Y^FS^XZ";
    let pages = ZplParser::new().parse(job).unwrap();
    assert_eq!(pages.len(), 5);
    assert!(matches!(pages[1].elements[0], LabelElement::RasterLabel(_)));
    for (p, value) in pages[2..].iter().zip(["001", "001", "002"]) {
        let [LabelElement::Text(t)] = p.elements.as_slice() else {
            panic!("stale bitmap")
        };
        assert_eq!(
            (t.position.x, t.position.y, t.text.as_str()),
            (40, 15, value)
        );
    }
}

#[test]
fn replacing_a_numbered_value_also_replaces_its_dynamic_data_commands() {
    let job = b"^XA^ST01,01,2024,12,00,00,M^FO20,30^FN1^SN0005,1,Y^FS^FO20,72^FN2^FC^FD%Y^FS\
                ^FO20,105^FN3^FE^FD#1#^FS^FN1^FD0090^FS^FN2^FD%Y^FS^FN3^FD#2#^FS^PQ2^XZ";
    let pages = texts(job);
    assert_eq!(pages.len(), 2);
    for page in pages {
        assert_eq!(
            page,
            [
                (20, 30, "0090".into()),
                (20, 72, "%Y".into()),
                (20, 105, "#2#".into())
            ]
        );
    }
}

#[test]
fn custom_prefix_and_delimiter_survive_nested_field_replay() {
    let job = b"~CC!~CT??CD;!XA!DFINNER!FS!FO24;33!FN4\"Shelf\"!FS!XZ\
                !XA!DFOUTER!FS!XFINNER!FS!FO44;88!FE%!FDID %4,b,1,2%!FS!XZ\
                !XA!FN4!FDSHELF-71!FS!XFOUTER!XZ";
    let expected = [vec![
        (24, 33, "SHELF-71".to_owned()),
        (44, 88, "ID 71".to_owned()),
    ]];
    assert_eq!(texts(job), expected);
    assert_eq!(texts(&format_zpl(job)), expected);
}

#[test]
fn stored_assignments_are_data_even_before_their_layout_and_do_not_leak() {
    let input = b"^XA^DFR:CELL^FS^FO64,88^FN1^FS^XZ\
        ^XA^DFR:SHELF^FS^FN1^FDABC^FS^FN2^FD42^FS^XFR:CELL^FS^FO12,25^FE^FD#1#-#2#^FS^XZ\
        ^XA^XFR:SHELF^FS^XZ\
        ^XA^FN1^FDXYZ^FS^XFR:SHELF^FS^FN2^FD34^FS^XZ\
        ^XA^XFR:SHELF^FS^XZ";
    let default = vec![(64, 88, "ABC".into()), (12, 25, "ABC-42".into())];
    assert_eq!(
        texts(input),
        [
            default.clone(),
            vec![(64, 88, "XYZ".into()), (12, 25, "XYZ-34".into())],
            default
        ]
    );
}

#[test]
fn a_single_numbered_value_cannot_expand_without_bound() {
    let job = format!(
        "^XA{}^FN9^FD{}^FS^XZ",
        "^FO8,8^FN9^FS".repeat(2200),
        "X".repeat(32 * 1024)
    );
    let error = ZplParser::new().parse(job.as_bytes()).unwrap_err();
    assert!(error.contains("expansion limit"), "{error}");
}

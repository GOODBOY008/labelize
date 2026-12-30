//! Labelary resolves field numbers in input order, including downloaded fields.
//! These checks cover other values and orders than the four visual fixtures.
use labelize::elements::LabelElement;
use labelize::{ZplFieldMode, ZplParser};

fn compatibility_parser() -> ZplParser {
    ZplParser::new().with_field_mode(ZplFieldMode::Labelary)
}

fn text(job: &str) -> Vec<Vec<(i32, i32, String)>> {
    compatibility_parser()
        .parse(job.as_bytes())
        .unwrap()
        .into_iter()
        .map(|page| {
            page.elements
                .into_iter()
                .filter_map(|e| match e {
                    LabelElement::Text(t) => Some((t.position.x, t.position.y, t.text)),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

#[test]
fn recall_consumes_only_earlier_open_slots_of_the_same_number() {
    let defs = "^XA^DFR:A^FS^FO17,30^FN7^FS^XZ^XA^DFR:B^FS^FO84,30^FN7^FS^XZ";
    let job = format!(
        "{defs}^XA^FN7^FDX^FS^XFR:A^FS^XFR:B^FS^XZ\
        ^XA^XFR:A^FS^XFR:B^FS^FN7^FDY^FS^XZ\
        ^XA^XFR:A^FS^FN7^FDA^FS^XFR:B^FS^FN7^FDB^FS^FO20,90^FE^FD#7#^FS^XZ"
    );
    assert_eq!(
        text(&job),
        [
            vec![(0, 0, "X".into())],
            vec![(17, 30, "Y".into()), (84, 30, "Y".into())],
            vec![
                (17, 30, "A".into()),
                (84, 30, "B".into()),
                (20, 90, "A".into())
            ],
        ]
    );
}

#[test]
fn repeated_values_are_separate_and_embeds_read_the_first_available_value() {
    let job = "^XA^FO12,18^FN2^FS^FO14,52^FE^FDbefore[#2#]^FS^FN2^FDEAST^FS\
        ^FN2^FDWEST^FS^FO180,88^FN2^FDNORTH^FS^FO30,95^FE^FDafter[#2#]^FS^XZ";
    assert_eq!(
        text(job),
        [vec![
            (12, 18, "EAST".into()),
            (14, 52, "before[]".into()),
            (0, 0, "WEST".into()),
            (180, 88, "NORTH".into()),
            (30, 95, "after[EAST]".into())
        ]]
    );
}

#[test]
fn a_positioned_assignment_binds_open_fields_without_printing_itself() {
    let job = "^XA^FO12,36^FN2^FS^FT210,76^FN2^FDABCDEF^FS\
        ^FO18,92^FE^FD#2,b,1,3#/#2,B,3,3#/#2,B,4,2#/#2,f,3,2#^FS^XZ";
    assert_eq!(
        text(job),
        [vec![
            (12, 36, "ABCDEF".into()),
            (18, 92, "F/DEF/CD/CD".into())
        ]]
    );
}

#[test]
fn embedded_data_precedes_clock_and_copy_expansion() {
    let job = "^XA^ST02,28,2024,07,30,00,M^SO2,0,1\
        ^FO28,40^FN1^FC%,@^FD@Y@m@d^FS^FO28,85^FN2^SN009,1,Y^FS\
        ^FO28,130^FE^FD#1#-#2#^FS^FO28,195^FC%,@^FE^FD#1#-#2#^FS^PQ2^XZ";
    let pages = text(job);
    assert_eq!(pages.len(), 2);
    for (page, serial) in pages.into_iter().zip(["009", "010"]) {
        assert_eq!(
            page,
            [
                (28, 40, "20240229".into()),
                (28, 85, serial.into()),
                (28, 130, "@Y@m@d-009".into()),
                (28, 195, "20240229-009".into()),
            ]
        );
    }
}

#[test]
fn empty_values_bind_but_bare_numbers_remain_open() {
    let job = "^XA^FO20,24^FN4^FS^FN4^FD^FS^FN4^FDLATER^FS\
               ^FO20,90^FE^FD[#4#]^FS^FO20,130^FN4^FS^XZ";
    let page = text(job).remove(0);
    let ink: Vec<_> = page.into_iter().filter(|(_, _, v)| !v.is_empty()).collect();
    assert_eq!(ink, [(0, 0, "LATER".into()), (20, 90, "[]".into())]);
}

#[test]
fn embeds_only_see_positive_numbers_and_consume_closed_markers() {
    let job = "^XA^FO14,18^FN^FS^FN0^FDZ^FS^FO20,42^FN7^FDABC^FS\
               ^FO20,84^FE^FD[#0#][#7#][#7,f,2,9#][#bad#][##][#7]^XZ";
    assert_eq!(
        text(job),
        [vec![
            (14, 18, "Z".into()),
            (20, 42, "ABC".into()),
            (20, 84, "[][ABC][BC][][][#7]".into())
        ]]
    );
}

#[test]
fn slices_count_utf16_positions_without_cutting_a_utf8_scalar() {
    let job = "^XA^CI28^FO4,8^FN6^FDA😀BC^FS^FO4,40^FN7^FDXáZ\u{301}B7^FS\
        ^FO4,80^FE^FD[#6,f,2,2#][#6,f,4,1#][#6,b,1,2#][#7,f,3,2#][#7,B,2,2#]^FS^XZ";
    assert_eq!(text(job)[0].last().unwrap().2, "[😀][B][C][Z\u{301}][B7]");
}

#[test]
fn source_embeds_before_binding_and_receiving_clock_expands_its_own_markers() {
    let job = "^XA^ST02,28,2024,07,30,00,M^SO2,0,1\
        ^FO20,24^FN3^FD@Y^FS^FO20,56^FN4^FS^FO180,56^FN4^FC%,@^FS\
        ^FN4^FE^FD(#3#)^FS^FO20,86^FN5^FE^FDX#4#^FS\
        ^FO20,120^FE^FD#4#-#5#^FS^XZ";
    let page = text(job).remove(0);
    assert_eq!(
        page.iter().map(|f| f.2.as_str()).collect::<Vec<_>>(),
        ["@Y", "(@Y)", "(2024)", "X(@Y)", "(@Y)-X(@Y)"]
    );
}

#[test]
fn serials_wrap_in_their_columns_and_only_numeric_supplies_advance_the_target() {
    let job = "^XA^FO20,24^FN1^FS^FN1^SNLOT-009,1,N^FS^FO20,52^SN9,1,Y^FS\
        ^FO20,80^FN2^FS^FN2^SFddd,001^FD009^FS^FO20,110^FE^FD[#1#]/[#2#]^FS^PQ2^XZ";
    for (page, values) in text(job).iter().zip([
        ["LOT-  9", "9", "009", "[LOT-  9]/[009]"],
        ["LOT- 10", "0", "009", "[LOT-  9]/[009]"],
    ]) {
        assert_eq!(
            page.iter().map(|f| f.2.as_str()).collect::<Vec<_>>(),
            values
        );
    }
}

#[test]
fn recall_does_not_bind_or_consume_stored_slots_until_printing() {
    let mut parser = compatibility_parser();
    assert!(parser
        .parse(
            b"^XA^DFR:ONE^FS^FO40,38^FN1^FS^XZ\
        ^XA^DFR:TWO^FS^XFR:ONE^FS^FO180,38^FN1^FS^XZ"
        )
        .unwrap()
        .is_empty());
    for expected in ["FIRST", "NEXT"] {
        let bytes = format!("^XA^XFR:TWO^FS^FN1^FD{expected}^XZ");
        let pages = parser.parse(bytes.as_bytes()).unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].elements.len(), 2);
        assert!(pages[0]
            .elements
            .iter()
            .all(|e| matches!(e,LabelElement::Text(t) if t.text==expected)));
    }
}

#[test]
fn command_order_binding_checks_the_expansion_limit_before_copying() {
    let job = format!(
        "^XA{}^FN9^FD{}^FS^XZ",
        "^FO8,8^FN9^FS".repeat(2200),
        "X".repeat(32 * 1024)
    );
    let error = compatibility_parser().parse(job.as_bytes()).unwrap_err();
    assert!(error.contains("expansion limit"), "{error}");
}

#[test]
fn excluded_multiple_origins_still_consume_a_value_in_order() {
    for symbol in ["^B7N,6,2,4,6,N", "^BFN,3,5"] {
        let slot = format!("^FMe,e,12,23{symbol}^FN1^FS");
        let fill = "^FN1^FDOMITTED^FS^FN1^FDSECOND^FS^FO50,240^FE^FD[#1#]^FS";
        let expected = [vec![(0, 0, "SECOND".into()), (50, 240, "[OMITTED]".into())]];
        assert_eq!(text(&format!("^XA{slot}{fill}^XZ")), expected);
        let mut parser = compatibility_parser();
        parser
            .parse(format!("^XA^DFR:A^FS{slot}^XZ").as_bytes())
            .unwrap();
        let page = parser
            .parse(format!("^XA^XFR:A^FS{fill}^XZ").as_bytes())
            .unwrap();
        assert_eq!(page[0].elements.len(), 2);
        assert!(matches!(&page[0].elements[0], LabelElement::Text(t) if t.text == "SECOND"));
        assert!(matches!(&page[0].elements[1], LabelElement::Text(t) if t.text == "[OMITTED]"));
        let inline = format!(
            "^XA^FMe,e,12,23{symbol}^FN1^FDINLINE^FS^FN1^FDLATER^FS^FO20,200^FE^FD[#1#]^FS^XZ"
        );
        assert_eq!(
            text(&inline),
            [vec![(0, 0, "LATER".into()), (20, 200, "[INLINE]".into())]]
        );
    }
}

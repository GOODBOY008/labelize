//! Byte fixtures are literal printer input, independent of the decoder's tables.
use labelize::{elements::label_element::LabelElement, format_source, Language};

fn text(element: &LabelElement) -> &str {
    let LabelElement::Text(field) = element else {
        panic!("expected TEXT, got {element:?}")
    };
    &field.text
}

#[test]
fn tspl_codepage_936_preserves_dbcs_trails_and_following_commands() {
    // 81 5C = 乗. Its second byte looks like a backslash before either
    // a bracketed quote escape or the closing delimiter.
    let lines: &[&[u8]] = &[
        b"SIZE 40 mm,30 mm",
        b"CLS",
        b"codepage 936",
        b"TEXT 10,10,\"TSS24.BF2\",0,1,1,\"\xb1\xa3\xce\xc2\xb1\xad\"",
        b"TEXT 10,20,\"3\",0,1,1,\"\x81\x5c\\[\"]\r\n\x81\x5c\"",
        b"PRINT 1,1",
        b"CLS",
        b"TEXT 10,10,\"3\",0,1,1,\"\x81\x40\"",
        b"CODEPAGE UTF-8",
        "TEXT 10,20,\"3\",0,1,1,\"温杯\"".as_bytes(),
        b"PRINT 1,1",
        b"",
    ];
    let job = lines.join(b"\r\n".as_slice());
    let (_, formatted) = format_source(&job, Some(Language::Tspl));
    assert_eq!(formatted, lines.join(b"\n".as_slice()));
    for bytes in [&job, &formatted] {
        let labels = Language::Tspl.parse(bytes, 8).unwrap();
        assert_eq!(labels.len(), 2);
        assert_eq!(text(&labels[0].elements[0]), "保温杯");
        assert_eq!(text(&labels[0].elements[1]), "乗\"\r\n乗");
        assert_eq!(text(&labels[1].elements[0]), "丂");
        assert_eq!(text(&labels[1].elements[1]), "温杯");
    }
}

#[test]
fn tspl_codepage_applies_only_to_text() {
    let lines: &[&[u8]] = &[
        b"CODEPAGE 936",
        b"BITMAP 0,0,4,1,0,\xff\r\n\x00",
        b"AZTEC 0,0,0,4,0,0,0,1,0,4,\xff\r\n\x00",
        b"PDF417 0,0,300,100,0,L3,\xe6\xb8\xa9",
        b"TEXT 0,0,\"3\",0,1,1,\"\xce\xc2\"",
        b"PRINT 1,1",
        b"",
    ];
    let job = lines.join(b"\r\n".as_slice());
    let (_, formatted) = format_source(&job, Some(Language::Tspl));
    assert_eq!(formatted, lines.join(b"\n".as_slice()));
    for bytes in [&job, &formatted] {
        let labels = Language::Tspl.parse(bytes, 8).unwrap();
        let [LabelElement::GraphicField(bitmap), LabelElement::BarcodeSymbol(aztec), LabelElement::BarcodePdf417(pdf), field] =
            labels[0].elements.as_slice()
        else {
            panic!("unexpected elements")
        };
        assert_eq!(bitmap.data, b"\xff\r\n\x00");
        assert_eq!(aztec.data, b"\xff\r\n\x00");
        assert_eq!(pdf.data, "温");
        assert_eq!(text(field), "温");
    }
}

#[test]
fn cpcl_codepage_applies_to_text_and_multiline_rows_within_the_session() {
    let lines: &[&[u8]] = &[
        b"! 0 200 200 240 1",
        b"country gb18030",
        b"TEXT GBUNSG24.CPF 0 10 10 \xb1\xa3\xce\xc2\xb1\xad",
        b"ML 24 VSCALE-TEXT FONT.CPF 12 12 10 34",
        b"\x95\x32\x82\x36",
        b"  \xce\xc2 ",
        b"ENDML",
        b"ENCODING UTF-8",
        "T180 4 0 10 100 温杯".as_bytes(),
        b"ENCODING GB18030",
        b"ST FONT.CPF 10 10 10 135 \x95\x32\x82\x36",
        b"PRINT",
        b"! 0 200 200 240 1",
        "T 4 0 10 10 温杯".as_bytes(),
        b"PRINT",
        b"",
    ];
    let job = lines.join(b"\r\n".as_slice());
    let (_, formatted) = format_source(&job, Some(Language::Cpcl));
    assert_eq!(formatted, lines.join(b"\n".as_slice()));
    for bytes in [&job, &formatted] {
        let labels = Language::Cpcl.parse(bytes, 8).unwrap();
        assert_eq!(labels.len(), 2);
        assert_eq!(
            labels[0].elements.iter().map(text).collect::<Vec<_>>(),
            ["保温杯", "𠀀", "  温 ", "温杯", "𠀀"]
        );
        assert_eq!(text(&labels[1].elements[0]), "温杯");
    }
}

#[test]
fn cpcl_codepage_preserves_graphic_and_datamatrix_bytes() {
    let lines: &[&[u8]] = &[
        b"! 0 200 200 240 1",
        b"ENCODING GB18030",
        b"CG 4 1 0 0 \xff\r\n\x00",
        b"BARCODE DATAMATRIX 10 10 H 3 S 200",
        b"\xff\x00",
        b"ENDDATAMATRIX",
        b"T90 0 0 0 0 \x95\x32\x82\x36",
        b"PRINT",
        b"",
    ];
    let job = lines.join(b"\r\n".as_slice());
    let (_, formatted) = format_source(&job, Some(Language::Cpcl));
    assert_eq!(formatted, lines.join(b"\n".as_slice()));
    for bytes in [&job, &formatted] {
        let labels = Language::Cpcl.parse(bytes, 8).unwrap();
        let [LabelElement::GraphicField(graphic), LabelElement::BarcodeDatamatrix(dm), field] =
            labels[0].elements.as_slice()
        else {
            panic!("unexpected elements")
        };
        assert_eq!(graphic.data, b"\xff\r\n\x00");
        assert_eq!(dm.data_bytes.as_deref(), Some(b"\xff\x00".as_slice()));
        assert_eq!(text(field), "𠀀");
    }
}

#[test]
fn other_codepages_retain_the_undeclared_text_behavior() {
    for (language, job) in [
        (
            Language::Tspl,
            b"CODEPAGE 936\nCODEPAGE UNKNOWN\nTEXT 0,0,\"3\",0,1,1,\"\xff\"\nPRINT 1".as_slice(),
        ),
        (
            Language::Cpcl,
            b"! 0 200 200 240 1\nCOUNTRY GB18030\nCOUNTRY USA\nT 0 0 0 0 \xff\nPRINT",
        ),
    ] {
        let labels = language.parse(job, 8).unwrap();
        assert_eq!(text(&labels[0].elements[0]), "\u{fffd}");
    }
}

#[test]
fn declared_encodings_reject_invalid_sequences_in_text_fields() {
    for (language, command, error) in [
        (
            Language::Tspl,
            b"CODEPAGE 936\nTEXT 0,0,\"3\",0,1,1,\"\x81\"\n".as_slice(),
            "GBK",
        ),
        (
            Language::Tspl,
            b"CODEPAGE 936\nTEXT 0,0,\"3\",0,1,1,\"\x95\x32\x82\x36\"\n",
            "GBK",
        ),
        (
            Language::Tspl,
            b"CODEPAGE UTF-8\nTEXT 0,0,\"3\",0,1,1,\"\xff\"\n",
            "UTF-8",
        ),
        (
            Language::Cpcl,
            b"! 0 200 200 240 1\nENCODING GB18030\nT 4 0 0 0 \x95\x32\x82\n",
            "GB18030",
        ),
        (
            Language::Cpcl,
            b"! 0 200 200 240 1\nCOUNTRY GB18030\nML 20\nT 4 0 0 0\n\xff\nENDML\n",
            "GB18030",
        ),
        (
            Language::Cpcl,
            b"! 0 200 200 240 1\nCOUNTRY UTF-8\nT 4 0 0 0 \xff\n",
            "UTF-8",
        ),
    ] {
        let err = language.parse(command, 8).unwrap_err().to_string();
        assert!(err.contains("invalid") && err.contains(error), "{err}");
    }
}

fn zpl_text(job: &[u8], unicode: bool) -> Vec<String> {
    labelize::parse_labels_with_text_options(
        Language::Zpl,
        job,
        8,
        if unicode {
            labelize::TextOptions::unicode()
        } else {
            Default::default()
        },
    )
    .unwrap()
    .iter()
    .flat_map(|label| label.elements.iter().map(|e| text(e).to_owned()))
    .collect()
}

#[test]
fn implicit_utf8_is_field_local_and_explicit_charsets_persist() {
    let job = concat!(
        "^XA^FD商品A^FS^FH^FD_E4_B8_AD^FS^FV臺北^FS^FDé^FS^XZ",
        "^XA^CI0^FD商品A^FS^XZ^XA^FD商品A^FS^XZ",
        "^XA^CI28^FD商品A^FS^XZ^XA^FD商品A^FS^XZ",
    )
    .as_bytes();
    let normal = zpl_text(job, false);
    let detected = zpl_text(job, true);
    assert_eq!(detected[..3], ["商品A", "中", "臺北"]);
    assert_ne!(normal[0], detected[0]);
    assert_eq!(detected[3], "é");
    assert_eq!(detected[4..], normal[4..]);
    assert_eq!(detected[4], normal[0]);
    assert_eq!(detected[5], normal[0]);
    assert_eq!(detected[6..], ["商品A", "商品A"]);
    let invalid = [b"^XA^FD\xff".as_slice(), "中文^FS^XZ".as_bytes()].concat();
    assert_eq!(zpl_text(&invalid, true), zpl_text(&invalid, false));
    let mapped = "^XA^CI0,66,65^FDA中文^FS^XZ".as_bytes();
    assert_eq!(zpl_text(mapped, true), zpl_text(mapped, false));
}

#[test]
fn implicit_utf8_runs_after_stored_field_substitution() {
    let source = "^XA^DFR:C.ZPL^FO12,12^A0N,32,32^FN1^FS^XZ^XA^XFR:C.ZPL^FS^FN1^FD保温杯^FS^XZ";
    assert_eq!(zpl_text(source.as_bytes(), true), ["保温杯"]);
    let explicit = source.replace("^FN1^FD", "^CI0^FN1^FD");
    assert_eq!(
        zpl_text(explicit.as_bytes(), true),
        zpl_text(explicit.as_bytes(), false)
    );
}

#[test]
fn implicit_fields_follow_recalled_format_offsets_and_mixed_declarations() {
    let source = concat!(
        "^XA^DFR:A.ZPL^FO10,10^FN1^FS^XZ",
        "^XA^DFR:B.ZPL^FO20,10^FN2^FS^XZ",
        "^XA^FO0,0^FD先頭^FS^XFR:A.ZPL^FS^FN1^FDかな^FS",
        "^XFR:B.ZPL^FS^CI0^FN2^FDé^FS^XZ"
    );
    let actual = zpl_text(source.as_bytes(), true);
    assert_eq!(actual[..2], ["先頭", "かな"]);
    assert_eq!(actual[2], zpl_text(source.as_bytes(), false)[2]);
}

#[test]
fn zpl_display_code_pages_decode_both_literal_and_hex_bytes() {
    for (ci, encoded, expected) in [
        (13, b"Caf\x82 \xe1 \xf5".as_slice(), "Café ß §"),
        (13, b"\xc3\xa9", "├®"),
        (15, b"\x83\x5c\x81\x5b\x83\x58", "ソース"),
        (27, b"\x801.99 / caf\xe9", "€1.99 / café"),
        (27, b"\xc3\xa9", "Ã©"),
        (28, b"\xc3\xa9", "é"),
        (31, b"\xa3\xf3\x64\x9f", "Łódź"),
        (33, b"\xd2\xee\xe2\xe0\xf0", "Товар"),
        (34, b"\xc1\xc2\xc3", "ΑΒΓ"),
        (35, b"\xdd\xfe", "İş"),
        (36, b"\xe0\xe1\xe2", "אבג"),
    ] {
        let raw = [format!("^XA^CI{ci}^FD").as_bytes(), encoded, b"^FS^XZ"].concat();
        let escaped: String = encoded.iter().map(|c| format!("_{c:02X}")).collect();
        let hex = format!("^XA^CI{ci}^FH^FD{escaped}^FS^XZ");
        for unicode in [false, true] {
            assert_eq!(zpl_text(&raw, unicode), [expected], "raw {ci}");
            assert_eq!(
                zpl_text(hex.as_bytes(), unicode),
                [expected],
                "escaped {ci}"
            );
        }
    }
}

#[test]
fn zpl_wide_text_decodes_before_block_controls_and_after_field_recall() {
    for (ci, le) in [(29, false), (30, true)] {
        let bytes: Vec<_> = r"特价\&A€"
            .encode_utf16()
            .flat_map(|unit| {
                if le {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                }
            })
            .collect();
        let escaped: String = bytes.iter().map(|c| format!("_{c:02X}")).collect();
        let job = format!("^XA^CI{ci}^FB220,2^FH^FD{escaped}^FS^XZ");
        let recall = format!(
            "^XA^DFR:C.ZPL^CI{ci}^FB220,2^FN1^FS^XZ^XA^XFR:C.ZPL^FS^FN1^FH^FD{escaped}^FS^XZ"
        );
        for input in [job, recall] {
            assert_eq!(zpl_text(input.as_bytes(), false), ["特价\nA€"], "ci {ci}");
        }
    }
    let jp = b"^XA^CI15^FB300,2^FH^FD_83_5C_81_5B_83_58\\&A^FS^XZ";
    assert_eq!(zpl_text(jp, false), ["ソース\nA"]);
}

#[test]
fn tspl_codepages_apply_to_text_and_block_without_swallowing_the_closing_quote() {
    for (page, data, expected) in [
        ("850", b"Caf\x82".as_slice(), "Café"),
        ("866", b"\x8c", "М"),
        ("932", b"\x83\x5c", "ソ"),
        ("949", b"\xc7\xd1", "한"),
        ("950", b"\xa5\x5c", "功"),
        ("1250", b"\xa3", "Ł"),
        ("1251", b"\xc0", "А"),
        ("1252", b"\x80\xff", "€ÿ"),
        ("1253", b"\xc1", "Α"),
        ("1254", b"\xdd", "İ"),
        ("1255", b"\xe0", "א"),
        ("1256", b"\xc7", "ا"),
        ("1257", b"\xc0", "Ą"),
        ("1258", b"\xd0", "Đ"),
        ("8859-1", b"\xa4", "¤"),
        ("8859-15", b"\xa4", "€"),
    ] {
        let source = [
            format!("CODEPAGE {page}\nTEXT 4,5,\"3\",0,1,1,\"").as_bytes(),
            data,
            b"\"\nBLOCK 10,40,120,80,\"3\",0,1,1,\"",
            data,
            b"\"\nPRINT 1\n",
        ]
        .concat();
        let (_, fmt) = format_source(&source, Some(Language::Tspl));
        for job in [&source, &fmt] {
            let labels = Language::Tspl.parse(job, 8).unwrap();
            let actual = labels[0].elements.iter().map(text).collect::<Vec<_>>();
            assert_eq!(actual, [expected, expected], "{page}");
        }
    }
}

#[test]
fn cpcl_codepages_decode_ordinary_and_multiline_commands() {
    for (page, data, expected) in [
        ("BIG5", b"\xa5\x5c".as_slice(), "功"),
        ("CHINA", b"\xb2\xe8", "茶"),
        ("JAPAN", b"\xb2\xe8", "茶"),
        ("KOREA", b"\xb2\xe8", "茶"),
        ("JAPAN-S", b"\x83\x5c\xb6\xc5", "ソｶﾅ"),
        ("VIETNAM", "Cà phê sữa".as_bytes(), "Cà phê sữa"),
        ("CP850", b"Caf\x82", "Café"),
        ("CP874", b"\xa1", "ก"),
        ("LATIN9", b"\xa4", "€"),
    ] {
        let source = [
            format!("! 0 203 203 300 1\nCOUNTRY {page}\nT 7 0 5 5 ").as_bytes(),
            data,
            b"\nML 32 T 7 0 5 50\n",
            data,
            b"\nENDML\nPRINT\n",
        ]
        .concat();
        let labels = Language::Cpcl.parse(&source, 8).unwrap();
        let actual = labels[0].elements.iter().map(text).collect::<Vec<_>>();
        assert_eq!(actual, [expected, expected], "{page}");
    }
}

#[test]
fn epl_and_tspl_select_dos_pages_by_different_identifiers() {
    for (index, (page, expected)) in [
        (437, "Éÿ¢óΣ"),
        (850, "Éÿøóõ"),
        (852, "ÉśŤóń"),
        (860, "ÉÌ¢óΣ"),
        (863, "É¤¢óΣ"),
        (865, "ÉÿøóΣ"),
        (857, "Éİøóõ"),
        (861, "ÉýøóΣ"),
        (862, "נר¢óΣ"),
        (855, "љўЏбС"),
        (866, "РШЫвф"),
        (737, "Ραδλϊ"),
        (851, "ΊΏάόκ"),
        (869, "ΊΏάόκ"),
    ]
    .into_iter()
    .enumerate()
    {
        for (lang, head, tail) in [
            (
                Language::Epl,
                format!("I8,{index},001\nN\nA0,0,0,2,1,1,N,\""),
                "\"\nP1\n",
            ),
            (
                Language::Tspl,
                format!("CODEPAGE {page}\nTEXT 0,0,\"3\",0,1,1,\""),
                "\"\nPRINT 1\n",
            ),
        ] {
            let job = [head.as_bytes(), b"\x90\x98\x9b\xa2\xe4", tail.as_bytes()].concat();
            let labels = lang.parse(&job, 8).unwrap();
            assert_eq!(text(&labels[0].elements[0]), expected, "{lang:?} {page}");
        }
    }
    let job = b"CODEPAGE 864\nTEXT 0,0,\"3\",0,1,1,\"20%\x9d\"\nPRINT 1";
    assert_eq!(
        text(&Language::Tspl.parse(job, 8).unwrap()[0].elements[0]),
        "20٪ﻻ"
    );
}

#[test]
fn national_replacements_follow_escapes_and_respect_text_boundaries() {
    let epl =
        b"I7,2,001\nN\nA20,20,0,1,1,1,N,\"[\\\\]\"\nI8,A,001\nA10,50,0,1,1,1,N,\"[9\x80]\"\nP1";
    let tspl = b"CODEPAGE GER\nBLOCK 0,0,128,120,\"3\",0,1,1,\"[\\]\\[R]\\[L]~\"\nPRINT 1";
    let cpcl=b"! 0 200 200 300 1\nCHAR-SET GERMANY\nT 0 0 20 20 [\\]\nCOUNTRY UK\nML 30 T 7 0 20 60\n#12~\nENDML\nPRINT";
    for (language, source, expected) in [
        (Language::Epl, epl.as_slice(), vec!["ÄÖÜ", "[9€]"]),
        (Language::Tspl, tspl.as_slice(), vec!["ÄÖÜ\nß"]),
        (Language::Cpcl, cpcl.as_slice(), vec!["ÄÖÜ", "£12¯"]),
    ] {
        let (_, formatted) = format_source(source, Some(language));
        for bytes in [source, &formatted] {
            let labels = language.parse(bytes, 8).unwrap();
            let found = labels[0].elements.iter().map(text).collect::<Vec<_>>();
            assert_eq!(found, expected, "{language:?}");
        }
    }
}

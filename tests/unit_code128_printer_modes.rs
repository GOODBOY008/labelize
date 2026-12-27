//! EPL2 B (pp. 53–57) and CPCL for Link-OS BARCODE (pp. 40–42).
use labelize::{format_source, parse_labels, render_png, Language, RenderOptions};
use rxing::{helpers::detect_in_luma, BarcodeFormat, RXingResult};

fn epl(kind: &str, expr: &[u8]) -> Vec<u8> {
    [
        format!("N\nB40,20,0,{kind},2,4,80,N,").as_bytes(),
        expr,
        b"\nP1\n",
    ]
    .concat()
}

fn cpcl(kind: &str, data: &[u8]) -> Vec<u8> {
    [
        format!("! 0 200 200 160 1\r\nBARCODE  {kind} 2 1 80 40 20 ").as_bytes(),
        data,
        b"\r\nPRINT\r\n",
    ]
    .concat()
}

fn scan(language: Language, job: &[u8], format: BarcodeFormat) -> RXingResult {
    let (_, formatted) = format_source(job, Some(language));
    let options = RenderOptions {
        width_mm: Some(120.0),
        height_mm: Some(20.0),
        language: Some(language),
        ..Default::default()
    };
    let out = render_png(&formatted, options).unwrap();
    let img = image::load_from_memory(&out.bytes).unwrap().into_luma8();
    let (w, h) = img.dimensions();
    detect_in_luma(img.into_raw(), w, h, Some(format)).unwrap()
}

#[test]
fn explicit_subsets_override_the_automatic_numeric_optimization() {
    for (suffix, words) in [
        ("A", &[103, 17, 18, 19, 20, 21, 22][..]),
        ("B", &[104, 17, 18, 19, 20, 21, 22]),
        ("C", &[105, 12, 34, 56]),
        ("", &[105, 12, 34, 56]),
    ] {
        for (language, job) in [
            (Language::Epl, epl(&format!("1{suffix}"), b"\"123456\"")),
            (Language::Cpcl, cpcl(&format!("128{suffix}"), b"123456")),
        ] {
            let scan = scan(language, &job, BarcodeFormat::CODE_128);
            assert_eq!(scan.getText(), "123456");
            assert_eq!(
                &scan.getRawBytes()[..words.len()],
                words,
                "{language:?} {suffix}"
            );
        }
    }
}

#[test]
fn mobile_control_bytes_are_not_decoded_as_utf8() {
    for (kind, bytes, expected) in [
        ("128A", b"ABC\x87\x88\x89DEF".as_slice(), "ABC\0\n\rDEF"),
        ("128B", b"ab\x82\x01cd", "ab\x01cd"),
        ("128C", b"1234\x84xy", "1234xy"),
        ("128E", b"a\x87z", "a\0z"),
        ("128A", b"ABC\x83\x31\x32\x33\x34", "ABC1234"),
    ] {
        let result = scan(Language::Cpcl, &cpcl(kind, bytes), BarcodeFormat::CODE_128);
        assert_eq!(result.getText(), expected, "{kind}");
    }
    for kind in ["UCCEAN128", "UCCEAN128E"] {
        let job = cpcl(kind, b"\x86010950110153000310ABC\x8621SN9");
        let result = scan(Language::Cpcl, &job, BarcodeFormat::CODE_128);
        assert_eq!(result.getText(), "010950110153000310ABC21SN9");
        assert_eq!(
            result.getRawBytes().iter().filter(|&&w| w == 102).count(),
            2
        );
    }
}

#[test]
fn function_expressions_and_eight_bit_latching() {
    for (kind, expr, text, words) in [
        (
            "1C",
            b"FCN1\"1234\"FCN1\"56\"".as_slice(),
            "123456",
            &[105, 102, 12, 34, 102, 56][..],
        ),
        (
            "1B",
            b"\"FCN1\"FCN3\"A\"",
            "FCN1A",
            &[104, 38, 35, 46, 17, 96, 33],
        ),
        ("1B", b"\"B\"FCN4\"A\"", "BÁ", &[104, 34, 100, 33]),
        (
            "1",
            b"\"A\xe1\xe2Z\"",
            "AáâZ",
            &[104, 33, 100, 65, 100, 66, 58],
        ),
        (
            "1B",
            b"\"\xe1\xe2\xe3\xe4\xe5Z\"",
            "áâãäåZ",
            &[104, 100, 100, 65, 66, 67, 68, 69, 100, 58],
        ),
    ] {
        let result = scan(Language::Epl, &epl(kind, expr), BarcodeFormat::CODE_128);
        assert_eq!(result.getText(), text, "{expr:?}");
        assert_eq!(&result.getRawBytes()[..words.len()], words);
    }
}

#[test]
fn disallowed_controls_and_wrong_subsets_fail_at_parse_time() {
    for (language, job) in [
        (Language::Epl, epl("1A", b"\"lower\"")),
        (Language::Epl, epl("1B", b"FCN4\"\xe1\"")),
        (Language::Epl, epl("1C", b"\"12\"FCN2\"34\"")),
        (Language::Cpcl, cpcl("128C", b"12\x8134")),
        (Language::Cpcl, cpcl("128C", b"12XY")),
        (Language::Cpcl, cpcl("128B", b"abc\x87")),
    ] {
        assert!(parse_labels(language, &job, 8).is_err(), "{job:?}");
    }
}

#[test]
fn mobile_full_ascii_code39_escapes_the_shift_characters() {
    let scan39 = |kind| scan(Language::Cpcl, &cpcl(kind, b"a+!"), BarcodeFormat::CODE_39);
    assert_eq!(scan39("F39").getText(), "+A/K/A");
    let checked = scan39("F39C");
    assert!(checked.getText().starts_with("+A/K/A"));
    assert_eq!(checked.getText().len(), 7);
}

fn dpl(kind: char, data: &str) -> Vec<u8> {
    format!("\x02L\rm\r1{kind}4210000750050{data}\rE\r").into_bytes()
}

#[test]
fn dpl_template_values_are_literal_code128_data() {
    use labelize::{PrintTemplate, TemplateValues};
    let body = dpl('e', "{{v}}");
    let offset = body.windows(5).position(|w| w == b"{{v}}").unwrap();
    let mut input =
        format!("LABELIZE-TPL/1 dpl US-ASCII\n{offset} 5 1 code128 line -\n\n").into_bytes();
    input.extend(body);
    let template = PrintTemplate::load(Language::Dpl, &input).unwrap();
    for value in [
        "A>8^~_", "BABC", "C12345", "A", "B", "C", "000123", "SO-00042", "&A&B&C&D", "A&E&F&G",
        "A&&G&Z&", "a!&Gb_~",
    ] {
        let values = TemplateValues::from([("v".into(), value.into())]);
        let job = template.fill(&values).unwrap();
        assert_eq!(
            scan(Language::Dpl, &job, BarcodeFormat::CODE_128).getText(),
            value,
            "{value}"
        );
    }
}

#[test]
fn datamax_selectors_switches_and_control_alphabet() {
    for (input, expected, start) in [
        ("ATEST&B123", "TEST123", 103),
        ("AABC`a{~", "ABC\0\x01\x1b\x1e", 103),
        ("BABC`a{~", "ABC`a{~", 104),
        ("BAB&CaCD", "AB\x01CD", 104),
        ("Babc&D1234&EXY", "abc1234XY", 104),
        ("C12345", "12345", 105),
        ("C&G0112&FABC", "0112ABC", 105),
    ] {
        let result = scan(Language::Dpl, &dpl('e', input), BarcodeFormat::CODE_128);
        assert_eq!(result.getText(), expected, "{input}");
        assert_eq!(result.getRawBytes()[0], start);
        if input == "ATEST&B123" {
            assert_eq!(result.getRawBytes()[5], 97);
        }
    }
}

#[test]
fn datamax_random_weight_keeps_the_entire_gs1_record() {
    // Datamax I & W Class Programmer's Manual, pp. 113–114. The printed
    // Q and S samples decode with the ]C1 identifier and these exact digits.
    let weight = "01100736750292601193042032020018002110123456";
    for (kind, data, expected) in [
        ('q', "0123456789012345678", "01234567890123456789"),
        ('s', weight, weight),
    ] {
        let result = scan(Language::Dpl, &dpl(kind, data), BarcodeFormat::CODE_128);
        assert_eq!(result.getText(), expected);
        assert_eq!(&result.getRawBytes()[..2], &[105, 102]);
    }
    for (kind, data) in [
        ('s', "1234"),
        ('s', "123456789012345678901234567890123X"),
        ('e', "C123X"),
    ] {
        assert!(parse_labels(Language::Dpl, &dpl(kind, data), 8).is_err());
    }
}

#[test]
fn epl_ucc_ean_accepts_delimiters_or_explicit_function_codes() {
    let mut baseline = None;
    for expr in [
        b"\"(10)LOT\x06(21)1234\"".as_slice(),
        b"FCN1\"10LOT\"FCN1\"211234\"",
        b"\"10LOT\"FCN1\"211234\"",
    ] {
        let result = scan(Language::Epl, &epl("1E", expr), BarcodeFormat::CODE_128);
        assert_eq!(result.getText(), "10LOT211234");
        let words = result.getRawBytes();
        assert_eq!(words[1], 102);
        assert_eq!(words.iter().filter(|&&w| w == 102).count(), 2);
        assert_eq!(baseline.get_or_insert_with(|| words.to_vec()), words);
    }
    let raw = scan(
        Language::Epl,
        &epl("1A", b"\"A\x06Z\""),
        BarcodeFormat::CODE_128,
    );
    assert_eq!(raw.getText(), "A\x06Z");
}

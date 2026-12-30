//! Datestamps use each printer's syntax and one pinned job instant.
use labelize::elements::LabelElement;
use labelize::job::{prepare, JobOptions};
use labelize::{format_source, Language};
use Language::{Cpcl, Dpl, Tspl};

fn values(lang: Language, data: &[u8]) -> Vec<String> {
    let run = |data: &[u8]| {
        let job = prepare(
            data,
            &JobOptions {
                language: Some(lang),
                clock_unix_ms: Some(0),
                ..Default::default()
            },
        )
        .unwrap();
        job.pages()
            .iter()
            .flat_map(|page| {
                page.label().elements.iter().filter_map(|el| match el {
                    LabelElement::Text(t) => Some(t.text.clone()),
                    LabelElement::Barcode128(b) => Some(b.data.clone()),
                    LabelElement::BarcodeQr(b) => Some(b.data.clone()),
                    LabelElement::BarcodeDatamatrix(b) => Some(b.data.clone()),
                    LabelElement::BarcodePdf417(b) => Some(b.data.clone()),
                    LabelElement::BarcodeAztec(b) => Some(b.data.clone()),
                    LabelElement::Maxicode(b) => Some(b.data.clone()),
                    _ => None,
                })
            })
            .collect::<Vec<_>>()
    };
    let expected = run(data);
    let formatted = format_source(data, Some(lang)).1;
    assert_eq!(run(&formatted), expected);
    expected
}

#[test]
fn shared_clock_inserts_the_epoch_in_each_printers_own_format() {
    assert_eq!(
        values(
            Cpcl,
            b"! 0 200 200 300 1\r\nT 7 0 10 10 !<DATE\r\nT 7 0 10 45 !<TIME\r\nPRINT\r\n"
        ),
        ["01-01-1970", "00:00:00"]
    );
    let job = b"CLS\nTEXT 10,10,\"3\",0,1,1,@DATE+\"/\"+@MONTH+\"/\"+@YEAR\n\
                TEXT 10,45,\"3\",0,1,1,@DAY\nPRINT 1\n";
    assert_eq!(values(Tspl, job), ["01/01/70", "5"]);
    assert_eq!(
        values(
            Dpl,
            b"\x02L\r121100001000100\x02TBCD GHI PQ, RSTU VW:Za:gh\rE\r"
        ),
        ["THU JAN 01, 1970 00:00:00"]
    );
}

#[test]
fn tspl_rtc_assignment_and_quoted_tokens_are_distinct() {
    let data = br#"@YEAR="24"
@MONTH="02"
@DATE="29"
@HOUR = "18"
@MINUTE="06"
@SECOND="09"
CLS
TEXT 20,20,"3",0,1,1,"@YEAR = " + @YEAR + ", " + @DAY
BLOCK 20,60,450,70,"3",0,1,1,0,"Time " + @HOUR + ":" + @MINUTE + ":" + @SECOND
BARCODE 20,140,"128",70,0,0,2,2,"LOT-" + @YEAR + @MONTH + @DATE
QRCODE 20,230,M,4,A,0,"@DATE/" + @DATE
PRINT 1
CLS
TEXT 20,20,"3",0,1,1,"@HOUR + @MINUTE"
PRINT 1"#;
    assert_eq!(
        values(Tspl, data),
        [
            "@YEAR = 24, 5",
            "Time 18:06:09",
            "LOT-240229",
            "@DATE/29",
            "@HOUR + @MINUTE"
        ]
    );
}

#[test]
fn cpcl_utility_clock_changes_apply_only_to_substitution_tokens() {
    let data = b"! U1 SET-DATE 02-29-2024\r\n! U1 SET-TIME 16:30:05\r\n\
                 ! 0 200 200 320 1\r\nTEXT 7 0 10 20 Best by !<DATE\r\n\
                 BARCODE 128 1 1 50 20 70 !<TIME\r\nT 7 0 15 150 !<DATEBOOK\r\nPRINT\r\n\
                 ! U1 SET-DATE 02-29-2023\r\n! 0 200 200 200 1\r\nT 7 0 10 20 !<DATE\r\nPRINT\r\n";
    assert_eq!(
        values(Cpcl, data),
        ["Best by 02-29-2024", "16:30:05", "!<DATEBOOK", "02-29-2024"]
    );
}

#[test]
fn cpcl_block_rows_use_the_same_utility_clock_as_inline_fields() {
    let data = b"! U1 SET-DATE 02-29-2024\r\n! U1 SET-TIME 16:30:05\r\n\
                 ! 0 200 200 800 1\r\nML 20 TEXT 7 0 10 10\r\n\
                 Use by !<DATE\r\n!<time\r\n!<DATEBOOK\r\nENDML\r\n\
                 CONCAT 10 90\r\n7 0 0 !<TIME\r\nENDCONCAT\r\n\
                 B QR 10 140 M 2 U 4\r\nMA,!<TIME\r\nENDQR\r\n\
                 B PDF-417 10 280\r\nWhen\r\n!<DATE\r\nENDPDF\r\n\
                 B AZTEC 10 420\r\n!<DATE\r\nENDAZTEC\r\n\
                 B DATAMATRIX 10 540 S 200\r\nAt \r\n!<TIME\r\nENDDATAMATRIX\r\n\
                 B MAXICODE 10 670\r\nPOST 02886\r\nMSG !<DATE\r\nENDMAXICODE\r\nPRINT\r\n";
    assert_eq!(
        values(Cpcl, data),
        [
            "Use by 02-29-2024",
            "16:30:05",
            "!<DATEBOOK",
            "16:30:05",
            "16:30:05",
            "When\n02-29-2024",
            "02-29-2024",
            "At 16:30:05",
            "001840028860000[)>\x1e\x1d02-29-2024"
        ]
    );
}

#[test]
fn dpl_adjusted_clock_clamps_month_end_and_leaves_original_clock_unchanged() {
    let data =
        b"\x02A3013120241645000\r\x02L\rtM0001\r121100001000100Use by \x02DGHI PQ, RSTU\x02 UTC\r\
        121100002000100\x02TBCD EF-PQ-TU XY:Za bc def\r\
        tW-0001\r121100003000100\x02DRSTU-EF-PQ\r\
        tY0001\r121100004000100\x02DRSTU-EF-PQ\r\
        tD0001\r1E1205005000100LOT\x02DRSTUEFPQ\rE\r";
    assert_eq!(
        values(Dpl, data),
        [
            "Use by FEB 29, 2024 UTC",
            "WED 01-31-24 04:45 PM 031",
            "2024-01-24",
            "2025-01-31",
            "LOT20240201"
        ]
    );
}

#[test]
fn counted_payloads_remain_opaque_to_rtc_expansion() {
    for (lang, data, expected) in [
        (
            Tspl,
            b"CLS\nBITMAP 0,0,1,5,0,@YEAR\nPRINT 1\n".as_slice(),
            b"@YEAR".as_slice(),
        ),
        (
            Cpcl,
            b"! 0 200 200 80 1\r\nCG 1 6 10 10 !<DATE\r\nPRINT\r\n",
            b"!<DATE",
        ),
    ] {
        let pages = lang.parse(data, 8).unwrap();
        let [LabelElement::GraphicField(g)] = &pages[0].elements[..] else {
            panic!("expected one graphic")
        };
        assert_eq!(g.data, expected);
    }
}

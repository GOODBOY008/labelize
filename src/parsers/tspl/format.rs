//! TSPL source formatter: normalize commands one per line without touching
//! binary payloads.
//!
//! The formatter uses the parser's payload boundaries for `BITMAP`, counted `AZTEC` and
//! `PDF417 L<len>`. It copies the raw data byte-for-byte, including any
//! embedded line breaks.

use super::parser::{
    bitmap_hex_payload_end, bitmap_payload_start, command_args, first_token_end, parse_i32_arg,
    pdf417_raw_layout, scan_plain_command,
};
use crate::parsers::text_encoding::TextEncoding;

/// Format TSPL source as raw bytes (BITMAP payloads are not UTF-8). Never
/// fails — malformed lines are passed through unchanged rather than rejected.
pub fn format_tspl(data: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(data.len() + 8);
    let mut idx = 0usize;
    let mut encoding = TextEncoding::default();

    while idx < data.len() {
        while idx < data.len() && data[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx >= data.len() {
            break;
        }

        let line_start = idx;
        let token_end = first_token_end(data, line_start);
        let token = String::from_utf8_lossy(&data[line_start..token_end]).to_uppercase();

        if token == "DOWNLOAD" {
            let Ok(file) = super::download::layout(data, token_end) else {
                out.extend_from_slice(&data[line_start..]);
                break;
            };
            out.extend_from_slice(&data[line_start..file.payload.end]);
            out.push(b'\n');
            idx = file.payload.end;
            continue;
        }
        if token == "AZTEC" {
            let Ok(input) = super::aztec::split(data, token_end) else {
                // All remaining bytes may be payload. An added newline
                // could turn a truncated field into a complete one.
                out.extend_from_slice(&data[line_start..]);
                break;
            };
            out.extend_from_slice(&data[line_start..input.end]);
            out.push(b'\n');
            idx = input.end;
            continue;
        }

        // BITMAP: complete hex line or `row_bytes * height` raw bytes, verbatim.
        if token == "BITMAP"
            && let Some(payload_start) = bitmap_payload_start(data, line_start)
        {
            let header = String::from_utf8_lossy(&data[line_start..payload_start]).to_string();
            let args = command_args(&header, "BITMAP");
            if args.len() >= 4 {
                let row_bytes = parse_i32_arg(&args[2]).unwrap_or(1).max(1) as usize;
                let height = parse_i32_arg(&args[3]).unwrap_or(1).max(1) as usize;
                let payload_end = bitmap_hex_payload_end(data, payload_start, row_bytes * height)
                    .unwrap_or_else(|| {
                        payload_start
                            .saturating_add(row_bytes * height)
                            .min(data.len())
                    });
                out.extend_from_slice(&data[line_start..payload_end]);
                out.push(b'\n');
                idx = payload_end;
                continue;
            }
        }

        // Copy command and counted payload verbatim, including embedded EOLs.
        if matches!(token.as_str(), "PDF417" | "MPDF417") {
            match pdf417_raw_layout(data, line_start) {
                Ok(Some(raw)) => {
                    out.extend_from_slice(&data[line_start..raw.end]);
                    out.push(b'\n');
                    idx = raw.end;
                    continue;
                }
                Err(_) => {
                    // With an incomplete count, the rest of the stream can all
                    // be payload. Preserve it, including whitespace and EOLs.
                    out.extend_from_slice(&data[line_start..]);
                    break;
                }
                Ok(None) => {}
            }
        }

        // Plain command line (may span physical lines inside quotes).
        let line_end = scan_plain_command(data, line_start, &token, &mut encoding);
        let line = trim_tspl_line(&data[line_start..line_end]);
        if !line.is_empty() {
            out.extend_from_slice(line);
            out.push(b'\n');
        }
        idx = line_end;
    }

    out
}

fn trim_tspl_line(raw: &[u8]) -> &[u8] {
    let mut start = 0;
    let mut end = raw.len();
    while start < end && raw[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && raw[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    &raw[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_whitespace_and_blank_runs() {
        let formatted = format_tspl(b"SIZE 101.6 mm,152.4 mm\r\n\r\n\r\nCLS\r\nTEXT 40,40,\"3\",0,1,1,\"HI\"\r\nPRINT 1\r\n");
        assert_eq!(
            String::from_utf8_lossy(&formatted),
            "SIZE 101.6 mm,152.4 mm\nCLS\nTEXT 40,40,\"3\",0,1,1,\"HI\"\nPRINT 1\n"
        );
    }

    #[test]
    fn bitmap_payload_is_byte_exact() {
        // 1 byte per row, 2 rows: payload deliberately contains \n, spaces
        // and non-UTF-8 bytes — none of them may be touched or re-decoded.
        let payload: [u8; 2] = [0x80, b'\n'];
        let mut src = b"SIZE 60 mm,30 mm\nCLS\nBITMAP 10,10,1,2,0,".to_vec();
        src.extend_from_slice(&payload);
        src.extend_from_slice(b"\nPRINT 1\n");

        let formatted = format_tspl(&src);
        let expected_prefix = b"SIZE 60 mm,30 mm\nCLS\nBITMAP 10,10,1,2,0,";
        assert!(formatted.starts_with(expected_prefix));
        let after_header = &formatted[expected_prefix.len()..];
        assert_eq!(&after_header[..2], &payload, "payload preserved byte-exact");
        assert!(formatted.ends_with(b"\nPRINT 1\n"));
    }

    #[test]
    fn bitmap_hex_and_binary_payloads_round_trip() {
        use crate::elements::label_element::LabelElement;
        use crate::parsers::tspl::parser::TsplParser;

        for payload in [
            b"FF 00\taB 7f \t".as_slice(),
            b"FF00aB7f",
            b"ABCD",
            b"AB\nC",
            b"\x80\r\x00\xff",
        ] {
            let mut src = b"BITMAP 0,0,2,2,0,".to_vec();
            src.extend_from_slice(payload);
            src.extend_from_slice(b"\r\nPRINT 1\r\nCLS\r\nBAR 0,0,1,1\r\nPRINT 1\r\n");
            let formatted = format_tspl(&src);
            let mut expected = b"BITMAP 0,0,2,2,0,".to_vec();
            expected.extend_from_slice(payload);
            expected.extend_from_slice(b"\nPRINT 1\nCLS\nBAR 0,0,1,1\nPRINT 1\n");
            assert_eq!(formatted, expected);
            assert_eq!(
                format_tspl(&formatted),
                formatted,
                "formatting is idempotent"
            );
            let before = TsplParser::new().parse(&src).unwrap();
            let after = TsplParser::new().parse(&formatted).unwrap();
            assert_eq!(before.len(), 2);
            assert_eq!(after.len(), 2);
            let LabelElement::GraphicField(a) = &before[0].elements[0] else {
                panic!("expected bitmap")
            };
            let LabelElement::GraphicField(b) = &after[0].elements[0] else {
                panic!("expected bitmap")
            };
            assert_eq!(a.data, b.data);
        }
    }

    #[test]
    fn formatted_output_parses_equivalently() {
        use crate::parsers::tspl::parser::TsplParser;
        let src = b"SIZE 101.6 mm,152.4 mm\nCLS\nTEXT 40,40,\"3\",0,1,1,\"HI\"\nBARCODE 40,120,\"128\",90,1,0,2,3,\"12345\"\nPRINT 1\n";
        let before = TsplParser::with_dpmm(8).parse(src).unwrap();
        let after = TsplParser::with_dpmm(8).parse(&format_tspl(src)).unwrap();
        assert_eq!(before.len(), after.len());
        assert_eq!(before[0].elements.len(), after[0].elements.len());
    }
}

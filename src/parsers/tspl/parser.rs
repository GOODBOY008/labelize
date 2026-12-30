//! TSPL/TSC frontend: compiles TSPL commands into the shared IR.
//!
//! TSPL is a line-command language like EPL, with raw-data commands
//! (`BITMAP`, counted `AZTEC` and `PDF417 …,L<len>`) whose payloads are consumed by byte
//! cursor rather than parsed as lines. BITMAP also accepts a complete line
//! of hex text as a compatibility extension.
//! State is minimal: label reference /
//! shift offsets, the inverted flag from `DIRECTION`, and the physical
//! label size from `SIZE` (carried on `LabelInfo::label_*_mm` — entry
//! points fall back to it behind explicit user overrides).
//!
//! Semantics follow #13 (littlecxm's TSPL implementation) with the open
//! questions listed in the PR description; unknown or ambiguous syntax
use super::super::retail::Retail;
/// errors out instead of silently misrendering.
use super::{aztec, download, quoted};
use crate::elements::barcode_128::{Barcode128, Barcode128WithData};
use crate::elements::barcode_2of5::{Barcode2of5, Barcode2of5WithData};
use crate::elements::barcode_39::{Barcode39, Barcode39WithData};
use crate::elements::barcode_datamatrix::{
    BarcodeDatamatrix, BarcodeDatamatrixWithData, DatamatrixRatio,
};
mod pdf417;
use crate::elements::barcode_qr::{BarcodeQr, BarcodeQrWithData, QrErrorCorrectionLevel};
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_block::FieldBlock;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::graphic_box::GraphicBox;
use crate::elements::graphic_circle::GraphicCircle;
use crate::elements::graphic_ellipse::GraphicEllipse;
use crate::elements::graphic_field::{GraphicField, GraphicFieldFormat, GraphicFieldMode};
use crate::elements::invert_region::InvertRegion;
use crate::elements::label_element::LabelElement;
use crate::elements::label_info::LabelInfo;
use crate::elements::label_position::LabelPosition;
use crate::elements::line_color::LineColor;
use crate::elements::reverse_print::ReversePrint;
use crate::elements::text_alignment::TextAlignment;
use crate::elements::text_field::TextField;
use crate::elements::text_flow::{TextFit, TextFlow, TextOrigin};
use crate::parsers::graphics;
use crate::parsers::text_encoding::TextEncoding;

pub struct TsplParser {
    dpmm: i32,
}

impl Default for TsplParser {
    fn default() -> Self {
        Self { dpmm: 8 }
    }
}

impl TsplParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Printer resolution for `SIZE` dot-dimension conversion (TSPL is
    /// dot-native; the default 8 dpmm matches the render options default).
    pub fn with_dpmm(dpmm: i32) -> Self {
        Self { dpmm: dpmm.max(1) }
    }

    /// Parse TSPL data into one [`LabelInfo`] per `PRINT` block. Per-label
    /// physical dimensions from `SIZE` land on `LabelInfo::label_width_mm` /
    /// `label_height_mm`.
    pub fn parse(&self, tspl_data: &[u8]) -> Result<Vec<LabelInfo>, String> {
        self.parse_with_policy(
            tspl_data,
            Default::default(),
            &mut crate::job::Trace::default(),
        )
    }

    pub(crate) fn parse_with_policy(
        &self,
        tspl_data: &[u8],
        policy: crate::parsers::ParsePolicy,
        trace: &mut crate::job::Trace,
    ) -> Result<Vec<LabelInfo>, String> {
        let mut offset = 0;
        let mut state = TsplState::new();
        let mut clock = super::clock::Clock::new(trace.timestamp());
        let mut labels = Vec::new();

        // Execute each command before scanning the next. A counted field
        // failing in a later format must not erase the preceding page count.
        while offset < tspl_data.len() {
            if tspl_data[offset].is_ascii_whitespace() {
                offset += 1;
                continue;
            }
            let start = offset;
            trace.cursor.opened.get_or_insert(start);
            trace.cursor.page = Some(labels.len() + 1);
            let (command, end) = read_command(
                tspl_data,
                start,
                &mut state.encoding,
                &mut clock,
                trace.enabled,
            )
            .map_err(|error| trace.cursor.scan_error(error, tspl_data, start))?;
            trace.cursor.at(Some(labels.len() + 1), start..end);
            offset = end;
            let before_fields = state.elements.len();
            let barcode = matches!(
                &command,
                TsplCommand::Aztec { .. } | TsplCommand::Qr { .. } | TsplCommand::Pdf417 { .. }
            );
            match command {
                TsplCommand::Download(file) => file
                    .store(tspl_data, &mut state.images)
                    .map_err(|e| trace.cursor.command_error(e))?,
                TsplCommand::Line(line) => {
                    let before = labels.len();
                    self.parse_line(&line, &mut state, &mut labels, policy, trace, end)?;
                    if trace.enabled && labels.len() > before {
                        state.record_media(trace.page(before));
                    }
                }
                TsplCommand::Aztec { args, data } => {
                    let position = state.position(args[0], args[1]);
                    state.elements.push(aztec::element(&args, data, position)?);
                }
                TsplCommand::Bitmap { header, data } => {
                    self.parse_bitmap(&header, data, &mut state)?
                }
                TsplCommand::Pdf417 { header, data } => {
                    pdf417::parse(&header, data, &mut state, self.dpmm)?
                }
                TsplCommand::Qr { header, data } => parse_qrcode(&header, data, &mut state)?,
            }
            if barcode {
                trace.remember(labels.len(), before_fields..state.elements.len());
                trace.barcode_result(state.elements.len() > before_fields);
            }
        }

        trace.check_barcodes(labels.len() + 1)?;
        if !state.elements.is_empty() {
            if policy.require_complete {
                trace.cursor.unfinished(
                    "PRINT",
                    labels.len() + 1,
                    tspl_data.len()..tspl_data.len(),
                );
                return Err("Incomplete TSPL label: missing PRINT".into());
            }
            policy.check_count(labels.len() + 1, trace)?;
            trace.finish(labels.len()..labels.len() + 1, tspl_data.len());
            if trace.enabled {
                state.record_media(trace.page(labels.len()));
            }
            labels.push(state.take_label());
        }

        Ok(labels)
    }

    fn parse_line(
        &self,
        line: &str,
        state: &mut TsplState,
        labels: &mut Vec<LabelInfo>,
        policy: crate::parsers::ParsePolicy,
        trace: &mut crate::job::Trace,
        end: usize,
    ) -> Result<(), String> {
        let line = line.trim();
        if line.is_empty() {
            return Ok(());
        }

        let name = command_name(line);
        match name.as_str() {
            "SIZE" => parse_size(line, state, self.dpmm),
            "DIRECTION" => parse_direction(line, state),
            "REFERENCE" => parse_reference(line, state),
            "SHIFT" => parse_shift(line, state),
            "CLS" => {
                if !state.elements.is_empty() || trace.omitted_barcode.is_some() {
                    trace.cursor.opened = trace.cursor.bytes.as_ref().map(|r| r.start);
                }
                // CLS clears the drawing buffer. SET COUNTER can legally
                // precede it and applies to later PRINT commands.
                state.elements.clear();
                trace.discard_commands(labels.len());
                trace.omitted_barcode = None;
                Ok(())
            }
            "SET"
                if line
                    .split_whitespace()
                    .nth(1)
                    .is_some_and(|word| word.eq_ignore_ascii_case("COUNTER")) =>
            {
                trace.persistent_counter();
                Ok(())
            }
            "PRINT" => {
                trace.check_barcodes(labels.len() + 1)?;
                let first = labels.len();
                if !state.elements.is_empty() {
                    trace.sets(&line[name.len()..], 999_999_999);
                    trace.commit_batch(labels.len(), policy)?;
                    labels.push(state.take_label());
                }
                trace.finish(first..labels.len(), end);
                Ok(())
            }
            "TEXT" | "BLOCK" => {
                let start = state.elements.len();
                parse_text(line, &name, state, self.dpmm)?;
                if trace.track_fields {
                    trace.remember(labels.len(), start..state.elements.len());
                }
                Ok(())
            }
            "BAR" => parse_bar(line, state),
            "BOX" => parse_box(line, state),
            "DIAGONAL" => parse_diagonal(line, state),
            "CIRCLE" => parse_circle(line, state),
            "ELLIPSE" => parse_ellipse(line, state),
            "ERASE" => parse_region_box(line, state, LineColor::White, false),
            "REVERSE" => parse_reverse_region(line, state),
            "BARCODE" | "DMATRIX" => {
                let before = state.elements.len();
                if name == "BARCODE" {
                    parse_barcode(line, state)?;
                } else {
                    parse_dmatrix(line, state)?;
                }
                trace.remember(labels.len(), before..state.elements.len());
                trace.barcode_result(state.elements.len() > before);
                Ok(())
            }
            "PUTPCX" | "PUTBMP" | "PUTPNG" => {
                let args = command_args(line, &name);
                let [x, y, file, ..] = args.as_slice() else {
                    return Err(format!("TSPL {name} requires x, y and filename"));
                };
                if name == "PUTBMP" && args.get(3).is_some_and(|v| !v.is_empty() && v != "1") {
                    return Err("TSPL PUTBMP supports monochrome output only".into());
                }
                let position = state.position(
                    parse_i32_arg(x).ok_or("Invalid image x")?,
                    parse_i32_arg(y).ok_or("Invalid image y")?,
                );
                let image = download::recall(&mut state.images, file)
                    .map_err(|e| trace.cursor.command_error(e))?;
                state
                    .elements
                    .push(LabelElement::GraphicField(graphics::field(image, position)));
                Ok(())
            }
            "KILL" => download::kill(&mut state.images, &command_args(line, &name))
                .map_err(|e| trace.cursor.command_error(e)),
            _ => Ok(()),
        }
    }

    fn parse_bitmap(
        &self,
        header: &str,
        data: Vec<u8>,
        state: &mut TsplState,
    ) -> Result<(), String> {
        let args = command_args(header, "BITMAP");
        if args.len() < 5 {
            return Err(format!(
                "TSPL BITMAP command requires at least 5 parameters, got {}",
                args.len()
            ));
        }

        let x = parse_i32_arg(&args[0]).unwrap_or(0);
        let y = parse_i32_arg(&args[1]).unwrap_or(0);
        let row_bytes = parse_i32_arg(&args[2]).unwrap_or(1).max(1);
        let height = parse_i32_arg(&args[3]).unwrap_or(1).max(1);
        // Mode: 0 overwrite, 1 OR, 2 XOR.
        let mode = match parse_i32_arg(&args[4]).unwrap_or(0) {
            1 => GraphicFieldMode::Or,
            2 => GraphicFieldMode::Xor,
            _ => GraphicFieldMode::Overwrite,
        };
        let total_bytes = row_bytes * height;

        state
            .elements
            .push(LabelElement::GraphicField(GraphicField {
                reverse_print: ReversePrint::default(),
                position: state.position(x, y),
                format: GraphicFieldFormat::Raw,
                data_bytes: total_bytes,
                total_bytes,
                row_bytes,
                data,
                magnification_x: 1,
                magnification_y: 1,
                mode,
                // TSC BITMAP prints cleared bits.
                zero_bits_black: true,
            }));
        Ok(())
    }
}

struct TsplState {
    images: graphics::ImageStore,
    encoding: TextEncoding,
    elements: Vec<LabelElement>,
    reference_x: i32,
    reference_y: i32,
    shift_x: i32,
    shift_y: i32,
    changed: [bool; 2],
    label_width_mm: Option<f64>,
    label_height_mm: Option<f64>,
    inverted: bool,
    mirrored: bool,
}

impl TsplState {
    fn new() -> Self {
        Self {
            elements: Vec::new(),
            encoding: TextEncoding::default(),
            images: graphics::ImageStore::default(),
            reference_x: 0,
            reference_y: 0,
            shift_x: 0,
            shift_y: 0,
            changed: [false; 2],
            label_width_mm: None,
            label_height_mm: None,
            inverted: false,
            mirrored: false,
        }
    }

    fn position(&self, x: i32, y: i32) -> LabelPosition {
        LabelPosition {
            x: x.saturating_add(self.reference_x),
            y: y.saturating_add(self.reference_y),
            ..Default::default()
        }
    }

    fn record_media(&mut self, meta: &mut crate::job::PageTrace) {
        meta.width_inherited = !self.changed[0];
        meta.height_inherited = !self.changed[1];
        self.changed = [false; 2];
    }

    fn take_label(&mut self) -> LabelInfo {
        // REFERENCE belongs to the field. SHIFT moves the entire buffer
        // at print time, including regions that invert the finished page.
        let mut elements = std::mem::take(&mut self.elements);
        if self.shift_x != 0 || self.shift_y != 0 {
            for position in elements.iter_mut().filter_map(LabelElement::position_mut) {
                position.translate(self.shift_x, self.shift_y);
            }
        }
        LabelInfo {
            mirrored: self.mirrored,
            print_width: 0,
            inverted: self.inverted,
            label_width_mm: self.label_width_mm,
            label_height_mm: self.label_height_mm,
            elements,
        }
    }
}

enum TsplCommand {
    Download(download::Download),
    Line(String),
    Aztec { args: Vec<i32>, data: Vec<u8> },
    Bitmap { header: String, data: Vec<u8> },
    Pdf417 { header: String, data: Vec<u8> },
    Qr { header: String, data: Vec<u8> },
}

fn read_command(
    data: &[u8],
    line_start: usize,
    encoding: &mut TextEncoding,
    clock: &mut super::clock::Clock,
    require_counted_data: bool,
) -> Result<(TsplCommand, usize), crate::job::ScanError> {
    use crate::job::ScanError;
    let token_end = first_token_end(data, line_start);
    let token = String::from_utf8_lossy(&data[line_start..token_end]).to_uppercase();

    if token == "DOWNLOAD" {
        let file = download::layout(data, token_end)?;
        let end = file.payload.end;
        return Ok((TsplCommand::Download(file), end));
    }
    if token == "AZTEC" {
        let input = aztec::split(data, token_end)?;
        return Ok((
            TsplCommand::Aztec {
                data: input.payload(),
                args: input.args,
            },
            input.end,
        ));
    }

    if token == "BITMAP" {
        let payload_start = bitmap_payload_start(data, line_start)
            .ok_or_else(|| "TSPL BITMAP command missing bitmap data separator".to_string())?;
        let header = String::from_utf8_lossy(&data[line_start..payload_start]).to_string();
        let args = command_args(&header, "BITMAP");
        if args.len() < 4 {
            return Err(format!(
                "TSPL BITMAP command requires at least 4 size parameters, got {}",
                args.len()
            )
            .into());
        }
        // A guessed length would treat bytes inside the bitmap as syntax.
        // File rendering keeps the historical one-dot fallback.
        let dimension = |arg: &str| match parse_i32_arg(arg) {
            Some(n) if n > 0 => Ok(n as usize),
            _ if require_counted_data => Err("TSPL BITMAP requires positive dimensions"),
            _ => Ok(1),
        };
        let row_bytes = dimension(&args[2])?;
        let height = dimension(&args[3])?;
        let data_len = row_bytes
            .checked_mul(height)
            .filter(|&size| size <= i32::MAX as usize)
            .ok_or(ScanError::Limit(
                "TSPL BITMAP dimensions exceed the supported byte count",
            ))?;
        let (payload_end, payload) =
            if let Some(end) = bitmap_hex_payload_end(data, payload_start, data_len) {
                let mut decoded = Vec::with_capacity(data_len);
                let mut digits = data[payload_start..end]
                    .iter()
                    .filter(|b| b.is_ascii_hexdigit())
                    .map(|&b| {
                        if b.is_ascii_digit() {
                            b - b'0'
                        } else {
                            b.to_ascii_lowercase() - b'a' + 10
                        }
                    });
                while let (Some(hi), Some(lo)) = (digits.next(), digits.next()) {
                    decoded.push((hi << 4) | lo);
                }
                (end, decoded)
            } else {
                if require_counted_data && data_len > data.len() - payload_start {
                    return Err(ScanError::Truncated(
                        "TSPL BITMAP data shorter than declared",
                    ));
                }
                let end = payload_start.saturating_add(data_len).min(data.len());
                (end, data[payload_start..end].to_vec())
            };
        return Ok((
            TsplCommand::Bitmap {
                header,
                data: payload,
            },
            payload_end,
        ));
    }

    if token == "MPDF417" {
        return Err("unsupported TSPL command MPDF417".into());
    }

    // PDF417 with an `L<len>` option: the expression is the next
    // <len> raw bytes (which may span lines), so it must be consumed here
    // like BITMAP data instead of being re-parsed as commands.
    if token == "PDF417"
        && let Some(raw) = pdf417_raw_layout(data, line_start)?
    {
        let header = String::from_utf8_lossy(&data[line_start..raw.header_end]).into_owned();
        return Ok((
            TsplCommand::Pdf417 {
                header,
                data: data[raw.payload].to_vec(),
            },
            raw.end,
        ));
    }

    let idx = scan_plain_command(data, line_start, &token, encoding);
    let bytes = &data[line_start..idx];
    if bytes.starts_with(b"@") {
        clock.assign(bytes)?;
    }
    if token == "QRCODE" || token == "PDF417" {
        let (header, data) = barcode_payload(&clock.expand(bytes)?)?;
        return Ok((
            if token == "QRCODE" {
                TsplCommand::Qr { header, data }
            } else {
                TsplCommand::Pdf417 { header, data }
            },
            idx,
        ));
    }
    let line = if matches!(token.as_str(), "TEXT" | "BLOCK") {
        let text = encoding
            .decode(bytes)
            .map_err(|e| format!("TSPL {token}: {e}"))?;
        match clock.expand(text.as_bytes())? {
            std::borrow::Cow::Borrowed(_) => text.into_owned(),
            std::borrow::Cow::Owned(bytes) => {
                String::from_utf8(bytes).map_err(|_| "Invalid TSPL text expression")?
            }
        }
    } else if matches!(token.as_str(), "BARCODE" | "DMATRIX") {
        String::from_utf8_lossy(&clock.expand(bytes)?).into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    Ok((TsplCommand::Line(line), idx))
}

/// Restrict the supported names to printer code pages. In particular
/// ISO Latin-1 preserves bytes 80–9F, unlike the browser 1252 alias.
fn code_page(page: &[u8]) -> TextEncoding {
    use encoding_rs::*;
    match page {
        b"936" => TextEncoding::Gbk,
        b"932" => TextEncoding::Page(SHIFT_JIS),
        b"949" => TextEncoding::Page(EUC_KR),
        b"950" => TextEncoding::Page(BIG5),
        [a @ b'0'..=b'9', b @ b'0'..=b'9', c @ b'0'..=b'9'] => TextEncoding::dos(
            u16::from(a - b'0') * 100 + u16::from(b - b'0') * 10 + u16::from(c - b'0'),
        ),
        [_, _, _] => [
            "USA", "BRI", "GER", "FRE", "DAN", "ITA", "SPA", "SWE", "SWI",
        ]
        .iter()
        .position(|name| page.eq_ignore_ascii_case(name.as_bytes()))
        .map_or(TextEncoding::Unspecified, TextEncoding::national),
        b"8859-1" => TextEncoding::Latin1,
        [b'1', b'2', b'5', b'0'..=b'8'] => TextEncoding::Page(
            [
                WINDOWS_1250,
                WINDOWS_1251,
                WINDOWS_1252,
                WINDOWS_1253,
                WINDOWS_1254,
                WINDOWS_1255,
                WINDOWS_1256,
                WINDOWS_1257,
                WINDOWS_1258,
            ][usize::from(page[3] - b'0')],
        ),
        [b'8', b'8', b'5', b'9', b'-', b'2'..=b'9'] | b"8859-10" | b"8859-15" => {
            let label = [b"iso-".as_slice(), page].concat();
            Encoding::for_label(&label).map_or(TextEncoding::Unspecified, TextEncoding::Page)
        }
        _ if page.eq_ignore_ascii_case(b"UTF-8") || page.eq_ignore_ascii_case(b"UTF8") => {
            TextEncoding::Utf8
        }
        _ => TextEncoding::Unspecified,
    }
}

/// Scan the same plain-command boundaries during parsing and formatting.
/// A multi-byte character ending in 0x5C cannot start a quote escape.
pub(super) fn scan_plain_command(
    data: &[u8],
    start: usize,
    command: &str,
    encoding: &mut TextEncoding,
) -> usize {
    if matches!(command, "TEXT" | "BLOCK") {
        return quoted::command_line_end_with(data, start, |tail| match *encoding {
            TextEncoding::Gbk => TextEncoding::Gbk.gb_char_len(tail).unwrap_or(1),
            TextEncoding::Page(p)
                if p == encoding_rs::SHIFT_JIS
                    && matches!(
                        tail,
                        [0x81..=0x9f | 0xe0..=0xfc, 0x40..=0x7e | 0x80..=0xfc, ..]
                    ) =>
            {
                2
            }
            TextEncoding::Page(p)
                if p == encoding_rs::BIG5
                    && matches!(tail, [0x81..=0xfe, 0x40..=0x7e | 0xa1..=0xfe, ..]) =>
            {
                2
            }
            _ => 1,
        });
    }
    let end = if super::parses_arguments(command.as_bytes()) {
        quoted::command_line_end_with(data, start, |_| 1)
    } else {
        // A quote in a comment or unparsed device command has no field to open.
        data[start..]
            .iter()
            .position(|b| matches!(b, b'\r' | b'\n'))
            .map_or(data.len(), |len| start + len)
    };
    if command == "CODEPAGE" {
        let page = data[start + command.len()..end].trim_ascii();
        *encoding = code_page(page);
    }
    end
}

pub(super) fn first_token_end(data: &[u8], start: usize) -> usize {
    let mut idx = start;
    while idx < data.len() && !data[idx].is_ascii_whitespace() {
        idx += 1;
    }
    idx
}

pub(super) fn bitmap_payload_start(data: &[u8], start: usize) -> Option<usize> {
    let mut commas = 0usize;
    let mut idx = start;
    while idx < data.len() {
        if data[idx] == b',' {
            commas += 1;
            if commas == 5 {
                return Some(idx + 1);
            }
        }
        if matches!(data[idx], b'\r' | b'\n') {
            return None;
        }
        idx += 1;
    }
    None
}

/// Recognize the hex-text compatibility form only when the entire payload
/// line has exactly two hex digits per declared byte (spaces/tabs allowed).
/// A raw bitmap can itself consist of ASCII hex digits or contain CR/LF:
/// short, odd, overlong or mixed runs must retain the binary byte cursor.
/// In particular, never pad/truncate an apparent hex line or accept a hex
/// prefix followed by another command. The formatter shares this boundary
/// check without allocating a decoded bitmap just to preserve source bytes.
pub(super) fn bitmap_hex_payload_end(
    data: &[u8],
    start: usize,
    expected_bytes: usize,
) -> Option<usize> {
    let expected_digits = expected_bytes.checked_mul(2)?;
    if expected_digits == 0 || data.len().saturating_sub(start) < expected_digits {
        return None;
    }
    let mut digits = 0;
    let mut end = start;
    while end < data.len() && !matches!(data[end], b'\r' | b'\n') {
        match data[end] {
            b'0'..=b'9' | b'A'..=b'F' | b'a'..=b'f' => {
                digits += 1;
                if digits > expected_digits {
                    return None;
                }
            }
            b' ' | b'\t' => {}
            _ => return None,
        }
        end += 1;
    }
    (digits == expected_digits).then_some(end)
}

fn command_name(line: &str) -> String {
    line.split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase()
}

pub(super) fn command_args(line: &str, name: &str) -> Vec<String> {
    let rest = line.get(name.len()..).unwrap_or("").trim_start();
    split_tspl_args(rest)
}

/// Match the quote and escape grammar used by the formatter. The last
/// argument can contain arbitrary bytes, including commas and invalid UTF-8.
fn barcode_payload(line: &[u8]) -> Result<(String, Vec<u8>), String> {
    let mut start = 0;
    loop {
        let end = quoted::argument_end(line, start);
        if end == line.len() {
            break;
        }
        start = end + 1;
    }
    let header =
        std::str::from_utf8(&line[..start.checked_sub(1).ok_or("missing barcode payload")?])
            .map_err(|_| "invalid TSPL barcode header")?;
    let value = line[start..].trim_ascii();
    let raw = value
        .strip_prefix(b"\"")
        .and_then(|s| s.strip_suffix(b"\""))
        .unwrap_or(value);
    Ok((header.to_owned(), quoted::decode(raw)))
}

fn split_tspl_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    if input.is_empty() {
        return args;
    }
    let mut start = 0;
    loop {
        let end = quoted::argument_end(input.as_bytes(), start);
        args.push(clean_arg(&input[start..end]));
        if end == input.len() {
            break;
        }
        start = end + 1;
    }
    args
}

fn clean_arg(arg: &str) -> String {
    let arg = arg.trim();
    let data = arg
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(arg);
    // Decoding replaces ASCII escape sequences with one ASCII byte.
    String::from_utf8(quoted::decode(data.as_bytes())).expect("quote escapes preserve UTF-8")
}

pub(super) fn parse_i32_arg(arg: &str) -> Option<i32> {
    arg.trim().parse::<f64>().ok().map(|v| v.round() as i32)
}

pub(super) fn parse_f64_arg(arg: &str) -> Option<f64> {
    arg.trim().parse::<f64>().ok()
}

fn parse_size(line: &str, state: &mut TsplState, dpmm: i32) -> Result<(), String> {
    let args = command_args(line, "SIZE");
    if args.is_empty() {
        return Err("TSPL SIZE command requires at least a width".to_string());
    }
    if let Some(width) = parse_dimension_mm(&args[0], dpmm) {
        state.label_width_mm = Some(width);
        state.changed[0] = true;
    }
    if let Some(height_arg) = args.get(1)
        && let Some(height) = parse_dimension_mm(height_arg, dpmm)
    {
        state.label_height_mm = Some(height);
        state.changed[1] = true;
    }
    Ok(())
}

/// `SIZE` dimensions are annotated (`100 mm`, `812 dot`, bare = inches per
/// TSC); convert to millimeters at `dpmm`.
fn parse_dimension_mm(arg: &str, dpmm: i32) -> Option<f64> {
    let value_text: String = arg
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    let value = parse_f64_arg(&value_text)?;
    let lower = arg.trim().to_ascii_lowercase();
    if lower.ends_with("mm") {
        Some(value)
    } else if lower.ends_with("dot") || lower.ends_with("dots") {
        Some(value / dpmm.max(1) as f64)
    } else {
        Some(value * 25.4)
    }
}

fn parse_direction(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "DIRECTION");
    if let Some(v @ (0 | 1)) = args.first().and_then(|arg| arg.parse::<u8>().ok()) {
        state.inverted = v == 0;
        state.mirrored = args.get(1).is_some_and(|arg| arg == "1");
    }
    Ok(())
}

fn parse_reference(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "REFERENCE");
    if let Some(v) = args.first().and_then(|arg| parse_i32_arg(arg)) {
        state.reference_x = v;
    }
    if let Some(v) = args.get(1).and_then(|arg| parse_i32_arg(arg)) {
        state.reference_y = v;
    }
    Ok(())
}

fn parse_shift(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "SHIFT");
    match args.as_slice() {
        [y] => {
            state.shift_y = parse_i32_arg(y).unwrap_or(0);
        }
        [x, y, ..] => {
            state.shift_x = parse_i32_arg(x).unwrap_or(0);
            state.shift_y = parse_i32_arg(y).unwrap_or(0);
        }
        _ => {}
    }
    Ok(())
}

fn parse_text(line: &str, name: &str, state: &mut TsplState, dpmm: i32) -> Result<(), String> {
    let args = command_args(line, name);
    let bounded = name == "BLOCK";
    let font_idx = if bounded { 4 } else { 2 };
    let minimum = font_idx + 5;
    if args.len() < minimum {
        return Err(format!(
            "TSPL {name} command requires at least {minimum} parameters, got {}",
            args.len()
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let font_id = &args[font_idx];
    let orientation = tspl_rotation(&args[font_idx + 1]);
    let font = super::fonts::text_font(
        font_id,
        orientation,
        &args[font_idx + 2],
        &args[font_idx + 3],
        dpmm,
    )?;
    let opts = &args[minimum - 1..args.len() - 1];
    let mut flow = TextFlow {
        origin: TextOrigin::TopLeft,
        cell: super::fonts::emulated_cell(&font),
        ..Default::default()
    };
    let mut text = args.last().unwrap().clone();
    let (alignment, block) = if bounded {
        let size = |s: &str| {
            parse_i32_arg(s)
                .filter(|&n| n > 0)
                .ok_or("TSPL BLOCK requires a positive width and height")
        };
        let width = size(&args[2])?;
        let height = size(&args[3])?;
        let gap = opts.first().and_then(|s| parse_i32_arg(s)).unwrap_or(0);
        let alignment = match opts.get(1).map(|s| tspl_alignment(s)) {
            Some(FieldAlignment::Right) => TextAlignment::Right,
            Some(FieldAlignment::Center) => TextAlignment::Center,
            _ => TextAlignment::Left,
        };
        if opts.get(2).is_some_and(|s| parse_i32_arg(s) == Some(1)) {
            flow.fit = TextFit::Shrink;
        }
        // CR, LF and CRLF each select one new line, including encoded
        // breaks inside a quoted argument. Ordinary TEXT has no such escapes.
        text = text
            .replace(r"\[R]", "\r")
            .replace(r"\[L]", "\n")
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let pitch = (font.height + f64::from(gap)).max(1.);
        let block = FieldBlock {
            max_width: width,
            max_height: Some(height),
            max_lines: (f64::from(height) / pitch).ceil() as i32,
            line_spacing: gap,
            alignment,
            wrap_long_words: true,
            ..Default::default()
        };
        (FieldAlignment::Left, Some(block))
    } else {
        (
            opts.first()
                .map_or(FieldAlignment::Left, |s| tspl_alignment(s)),
            None,
        )
    };
    if !text.is_empty() {
        state.elements.push(LabelElement::Text(TextField {
            flow,
            reverse_print: ReversePrint::default(),
            font,
            position: state.position(x, y),
            alignment,
            text: state.encoding.display(text),
            block,
        }));
    }
    Ok(())
}

fn tspl_alignment(arg: &str) -> FieldAlignment {
    match parse_i32_arg(arg).unwrap_or(0) {
        2 => FieldAlignment::Center,
        3 => FieldAlignment::Right,
        _ => FieldAlignment::Left,
    }
}

fn parse_bar(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "BAR");
    if args.len() < 4 {
        return Err(format!(
            "TSPL BAR command requires 4 parameters, got {}",
            args.len()
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let width = parse_i32_arg(&args[2]).unwrap_or(1).max(1);
    let height = parse_i32_arg(&args[3]).unwrap_or(1).max(1);
    state.elements.push(LabelElement::GraphicBox(filled_box(
        state,
        x,
        y,
        width,
        height,
        LineColor::Black,
        false,
    )));
    Ok(())
}

fn parse_box(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "BOX");
    if args.len() < 5 {
        return Err(format!(
            "TSPL BOX command requires at least 5 parameters, got {}",
            args.len()
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let x_end = parse_i32_arg(&args[2]).unwrap_or(x);
    let y_end = parse_i32_arg(&args[3]).unwrap_or(y);
    let thickness = parse_i32_arg(&args[4]).unwrap_or(1).max(1);
    let radius = args
        .get(5)
        .and_then(|arg| parse_i32_arg(arg))
        .unwrap_or(0)
        .max(0);
    let (left, top) = (x.min(x_end), y.min(y_end));
    state.elements.push(LabelElement::GraphicBox(GraphicBox {
        reverse_print: ReversePrint::default(),
        position: state.position(left, top),
        width: x.max(x_end).saturating_sub(left).max(thickness),
        height: y.max(y_end).saturating_sub(top).max(thickness),
        border_thickness: thickness,
        corner_rounding: -radius,
        line_color: LineColor::Black,
    }));
    Ok(())
}

fn parse_diagonal(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "DIAGONAL");
    let [x1, y1, x2, y2, thickness] = args.as_slice() else {
        return Err("TSPL DIAGONAL requires two endpoints and a thickness".into());
    };
    let number = |arg: &str| parse_i32_arg(arg).ok_or("Invalid TSPL DIAGONAL coordinate");
    let (x1, y1, x2, y2) = (number(x1)?, number(y1)?, number(x2)?, number(y2)?);
    let position = state.position(x1.min(x2), y1.min(y2));
    state.elements.push(super::super::graphics::segment(
        position,
        (x1, y1),
        (x2, y2),
        number(thickness)?.max(1),
    ));
    Ok(())
}

fn parse_circle(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "CIRCLE");
    if args.len() < 4 {
        return Err(format!(
            "TSPL CIRCLE command requires 4 parameters, got {}",
            args.len()
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let diameter = parse_i32_arg(&args[2]).unwrap_or(1).max(1);
    let thickness = parse_i32_arg(&args[3]).unwrap_or(1).max(1);
    state
        .elements
        .push(LabelElement::GraphicCircle(GraphicCircle {
            reverse_print: ReversePrint::default(),
            position: state.position(x, y),
            circle_diameter: diameter,
            border_thickness: thickness,
            line_color: LineColor::Black,
        }));
    Ok(())
}

fn parse_ellipse(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "ELLIPSE");
    if args.len() < 5 {
        return Err(format!(
            "TSPL ELLIPSE command requires 5 parameters, got {}",
            args.len()
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let width = parse_i32_arg(&args[2]).unwrap_or(1).max(1);
    let height = parse_i32_arg(&args[3]).unwrap_or(1).max(1);
    let thickness = parse_i32_arg(&args[4]).unwrap_or(1).max(1);
    state
        .elements
        .push(LabelElement::GraphicEllipse(GraphicEllipse {
            reverse_print: ReversePrint::default(),
            position: state.position(x, y),
            width,
            height,
            border_thickness: thickness,
            line_color: LineColor::Black,
        }));
    Ok(())
}

fn parse_region_box(
    line: &str,
    state: &mut TsplState,
    color: LineColor,
    reverse: bool,
) -> Result<(), String> {
    let name = command_name(line);
    let args = command_args(line, &name);
    if args.len() < 4 {
        return Err(format!(
            "TSPL {} command requires 4 parameters, got {}",
            name,
            args.len()
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let width = parse_i32_arg(&args[2]).unwrap_or(1).max(1);
    let height = parse_i32_arg(&args[3]).unwrap_or(1).max(1);
    state.elements.push(LabelElement::GraphicBox(filled_box(
        state, x, y, width, height, color, reverse,
    )));
    Ok(())
}

/// `REVERSE x,y,width,height` — print-time region inversion (the TSPL
/// manual documents white-on-black text in the area). Modeled as the neutral
/// InvertRegion element the renderer applies after drawing.
fn parse_reverse_region(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "REVERSE");
    if args.len() < 4 {
        return Err(format!(
            "TSPL REVERSE command requires 4 parameters, got {}",
            args.len()
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let width = parse_i32_arg(&args[2]).unwrap_or(1).max(1);
    let height = parse_i32_arg(&args[3]).unwrap_or(1).max(1);
    state
        .elements
        .push(LabelElement::InvertRegion(InvertRegion {
            position: state.position(x, y),
            width,
            height,
        }));
    Ok(())
}

fn filled_box(
    state: &TsplState,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    color: LineColor,
    reverse: bool,
) -> GraphicBox {
    GraphicBox {
        reverse_print: ReversePrint { value: reverse },
        position: state.position(x, y),
        width,
        height,
        border_thickness: width.min(height).max(1),
        corner_rounding: 0,
        line_color: color,
    }
}

fn parse_barcode(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "BARCODE");
    if args.len() < 9 {
        return Err(format!(
            "TSPL BARCODE command requires at least 9 parameters, got {}",
            args.len()
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let code_type = args[2].trim().to_ascii_uppercase();
    let height = parse_i32_arg(&args[3]).unwrap_or(1).max(1);
    let human_readable = parse_i32_arg(&args[4]).unwrap_or(0);
    let line = human_readable > 0;
    // TSC BARCODE parameter 5: 1 = left, 2 = center, 3 = right (anything
    // else centers, matching the reference renderer's default).
    let line_alignment = match human_readable {
        1 => FieldAlignment::Left,
        3 => FieldAlignment::Right,
        _ => FieldAlignment::Center,
    };
    let orientation = tspl_rotation(&args[5]);
    let narrow = parse_i32_arg(&args[6]).unwrap_or(1).max(1);
    let wide = parse_i32_arg(&args[7]).unwrap_or(narrow).max(narrow);
    let (alignment, content_idx) = if args.len() >= 10 {
        (tspl_alignment(&args[8]), 9)
    } else {
        (FieldAlignment::Left, 8)
    };
    let data = args[content_idx].clone();
    let mut position = state.position(x, y);
    let width_ratio = (wide as f64 / narrow as f64).max(1.0);

    let retail = match code_type.as_str() {
        "EAN13" => Some((Retail::Ean13, 0)),
        "EAN13+2" => Some((Retail::Ean13, 2)),
        "EAN13+5" => Some((Retail::Ean13, 5)),
        "EAN8" => Some((Retail::Ean8, 0)),
        "EAN8+2" => Some((Retail::Ean8, 2)),
        "EAN8+5" => Some((Retail::Ean8, 5)),
        "UPCA" => Some((Retail::Upca, 0)),
        "UPCA+2" => Some((Retail::Upca, 2)),
        "UPCA+5" | "UPA+5" => Some((Retail::Upca, 5)),
        "UPCE" => Some((Retail::Upce { check_digit: true }, 0)),
        "UPCE+2" => Some((Retail::Upce { check_digit: true }, 2)),
        "UPCE+5" | "UPE+5" => Some((Retail::Upce { check_digit: true }, 5)),
        _ => None,
    };
    let field = |position| super::super::linear::LinearField {
        position,
        orientation,
        module: narrow,
        height,
        ratio: width_ratio,
        caption: line.then_some(line_alignment),
    };
    if let Some((kind, extra)) = retail {
        // Anchor the primary and add-on together, before rotation puts
        // either component first on the page.
        let width = kind.dot_width(narrow, extra)?;
        super::barcode::align(&mut position, orientation, alignment, width);
        state
            .elements
            .extend(kind.elements(field(position), data, extra)?);
        return Ok(());
    }

    let mut element = match code_type.as_str() {
        "128" | "128M" | "EAN128" | "EAN128M" | "EAN14" => {
            let (mode, codewords, data) = super::barcode::code128(&code_type, data)?;
            LabelElement::Barcode128(Barcode128WithData {
                caption_style: Default::default(),
                reverse_print: ReversePrint::default(),
                barcode: Barcode128 {
                    orientation,
                    height,
                    line,
                    line_above: false,
                    check_digit: false,
                    mode,
                },
                width: narrow,
                position,
                line_alignment,
                codewords,
                data,
            })
        }
        "39" | "39C" | "39S" => LabelElement::Barcode39(Barcode39WithData {
            caption_style: Default::default(),
            reverse_print: ReversePrint::default(),
            barcode: Barcode39 {
                orientation,
                height,
                line,
                line_above: false,
                check_digit: code_type == "39C",
            },
            width: narrow,
            width_ratio,
            position,
            line_alignment,
            // PLUS printers switch to Full ASCII when the basic alphabet
            // cannot represent the field. 39S always uses the basic set.
            data: if code_type != "39S"
                && data.bytes().any(|c| {
                    !c.is_ascii_uppercase() && !c.is_ascii_digit() && !b" -.$/+%".contains(&c)
                }) {
                super::super::linear::full_code39(&data)?
            } else {
                data
            },
        }),
        // Plain interleaved data already consists of complete digit pairs.
        "25" if data.is_empty()
            || !data.len().is_multiple_of(2)
            || !data.bytes().all(|b| b.is_ascii_digit()) =>
        {
            return Err("TSPL BARCODE 25 requires an even number of decimal digits".into());
        }
        "25C" if data.len().is_multiple_of(2) || !data.bytes().all(|b| b.is_ascii_digit()) => {
            return Err("TSPL BARCODE 25C requires an odd number of decimal digits".into());
        }
        "ITF14" if !matches!(data.len(), 13 | 14) || !data.bytes().all(|b| b.is_ascii_digit()) => {
            return Err("TSPL ITF14 requires thirteen digits or a complete GTIN-14".into());
        }
        "ITF14"
            if data.len() == 14
                && !data.ends_with(crate::barcodes::code128::gs1_mod10_check(&data[..13])) =>
        {
            return Err("TSPL ITF14 check digit does not match its data".into());
        }
        // ITF14 bearer bars are not modeled.
        "25" | "25C" | "ITF14" => LabelElement::Barcode2of5(Barcode2of5WithData {
            caption_style: Default::default(),
            check_handling: if code_type == "ITF14" && data.len() == 14 {
                crate::elements::barcode_2of5::CheckDigitHandling::Supplied
            } else {
                Default::default()
            },
            reverse_print: ReversePrint::default(),
            barcode: Barcode2of5 {
                orientation,
                height,
                line,
                line_above: false,
                check_digit: code_type != "25",
            },
            width: narrow,
            width_ratio,
            position,
            line_alignment,
            data,
        }),
        "CODA" => field(position).codabar(&data, false)?,
        _ => {
            use crate::elements::barcode_symbol::{BarcodeKind::*, PostalCode};
            let kind = match code_type.as_str() {
                "93" => Code93,
                "11" => Code11 {
                    checks: if data.len() <= 10 { 1 } else { 2 },
                },
                "25I" => Industrial2of5,
                "25S" => Standard2of5,
                "MSI" => Msi { check: b'A' },
                "MSIC" => Msi { check: b'B' },
                "PLESSEY" => Plessey,
                "POST" if matches!(data.len(), 5 | 9 | 11) => Postal(PostalCode::Postnet),
                "POST" => return Err("TSPL POST requires 5, 9 or 11 digits".into()),
                "PLANET" => Postal(PostalCode::Planet),
                _ => return Err(format!("unsupported TSPL barcode type {}", code_type)),
            };
            field(position).symbol(kind, &data)?
        }
    };

    if alignment != FieldAlignment::Left {
        let (position, width) = super::super::linear::measure(&mut element)?;
        super::barcode::align(position, orientation, alignment, width);
    }
    state.elements.push(element);
    Ok(())
}

/// `DMATRIX x,y,width,height,[c#,x#,r#,a#,row,col,]"content"` — width/height
/// are the expected symbol area and stay advisory: the manual's result
/// figure prints the x-less example as an 18×18 symbol of ~72 dots inside a
/// 400×400 request, so the symbol is never scaled to fill the area. `x#` is
/// the module size in dots (default 4, from that same figure: 70 measured
/// dots / 18 modules), `c#` the escape control character in decimal (only
/// active when present), `r#` rotation, `a#` 0 square (default) / 1
/// rectangle, and the bare numeric pair is the symbol size in the manual's
/// row,col order. The content is passed through raw.
fn parse_dmatrix(line: &str, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "DMATRIX");
    if args.len() < 5 {
        return Err(format!(
            "TSPL DMATRIX command requires at least 5 parameters, got {}",
            args.len()
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let content = args.last().cloned().unwrap_or_default();
    if content.is_empty() {
        return Ok(());
    }

    let mut orientation = FieldOrientation::Normal;
    // TSC default module size in dots (no stated default in the manual;
    // 4 is calibrated from its example figure).
    let mut module_size = 4i32;
    let mut escape = 0u8;
    let mut ratio = DatamatrixRatio::Square;
    let mut rows = 0i32;
    let mut columns = 0i32;
    let mut size_pair: Vec<i32> = Vec::new();
    for option in &args[4..args.len() - 1] {
        let token = option.trim();
        let Some(first) = token.chars().next() else {
            continue;
        };
        match first {
            'r' | 'R' => {
                if let Ok(deg) = token[1..].parse::<i32>() {
                    orientation = match deg {
                        90 => FieldOrientation::Rotated90,
                        180 => FieldOrientation::Rotated180,
                        270 => FieldOrientation::Rotated270,
                        _ => FieldOrientation::Normal,
                    };
                }
            }
            'c' | 'C' => {
                if let Ok(code) = token[1..].parse::<u8>() {
                    escape = code;
                }
            }
            'a' | 'A' => {
                if token[1..].trim() == "1" {
                    ratio = DatamatrixRatio::Rectangular;
                }
            }
            'x' | 'X' => {
                if let Ok(n) = token[1..].parse::<i32>() {
                    module_size = n;
                }
            }
            digit if digit.is_ascii_digit() => {
                if let Ok(n) = token.parse::<i32>() {
                    size_pair.push(n);
                }
            }
            _ => {}
        }
    }
    if size_pair.len() >= 2 {
        rows = size_pair[0];
        columns = size_pair[1];
    }

    state
        .elements
        .push(LabelElement::BarcodeDatamatrix(BarcodeDatamatrixWithData {
            reverse_print: ReversePrint::default(),
            barcode: BarcodeDatamatrix {
                orientation,
                height: module_size.max(1),
                quality: 200,
                columns,
                rows,
                format: 6,
                escape,
                ratio: Some(ratio),
            },
            position: state.position(x, y),
            data: content,
            data_bytes: None,
        }));
    Ok(())
}

fn parse_qrcode(line: &str, content: Vec<u8>, state: &mut TsplState) -> Result<(), String> {
    let args = command_args(line, "QRCODE");
    if args.len() < 6 {
        return Err(format!(
            "TSPL QRCODE command requires at least 7 parameters, got {}",
            args.len() + 1
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    // TSC QRCODE default error-correction level is M; unknown characters
    // fall back to M as well (see apply path below).
    let level = args[2].chars().next().unwrap_or('M').to_ascii_uppercase();
    let magnification = parse_i32_arg(&args[3]).unwrap_or(1).clamp(1, 10);
    let orientation = tspl_rotation(&args[5]);
    if content.is_empty() {
        return Ok(());
    }

    let mut barcode = BarcodeQr::new(magnification, orientation);
    let mut justification = 0;
    let mut max_side = None;
    for option in &args[6..] {
        match option.trim().as_bytes() {
            [b'S' | b's', digit @ b'0'..=b'7'] => barcode.encoding.mask = Some(*digit - b'0'),
            [b'J' | b'j', digit @ b'1'..=b'9'] => justification = i32::from(*digit - b'1'),
            [b'X' | b'x', ..] => {
                max_side = option[1..].trim().parse::<i32>().ok().filter(|v| *v > 0)
            }
            _ => {}
        }
    }
    let content = if args[4].eq_ignore_ascii_case("M") {
        use super::super::qr_segments::{manual, SegmentInput};
        let parsed = manual(&content, Some(b'!'), SegmentInput::UnicodeKanji)?;
        let text = parsed.text();
        barcode.encoding.segments = parsed.segments;
        text
    } else {
        super::super::qr_segments::automatic(&content, &mut barcode.encoding)
    };

    let error_correction = match level {
        'L' => QrErrorCorrectionLevel::L,
        'Q' => QrErrorCorrectionLevel::Q,
        'H' => QrErrorCorrectionLevel::H,
        _ => QrErrorCorrectionLevel::M,
    };
    let mut position = state.position(x, y);
    if justification != 0 || max_side.is_some() {
        // TSC guide pp. 96, 101–102. The nine anchors span the actual
        // modules, excluding the transparent quiet zone. The area limits
        // the whole-dot cell width before the anchor is measured.
        let modules =
            crate::barcodes::qrcode::symbol_modules(&content, error_correction, &barcode.encoding)
                .ok_or("TSPL QRCODE payload does not fit a symbol")?;
        if let Some(limit) = max_side {
            barcode.magnification = magnification.min(limit / modules);
            if barcode.magnification == 0 {
                return Err(format!("TSPL QRCODE area must be at least {modules} dots"));
            }
        }
        let side = modules * barcode.magnification;
        position.translate(
            -((justification % 3) * side / 2),
            -((justification / 3) * side / 2),
        );
    }
    state
        .elements
        .push(LabelElement::BarcodeQr(BarcodeQrWithData {
            reverse_print: ReversePrint::default(),
            barcode,
            height: 0,
            position,
            data: content,
            error_correction,
        }));
    Ok(())
}

pub(super) struct Pdf417Raw {
    pub header_end: usize,
    pub payload: std::ops::Range<usize>,
    pub end: usize,
}

/// Locate a byte-counted PDF417 expression. Only the numeric header and option
/// tokens can contain L<len>. An opening quote ends the option list.
pub(super) fn pdf417_raw_layout(
    data: &[u8],
    start: usize,
) -> Result<Option<Pdf417Raw>, crate::job::ScanError> {
    let mut cursor = start;
    let mut field = 0;
    loop {
        let token_start = cursor;
        while data
            .get(cursor)
            .is_some_and(|b| !matches!(b, b',' | b'"' | b'\r' | b'\n'))
        {
            cursor += 1;
        }
        if data.get(cursor) == Some(&b'"') {
            return Ok(None);
        }
        let token = data[token_start..cursor].trim_ascii();
        // In a packed option group such as E30R4C4L12 the count is the
        // last option. The first five fields are coordinates, size, rotation.
        if field >= 5
            && let Some(marker) = token.iter().rposition(|b| b.eq_ignore_ascii_case(&b'L'))
            && let Some(len) = std::str::from_utf8(&token[marker + 1..])
                .ok()
                .and_then(|digits| digits.parse::<usize>().ok())
        {
            let header_end = cursor;
            // The comma or a single line ending separates header and data.
            // The following byte starts the payload, even when it is a comma.
            let start = match data.get(cursor) {
                Some(b',') | Some(b'\n') => cursor + 1,
                Some(b'\r') => cursor + 1 + usize::from(data.get(cursor + 1) == Some(&b'\n')),
                _ => {
                    return Err(crate::job::ScanError::Truncated(
                        "TSPL PDF417 missing counted payload",
                    ))
                }
            };
            return counted_pdf417(data, header_end, start, len).map(Some);
        }
        if data.get(cursor) != Some(&b',') {
            return Ok(None);
        }
        cursor += 1;
        field += 1;
        // A line break immediately after an option separator continues the
        // header. Once L<len> is seen, the same bytes belong to its payload.
        while matches!(data.get(cursor), Some(b'\r' | b'\n')) {
            cursor += 1;
        }
    }
}

fn counted_pdf417(
    data: &[u8],
    header_end: usize,
    start: usize,
    len: usize,
) -> Result<Pdf417Raw, crate::job::ScanError> {
    let end = start
        .checked_add(len)
        .filter(|&end| end <= data.len())
        .ok_or(crate::job::ScanError::Truncated(
            "TSPL PDF417 truncated counted payload",
        ))?;

    let (payload, end) = counted_payload(data, start, end);
    Ok(Pdf417Raw {
        header_end,
        payload,
        end,
    })
}

/// Optional outer quotes add exactly two bytes beyond the count. Test this
/// framing before interpreting CR or LF at the raw boundary: either byte can
/// be the last byte inside the quotes. Literal quotes within the count remain
/// data when there is no closing delimiter at the expected position.
pub(super) fn counted_payload(
    data: &[u8],
    start: usize,
    end: usize,
) -> (std::ops::Range<usize>, usize) {
    if data.get(start) == Some(&b'"') && data.get(end + 1) == Some(&b'"') {
        let mut next = end + 2;
        while matches!(data.get(next), Some(b' ' | b'\t')) {
            next += 1;
        }
        if data.get(next).is_none_or(|b| matches!(b, b'\r' | b'\n')) {
            return (start + 1..end + 1, next);
        }
    }
    (start..end, end)
}

fn tspl_rotation(arg: &str) -> FieldOrientation {
    match parse_i32_arg(arg).unwrap_or(0) {
        1 | 90 => FieldOrientation::Rotated90,
        2 | 180 => FieldOrientation::Rotated180,
        3 | 270 => FieldOrientation::Rotated270,
        _ => FieldOrientation::Normal,
    }
}

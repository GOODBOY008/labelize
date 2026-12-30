//! DPL frontend: compiles Datamax-O'Neil DPL label formats into the
//! shared IR.
//!
//! A DPL file is a byte stream of `<STX>` (0x02) system-level commands
//! and `<STX>L` … `E` label formats.
//! Inside a format, configuration lines are a letter plus digits
//! (`D11`, `Q0002`, `C0050`, …) and print records start with a rotation
//! digit `1`-`4` followed by the 15-byte header `{a}{b[bb]}{c}{d}{eee}
//! {ffff row}{gggg column}` (plus optional scalable size fields), the
//! data, and a terminator (CR by default, reassignable via `T`).
//!
//! The home position is the label's **bottom-left** corner and the row
//! coordinate grows upward — positions land on the IR's
//! `from_bottom` anchor. Coordinates are hundredths of an inch
//! (`m` switches to tenths of a millimetre) and are resolved to
//! millimetres here. Unsupported constructs error out instead of
//! misrendering; device-only commands are no-ops like the TSPL/CPCL
//! frontends.

mod artwork;
mod placement;

use super::super::linear::LinearField;
use super::images::{self, ImageBank, StoredImage};
use super::linear;
use crate::elements::field_alignment::FieldAlignment;

use crate::elements::barcode_128::{Barcode128, Barcode128WithData, BarcodeMode};
use crate::elements::barcode_2of5::{Barcode2of5, Barcode2of5WithData};
use crate::elements::barcode_39::{Barcode39, Barcode39WithData};
use crate::elements::barcode_datamatrix::{
    BarcodeDatamatrix, BarcodeDatamatrixWithData, DatamatrixRatio,
};
use crate::elements::barcode_ean13::{BarcodeEan13, BarcodeEan13WithData};
use crate::elements::barcode_ean8::{BarcodeEan8, BarcodeEan8WithData};
use crate::elements::barcode_pdf417::{BarcodePdf417, BarcodePdf417WithData};
use crate::elements::barcode_qr::{BarcodeQr, BarcodeQrWithData, QrErrorCorrectionLevel};
use crate::elements::barcode_symbol::{BarcodeKind, BarcodeSymbol, BarcodeSymbolWithData};
use crate::elements::barcode_upca::{BarcodeUca, BarcodeUcaWithData};
use crate::elements::barcode_upce::{BarcodeUcpe, BarcodeUcpeWithData};
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::font::FontInfo;
use crate::elements::font_face::FontFace;
use crate::elements::graphic_box::GraphicBox;
use crate::elements::label_element::LabelElement;
use crate::elements::label_info::LabelInfo;
use crate::elements::label_position::{reflected_x, LabelPosition};
use crate::elements::line_color::LineColor;
use crate::elements::maxicode::{Maxicode, MaxicodeWithData};
use crate::elements::reverse_print::ReversePrint;
use crate::elements::text_field::TextField;
use crate::elements::text_flow::{TextFlow, TextOrigin};

pub struct DplParser {
    explicit_qr_masks: bool,
    dpmm: f64,
}

impl Default for DplParser {
    fn default() -> Self {
        Self::with_dpmm(8)
    }
}

impl DplParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_dpmm(dpmm: i32) -> Self {
        Self {
            explicit_qr_masks: false,
            dpmm: f64::from(dpmm.max(1)),
        }
    }

    /// Resolve physical coordinates at a printer's exact dots per inch.
    /// A 300 dpi printhead has 300 dots per inch, while a 12 dot/mm
    /// printhead has 304.8. Widths specified directly in dots stay unchanged.
    pub fn with_dpi(dpi: i32) -> Self {
        Self {
            explicit_qr_masks: false,
            dpmm: f64::from(dpi.max(1)) / 25.4,
        }
    }

    /// Honor mask numbers 0–7 from W1D records. The default preview
    /// preserves automatic mask selection for existing jobs.
    pub fn with_explicit_qr_masks(mut self) -> Self {
        self.explicit_qr_masks = true;
        self
    }

    /// Parse DPL data into one [`LabelInfo`] per `<STX>L` format that
    /// produced printable content. `E` terminates and prints, `X`
    /// terminates without printing (the rendered image is the same).
    pub fn parse(&self, dpl_data: &[u8]) -> Result<Vec<LabelInfo>, String> {
        self.parse_with_policy(dpl_data, Default::default(), &mut Default::default())
    }

    pub(crate) fn parse_with_policy(
        &self,
        dpl_data: &[u8],
        policy: crate::parsers::ParsePolicy,
        trace: &mut crate::job::Trace,
    ) -> Result<Vec<LabelInfo>, String> {
        let mut cursor = DplCursor::new(dpl_data);
        let mut labels = Vec::new();
        let mut state = DplState::new(self.dpmm, self.explicit_qr_masks);
        let mut clock = super::clock::Clock::new(trace.timestamp());

        let mut elements: Vec<LabelElement> = Vec::new();
        let mut in_format = false;
        let mut record_no = 0usize;
        const INCOMPLETE: &str = "Incomplete DPL format: missing E or X";

        while let Some(record) = cursor.next_record().map_err(|e| {
            trace.cursor.page = in_format.then_some(labels.len() + 1);
            trace.cursor.scan_error(e, dpl_data, cursor.start)
        })? {
            let start = cursor.start;
            let end = start + record.data.len();
            trace
                .cursor
                .at(in_format.then_some(labels.len() + 1), start..end);
            if let Some((name, image)) = record.image {
                state
                    .images
                    .store(name, image)
                    .inspect_err(|_| trace.cursor.code = Some("limit.exceeded"))?;
                continue;
            }
            let line = record.data;
            if line.is_empty() {
                continue;
            }

            // <STX> system-level bytes: 0x02 + a letter (sometimes a second
            // letter). Only <STX>L opens a format.
            if line.first() == Some(&0x02) {
                if policy.require_complete && in_format {
                    trace
                        .cursor
                        .unfinished("E or X", labels.len() + 1, start..end);
                    return Err(INCOMPLETE.into());
                }
                if line.len() >= 2 && (line[1] == b'L' || line[1] == b'l') {
                    // A stray open without E flushes (lenient tail flush).
                    trace.check_barcodes(labels.len() + 1)?;
                    let first = labels.len();
                    if in_format && !elements.is_empty() {
                        policy.check_count(labels.len() + 1, trace)?;
                        labels.push(
                            state.take_label(std::mem::take(&mut elements), trace.page(first)),
                        );
                    }
                    trace.finish(first..labels.len(), start);
                    trace.cursor.opened = Some(start);
                    trace.clear_quantity();
                    in_format = true;
                    state.plain_zero = false;
                    state.xor = false;
                    state.placement.mirror = false;
                    record_no = 0;
                    clock.reset_offset();
                } else if in_format {
                    // System commands may not appear inside a format; treat
                    // as leaving it (matches "must be issued outside").
                    in_format = false;
                    trace.cursor.opened = None;
                    trace.omitted_barcode = None;
                    elements.clear();
                    trace.discard_commands(labels.len());
                } else if line == b"\x02qD" || line == b"\x02Q" {
                    state.images.clear();
                } else if let Some(name) = line.strip_prefix(b"\x02xDG") {
                    state.images.remove(images::image_name(name)?);
                } else if let Some(value) = line.strip_prefix(b"\x02A") {
                    clock.set(value)?;
                } else {
                    state.configure(&line[1..]);
                }
                continue;
            }

            if !in_format {
                continue; // records outside a format draw nothing
            }

            match line[0] {
                // Print records start with a rotation digit.
                b'1'..=b'4' => {
                    record_no += 1;
                    let start = elements.len();
                    parse_record(&mut state, &mut elements, line, &clock)
                        .map_err(|e| format!("DPL record {record_no}: {e}"))?;
                    // The remaining record types are barcodes, including
                    // W extensions, counted fields and PDF417.
                    let barcode = !matches!(line[1], b'0'..=b'9' | b'X' | b'Y');
                    if barcode || trace.track_fields {
                        trace.remember(labels.len(), start..elements.len());
                    }
                    if barcode {
                        trace.barcode_result(elements.len() > start);
                    }
                    if state.xor {
                        for element in &mut elements[start..] {
                            element.set_reverse_print(true);
                        }
                    }
                }
                b't' if matches!(line.get(1), Some(b'D' | b'W' | b'M' | b'Y')) => {
                    clock.adjust(line[1], &line[2..])?
                }
                b'Q' => {
                    trace.quantity("1", std::str::from_utf8(&line[1..]).unwrap_or(""), 99999);
                }
                b'+' | b'-' | b'^' => trace.counter(),
                // X terminates without printing. Compatible previews retain the image.
                b'X' | b'x' if trace.declared() => {
                    elements.clear();
                    trace.discard_commands(labels.len());
                    trace.omitted_barcode = None;
                    trace.clear_quantity();
                    trace.cursor.opened = None;
                    in_format = false;
                }
                b'E' | b'e' | b'X' | b'x' => {
                    trace.check_barcodes(labels.len() + 1)?;
                    let first = labels.len();
                    if !elements.is_empty() {
                        trace.commit_batch(first, policy)?;
                        labels.push(
                            state.take_label(std::mem::take(&mut elements), trace.page(first)),
                        );
                    }
                    trace.finish(first..labels.len(), end);
                    in_format = false;
                }
                _ => {
                    parse_config(&mut state, line)?;
                }
            }
        }

        trace.check_barcodes(labels.len() + 1)?;
        if in_format && policy.require_complete {
            trace
                .cursor
                .unfinished("E or X", labels.len() + 1, dpl_data.len()..dpl_data.len());
            return Err(INCOMPLETE.into());
        }
        if in_format && !elements.is_empty() {
            policy.check_count(labels.len() + 1, trace)?;
            labels.push(state.take_label(elements, trace.page(labels.len())));
            trace.finish(labels.len() - 1..labels.len(), dpl_data.len());
        }
        Ok(labels)
    }
}

struct DplState {
    explicit_qr_masks: bool,
    images: ImageBank,
    dpmm: f64,
    metric: bool,
    plain_zero: bool,
    xor: bool,
    placement: placement::Placement,
}

impl DplState {
    fn new(dpmm: f64, explicit_qr_masks: bool) -> Self {
        DplState {
            explicit_qr_masks,
            images: ImageBank::default(),
            dpmm,
            metric: false,
            plain_zero: false,
            xor: false,
            placement: placement::Placement::default(),
        }
    }

    /// Unit value → millimetres (hundredths of an inch, or tenths of a
    /// millimetre in metric mode).
    fn mm(&self, units: f64) -> f64 {
        if self.metric {
            units * 0.1
        } else {
            units * 25.4 / 100.0
        }
    }

    fn dots(&self, units: f64) -> i32 {
        (self.mm(units) * self.dpmm).round() as i32
    }
}

/// The per-record header fields the type-specific parsers need.
struct RecordCtx<'a> {
    orientation: FieldOrientation,
    c: u8,
    d: u8,
    eee: String,
    position: LabelPosition,
    rest: &'a [u8],
}

/// Parse one print record (`1`-`4` rotation digit prefix).
fn parse_record(
    state: &mut DplState,
    elements: &mut Vec<LabelElement>,
    line: &[u8],
    clock: &super::clock::Clock,
) -> Result<(), String> {
    let header_len = if line.get(1) == Some(&b'W') { 17 } else { 15 };
    if line.len() < header_len {
        return Err(format!(
            "DPL record header is too short (expected {header_len} bytes)"
        ));
    }
    let orientation = match line[0] {
        b'2' => FieldOrientation::Rotated90,
        b'3' => FieldOrientation::Rotated180,
        b'4' => FieldOrientation::Rotated270,
        _ => FieldOrientation::Normal,
    };

    let b = line[1];
    let shift = if b == b'W' { 2 } else { 0 };
    let eee = std::str::from_utf8(&line[4 + shift..7 + shift])
        .map_err(|_| "invalid DPL font or height field")?
        .to_string();
    let row = parse_units(&line[7 + shift..11 + shift])?;
    let col = parse_units(&line[11 + shift..15 + shift])?;
    let position = LabelPosition {
        x: state.column(col),
        y: state.row(row),
        from_bottom: true,
        ..Default::default()
    };
    let data_start = counted_header_len(line).map_or(header_len, |length| length + 4);
    let data = line
        .get(data_start..)
        .ok_or("DPL record missing byte count")?;
    let expanded;
    let rest = if data_start == header_len && !matches!(b, b'X' | b'Y') {
        expanded = clock.expand(data);
        expanded.as_ref()
    } else {
        data
    };
    let ctx = RecordCtx {
        orientation,
        c: line[2 + shift],
        d: line[3 + shift],
        eee,
        position,
        rest,
    };
    let start = elements.len();
    parse_field(state, elements, ctx, line)?;
    if state.placement.mirror {
        placement::mirror(&mut elements[start..], state.column(col));
    }
    Ok(())
}

fn parse_field(
    state: &mut DplState,
    elements: &mut Vec<LabelElement>,
    ctx: RecordCtx<'_>,
    line: &[u8],
) -> Result<(), String> {
    let b = line[1];
    let RecordCtx {
        orientation,
        ref eee,
        rest,
        ..
    } = ctx;
    let position = ctx.position.clone();
    // Scalable fonts carry two optional 4-char size fields before data.
    if b == b'9' && starts_with_scalable_id(eee) {
        let mut font = scalable_size_fields(state, eee, rest)?;
        font.orientation = orientation;
        font.width *= super::fonts::text_multiplier(ctx.c);
        font.height *= super::fonts::text_multiplier(ctx.d);
        let data = record_data(&rest[8..]);
        if data.is_empty() {
            return Ok(());
        }
        elements.push(LabelElement::Text(TextField {
            flow: TextFlow {
                origin: TextOrigin::BottomLeft,
                ..Default::default()
            },
            reverse_print: ReversePrint::default(),
            font,
            position,
            alignment: crate::elements::field_alignment::FieldAlignment::Left,
            text: data,
            block: None,
        }));
        return Ok(());
    }

    // W-expansion records insert a two-character type after W.
    if b == b'W' {
        return match &line[2..4] {
            b"1c" | b"1C" => parse_datamatrix(state, elements, &ctx),
            b"1d" => parse_qr(state, elements, &ctx, false),
            b"1D" => parse_qr(state, elements, &ctx, true),
            b"1f" | b"1F" => parse_aztec(state, elements, &ctx),
            b"1G" | b"1g" => parse_barcode_record(state, elements, &line[1..4], &ctx),
            other => Err(format!(
                "unsupported DPL expanded bar code W{}",
                String::from_utf8_lossy(other)
            )),
        };
    }

    // PDF-417: `[byte-count] T/F security aspect rows columns data`.
    if b == b'z' || b == b'Z' {
        return parse_pdf417(state, elements, &ctx);
    }

    // MaxiCode: fixed-field form `zip5 zip4 country class message`.
    if b == b'u' || b == b'U' {
        return parse_maxicode(elements, &ctx);
    }

    match b {
        b'0'..=b'8' => {
            let font = bitmap_text_font(state, b, ctx.c, ctx.d, orientation);
            let mut data = record_data(rest);
            // The resident 3–6 matrices contain uppercase Latin only.
            if matches!(b, b'3'..=b'6') {
                data.make_ascii_uppercase();
            }
            if data.is_empty() {
                return Ok(());
            }
            elements.push(LabelElement::Text(TextField {
                flow: TextFlow {
                    origin: TextOrigin::BottomLeft,
                    ..Default::default()
                },
                reverse_print: ReversePrint::default(),
                font,
                position,
                alignment: crate::elements::field_alignment::FieldAlignment::Left,
                text: data,
                block: None,
            }));
            Ok(())
        }
        b'9' => {
            let font = smooth_text_font(state, eee, ctx.c, ctx.d, orientation);
            let data = record_data(rest);
            if data.is_empty() {
                return Ok(());
            }
            elements.push(LabelElement::Text(TextField {
                flow: TextFlow {
                    origin: TextOrigin::BottomLeft,
                    ..Default::default()
                },
                reverse_print: ReversePrint::default(),
                font,
                position,
                alignment: crate::elements::field_alignment::FieldAlignment::Left,
                text: data,
                block: None,
            }));
            Ok(())
        }
        b'X' => parse_graphic(state, elements, &ctx),
        b'Y' => {
            if orientation != FieldOrientation::Normal || eee != "000" {
                return Err("DPL images require rotation 1 and a 000 height field".into());
            }
            let name = images::image_name(rest)?;
            let image = state.images.recall(name, position, ctx.c, ctx.d)?;
            elements.push(LabelElement::GraphicField(image));
            Ok(())
        }
        _ => parse_barcode_record(state, elements, &line[1..2], &ctx),
    }
}

fn starts_with_scalable_id(eee: &str) -> bool {
    let bytes = eee.as_bytes();
    matches!(
        bytes.first(),
        Some(b'S') | Some(b's') | Some(b'U') | Some(b'u')
    )
}

/// Scalable fonts (`S`/`U` IDs): optional `hhhh`/`iiii` size fields in
/// points (`P004`-`P999`) or dots, then the data.
fn scalable_size_fields(state: &DplState, eee: &str, rest: &[u8]) -> Result<FontInfo, String> {
    if rest.len() < 8 {
        return Err("DPL scalable font record missing size fields".to_string());
    }
    let h_field = std::str::from_utf8(&rest[..4]).unwrap_or("");
    let w_field = std::str::from_utf8(&rest[4..8]).unwrap_or("");
    let to_dots = |field: &str| -> Option<f64> {
        if let Some(pts) = field.strip_prefix('P').or_else(|| field.strip_prefix('p')) {
            let pts = f64::from(pts.parse::<u16>().ok()?);
            // 72.307 points per inch (DPL manual).
            Some(pts / 72.307 * 25.4 * state.dpmm)
        } else {
            // The numeric form already specifies printer dots at the
            // destination resolution (Tables 8-8 and 8-9).
            field.parse::<u16>().ok().map(f64::from)
        }
    };
    let height =
        to_dots(h_field).ok_or_else(|| format!("invalid scalable font height {h_field:?}"))?;
    let width =
        to_dots(w_field).ok_or_else(|| format!("invalid scalable font width {w_field:?}"))?;
    Ok(FontInfo {
        resources: None,
        name: format!("DPL-SCALABLE-{eee}"),
        face: FontFace::CondensedBold,
        advance_mult: 1.0,
        dedot_zero: false,
        width,
        height,
        orientation: FieldOrientation::Normal,
    })
}

fn bitmap_text_font(
    state: &DplState,
    b: u8,
    c: u8,
    d: u8,
    orientation: FieldOrientation,
) -> FontInfo {
    let (font, advance_mult) = super::fonts::bitmap_metrics(b, state.dpmm);
    let w_mult = super::fonts::text_multiplier(c);
    let h_mult = super::fonts::text_multiplier(d);
    FontInfo {
        resources: None,
        name: (b as char).to_string(),
        face: font.face,
        advance_mult,
        // The embedded mono substitute marks zero with a centre dot.
        dedot_zero: state.plain_zero,
        width: font.width * w_mult,
        height: font.height * h_mult,
        orientation,
    }
}

fn smooth_text_font(
    state: &DplState,
    eee: &str,
    c: u8,
    d: u8,
    orientation: FieldOrientation,
) -> FontInfo {
    let w_mult = super::fonts::text_multiplier(c);
    let h_mult = super::fonts::text_multiplier(d);
    let points = super::fonts::smooth_font_points(eee)
        .filter(|p| state.dpmm >= 11. || (6.0..=48.0).contains(p))
        .unwrap_or(10.0);
    let mm = points / 72.307 * 25.4;
    FontInfo {
        resources: None,
        name: format!("9-{eee}"),
        face: FontFace::CondensedBold,
        advance_mult: 1.0,
        dedot_zero: false,
        width: mm * state.dpmm * w_mult,
        height: mm * state.dpmm * h_mult,
        orientation,
    }
}

/// The cursor has already removed the terminator or honored the byte count.
/// Whitespace and control bytes inside the payload are data.
fn record_data(rest: &[u8]) -> String {
    String::from_utf8_lossy(rest).into_owned()
}

fn parse_units(field: &[u8]) -> Result<f64, String> {
    let text = String::from_utf8_lossy(field);
    text.trim()
        .parse::<f64>()
        .map_err(|_| format!("invalid position field {text:?}"))
}

// ── graphics (X records) ────────────────────────────────────────────

/// `X` records: the data field describes the object — `Lhhhvvv` /
/// `lhhhhvvvv` lines, `Bhhhvvvbbbsss` / `bhhhhvvvvbbbbssss` boxes
/// (dimensions in units), polygons and circles.
fn parse_graphic(
    state: &mut DplState,
    elements: &mut Vec<LabelElement>,
    ctx: &RecordCtx,
) -> Result<(), String> {
    let data = record_data(ctx.rest);
    if data.is_empty() {
        return Ok(());
    }
    if !data.is_ascii() {
        return Err("DPL graphics require ASCII drawing parameters".to_string());
    }
    let (kind, dims) = data.split_at(1);
    let mut position = ctx.position.clone();
    match kind.as_bytes()[0] {
        b'L' | b'l' => {
            let wide = kind == "l";
            let (h_len, v_len) = if wide { (4, 4) } else { (3, 3) };
            if dims.len() < h_len + v_len {
                return Err(format!("DPL line drawing {data:?} is too short"));
            }
            let h = parse_units(&dims.as_bytes()[..h_len])?;
            let v = parse_units(&dims.as_bytes()[h_len..h_len + v_len])?;
            let width = state.dots(h).max(1);
            let height = state.dots(v).max(1);
            position.calculate_from_bottom = true;
            // A line is a filled box whose bottom-left corner is the row/
            // column position (row grows up).
            elements.push(LabelElement::GraphicBox(GraphicBox {
                reverse_print: ReversePrint::default(),
                position,
                width,
                height,
                border_thickness: width.min(height).max(1),
                corner_rounding: 0,
                line_color: LineColor::Black,
            }));
            Ok(())
        }
        b'B' | b'b' => {
            let wide = kind == "b";
            let (h_len, v_len, b_len, s_len) = if wide { (4, 4, 4, 4) } else { (3, 3, 3, 3) };
            let need = h_len + v_len + b_len + s_len;
            if dims.len() < need {
                return Err(format!("DPL box drawing {data:?} is too short"));
            }
            let h = parse_units(&dims.as_bytes()[..h_len])?;
            let v = parse_units(&dims.as_bytes()[h_len..h_len + v_len])?;
            let top_bot = parse_units(&dims.as_bytes()[h_len + v_len..h_len + v_len + b_len])?;
            let sides = parse_units(&dims.as_bytes()[h_len + v_len + b_len..need])?;
            let width = state.dots(h).max(1);
            let height = state.dots(v).max(1);
            let horizontal = state.dots(top_bot).max(1).min(height);
            let vertical = state.dots(sides).max(1).min(width);
            if horizontal != vertical {
                // Resolve independent edge thicknesses into four filled
                // rectangles. The renderer needs no language-specific box mode.
                for (dx, dy, w, h) in [
                    (0, 0, width, horizontal),
                    (
                        0,
                        (height - horizontal).max(horizontal),
                        width,
                        horizontal.min(height - horizontal),
                    ),
                    (0, horizontal, vertical, height - horizontal - horizontal),
                    (
                        (width - vertical).max(vertical),
                        horizontal,
                        vertical.min(width - vertical),
                        height - horizontal - horizontal,
                    ),
                ] {
                    // Do not XOR an overlapping corner twice.
                    if w <= 0 || h <= 0 {
                        continue;
                    }
                    let mut edge_position = ctx.position.clone();
                    edge_position.x = edge_position.x.saturating_add(dx);
                    edge_position.y = edge_position.y.saturating_add(dy);
                    elements.push(LabelElement::GraphicBox(GraphicBox {
                        reverse_print: ReversePrint::default(),
                        position: edge_position,
                        width: w,
                        height: h,
                        border_thickness: w.min(h),
                        corner_rounding: 0,
                        line_color: LineColor::Black,
                    }));
                }
                return Ok(());
            }
            elements.push(LabelElement::GraphicBox(GraphicBox {
                reverse_print: ReversePrint::default(),
                position: ctx.position.clone(),
                width,
                height,
                border_thickness: horizontal,
                corner_rounding: 0,
                line_color: LineColor::Black,
            }));
            Ok(())
        }
        kind @ (b'P' | b'C') => {
            let shape = artwork::shape(state, ctx, kind, dims.as_bytes())?;
            if let LabelElement::GraphicField(mask) = &shape {
                state.images.reserve(mask.data.len())?;
            }
            elements.push(shape);
            Ok(())
        }
        other => Err(format!("unknown DPL graphic kind {}", other as char)),
    }
}

// ── barcodes ────────────────────────────────────────────────────────

/// Barcode defaults (Appendix F-2): `(height in hundredths of an inch,
/// ratio or module)` per symbology letter.
fn barcode_defaults(b: u8) -> (f64, f64, bool) {
    // (height units, default param, module-based?)
    match b {
        b'A' | b'a' => (40.0, 3.0, false),  // Code 39, 6:2
        b'B' | b'b' => (80.0, 3.0, true),   // UPC-A
        b'C' | b'c' => (80.0, 3.0, true),   // UPC-E
        b'D' | b'd' => (40.0, 3.0, false),  // I2of5, 6:2
        b'E' | b'e' => (40.0, 2.0, true),   // Code 128
        b'F' | b'f' => (80.0, 3.0, true),   // EAN-13
        b'G' | b'g' => (80.0, 3.0, true),   // EAN-8
        b'H' | b'h' => (40.0, 3.0, false),  // HIBC (39 + mod43)
        b'I' | b'i' => (40.0, 2.0, false),  // Codabar, 6:3
        b'J' | b'j' => (40.0, 2.5, false),  // I2of5 + mod10
        b'K' | b'k' => (40.0, 2.0, false),  // MSI Plessey, 6:3
        b'L' | b'l' => (130.0, 2.5, false), // I2of5 mod10 + bearer
        b'M' | b'm' => (90.0, 3.0, true),
        b'N' | b'n' => (80.0, 3.0, true),
        b'O' | b'o' => (40.0, 3.0, true), // Code 93
        b'p' => (8.0, 0.0, false),        // Postnet
        b'Q' | b'q' | b'R' | b'r' | b'S' | b's' => (140.0, 2.0, true),
        b'T' | b't' => (80.0, 1.0, false),
        b'v' => (50.0, 1.0, false),      // FIM
        b'U' | b'u' => (0.0, 0.0, true), // MaxiCode
        b'Z' | b'z' => (0.0, 0.0, true), // PDF417
        _ => (40.0, 2.0, true),
    }
}

fn parse_barcode_record(
    state: &mut DplState,
    elements: &mut Vec<LabelElement>,
    id: &[u8],
    ctx: &RecordCtx,
) -> Result<(), String> {
    let b = id[id.len() - 1];
    let orientation = ctx.orientation;
    let c = ctx.c;
    let d = ctx.d;
    let eee = ctx.eee.as_str();
    let position = ctx.position.clone();
    let rest = ctx.rest;
    let hri = b.is_ascii_uppercase();
    let (default_height, default_param, module_based) = if id.len() == 3 {
        (40.0, 2.0, false) // W1G / W1g
    } else {
        barcode_defaults(b)
    };

    let height_units: f64 = eee.trim().parse().unwrap_or(0.0);
    let height_units = if height_units == 0.0 {
        default_height
    } else {
        height_units
    };
    let height = state.dots(height_units).max(1);

    let wide_dots = mult_char_to_dots(state, c);
    let narrow_dots = mult_char_to_dots(state, d);
    // 0 in both fields selects the default ratio/module.
    let (narrow, ratio) = if c == b'0' && d == b'0' {
        let module = match b {
            b'I' | b'i' | b'K' | b'k' => 3,
            _ => default_param.max(1.0) as i32,
        };
        (module, default_param)
    } else if module_based {
        let module = if narrow_dots > 0 {
            narrow_dots
        } else {
            default_param as i32
        };
        (module.max(1), 1.0)
    } else {
        let narrow = narrow_dots.max(1);
        let ratio = if wide_dots > 0 && narrow > 0 {
            wide_dots as f64 / narrow as f64
        } else {
            default_param
        };
        (narrow, ratio.max(1.0))
    };

    let data_raw = record_data(rest);
    if data_raw.is_empty() {
        return Ok(());
    }

    let element = match b {
        // Code 3 of 9 (H = Health Industry variant with mod-43 check).
        b'A' | b'a' | b'H' | b'h' => LabelElement::Barcode39(Barcode39WithData {
            caption_style: Default::default(),
            reverse_print: ReversePrint::default(),
            barcode: Barcode39 {
                orientation,
                height,
                line: hri,
                line_above: false,
                check_digit: b == b'H' || b == b'h',
            },
            width: narrow,
            width_ratio: ratio,
            position,
            line_alignment: FieldAlignment::Center,
            data: data_raw.clone(),
        }),
        // Interleaved 2 of 5, optionally with modulo-10 check digit
        // (L adds bearer bars, which are not modeled).
        b'D' | b'd' | b'J' | b'j' | b'L' | b'l' => {
            let check = matches!(b, b'J' | b'j' | b'L' | b'l');
            LabelElement::Barcode2of5(Barcode2of5WithData {
                caption_style: Default::default(),
                check_handling: Default::default(),
                reverse_print: ReversePrint::default(),
                barcode: Barcode2of5 {
                    orientation,
                    height,
                    line: hri,
                    line_above: false,
                    check_digit: check,
                },
                width: narrow,
                width_ratio: ratio,
                position,
                line_alignment: FieldAlignment::Center,
                data: data_raw.clone(),
            })
        }
        b'E' | b'e' | b'Q' | b'q' | b'R' | b'r' | b'S' | b's' => {
            let (mode, codewords, data) = match b.to_ascii_uppercase() {
                b'E' => {
                    let (words, caption) = linear::code128(rest)?;
                    (BarcodeMode::Automatic, Some(words), caption)
                }
                b'S' => (
                    BarcodeMode::Ean,
                    Some(linear::random_weight(&data_raw)?),
                    data_raw,
                ),
                _ => (BarcodeMode::Ucc, None, data_raw),
            };
            LabelElement::Barcode128(Barcode128WithData {
                caption_style: Default::default(),
                codewords,
                reverse_print: ReversePrint::default(),
                barcode: Barcode128 {
                    orientation,
                    height,
                    line: hri,
                    line_above: matches!(b, b'Q' | b'R'),
                    check_digit: false,
                    mode,
                },
                width: narrow,
                position,
                line_alignment: FieldAlignment::Center,
                data,
            })
        }
        b'B' | b'b' => LabelElement::BarcodeUca(BarcodeUcaWithData {
            guards: Default::default(),
            reverse_print: ReversePrint::default(),
            barcode: BarcodeUca {
                orientation,
                height,
                line: hri,
                line_above: false,
                check_digit: true,
            },
            width: narrow,
            position,
            data: data_raw.clone(),
        }),
        b'C' | b'c' => LabelElement::BarcodeUcpe(BarcodeUcpeWithData {
            reverse_print: ReversePrint::default(),
            barcode: BarcodeUcpe {
                orientation,
                height,
                line: hri,
                line_above: false,
                check_digit: false,
            },
            width: narrow,
            position,
            data: data_raw.clone(),
        }),
        b'F' | b'f' => LabelElement::BarcodeEan13(BarcodeEan13WithData {
            guards: Default::default(),
            reverse_print: ReversePrint::default(),
            barcode: BarcodeEan13 {
                orientation,
                height,
                line: hri,
                line_above: false,
            },
            width: narrow,
            position,
            data: data_raw.clone(),
        }),
        b'G' | b'g' if id.len() == 1 => LabelElement::BarcodeEan8(BarcodeEan8WithData {
            guards: Default::default(),
            reverse_print: ReversePrint::default(),
            barcode: BarcodeEan8 {
                orientation,
                height,
                line: hri,
                line_above: false,
            },
            width: narrow,
            position,
            data: data_raw.clone(),
        }),
        _ => linear::symbol(
            LinearField {
                position,
                orientation,
                module: narrow,
                height,
                ratio,
                caption: hri.then_some(FieldAlignment::Center),
            },
            id,
            &data_raw,
        )?,
    };
    elements.push(element);
    Ok(())
}

/// `z`/`Z` PDF-417: `c`/`d` are module multipliers (0 = the 2x6 default),
/// then `[byte-count]` (Z only), `T|F` truncation, security digit, aspect
/// ratio, rows and columns, then the data.
fn parse_pdf417(
    state: &mut DplState,
    elements: &mut Vec<LabelElement>,
    ctx: &RecordCtx,
) -> Result<(), String> {
    let orientation = ctx.orientation;
    let position = ctx.position.clone();
    let rest = ctx.rest;
    let mut module_w = super::fonts::multiplier(ctx.c) as i32;
    let mut module_h = super::fonts::multiplier(ctx.d) as i32;
    if module_w <= 0 {
        module_w = 2;
    }
    if module_h <= 0 {
        module_h = 6;
    }

    let tail = rest;
    if tail.len() < 8 {
        return Err("DPL PDF417 record missing option fields".to_string());
    }
    // i(T/F) j(security) kk(aspect) ll(rows) mm(columns) = 8 chars.
    let truncate = tail[0] == b'T' || tail[0] == b't';
    let security = (tail[1] as char).to_digit(10).unwrap_or(1) as i32;
    let rows = std::str::from_utf8(&tail[4..6])
        .ok()
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    let columns = std::str::from_utf8(&tail[6..8])
        .ok()
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    let data = &tail[8..];
    if data.is_empty() {
        return Ok(());
    }
    elements.push(LabelElement::BarcodePdf417(
        BarcodePdf417WithData::from_bytes(
            BarcodePdf417 {
                binary_compaction: false,
                orientation,
                row_height: (module_h as f64 * state.dpmm / 8.0).round().max(1.0) as i32,
                security,
                columns,
                rows,
                truncate,
                module_width: (module_w as f64 * state.dpmm / 8.0).round().max(1.0) as i32,
                by_height: 0,
            },
            position,
            ReversePrint::default(),
            data.to_vec(),
        ),
    ));
    Ok(())
}

/// `u`/`U` MaxiCode, fixed-field form: `zip5 zip4 country class message`
/// builds the mode-2 structured payload the shared encoder consumes. The
/// `[)>RS01GS` UPS-structured form is rejected explicitly.
fn parse_maxicode(elements: &mut Vec<LabelElement>, ctx: &RecordCtx) -> Result<(), String> {
    let position = ctx.position.clone();
    let data = record_data(ctx.rest);
    if data.is_empty() {
        return Ok(());
    }
    if data.starts_with("[)>") {
        return Err(
            "DPL MaxiCode structured ([)>RS…) messages are not supported — use the fixed-field form"
                .to_string(),
        );
    }
    if data.len() < 15 {
        return Err("DPL MaxiCode fixed-field data is too short".to_string());
    }
    if !data.as_bytes()[..15].iter().all(u8::is_ascii_digit) {
        return Err("DPL MaxiCode postal/country/class fields must be digits".to_string());
    }
    let zip = &data[..9];
    let country = &data[9..12];
    let class = &data[12..15];
    let message = &data[15..];
    let payload = if message.is_empty() {
        format!("{class}{country}{zip}[)>\x1e\x1d")
    } else {
        format!("{class}{country}{zip}[)>\x1e\x1d{message}")
    };
    elements.push(LabelElement::Maxicode(MaxicodeWithData {
        appearance: Default::default(),
        reverse_print: ReversePrint::default(),
        code: Maxicode { mode: 2 },
        position,
        data: payload,
    }));
    Ok(())
}

/// `W1c` DataMatrix: `c d eee ffff gggg` already consumed by the generic
/// header and byte count; `after` holds `iii j kkk lll data`.
fn parse_datamatrix(
    state: &mut DplState,
    elements: &mut Vec<LabelElement>,
    ctx: &RecordCtx,
) -> Result<(), String> {
    let orientation = ctx.orientation;
    let position = ctx.position.clone();
    let after = ctx.rest;
    let module = super::fonts::multiplier(ctx.c).max(1.0) as i32;
    let v_module = super::fonts::multiplier(ctx.d).max(1.0) as i32;
    if module != v_module {
        return Err("DPL DataMatrix unequal module dimensions are not supported".to_string());
    }
    let tail = after;
    // iii (ECC level, 3 digits), j (format), kkk rows, lll columns.
    if tail.len() < 10 {
        return Err("DPL DataMatrix record missing option fields".to_string());
    }
    if &tail[..3] != b"200" {
        return Err("DPL DataMatrix supports ECC 200 only".to_string());
    }
    if !tail[..10].iter().all(u8::is_ascii_digit) {
        return Err("invalid DPL DataMatrix option fields".to_string());
    }
    let rows = std::str::from_utf8(&tail[4..7])
        .ok()
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    let columns = std::str::from_utf8(&tail[7..10])
        .ok()
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    let data_bytes = tail[10..].to_vec();
    let data = String::from_utf8_lossy(&data_bytes).into_owned();
    if data.is_empty() {
        return Ok(());
    }
    elements.push(LabelElement::BarcodeDatamatrix(BarcodeDatamatrixWithData {
        reverse_print: ReversePrint::default(),
        barcode: BarcodeDatamatrix {
            orientation,
            height: (module as f64 * state.dpmm / 8.0).round().max(1.0) as i32,
            quality: 200,
            columns,
            rows,
            format: 6,
            escape: 0,
            ratio: Some(DatamatrixRatio::Square),
        },
        position,
        data,
        data_bytes: Some(data_bytes),
    }));
    Ok(())
}

/// `W1d` (auto: data only) / `W1D` (manual: QR payload conventions).
fn parse_qr(
    state: &mut DplState,
    elements: &mut Vec<LabelElement>,
    ctx: &RecordCtx,
    manual: bool,
) -> Result<(), String> {
    let orientation = ctx.orientation;
    let position = ctx.position.clone();
    let after = ctx.rest;
    // Each unit of c (and d) is .01 inch / .1 mm of module size; 0 keeps
    // the manual's 4-dot default cell.
    let module_units = super::fonts::multiplier(ctx.c);
    let module_mm = if module_units == 0.0 {
        4.0 / 8.0
    } else {
        state.mm(module_units)
    };
    let magnification = (module_mm * state.dpmm).round().max(1.0) as i32;
    if after.is_empty() {
        return Ok(());
    }
    let mut barcode = BarcodeQr::new(magnification, orientation);
    let (payload, ec) = if manual {
        super::qr_payload::field_data(after, &mut barcode.encoding)?
    } else {
        (
            super::super::qr_segments::automatic(after, &mut barcode.encoding),
            QrErrorCorrectionLevel::M,
        )
    };
    if !state.explicit_qr_masks {
        barcode.encoding.mask = None;
    }
    elements.push(LabelElement::BarcodeQr(BarcodeQrWithData {
        reverse_print: ReversePrint::default(),
        barcode,
        height: 0,
        position,
        data: payload,
        error_correction: ec,
    }));
    Ok(())
}

fn parse_aztec(
    state: &mut DplState,
    elements: &mut Vec<LabelElement>,
    ctx: &RecordCtx,
) -> Result<(), String> {
    // Honeywell DPL Command Reference, W1f/W1F: one ECI digit and three
    // EC/size digits precede the 8-bit payload. The W1F count was stripped
    // with the record header.
    let (options, data) = ctx
        .rest
        .split_at_checked(4)
        .ok_or("DPL Aztec requires an ECI digit and three EC/size digits")?;
    match options[0] {
        b'0' => {}
        b'1' => return Err("DPL Aztec ECI mode 1 is unsupported".into()),
        _ => return Err("DPL Aztec ECI mode must be 0 or 1".into()),
    }
    let size = decimal_field(&options[1..]).ok_or("DPL Aztec EC/size must be three digits")?;
    if !matches!(size, 0..=99 | 101..=104 | 201..=232 | 300) {
        return Err(format!("invalid DPL Aztec EC/size {size:03}"));
    }
    if data.is_empty() {
        return Ok(());
    }
    let module = state.dots(super::fonts::multiplier(ctx.c)).max(1) as u32;
    elements.push(LabelElement::BarcodeSymbol(BarcodeSymbolWithData {
        symbol: BarcodeSymbol {
            kind: BarcodeKind::Aztec {
                size: size as i32,
                inverted: false,
            },
            orientation: ctx.orientation,
            module,
            height: module,
            ratio: 1.0,
            caption: false,
            caption_above: false,
            caption_alignment: crate::elements::field_alignment::FieldAlignment::Center,
            caption_checks: false,
        },
        position: ctx.position.clone(),
        reverse_print: ReversePrint::default(),
        data: data.to_vec(),
    }));
    Ok(())
}

fn mult_char_to_dots(state: &DplState, ch: u8) -> i32 {
    // For barcodes the multipliers are bar widths in dots directly
    // (1-9 / A-O), not unit-scaled.
    let _ = state;
    super::fonts::multiplier(ch) as i32
}

// ── configuration commands inside a format ──────────────────────────

fn parse_config(state: &mut DplState, line: &[u8]) -> Result<(), String> {
    let arg = String::from_utf8_lossy(&line[1..]).trim().to_string();
    match line[0] {
        b'A' => state.xor = arg == "1",
        b'z' => state.plain_zero = true,
        b'M' if arg.is_empty() => state.placement.mirror = !state.placement.mirror,
        b'm' => state.metric = true,
        b'n' => state.metric = false,
        b'C' => {
            if let Ok(v) = arg.parse::<f64>() {
                state.placement.column_mm = state.mm(v);
            }
        }
        b'R' => {
            if let Ok(v) = arg.parse::<f64>() {
                state.placement.row_mm = state.mm(v);
            }
        }
        // Tnn is handled by the shared byte cursor.
        // Device behaviour / printer state with no drawable effect:
        // D (dot size), Q (quantity), speeds P/S/f/p, heat H, cut :/c,
        // font attributes F, symbol set y,
        // counters + - ^, registers G, replacements U.
        _ => {}
    }
    Ok(())
}

// ── byte cursor ─────────────────────────────────────────────────────

/// In these formats, four decimal digits after the record header count every
/// following option and payload byte. The count field itself is excluded.
fn counted_header_len(record: &[u8]) -> Option<usize> {
    match record {
        [_, b'W', b'1', b'C' | b'F', ..] => Some(17),
        [_, b'Z' | b'U', ..] => Some(15),
        _ => None,
    }
}

/// Parse a short, fixed-width ASCII decimal field without touching the payload.
fn decimal_field(field: &[u8]) -> Option<usize> {
    field
        .iter()
        .all(u8::is_ascii_digit)
        .then(|| field.iter().fold(0, |n, b| n * 10 + usize::from(b - b'0')))
}

/// One record, with its actual terminator retained for lossless formatting.
pub(super) struct DplRecord<'a> {
    pub(super) image: Option<(&'a str, StoredImage)>,
    pub(super) data: &'a [u8],
    pub(super) terminator: Option<u8>,
}

pub(super) struct DplCursor<'a> {
    data: &'a [u8],
    pos: usize,
    start: usize,
    in_format: bool,
    field_terminator: u8,
}

impl<'a> DplCursor<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            start: 0,
            in_format: false,
            field_terminator: b'\r',
        }
    }

    /// Configuration commands remain CR/LF-delimited. Tnn changes only the
    /// next format record; uppercase counted barcodes take precedence over
    /// every terminator, including embedded CR, LF, NUL and STX bytes.
    pub(super) fn next_record(&mut self) -> Result<Option<DplRecord<'a>>, crate::job::ScanError> {
        while self
            .data
            .get(self.pos)
            .is_some_and(|b| matches!(b, b'\r' | b'\n'))
        {
            self.pos += 1;
        }
        if self.pos == self.data.len() {
            return Ok(None);
        }
        let start = self.pos;
        self.start = start;
        let remaining = &self.data[start..];
        if remaining.starts_with(b"\x02I") {
            if self.in_format {
                return Err("DPL image downloads must precede the label format".into());
            }
            let (name, image, length) = images::download(remaining)?;
            self.pos += length;
            return Ok(Some(DplRecord {
                image: Some((name, image)),
                data: &remaining[..length],
                terminator: None,
            }));
        }
        let field = self.in_format && matches!(remaining[0], b'1'..=b'4');
        let terminator = if field { self.field_terminator } else { b'\r' };
        // These commands have fixed lengths and can directly precede a download.
        let fixed = match remaining {
            [0x01, b'D', ..] | [0x02, b'Q' | b'm' | b'n' | b'L', ..] if !self.in_format => Some(2),
            [0x02, b'c' | b'M', digits @ ..]
                if !self.in_format
                    && digits
                        .get(..4)
                        .is_some_and(|n| n.iter().all(u8::is_ascii_digit)) =>
            {
                Some(6)
            }
            [0x02, b'q', bank, ..] if !self.in_format && bank.is_ascii_alphabetic() => Some(3),
            _ => None,
        };
        let end = if let Some(length) = fixed {
            start + length
        } else if let Some(header) = counted_header_len(remaining).filter(|_| field) {
            let count =
                remaining
                    .get(header..header + 4)
                    .ok_or(crate::job::ScanError::Truncated(
                        "DPL counted record requires a four-digit byte count",
                    ))?;
            let count = decimal_field(count)
                .ok_or("DPL counted record requires a four-digit byte count")?;
            let length = header + 4 + count;
            if length > remaining.len() {
                return Err(crate::job::ScanError::Truncated(
                    "DPL counted record data shorter than declared",
                ));
            }
            start + length
        } else {
            let length = remaining
                .iter()
                .position(|&b| b == terminator || (terminator == b'\r' && b == b'\n'));
            if field && terminator != b'\r' && length.is_none() {
                return Err(crate::job::ScanError::Truncated(
                    "DPL record missing its alternate terminator",
                ));
            }
            start + length.unwrap_or(remaining.len())
        };
        let line = &self.data[start..end];
        self.pos = end;
        let actual_terminator = self
            .data
            .get(end)
            .copied()
            .filter(|&b| b == terminator || (terminator == b'\r' && b == b'\n'));
        if actual_terminator.is_some() {
            self.pos += 1;
            if actual_terminator == Some(b'\r') && self.data.get(self.pos) == Some(&b'\n') {
                self.pos += 1;
            }
        }
        if field {
            self.field_terminator = b'\r';
        } else if line.starts_with(b"\x02") {
            self.in_format = matches!(line.get(1), Some(b'L' | b'l'));
            self.field_terminator = b'\r';
        } else if self.in_format && line.first() == Some(&b'T') {
            if line.len() != 3 || !line[1..].iter().all(u8::is_ascii_hexdigit) {
                return Err("DPL T requires two hexadecimal digits".into());
            }
            self.field_terminator =
                u8::from_str_radix(std::str::from_utf8(&line[1..]).unwrap(), 16).unwrap();
        } else if self.in_format && matches!(line.first(), Some(b'E' | b'X' | b'e' | b'x')) {
            self.in_format = false;
            self.field_terminator = b'\r';
        }
        Ok(Some(DplRecord {
            image: None,
            data: line,
            terminator: actual_terminator,
        }))
    }
}

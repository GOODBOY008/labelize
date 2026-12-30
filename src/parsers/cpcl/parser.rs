//! CPCL frontend: compiles Zebra mobile-printer CPCL commands into the
//! shared IR.
//!
//! A CPCL file is a sequence of control sessions: a `! {offset} {hdpi}
//! {vdpi} {height} {qty}` start line, drawing commands, then `PRINT`
//! (print), `END` (execute without printing) or `ABORT` (discard). Lines
//! are keyword + space-separated fields terminated by CRLF; comments start
//! with `;` in column 1. Coordinates are dots at the header's resolution
//! (origin top-left, y downward) unless a UNITS command switches the
//! session to a physical unit — every value is resolved to millimetres
//! here and handed to the IR in renderer dots at the engine's dpmm.
//!
//! Unsupported constructs return a parse error. Device-only commands such as
//! `CONTRAST`, `TONE` and `PACE` have no effect on rendering. With `COUNT`,
//! subsequent copies use the same value.

mod artwork;
mod datamatrix;
mod groups;
mod linear;
mod placement;

use crate::elements::barcode_128::{Barcode128, Barcode128WithData, BarcodeMode};
use crate::elements::barcode_2of5::{Barcode2of5, Barcode2of5WithData};
use crate::elements::barcode_39::{Barcode39, Barcode39WithData};
use crate::elements::barcode_aztec::BarcodeAztec;
use crate::elements::barcode_ean13::BarcodeEan13WithData;
use crate::elements::barcode_ean8::BarcodeEan8WithData;
use crate::elements::barcode_pdf417::{BarcodePdf417, BarcodePdf417WithData};
use crate::elements::barcode_qr::{BarcodeQr, BarcodeQrWithData};
use crate::elements::barcode_upca::BarcodeUcaWithData;
use crate::elements::barcode_upce::BarcodeUcpeWithData;
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_block::FieldBlock;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::font::FontInfo;
use crate::elements::font_face::FontFace;
use crate::elements::graphic_box::GraphicBox;
use crate::elements::graphic_diagonal_line::GraphicDiagonalLine;
use crate::elements::label_element::LabelElement;
use crate::elements::label_info::LabelInfo;
use crate::elements::label_position::{FieldTransform, LabelPosition};
use crate::elements::line_color::LineColor;
use crate::elements::maxicode::{Maxicode, MaxicodeWithData};
use crate::elements::raster_label::RasterLabel;
use crate::elements::reverse_print::ReversePrint;
use crate::elements::text_alignment::TextAlignment;
use crate::elements::text_field::TextField;
use crate::elements::text_flow::{TextFit, TextFlow, TextOrigin};
use crate::parsers::text_encoding::TextEncoding;
use crate::reverse::InkBitmap;

/// Measurement system of a session's numeric fields.
#[derive(Clone, Copy, PartialEq)]
enum Units {
    Dots,
    Inches,
    Centimeters,
    Millimeters,
}

/// Session-wide justification state (`LEFT`/`CENTER`/`RIGHT` [end]).
#[derive(Clone, Copy, PartialEq)]
enum Justify {
    Left,
    Center,
    Right,
}

/// Dots-per-millimetre class of a header resolution: the CPCL manual's
/// own conversion (8 dots/mm at 200-203 dpi, 12 at 300, 24 at 600).
fn header_dpmm(dpi: f64) -> f64 {
    if dpi <= 250.0 {
        8.0
    } else if dpi <= 350.0 {
        12.0
    } else {
        24.0
    }
}

/// Settings that survive a label boundary within the current job.
#[derive(Clone)]
struct Persistent {
    clock: super::clock::Clock,
    width_mm: Option<f64>,
    width_changed: bool,
    shift: (i32, i32),
    temp_shift: (i32, i32),
    persist: bool,
    previous: Option<RasterLabel>,
    graphic_bytes: usize,
    xor: bool,
    mag_w: f64,
    mag_h: f64,
    scaled_spacing: i32,
    hri_text: linear::Annotation,
    groups: groups::Definitions,
}

/// One control session (`!` header … PRINT/END/ABORT).
struct CpclSession {
    pattern: u8,
    explicit_qr_masks: bool,
    encoding: TextEncoding,
    elements: Vec<LabelElement>,
    units: Units,
    hdpi: f64,
    vdpi: f64,
    dpmm: f64,
    /// Header offset/height in raw header units (a UNITS command right
    /// after the header retroactively applies to them).
    offset_raw: Option<f64>,
    height_raw: Option<f64>,
    header_units_resolved: bool,
    offset_mm: f64,
    height_mm: Option<f64>,
    page_width_mm: Option<f64>,
    settings: Persistent,
    justify: Justify,
    /// Justification end point, millimetres from the label origin.
    justify_end_mm: f64,
    vertical_end_mm: f64,
    rotate_deg: Option<u16>,
    spacing: i32,
    bold: u16,
}

impl CpclSession {
    /// Convert a horizontal unit value to millimetres. Dot units use the
    /// manual's own arithmetic ("on 200 d.p.i. printers 8 dots equal one
    /// millimeter", 12 on 300 d.p.i.) rather than the exact reciprocal, so
    /// a 203-dpi file renders dot-identical at the engine's 8 dpmm.
    fn width_mm(&self) -> f64 {
        self.page_width_mm
            .unwrap_or_else(|| 576. / header_dpmm(self.hdpi))
    }

    fn horizontal_end(&self) -> f64 {
        if self.justify_end_mm == 0. {
            self.width_mm()
        } else {
            self.justify_end_mm
        }
    }

    fn x_mm(&self, v: f64) -> f64 {
        match self.units {
            Units::Dots => v / header_dpmm(self.hdpi),
            Units::Inches => v * 25.4,
            Units::Centimeters => v * 10.0,
            Units::Millimeters => v,
        }
    }

    /// Convert a vertical unit value to millimetres.
    fn y_mm(&self, v: f64) -> f64 {
        match self.units {
            Units::Dots => v / header_dpmm(self.vdpi),
            Units::Inches => v * 25.4,
            Units::Centimeters => v * 10.0,
            Units::Millimeters => v,
        }
    }

    /// Horizontal position in renderer dots (header offset included).
    fn x(&self, v: f64) -> i32 {
        ((self.x_mm(v) + self.offset_mm) * self.dpmm).round() as i32
    }

    /// Vertical position in renderer dots.
    fn y(&self, v: f64) -> i32 {
        (self.y_mm(v) * self.dpmm).round() as i32
    }

    /// Horizontal size in renderer dots.
    fn w(&self, v: f64) -> i32 {
        (self.x_mm(v) * self.dpmm + 0.5) as i32
    }

    /// Vertical size in renderer dots.
    fn h(&self, v: f64) -> i32 {
        (self.y_mm(v) * self.dpmm).round() as i32
    }

    /// Include the final printer dot before rounding to the output density.
    fn line_span(&self, distance_mm: f64, device_dpi: f64) -> i32 {
        let size_mm = distance_mm.max(0.0) + 1.0 / header_dpmm(device_dpi);
        ((size_mm * self.dpmm).round() as i32).max(1)
    }

    fn position(&self, x: f64, y: f64) -> LabelPosition {
        LabelPosition {
            x: self.x(x),
            y: self.y(y),
            ..Default::default()
        }
    }

    /// Apply a late UNITS command to the still-unresolved header fields.
    fn resolve_header_units(&mut self) {
        if self.header_units_resolved {
            return;
        }
        self.header_units_resolved = true;
        if let Some(v) = self.offset_raw {
            self.offset_mm = self.x_mm(v);
        }
        if let Some(v) = self.height_raw {
            let mm = self.y_mm(v);
            if mm > 0.0 {
                self.height_mm = Some(mm);
            }
        }
    }
}

pub struct CpclParser {
    explicit_qr_masks: bool,
    dpmm: i32,
}

impl Default for CpclParser {
    fn default() -> Self {
        Self::with_dpmm(8)
    }
}

impl CpclParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Printer-independent engine resolution: CPCL positions are converted
    /// to millimetres via the header's dpi, then to dots here.
    pub fn with_dpmm(dpmm: i32) -> Self {
        Self {
            dpmm: dpmm.max(1),
            explicit_qr_masks: false,
        }
    }

    /// Honor mask numbers 0–7 from QR configuration lines. The default
    /// preview preserves automatic mask selection for existing jobs.
    pub fn with_explicit_qr_masks(mut self) -> Self {
        self.explicit_qr_masks = true;
        self
    }

    /// Parse CPCL data into one [`LabelInfo`] per control session that
    /// produced printable content. `PRINT` and `END` both flush the
    /// session (`END` executes the label without printing it — the
    /// rendered image is the same); `ABORT` discards it.
    pub fn parse(&self, cpcl_data: &[u8]) -> Result<Vec<LabelInfo>, String> {
        self.parse_with_policy(cpcl_data, Default::default(), &mut Default::default())
    }

    pub(crate) fn parse_with_policy(
        &self,
        cpcl_data: &[u8],
        policy: crate::parsers::ParsePolicy,
        trace: &mut crate::job::Trace,
    ) -> Result<Vec<LabelInfo>, String> {
        let mut lines = CpclLines::new(cpcl_data);
        let mut labels = Vec::new();
        let mut settings = Persistent {
            clock: super::clock::Clock(trace.timestamp()),
            width_mm: None,
            width_changed: false,
            shift: (0, 0),
            temp_shift: (0, 0),
            persist: false,
            previous: None,
            graphic_bytes: 0,
            xor: false,
            mag_w: 0.,
            mag_h: 0.,
            scaled_spacing: 0,
            hri_text: linear::Annotation::Off,
            groups: Default::default(),
        };

        let mut session: Option<CpclSession> = None;
        let mut line_no = 0usize;
        let finish_open_session =
            |s: CpclSession,
             labels: &mut Vec<LabelInfo>,
             trace: &mut crate::job::Trace,
             boundary: std::ops::Range<usize>| {
                // Utility commands such as "! U1 setvar" need no PRINT.
                if policy.require_complete && (s.height_raw.is_some() || !s.elements.is_empty()) {
                    trace
                        .cursor
                        .unfinished("PRINT or END", labels.len() + 1, boundary);
                    return Err("Incomplete CPCL session: missing PRINT or END".to_string());
                }
                flush(s, labels, policy, trace, boundary.start, true)
            };

        loop {
            let start = lines.pos;
            let Some(command) = lines.next_command().map_err(|e| {
                trace.cursor.page = session.as_ref().map(|_| labels.len() + 1);
                trace.cursor.scan_error(e, cpcl_data, start)
            })?
            else {
                break;
            };
            line_no += 1;
            let raw = match command {
                CpclCommand::Graphic {
                    image,
                    x,
                    y,
                    placement,
                    ..
                } => {
                    if let Some(s) = session.as_mut() {
                        s.resolve_header_units();
                        trace.cursor.at(Some(labels.len() + 1), start..lines.pos);
                        artwork::place(s, image, x, y, placement)
                            .map_err(|e| trace.cursor.command_error(e))?;
                    }
                    continue;
                }
                CpclCommand::Line(raw) => raw,
            };
            let text = String::from_utf8_lossy(raw);
            let line = text.trim_start();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }

            let end = start + raw.len();
            let start = start + (text.len() - line.len());
            trace
                .cursor
                .at(session.as_ref().map(|_| labels.len() + 1), start..end);

            // `!` starts a new session; an unterminated previous one is
            // flushed (lenient, same convention as the TSPL tail flush).
            if let Some(header) = line.strip_prefix('!') {
                if let Some(s) = session.take() {
                    settings = finish_open_session(s, &mut labels, trace, start..end)?;
                }
                trace.cursor.opened = Some(start);
                let mut next = start_session(
                    line,
                    settings.clone(),
                    self.dpmm as f64,
                    self.explicit_qr_masks,
                    trace,
                );
                // A one-line utility session can define a group for later
                // labels. It must not create a printable page of its own.
                let (utility, rest) = next_token(header);
                let (cmd, args) = next_token(rest);
                if utility.eq_ignore_ascii_case("U1")
                    && (cmd.eq_ignore_ascii_case("FG") || cmd.eq_ignore_ascii_case("FONT-GROUP"))
                {
                    groups::define(&mut next, &args.split_whitespace().collect::<Vec<_>>())
                        .map_err(|e| format!("CPCL line {line_no}: {e}"))?;
                }
                if utility.eq_ignore_ascii_case("U1") && cmd.eq_ignore_ascii_case("IMAGE") {
                    artwork::image_mode(&mut next, args.trim());
                }
                if utility.eq_ignore_ascii_case("U1") {
                    next.settings.clock.set(cmd, args);
                    next.layout_setting(
                        &cmd.to_ascii_uppercase(),
                        &args.split_whitespace().collect::<Vec<_>>(),
                    )
                    .map_err(|e| format!("CPCL line {line_no}: {e}"))?;
                }
                session = Some(next);
                continue;
            }

            let Some(s) = session.as_mut() else {
                continue; // commands outside a session draw nothing
            };

            // The trimmed whitespace is valid UTF-8. Align the raw view so
            // TEXT can decode its original bytes after the ASCII command.
            if s.height_raw.is_none() {
                let (command, args) = next_token(line);
                s.settings.clock.set(command, args);
            }
            let raw = &raw[text.len() - line.len()..];
            let dated = s.settings.clock.expand(raw);
            let expanded = lines.coordinates.expand(&dated);
            let line = match (&dated, &expanded) {
                (std::borrow::Cow::Borrowed(_), std::borrow::Cow::Borrowed(_)) => {
                    std::borrow::Cow::Borrowed(line)
                }
                _ => String::from_utf8_lossy(&expanded),
            };
            let before = s.elements.len();
            match parse_line(s, &line, &expanded, &mut lines) {
                Ok(Flow::Continue) => {
                    if trace.verify_quality && before < s.elements.len() {
                        // Counted and multiline commands can consume additional records.
                        trace.cursor.at(
                            Some(labels.len() + 1),
                            start..start + cpcl_data[start..lines.pos].trim_ascii_end().len(),
                        );
                        trace.remember(labels.len(), before..s.elements.len());
                    }
                }
                Ok(Flow::Counter) => trace.counter(),
                Ok(Flow::OmittedBarcode) => trace.barcode_result(false),
                Ok(Flow::Clear) => {
                    trace.omitted_barcode = None;
                    trace.discard_commands(labels.len());
                }
                Ok(action @ (Flow::Flush | Flow::Discard)) => {
                    let s = session.take().unwrap();
                    settings = flush(
                        s,
                        &mut labels,
                        policy,
                        trace,
                        end,
                        matches!(action, Flow::Flush),
                    )?;
                }
                Err(e) => {
                    if let Some(tag) = lines.missing {
                        trace.cursor.unfinished(
                            tag,
                            labels.len() + 1,
                            cpcl_data.len()..cpcl_data.len(),
                        );
                    }
                    return Err(format!("CPCL line {line_no}: {e}"));
                }
            }
        }

        if let Some(s) = session {
            finish_open_session(s, &mut labels, trace, cpcl_data.len()..cpcl_data.len())?;
        }
        Ok(labels)
    }
}

enum Flow {
    Continue,
    OmittedBarcode,
    Counter,
    Clear,
    Flush,
    Discard,
}

fn start_session(
    line: &str,
    settings: Persistent,
    dpmm: f64,
    explicit_qr_masks: bool,
    trace: &mut crate::job::Trace,
) -> CpclSession {
    let mut s = CpclSession {
        pattern: 100,
        explicit_qr_masks,
        encoding: TextEncoding::default(),
        elements: Vec::new(),
        units: Units::Dots,
        hdpi: 203.0,
        vdpi: 203.0,
        dpmm,
        offset_raw: None,
        height_raw: None,
        header_units_resolved: false,
        offset_mm: 0.0,
        height_mm: None,
        page_width_mm: settings.width_mm,
        settings,
        justify: Justify::Left,
        justify_end_mm: 0.0,
        vertical_end_mm: 0.0,
        rotate_deg: None,
        spacing: 0,
        bold: 0,
    };

    // `! {offset} {hdpi} {vdpi} {height} {qty}`. Non-numeric headers
    // (`! UTILITIES`, `! U1 setvar`, `! DF name`) are utility / SGD /
    // stored-format sessions with nothing to render — the session stays
    // empty and consumes until its terminator.
    let mut fields = line[1..].split_whitespace();
    let mut nums = [None; 4];
    for (slot, field) in nums.iter_mut().zip(fields.by_ref()) {
        *slot = field.parse::<f64>().ok();
    }
    if let [Some(offset), Some(hdpi), Some(vdpi), Some(height)] = nums {
        s.offset_raw = Some(offset);
        s.hdpi = if hdpi > 0.0 { hdpi } else { 203.0 };
        s.vdpi = if vdpi > 0.0 { vdpi } else { s.hdpi };
        s.height_raw = Some(height);
        trace.clear_quantity();
        trace.quantity("1", fields.next().unwrap_or(""), 1024);
    }
    s
}

fn flush(
    s: CpclSession,
    labels: &mut Vec<LabelInfo>,
    policy: crate::parsers::ParsePolicy,
    trace: &mut crate::job::Trace,
    end: usize,
    emit: bool,
) -> Result<Persistent, String> {
    let mut settings = s.settings;
    if emit && s.height_raw.is_some() {
        trace.check_barcodes(labels.len() + 1)?;
    } else if !settings.persist {
        trace.omitted_barcode = None;
    }
    if s.height_raw.is_none() && s.elements.is_empty() {
        trace.cursor.opened = None;
        return Ok(settings);
    }
    let temp = std::mem::take(&mut settings.temp_shift);
    let previous = settings.previous.take();
    let mut label = LabelInfo {
        mirrored: false,
        print_width: 0,
        inverted: false,
        label_width_mm: s.page_width_mm,
        label_height_mm: s.height_mm,
        elements: s.elements,
    };
    // Preserve the unshifted image buffer, including aborted sessions.
    // A later print can choose a different paper adjustment.
    if settings.persist {
        settings.previous = if label.elements.is_empty() {
            previous.clone()
        } else {
            Some(RasterLabel::retained(
                label.clone(),
                s.dpmm as i32,
                previous.as_ref(),
            )?)
        };
    }
    if let Some(image) = previous {
        label.elements.insert(0, LabelElement::RasterLabel(image));
        if trace.verify_quality
            && let Some(meta) = trace.pages.get_mut(labels.len())
        {
            for (number, _) in &mut meta.commands {
                *number += 1;
            }
        }
    }
    if !emit || label.elements.is_empty() {
        trace.discard_commands(labels.len());
        trace.cursor.opened = None;
        return Ok(settings);
    }
    trace.commit_batch(labels.len(), policy)?;
    let dx = settings.shift.0.saturating_add(temp.0);
    let dy = settings.shift.1.saturating_add(temp.1);
    if (dx, dy) != (0, 0) {
        for pos in label
            .elements
            .iter_mut()
            .filter_map(LabelElement::position_mut)
        {
            pos.translate(dx, dy);
        }
    }
    if trace.enabled {
        trace.page(labels.len()).width_inherited = !settings.width_changed;
    }
    settings.width_changed = false;
    trace.finish(labels.len()..labels.len() + 1, end);
    labels.push(label);
    Ok(settings)
}

fn parse_line(
    s: &mut CpclSession,
    line: &str,
    raw: &[u8],
    lines: &mut CpclLines,
) -> Result<Flow, String> {
    let (cmd_word, rest) = next_token(line);
    let rest = rest.trim_start();
    let cmd = cmd_word.to_ascii_uppercase();

    // A UNITS command as the session's first command retroactively applies
    // to the header offset/height fields.
    match cmd.as_str() {
        "IN-INCHES" => s.units = Units::Inches,
        "IN-CENTIMETERS" => s.units = Units::Centimeters,
        "IN-MILLIMETERS" => s.units = Units::Millimeters,
        "IN-DOTS" => s.units = Units::Dots,
        _ => {}
    }
    s.resolve_header_units();
    if let Some((parse, orientation)) = text_command(&cmd) {
        let text = s
            .encoding
            .decode(&raw[cmd_word.len()..])
            .map_err(|e| format!("{cmd}: {e}"))?;
        parse(s, text.trim_start(), orientation)?;
        return Ok(Flow::Continue);
    }

    let args: Vec<&str> = rest.split_whitespace().collect();
    match cmd.as_str() {
        "COUNTRY" | "CHAR-SET" | "ENCODING" => {
            s.encoding = match rest.trim().to_ascii_uppercase().as_str() {
                "GB18030" => TextEncoding::Gb18030,
                "CHINA" | "JAPAN" | "KOREA" => TextEncoding::Gbk,
                // Follow Link-OS 8.3.4.3 for JAPAN-S. Half-width kana are
                // single bytes even though the summary table calls it GBK.
                "JAPAN-S" => TextEncoding::Page(encoding_rs::SHIFT_JIS),
                "VIETNAM" => TextEncoding::Utf8,
                // National rows from Link-OS 8.3.3. Several differ from
                // ISO 646, including the British and Spanish overline.
                "UK" => TextEncoding::National("£$@[\\]^`{|}¯"),
                "GERMANY" => TextEncoding::national(2),
                "FRANCE" => TextEncoding::national(3),
                "ITALY" => TextEncoding::national(5),
                "SPAIN" | "SPANISH" => TextEncoding::National("£$§¡Ñ¿^`°ñç¯"),
                "SWEDEN" => TextEncoding::National("¤$ÉÄÖÅÜéäöåü"),
                "NORWAY" => TextEncoding::National("#$@ÆØÅ^`æøå¯"),
                "BIG5" => TextEncoding::Page(encoding_rs::BIG5),
                "CP850" => TextEncoding::dos(850),
                "CP874" => TextEncoding::Page(encoding_rs::WINDOWS_874),
                "LATIN9" => TextEncoding::Page(encoding_rs::ISO_8859_15),
                "UTF-8" | "UTF8" => TextEncoding::Utf8,
                _ => TextEncoding::Unspecified,
            };
            Ok(Flow::Continue)
        }
        "FG" | "FONT-GROUP" => groups::define(s, &args),
        "CONCAT" | "VCONCAT" => groups::concat(s, &args, lines, cmd == "VCONCAT"),
        "MULTILINE" | "ML" => parse_multiline(s, rest, lines),
        "BARCODE" | "B" | "VBARCODE" | "VB" => {
            let before = s.elements.len();
            let flow = parse_barcode(s, rest, raw, cmd == "VBARCODE" || cmd == "VB", lines)?;
            if s.elements.len() == before {
                Ok(Flow::OmittedBarcode)
            } else {
                Ok(flow)
            }
        }
        "BARCODE-TEXT" | "BT" => {
            s.settings.hri_text = linear::Annotation::parse(s, &args)?;
            Ok(Flow::Continue)
        }
        "BOX" => parse_box(s, &args).map(|_| Flow::Continue),
        "LINE" | "L" => parse_line_graphic(s, &args, false).map(|_| Flow::Continue),
        "INVERSE-LINE" | "IL" | "REVERSE-LINE" | "RL" => {
            parse_line_graphic(s, &args, true).map(|_| Flow::Continue)
        }
        "IMAGE" => {
            artwork::image_mode(s, rest.trim());
            Ok(Flow::Continue)
        }
        "PATTERN" => {
            s.pattern = args
                .first()
                .and_then(|v| v.parse().ok())
                .filter(|&p| p <= 106)
                .unwrap_or(100);
            Ok(Flow::Continue)
        }
        "SETMAG" => {
            let factor = |i: usize| args.get(i).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            s.settings.mag_w = f64::from(factor(0).min(16));
            s.settings.mag_h = f64::from(factor(1));
            Ok(Flow::Continue)
        }
        "SETBOLD" => {
            let value = args.first().and_then(|v| parse_num(v).ok()).unwrap_or(0.);
            s.bold = s.w(value.clamp(0., 999.)).clamp(0, 999) as u16;
            Ok(Flow::Continue)
        }
        "SETSP" => {
            let extra = args
                .first()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.)
                .clamp(0., 999.);
            s.spacing = s.w(extra % 256.);
            s.settings.scaled_spacing = s.w(extra);
            Ok(Flow::Continue)
        }
        "ROTATE" | "R" => {
            if let Some(n) = args.first().and_then(|v| v.parse::<u16>().ok()) {
                s.rotate_deg = Some(n % 360);
            }
            Ok(Flow::Continue)
        }
        "LEFT" | "CENTER" | "RIGHT" => {
            let range = args
                .first()
                .map_or(Ok(0.), |v| parse_num(v))
                .ok()
                .filter(|v| (0.0..=65535.).contains(v));
            s.justify = match (cmd.as_str(), range) {
                ("CENTER", Some(_)) => Justify::Center,
                ("RIGHT", Some(_)) => Justify::Right,
                _ => Justify::Left,
            };
            let range = range.unwrap_or_default();
            s.justify_end_mm = s.x_mm(range);
            s.vertical_end_mm = s.y_mm(range);
            Ok(Flow::Continue)
        }
        "PAGE-WIDTH" | "PW" | "MOVE" | "TEMP-MOVE" | "PERSIST" => s.layout_setting(&cmd, &args),
        "COUNT" => Ok(Flow::Counter),
        "PRINT" | "END" => Ok(Flow::Flush),
        "ABORT" => Ok(Flow::Discard),
        // Explicitly unsupported constructs — error rather than misrender.
        "ENDCONCAT" | "DEFINE-FORMAT" | "DF" | "USE-FORMAT" | "UF" => {
            Err(format!("unsupported CPCL command {cmd}"))
        }
        // Device behaviour / session control with no drawable effect
        // (CONTRAST, TONE, JOURNAL, PACE, FORM, PREFEED, POSTFEED, WAIT,
        // BEEP, CUT, PARTIAL-CUT, COUNT, …), plus unknown
        // commands — ignored like the TSPL frontend does.
        _ => Ok(Flow::Continue),
    }
}

type TextParser = fn(&mut CpclSession, &str, FieldOrientation) -> Result<(), String>;

/// Ordinary fields and MULTILINE headers accept the same text commands.
fn text_command(name: &str) -> Option<(TextParser, FieldOrientation)> {
    use FieldOrientation::{Normal, Rotated180, Rotated270, Rotated90};
    Some(match name {
        "TEXT" | "T" => (parse_text, Normal),
        "VTEXT" | "VT" | "TEXT90" | "T90" => (parse_text, Rotated270),
        "TEXT180" | "T180" => (parse_text, Rotated180),
        "TEXT270" | "T270" => (parse_text, Rotated90),
        "SCALE-TEXT" | "ST" => (parse_scale_text, Normal),
        "VSCALE-TEXT" | "VST" => (parse_scale_text, Rotated270),
        "SCALE-TO-FIT" | "STF" => (parse_scale_to_fit, Normal),
        "VSCALE-TO-FIT" | "VSTF" => (parse_scale_to_fit, Rotated270),
        _ => return None,
    })
}

fn resident_font(
    s: &CpclSession,
    font: &str,
    size: usize,
    orientation: FieldOrientation,
) -> FontInfo {
    let font_id = super::fonts::magnified_font(font, size, s.settings.mag_w, s.settings.mag_h);
    FontInfo {
        resources: None,
        name: font.to_string(),
        face: font_id.face,
        advance_mult: 1.0,
        dedot_zero: false,
        width: (font_id.width * s.dpmm / header_dpmm(s.hdpi)).round(),
        height: (font_id.height * s.dpmm / header_dpmm(s.vdpi)).round(),
        orientation,
    }
}

/// `TEXT {font} {size} {x} {y} {data…}` — data is the rest of the line.
fn parse_text(
    s: &mut CpclSession,
    rest: &str,
    orientation: FieldOrientation,
) -> Result<(), String> {
    let (font, r) = next_token(rest);
    let (size, r) = next_token(r);
    if font.eq_ignore_ascii_case("FG") {
        return groups::text(s, rest, orientation, None);
    }
    let name = font.to_ascii_uppercase();
    let outline = name.ends_with(".TTF") || name.ends_with(".FNT");
    let (font, spacing, r) = if outline {
        let (h, r) = next_token(r);
        let w = parse_num(size)?.clamp(10., 1450.) * s.dpmm / header_dpmm(s.hdpi);
        let h = parse_num(h)?.clamp(10., 1450.) * s.dpmm / header_dpmm(s.vdpi);
        let mut outline_font = scalable_font(w, h, rotated_by(s.rotate_deg, orientation));
        outline_font.name = font.into();
        (outline_font, 0, r)
    } else {
        if s.settings.mag_h > 127. {
            return Ok(());
        }
        (
            resident_font(s, font, size.parse().unwrap_or(0), orientation),
            s.spacing,
            r,
        )
    };
    let (x_tok, r) = next_token(r);
    let (y_tok, r) = next_token(r);
    let data = field_data(r);
    if data.is_empty() {
        return Ok(());
    }
    let x = parse_num(x_tok)?;
    let y = parse_num(y_tok)?;

    let text = TextField {
        flow: TextFlow {
            overstrike: if outline { 0 } else { s.bold },
            ..text_flow(spacing)
        },
        reverse_print: ReversePrint {
            value: s.settings.xor && !outline,
        },
        font,
        position: s.position(x, y),
        alignment: FieldAlignment::Left,
        text: s.encoding.display(data.to_owned()),
        block: None,
    };
    let mut text = apply_justify(s, text);
    if outline {
        text.position.transform = placement::extra_rotation(s.rotate_deg);
    }
    s.elements.push(LabelElement::Text(text));
    Ok(())
}

// The preview uses an embedded substitute for printer-resident scalable fonts.
fn scalable_font(width: f64, height: f64, orientation: FieldOrientation) -> FontInfo {
    FontInfo {
        name: "CPCL-SCALABLE".to_string(),
        face: FontFace::CondensedBold,
        width: width.round() as i32 as f64,
        height: height.round() as i32 as f64,
        orientation,
        ..Default::default()
    }
}

/// `SCALE-TEXT {name} {w-pt} {h-pt} {x} {y} {data}` — 72 points per inch.
fn parse_scale_text(
    s: &mut CpclSession,
    rest: &str,
    orientation: FieldOrientation,
) -> Result<(), String> {
    scaled_text(s, rest, orientation, false)
}

fn parse_scale_to_fit(
    s: &mut CpclSession,
    rest: &str,
    orientation: FieldOrientation,
) -> Result<(), String> {
    scaled_text(s, rest, orientation, true)
}

/// Both scaled commands use the same field data. Only SCALE-TEXT
/// measures its sizes in points. SCALE-TO-FIT takes a box in job units.
fn scaled_text(
    s: &mut CpclSession,
    rest: &str,
    orientation: FieldOrientation,
    fit: bool,
) -> Result<(), String> {
    let (name, r) = next_token(rest);
    let (w, r) = next_token(r);
    let (h, r) = next_token(r);
    let (x, r) = next_token(r);
    let (y, r) = next_token(r);
    let data = field_data(r);
    let w = parse_num(w)?;
    if data.is_empty() || w <= 0. {
        return Ok(());
    }
    let h = parse_num(h)?;
    let outline = name.to_ascii_uppercase().ends_with(".TTF");
    let angle = if fit && outline { None } else { s.rotate_deg };
    let rotation = rotated_by(angle, orientation);
    let scale = s.dpmm * 25.4 / 72.;
    let (width, height) = if fit {
        (s.w(w), s.h(h))
    } else {
        (
            (w * scale).round() as i32,
            (h.max(1.) * scale).round() as i32,
        )
    };
    if width < 1 || height < 1 {
        return Ok(());
    }
    if width > 32000 || height > 32000 {
        return Err("CPCL scaled text dimensions exceed 32000 dots".into());
    }
    let spacing = if outline {
        0
    } else {
        s.settings.scaled_spacing
    };
    // Fit starts from a square cell. A single line is shaped once, then
    // its ink is scaled in the local rectangle before field rotation.
    let mut font = scalable_font(
        f64::from(if fit { height } else { width }),
        f64::from(height),
        rotation,
    );
    font.name = name.to_owned();
    let mut text = TextField {
        flow: text_flow(spacing),
        reverse_print: ReversePrint::default(),
        font,
        position: s.position(parse_num(x)?, parse_num(y)?),
        alignment: FieldAlignment::Left,
        text: s.encoding.display(data.to_owned()),
        block: None,
    };
    text.position.transform = placement::extra_rotation(angle);
    if !outline {
        text = apply_justify(s, text);
    }
    if fit {
        if let Some(block) = &text.block {
            let offset = block.line_offset(0, width as f32).round() as i32;
            let (dx, dy) = placement::offset(rotation, text.position.transform, offset, 0);
            text.position.translate(dx, dy);
        }
        text.flow.fit = TextFit::Stretch;
        text.block = Some(FieldBlock {
            max_width: width,
            max_height: Some(height),
            ..Default::default()
        });
    }
    s.elements.push(LabelElement::Text(text));
    Ok(())
}

fn text_flow(spacing: i32) -> TextFlow {
    TextFlow {
        origin: TextOrigin::TopLeft,
        character_spacing: spacing,
        wrap_spacing: f64::from(spacing),
        ..Default::default()
    }
}

// An explicit rotation replaces the vertical alias. The command measures
// degrees counterclockwise, the shared orientation measures clockwise.
fn rotated_by(deg: Option<u16>, base: FieldOrientation) -> FieldOrientation {
    let Some(deg) = deg else {
        return base;
    };
    match (360 - deg) % 360 {
        90 => FieldOrientation::Rotated90,
        180 => FieldOrientation::Rotated180,
        270 => FieldOrientation::Rotated270,
        _ => FieldOrientation::Normal,
    }
}

/// Distance to the selected endpoint along the rotated reading axis.
fn line_extent(
    s: &CpclSession,
    position: &LabelPosition,
    orientation: FieldOrientation,
    grouped: bool,
) -> i32 {
    use FieldOrientation::*;
    let x = f64::from(position.x);
    let y = f64::from(position.y);
    // LEFT's range only constrains FONT-GROUP selection, including
    // group members in CONCAT (Link-OS guide p. 117).
    let use_range = s.justify != Justify::Left || grouped;
    let width = if use_range {
        s.horizontal_end()
    } else {
        s.width_mm()
    };
    let end_x = (width + s.offset_mm) * s.dpmm;
    let end_y = if use_range {
        s.vertical_end_mm * s.dpmm
    } else {
        0.
    };
    let available = match orientation {
        Normal => end_x - x,
        Rotated270 => y - end_y,
        Rotated180 => {
            x - if end_y == 0. {
                s.offset_mm * s.dpmm
            } else {
                end_x
            }
        }
        Rotated90 => {
            (if end_y > 0. {
                end_y
            } else {
                s.height_mm.unwrap_or_default() * s.dpmm
            }) - y
        }
    };
    available.round().max(0.) as i32
}

/// Rewrite a text field per the session justification state. CENTER/RIGHT
/// place the field inside a one-line block spanning [x .. end] — the
/// printer justifies the whole field against the end point regardless of
/// its x, which the block alignment reproduces.
fn apply_justify(s: &CpclSession, mut text: TextField) -> TextField {
    match s.justify {
        Justify::Left => text,
        Justify::Center | Justify::Right => {
            let available = line_extent(s, &text.position, text.font.orientation, false);
            text.block = Some(FieldBlock {
                max_width: available,
                max_lines: 1,
                line_spacing: 0,
                alignment: if s.justify == Justify::Center {
                    TextAlignment::Center
                } else {
                    TextAlignment::Right
                },
                hanging_indent: 0,
                ..FieldBlock::default()
            });
            text
        }
    }
}

/// The text command normally follows the pitch on the same line. Also
/// accept the legacy two-line spelling used by existing source files.
fn parse_multiline(s: &mut CpclSession, rest: &str, lines: &mut CpclLines) -> Result<Flow, String> {
    let (pitch_tok, header) = next_token(rest);
    let pitch = parse_num(pitch_tok)?;
    let header = if header.trim().is_empty() {
        lines
            .next_line()
            .ok_or("CPCL MULTILINE missing its text command")?
    } else {
        header.trim().to_string()
    };
    let expanded = lines.coordinates.expand(header.as_bytes());
    let (text_cmd, header_rest) =
        next_token(std::str::from_utf8(&expanded).map_err(|_| "invalid CPCL multiline header")?);
    let command = text_cmd.to_ascii_uppercase();
    let (parse, orientation) = text_command(&command)
        .ok_or_else(|| format!("unsupported CPCL MULTILINE text command {command}"))?;
    let pitch_dots = (s.y_mm(pitch) * s.dpmm).round() as i32;
    let grouped = matches!(
        command.as_str(),
        "TEXT" | "T" | "VTEXT" | "VT" | "TEXT90" | "T90" | "TEXT180" | "T180" | "TEXT270" | "T270"
    ) && next_token(header_rest).0.eq_ignore_ascii_case("FG");
    let mut group_rows = Vec::new();
    let mut row = 0i32;
    while let Some(raw) = lines.next_line_bytes() {
        let tag = raw.trim_ascii();
        if tag.eq_ignore_ascii_case(b"ENDML") || tag.eq_ignore_ascii_case(b"ENDMULTILINE") {
            if grouped {
                groups::text(s, header_rest, orientation, Some(group_rows))?;
            }
            return Ok(Flow::Continue);
        }
        if !raw.is_empty() {
            let row_bytes = s.settings.clock.expand(raw);
            let data = s
                .encoding
                .decode(&row_bytes)
                .map_err(|e| format!("MULTILINE row {}: {e}", row + 1))?;
            let dy = pitch_dots.saturating_mul(row);
            if grouped {
                group_rows.push((dy, data.into_owned()));
            } else {
                let row_cmd = format!("{} {}", header_rest.trim(), data);
                let next = s.elements.len();
                parse(s, &row_cmd, orientation)?;
                if let Some(LabelElement::Text(t)) = s.elements.get_mut(next) {
                    // ROTATE turns the scaled block around the first line.
                    // For SCALE-TO-FIT only the individual windows rotate.
                    let (dx, dy) = if s.rotate_deg.is_some() {
                        match command.as_str() {
                            "VSTF" | "VSCALE-TO-FIT" => (dy, 0),
                            "ST" | "VST" | "SCALE-TEXT" | "VSCALE-TEXT" => {
                                placement::offset(t.font.orientation, t.position.transform, 0, dy)
                            }
                            _ => (0, dy),
                        }
                    } else {
                        (0, dy)
                    };
                    t.position.translate(dx, dy);
                }
            }
        }
        row = row.saturating_add(1);
    }
    lines.missing = Some("ENDML");
    Err("CPCL MULTILINE missing ENDML".to_string())
}

/// BARCODE dispatch: the two-dimensional types (`PDF-417`, `QR`,
/// `MAXICODE`, `DATAMATRIX`, `AZTEC`) take following data lines until an END tag; the
/// rest are single-line linear symbologies.
fn parse_barcode(
    s: &mut CpclSession,
    rest: &str,
    raw: &[u8],
    vertical: bool,
    lines: &mut CpclLines,
) -> Result<Flow, String> {
    let (code, _) = next_token(rest);
    match code.to_ascii_uppercase().as_str() {
        "PDF-417" | "PDF417" => parse_2d_pdf417(s, rest, vertical, lines),
        "DATAMATRIX" => datamatrix::parse(s, raw, vertical, lines),
        "QR" => parse_2d_qr(s, rest, vertical, lines),
        "MAXICODE" => parse_2d_maxicode(s, rest, lines),
        "AZTEC" => parse_2d_aztec(s, rest, vertical, lines),
        _ => {
            // Only the command and the numeric arguments have been decoded.
            // Read the actual data after them from the original printer bytes.
            let end = raw
                .iter()
                .position(u8::is_ascii_whitespace)
                .unwrap_or(raw.len());
            parse_linear_barcode(s, rest, raw[end..].trim_ascii_start(), vertical)
                .map(|_| Flow::Continue)
        }
    }
}

/// `KEY value` option pairs from the fields after `{x} {y}`.
fn option_pairs<'a>(fields: impl Iterator<Item = &'a str>) -> Vec<(String, f64)> {
    let mut pairs = Vec::new();
    let mut pending: Option<String> = None;
    for token in fields {
        if let Some(key) = pending.take() {
            if let Ok(v) = token.parse::<f64>() {
                pairs.push((key, v));
            }
        } else {
            pending = Some(token.to_ascii_uppercase());
        }
    }
    pairs
}

// QR/PDF417 ignore the sign of element pitches. Only an exact zero disables
// printing; nonzero sub-dot pitches retain the existing one-dot minimum.
fn barcode_element_pitch(value: f64, previous: i32) -> i32 {
    if !value.is_finite() {
        return previous;
    }
    if value == 0.0 {
        0
    } else {
        value.abs().max(1.0) as i32
    }
}

fn parse_2d_pdf417(
    s: &mut CpclSession,
    rest: &str,
    vertical: bool,
    lines: &mut CpclLines,
) -> Result<Flow, String> {
    let mut it = rest.split_whitespace();
    let _code = it.next();
    let x = it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let y = it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let pairs = option_pairs(it);

    let mut barcode = BarcodePdf417 {
        binary_compaction: false,
        orientation: orientation_for(vertical),
        row_height: 6,
        security: 1,
        columns: 3,
        rows: 0,
        truncate: false,
        module_width: 2,
        by_height: 0,
    };
    for (key, v) in pairs {
        match key.as_str() {
            "XD" => barcode.module_width = barcode_element_pitch(v, barcode.module_width),
            "YD" => barcode.row_height = barcode_element_pitch(v, barcode.row_height),
            "C" => barcode.columns = v.max(0.0) as i32,
            "S" => barcode.security = v.clamp(0.0, 8.0) as i32,
            _ => {}
        }
    }

    let raw = collect_until(lines, "ENDPDF", &s.settings.clock)?;
    // Zero element pitch suppresses printing. Its data still ends at ENDPDF.
    if raw.is_empty() || barcode.module_width == 0 || barcode.row_height == 0 {
        return Ok(Flow::Continue);
    }
    s.elements.push(LabelElement::BarcodePdf417(
        BarcodePdf417WithData::from_bytes(barcode, s.position(x, y), ReversePrint::default(), raw),
    ));
    Ok(Flow::Continue)
}

fn parse_2d_qr(
    s: &mut CpclSession,
    rest: &str,
    vertical: bool,
    lines: &mut CpclLines,
) -> Result<Flow, String> {
    let mut it = rest.split_whitespace();
    let _code = it.next();
    let x = it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let y = it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let pairs = option_pairs(it);

    let mut magnification = 6i32;
    for (key, v) in pairs {
        if key == "U" {
            magnification = barcode_element_pitch(v, magnification);
        }
        // `M` selects QR model 1/2; the encoder emits model-2 symbols
        // either way (model 1 is legacy and physically near-identical).
    }

    let raw = collect_until(lines, "ENDQR", &s.settings.clock)?;
    if raw.is_empty() || magnification == 0 {
        return Ok(Flow::Continue);
    }
    let mut barcode = BarcodeQr::new(magnification, orientation_for(vertical));
    let (payload, ec) = super::qr_payload::field_data(&raw, &mut barcode.encoding)?;
    if !s.explicit_qr_masks {
        barcode.encoding.mask = None;
    }
    s.elements.push(LabelElement::BarcodeQr(BarcodeQrWithData {
        reverse_print: ReversePrint::default(),
        barcode,
        height: 0,
        position: s.position(x, y),
        data: payload,
        error_correction: ec,
    }));
    Ok(Flow::Continue)
}

fn parse_2d_maxicode(
    s: &mut CpclSession,
    rest: &str,
    lines: &mut CpclLines,
) -> Result<Flow, String> {
    let mut it = rest.split_whitespace();
    let _code = it.next();
    let x = it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let y = it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);

    let mut postal = String::new();
    let mut country = "840".to_string();
    let mut class = "001".to_string();
    let mut secondary = String::new();
    let mut terminated = false;
    while let Some(raw) = lines.next_line() {
        let line = raw.trim();
        if line.eq_ignore_ascii_case("ENDMAXICODE") {
            terminated = true;
            break;
        }
        let (tag, value) = next_token(line);
        let value = value.trim();
        match tag.to_ascii_uppercase().as_str() {
            "POST" => postal = value.to_string(),
            "CC" => country = value.to_string(),
            "SC" => class = value.to_string(),
            "MSG" => {
                let bytes = s.settings.clock.expand(value.as_bytes());
                secondary = String::from_utf8_lossy(&bytes).into_owned();
            }
            "UPS5" if value.trim() == "1" => {
                return Err(
                    "CPCL MAXICODE UPS5 structured carrier messages are not supported".to_string(),
                )
            }
            _ => {}
        }
    }

    if !terminated {
        lines.missing = Some("ENDMAXICODE");
        return Err("CPCL MAXICODE missing ENDMAXICODE".to_string());
    }

    // The IR's MaxiCode payload: class(3) + country(3) + postal followed
    // by the [)>RS01GS structured-message header; the postal code pads
    // right with zeros to 9 digits (mode-2 primary).
    let mut padded_postal = postal;
    while padded_postal.len() < 9 {
        padded_postal.push('0');
    }
    let payload = if secondary.is_empty() {
        format!("{class:0>3}{country:0>3}{padded_postal}[)>\x1e\x1d")
    } else {
        format!("{class:0>3}{country:0>3}{padded_postal}[)>\x1e\x1d{secondary}")
    };
    // Unlike other 2D commands MaxiCode honors justification and
    // ignores the V prefix (Link-OS guide p. 72).
    let mut position = s.position(x, y);
    if s.justify != Justify::Left {
        let size = crate::barcodes::maxicode::SymbolGeometry::at_density(s.dpmm as i32)?;
        linear::place(s, &mut position, false, size.width as i32);
    }
    s.elements.push(LabelElement::Maxicode(MaxicodeWithData {
        appearance: Default::default(),
        reverse_print: ReversePrint::default(),
        code: Maxicode { mode: 2 },
        position,
        data: payload,
    }));
    Ok(Flow::Continue)
}

fn parse_2d_aztec(
    s: &mut CpclSession,
    rest: &str,
    vertical: bool,
    lines: &mut CpclLines,
) -> Result<Flow, String> {
    let mut it = rest.split_whitespace();
    let _code = it.next();
    let x = it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let y = it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let pairs = option_pairs(it);

    let mut barcode = BarcodeAztec {
        orientation: orientation_for(vertical),
        magnification: 6,
        size: 0,
    };
    for (key, v) in pairs {
        match key.as_str() {
            "XD" => barcode.magnification = v.max(1.0) as i32,
            "EC" => barcode.size = v.clamp(0.0, 99.0) as i32,
            _ => {}
        }
    }

    let data = collect_until(lines, "ENDAZTEC", &s.settings.clock)?;
    if data.is_empty() {
        return Ok(Flow::Continue);
    }
    let position = s.position(x, y);
    s.elements
        .push(barcode.with_bytes(data, position, ReversePrint::default()));
    Ok(Flow::Continue)
}

fn orientation_for(vertical: bool) -> FieldOrientation {
    if vertical {
        FieldOrientation::Rotated270
    } else {
        FieldOrientation::Normal
    }
}

/// `BARCODE {type} {width} {ratio} {height} {x} {y} {data}`.
fn parse_linear_barcode(
    s: &mut CpclSession,
    rest: &str,
    raw: &[u8],
    vertical: bool,
) -> Result<(), String> {
    let (code, r) = next_token(rest);
    let (w_tok, r) = next_token(r);
    let (ratio_tok, r) = next_token(r);
    let (h_tok, r) = next_token(r);
    let (x_tok, r) = next_token(r);
    let (y_tok, r) = next_token(r);
    let data = field_data(r);
    if data.is_empty() {
        return Ok(());
    }
    let code = code.to_ascii_uppercase();
    let narrow = parse_num(w_tok)?;
    let ratio_code = ratio_tok.trim().parse::<i32>().unwrap_or(-1);
    let height = parse_num(h_tok)?;
    let x = parse_num(x_tok)?;
    let y = parse_num(y_tok)?;

    let orientation = orientation_for(vertical);
    let line = matches!(s.settings.hri_text, linear::Annotation::Default);
    // A vertical field advances along the page's y axis. The inclusive
    // dot belongs to that printer axis, even at a different output density.
    let (narrow_mm, pitch_dpi, height_dots) = if vertical {
        (s.y_mm(narrow), s.vdpi, s.w(height))
    } else {
        (s.x_mm(narrow), s.hdpi, s.h(height))
    };
    if height_dots <= 0 || narrow < 0.0 || !matches!(ratio_code, 0..=4 | 20..=30) {
        return Ok(());
    }
    let width_dots = s.line_span(narrow_mm, pitch_dpi);
    let width_ratio = cpcl_ratio(ratio_code);
    let mut position = s.position(x, y);
    let centered = FieldAlignment::Center;
    let field = |position| crate::parsers::linear::LinearField {
        position,
        orientation,
        module: width_dots,
        height: height_dots,
        ratio: if code == "PLESSEY" { 2.0 } else { width_ratio },
        caption: line.then_some(centered),
    };

    let mut element = match code.as_str() {
        "128" | "128A" | "128B" | "128C" | "128E" | "UCCEAN128" | "UCCEAN128E" => {
            let raw_data = raw
                .get(rest.len() - data.len()..)
                .ok_or("invalid CPCL Code 128 header")?;
            let (words, data) = linear::code128(&code, raw_data)?;
            Barcode128WithData {
                caption_style: Default::default(),
                codewords: Some(words),
                reverse_print: ReversePrint::default(),
                barcode: Barcode128 {
                    orientation,
                    height: height_dots,
                    line,
                    line_above: false,
                    check_digit: false,
                    mode: if code.starts_with("UCCEAN") {
                        BarcodeMode::Ucc
                    } else {
                        BarcodeMode::Automatic
                    },
                },
                width: width_dots,
                position,
                line_alignment: centered,
                data,
            }
            .into()
        }
        "39" | "39C" | "F39" | "F39C" => {
            let data = if code.starts_with('F') {
                crate::parsers::linear::full_code39(data)?
            } else {
                data.to_owned()
            };
            Barcode39WithData {
                caption_style: Default::default(),
                reverse_print: ReversePrint::default(),
                barcode: Barcode39 {
                    orientation,
                    height: height_dots,
                    line,
                    line_above: false,
                    check_digit: code.ends_with('C'),
                },
                width: width_dots,
                width_ratio,
                position,
                line_alignment: centered,
                data,
            }
            .into()
        }
        "UPCA" | "UPCA2" | "UPCA5" | "UPCE" | "UPCE2" | "UPCE5" | "EAN13" | "EAN132" | "EAN135"
        | "EAN8" | "EAN82" | "EAN85" => {
            let (kind, body, suffix) = linear::retail(&code, data)?;
            let width = kind.dot_width(width_dots, suffix.map_or(0, str::len))?;
            linear::place_retail(
                s,
                &mut position,
                vertical,
                kind,
                width_dots,
                width,
                suffix.is_some(),
            );
            let full_height = height_dots.saturating_add(kind.guard_height());
            let text = linear::Annotation::field(s, &position, vertical, width, full_height, data);
            s.elements.extend(kind.pair(field(position), body, suffix)?);
            s.elements.extend(text);
            return Ok(());
        }
        "CODABAR" | "CODABAR16" | "NW7" | "NW7HEX" => {
            field(position).codabar(data, code == "CODABAR16")?
        }
        // I2OF5G (German Post) prints plain interleaved 2 of 5.
        "I2OF5" | "INDUST2OF5" | "I2OF5G" => Barcode2of5WithData {
            caption_style: Default::default(),
            check_handling: Default::default(),
            reverse_print: ReversePrint::default(),
            barcode: Barcode2of5 {
                orientation,
                height: height_dots,
                line,
                line_above: false,
                check_digit: false,
            },
            width: width_dots,
            width_ratio,
            position,
            line_alignment: centered,
            data: data.to_string(),
        }
        .into(),
        "I2OF5C" | "INDUST2OF5C" => Barcode2of5WithData {
            caption_style: Default::default(),
            check_handling: Default::default(),
            reverse_print: ReversePrint::default(),
            barcode: Barcode2of5 {
                orientation,
                height: height_dots,
                line,
                line_above: false,
                check_digit: true,
            },
            width: width_dots,
            width_ratio,
            position,
            line_alignment: centered,
            data: data.to_string(),
        }
        .into(),
        "POSTNET" => {
            // The gap uses printer dots regardless of the selected units.
            let gap_mm = f64::from(ratio_code) / header_dpmm(pitch_dpi);
            field(position).postnet(data, s.line_span(gap_mm, pitch_dpi) as u32)?
        }
        other => {
            use crate::elements::barcode_symbol::BarcodeKind::*;
            let kind = match other {
                "93" => Code93,
                "MSI" => Msi { check: b'A' },
                "MSI10" | "PLESSEY" => Msi { check: b'B' },
                "MSI1010" => Msi { check: b'C' },
                "MSI1110" => Msi { check: b'D' },
                "PLUS2" if data.len() == 2 => EanSupplement,
                "PLUS5" if data.len() == 5 => EanSupplement,
                "PLUS2" | "PLUS5" => return Err(format!("invalid CPCL {other} supplement length")),
                _ => return Err(format!("unsupported CPCL barcode type {other}")),
            };
            if matches!(kind, Msi { .. }) && data.len() > 13 {
                return Err("CPCL MSI accepts at most 13 digits".into());
            }
            field(position).symbol(kind, data)?
        }
    };
    if vertical
        || s.justify != Justify::Left
        || matches!(s.settings.hri_text, linear::Annotation::Text { .. })
    {
        let (origin, width) = crate::parsers::linear::measure(&mut element)?;
        linear::place(s, origin, vertical, width);
        let position = origin.clone();
        // The decoded words strip subset controls from Code 128 data.
        let caption = match &element {
            LabelElement::Barcode128(b) => b.data.as_str(),
            _ => data,
        };
        let text = linear::Annotation::field(s, &position, vertical, width, height_dots, caption);
        s.elements.push(element);
        s.elements.extend(text);
    } else {
        s.elements.push(element);
    }
    Ok(())
}

impl From<Barcode128WithData> for LabelElement {
    fn from(v: Barcode128WithData) -> Self {
        LabelElement::Barcode128(v)
    }
}
impl From<Barcode39WithData> for LabelElement {
    fn from(v: Barcode39WithData) -> Self {
        LabelElement::Barcode39(v)
    }
}
impl From<BarcodeUcaWithData> for LabelElement {
    fn from(v: BarcodeUcaWithData) -> Self {
        LabelElement::BarcodeUca(v)
    }
}
impl From<BarcodeUcpeWithData> for LabelElement {
    fn from(v: BarcodeUcpeWithData) -> Self {
        LabelElement::BarcodeUcpe(v)
    }
}
impl From<BarcodeEan13WithData> for LabelElement {
    fn from(v: BarcodeEan13WithData) -> Self {
        LabelElement::BarcodeEan13(v)
    }
}
impl From<BarcodeEan8WithData> for LabelElement {
    fn from(v: BarcodeEan8WithData) -> Self {
        LabelElement::BarcodeEan8(v)
    }
}
impl From<Barcode2of5WithData> for LabelElement {
    fn from(v: Barcode2of5WithData) -> Self {
        LabelElement::Barcode2of5(v)
    }
}

/// CPCL ratio codes: 0-4 → 1.5..3.5 : 1, 20-30 → 2.0..3.0 : 1.
fn cpcl_ratio(code: i32) -> f64 {
    match code {
        0 => 1.5,
        1 => 2.0,
        2 => 2.5,
        3 => 3.0,
        4 => 3.5,
        n if (20..=30).contains(&n) => n as f64 / 10.0,
        _ => 2.0,
    }
}

/// `BOX {x0} {y0} {x1} {y1} {thickness}`.
fn parse_box(s: &mut CpclSession, args: &[&str]) -> Result<(), String> {
    if args.len() < 5 {
        return Err(format!(
            "CPCL BOX command requires 5 parameters, got {}",
            args.len()
        ));
    }
    let x0 = parse_num(args[0])?;
    let y0 = parse_num(args[1])?;
    let x1 = parse_num(args[2])?;
    let y1 = parse_num(args[3])?;
    let thickness = parse_num(args[4])?;
    // Both X endpoints are included. The final Y is exclusive.
    let width = s.line_span(s.x_mm((x1 - x0).abs()), s.hdpi);
    let height = s.h((y1 - y0).abs()).max(1);
    let border = s
        .line_span(s.x_mm(thickness), s.hdpi)
        .min(width.min(height));
    artwork::rectangle(
        s,
        GraphicBox {
            reverse_print: ReversePrint::default(),
            position: s.position(x0.min(x1), y0.min(y1)),
            width,
            height,
            border_thickness: border,
            corner_rounding: 0,
            line_color: LineColor::Black,
        },
        false,
    )
}

/// `LINE`/`INVERSE-LINE {x0} {y0} {x1} {y1} {thickness}`. Axis-aligned
/// lines become filled boxes; diagonals use the diagonal element. The
/// inverse variant reverses the same stroke against the ink already drawn.
fn parse_line_graphic(s: &mut CpclSession, args: &[&str], inverse: bool) -> Result<(), String> {
    let name = if inverse { "INVERSE-LINE" } else { "LINE" };
    if args.len() < 5 {
        return Err(format!(
            "CPCL {name} command requires 5 parameters, got {}",
            args.len()
        ));
    }
    let x0 = parse_num(args[0])?;
    let y0 = parse_num(args[1])?;
    let x1 = parse_num(args[2])?;
    let y1 = parse_num(args[3])?;
    let thickness = parse_num(args[4])?;

    let position = s.position(x0.min(x1), y0.min(y1));
    let reverse_print = ReversePrint {
        value: inverse || s.settings.xor,
    };
    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();

    if y0 == y1 || x0 == x1 {
        let (span_x, span_y) = if y0 == y1 {
            (dx, thickness)
        } else {
            (thickness, dy)
        };
        let width = s.line_span(s.x_mm(span_x), s.hdpi);
        let height = s.line_span(s.y_mm(span_y), s.vdpi);
        artwork::rectangle(
            s,
            GraphicBox {
                reverse_print,
                position,
                width,
                height,
                border_thickness: width.min(height),
                corner_rounding: 0,
                line_color: LineColor::Black,
            },
            x0 == x1 && y0 != y1,
        )
    } else {
        s.elements
            .push(LabelElement::DiagonalLine(GraphicDiagonalLine {
                reverse_print,
                position,
                width: s.w(dx).max(1),
                height: s.h(dy).max(1),
                border_thickness: s.line_span(s.x_mm(thickness), s.hdpi),
                line_color: LineColor::Black,
                top_to_bottom: (x1 > x0) == (y1 > y0),
            }));
        Ok(())
    }
}

fn collect_until(
    lines: &mut CpclLines,
    end_tag: &'static str,
    clock: &super::clock::Clock,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while let Some(raw) = lines.next_line_bytes() {
        if raw.trim_ascii().eq_ignore_ascii_case(end_tag.as_bytes()) {
            out.pop(); // The last record's line ending separates it from the end tag.
            return Ok(out);
        }
        out.extend_from_slice(&clock.expand(raw));
        out.push(b'\n');
    }
    lines.missing = Some(end_tag);
    Err(format!("CPCL data block missing {end_tag}"))
}

/// Split off the first whitespace-delimited token and the remainder.
fn next_token(rest: &str) -> (&str, &str) {
    let rest = rest.trim_start();
    match rest.find(char::is_whitespace) {
        Some(end) => (&rest[..end], &rest[end..]),
        None => (rest, ""),
    }
}

fn field_data(rest: &str) -> &str {
    rest.strip_prefix(' ')
        .or_else(|| rest.strip_prefix('\t'))
        .unwrap_or(rest)
}

fn parse_num(token: &str) -> Result<f64, String> {
    token
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("invalid numeric parameter {token:?}"))
}

// ── line cursor ─────────────────────────────────────────────────────

pub(super) enum Placement<'a> {
    Packed {
        vertical: bool,
        hex: bool,
    },
    Pcx {
        turns: u8,
        mag: Option<(f64, f64)>,
        raw: &'a [u8],
    },
}

pub(super) enum CpclCommand<'a> {
    Line(&'a [u8]),
    Graphic {
        header: &'a [u8],
        image: InkBitmap,
        x: f64,
        y: f64,
        placement: Placement<'a>,
    },
}

pub(super) struct CpclLines<'a> {
    coordinates: placement::Coordinates,
    data: &'a [u8],
    pos: usize,
    missing: Option<&'static str>,
    units: Units,
    vdpi: f64,
}

impl<'a> CpclLines<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            missing: None,
            coordinates: Default::default(),
            units: Units::Dots,
            vdpi: 203.0,
        }
    }

    /// Command headers are text; counted graphic data is always raw bytes.
    /// This scanner is shared with the formatter so both honor the same
    /// payload boundaries, including dimensions expressed in physical units.
    pub(super) fn next_command(
        &mut self,
    ) -> Result<Option<CpclCommand<'a>>, crate::job::ScanError> {
        let start = self.pos;
        let Some(line) = self.next_line_bytes() else {
            return Ok(None);
        };
        let trimmed = line.trim_ascii_start();
        let name = trimmed
            .split(u8::is_ascii_whitespace)
            .next()
            .unwrap_or_default();
        let name = String::from_utf8_lossy(name).to_ascii_uppercase();
        let hex = matches!(
            name.as_str(),
            "EG" | "EXPANDED-GRAPHICS" | "VEG" | "VEXPANDED-GRAPHICS"
        );
        let pcx = matches!(
            name.as_str(),
            "PCX" | "PCX90" | "PCX180" | "PCX270" | "PCXMAG"
        );
        if pcx
            || hex
            || matches!(
                name.as_str(),
                "CG" | "COMPRESSED-GRAPHICS" | "VCG" | "VCOMPRESSED-GRAPHICS"
            )
        {
            let mut pos = start + line.len() - trimmed.len() + name.len();
            let mut params = [0.0; 4];
            let count = if pcx && name != "PCXMAG" { 2 } else { 4 };
            let origin = if pcx { 0 } else { 2 };
            for (i, value) in params[..count].iter_mut().enumerate() {
                if (origin..origin + 2).contains(&i)
                    && let Some(coord) = self.coordinates.axes[i - origin]
                {
                    *value = f64::from(coord);
                    continue;
                }
                while self
                    .data
                    .get(pos)
                    .is_some_and(|b| matches!(b, b' ' | b'\t'))
                {
                    pos += 1;
                }
                let begin = pos;
                while self.data.get(pos).is_some_and(|b| !b.is_ascii_whitespace()) {
                    pos += 1;
                }
                let token = std::str::from_utf8(&self.data[begin..pos])
                    .map_err(|_| "invalid CPCL graphics header")?;
                *value = parse_num(token)?;
            }
            if !matches!(self.data.get(pos), Some(b' ' | b'\t')) {
                return Err("CPCL graphics payload requires a separator space".into());
            }
            pos += 1; // exactly one separator; additional spaces are binary data
            let header = &self.data[start..pos];
            if pcx {
                let bytes = &self.data[pos..];
                if bytes.get(2..4) != Some(&[1, 1]) || bytes.get(65) != Some(&1) {
                    return Err("CPCL PCX requires a 1-bit single-plane RLE image".into());
                }
                let (image, len) = crate::parsers::graphics::pcx(bytes)?;
                // Unlike the counted formats, PCX ends at the last decoded
                // scanline. Reject a truncated run that borrowed command bytes.
                match bytes.get(len) {
                    Some(b'\r' | b'\n') => {}
                    Some(_) => return Err("Missing line ending after CPCL PCX".into()),
                    None => {
                        return Err(crate::job::ScanError::Truncated(
                            "Missing line ending after CPCL PCX",
                        ))
                    }
                }
                self.pos = pos + len;
                let turns = match name.as_str() {
                    "PCX90" => 1,
                    "PCX180" => 2,
                    "PCX270" => 3,
                    _ => 0,
                };
                let mag = (name == "PCXMAG").then_some((params[2], params[3]));
                return Ok(Some(CpclCommand::Graphic {
                    header,
                    image,
                    x: params[0],
                    y: params[1],
                    placement: Placement::Pcx {
                        turns,
                        mag,
                        raw: &bytes[..len],
                    },
                }));
            }
            let row_bytes = params[0];
            let unit_scale = match self.units {
                Units::Dots => 1.0,
                Units::Millimeters => header_dpmm(self.vdpi),
                Units::Centimeters => 10.0 * header_dpmm(self.vdpi),
                Units::Inches => 25.4 * header_dpmm(self.vdpi),
            };
            let height = (params[1] * unit_scale).round();
            if row_bytes.fract() != 0.0
                || !(1.0..=999.0).contains(&row_bytes)
                || !(1.0..=65535.0).contains(&height)
            {
                return Err("CPCL graphic dimensions are out of range".into());
            }
            let total = (row_bytes as usize)
                .checked_mul(height as usize)
                .ok_or("CPCL graphic dimensions overflow")?;
            let need = total
                .checked_mul(if hex { 2 } else { 1 })
                .ok_or("CPCL graphic dimensions overflow")?;
            if need > self.data.len() - pos {
                return Err(crate::job::ScanError::Truncated(
                    "CPCL graphics data shorter than declared",
                ));
            }
            let data = if hex {
                let mut data = Vec::with_capacity(total);
                let mut high = None;
                while data.len() < total {
                    let b = *self.data.get(pos).ok_or(crate::job::ScanError::Truncated(
                        "CPCL EG graphics data shorter than declared",
                    ))?;
                    pos += 1;
                    if b.is_ascii_whitespace() {
                        continue;
                    }
                    let digit = (b as char)
                        .to_digit(16)
                        .ok_or("invalid CPCL EG hexadecimal data")?
                        as u8;
                    if let Some(hi) = high.take() {
                        data.push((hi << 4) | digit);
                    } else {
                        high = Some(digit);
                    }
                }
                data
            } else {
                let data = self.data[pos..pos + total].to_vec();
                pos += total;
                data
            };
            self.pos = pos;
            return Ok(Some(CpclCommand::Graphic {
                header,
                image: InkBitmap {
                    width: row_bytes as u32 * 8,
                    height: height as u32,
                    row_bytes: row_bytes as usize,
                    bits: data,
                },
                x: params[2],
                y: params[3],
                placement: Placement::Packed {
                    vertical: name.starts_with('V'),
                    hex,
                },
            }));
        }
        match name.as_str() {
            "X" | "Y" | "XY" => self.coordinates.set(&name, &trimmed[name.len()..]),
            "PRINT" | "END" | "ABORT" => self.coordinates = Default::default(),
            _ if trimmed.starts_with(b"!") => {
                self.coordinates = Default::default();
                self.units = Units::Dots;
                self.vdpi = std::str::from_utf8(&trimmed[1..])
                    .ok()
                    .and_then(|s| s.split_whitespace().nth(2))
                    .and_then(|s| parse_num(s).ok())
                    .filter(|v| *v > 0.0)
                    .unwrap_or(203.0);
            }
            "IN-DOTS" => self.units = Units::Dots,
            "IN-INCHES" => self.units = Units::Inches,
            "IN-CENTIMETERS" => self.units = Units::Centimeters,
            "IN-MILLIMETERS" => self.units = Units::Millimeters,
            _ => {}
        }
        Ok(Some(CpclCommand::Line(line)))
    }

    /// Raw physical lines are used inside text/barcode blocks; their data
    /// must not be mistaken for commands or stripped by the formatter.
    pub(super) fn next_line_bytes(&mut self) -> Option<&'a [u8]> {
        if self.pos >= self.data.len() {
            return None;
        }
        let start = self.pos;
        while self.pos < self.data.len() && !matches!(self.data[self.pos], b'\r' | b'\n') {
            self.pos += 1;
        }
        let line = &self.data[start..self.pos];
        if self.data.get(self.pos) == Some(&b'\r') {
            self.pos += 1;
        }
        if self.data.get(self.pos) == Some(&b'\n') {
            self.pos += 1;
        }
        Some(line)
    }

    pub(super) fn next_line(&mut self) -> Option<String> {
        self.next_line_bytes()
            .map(|line| String::from_utf8_lossy(line).into_owned())
    }
}

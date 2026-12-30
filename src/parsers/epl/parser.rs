use super::super::retail::Retail;
use super::clock::Clock;
use super::fonts::{text_cell, TextSettings};
use super::variables::Values;
use crate::elements::barcode_128::{Barcode128, Barcode128WithData, BarcodeMode};
use crate::elements::barcode_2of5::{Barcode2of5, Barcode2of5WithData};
use crate::elements::barcode_39::{Barcode39, Barcode39WithData};
use crate::elements::barcode_aztec::{BarcodeAztec, BarcodeAztecWithData};
use crate::elements::barcode_datamatrix::{
    BarcodeDatamatrix, BarcodeDatamatrixWithData, DatamatrixRatio,
};
use crate::elements::barcode_pdf417::{BarcodePdf417, BarcodePdf417WithData};
use crate::elements::barcode_qr::{BarcodeQr, BarcodeQrWithData, QrErrorCorrectionLevel};
use crate::elements::barcode_symbol::{BarcodeKind, BarcodeSymbol, BarcodeSymbolWithData};
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_block::FieldBlock;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::font::FontInfo;
use crate::elements::font_face::FontFace;
use crate::elements::graphic_box::GraphicBox;
use crate::elements::graphic_field::{GraphicField, GraphicFieldFormat, GraphicFieldMode};
use crate::elements::label_element::LabelElement;
use crate::elements::label_info::LabelInfo;
use crate::elements::label_position::LabelPosition;
use crate::elements::line_color::LineColor;
use crate::elements::maxicode::{Maxicode, MaxicodeWithData};
use crate::elements::reverse_print::ReversePrint;
use crate::elements::text_field::TextField;
use crate::elements::text_flow::{TextCell, TextDirection, TextFlow, TextOrigin};
use std::{ops::Range, rc::Rc};

// EPL Programming Guide, q/Q/R (pp. 137–143). Media settings belong to
// the job, not to the image buffer cleared by N or consumed by P.
#[derive(Default)]
struct Media {
    width: Option<u16>,
    height: Option<u16>,
    width_overridden: bool,
    height_warning: Option<crate::job::MediaReason>,
    changed: [bool; 2],
    spans: [Option<std::ops::Range<usize>>; 2],
    invalid: [bool; 2],
}

fn dots(value: &str) -> Option<u16> {
    let value = value.trim();
    if !value.as_bytes().first()?.is_ascii_digit() {
        return None;
    }
    value.parse().ok()
}

impl Media {
    // Record the event as it happens. A later q/Q may correct the setting for
    // subsequent labels, but cannot undo a declaration we already ignored.
    fn record_ignored(
        trace: &mut crate::job::Trace,
        index: usize,
        data: &[u8],
        span: std::ops::Range<usize>,
    ) -> Result<(), String> {
        if !trace.enabled {
            return Ok(());
        }
        let diagnostics = &mut trace.page(index).diagnostics;
        // Never silently discard declarations the user needs to review.
        if diagnostics.len() >= 64 {
            trace.cursor.fail("limit.exceeded", index + 1, span);
            return Err("Too many invalid EPL declarations on one label".into());
        }
        let slice = &data[span.clone()];
        diagnostics.push(crate::job::Diagnostic {
            code: "media.invalid_ignored",
            severity: crate::job::Severity::Warning,
            page: index + 1,
            bytes: Some(span),
            message: "Invalid EPL size declaration ignored for the fixed page.",
            declaration: Some(String::from_utf8_lossy(&slice[..slice.len().min(96)]).into_owned()),
        });
        Ok(())
    }

    fn record(
        &mut self,
        trace: &mut crate::job::Trace,
        index: usize,
        data: &[u8],
        resized: bool,
    ) -> Result<(), String> {
        if !trace.enabled {
            return Ok(());
        }
        let page = trace.page(index);
        page.width_inherited = !self.changed[0];
        page.height_inherited = !self.changed[1];
        for axis in 0..2 {
            // A declaration on this page is already in its event history.
            if !self.changed[axis]
                && self.invalid[axis]
                && let Some(span) = self.spans[axis].clone()
            {
                Self::record_ignored(trace, index, data, span)?;
            }
        }
        self.changed = [false; 2];
        if self.width_overridden {
            trace.warn(
                index,
                "media.reference",
                self.spans[0].clone(),
                "EPL R overrides q. Using the configured print head width.",
            );
        }
        if let Some(reason) = self.height_warning {
            trace.approximate_media(index, self.spans[1].clone(), reason);
        }
        if resized {
            trace.warn(
                index,
                "media.resized",
                None,
                "EPL q/Q can clear the image buffer. The preview retains earlier fields.",
            );
        }
        Ok(())
    }

    fn set_width(&mut self, value: &str) -> Result<(), &'static str> {
        self.width = Some(
            dots(value)
                .filter(|&n| n > 0)
                .ok_or("expected a positive width in dots")?,
        );
        self.width_overridden = false;
        Ok(())
    }

    fn set_length(&mut self, parameters: &str) -> Result<(), &'static str> {
        let (length, rest) = parameters
            .split_once(',')
            .ok_or("expected length and gap in dots")?;
        let length = dots(length).ok_or("invalid length in dots")?;
        // Zebra's black mark example uses Q609,B25+5. Also accept a
        // comma before the optional signed offset, as in the manual.
        let (media, suffix) = rest.split_at(rest.find([',', '+', '-']).unwrap_or(rest.len()));
        let offset = if suffix.is_empty() {
            None
        } else {
            let field = suffix.strip_prefix(',').unwrap_or(suffix).trim();
            let magnitude = field.strip_prefix(['+', '-']).unwrap_or(field);
            let dots = i32::from(dots(magnitude).ok_or("invalid media offset")?);
            Some(if field.starts_with('-') { -dots } else { dots })
        };
        let media = media.trim();
        let black_mark = media.strip_prefix('B');
        let gap = dots(black_mark.unwrap_or(media)).ok_or("invalid gap or mark in dots")?;
        if black_mark.is_some() && (gap == 0 || offset.is_none()) {
            return Err("a black mark requires a thickness and offset");
        }
        if gap == 0 {
            // On continuous stock the first parameter is a feed distance.
            self.height = None;
            self.height_warning = Some(crate::job::MediaReason::Continuous { feed_dots: length });
        } else {
            if length == 0 {
                return Err("expected a positive label length in dots");
            }
            self.height = Some(length);
            self.height_warning = if black_mark.is_some() {
                Some(crate::job::MediaReason::BlackMark {
                    mark_dots: Some(gap),
                    offset_dots: offset,
                })
            } else {
                offset
                    .filter(|d| *d != 0)
                    .map(|offset_dots| crate::job::MediaReason::Offset { offset_dots })
            };
        }
        Ok(())
    }
}

pub struct EplParser;

impl Default for EplParser {
    fn default() -> Self {
        Self
    }
}

impl EplParser {
    pub fn new() -> Self {
        EplParser
    }

    pub fn parse(&self, epl_data: &[u8]) -> Result<Vec<LabelInfo>, String> {
        // File previews are dot-native and leave both canvas axes unset.
        self.parse_with_policy(
            epl_data,
            8,
            crate::parsers::ParsePolicy {
                epl_origin: crate::EplOrigin::Centered,
                ..Default::default()
            },
            &mut crate::job::Trace::default(),
        )
    }

    pub(crate) fn parse_with_policy(
        &self,
        epl_data: &[u8],
        dpmm: i32,
        policy: crate::parsers::ParsePolicy,
        trace: &mut crate::job::Trace,
    ) -> Result<Vec<LabelInfo>, String> {
        if policy.use_declared_dimensions && dpmm <= 0 {
            return Err("EPL media requires a positive dots-per-mm value".into());
        }
        let mut media = Media::default();
        let mut resized_after_drawing = false;
        let mm = |dots: u16| f64::from(dots) / f64::from(dpmm);
        let mut results = Vec::new();
        let mut current_elements: Vec<LabelElement> = Vec::new();
        let mut ref_x = 0i32;
        let mut ref_y = 0i32;
        let mut inverted = false;
        let mut settings = TextSettings::default();
        let mut files = super::download::Files::default();

        use super::forms::{Command, Stream};
        let mut stream = Stream::new(epl_data, Clock::new(trace.timestamp()));
        let mut counters = Vec::new();
        while let Some(record) = stream.next(trace, results.len() + 1)? {
            let start = record.bytes.start;
            let end = record.bytes.end;
            let raw = match record.command {
                Command::File(file) => {
                    files
                        .download(epl_data, file)
                        .map_err(|e| trace.cursor.command_error(e))?;
                    continue;
                }
                Command::Graphic(span) => {
                    current_elements.push(parse_epl_graphic_write(epl_data, span, ref_x, ref_y));
                    continue;
                }
                Command::Text(raw) => raw,
            };
            let source = &epl_data[record.bytes.clone()];
            if matches!(source.get(..2), Some(b"TS" | b"TD" | b"TT")) {
                stream
                    .clock
                    .configure(source)
                    .map_err(|e| trace.cursor.command_error(e))?;
                continue;
            }
            let data_field = matches!(raw.first(), Some(b'A' | b'B' | b'b'));
            let values = stream.values().cloned();
            let clock = stream.clock;
            let raw = if (data_field || raw.starts_with(b"GG"))
                && (values.is_some() || source.windows(2).any(|w| matches!(w, b"TD" | b"TT")))
            {
                values
                    .as_deref()
                    .unwrap_or(&Values::default())
                    .expand(source, clock, 0, &mut stream.remaining)
                    .map_err(|e| trace.cursor.command_error(e))?
            } else {
                raw
            };
            let raw_line = raw.as_ref();
            if data_field {
                let before = current_elements.len();
                let field = FieldContext {
                    ref_x,
                    ref_y,
                    dpmm,
                    settings,
                };
                field.draw(raw_line, &mut current_elements, trace, Some(results.len()))?;
                if trace.declared()
                    && let Some(values) = values.filter(|v| v.advancing())
                    && source
                        .windows(2)
                        .any(|w| w[0] == b'C' && w[1].is_ascii_digit())
                {
                    counters.push(CounterField {
                        slots: before..current_elements.len(),
                        source: record.bytes,
                        values,
                        clock,
                        field,
                    });
                }
                continue;
            }
            let line = String::from_utf8_lossy(raw_line);
            let line = line.trim();
            if line == "N" {
                trace.cursor.opened = Some(start);
                current_elements.clear();
                counters.clear();
                trace.discard_commands(results.len());
                trace.clear_quantity();
                trace.omitted_barcode = None;
                resized_after_drawing = false;
                // N clears the buffer. The margins and feed direction
                // are printer settings (EPL guide pp. 122, 143, 170).
                continue;
            }

            if line.starts_with('C') && line.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
                trace.counter();
            }
            if matches!(line, "ZT" | "ZB") {
                inverted = line == "ZB";
                continue;
            }

            if line.starts_with('q') || policy.use_declared_dimensions && line.starts_with('Q') {
                // File positioning is independent of diagnostics. Declared stock
                // is still checked for both following and fixed paper jobs.
                if !policy.use_declared_dimensions && policy.epl_origin == crate::EplOrigin::Legacy
                {
                    continue;
                }
                let (command, parameters) = line.split_at(1);
                let result = if command == "q" {
                    media.set_width(parameters)
                } else {
                    media.set_length(parameters)
                };
                // q reformats the horizontal buffer and supersedes the
                // left margin from R. Centered file previews leave the
                // caller's canvas size unchanged.
                if command == "q" && result.is_ok() {
                    ref_x = 0;
                }
                if !policy.use_declared_dimensions {
                    continue;
                }
                let axis = usize::from(command == "Q");
                let span = start..end;
                media.changed[axis] = true;
                media.spans[axis] = Some(span.clone());
                media.invalid[axis] = result.is_err();
                if let Err(reason) = result {
                    // Only a standalone text media record can be overridden.
                    // Never let an embedded delimiter hide a truncated command.
                    if !policy.ignore_invalid_media
                        || raw_line
                            .trim_ascii()
                            .iter()
                            .any(|v| !v.is_ascii_graphic() && !matches!(*v, b' ' | b'\t'))
                    {
                        trace.cursor.fail("media.invalid", results.len() + 1, span);
                        return Err(format!(
                            "EPL {command} command on label {}: {reason}",
                            results.len() + 1
                        ));
                    }
                    Media::record_ignored(trace, results.len(), epl_data, span)?;
                    if axis == 0 {
                        media.width = None;
                        media.width_overridden = false;
                    } else {
                        media.height = None;
                        media.height_warning = None;
                    }
                }
                resized_after_drawing |= !current_elements.is_empty();
                continue;
            }

            if is_epl_reference_point(line) {
                // R selects the full print head, superseding an earlier q.
                if media.width.take().is_some() && policy.use_declared_dimensions {
                    media.width_overridden = true;
                    media.spans[0] = Some(start..end);
                }
                let parts: Vec<&str> = line[1..].splitn(2, ',').collect();
                if let Some(s) = parts.first() {
                    ref_x = s.trim().parse().unwrap_or(0);
                }
                if let Some(s) = parts.get(1) {
                    ref_y = s.trim().parse().unwrap_or(0);
                }
                continue;
            }

            if let Some(params) = line.strip_prefix('I') {
                settings.select(params);
                continue;
            }
            // The resident Latin zero is plain by default. The embedded
            // mono face uses a dot to distinguish the marked variant.
            // oR changes subsequent fields, including across a buffer clear.
            if matches!(line, "oR0" | "oR" | "o") {
                settings.marked_zero = line == "oR0" && !settings.marked_zero;
                continue;
            }
            if let Some(space) = line.strip_prefix('i') {
                if let Ok(n @ 0..=9) = space.trim().parse() {
                    settings.asian_spacing = n;
                }
                continue;
            }

            if let Some(args) = line.strip_prefix("GG") {
                current_elements.push(
                    files
                        .recall(args, ref_x, ref_y)
                        .map_err(|e| trace.cursor.command_error(e))?,
                );
                continue;
            }
            if let Some(args) = line.strip_prefix("GK") {
                files
                    .erase(args)
                    .map_err(|e| trace.cursor.command_error(e))?;
                continue;
            }
            if line.starts_with("LO") || line.starts_with("LW") || line.starts_with("LE") {
                current_elements.push(parse_epl_line(line, ref_x, ref_y)?);
                continue;
            }

            if line.starts_with("LS") {
                if let Some(el) = parse_epl_diagonal(line, ref_x, ref_y)? {
                    current_elements.push(el);
                }
                continue;
            }

            if line.starts_with('X') {
                if let Some(el) = parse_epl_box(line, ref_x, ref_y)? {
                    current_elements.push(el);
                }
                continue;
            }

            if (!current_elements.is_empty() || trace.omitted_barcode.is_some())
                && is_epl_print_command(line, policy.require_complete || trace.detailed_preview)
            {
                trace.check_barcodes(results.len() + 1)?;
                trace.sets(&line[1..], 65535);
                media.record(trace, results.len(), epl_data, resized_after_drawing)?;
                trace.commit_batch(results.len(), policy)?;
                resized_after_drawing = false;
                let label = LabelInfo {
                    print_width: i32::from(media.width.unwrap_or(0)),
                    inverted,
                    mirrored: false,
                    label_width_mm: media
                        .width
                        .filter(|_| policy.use_declared_dimensions)
                        .map(mm),
                    label_height_mm: media.height.map(mm),
                    elements: std::mem::take(&mut current_elements),
                };
                if !counters.is_empty() {
                    expand_sets(
                        &label,
                        &counters,
                        results.len(),
                        epl_data,
                        trace,
                        &mut stream.remaining,
                    )?;
                    counters.clear();
                }
                trace.finish(results.len()..results.len() + 1, record.finish);
                results.push(label);
            }
        }

        trace.check_barcodes(results.len() + 1)?;
        // Handle labels without trailing P
        if !current_elements.is_empty() {
            let end = epl_data.len();
            if policy.require_complete {
                trace.cursor.unfinished("P", results.len() + 1, end..end);
                return Err("Incomplete EPL label: missing P".into());
            }
            if trace.detailed_preview {
                trace.warn(
                    results.len(),
                    "job.incomplete",
                    Some(end..end),
                    "Unfinished label. Add the final EPL print command before export.",
                );
            }
            policy.check_count(results.len() + 1, trace)?;
            media.record(trace, results.len(), epl_data, resized_after_drawing)?;
            trace.finish(results.len()..results.len() + 1, end);
            results.push(LabelInfo {
                print_width: i32::from(media.width.unwrap_or(0)),
                inverted,
                mirrored: false,
                label_width_mm: media
                    .width
                    .filter(|_| policy.use_declared_dimensions)
                    .map(mm),
                label_height_mm: media.height.map(mm),
                elements: current_elements,
            });
        }

        Ok(results)
    }
}

#[derive(Clone, Copy)]
struct FieldContext {
    ref_x: i32,
    ref_y: i32,
    dpmm: i32,
    settings: TextSettings,
}

impl FieldContext {
    fn draw(
        &self,
        raw: &[u8],
        output: &mut Vec<LabelElement>,
        trace: &mut crate::job::Trace,
        format: Option<usize>,
    ) -> Result<(), String> {
        let Self {
            ref_x,
            ref_y,
            settings,
            dpmm,
        } = *self;
        let before = output.len();
        if raw.starts_with(b"A") {
            let line = settings
                .encoding
                .decode(raw)
                .map_err(|e| format!("EPL A: {e}"))?;
            parse_epl_text(&line, ref_x, ref_y, dpmm, &settings, output)?;
            if trace.track_fields
                && let Some(index) = format
            {
                trace.remember(index, before..output.len());
            }
            return Ok(());
        }
        if raw.starts_with(b"B") {
            output.extend(parse_epl_barcode(
                &String::from_utf8_lossy(raw),
                raw,
                ref_x,
                ref_y,
            )?);
        } else if let Some(el) = parse_epl_2d_barcode(raw, ref_x, ref_y, trace, format, before + 1)
            .map_err(|e| trace.cursor.command_error(e))?
        {
            output.push(el);
        }
        trace.barcode_result(output.len() > before);
        if let Some(index) = format {
            // Counter sets replay this field with the same slots and source.
            trace.remember(index, before..output.len());
        }
        Ok(())
    }
}

// Re-evaluate only counter-dependent fields, in place and in their original
// encoding. Replaying an entire job would also repeat device state changes.
struct CounterField<'a> {
    slots: Range<usize>,
    source: Range<usize>,
    values: Rc<Values<'a>>,
    clock: Clock<'a>,
    field: FieldContext,
}

// Count the heap storage that LabelInfo::clone duplicates in addition to the
// element array. Font resources are Arc-backed. Refuse a new element kind
// until its ownership has been accounted for here.
fn counter_set_cost(label: &LabelInfo) -> usize {
    use LabelElement::*;
    let mut cost = std::mem::size_of_val(label.elements.as_slice());
    for element in &label.elements {
        let bytes = match element {
            GraphicBox(_) | DiagonalLine(_) => 0,
            GraphicField(g) => g.data.len(),
            Text(t) => t.text.len().saturating_add(t.font.name.len()),
            Barcode128(b) => b
                .data
                .len()
                .saturating_add(b.codewords.as_ref().map_or(0, Vec::len)),
            Barcode39(b) => b.data.len(),
            Barcode2of5(b) => b.data.len(),
            BarcodeUca(b) => b.data.len(),
            BarcodeUcpe(b) => b.data.len(),
            BarcodeEan13(b) => b.data.len(),
            BarcodeEan8(b) => b.data.len(),
            BarcodeSymbol(b) => b.data.len(),
            BarcodeAztec(b) => b.data.len(),
            Maxicode(b) => b.data.len(),
            BarcodeDatamatrix(b) => b
                .data
                .len()
                .saturating_add(b.data_bytes.as_ref().map_or(0, Vec::len)),
            BarcodePdf417(b) => b
                .data
                .len()
                .saturating_add(b.data_bytes.as_ref().map_or(0, Vec::len)),
            BarcodeQr(b) => {
                let segments = b.barcode.encoding.segments.as_slice();
                let size = b.data.len().saturating_add(std::mem::size_of_val(segments));
                segments
                    .iter()
                    .fold(size, |n, seg| n.saturating_add(seg.bytes.len()))
            }
            _ => return usize::MAX,
        };
        cost = cost.saturating_add(bytes);
    }
    cost
}

fn expand_sets<'a>(
    label: &LabelInfo,
    counters: &[CounterField<'a>],
    index: usize,
    data: &'a [u8],
    trace: &mut crate::job::Trace,
    remaining: &mut usize,
) -> Result<(), String> {
    let Some(batch) = trace.page(index).batch else {
        return Ok(());
    };
    // Reserve all deep copies before constructing the first additional set.
    // Expanding the counter-dependent fields also debits this same budget.
    let cost = counter_set_cost(label);
    let total = cost.saturating_mul(batch.sets.saturating_sub(1));
    if total > *remaining {
        let set = *remaining / cost + 1;
        trace.cursor.page = Some(index + 1 + set * batch.copies_per_set);
        return Err(trace.cursor.command_error(crate::job::ScanError::Limit(
            "EPL counter batch exceeds expansion limit",
        )));
    }
    *remaining -= total;
    for set in 1..batch.sets {
        let page = index + 1 + set * batch.copies_per_set;
        trace.cursor.page = Some(page);
        let mut next = label.clone();
        for entry in counters.iter().rev() {
            trace.cursor.at(Some(page), entry.source.clone());
            let raw = entry
                .values
                .expand(&data[entry.source.clone()], entry.clock, set, remaining)
                .map_err(|e| trace.cursor.command_error(e))?;
            let mut fields = Vec::new();
            // Only the payload changes between sets. Quality findings for
            // the symbol options are shared by all copies of this format.
            entry.field.draw(&raw, &mut fields, trace, None)?;
            trace.check_barcodes(page)?;
            next.elements.splice(entry.slots.clone(), fields);
        }
        trace.page(index).additional_sets.push(next);
    }
    Ok(())
}

fn is_epl_reference_point(line: &str) -> bool {
    line.strip_prefix('R').is_some_and(|p| {
        p.trim_start()
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_digit)
    })
}

fn is_epl_print_command(line: &str, require_complete: bool) -> bool {
    let Some(args) = line.strip_prefix('P') else {
        return false;
    };
    if args.is_empty() {
        return !require_complete;
    }
    // EPL2 Programming Guide, P (p. 135). Recognize the optional copy
    // count without expanding it. A bare P can be a truncated command.
    let quantity = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match args.split_once(',') {
        Some((sets, copies)) => quantity(sets) && quantity(copies),
        None => quantity(args),
    }
}

fn epl_rotation(rotation: i32) -> FieldOrientation {
    match rotation {
        1 => FieldOrientation::Rotated90,
        2 => FieldOrientation::Rotated180,
        3 => FieldOrientation::Rotated270,
        _ => FieldOrientation::Normal,
    }
}

/// Read only the quoted data segments. Functional characters outside
/// the strings are interpreted separately by the Code 128 encoder.
fn epl_fixed_bytes(line: &[u8]) -> Option<(&str, Vec<u8>)> {
    let first = line.iter().position(|&b| b == b'"')?;
    let params = std::str::from_utf8(line.get(1..first)?)
        .ok()?
        .trim_end()
        .trim_end_matches(',');
    let mut input = line[first..].iter().copied();
    let mut quoted = false;
    let mut data = Vec::with_capacity(line.len() - first);
    while let Some(byte) = input.next() {
        match byte {
            b'"' => quoted = !quoted,
            b'\\' if quoted => data.push(input.next()?),
            _ if quoted => data.push(byte),
            _ => {}
        }
    }
    (!quoted && !data.is_empty()).then_some((params, data))
}

fn epl_fixed_data(line: &str) -> Option<(&str, String)> {
    let (params, data) = epl_fixed_bytes(line.as_bytes())?;
    Some((params, String::from_utf8(data).ok()?))
}

fn parse_epl_text(
    line: &str,
    ref_x: i32,
    ref_y: i32,
    dpmm: i32,
    settings: &TextSettings,
    output: &mut Vec<LabelElement>,
) -> Result<(), String> {
    let Some((param_str, text)) = epl_fixed_data(line) else {
        return Ok(());
    };
    let parts: Vec<&str> = param_str.split(',').collect();

    if parts.len() < 7 {
        return Err(format!(
            "EPL A command requires at least 7 parameters, got {}",
            parts.len()
        ));
    }

    let x: i32 = parts[0].trim().parse().unwrap_or(0);
    let y: i32 = parts[1].trim().parse().unwrap_or(0);
    let rotation: i32 = parts[2].trim().parse().unwrap_or(0);
    let font_num: i32 = parts[3].trim().parse().unwrap_or(1);
    let h_mult = parts[4].trim().parse::<i32>().unwrap_or(1).clamp(1, 8);
    let v_mult = parts[5].trim().parse::<i32>().unwrap_or(1).clamp(1, 9);

    let reverse = parts[6].trim().eq_ignore_ascii_case("R");
    let (base_w, base_h, advance) = text_cell(font_num, dpmm);
    let asian = matches!(font_num, 8 | 9);
    let mut text = settings.encoding.display(text);
    if font_num == 5 {
        // The large Latin matrix has capitals only.
        text.make_ascii_uppercase();
    }
    // On Asian models 4–7 stack upright characters, then rotate the
    // entire column. The i gap scales along the direction of advance.
    let vertical = asian && (4..=7).contains(&rotation);
    let spacing = if asian {
        settings.asian_spacing * if vertical { v_mult } else { h_mult }
    } else {
        0
    };
    let orientation = epl_rotation(if vertical { rotation - 4 } else { rotation });
    let mut position = LabelPosition {
        x: x.saturating_add(ref_x),
        y: y.saturating_add(ref_y),
        ..Default::default()
    };

    // 300 dpi Asian fonts switch between the single-byte 24×26
    // and double-byte 36×36 matrices within the same field.
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let ascii = rest.as_bytes()[0].is_ascii();
        let end = if asian && dpmm >= 12 {
            rest.find(|c: char| c.is_ascii() != ascii)
                .unwrap_or(rest.len())
        } else {
            rest.len()
        };
        let value = &rest[..end];
        rest = &rest[end..];
        let (w, height, pitch, face) = if asian && dpmm >= 12 && ascii {
            (24, 26, 24, FontFace::BitmapMono)
        } else if asian {
            (base_w, base_h, advance, FontFace::BitmapSquare)
        } else if matches!(font_num, 1..=4) && v_mult >= 3 * h_mult {
            // In very tall cells the regular substitute loses almost
            // half the stem width. The wide bold face includes the gap
            // in its side bearings, so fit it to one complete advance.
            (advance, base_h, advance, FontFace::BitmapBoldWide)
        } else {
            (base_w, base_h, advance, FontFace::BitmapMono)
        };
        let cell_height = height * v_mult;
        let step = cell_height + spacing;
        let (width, height) = if vertical {
            let count = i32::try_from(value.chars().count()).unwrap_or(i32::MAX);
            (w * h_mult, count.saturating_mul(step))
        } else {
            let width = value.chars().fold(0_i32, |n, c| {
                let advance = if face == FontFace::BitmapSquare && c.is_ascii() {
                    pitch / 2
                } else {
                    pitch
                };
                n.saturating_add(advance * h_mult + spacing)
            });
            (width, cell_height)
        };
        output.push(LabelElement::Text(TextField {
            flow: TextFlow {
                origin: TextOrigin::TopLeft,
                cell: (face == FontFace::BitmapBoldWide).then(|| {
                    let cap = cell_height as f32 * 0.75;
                    TextCell {
                        cap_height: cap,
                        baseline: cap,
                        proportional_unit: 0.,
                        uppercase_ocr: false,
                    }
                }),
                // EPL guide, A, example 6. The field supplies its own
                // black rectangle under the white lettering.
                // Allow a matrix row on either side of the ink. Scale
                // that row on the cross axis, leaving the pitch alone.
                reverse_inset: reverse.then_some(if vertical { h_mult } else { v_mult } as u16),
                direction: if vertical {
                    TextDirection::Vertical
                } else {
                    TextDirection::Horizontal
                },
                character_spacing: if vertical { 0 } else { spacing },
                origin_width: f64::from(w * h_mult),
                line_height: vertical.then_some(f64::from(step)),
                ..Default::default()
            },
            reverse_print: ReversePrint { value: reverse },
            font: FontInfo {
                name: font_num.to_string(),
                face,
                advance_mult: f64::from(pitch) / f64::from(w),
                dedot_zero: matches!(font_num, 1..=4) && !settings.marked_zero,
                width: f64::from(w * h_mult),
                height: f64::from(cell_height),
                orientation,
                ..Default::default()
            },
            position: position.clone(),
            text: value.to_owned(),
            alignment: Default::default(),
            // Substituted outlines can overhang their bitmap. Limit
            // the knockout mask to the same rectangle as the backing.
            block: reverse.then_some(FieldBlock {
                max_width: width,
                max_height: Some(height),
                ..Default::default()
            }),
        }));
        use FieldOrientation::*;
        let (dx, dy) = if vertical { (0, height) } else { (width, 0) };
        let (dx, dy) = match orientation {
            Normal => (dx, dy),
            Rotated90 => (-dy, dx),
            Rotated180 => (-dx, -dy),
            Rotated270 => (dy, -dx),
        };
        position.x = position.x.saturating_add(dx);
        position.y = position.y.saturating_add(dy);
    }
    Ok(())
}

fn parse_epl_barcode(
    line: &str,
    raw: &[u8],
    ref_x: i32,
    ref_y: i32,
) -> Result<Vec<LabelElement>, String> {
    match epl_fixed_data(line) {
        Some((param_str, data)) => {
            let parts: Vec<&str> = param_str.split(',').collect();

            if parts.len() < 8 {
                return Err(format!(
                    "EPL B command requires at least 8 parameters, got {}",
                    parts.len()
                ));
            }

            let x: i32 = parts[0].trim().parse().unwrap_or(0);
            let y: i32 = parts[1].trim().parse().unwrap_or(0);
            let rotation: i32 = parts[2].trim().parse().unwrap_or(0);
            let bc_type = parts[3].trim();
            let narrow_bar: i32 = parts[4].trim().parse::<i32>().unwrap_or(1).max(1);
            let wide_bar: i32 = parts[5].trim().parse().unwrap_or(2);
            let height: i32 = parts[6].trim().parse::<i32>().unwrap_or(10).max(1);
            let human_readable = parts[7].trim();

            let pos = LabelPosition {
                x: x.saturating_add(ref_x),
                y: y.saturating_add(ref_y),
                ..Default::default()
            };
            let orient = epl_rotation(rotation);
            let show_line = human_readable == "B";
            let width_ratio = (wide_bar as f64 / narrow_bar as f64).max(2.0);

            let retail = match bc_type {
                "E30" | "E32" | "E35" => Some(Retail::Ean13),
                "E80" | "E82" | "E85" => Some(Retail::Ean8),
                "UA0" | "UA2" | "UA5" => Some(Retail::Upca),
                "UE0" | "UE2" | "UE5" => Some(Retail::Upce { check_digit: true }),
                _ => None,
            };
            let field = |position| super::super::linear::LinearField {
                position,
                orientation: orient,
                module: narrow_bar,
                height,
                ratio: width_ratio,
                caption: show_line.then_some(FieldAlignment::Center),
            };
            if let Some(kind) = retail {
                return kind.elements(field(pos), data, usize::from(bc_type.as_bytes()[2] - b'0'));
            }
            let el = match bc_type {
                // Bar code selection per Table 1 of the EPL Programming Guide
                // (14245L-003 Rev A). Codes are exact, multi-character values.
                "3" | "3C" => LabelElement::Barcode39(Barcode39WithData {
                    caption_style: Default::default(),
                    reverse_print: ReversePrint::default(),
                    barcode: Barcode39 {
                        orientation: orient,
                        height,
                        line: show_line,
                        line_above: false,
                        check_digit: bc_type == "3C",
                    },
                    width: narrow_bar,
                    width_ratio,
                    position: pos,
                    line_alignment: FieldAlignment::Center,
                    data,
                }),
                "0" | "1" | "1A" | "1B" | "1C" | "1E" => {
                    let (codewords, data) = if bc_type != "0" {
                        let expression = raw
                            .splitn(9, |&byte| byte == b',')
                            .nth(8)
                            .ok_or("missing EPL Code 128 expression")?;
                        let (words, display) = super::barcode::code128(bc_type, expression)?;
                        (Some(words), display)
                    } else {
                        (None, data)
                    };
                    LabelElement::Barcode128(Barcode128WithData {
                        caption_style: Default::default(),
                        codewords,
                        reverse_print: ReversePrint::default(),
                        barcode: Barcode128 {
                            orientation: orient,
                            height,
                            line: show_line,
                            line_above: false,
                            check_digit: false,
                            mode: match bc_type {
                                "0" => BarcodeMode::Ucc,
                                "1E" => BarcodeMode::Ean,
                                _ => BarcodeMode::Automatic,
                            },
                        },
                        width: narrow_bar,
                        position: pos,
                        line_alignment: FieldAlignment::Center,
                        data,
                    })
                }
                "2" | "2C" | "2D" => LabelElement::Barcode2of5(Barcode2of5WithData {
                    caption_style: Default::default(),
                    check_handling: if bc_type == "2C" {
                        crate::elements::barcode_2of5::CheckDigitHandling::HideInCaption
                    } else {
                        Default::default()
                    },
                    reverse_print: ReversePrint::default(),
                    barcode: Barcode2of5 {
                        orientation: orient,
                        height,
                        line: show_line,
                        line_above: false,
                        check_digit: bc_type != "2",
                    },
                    width: narrow_bar,
                    width_ratio,
                    position: pos,
                    line_alignment: FieldAlignment::Center,
                    data,
                }),
                "K" => field(pos).codabar(&data, false)?,
                "9" | "L" | "P" | "PL" => {
                    use crate::elements::barcode_symbol::{BarcodeKind::*, PostalCode};
                    let kind = match bc_type {
                        "9" => Code93,
                        "L" => Msi { check: b'B' },
                        "P" => Postal(PostalCode::Postnet),
                        _ => Postal(PostalCode::Planet),
                    };
                    if matches!(kind, Postal(_)) {
                        let count = data.bytes().filter(u8::is_ascii_digit).count();
                        if !matches!((bc_type, count), ("P", 5 | 9 | 11 | 13) | ("PL", 11 | 13)) {
                            return Err("invalid EPL postal barcode length".into());
                        }
                    }
                    field(pos).symbol(kind, &data)?
                }
                other => {
                    return Err(format!(
                        "EPL B command: unsupported bar code type \"{}\" ({})",
                        other,
                        epl_barcode_type_name(other)
                    ));
                }
            };

            Ok(vec![el])
        }
        _ => Ok(Vec::new()),
    }
}

/// Names for EPL2 B-command bar code types that have no labelize encoder;
/// used in the unsupported-type error message.
fn epl_barcode_type_name(code: &str) -> &'static str {
    match code {
        "1D" => "Code 128 with Deutsche Post check digit",
        "2G" => "German Post Code",
        "2U" => "UPC Interleaved 2 of 5",
        "J" => "Japanese Postnet",
        "M" => "MSI-3",
        _ => "unknown bar code type",
    }
}

fn parse_epl_line(line: &str, ref_x: i32, ref_y: i32) -> Result<LabelElement, String> {
    let (command, param_str) = line.split_at(2);
    let parts: Vec<&str> = param_str.split(',').collect();

    if parts.len() < 4 {
        return Err(format!(
            "EPL {} command requires 4 parameters, got {}",
            command,
            parts.len()
        ));
    }

    let x: i32 = parts[0].trim().parse().unwrap_or(0);
    let y: i32 = parts[1].trim().parse().unwrap_or(0);
    let width: i32 = parts[2].trim().parse::<i32>().unwrap_or(1).max(1);
    let height: i32 = parts[3].trim().parse::<i32>().unwrap_or(1).max(1);

    Ok(LabelElement::GraphicBox(GraphicBox {
        position: LabelPosition {
            x: x.saturating_add(ref_x),
            y: y.saturating_add(ref_y),
            ..Default::default()
        },
        width,
        height,
        border_thickness: width.min(height),
        corner_rounding: 0,
        line_color: if command == "LW" {
            LineColor::White
        } else {
            LineColor::Black
        },
        reverse_print: ReversePrint {
            value: command == "LE",
        },
    }))
}

/// `LS,x1,y1,thickness,x2,y2` -- Line Draw Diagonal between two points.
fn parse_epl_diagonal(line: &str, ref_x: i32, ref_y: i32) -> Result<Option<LabelElement>, String> {
    let parts: Vec<&str> = line[2..].split(',').collect();
    if parts.len() < 5 {
        return Err(format!(
            "EPL LS command requires 5 parameters, got {}",
            parts.len()
        ));
    }

    let x1: i32 = parts[0].trim().parse().unwrap_or(0);
    let y1: i32 = parts[1].trim().parse().unwrap_or(0);
    let thickness: i32 = parts[2].trim().parse::<i32>().unwrap_or(1).max(1);
    let x2: i32 = parts[3].trim().parse().unwrap_or(0);
    let y2: i32 = parts[4].trim().parse().unwrap_or(0);

    let position = LabelPosition {
        x: x1.min(x2).saturating_add(ref_x),
        y: y1.min(y2).saturating_add(ref_y),
        ..Default::default()
    };
    Ok(Some(super::super::graphics::segment(
        position,
        (x1, y1),
        (x2, y2),
        thickness,
    )))
}

/// `X,x1,y1,thickness,x2,y2` -- Box Draw defined by its two corners and the
/// border thickness.
fn parse_epl_box(line: &str, ref_x: i32, ref_y: i32) -> Result<Option<LabelElement>, String> {
    let parts: Vec<&str> = line[1..].split(',').collect();
    if parts.len() < 5 {
        return Err(format!(
            "EPL X command requires 5 parameters, got {}",
            parts.len()
        ));
    }

    let x1: i32 = parts[0].trim().parse().unwrap_or(0);
    let y1: i32 = parts[1].trim().parse().unwrap_or(0);
    let thickness: i32 = parts[2].trim().parse().unwrap_or(1).max(1);
    let x2: i32 = parts[3].trim().parse().unwrap_or(0);
    let y2: i32 = parts[4].trim().parse().unwrap_or(0);

    Ok(Some(LabelElement::GraphicBox(GraphicBox {
        position: LabelPosition {
            x: x1.min(x2).saturating_add(ref_x),
            y: y1.min(y2).saturating_add(ref_y),
            ..Default::default()
        },
        width: x2.max(x1).saturating_sub(x2.min(x1)),
        height: y2.max(y1).saturating_sub(y2.min(y1)),
        border_thickness: thickness,
        corner_rounding: 0,
        line_color: LineColor::Black,
        reverse_print: ReversePrint::default(),
    })))
}

/// Position, row width and counted byte range of a `GW` direct graphic.
pub(super) struct GwSpan {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width_bytes: i32,
    pub(super) data_start: usize,
    pub(super) data_end: usize,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum GwError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("EPL GW graphic data truncated: need {need} bytes, have {have}")]
    Truncated { need: usize, have: usize },
}

/// Scan the `GW` command starting on line `[line_start, line_end)` of
/// `epl_data` and locate its binary payload.
///
/// `Ok(None)` when the line is not a GW command; `Err` when it is one but is
/// malformed (missing params, negative dimensions, overflow, truncated data).
/// Shared by the parser and the source formatter so both walk GW blocks with
/// identical boundaries.
pub(super) fn gw_span(
    epl_data: &[u8],
    line_start: usize,
    line_end: usize,
) -> Result<Option<GwSpan>, GwError> {
    let raw_line = &epl_data[line_start..line_end];
    let Some(first) = raw_line.iter().position(|b| !b.is_ascii_whitespace()) else {
        return Ok(None);
    };
    if !raw_line[first..].starts_with(b"GW") {
        return Ok(None);
    }

    // The fourth parameter can be terminated by either a comma or a line
    // feed (optionally preceded by CR). The first data byte follows it exactly.
    let header = &raw_line[first + 2..];
    let mut comma_positions = header
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b',')
        .map(|(i, _)| i);
    let (Some(c1), Some(c2), Some(c3)) = (
        comma_positions.next(),
        comma_positions.next(),
        comma_positions.next(),
    ) else {
        return Err(GwError::Invalid(
            "EPL GW command requires 4 parameters: x, y, width (bytes), length (lines)",
        ));
    };

    let x = epl_parse_int(&header[..c1]).unwrap_or(0);
    let y = epl_parse_int(&header[c1 + 1..c2]).unwrap_or(0);
    let width_bytes = epl_parse_int(&header[c2 + 1..c3])
        .ok_or(GwError::Invalid("EPL GW command requires a width in bytes"))?;
    let (height_end, data_start) = match comma_positions.next() {
        Some(c4) => (c4, line_start + first + 2 + c4 + 1),
        // Recognize a legacy translated terminator only when established by
        // the preceding record. CR LF can be the first two bitmap bytes.
        None if epl_data[..line_start].ends_with(b"\r\r\n")
            && epl_data[line_end..].starts_with(b"\r\r\n") =>
        {
            (header.len(), line_end + 3)
        }
        None if line_end < epl_data.len() => (header.len(), line_end + 1),
        None => {
            return Err(GwError::Invalid(
                "EPL GW graphic data requires a comma or line feed",
            ))
        }
    };
    let lines = epl_parse_int(&header[c3 + 1..height_end])
        .ok_or(GwError::Invalid("EPL GW command requires a line count"))?;
    if width_bytes < 0 || lines < 0 {
        return Err(GwError::Invalid(
            "EPL GW command parameters must not be negative",
        ));
    }

    // Checked arithmetic: absurd dimensions must error, not wrap around the
    // truncation check (usize is 32-bit on some targets).
    let dimensions_overflow = || GwError::Invalid("EPL GW graphic dimensions overflow");
    let total = (width_bytes as usize)
        .checked_mul(lines as usize)
        .ok_or_else(dimensions_overflow)?;
    let data_end = data_start
        .checked_add(total)
        .ok_or_else(dimensions_overflow)?;
    if data_end > epl_data.len() {
        return Err(GwError::Truncated {
            need: total,
            have: epl_data.len().saturating_sub(data_start),
        });
    }

    Ok(Some(GwSpan {
        x,
        y,
        width_bytes,
        data_start,
        data_end,
    }))
}

fn parse_epl_graphic_write(epl_data: &[u8], span: GwSpan, ref_x: i32, ref_y: i32) -> LabelElement {
    let total = span.data_end - span.data_start;

    LabelElement::GraphicField(GraphicField {
        reverse_print: ReversePrint::default(),
        position: LabelPosition {
            x: span.x.saturating_add(ref_x),
            y: span.y.saturating_add(ref_y),
            ..Default::default()
        },
        format: GraphicFieldFormat::Raw,
        data_bytes: total as i32,
        total_bytes: total as i32,
        row_bytes: span.width_bytes,
        data: epl_data[span.data_start..span.data_end].to_vec(),
        magnification_x: 1,
        magnification_y: 1,
        mode: GraphicFieldMode::Or,
        zero_bits_black: true,
    })
}

fn epl_parse_int(bytes: &[u8]) -> Option<i32> {
    std::str::from_utf8(bytes).ok()?.trim().parse().ok()
}

/// `b,x,y,<A|D|M|P|Q>[,prefix-params...],"DATA"` -- 2D bar codes.
///
/// Optional parameters are letter-prefixed tokens (e.g. `s4`, `o1`); per the
/// manual the commas between them are optional, so a token may hold several
/// concatenated params. Only checked jobs require a complete option review.
fn parse_epl_2d_barcode(
    line: &[u8],
    ref_x: i32,
    ref_y: i32,
    trace: &mut crate::job::Trace,
    format: Option<usize>,
    element: usize,
) -> Result<Option<LabelElement>, crate::job::ScanError> {
    match epl_fixed_bytes(line) {
        Some((param_str, bytes)) => {
            let content = String::from_utf8_lossy(&bytes);
            let binary = matches!(content, std::borrow::Cow::Owned(_));
            let content = content.into_owned();
            let parts: Vec<&str> = param_str.split(',').collect();
            if parts.len() < 3 {
                return Err(format!(
                    "EPL b command requires at least 3 parameters, got {}",
                    parts.len()
                )
                .into());
            }

            let x: i32 = parts[0].trim().parse().unwrap_or(0);
            let y: i32 = parts[1].trim().parse().unwrap_or(0);
            let bc_type = parts[2].trim();
            let params = parse_epl_2d_params(bc_type, &parts[3..]);
            if trace.verify_quality
                && let Some(page) = format
            {
                review_options(bc_type, &parts[3..], &params, |reason| {
                    trace.approximate(page, element, reason)
                })?;
            }
            let pos = LabelPosition {
                x: x.saturating_add(ref_x),
                y: y.saturating_add(ref_y),
                ..Default::default()
            };

            let el = match bc_type {
                "A" => {
                    let mut magnification = 3i32; // manual default for d
                    let mut size = 0i32;
                    for (p, v) in &params {
                        match p {
                            'd' => {
                                if let Ok(n) = v.parse::<i32>() {
                                    magnification = n.clamp(1, 55);
                                }
                            }
                            'e' => {
                                if let Ok(n) = v.parse::<i32>() {
                                    // 1-99 = EC%, 101-104 compact layers,
                                    // 201-232 full layers, 300 rune symbol.
                                    size = match n {
                                        1..=99 | 101..=104 | 201..=232 | 300 => n,
                                        _ => 0,
                                    };
                                }
                            }
                            // The inverse byte symbol uses the same encoder below.
                            _ => {}
                        }
                    }
                    let inverted = params
                        .iter()
                        .any(|(key, value)| *key == 'r' && value.is_empty());
                    if binary || inverted {
                        // EPL Programming Guide, p. 65, example 9. Invert the
                        // module map itself, not the page or the backing ink.
                        // A binary answer must bypass lossy UTF-8 decoding.
                        let data = if binary {
                            bytes
                        } else {
                            content
                                .chars()
                                .map(u8::try_from)
                                .collect::<Result<Vec<_>, _>>()
                                .map_err(|_| "Aztec text requires ISO-8859-1")?
                        };
                        return Ok(Some(LabelElement::BarcodeSymbol(BarcodeSymbolWithData {
                            symbol: BarcodeSymbol {
                                kind: BarcodeKind::Aztec { size, inverted },
                                orientation: FieldOrientation::Normal,
                                module: magnification as u32,
                                height: magnification as u32,
                                ratio: 1.0,
                                caption: false,
                                caption_above: false,
                                caption_checks: false,
                                caption_alignment: FieldAlignment::Center,
                            },
                            position: pos,
                            reverse_print: ReversePrint::default(),
                            data,
                        })));
                    }
                    LabelElement::BarcodeAztec(BarcodeAztecWithData {
                        reverse_print: ReversePrint::default(),
                        barcode: BarcodeAztec {
                            orientation: FieldOrientation::Normal,
                            magnification,
                            size,
                        },
                        position: pos,
                        data: content,
                    })
                }
                "D" => {
                    let mut columns = 0i32;
                    let mut rows = 0i32;
                    let mut module = 5i32; // manual default for h
                    for (p, v) in &params {
                        match p {
                            'c' => columns = v.parse().unwrap_or(0),
                            'r' => rows = v.parse().unwrap_or(0),
                            'h' => {
                                if let Ok(n) = v.parse::<i32>() {
                                    module = n.clamp(1, 40);
                                }
                            }
                            // v (inverse) unsupported
                            _ => {}
                        }
                    }
                    LabelElement::BarcodeDatamatrix(BarcodeDatamatrixWithData {
                        reverse_print: ReversePrint::default(),
                        barcode: BarcodeDatamatrix {
                            orientation: FieldOrientation::Normal,
                            height: module,
                            quality: 200, // EPL Data Matrix always uses ECC 200.
                            columns,
                            rows,
                            format: 6,
                            escape: 0, // EPL field data has no ZPL escape processing.
                            ratio: Some(DatamatrixRatio::Square),
                        },
                        position: pos,
                        data: content,
                        data_bytes: binary.then_some(bytes),
                    })
                }
                "M" => {
                    let mut mode = None;
                    for (p, v) in &params {
                        if *p == 'm' {
                            mode = v.parse::<i32>().ok().filter(|m| matches!(m, 2 | 3 | 4 | 6));
                        }
                        // Associated-symbol numbering is unsupported (and its
                        // exact prefix is undocumented); other params ignored.
                    }
                    LabelElement::Maxicode(MaxicodeWithData {
                        appearance: Default::default(),
                        reverse_print: ReversePrint::default(),
                        code: Maxicode {
                            mode: mode.unwrap_or_else(|| auto_maxicode_mode(&content)),
                        },
                        position: pos,
                        data: content,
                    })
                }
                "P" => {
                    // -1 = "s" omitted: the encoder auto-selects the EC level
                    // from the codeword count (EPL2 manual, "b" PDF417 options)
                    let mut security = -1i32;
                    let mut module_width = 6i32; // manual: auto selects 6
                    let mut row_height = 0i32;
                    let mut rows = 0i32;
                    let mut columns = 0i32;
                    let mut truncate = false;
                    let mut binary_compaction = false;
                    let mut orientation = FieldOrientation::Normal;
                    for (p, v) in &params {
                        match p {
                            's' => {
                                if let Ok(n) = v.parse::<i32>() {
                                    security = n.clamp(1, 8);
                                }
                            }
                            'x' => {
                                if let Ok(n) = v.parse::<i32>() {
                                    module_width = n.clamp(2, 9);
                                }
                            }
                            'y' => {
                                if let Ok(n) = v.parse::<i32>() {
                                    row_height = n.clamp(4, 99);
                                }
                            }
                            'r' => rows = v.parse().unwrap_or(0),
                            'l' => columns = v.parse().unwrap_or(0),
                            // EPL documents r/l as auto-select maxima; they are
                            // applied as exact dimensions (ZPL ^B7 semantics).
                            't' => truncate = v == "1",
                            'c' => binary_compaction = v == "1",
                            'o' => {
                                if let Ok(n) = v.parse::<i32>() {
                                    orientation = epl_rotation(n);
                                }
                            }
                            // w/h (max print box), p (human
                            // readable), f (origin) unsupported
                            _ => {}
                        }
                    }
                    if row_height == 0 {
                        // Manual default: bar height = 4 x module width.
                        row_height = 4 * module_width.max(1);
                    }
                    LabelElement::BarcodePdf417(BarcodePdf417WithData {
                        data_bytes: binary.then_some(bytes),
                        reverse_print: ReversePrint::default(),
                        barcode: BarcodePdf417 {
                            binary_compaction,
                            orientation,
                            row_height,
                            security,
                            columns,
                            rows,
                            truncate,
                            module_width,
                            by_height: 0,
                        },
                        position: pos,
                        data: content,
                    })
                }
                "Q" => {
                    let mut magnification = 3i32; // manual default for s
                    let mut ecc = 'M';
                    for (p, v) in &params {
                        match p {
                            's' => {
                                if let Ok(n) = v.parse::<i32>() {
                                    magnification = n.clamp(1, 100);
                                }
                            }
                            'e' => {
                                if let Some(c) = v.chars().next()
                                    && matches!(c, 'L' | 'M' | 'Q' | 'H')
                                {
                                    ecc = c;
                                }
                            }
                            // m (code model: Model 2 only), i (input mode),
                            // D (structured append) unsupported
                            _ => {}
                        }
                    }
                    if bytes.len() > 9999 {
                        return Err(crate::job::ScanError::Limit(
                            "EPL b QR command data exceeds 9999 bytes",
                        ));
                    }
                    let mut barcode = BarcodeQr::new(magnification, FieldOrientation::Normal);
                    let content =
                        super::super::qr_segments::automatic(&bytes, &mut barcode.encoding);
                    LabelElement::BarcodeQr(BarcodeQrWithData {
                        reverse_print: ReversePrint::default(),
                        barcode,
                        height: 0,
                        position: pos,
                        data: content,
                        error_correction: match ecc {
                            'L' => QrErrorCorrectionLevel::L,
                            'Q' => QrErrorCorrectionLevel::Q,
                            'H' => QrErrorCorrectionLevel::H,
                            _ => QrErrorCorrectionLevel::M,
                        },
                    })
                }
                other => {
                    return Err(format!(
                        "EPL b command: unsupported 2D bar code type \"{}\" (expected A, D, M, P or Q)",
                        other
                    ).into());
                }
            };

            Ok(Some(el))
        }
        _ => Ok(None),
    }
}

/// EPL Programming Guide, pp. 62–89. A presentation fallback may be
/// reviewed. A mode that changes the bytes or links symbols cannot safely
/// fall back to a single automatic symbol. Device settings stay out of this.
fn review_options(
    kind: &str,
    fields: &[&str],
    params: &[(char, String)],
    mut warn: impl FnMut(&'static str),
) -> Result<(), crate::job::ScanError> {
    let invalid = "EPL b command has an invalid or unsupported symbol option";
    if fields.iter().any(|field| {
        let s = field.trim();
        !s.bytes().all(|c| c.is_ascii_alphanumeric())
            || (kind != "P" && s.as_bytes().first().is_some_and(u8::is_ascii_digit))
    }) {
        return Err(invalid.into());
    }
    if kind == "P" {
        // Maximum box dimensions can also be positional. The native encoder
        // uses a top-left origin, while f1 (the default) specifies the centre.
        if fields
            .first()
            .is_some_and(|s| s.trim().parse::<u32>().is_ok())
        {
            warn("pdf417.print_box");
        }
        if !params.iter().any(|(p, v)| *p == 'f' && v == "0") {
            warn("pdf417.center");
        }
    }
    for (p, value) in params {
        let n = value.parse::<u32>().ok();
        match (kind, *p, value.as_str()) {
            ("A", 'd', _) if matches!(n, Some(1..=55)) => {}
            ("A", 'e', _) if matches!(n, Some(0..=99 | 101..=104 | 201..=232 | 300)) => {}
            ("A", 'r', "") => {}
            ("A", 'f' | 'm', _) => {
                return Err("EPL Aztec FLG and menu encoding are unsupported".into())
            }
            ("D", 'v', "") => warn("datamatrix.inverse"),
            ("D", 'h', _) if matches!(n, Some(1..=40)) => {}
            ("D", 'r' | 'c', _) if n.is_some() => {}
            ("M", 'm', "2" | "3" | "4") => {}
            ("P", 'w' | 'h', _) if n.is_some() => warn("pdf417.print_box"),
            ("P", 'p', _) => warn("pdf417.caption"),
            ("P", 'r' | 'l', _) if n.is_some() => warn("pdf417.auto_size"),
            ("P", 'c' | 't' | 'f', "0" | "1") => {}
            ("P", 'o', "0" | "1" | "2" | "3") => {}
            ("P", 'x', _) if matches!(n, Some(2..=9)) => {}
            ("P", 'y', _) if matches!(n, Some(4..=99)) => {}
            ("P", 's', _) if matches!(n, Some(1..=8)) => {}
            ("Q", 's', _) if matches!(n, Some(1..=99)) => {}
            ("Q", 'e', "L" | "M" | "Q" | "H") | ("Q", 'm', "2") | ("Q", 'i', "A") => {}
            ("Q", 'm', "1") => warn("qr.model"),
            ("Q", 'i', "M") | ("Q", 'D', _) => {
                return Err("EPL QR manual data or append mode is unsupported".into())
            }
            _ => return Err(invalid.into()),
        }
    }
    Ok(())
}

/// Flattens the optional 2D parameters into `(prefix letter, value)` pairs.
/// Tokens may contain several concatenated params (`m2s3eMiA`) since commas
/// between them are optional.
fn parse_epl_2d_params(kind: &str, tokens: &[&str]) -> Vec<(char, String)> {
    let mut out = Vec::new();
    for token in tokens {
        let bytes = token.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let c = bytes[i] as char;
            if c.is_ascii_alphabetic() {
                // A value is either a run of digits (`d4`, `e208`) or a single
                // letter (`eM`, `iA`); the next prefix letter always starts a
                // new parameter, so concatenated tokens split unambiguously.
                let mut j = i + 1;
                if j < bytes.len() && bytes[j].is_ascii_digit() {
                    while j < bytes.len() && bytes[j].is_ascii_digit() {
                        j += 1;
                    }
                } else if !matches!((kind, c), ("A", 'f' | 'm' | 'r') | ("D", 'v'))
                    && j < bytes.len()
                    && bytes[j].is_ascii_alphabetic()
                {
                    j += 1;
                }
                out.push((c, token[i + 1..j].to_string()));
                i = j;
            } else {
                i += 1;
            }
        }
    }
    out
}

/// EPL MaxiCode automatic mode selection: with the AIM header present, an
/// all-numeric postal code selects Mode 2, anything else Mode 3; without the
/// header the data is a standard symbol (Mode 4).
fn auto_maxicode_mode(data: &str) -> i32 {
    const HEADER: &str = "[)>\u{1e}01\u{1d}";
    match data.find(HEADER) {
        Some(p) if p >= 6 => {
            let postal = &data[6..p];
            if !postal.is_empty() && postal.bytes().all(|b| b.is_ascii_digit()) {
                2
            } else {
                3
            }
        }
        _ => 4,
    }
}

use super::measurement_unit::MeasurementUnit;
use super::zebra_fonts;
use crate::elements::barcode_128::{Barcode128, BarcodeMode};
use crate::elements::barcode_2of5::Barcode2of5;
use crate::elements::barcode_39::Barcode39;
use crate::elements::barcode_aztec::BarcodeAztec;
use crate::elements::barcode_datamatrix::{BarcodeDatamatrix, DatamatrixRatio};
use crate::elements::barcode_ean13::BarcodeEan13;
use crate::elements::barcode_ean8::BarcodeEan8;
use crate::elements::barcode_pdf417::BarcodePdf417;
use crate::elements::barcode_qr::BarcodeQr;
use crate::elements::barcode_upca::BarcodeUca;
use crate::elements::barcode_upce::BarcodeUcpe;
use crate::elements::field_block::FieldBlock;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::graphic_box::GraphicBox;
use crate::elements::graphic_circle::GraphicCircle;
use crate::elements::graphic_diagonal_line::GraphicDiagonalLine;
use crate::elements::graphic_ellipse::GraphicEllipse;
use crate::elements::graphic_field::{GraphicField, GraphicFieldFormat, GraphicFieldMode};
use crate::elements::graphic_symbol::GraphicSymbol;
use crate::elements::label_element::LabelElement;
use crate::elements::label_info::LabelInfo;
use crate::elements::label_position::{LabelPosition, PositionReference};
use crate::elements::line_color::LineColor;
use crate::elements::maxicode::Maxicode;
use crate::elements::raster_label::RasterLabel;
use crate::elements::reverse_print::ReversePrint;
use crate::elements::stored_format::{RecalledFormat, StoredField, StoredFormat};
use crate::elements::text_flow::{TextDirection, TextFlow};
use crate::hex;

use super::charsets::TextDecoding;
use super::command_utils::*;
use super::format_layout::{Defaults, FieldSource, FormatLayout, Media};
use super::fs::*;
use super::stored_formats::{self, ImplicitFields};
use super::virtual_printer::{PdfOrigin, VirtualPrinter};
use std::collections::HashMap;
use std::sync::Arc;

/// How numbered fields are bound when a format is printed.
/// This selection only affects parsing. Both modes render locally.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ZplFieldMode {
    /// Share the final caller value across the label and expand dates and serials per copy.
    #[default]
    Printer,
    /// Reproduce Labelary's command-order binding and field embedding for comparison.
    /// A value before a recall can print at the origin and leave a later barcode empty.
    Labelary,
}

impl std::str::FromStr for ZplFieldMode {
    type Err = crate::LabelizeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "printer" => Ok(Self::Printer),
            "labelary" => Ok(Self::Labelary),
            _ => Err(crate::LabelizeError::Parse(
                "zpl_fields must be printer or labelary".into(),
            )),
        }
    }
}

fn graphic_flag(parts: &[&str], index: usize) -> Option<u8> {
    parts
        .get(index)?
        .trim_start()
        .as_bytes()
        .first()
        .map(u8::to_ascii_uppercase)
}

/// Opt-in controls for consumers that receive complete printer jobs.
/// The default preserves the canvas and framing behavior of [`ZplParser::parse`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ZplParseOptions {
    /// Expose the effective `^PW` and `^LL` as physical label dimensions.
    /// Missing dimensions remain `None`, allowing a caller's media fallback.
    pub use_declared_dimensions: bool,
    /// Maximum number of returned labels, including expanded `^PQ` copies.
    /// Checked before cloning the elements for those copies.
    pub max_labels: Option<usize>,
    /// Reject nested, unmatched, or unfinished `^XA`/`^XZ` formats.
    /// Download/setup commands outside a format remain permitted.
    pub require_complete_formats: bool,
}

pub struct ZplParser {
    pub(super) printer: VirtualPrinter,
    field_mode: ZplFieldMode,
    syntax: super::stream::Syntax,
    pub(super) decoding: TextDecoding,
    formats: HashMap<String, Arc<FormatLayout>>,
}

impl Default for ZplParser {
    fn default() -> Self {
        ZplParser {
            printer: VirtualPrinter::new(),
            field_mode: ZplFieldMode::default(),
            syntax: Default::default(),
            decoding: TextDecoding::Printer,
            formats: HashMap::new(),
        }
    }
}

impl ZplParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parser for a printer of the given resolution (dots per millimeter). Pass the same
    /// dpmm the label is rendered at, or `^MU I`/`^MU M` formats come out at the wrong
    /// scale; everything else is resolution-independent.
    pub fn with_dpmm(dpmm: i32) -> Self {
        ZplParser {
            printer: VirtualPrinter::with_dpmm(dpmm),
            field_mode: ZplFieldMode::default(),
            syntax: Default::default(),
            decoding: TextDecoding::Printer,
            formats: HashMap::new(),
        }
    }

    /// Select the initial text decoding policy. A subsequent explicit ^CI,
    /// including ^CI0, persists across formats and calls on this printer.
    pub fn with_dpmm_and_text_options(dpmm: i32, text: crate::TextOptions) -> Self {
        let mut parser = Self::with_dpmm(dpmm);
        if text.is_unicode() {
            parser.decoding = TextDecoding::PreferUtf8;
        }
        parser
    }

    /// Select the numbered-field rules before downloading or recalling formats.
    pub fn with_field_mode(mut self, mode: ZplFieldMode) -> Self {
        self.field_mode = mode;
        self
    }

    pub fn parse(&mut self, zpl_data: &[u8]) -> Result<Vec<LabelInfo>, String> {
        self.parse_with_options(zpl_data, ZplParseOptions::default())
    }

    /// Parse a complete job with optional declared media and resource limits.
    /// Resolution is the value supplied to [`Self::with_dpmm`], not inferred
    /// from the stream. As with `parse`, printer resources persist on this instance.
    ///
    /// ```
    /// use labelize::{ZplParseOptions, ZplParser};
    ///
    /// let labels = ZplParser::with_dpmm(8).parse_with_options(
    ///     b"^XA^PW400^LL240^FO10,10^FDHello^FS^PQ2^XZ",
    ///     ZplParseOptions {
    ///         use_declared_dimensions: true,
    ///         max_labels: Some(1000),
    ///         require_complete_formats: true,
    ///     },
    /// ).unwrap();
    ///
    /// assert_eq!(labels.len(), 2);
    /// assert_eq!(labels[0].label_width_mm, Some(50.0));
    /// assert_eq!(labels[0].label_height_mm, Some(30.0));
    /// ```
    pub fn parse_with_options(
        &mut self,
        zpl_data: &[u8],
        options: ZplParseOptions,
    ) -> Result<Vec<LabelInfo>, String> {
        self.parse_traced(zpl_data, options, &mut crate::job::Trace::default())
    }

    pub(crate) fn parse_traced(
        &mut self,
        zpl_data: &[u8],
        options: ZplParseOptions,
        trace: &mut crate::job::Trace,
    ) -> Result<Vec<LabelInfo>, String> {
        let mut results = Vec::new();
        let mut fields = super::field_sources::JobFields::default();
        let mut symbol_start = None;
        let mut offset = 0;
        let mut plan = crate::job::PrintPlan::default();
        let mut format_start = 0;
        self.printer.clock.frozen = trace.clock;
        let mut tracking_warning = None;
        let mut format_open = false;
        let mut before_download = None;
        let mut layout = FormatLayout::default();
        let mut buffer = RecalledFormat::default();
        let mut assignments = stored_formats::Assignments::default();
        let mut positioned = false;
        let mut implicit = ImplicitFields::default();
        let mut excluded = Vec::new();
        let mut mirror_at_format_start = self.printer.label_mirrored;

        let mut commands = super::stream::Stream::new(zpl_data, self.syntax);
        // Shapes and bitmaps emit immediately, but their reverse flag can
        // still change until the field is closed.
        let mut graphic_open = false;

        while let Some(raw_command) = commands.next().map_err(|e| {
            trace.cursor.page = format_open.then_some(results.len() + 1);
            trace.cursor.scan_error(e, zpl_data, offset)
        })? {
            let start = offset;
            offset += raw_command.raw.len();
            self.syntax = commands.syntax;
            let end = start + raw_command.raw.trim_ascii_end().len();
            trace
                .cursor
                .at(format_open.then_some(results.len() + 1), start..end);
            let Some(bytes) = raw_command.normalized() else {
                continue;
            };
            if bytes.get(0..3).is_some_and(|s| {
                [b"~DY", b"~DT", b"~DU", b"~DB", b"~DS"]
                    .iter()
                    .any(|code| s.eq_ignore_ascii_case(*code))
            }) {
                super::objects::download(&mut self.printer, &bytes, self.syntax.delimiter)
                    .map_err(|e| trace.cursor.command_error(e))?;
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            let command = text.as_ref();
            let upper = command.to_uppercase();
            let reference = self.printer.pending_reference.take();
            if upper.starts_with("^FD") {
                self.printer.reference_delimiter = reference;
            }

            if upper.starts_with("^XA") {
                if options.require_complete_formats && format_open {
                    trace.cursor.unfinished(
                        format!("{}XZ", self.syntax.format as char),
                        results.len() + 1,
                        start..end,
                    );
                    return Err("Nested ^XA before the preceding ^XZ".into());
                }
                format_start = start;
                trace.cursor.opened = Some(start);
                format_open = true;
                before_download = None;
                layout = FormatLayout::default();
                mirror_at_format_start = self.printer.label_mirrored;
                symbol_start = None;
                self.printer.reset_label_state();
                self.printer.clock.start_format();
                positioned = false;
                graphic_open = false;
                continue;
            }

            let end_format = upper.starts_with("^XZ");
            if end_format && options.require_complete_formats && !format_open {
                trace.cursor.code = Some("job.incomplete");
                trace.cursor.expected = Some(format!("{}XA", self.syntax.format as char));
                return Err("Unmatched ^XZ without ^XA".into());
            }

            if upper.starts_with("^FD") || upper.starts_with("^FV") {
                self.printer.next_element_field_bytes = Some(hex::decode_escaped_bytes(
                    &bytes[3..],
                    self.printer.next_hex_escape_char,
                ));
            } else if upper.starts_with("^SN") {
                let start = bytes[3..]
                    .split(|&b| b == self.syntax.delimiter)
                    .next()
                    .unwrap_or_default();
                self.printer.next_element_field_bytes =
                    Some(if start.is_empty() { b"1" } else { start }.to_vec());
            }

            // ^XZ also terminates pending field data (^FD, ^FV, ^SN) or
            // a numbered field. Resolve it through the normal ^FS path
            // before closing a format, including recall and source tracking.
            let end_field = upper.starts_with("^FS")
                || (end_format
                    && (self.printer.next_element_field_bytes.is_some()
                        || self.printer.next_element_field_number >= 0));

            // A separator locks ^LL. The ^DF name is not a printed field.
            let downloading = before_download.is_some();
            if end_field
                && (!downloading
                    || !buffer.elements.is_empty()
                    || self.printer.next_element_field_bytes.is_some()
                    || self.printer.next_element_field_number >= 0)
            {
                self.printer.media.length.locked = true;
            }

            if end_field
                || end_format
                || matches!(
                    upper.as_bytes().get(..3),
                    Some(b"^FO" | b"^FT" | b"^XF" | b"^IM" | b"^XG")
                )
            {
                graphic_open = false;
            }
            if upper.starts_with("^XF") {
                if let Some((key, mut rf)) = self.parse_recall_format(command)? {
                    if let Some(saved) = fields.formats.get(&key) {
                        fields.current.append(saved, buffer.elements.len());
                    }
                    if let Some(saved) = self.formats.get(&key) {
                        assignments.inherit(&saved.defaults);
                        if downloading {
                            layout.include(saved)?;
                        }
                        Arc::clone(saved).recall(
                            self,
                            &mut rf,
                            &mut implicit,
                            &mut excluded,
                            buffer.elements.len(),
                        )?;
                    }
                    if let Some(mirrored) = rf.mirrored {
                        self.printer.set_print_mirror(mirrored);
                    }
                    // All recalls and inline fields share a single ^FN namespace.
                    // Keep the original element order for PDF417 source slots.
                    for number in rf.field_refs.into_keys() {
                        buffer.field_refs.entry(number).or_default();
                    }
                    for el in rf.elements {
                        buffer.add_element(el);
                    }
                }
                continue;
            }
            if trace.enabled {
                // Media Tracking (^MN) persists across formats. Keep the selected
                // canvas and disclose any sensor-dependent or variable length mode.
                if upper.starts_with("^MN") {
                    use crate::job::MediaReason;
                    let params = command_text(&upper, "^MN").trim();
                    tracking_warning = match params.as_bytes().first() {
                        Some(b'V') => Some(MediaReason::VariableLength),
                        Some(b'M') => Some(MediaReason::BlackMark {
                            mark_dots: None,
                            offset_dots: params
                                .as_bytes()
                                .split(|b| *b == self.syntax.delimiter)
                                .nth(1)
                                .and_then(|v| std::str::from_utf8(v).ok()?.trim().parse().ok()),
                        }),
                        Some(b'A') => Some(MediaReason::Calibration),
                        Some(b'N' | b'Y' | b'W') => None,
                        _ => tracking_warning,
                    };
                }
                if trace.verify_quality && upper.starts_with("^B") && !upper.starts_with("^BY") {
                    symbol_start = Some(start);
                } else if trace.track_fields
                    && (upper.starts_with("^FD") || upper.starts_with("^FV"))
                {
                    // Capture standalone text and human-readable variables without
                    // shortening a barcode span that already began at its command.
                    symbol_start.get_or_insert(start);
                }
                if upper.starts_with("^B7") {
                    fields.start = Some(start);
                }
            }
            if upper.starts_with("^DF") && !downloading {
                before_download = Some(Defaults::save(self));
            } else if downloading
                && layout.command(upper.as_bytes(), command, self.syntax.delimiter)
            {
                continue;
            }
            positioned |= matches!(upper.as_bytes().get(..3), Some(b"^FO" | b"^FT" | b"^FM"));
            let symbol = if end_field {
                symbol_start
                    .take()
                    .map(|begin| begin..if end_format { start } else { end })
            } else {
                None
            };
            let mut pdf_source = None;
            let mut source = FieldSource::from_command(upper.as_bytes());
            let parsed = if upper.starts_with("^GF") {
                self.parse_graphic_field(&bytes)?
            } else if upper.starts_with("^ID") || upper.starts_with("~EG") {
                self.delete_objects(command, &mut fields);
                None
            } else if end_field {
                if let Some(begin) = fields.start.take() {
                    // The format terminator is outside the field's byte range.
                    let field_end = if end_format {
                        begin + zpl_data[begin..start].trim_ascii_end().len()
                    } else {
                        end
                    };
                    pdf_source = Some(begin..field_end);
                }
                let number = self.printer.next_element_field_number;
                if self.printer.active_pdf_origin() == Some(PdfOrigin::Excluded) {
                    if number >= 0 && self.field_mode == ZplFieldMode::Labelary {
                        // This slot consumes a value in order and may supply
                        // ^FE. Keep it until binding, then discard its ink.
                        source = FieldSource::Excluded;
                        excluded.push(buffer.elements.len());
                        self.parse_field_separator(trace.enabled)?
                    } else {
                        if downloading && number >= 0 {
                            layout.excluded(number);
                        }
                        self.printer.reset_field_state();
                        None
                    }
                } else {
                    // The printer mode records values for the entire format.
                    // In command order, even an unpositioned assignment needs
                    // its original slot, font and origin until after recall.
                    let supplied = self.field_mode == ZplFieldMode::Printer
                        && number >= 0
                        && self.printer.next_element_field_bytes.is_some();
                    if supplied {
                        assignments.record(&self.printer, self.decoding);
                    }
                    if supplied
                        && !positioned
                        && self.printer.next_element_field_element.is_none()
                        && self.printer.next_font.is_none()
                    {
                        self.printer.reset_field_state();
                        None
                    } else {
                        self.parse_field_separator(trace.enabled)?
                    }
                }
            } else if end_format {
                None
            } else {
                self.parse_command(command)?
            };
            if !self.printer.keep_bitmap {
                fields.retained.clear();
            }
            if graphic_open
                && (upper.starts_with("^FR") || upper.starts_with("^LR"))
                && let Some(element) = buffer.elements.last_mut()
            {
                element.set_reverse_print(self.printer.get_reverse_print().value);
                if downloading {
                    layout.reverse_last();
                }
            }
            if let Some(el) = parsed {
                // Inline bitmap data is painted immediately with the
                // current flags. A shape or recalled image stays open.
                graphic_open = matches!(
                    upper.as_bytes().get(..3),
                    Some(b"^GB" | b"^GC" | b"^GD" | b"^GE" | b"^IM" | b"^XG")
                );
                if matches!(&el, LabelElement::RasterLabel(_)) && !fields.images.is_empty() {
                    let key = image_key(self.parameters(command, &command[..3])[0]);
                    if let Some(loss) = fields.images.get(&key) {
                        fields.current.load_image(loss);
                    }
                }
                let deferred = match &el {
                    LabelElement::StoredField(f) => Some(f),
                    LabelElement::RecalledField(f) => Some(&f.stored),
                    _ => None,
                };
                if let Some(f) = deferred {
                    let slot = buffer.elements.len();
                    match f.field.element.as_deref() {
                        Some(LabelElement::BarcodePdf417Config(_)) if trace.enabled => {
                            fields
                                .current
                                .pdf417
                                .insert(slot, pdf_source.ok_or("Missing PDF417 field start")?);
                        }
                        None | Some(LabelElement::FieldBlockConfig(_))
                            if self.decoding == TextDecoding::PreferUtf8 =>
                        {
                            implicit.insert(slot);
                        }
                        _ => {}
                    }
                }
                let slot = buffer.elements.len();
                buffer.add_element(el);
                if let Some(span) = symbol
                    && buffer.elements.len() > slot
                {
                    fields.current.symbols.push((slot, span));
                }
                self.printer.last_inline = source == FieldSource::InlineGraphic;
                if downloading {
                    layout.field(source);
                }
            }

            // Empty separators (including ^FX comments) do not open
            // the print buffer. A later ^PW applies to the following page.
            if end_field {
                positioned = false;
                let printed = !buffer.elements.is_empty();
                self.printer.media.width.locked |= printed;
                if downloading {
                    layout.separator(printed);
                }
            }

            if end_format {
                format_open = false;
                let first = results.len();
                if downloading {
                    layout.defaults = std::mem::take(&mut assignments);
                } else if self.field_mode == ZplFieldMode::Labelary {
                    super::labelary_fields::bind(&mut buffer, &mut implicit)
                        .map_err(|e| trace.cursor.command_error(e))?;
                } else {
                    assignments
                        .apply(&mut buffer, &mut implicit)
                        .map_err(|e| trace.cursor.command_error(e))?;
                }
                if !downloading {
                    for &slot in &excluded {
                        if let LabelElement::RecalledField(field) = &mut buffer.elements[slot] {
                            field.data.clear();
                            field.data_bytes = None;
                        }
                    }
                }
                excluded.clear();
                let result_elements = std::mem::take(&mut buffer.elements);
                buffer.field_refs.clear();

                if result_elements.is_empty()
                    && self.printer.next_download_format_name.is_empty()
                    && self.printer.image_saves.is_empty()
                    && self.printer.retained_image.is_none()
                    && fields.retained.is_empty()
                {
                    Media::finish(&mut self.printer, false);
                    trace.finish(first..first, end);
                    continue;
                }

                if self.printer.next_download_format_name.is_empty() {
                    let print_image = self
                        .printer
                        .image_saves
                        .last()
                        .is_none_or(|(_, print)| *print);
                    let quantity =
                        self.printer.print_quantity.max(1) as usize * usize::from(print_image);
                    let total = results.len().checked_add(quantity).ok_or_else(|| {
                        trace.cursor.code = Some("limit.exceeded");
                        "Print quantity exceeds addressable label count"
                    })?;
                    if let Some(limit) = options.max_labels.filter(|&limit| total > limit) {
                        trace.cursor.code = Some("limit.exceeded");
                        return Err(format!("Print job exceeds the {limit} label limit"));
                    }

                    let format = if trace.enabled && quantity > 0 {
                        plan.expect(
                            quantity,
                            format_start..start + raw_command.raw.trim_ascii_end().len(),
                        )
                    } else {
                        0
                    };

                    // Resolve numbered and serial fields before applying the final
                    // label top and symbol padding to each printed copy.
                    let resolved = stored_formats::resolve_copy(
                        &result_elements,
                        0,
                        &self.printer.clock,
                        &implicit,
                        &fields.current.symbols,
                        self.field_mode,
                    )?;
                    let mut symbols = resolved.symbols;
                    fields.current.load_image(&fields.retained);
                    let mut loss = fields
                        .current
                        .loss(resolved.omitted_pdf417, trace.enabled)?;
                    let mut shifted = resolved.elements;
                    finalize_field_positions(&mut shifted, self.printer.label_top);
                    let media = self.printer.media;
                    let (print_width, length) = Media::finish(&mut self.printer, quantity != 0);
                    let dimension = |dots: i32| {
                        (options.use_declared_dimensions && dots > 0)
                            .then_some(dots as f64 / self.printer.dpmm as f64)
                    };
                    let label_width_mm = dimension(print_width);
                    let label_height_mm = dimension(length);
                    let mut label = LabelInfo {
                        print_width,
                        inverted: self.printer.label_inverted,
                        mirrored: self.printer.label_mirrored,
                        label_width_mm,
                        label_height_mm,
                        elements: shifted,
                    };
                    let previous = self
                        .printer
                        .retained_image
                        .clone()
                        .map(LabelElement::RasterLabel);
                    label.elements.splice(0..0, previous.iter().cloned());
                    if !self.printer.image_saves.is_empty() {
                        let saved = RasterLabel::new(label.clone(), self.printer.dpmm)?;
                        for (name, _) in self.printer.image_saves.drain(..) {
                            self.printer.stored_graphics.remove(&name);
                            if !loss.is_empty() {
                                fields.images.insert(name.clone(), loss.clone());
                            } else {
                                fields.images.remove(&name);
                            }
                            self.printer.saved_images.insert(name, saved.clone());
                        }
                    }
                    let serialized = result_elements.iter().any(|el| match el {
                        LabelElement::RecalledField(f) => f.stored.field.sequence.is_some(),
                        LabelElement::RecalledFieldData(f) => f.sequence.is_some(),
                        _ => false,
                    });
                    let clock_per_copy = self.printer.clock.changes_per_copy()
                        && result_elements.iter().any(|el| match el {
                            LabelElement::RecalledField(f) => {
                                f.stored.field.clock_indicators[0].is_some()
                            }
                            LabelElement::RecalledFieldData(f) => f.clock_indicators[0].is_some(),
                            _ => false,
                        });
                    let replicas = self.printer.print_copies.max(1) as usize;
                    for copy in 0..quantity {
                        if copy != 0 && (clock_per_copy || serialized && copy % replicas == 0) {
                            let resolved = stored_formats::resolve_copy(
                                &result_elements,
                                copy / replicas,
                                &self.printer.clock,
                                &implicit,
                                &fields.current.symbols,
                                self.field_mode,
                            )?;
                            symbols = resolved.symbols;
                            loss = fields
                                .current
                                .loss(resolved.omitted_pdf417, trace.enabled)?;
                            label.elements = resolved.elements;
                            finalize_field_positions(&mut label.elements, self.printer.label_top);
                            label.elements.splice(0..0, previous.iter().cloned());
                        }
                        if trace.enabled {
                            // Quality diagnostics use one-based element numbers,
                            // including the retained image at the front of the page.
                            let offset = usize::from(previous.is_some());
                            let meta = trace.page(results.len());
                            meta.commands.extend(
                                symbols
                                    .iter()
                                    .map(|(slot, bytes)| (slot + offset + 1, bytes.clone())),
                            );
                            meta.format = format;
                            meta.omitted_pdf417 = loss.clone();
                            meta.width_inherited = media.width.selected.is_none();
                            meta.height_inherited = media.length.selected.is_none();
                            meta.copy = copy + 1;
                            meta.copies = quantity;
                            if let Some(reason) = tracking_warning {
                                trace.approximate_media(results.len(), None, reason);
                            }
                        }
                        results.push(label.clone());
                    }
                    if self.printer.keep_bitmap && print_image {
                        let mut retained = ImplicitFields::default();
                        let mut static_fields = Vec::new();
                        // Reindex source slots in parallel with the fields used
                        // to build the retained bitmap. Exclude variable fields
                        // and resolve sequences at the last printed copy.
                        let mut static_sources = super::field_sources::FieldSources::default();
                        static_sources.load_image(&fields.current.image_loss);
                        for (slot, element) in result_elements.iter().enumerate() {
                            if matches!(element, LabelElement::RecalledField(f) if f.stored.field.variable)
                            {
                                continue;
                            }
                            if implicit.contains(&slot) {
                                retained.insert(static_fields.len());
                            }
                            if let Some(bytes) = fields.current.pdf417.get(&slot) {
                                static_sources
                                    .pdf417
                                    .insert(static_fields.len(), bytes.clone());
                            }
                            static_fields.push(element.clone());
                        }
                        let resolved = stored_formats::resolve_copy(
                            &static_fields,
                            quantity.saturating_sub(1) / replicas,
                            &self.printer.clock,
                            &retained,
                            &[],
                            self.field_mode,
                        )?;
                        fields.retained =
                            static_sources.loss(resolved.omitted_pdf417, trace.enabled)?;
                        label.elements = resolved.elements;
                        finalize_field_positions(&mut label.elements, self.printer.label_top);
                        if !label.elements.is_empty() {
                            self.printer.retained_image = Some(RasterLabel::retained(
                                label,
                                self.printer.dpmm,
                                self.printer.retained_image.as_ref(),
                            )?);
                        }
                    }
                } else {
                    self.printer.format_saves.insert(
                        self.printer.next_download_format_name.clone(),
                        std::mem::take(&mut self.printer.image_saves),
                    );
                    if trace.enabled {
                        fields.formats.insert(
                            self.printer.next_download_format_name.clone(),
                            std::mem::take(&mut fields.current),
                        );
                    }
                    let inverted = self.printer.label_inverted;
                    if let Some(defaults) = before_download.take() {
                        defaults.restore(self);
                    }
                    self.formats.insert(
                        self.printer.next_download_format_name.clone(),
                        Arc::new(std::mem::take(&mut layout)),
                    );
                    self.printer.stored_formats.insert(
                        self.printer.next_download_format_name.clone(),
                        StoredFormat {
                            inverted,
                            mirrored: self.printer.format_mirrored,
                            elements: result_elements,
                        },
                    );
                    // This also handles ^PM before ^DF in the stored format.
                    self.printer.label_mirrored = mirror_at_format_start;
                }

                trace.finish(first..results.len(), end);
                fields.current = Default::default();
                symbol_start = None;
                implicit.clear();
            }
        }

        if options.require_complete_formats && format_open {
            trace.cursor.unfinished(
                format!("{}XZ", self.syntax.format as char),
                results.len() + 1,
                zpl_data.len()..zpl_data.len(),
            );
            return Err("Incomplete ZPL format: missing ^XZ".into());
        }
        if trace.enabled {
            plan.reconcile(trace, results.len())?;
        }
        Ok(results)
    }

    fn parameters<'a>(&self, command: &'a str, prefix: &str) -> Vec<&'a str> {
        command[prefix.len()..]
            .split(char::from(self.syntax.delimiter))
            .collect()
    }

    pub(super) fn layout_command(
        &mut self,
        command: &str,
        delimiter: u8,
    ) -> Result<Option<LabelElement>, String> {
        let original = std::mem::replace(&mut self.syntax.delimiter, delimiter);
        let result = self.parse_command(command);
        self.syntax.delimiter = original;
        result
    }

    fn parse_command(&mut self, command: &str) -> Result<Option<LabelElement>, String> {
        // Match on command prefix (first 3 chars typically)
        let upper = command.to_uppercase();

        // Label home
        if upper.starts_with("^LH") {
            self.parse_label_home(command);
            return Ok(None);
        }
        // Label top
        if upper.starts_with("^LT") {
            self.parse_label_top(command);
            return Ok(None);
        }
        // Label shift
        if upper.starts_with("^LS") {
            self.parse_label_shift(command);
            return Ok(None);
        }
        // Label length (recorded; rendering size comes from the canvas, so ^LL
        // has no visible effect, matching Labelary)
        if upper.starts_with("^LL") {
            let scale = self.printer.unit_scale();
            if let Some(v) = command_text(command, "^LL")
                .split(char::from(self.syntax.delimiter))
                .next()
                .unwrap_or_default()
                .trim()
                .parse::<f64>()
                .ok()
                .map(|v| (v * scale).round() as i32)
                && v > 0
            {
                self.printer.media.length.set(v);
            }
            return Ok(None);
        }
        // Label reverse print
        if upper.starts_with("^LR") {
            let text = command_text(command, "^LR");
            self.printer.label_reverse = text.trim().eq_ignore_ascii_case("Y");
            return Ok(None);
        }
        // Print mirror is persistent printer state. Missing/invalid parameters
        // are ignored rather than replacing the current setting with a default.
        if upper.starts_with("^PM") {
            match command_text(&upper, "^PM").trim() {
                "Y" => self.printer.set_print_mirror(true),
                "N" => self.printer.set_print_mirror(false),
                _ => {}
            }
            return Ok(None);
        }
        // Print orientation
        if upper.starts_with("^PO") {
            if let Some(&mode) = self.parameters(&upper, "^PO")[0].trim().as_bytes().first() {
                self.printer.label_inverted = mode == b'I';
            }
            return Ok(None);
        }
        // Print width
        if upper.starts_with("^PW") {
            let parts = self.parameters(command, "^PW");
            let scale = self.printer.unit_scale();
            if let Some(v) = parts.first().and_then(|s| layout_dots(s, scale)) {
                self.printer.media.width.set(v.max(2));
            }
            return Ok(None);
        }
        // Units of measurement
        if upper.starts_with("^MU") {
            self.parse_measurement_units(command);
            return Ok(None);
        }
        // Change charset
        if upper.starts_with("^CI") {
            let parts = self.parameters(command, "^CI");
            if let Some(v) = parts.first().and_then(|s| parse_int(s)) {
                self.printer.current_charset = v;
                self.decoding = TextDecoding::Printer;
                self.printer.character_map = None;
                if (0..=13).contains(&v) && parts.len() >= 3 {
                    let mut map = std::array::from_fn(|i| i as u8);
                    for pair in parts[1..].as_chunks::<2>().0 {
                        if let (Ok(source), Ok(input)) =
                            (pair[0].trim().parse::<u8>(), pair[1].trim().parse::<u8>())
                        {
                            map[input as usize] = source;
                        }
                    }
                    self.printer.character_map = Some(std::sync::Arc::new(map));
                }
            }
            return Ok(None);
        }
        // Change default font
        if upper.starts_with("^CF") {
            self.parse_change_default_font(command);
            return Ok(None);
        }
        // Change font by name
        if upper.starts_with("^A@") {
            self.parse_change_font_named(command);
            return Ok(None);
        }
        // Change font
        if upper.starts_with("^A") && !upper.starts_with("^A@") {
            self.parse_change_font(command);
            return Ok(None);
        }
        // Font identifier assignment
        if upper.starts_with("^CW") {
            self.parse_font_identifier(command);
            return Ok(None);
        }
        // Comment — payload is ignored (recognized explicitly so future command
        // additions can never intercept comment text).
        if upper.starts_with("^FX") {
            return Ok(None);
        }
        // Field orientation
        if upper.starts_with("^FW") {
            self.parse_field_orientation(command);
            return Ok(None);
        }
        if upper.starts_with("^FM") {
            // A single encoded symbol uses the first pair only. Later
            // pairs are reserved for structured append, not duplicate prints.
            let parts = self.parameters(command, "^FM");
            if let [x, y, ..] = parts.as_slice() {
                let pair = if [x, y].iter().any(|s| s.trim().eq_ignore_ascii_case("e")) {
                    Some(PdfOrigin::Excluded)
                } else {
                    let dot = |s: &str| {
                        layout_dots(s, self.printer.unit_scale()).map(i32::saturating_abs)
                    };
                    dot(x).zip(dot(y)).map(|(x, y)| PdfOrigin::At(x, y))
                };
                if pair.is_some() {
                    self.printer.pdf_origin = pair;
                }
            }
            return Ok(None);
        }
        // Field origin
        if upper.starts_with("^FO") {
            self.parse_field_origin(command);
            return Ok(None);
        }
        // Field typeset
        if upper.starts_with("^FT") {
            self.parse_field_typeset(command);
            return Ok(None);
        }
        // Field block
        if upper.starts_with("^FB") {
            self.parse_field_block(command);
            return Ok(None);
        }
        if upper.starts_with("^TB") {
            let parts = self.parameters(command, "^TB");
            let dimension = |i| {
                parts
                    .get(i)
                    .and_then(|v: &&str| parse_int_scaled(v, self.printer.unit_scale()))
                    .unwrap_or(1)
                    .max(1)
            };
            let block = FieldBlock {
                max_width: dimension(1),
                max_height: Some(dimension(2)),
                wrap_long_words: true,
                ..Default::default()
            };
            if let Some(&orientation) = parts[0].trim().as_bytes().first() {
                let mut font = self.printer.get_next_font_or_default();
                font.orientation = to_field_orientation(orientation);
                self.printer.next_font = Some(font);
            }
            self.printer.next_element_field_element =
                Some(Box::new(LabelElement::FieldBlockConfig(block)));
            return Ok(None);
        }
        // Field print direction and extra character spacing
        if upper.starts_with("^FP") {
            self.parse_field_parameter(command);
            return Ok(None);
        }
        if upper.starts_with("^FC") {
            let parts = self.parameters(command, "^FC");
            self.printer.clock_indicators =
                std::array::from_fn(|i| parts.get(i).and_then(|s| s.chars().next()));
            self.printer.clock_indicators[0].get_or_insert('%');
            return Ok(None);
        }
        if upper.starts_with("^ST") || upper.starts_with("^SO") || upper.starts_with("^SL") {
            let parts = self.parameters(command, &command[..3]);
            self.printer.clock.configure(&upper[..3], &parts);
            return Ok(None);
        }
        if upper.starts_with("^MC") {
            match command[3..].trim().to_ascii_uppercase().as_str() {
                "N" => self.printer.keep_bitmap = true,
                "Y" => {
                    self.printer.keep_bitmap = false;
                    self.printer.retained_image = None;
                }
                _ => {}
            }
            return Ok(None);
        }
        if upper.starts_with("^PA") {
            let parts = self.parameters(command, "^PA");
            let enabled = |i| parts.get(i).is_some_and(|s: &&str| s.trim() == "1");
            self.printer.fonts.properties =
                (0..4)
                    .any(enabled)
                    .then(|| crate::elements::font::TextProperties {
                        show_missing: enabled(0),
                        bidirectional: enabled(1),
                        shape: enabled(2),
                        open_type: enabled(3),
                    });
            return Ok(None);
        }
        if upper.starts_with("^FL") {
            let p = self.parameters(command, "^FL");
            self.printer.fonts.link(&p);
            return Ok(None);
        }
        if upper.starts_with("^FE") {
            self.printer.pending_reference = Some(command[3..].chars().next().unwrap_or('#'));
            return Ok(None);
        }
        // Fixed and variable fields use the same data encoding.
        if upper.starts_with("^FD") || upper.starts_with("^FV") {
            self.printer.variable |= upper.starts_with("^FV");
            self.parse_field_data(&command[3..])?;
            return Ok(None);
        }
        // Field number
        if upper.starts_with("^FN") {
            let value = command_text(command, "^FN").trim();
            let number = match value.split_once('"') {
                Some((n, prompt)) if prompt.ends_with('"') => n.trim(),
                _ => value,
            };
            if number.is_empty() {
                self.printer.next_element_field_number = 0;
            } else if let Ok(v) = number.parse::<i32>()
                && (0..=9999).contains(&v)
            {
                self.printer.next_element_field_number = v;
            }
            return Ok(None);
        }
        // Field reverse print
        if upper.starts_with("^FR") {
            self.printer.next_element_field_reverse = true;
            return Ok(None);
        }
        // Hex escape
        if upper.starts_with("^FH") {
            let text = command_text(command, "^FH");
            self.printer.next_hex_escape_char = if text.is_empty() {
                b'_'
            } else {
                text.as_bytes()[0]
            };
            return Ok(None);
        }
        // Barcode commands
        if upper.as_bytes().starts_with(b"^B")
            && command.is_char_boundary(3)
            && command.len() >= 3
            && let Some(config) = super::barcode_commands::configuration(
                &upper.as_bytes()[..3],
                &self.parameters(command, &command[..3]),
                &self.printer,
            )
        {
            self.printer.next_element_field_element =
                Some(Box::new(LabelElement::BarcodeSymbolConfig(config)));
            return Ok(None);
        }
        if upper.starts_with("^BC") {
            self.parse_barcode_128(command);
            return Ok(None);
        }
        if let Some([b'^', b'B', kind @ (b'E' | b'8' | b'U' | b'9')]) =
            upper.as_bytes().first_chunk()
        {
            self.parse_retail_barcode(command, *kind);
            return Ok(None);
        }
        if upper.starts_with("^B2") {
            self.parse_barcode_2of5(command);
            return Ok(None);
        }
        if upper.starts_with("^B3") {
            self.parse_barcode_39(command);
            return Ok(None);
        }
        if upper.starts_with("^B7") {
            self.parse_barcode_pdf417(command);
            return Ok(None);
        }
        if upper.starts_with("^BO") || upper.starts_with("^B0") {
            self.parse_barcode_aztec(command);
            return Ok(None);
        }
        if upper.starts_with("^BX") {
            self.parse_barcode_datamatrix(command);
            return Ok(None);
        }
        if upper.starts_with("^BQ") {
            self.parse_barcode_qr(command);
            return Ok(None);
        }
        if upper.starts_with("^BD") {
            self.parse_maxicode(command);
            return Ok(None);
        }
        if upper.starts_with("^BY") {
            self.parse_barcode_field_defaults(command);
            return Ok(None);
        }

        // Graphic commands
        if upper.starts_with("^GB") {
            return self.parse_graphic_box(command);
        }
        if upper.starts_with("^GC") {
            return self.parse_graphic_circle(command);
        }
        if upper.starts_with("^GE") {
            return self.parse_graphic_ellipse(command);
        }
        if upper.starts_with("^GD") {
            return self.parse_graphic_diagonal_line(command);
        }
        if upper.starts_with("^GS") {
            self.parse_graphic_symbol(command);
            return Ok(None);
        }

        // Download/recall
        if upper.starts_with("~DG") {
            self.parse_download_graphics(command)?;
            return Ok(None);
        }
        if upper.starts_with("^IM") {
            return self.parse_image_move(command);
        }
        if upper.starts_with("^IS") {
            self.parse_image_save(command)?;
            return Ok(None);
        }
        if upper.starts_with("^IL") {
            return self.parse_image_load(command);
        }
        if upper.starts_with("^XG") {
            return self.parse_recall_graphics(command);
        }
        if upper.starts_with("^DF") {
            self.parse_download_format(command)?;
            return Ok(None);
        }

        // Serial fields are evaluated when copies are emitted.
        if upper.starts_with("^PQ") {
            self.parse_print_quantity(command);
            return Ok(None);
        }
        if upper.starts_with("^SN") {
            self.printer.serial_number = command[3..].to_string();
            let parts = self.parameters(command, "^SN");
            let start = parts[0];
            self.printer.next_element_field_data =
                if start.is_empty() { "1" } else { start }.into();
            self.printer.sequence = Some(crate::elements::field_info::FieldSequence::Numeric {
                increment: parts
                    .get(1)
                    .and_then(|p| p.trim().parse::<i64>().ok())
                    .unwrap_or(1)
                    .clamp(-999999999999, 999999999999),
                pad: parts
                    .get(2)
                    .is_some_and(|p| p.trim().eq_ignore_ascii_case("Y")),
            });
            return Ok(None);
        }
        if upper.starts_with("^SF") {
            self.printer.serial_format = command[3..].to_string();
            let parts = self.parameters(command, "^SF");
            self.printer.sequence = Some(crate::elements::field_info::FieldSequence::Masked {
                mask: parts[0].to_string(),
                increment: parts.get(1).copied().unwrap_or("").to_string(),
            });
            return Ok(None);
        }

        Ok(None)
    }

    fn parse_label_home(&mut self, command: &str) {
        let parts = self.parameters(command, "^LH");
        let scale = self.printer.unit_scale();
        if let Some(x) = parts.first().and_then(|s| layout_dots(s, scale)) {
            self.printer.label_home_position.x = x.saturating_abs();
        }
        if let Some(y) = parts.get(1).and_then(|s| layout_dots(s, scale)) {
            self.printer.label_home_position.y = y.saturating_abs();
        }
    }

    /// `^LTv` -- label top. Shifts every element's y by +v at label emission.
    /// Zebra/Labelary accept only |v| <= 120 dots and ignore larger values
    /// (calibrated: `^LT121` and `^LT-121` render unshifted).
    fn parse_label_top(&mut self, command: &str) {
        let parts = self.parameters(command, "^LT");
        let scale = self.printer.unit_scale();
        if let Some(v) = parts.first().and_then(|s| layout_dots(s, scale))
            && (-120..=120).contains(&v)
        {
            self.printer.label_top = v;
        }
    }

    /// `^LSv` -- label shift. Positive shifts content left, negative right;
    /// per-element x is clamped at 0 (Labelary behavior).
    fn parse_label_shift(&mut self, command: &str) {
        let parts = self.parameters(command, "^LS");
        let scale = self.printer.unit_scale();
        if let Some(v) = parts.first().and_then(|s| layout_dots(s, scale)) {
            self.printer.label_shift = v;
        }
    }

    /// `^MUa,b,c` -- unit of measurement (a) plus dpi conversion (b -> c). Per spec b and
    /// c are ignored unless both are given; matching values reset the conversion. The mode
    /// carries over from field to field until the next `^MU`.
    fn parse_measurement_units(&mut self, command: &str) {
        let parts = self.parameters(command, "^MU");
        if let Some(unit) = parts
            .first()
            .and_then(|s| s.trim().as_bytes().first().copied())
            .and_then(MeasurementUnit::from_byte)
        {
            self.printer.measurement_unit = unit;
        }
        let base = parts.get(1).and_then(|s| parse_float(s));
        let target = parts.get(2).and_then(|s| parse_float(s));
        if let (Some(base), Some(target)) = (base, target)
            && base > 0.0
            && target > 0.0
        {
            self.printer.dpi_conversion = target / base;
        }
    }

    fn parse_change_default_font(&mut self, command: &str) {
        let parts = self.parameters(command, "^CF");
        // Only the first character selects the face. Extra characters in
        // that slot do not move the following size parameters. Labelary
        // treats ^CFB0,30 as ^CFB,30 and ^CFB,0,30 as width-only.
        if let Some(&first) = parts.first().and_then(|s| s.as_bytes().first()) {
            let name = (first as char).to_uppercase().to_string();
            let mut probe = self.printer.default_font.clone();
            probe.name = name.clone();
            if let Some(mapped) = self.printer.font_map.get(&name) {
                self.printer.default_font.name = self.resolve_font_name(mapped);
            } else if zebra_fonts::is_standard_font(&probe) {
                self.printer.default_font.name = name;
            } else if first.is_ascii_digit() {
                self.printer.default_font.name = "0".to_string();
            }
        }
        let scale = self.printer.unit_scale();
        let height = parts.get(1).and_then(|s| parse_int_scaled(s, scale));
        let width = parts.get(2).and_then(|s| parse_int_scaled(s, scale));
        // One dimension resets the other to proportional sizing. A face
        // change without dimensions retains the last explicit defaults.
        if height.is_some() || width.is_some() {
            self.printer.default_font.height = f64::from(height.unwrap_or(0));
            self.printer.default_font.width = f64::from(width.unwrap_or(0));
        }
        // The designator (or its numeric fallback) may have changed above —
        // refresh the render-facing fields from the settled name.
        zebra_fonts::apply_face(&mut self.printer.default_font);
    }

    fn parse_change_font(&mut self, command: &str) {
        let parts = self.parameters(command, "^A");
        let first = parts.first().map_or(&[][..], |s| s.trim().as_bytes());
        let mut font = crate::elements::font::FontInfo {
            name: first.first().map_or_else(
                || self.printer.default_font.name.clone(),
                |c| char::from(c.to_ascii_uppercase()).to_string(),
            ),
            orientation: self.printer.default_font.orientation,
            ..Default::default()
        };

        // ^CW can remap a font identifier (the ^A first character) to a font name.
        if !first.is_empty()
            && let Some(mapped) = self.printer.font_map.get(&font.name).cloned()
        {
            font.name = self.resolve_font_name(&mapped);
        }

        if !zebra_fonts::is_standard_font(&font) && self.printer.fonts.find(&font.name).is_none() {
            // Numeric font names (1-9) are user-installed fonts on Zebra printers.
            // Fall back to font "0" (proportional) rather than font "A" (monospaced).
            if font.name.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                font.name = "0".to_string();
            } else {
                font.name = self.printer.default_font.name.clone();
            }
        }

        // After font name character, check if next char is a valid orientation letter.
        // If it's a digit or missing, the remainder is height (^A048,40 = font 0, h=48, w=40).
        let (extra_height_str, height_part_idx, width_part_idx) = if first.len() > 1 {
            let second = first[1];
            if matches!(
                second,
                b'N' | b'R' | b'I' | b'B' | b'n' | b'r' | b'i' | b'b'
            ) {
                font.orientation = to_field_orientation(second);
                (None, 1usize, 2usize)
            } else {
                // No valid orientation: remaining chars in first part are height digits
                let height_str = std::str::from_utf8(&first[1..]).unwrap_or("");
                (Some(height_str.to_string()), usize::MAX, 1usize)
            }
        } else {
            (None, 1, 2)
        };

        let scale = self.printer.unit_scale();
        if let Some(hs) = extra_height_str {
            if let Some(v) = parse_int_scaled(&hs, scale) {
                font.height = v as f64;
            }
        } else if let Some(s) = parts.get(height_part_idx)
            && let Some(v) = parse_int_scaled(s, scale)
        {
            font.height = v as f64;
        }
        if let Some(s) = parts.get(width_part_idx)
            && let Some(v) = parse_int_scaled(s, scale)
        {
            font.width = v as f64;
        }

        // Inherit each axis before the selected face quantizes bitmap
        // magnification or derives a remaining zero proportionally.
        if font.height == 0.0 {
            font.height = self.printer.default_font.height;
        }
        if font.width == 0.0 {
            font.width = self.printer.default_font.width;
        }
        zebra_fonts::apply_face(&mut font);
        self.printer.next_font = Some(font);
    }

    /// `^A@o,h,w,d:f.x` -- orientation and dimensions precede the font filename.
    /// An omitted filename retains the previous named font. Unavailable fonts
    /// use the current ^CF fallback.
    fn parse_change_font_named(&mut self, command: &str) {
        let parts = self.parameters(command, "^A@");
        if let Some(name) = parts.get(3).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            self.printer.named_font = Some(name.to_string());
        }
        let mut font = self.printer.default_font.clone();
        if let Some(name) = &self.printer.named_font {
            font.name = self.resolve_font_name(name);
        }
        font.orientation = parts
            .first()
            .and_then(|s| s.trim().as_bytes().first())
            .map(|&b| to_field_orientation(b))
            .unwrap_or(self.printer.default_orientation);

        let scale = self.printer.unit_scale();
        // A named font with one positive dimension is proportional.
        // The previous defaults apply only if both dimensions are absent.
        let dim = |i: usize| {
            parts
                .get(i)
                .and_then(|s| parse_int_scaled(s, scale))
                .unwrap_or(0)
                .max(0)
        };
        let (height, width) = (dim(1), dim(2));
        if height > 0 || width > 0 {
            font.height = f64::from(height);
            font.width = f64::from(width);
        }
        zebra_fonts::apply_face(&mut font);
        self.printer.next_font = Some(font);
    }

    /// `^CWx,f` -- assign a font name to a font identifier character (A-Z, 0-9);
    /// later `^A` with that identifier uses the mapped font.
    fn parse_font_identifier(&mut self, command: &str) {
        let parts = self.parameters(command, "^CW");
        if let Some(id) = parts.first()
            && let Some(c) = id.trim().chars().next()
            && c.is_ascii_alphanumeric()
        {
            let name = parts
                .get(1)
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if !name.is_empty() {
                self.printer
                    .font_map
                    .insert(c.to_uppercase().to_string(), name);
            }
        }
    }

    /// Resolve a font name (from `^A@` or a `^CW`-mapped name) to a renderable
    /// downloaded object or resident designator, using the default for missing files.
    fn resolve_font_name(&self, name: &str) -> String {
        if let Some(key) = self.printer.fonts.find(name) {
            return key;
        }
        // The 8 dpmm OCR faces have two-character filenames. Only
        // resolve resident aliases after checking downloaded objects.
        let resident = name
            .strip_prefix("Z:")
            .or_else(|| name.strip_prefix("z:"))
            .unwrap_or(name);
        for (alias, id) in [("E8.FNT", "E"), ("H8.FNT", "H"), ("GS.FNT", "GS")] {
            if resident.eq_ignore_ascii_case(alias) {
                return id.to_owned();
            }
        }
        let base = name.rsplit(':').next().unwrap_or(name);
        let base = base.split('.').next().unwrap_or(base);
        let mut chars = base.chars();
        let single = match (chars.next(), chars.next()) {
            (Some(c), None) => c,
            _ => return self.printer.default_font.name.clone(),
        };
        let probe = crate::elements::font::FontInfo {
            name: single.to_uppercase().to_string(),
            ..Default::default()
        };
        // Do not reinterpret a missing downloaded file like R:J.TTF as
        // an international font. Only the alias itself or its resident
        // name can request that family.
        if zebra_fonts::international_family(&probe.name).is_some()
            && name.len() != 1
            && !name.eq_ignore_ascii_case(&format!("Z:{}.FNT", probe.name))
        {
            return self.printer.default_font.name.clone();
        }
        if zebra_fonts::is_standard_font(&probe) {
            probe.name
        } else if single.is_ascii_digit() {
            // Numeric font names (1-9) are user-installed fonts: fall back to font 0.
            "0".to_string()
        } else {
            self.printer.default_font.name.clone()
        }
    }

    fn parse_field_orientation(&mut self, command: &str) {
        let parts = self.parameters(command, "^FW");
        if let Some(mode) = parts[0].trim().bytes().next() {
            let rotation = to_field_orientation(mode);
            self.printer.set_default_orientation(rotation);
        }
        if let Some(s) = parts.get(1)
            && let Some(val) = to_field_alignment(s)
        {
            self.printer.default_alignment = val;
            self.printer.alignment_configured = true;
        }
    }

    fn parse_field_origin(&mut self, command: &str) {
        let parts = self.parameters(command, "^FO");
        let scale = self.printer.unit_scale();
        let mut pos = LabelPosition {
            calculate_from_bottom: false,
            ..Default::default()
        };
        if let Some(v) = parts
            .first()
            .and_then(|s| to_positive_int_lenient_scaled(s, scale))
        {
            pos.x = v;
        }
        if let Some(v) = parts
            .get(1)
            .and_then(|s| to_positive_int_lenient_scaled(s, scale))
        {
            pos.y = v;
        }
        if let Some(s) = parts.get(2)
            && let Some(val) = to_field_alignment(s)
        {
            self.printer.next_element_alignment = Some(val);
        }
        self.printer.next_element_position = pos;
    }

    fn parse_field_typeset(&mut self, command: &str) {
        let parts = self.parameters(command, "^FT");
        let scale = self.printer.unit_scale();
        let axis = |s: &&str| to_positive_int_lenient_scaled(s, scale);
        let x = parts.first().and_then(axis);
        let y = parts.get(1).and_then(axis);
        let pos = LabelPosition {
            calculate_from_bottom: true,
            automatic_position: !self.printer.last_inline && (x.is_none() || y.is_none()),
            reference: match (x, y) {
                (None, Some(_)) => PositionReference::PreviousX,
                (Some(_), None) => PositionReference::PreviousY,
                _ => PositionReference::Field,
            },
            x: x.unwrap_or_default(),
            y: y.unwrap_or_default(),
            ..Default::default()
        };
        if let Some(s) = parts.get(2)
            && let Some(val) = to_field_alignment(s)
        {
            self.printer.next_element_alignment = Some(val);
        }
        self.printer.next_element_position = pos;
    }

    fn parse_field_parameter(&mut self, command: &str) {
        let parts = self.parameters(command, "^FP");
        let direction = match parts.first().and_then(|s| s.trim().as_bytes().first()) {
            Some(b'V' | b'v') => TextDirection::Vertical,
            Some(b'R' | b'r') => TextDirection::Reverse,
            _ => TextDirection::Horizontal,
        };
        let character_spacing = parts
            .get(1)
            .and_then(|s| parse_int(s))
            .unwrap_or(0)
            .clamp(-10, 9999);
        self.printer.next_text_flow = TextFlow {
            direction,
            // Vertical placement ignores the gap, but field-block wrapping
            // still measures it. Retain the requested horizontal spacing.
            character_spacing,
            ..Default::default()
        };
    }

    fn parse_field_block(&mut self, command: &str) {
        let parts = self.parameters(command, "^FB");
        // Labelary wraps oversized words at character boundaries and overprints
        // excess lines in the final slot. Select these policies parser-side;
        // other frontends also use field blocks for alignment alone.
        let mut block = FieldBlock {
            max_width: 0,
            max_lines: 1,
            max_height: None,
            line_spacing: 0,
            alignment: crate::elements::text_alignment::TextAlignment::Left,
            hanging_indent: 0,
            wrap_long_words: true,
            overwrite_last_line: true,
        };
        let scale = self.printer.unit_scale();
        if let Some(v) = parts.first().and_then(|s| parse_int_scaled(s, scale)) {
            block.max_width = v.max(0);
        }
        if let Some(v) = parts.get(1).and_then(|s| parse_int(s)) {
            block.max_lines = v;
        }
        if let Some(v) = parts.get(2).and_then(|s| parse_int_scaled(s, scale)) {
            block.line_spacing = v;
        }
        if let Some(s) = parts.get(3)
            && !s.is_empty()
        {
            block.alignment = to_text_alignment(s.as_bytes()[0]);
        }
        if let Some(v) = parts.get(4).and_then(|s| parse_int_scaled(s, scale)) {
            block.hanging_indent = v.max(0);
        }
        self.printer.next_element_field_element =
            Some(Box::new(LabelElement::FieldBlockConfig(block)));
    }

    fn parse_field_data(&mut self, data: &str) -> Result<(), String> {
        let mut text = data.to_string();
        if self.printer.next_hex_escape_char != 0 {
            text = hex::decode_escaped_string(&text, self.printer.next_hex_escape_char)
                .map_err(|e| format!("failed to decode escaped hex string: {}", e))?;
        }
        self.printer.next_element_field_data = text;
        Ok(())
    }

    fn parse_field_separator(&mut self, traced: bool) -> Result<Option<LabelElement>, String> {
        let font = self.printer.get_next_font_or_default();
        if matches!(
            self.printer.next_element_field_element.as_deref(),
            None | Some(LabelElement::FieldBlockConfig(_))
        ) && self.printer.fonts.needs_intellifont(&font.name)
            && (!self.printer.next_element_field_data.is_empty()
                || self.printer.next_element_field_number >= 0)
        {
            return Err(format!(
                "Cannot render legacy Intellifont outlines from {}",
                font.name
            ));
        }
        let dynamic = self.printer.sequence.is_some()
            || self.printer.reference_delimiter.is_some()
            || self.printer.clock_indicators[0].is_some()
            || self.printer.variable;
        let rf = crate::elements::stored_format::RecalledField {
            stored: StoredField {
                number: self.printer.next_element_field_number,
                field: self.printer.get_field_info(),
            },
            data: self.printer.next_element_field_data.clone(),
            data_bytes: self.printer.next_element_field_bytes.clone(),
        };
        // A lone omitted symbol would otherwise look like an empty setup
        // format at ^XZ. In jobs, resolve it once the print intent is known.
        let result = if dynamic
            || rf.stored.number >= 0
            || (!self.printer.next_download_format_name.is_empty()
                && (rf.data_bytes.is_some() || !rf.data.is_empty()))
            || (traced
                && matches!(
                    rf.stored.field.element.as_deref(),
                    Some(LabelElement::BarcodePdf417Config(_))
                )) {
            Some(LabelElement::RecalledField(rf))
        } else {
            stored_formats::resolve_field(&rf, self.decoding, |_| {})?
        };
        self.printer.reset_field_state();
        Ok(result)
    }

    // Barcode parsers
    fn parse_barcode_128(&mut self, command: &str) {
        let parts = self.parameters(command, "^BC");
        let scale = self.printer.unit_scale();
        let mut bc = Barcode128 {
            orientation: self.printer.default_orientation,
            height: self.printer.default_barcode_dimensions.height,
            line: true,
            line_above: false,
            check_digit: false,
            mode: BarcodeMode::No,
        };
        if let Some(mode) = parts[0].trim().bytes().next() {
            bc.orientation = to_field_orientation(mode);
        }
        if let Some(v) = parts.get(1).and_then(|s| parse_int_ceil_scaled(s, scale)) {
            bc.height = v;
        }
        if let Some(s) = parts.get(2)
            && !s.is_empty()
        {
            bc.line = to_bool_field(s.as_bytes()[0]);
        }
        if let Some(s) = parts.get(3)
            && !s.is_empty()
        {
            bc.line_above = to_bool_field(s.as_bytes()[0]);
        }
        if let Some(s) = parts.get(4)
            && !s.is_empty()
        {
            bc.check_digit = to_bool_field(s.as_bytes()[0]);
        }
        if let Some(s) = parts.get(5)
            && !s.is_empty()
        {
            bc.mode = to_barcode_mode(s.as_bytes()[0]);
        }
        self.printer.next_element_field_element =
            Some(Box::new(LabelElement::Barcode128Config(bc)));
    }

    /// EAN and UPC share orientation, height and interpretation line options.
    /// Both UPC variants accept a fifth flag for the printed check digit.
    fn parse_retail_barcode(&mut self, command: &str, kind: u8) {
        let parts = self.parameters(command, &command[..3]);
        let flag = |i: usize, default| match parts.get(i).map(|s| s.trim().as_bytes()) {
            Some([b'Y' | b'y', ..]) => true,
            Some([b'N' | b'n', ..]) => false,
            _ => default,
        };
        let orientation = parts
            .first()
            .and_then(|s| s.trim().bytes().next())
            .map(to_field_orientation)
            .unwrap_or(self.printer.default_orientation);
        let height = parts
            .get(1)
            .and_then(|s| parse_int_ceil_scaled(s, self.printer.unit_scale()))
            .filter(|h| (1..=32000).contains(h))
            .unwrap_or(self.printer.default_barcode_dimensions.height);
        let line = flag(2, true);
        let line_above = flag(3, false);
        let check_digit = flag(4, true);
        let config = match kind {
            b'E' => LabelElement::BarcodeEan13Config(BarcodeEan13 {
                orientation,
                height,
                line,
                line_above,
            }),
            b'8' => LabelElement::BarcodeEan8Config(BarcodeEan8 {
                orientation,
                height,
                line,
                line_above,
            }),
            b'U' => LabelElement::BarcodeUcaConfig(BarcodeUca {
                orientation,
                height,
                line,
                line_above,
                check_digit,
            }),
            b'9' => LabelElement::BarcodeUcpeConfig(BarcodeUcpe {
                orientation,
                height,
                line,
                line_above,
                check_digit,
            }),
            _ => unreachable!(),
        };
        self.printer.next_element_field_element = Some(Box::new(config));
    }

    fn parse_barcode_2of5(&mut self, command: &str) {
        let parts = self.parameters(command, "^B2");
        let scale = self.printer.unit_scale();
        let mut bc = Barcode2of5 {
            orientation: self.printer.default_orientation,
            height: self.printer.default_barcode_dimensions.height,
            line: true,
            line_above: false,
            check_digit: false,
        };
        if let Some(mode) = parts[0].trim().bytes().next() {
            bc.orientation = to_field_orientation(mode);
        }
        if let Some(v) = parts.get(1).and_then(|s| parse_int_ceil_scaled(s, scale)) {
            bc.height = v;
        }
        if let Some(s) = parts.get(2)
            && !s.is_empty()
        {
            bc.line = to_bool_field(s.as_bytes()[0]);
        }
        if let Some(s) = parts.get(3)
            && !s.is_empty()
        {
            bc.line_above = to_bool_field(s.as_bytes()[0]);
        }
        if let Some(s) = parts.get(4)
            && !s.is_empty()
        {
            bc.check_digit = to_bool_field(s.as_bytes()[0]);
        }
        self.printer.next_element_field_element =
            Some(Box::new(LabelElement::Barcode2of5Config(bc)));
    }

    fn parse_barcode_39(&mut self, command: &str) {
        let parts = self.parameters(command, "^B3");
        let scale = self.printer.unit_scale();
        let mut bc = Barcode39 {
            orientation: self.printer.default_orientation,
            height: self.printer.default_barcode_dimensions.height,
            line: true,
            line_above: false,
            check_digit: false,
        };
        if let Some(mode) = parts[0].trim().bytes().next() {
            bc.orientation = to_field_orientation(mode);
        }
        if let Some(s) = parts.get(1)
            && !s.is_empty()
        {
            bc.check_digit = to_bool_field(s.as_bytes()[0]);
        }
        if let Some(v) = parts.get(2).and_then(|s| parse_int_ceil_scaled(s, scale)) {
            bc.height = v;
        }
        if let Some(s) = parts.get(3)
            && !s.is_empty()
        {
            bc.line = to_bool_field(s.as_bytes()[0]);
        }
        if let Some(s) = parts.get(4)
            && !s.is_empty()
        {
            bc.line_above = to_bool_field(s.as_bytes()[0]);
        }
        self.printer.next_element_field_element = Some(Box::new(LabelElement::Barcode39Config(bc)));
    }

    fn parse_barcode_pdf417(&mut self, command: &str) {
        let parts = self.parameters(command, "^B7");
        let scale = self.printer.unit_scale();
        let mut bc = BarcodePdf417 {
            binary_compaction: false,
            orientation: self.printer.default_orientation,
            row_height: 0,
            security: 0,
            columns: 0,
            rows: 0,
            truncate: false,
            module_width: self.printer.default_barcode_dimensions.module_width,
            by_height: self.printer.default_barcode_dimensions.height,
        };
        if let Some(mode) = parts[0].trim().bytes().next() {
            bc.orientation = to_field_orientation(mode);
        }
        if let Some(v) = parts.get(1).and_then(|s| parse_int_scaled(s, scale)) {
            bc.row_height = v;
        }
        if let Some(v @ 0..=8) = parts.get(2).and_then(|s| parse_int(s)) {
            bc.security = v;
        }
        if let Some(v @ 1..=30) = parts.get(3).and_then(|s| parse_int(s)) {
            bc.columns = v;
        }
        if let Some(v @ 3..=90) = parts.get(4).and_then(|s| parse_int(s)) {
            bc.rows = v;
        }
        if let Some(s) = parts.get(5)
            && !s.is_empty()
        {
            bc.truncate = to_bool_field(s.as_bytes()[0]);
        }
        self.printer.next_element_field_element =
            Some(Box::new(LabelElement::BarcodePdf417Config(bc)));
    }

    fn parse_barcode_aztec(&mut self, command: &str) {
        let parts = self.parameters(command, "^BO");
        let mut bc = BarcodeAztec {
            orientation: self.printer.default_orientation,
            magnification: self.printer.matrix_magnification(),
            size: 0,
        };
        if let Some(mode) = parts[0].trim().bytes().next() {
            bc.orientation = to_field_orientation(mode);
        }
        if let Some(v @ 1..=10) = parts.get(1).and_then(|s| parse_int(s)) {
            bc.magnification = v;
        }
        if let Some(v) = parts.get(3).and_then(|s| parse_int(s)) {
            bc.size = v;
        }
        self.printer.next_element_field_element =
            Some(Box::new(LabelElement::BarcodeAztecConfig(bc)));
    }

    fn parse_barcode_datamatrix(&mut self, command: &str) {
        let parts = self.parameters(command, "^BX");
        let scale = self.printer.unit_scale();
        let mut bc = BarcodeDatamatrix {
            orientation: self.printer.default_orientation,
            height: self.printer.default_barcode_dimensions.height,
            quality: 0,
            columns: 0,
            rows: 0,
            format: 6,
            escape: b'_', // ECC 200 default on modern Zebra firmware.
            ratio: Some(DatamatrixRatio::Square),
        };
        if let Some(mode) = parts[0].trim().bytes().next() {
            bc.orientation = to_field_orientation(mode);
        }
        if let Some(v) = parts.get(1).and_then(|s| parse_int_ceil_scaled(s, scale)) {
            bc.height = v;
        }
        if let Some(v) = parts.get(2).and_then(|s| parse_int(s)) {
            bc.quality = v;
        }
        if let Some(v) = parts.get(3).and_then(|s| parse_int(s)) {
            bc.columns = v;
        }
        if let Some(v) = parts.get(4).and_then(|s| parse_int(s)) {
            bc.rows = v;
        }
        if let Some(v) = parts.get(5).and_then(|s| parse_int(s))
            && v > 0
        {
            bc.format = v;
        }
        if let Some(s) = parts.get(6)
            && !s.is_empty()
        {
            bc.escape = s.as_bytes()[0];
        }
        if let Some(v) = parts.get(7).and_then(|s| parse_int(s)) {
            if v == 1 {
                bc.ratio = Some(DatamatrixRatio::Square);
            } else if v == 2 {
                bc.ratio = Some(DatamatrixRatio::Rectangular);
            }
        }
        self.printer.next_element_field_element =
            Some(Box::new(LabelElement::BarcodeDatamatrixConfig(bc)));
    }

    fn parse_barcode_qr(&mut self, command: &str) {
        let parts = self.parameters(command, "^BQ");
        let mut bc = BarcodeQr::new(
            self.printer.matrix_magnification(),
            FieldOrientation::Normal,
        );
        if let Some(v @ 1..=100) = parts.get(2).and_then(|s| parse_int(s)) {
            bc.magnification = v;
        }
        bc.encoding.default_level = parts
            .get(3)
            .map(|s| super::qr_payload::command_level(s.trim()));
        bc.encoding.mask = parts
            .get(4)
            .and_then(|s| s.trim().parse::<u8>().ok())
            .filter(|&index| index < 8);
        self.printer.next_element_field_element = Some(Box::new(LabelElement::BarcodeQrConfig(bc)));
    }

    fn parse_maxicode(&mut self, command: &str) {
        let parts = self.parameters(command, "^BD");
        // Zebra defines Mode 2 as the default when the ^BD mode parameter is omitted.
        let mut mc = Maxicode { mode: 2 };
        if let Some(v) = parts.first().and_then(|s| parse_int(s)) {
            mc.mode = v;
        }
        self.printer.next_element_field_element = Some(Box::new(LabelElement::MaxicodeConfig(mc)));
    }

    fn parse_barcode_field_defaults(&mut self, command: &str) {
        let parts = self.parameters(command, "^BY");
        let scale = self.printer.unit_scale();
        // Never below one dot: a sub-dot module collapses the barcode.
        if let Some(v) = parts.first().and_then(|s| parse_int_scaled(s, scale)) {
            self.printer.default_barcode_dimensions.module_width = v.max(1);
        }
        // Parameter b is a ratio, not a measurement: never scaled.
        if let Some(v) = parts.get(1).and_then(|s| parse_float(s)) {
            self.printer.default_barcode_dimensions.width_ratio = v.clamp(2.0, 3.0);
        }
        if let Some(v) = parts.get(2).and_then(|s| parse_int_scaled(s, scale)) {
            self.printer.default_barcode_dimensions.height = v;
            self.printer.barcode_height_explicit = true;
        }
    }

    // Graphic commands
    fn parse_graphic_box(&self, command: &str) -> Result<Option<LabelElement>, String> {
        let parts = self.parameters(command, "^GB");
        let scale = self.printer.unit_scale();
        let mut gb = GraphicBox {
            position: self.printer.field_position(),
            width: 1,
            height: 1,
            border_thickness: 1,
            corner_rounding: 0,
            line_color: LineColor::Black,
            reverse_print: self.printer.get_reverse_print(),
        };
        if let Some(v) = parts.get(2).and_then(|s| to_positive_int_scaled(s, scale))
            && v > 0
        {
            gb.border_thickness = v.min(32000);
            gb.width = gb.border_thickness;
            gb.height = gb.border_thickness;
        }
        if let Some(v) = parts.first().and_then(|s| to_positive_int_scaled(s, scale))
            && v > 0
        {
            gb.width = v.clamp(gb.border_thickness, 32000);
        }
        if let Some(v) = parts.get(1).and_then(|s| to_positive_int_scaled(s, scale))
            && v > 0
        {
            gb.height = v.clamp(gb.border_thickness, 32000);
        }
        if graphic_flag(&parts, 3) == Some(b'W') {
            gb.line_color = LineColor::White;
        }
        if let Some(v) = parts.get(4).and_then(|s| parse_int(s))
            && v > 0
            && v < 9
        {
            gb.corner_rounding = v;
        }
        Ok(Some(LabelElement::GraphicBox(gb)))
    }

    fn parse_graphic_circle(&self, command: &str) -> Result<Option<LabelElement>, String> {
        let parts = self.parameters(command, "^GC");
        let scale = self.printer.unit_scale();
        let mut gc = GraphicCircle {
            position: self.printer.field_position(),
            circle_diameter: 3,
            border_thickness: 1,
            line_color: LineColor::Black,
            reverse_print: self.printer.get_reverse_print(),
        };
        if let Some(v) = parts.first().and_then(|s| parse_int_scaled(s, scale)) {
            gc.circle_diameter = v.clamp(3, 4095);
        }
        if let Some(v) = parts.get(1).and_then(|s| parse_int_scaled(s, scale)) {
            gc.border_thickness = v.clamp(1, 4095);
        }
        if graphic_flag(&parts, 2) == Some(b'W') {
            gc.line_color = LineColor::White;
        }
        Ok(Some(LabelElement::GraphicCircle(gc)))
    }

    fn parse_graphic_ellipse(&self, command: &str) -> Result<Option<LabelElement>, String> {
        let parts = self.parameters(command, "^GE");
        let scale = self.printer.unit_scale();
        let mut ge = GraphicEllipse {
            position: self.printer.field_position(),
            width: 3,
            height: 3,
            border_thickness: 1,
            line_color: LineColor::Black,
            reverse_print: self.printer.get_reverse_print(),
        };
        if let Some(v) = parts.first().and_then(|s| to_positive_int_scaled(s, scale))
            && v > 0
        {
            ge.width = v.clamp(3, 4095);
        }
        if let Some(v) = parts.get(1).and_then(|s| to_positive_int_scaled(s, scale))
            && v > 0
        {
            ge.height = v.clamp(3, 4095);
        }
        if let Some(v) = parts.get(2).and_then(|s| to_positive_int_scaled(s, scale))
            && v > 0
        {
            ge.border_thickness = v.clamp(1, 4095);
        }
        if graphic_flag(&parts, 3) == Some(b'W') {
            ge.line_color = LineColor::White;
        }
        Ok(Some(LabelElement::GraphicEllipse(ge)))
    }

    fn parse_graphic_diagonal_line(&self, command: &str) -> Result<Option<LabelElement>, String> {
        let parts = self.parameters(command, "^GD");
        let scale = self.printer.unit_scale();
        let mut gd = GraphicDiagonalLine {
            position: self.printer.field_position(),
            width: 3,
            height: 3,
            border_thickness: 1,
            line_color: LineColor::Black,
            top_to_bottom: false,
            reverse_print: self.printer.get_reverse_print(),
        };
        // Parse thickness first — w and h default to max(t, 3) per spec
        if let Some(v) = parts.get(2).and_then(|s| parse_int_scaled(s, scale)) {
            gd.border_thickness = v.clamp(1, 32000);
        }
        let default_wh = gd.border_thickness.max(3);
        gd.width = default_wh;
        gd.height = default_wh;
        if let Some(v) = parts.first().and_then(|s| parse_int_scaled(s, scale)) {
            gd.width = v.clamp(3, 32000);
        }
        if let Some(v) = parts.get(1).and_then(|s| parse_int_scaled(s, scale)) {
            gd.height = v.clamp(3, 32000);
        }
        if graphic_flag(&parts, 3) == Some(b'W') {
            gd.line_color = LineColor::White;
        }
        // R (default) = right-leaning / = top_to_bottom false
        // L = left-leaning \ = top_to_bottom true
        if matches!(graphic_flag(&parts, 4), Some(b'L' | b'\\')) {
            gd.top_to_bottom = true;
        }
        Ok(Some(LabelElement::DiagonalLine(gd)))
    }

    fn parse_graphic_field(&self, command: &[u8]) -> Result<Option<LabelElement>, String> {
        let mut fields = command[3..].splitn(5, |&b| b == self.syntax.delimiter);
        let parts: Vec<_> = fields
            .by_ref()
            .take(4)
            .map(|s| std::str::from_utf8(s).unwrap_or_default())
            .collect();
        let data = fields.next().unwrap_or_default();
        let mut gf = GraphicField {
            position: self.printer.field_position(),
            magnification_x: 1,
            magnification_y: 1,
            reverse_print: self.printer.get_reverse_print(),
            format: GraphicFieldFormat::Hex,
            data_bytes: 0,
            total_bytes: 0,
            row_bytes: 0,
            data: Vec::new(),
            mode: GraphicFieldMode::Or,
            zero_bits_black: false,
        };
        if let Some(s) = parts.first()
            && !s.is_empty()
        {
            match s.as_bytes()[0].to_ascii_uppercase() {
                b'A' => gf.format = GraphicFieldFormat::Hex,
                b'B' => gf.format = GraphicFieldFormat::Raw,
                b'C' => return Err("^GFC compressed binary graphics are not supported".into()),
                _ => {}
            }
        }
        if let Some(v) = parts.get(1).and_then(|s| parse_int(s)) {
            gf.data_bytes = v;
        }
        if let Some(v) = parts.get(2).and_then(|s| parse_int(s)) {
            gf.total_bytes = v;
        }
        if let Some(v) = parts.get(3).and_then(|s| parse_int(s)) {
            gf.row_bytes = v.min(9999999);
        }
        match gf.format {
            GraphicFieldFormat::Hex => {
                let data = std::str::from_utf8(data)
                    .map_err(|_| "^GFA requires ASCII graphic data")?
                    .trim();
                gf.data = hex::decode_graphic_field_data(data, gf.row_bytes)
                    .map_err(|e| format!("failed to decode hex string: {}", e))?;
            }
            GraphicFieldFormat::Raw => {
                if !(1..=99999).contains(&gf.data_bytes)
                    || !(1..=99999).contains(&gf.total_bytes)
                    || !(1..=99999).contains(&gf.row_bytes)
                {
                    return Err("Binary ^GF counts must be between 1 and 99999".into());
                }
                if data.len() != gf.data_bytes as usize {
                    return Err("Truncated binary ^GF payload".into());
                }
                gf.data = data.to_vec();
            }
            _ => {}
        }
        Ok(Some(LabelElement::GraphicField(gf)))
    }

    fn parse_graphic_symbol(&mut self, command: &str) {
        let parts = self.parameters(command, "^GS");
        let scale = self.printer.unit_scale();
        // When ^GS has no explicit size, inherit from last rendered field's font
        // (Labelary behavior: GS follows the most recent ^A font dimensions)
        let fallback = if self.printer.last_field_font.height > 0.0 {
            self.printer.last_field_font.clone()
        } else {
            self.printer.default_font.clone()
        };
        let mut gs = GraphicSymbol {
            width: fallback.width,
            height: fallback.height,
            orientation: self.printer.default_orientation,
        };
        if let Some(mode) = parts[0].trim().bytes().next() {
            gs.orientation = to_field_orientation(mode);
        }
        if let Some(v) = parts.get(1).and_then(|s| parse_int_scaled(s, scale)) {
            gs.height = v as f64;
        }
        if let Some(v) = parts.get(2).and_then(|s| parse_int_scaled(s, scale)) {
            gs.width = v as f64;
        }
        self.printer.next_element_field_element =
            Some(Box::new(LabelElement::GraphicSymbolConfig(gs)));
    }

    fn parse_download_graphics(&mut self, command: &str) -> Result<(), String> {
        let data = &command["~DG".len()..];
        let parts: Vec<&str> = data.splitn(4, char::from(self.syntax.delimiter)).collect();

        let mut path = STORED_GRAPHICS_DEFAULT_PATH.to_string();
        if let Some(s) = parts.first()
            && !s.is_empty()
        {
            path = s.to_string();
        }

        let mut graphics = crate::elements::stored_graphics::StoredGraphics {
            total_bytes: 0,
            row_bytes: 1,
            data: Vec::new(),
        };

        if let Some(v) = parts.get(1).and_then(|s| parse_int(s)) {
            graphics.total_bytes = v;
        }
        if let Some(v) = parts.get(2).and_then(|s| parse_int(s)) {
            graphics.row_bytes = v.min(9999999);
        }
        if let Some(s) = parts.get(3) {
            graphics.data = hex::decode_graphic_field_data(s, graphics.row_bytes)
                .map_err(|e| format!("failed to decode embedded graphics: {}", e))?;
        }

        let path = image_key(&path);
        self.printer.saved_images.remove(&path);
        self.printer.stored_graphics.insert(path, graphics);
        Ok(())
    }

    fn parse_image_load(&self, command: &str) -> Result<Option<LabelElement>, String> {
        let name = self.parameters(command, "^IL")[0];
        let mut element = self.recall_image(
            name,
            LabelPosition::default(),
            1,
            1,
            ReversePrint::default(),
        )?;
        if let Some(LabelElement::RasterLabel(saved)) = &mut element {
            saved.page_relative = true;
        }
        Ok(element)
    }

    fn parse_recall_graphics(&self, command: &str) -> Result<Option<LabelElement>, String> {
        let parts = self.parameters(command, "^XG");
        let magnification = |index: usize| {
            parts
                .get(index)
                .and_then(|s| parse_int(s))
                .filter(|v| (1..=10).contains(v))
                .unwrap_or(1)
        };
        self.recall_image(
            parts[0],
            self.printer.field_position(),
            magnification(1),
            magnification(2),
            self.printer.get_reverse_print(),
        )
    }

    fn parse_download_format(&mut self, command: &str) -> Result<(), String> {
        self.printer.next_download_format_name = format_key(command_text(command, "^DF"), "R")?;
        Ok(())
    }

    fn parse_recall_format(
        &mut self,
        command: &str,
    ) -> Result<Option<(String, crate::elements::stored_format::RecalledFormat)>, String> {
        let name = command_text(command, "^XF");
        for device in FORMAT_SEARCH {
            let key = format_key(name, device)?;
            if let Some(v) = self.printer.stored_formats.get(&key) {
                if let Some(saves) = self.printer.format_saves.get(&key) {
                    self.printer.image_saves.extend(saves.iter().cloned());
                }
                return Ok(Some((key, v.to_recalled_format())));
            }
            if name.contains(':') {
                break;
            }
        }
        Ok(None)
    }

    /// Delete from the active device, including the source metadata for saved
    /// images and formats. An omitted extension selects graphics only.
    fn delete_objects(&mut self, command: &str, fields: &mut super::field_sources::JobFields) {
        let graphics_only = command.starts_with('~');
        let name = command[3..].trim();
        if graphics_only && name.is_empty() {
            self.printer.stored_graphics.clear();
            self.printer.saved_images.clear();
            fields.images.clear();
            return;
        }
        let key = image_key(name);
        delete_matching(&mut self.printer.saved_images, &key);
        delete_matching(&mut self.printer.stored_graphics, &key);
        delete_matching(&mut fields.images, &key);
        if !graphics_only {
            self.printer.fonts.remove(name);
            if key
                .rsplit_once('.')
                .is_some_and(|(_, ext)| super::objects::wildcard(ext, "ZPL"))
            {
                // Format stems retain the spelling used by ^DF and ^XF.
                let path = if name.contains(':') {
                    name.to_owned()
                } else {
                    format!("R:{name}")
                };
                let key = ensure_extension(&path, "ZPL");
                delete_matching(&mut self.printer.stored_formats, &key);
                delete_matching(&mut self.formats, &key);
                delete_matching(&mut self.printer.format_saves, &key);
                delete_matching(&mut fields.formats, &key);
            }
        }
    }

    /// ^IM draws a stored image at its original size without deleting it.
    fn parse_image_move(&self, command: &str) -> Result<Option<LabelElement>, String> {
        let name = self.parameters(command, "^IM")[0];
        self.recall_image(
            name,
            self.printer.field_position(),
            1,
            1,
            self.printer.get_reverse_print(),
        )
    }

    /// ^IS saves the completed label, including fields following this command.
    fn parse_image_save(&mut self, command: &str) -> Result<(), String> {
        let parts = self.parameters(command, "^IS");
        let name = image_key(parts.first().copied().unwrap_or_default());
        validate_device(&name)?;
        if !name.ends_with(".GRF") && !name.ends_with(".PNG") {
            return Err("^IS supports .GRF and .PNG images".into());
        }
        let print = !parts
            .get(1)
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("N"));
        self.printer.image_saves.push((name, print));
        Ok(())
    }

    fn recall_image(
        &self,
        name: &str,
        position: LabelPosition,
        mag_x: i32,
        mag_y: i32,
        reverse_print: ReversePrint,
    ) -> Result<Option<LabelElement>, String> {
        let key = image_key(name);
        if let Some(saved) = self.printer.saved_images.get(&key) {
            let mut image = saved.clone();
            image.position = position;
            image.magnification_x = mag_x;
            image.magnification_y = mag_y;
            image.reverse_print = reverse_print;
            return Ok(Some(LabelElement::RasterLabel(image)));
        }
        Ok(self.printer.stored_graphics.get(&key).map(|g| {
            LabelElement::GraphicField(GraphicField {
                position,
                magnification_x: mag_x,
                magnification_y: mag_y,
                reverse_print,
                format: GraphicFieldFormat::Hex,
                data_bytes: g.total_bytes,
                total_bytes: g.total_bytes,
                row_bytes: g.row_bytes,
                data: g.data.clone(),
                mode: GraphicFieldMode::Or,
                zero_bits_black: false,
            })
        }))
    }

    /// `^PQa,b,c,d` -- labels to print (a) and copies of the same label (c).
    /// The replicate count groups identical serial values inside the total quantity.
    fn parse_print_quantity(&mut self, command: &str) {
        let parts = self.parameters(command, "^PQ");
        let count = |slot: usize| {
            parts
                .get(slot)
                .and_then(|s| parse_int(s))
                .filter(|v| (1..=99_999_999).contains(v))
                .unwrap_or(1)
        };
        self.printer.print_quantity = count(0);
        self.printer.print_copies = count(2);
    }
}

fn delete_matching<V>(objects: &mut HashMap<String, V>, key: &str) {
    if key.contains('*') {
        objects.retain(|name, _| !super::objects::wildcard(key, name));
    } else {
        objects.remove(key);
    }
}

/// Graphics default to DRAM and the GRF extension. Keep explicit PNG names.
fn image_key(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return STORED_GRAPHICS_DEFAULT_PATH.to_string();
    }
    let name = if name.contains(':') {
        name.to_string()
    } else {
        format!("R:{name}")
    };
    let (path, ext) = name.rsplit_once('.').unwrap_or((&name, "GRF"));
    let default_name = if path.ends_with(':') { "UNKNOWN" } else { "" };
    format!("{path}{default_name}.{ext}").to_ascii_uppercase()
}

/// Label top is a whole-page adjustment. Apply it after substitutions,
/// before QR padding can put the first module outside the page.
pub(super) fn finalize_field_positions(elements: &mut [LabelElement], top_y: i32) {
    for el in elements {
        if top_y != 0
            && let Some(pos) = el.position_mut()
            && pos.reference != PositionReference::Page
            && !pos.follows_y()
        {
            pos.y = pos.y.saturating_add(top_y).max(0);
        }
        if let LabelElement::BarcodeQr(qr) = el {
            super::qr_payload::resolve_qr_layout(qr);
        }
    }
}

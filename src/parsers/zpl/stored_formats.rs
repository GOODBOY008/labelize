//! Resolution of recalled ^XF formats into drawable elements.
//!
//! `RecalledFormat` and its field structs live in `elements` (they are part of
//! the shared IR that `LabelElement` references), but everything in this file
//! is ZPL semantics: merging ^FN placeholders with ^SN/^RV data, ^CI charset
//! conversion, and Zebra font-size adjustment all happen here, on the parser
//! side of the language boundary.

use crate::elements::barcode_128::{Barcode128WithData, BarcodeMode};
use crate::elements::barcode_2of5::Barcode2of5WithData;
use crate::elements::barcode_39::Barcode39WithData;
use crate::elements::barcode_datamatrix::BarcodeDatamatrixWithData;
use crate::elements::barcode_ean13::BarcodeEan13WithData;
use crate::elements::barcode_ean8::BarcodeEan8WithData;
use crate::elements::barcode_info::RetailGuards;
use crate::elements::barcode_pdf417::BarcodePdf417WithData;
use crate::elements::barcode_qr::BarcodeQrWithData;
use crate::elements::barcode_symbol::CaptionStyle;
use crate::elements::barcode_upca::BarcodeUcaWithData;
use crate::elements::barcode_upce::BarcodeUcpeWithData;
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_block::FieldBlock;
use crate::elements::field_info::FieldInfo;
use crate::elements::font::FontInfo;
use crate::elements::graphic_symbol::GraphicSymbol;
use crate::elements::label_element::LabelElement;
use crate::elements::maxicode::{MaxicodeAppearance, MaxicodeWithData};
use crate::elements::stored_format::{RecalledField, RecalledFieldData, RecalledFormat};
use crate::elements::text_field::TextField;
use crate::elements::text_flow::{TextDirection, TextFlow};

use super::charsets::TextDecoding;
pub use super::qr_payload::parse_qr_fd_payload;
use super::{charsets, variable_fields};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

// Labelary extends the guards by 13 dots even when the caption is hidden.
// UPC-A carries its outer digits down to the same edge.
pub(crate) const RETAIL_GUARDS: RetailGuards = RetailGuards {
    height: 13,
    extend_upca_digits: true,
};

// Slots in the format's element order whose bytes will only be available
// after field substitution. Keep this parser state out of public FieldInfo.
pub(super) type ImplicitFields = HashSet<usize>;

/// Keep the last value for each number until ^XZ, independently of where
/// a placement or ^XF occurs. The charset belongs to the supplying command.
#[derive(Default)]
pub(super) struct Assignments(HashMap<i32, Arc<Assignment>>);

#[derive(Clone)]
struct Assignment {
    value: RecalledFieldData,
    charset: Option<i32>,
    character_map: Option<Arc<[u8; 256]>>,
}

impl Assignments {
    pub fn record(
        &mut self,
        printer: &super::virtual_printer::VirtualPrinter,
        decoding: TextDecoding,
    ) {
        let number = printer.next_element_field_number;
        self.0.insert(
            number,
            Arc::new(Assignment {
                value: RecalledFieldData {
                    number,
                    variable: printer.variable,
                    sequence: printer.sequence.clone(),
                    reference_delimiter: printer.reference_delimiter,
                    clock_indicators: printer.clock_indicators,
                    data: printer.next_element_field_data.clone(),
                    data_bytes: printer.next_element_field_bytes.clone(),
                },
                charset: (decoding == TextDecoding::Printer).then_some(printer.current_charset),
                character_map: printer.character_map.clone(),
            }),
        );
    }

    // A caller can override the stored value on either side of ^XF.
    // Keep unpositioned defaults out of the element and source-slot lists.
    pub fn inherit(&mut self, defaults: &Self) {
        for (&number, value) in &defaults.0 {
            self.0.entry(number).or_insert_with(|| Arc::clone(value));
        }
    }

    pub fn apply(
        &mut self,
        rf: &mut RecalledFormat,
        implicit: &mut ImplicitFields,
    ) -> Result<(), crate::job::ScanError> {
        if self.0.is_empty() {
            return Ok(());
        }
        let references = rf.elements.iter().any(|el| {
            matches!(el,
            LabelElement::RecalledField(f) if f.stored.field.reference_delimiter.is_some())
        }) || self
            .0
            .values()
            .any(|a| a.value.reference_delimiter.is_some());
        let mut remaining = crate::parsers::graphics::MAX_JOB_BYTES;
        for (number, assignment) in self.0.drain() {
            let Some(indices) = rf.field_refs.get(&number) else {
                // Bare values may still feed ^FE. They have no ink or layout.
                if references {
                    rf.elements.push(LabelElement::RecalledFieldData(
                        Arc::unwrap_or_clone(assignment).value,
                    ));
                }
                continue;
            };
            // A single supplied value can fan out to thousands of positions.
            // Check both representations before binding copies to the slots.
            let value = &assignment.value;
            let mask_size = match &value.sequence {
                Some(crate::elements::field_info::FieldSequence::Masked { mask, increment }) => {
                    mask.len() + increment.len()
                }
                _ => 0,
            };
            let size = value.data.len() + value.data_bytes.as_ref().map_or(0, Vec::len) + mask_size;
            remaining = remaining
                .checked_sub(size.saturating_mul(indices.len()))
                .ok_or(crate::job::ScanError::Limit(
                    "ZPL numbered fields exceed expansion limit",
                ))?;
            if let Some(charset) = assignment.charset {
                for &slot in indices {
                    if implicit.remove(&slot)
                        && let LabelElement::RecalledField(f) = &mut rf.elements[slot]
                    {
                        f.stored.field.current_charset = charset;
                        f.stored.field.character_map = assignment.character_map.clone();
                    }
                }
            }
            rf.add_element(LabelElement::RecalledFieldData(
                Arc::unwrap_or_clone(assignment).value,
            ));
        }
        Ok(())
    }
}

pub fn resolve_elements(rf: &RecalledFormat) -> Result<Vec<LabelElement>, String> {
    let mut elements = resolve_copy(
        &rf.elements,
        0,
        &Default::default(),
        &Default::default(),
        &[],
    )?
    .elements;
    super::parser::finalize_field_positions(&mut elements, 0);
    Ok(elements)
}

pub(super) struct ResolvedCopy {
    pub elements: Vec<LabelElement>,
    /// Barcode slots in the drawable list, excluding unbound and omitted fields.
    pub symbols: Vec<(usize, Range<usize>)>,
    /// Element slots before binding. Keep one extra to detect excess evidence.
    pub omitted_pdf417: Vec<(usize, &'static str)>,
}

pub(super) fn resolve_copy(
    elements: &[LabelElement],
    index: usize,
    clock: &super::field_clock::FieldClock,
    implicit: &ImplicitFields,
    sources: &[(usize, Range<usize>)],
) -> Result<ResolvedCopy, String> {
    let mut omitted_pdf417 = Vec::new();
    let mut sources = sources.iter().peekable();
    let mut symbols = Vec::new();
    let references = std::cell::OnceCell::new();
    let mut remaining = crate::parsers::graphics::MAX_JOB_BYTES;
    let mut result = Vec::with_capacity(elements.len());
    for (slot, el) in elements.iter().enumerate() {
        // Consume the slot even when its value is absent. Subsequent fields
        // then keep their own definition ranges after a ^FN or ^XF expansion.
        let source = sources.next_if(|(index, _)| *index == slot);
        let before = result.len();
        if let LabelElement::RecalledField(f) = el {
            if f.stored.number >= 0 && f.data_bytes.is_none() && f.data.is_empty() {
                continue;
            }
            let mut field = f.clone();
            if let Some(delimiter) = field.stored.field.reference_delimiter {
                let (text_values, byte_values) = references.get_or_init(|| {
                    (
                        numbered_values(elements, index, clock, false),
                        numbered_values(elements, index, clock, true),
                    )
                });
                let source = f.data_bytes.as_deref().unwrap_or(f.data.as_bytes());
                field.data_bytes = Some(variable_fields::interpolate(
                    source,
                    delimiter,
                    byte_values,
                    &mut remaining,
                )?);
                field.data = String::from_utf8(variable_fields::interpolate(
                    f.data.as_bytes(),
                    delimiter,
                    text_values,
                    &mut remaining,
                )?)
                .expect("text field references preserve UTF-8");
            }
            let markers = f.stored.field.clock_indicators;
            if markers[0].is_some() {
                transform_payload(&mut field, clock.expander(markers));
            }
            if let Some(sequence) = &f.stored.field.sequence {
                transform_payload(&mut field, |data| {
                    variable_fields::serialize(data, sequence, index)
                });
            }
            let decoding = if implicit.contains(&slot) {
                TextDecoding::PreferUtf8
            } else {
                TextDecoding::Printer
            };
            if let Some(drawable) = resolve_field(&field, decoding, |reason| {
                if omitted_pdf417.len() <= crate::job::MAX_DETAILS {
                    omitted_pdf417.push((slot, reason));
                }
            })? {
                result.push(drawable);
            }
        } else if !matches!(el, LabelElement::RecalledFieldData(_)) {
            result.push(el.clone());
        }
        if let Some((_, bytes)) = source
            && result.len() > before
        {
            symbols.push((before, bytes.clone()));
        }
    }
    Ok(ResolvedCopy {
        elements: result,
        symbols,
        omitted_pdf417,
    })
}

// Field text may be a decoded display string while the barcode consumes the
// original printer bytes. Apply the same substitutions to each representation.
fn transform_payload(field: &mut RecalledField, transform: impl Fn(&[u8]) -> Vec<u8>) {
    if let Some(bytes) = &mut field.data_bytes {
        *bytes = transform(bytes);
    }
    field.data = String::from_utf8(transform(field.data.as_bytes()))
        .expect("text field substitutions preserve UTF-8");
}

fn numbered_values(
    elements: &[LabelElement],
    index: usize,
    clock: &super::field_clock::FieldClock,
    raw: bool,
) -> HashMap<i32, Vec<u8>> {
    let mut values = HashMap::new();
    for el in elements {
        let (number, text, bytes, sequence, markers) = match el {
            LabelElement::RecalledField(f) if f.stored.number >= 0 => (
                f.stored.number,
                &f.data,
                &f.data_bytes,
                &f.stored.field.sequence,
                f.stored.field.clock_indicators,
            ),
            LabelElement::RecalledFieldData(f) => (
                f.number,
                &f.data,
                &f.data_bytes,
                &f.sequence,
                f.clock_indicators,
            ),
            _ => continue,
        };
        let data = if raw {
            bytes.as_deref().unwrap_or(text.as_bytes())
        } else {
            text.as_bytes()
        };
        let expanded;
        let data = if markers[0].is_some() {
            expanded = clock.expander(markers)(data);
            &expanded[..]
        } else {
            data
        };
        let value = sequence.as_ref().map_or_else(
            || data.to_vec(),
            |rule| variable_fields::serialize(data, rule, index),
        );
        values.insert(number, value);
    }
    values
}

/// v1.7.x method form of [`resolve_elements`]. The inherent impl lives in
/// the parser module (methods may be defined anywhere in the defining
/// crate) so `elements` stays free of parser references; the body is a
/// thin delegate — extend the free function, not this.
impl RecalledFormat {
    pub fn resolve_elements(&self) -> Result<Vec<LabelElement>, String> {
        resolve_elements(self)
    }
}

pub(super) fn resolve_field(
    f: &RecalledField,
    decoding: TextDecoding,
    omitted_pdf417: impl FnOnce(&'static str),
) -> Result<Option<LabelElement>, String> {
    let field = &f.stored.field;
    let original;
    let text = if let (Some(_), Some(bytes)) = (&field.character_map, &f.data_bytes) {
        original = bytes.iter().map(|&b| char::from(b)).collect::<String>();
        &original
    } else {
        &f.data
    };

    if field.element.is_none() && text.is_empty() {
        return Ok(None);
    }

    match field.element.as_deref() {
        Some(LabelElement::MaxicodeConfig(mc)) => {
            Ok(Some(LabelElement::Maxicode(MaxicodeWithData {
                appearance: MaxicodeAppearance::Hexagonal,
                reverse_print: field.reverse_print.clone(),
                code: mc.clone(),
                position: field.position.clone(),
                data: maxicode_data(f, mc.mode, text),
            })))
        }
        Some(LabelElement::BarcodePdf417Config(bc)) => {
            let payload = super::barcode_commands::pdf417_field(
                f.data_bytes.as_deref().unwrap_or(text.as_bytes()),
            );
            // A ZPL field with impossible dimensions is omitted. Other
            // frontends may treat explicit rows as a minimum instead.
            let dimensions = crate::barcodes::pdf417_encoding::dimensions(&payload, bc);
            use crate::barcodes::pdf417_encoding::SymbolError;
            let reason = match dimensions {
                Ok((cols, rows))
                    if (bc.columns == 0 || bc.columns == cols)
                        && (bc.rows == 0 || bc.rows == rows) =>
                {
                    None
                }
                Ok(_) | Err(SymbolError::Capacity(_)) => Some("barcode.capacity"),
                Err(SymbolError::Empty) => Some("barcode.invalid"),
            };
            if let Some(reason) = reason {
                omitted_pdf417(reason);
                return Ok(None);
            }
            Ok(Some(LabelElement::BarcodePdf417(
                BarcodePdf417WithData::from_bytes(
                    bc.clone(),
                    field.position.clone(),
                    field.reverse_print.clone(),
                    payload,
                ),
            )))
        }
        Some(LabelElement::Barcode128Config(bc)) => {
            Ok(Some(LabelElement::Barcode128(Barcode128WithData {
                caption_style: if bc.mode == BarcodeMode::Ean {
                    CaptionStyle::FitWidth
                } else {
                    CaptionStyle::SixModule
                },
                codewords: None,
                reverse_print: field.reverse_print.clone(),
                barcode: bc.clone(),
                width: field.width,
                position: field.position.clone(),
                line_alignment: FieldAlignment::Center,
                data: super::barcode_commands::code128_field(bc, text),
            })))
        }
        Some(LabelElement::BarcodeEan13Config(bc)) => {
            Ok(Some(LabelElement::BarcodeEan13(BarcodeEan13WithData {
                guards: RETAIL_GUARDS,
                reverse_print: field.reverse_print.clone(),
                barcode: bc.clone(),
                width: field.width,
                position: field.position.clone(),
                data: super::barcode_commands::retail_digits(text, 12),
            })))
        }
        Some(LabelElement::BarcodeEan8Config(bc)) => {
            Ok(Some(LabelElement::BarcodeEan8(BarcodeEan8WithData {
                guards: RETAIL_GUARDS,
                reverse_print: field.reverse_print.clone(),
                barcode: bc.clone(),
                width: field.width,
                position: field.position.clone(),
                data: super::barcode_commands::retail_digits(text, 7),
            })))
        }
        Some(LabelElement::BarcodeUcaConfig(bc)) => {
            Ok(Some(LabelElement::BarcodeUca(BarcodeUcaWithData {
                guards: RETAIL_GUARDS,
                reverse_print: field.reverse_print.clone(),
                barcode: bc.clone(),
                width: field.width,
                position: field.position.clone(),
                data: super::barcode_commands::retail_digits(text, 11),
            })))
        }
        Some(LabelElement::Barcode2of5Config(bc)) => {
            Ok(Some(LabelElement::Barcode2of5(Barcode2of5WithData {
                caption_style: CaptionStyle::SixModule,
                check_handling: Default::default(),
                reverse_print: field.reverse_print.clone(),
                barcode: bc.clone(),
                width: field.width,
                width_ratio: super::barcode_commands::wide_ratio(field.width, field.width_ratio),
                position: field.position.clone(),
                line_alignment: FieldAlignment::Center,
                data: text.clone(),
            })))
        }
        Some(LabelElement::BarcodeSymbolConfig(symbol)) => Ok(Some(LabelElement::BarcodeSymbol(
            crate::elements::barcode_symbol::BarcodeSymbolWithData {
                symbol: symbol.clone(),
                data: super::barcode_commands::field_bytes(
                    &symbol.kind,
                    f.data_bytes.as_deref().unwrap_or(text.as_bytes()),
                )?,
                position: field.position.clone(),
                reverse_print: field.reverse_print.clone(),
            },
        ))),
        Some(LabelElement::Barcode39Config(bc)) => {
            Ok(Some(LabelElement::Barcode39(Barcode39WithData {
                caption_style: CaptionStyle::SixModule,
                reverse_print: field.reverse_print.clone(),
                barcode: bc.clone(),
                width: field.width,
                width_ratio: super::barcode_commands::wide_ratio(field.width, field.width_ratio),
                position: field.position.clone(),
                line_alignment: FieldAlignment::Center,
                data: super::barcode_commands::code39_field(text)?,
            })))
        }
        Some(LabelElement::BarcodeAztecConfig(bc)) => Ok(Some(bc.clone().with_bytes(
            f.data_bytes.as_deref().unwrap_or(text.as_bytes()).to_vec(),
            field.position.clone(),
            field.reverse_print.clone(),
        ))),
        Some(LabelElement::BarcodeDatamatrixConfig(bc)) => Ok(Some(
            LabelElement::BarcodeDatamatrix(BarcodeDatamatrixWithData {
                reverse_print: field.reverse_print.clone(),
                barcode: bc.clone(),
                position: field.position.clone(),
                data: text.clone(),
                data_bytes: f.data_bytes.clone(),
            }),
        )),
        Some(LabelElement::BarcodeQrConfig(bc)) => {
            let mut barcode = bc.clone();
            let (data, error_correction) = super::qr_payload::field_data(
                &mut barcode.encoding,
                text,
                f.data_bytes.as_deref(),
                field.current_charset,
            )?;
            Ok(Some(LabelElement::BarcodeQr(BarcodeQrWithData {
                reverse_print: field.reverse_print.clone(),
                barcode,
                height: field.height,
                position: field.position.clone(),
                data,
                error_correction,
            })))
        }
        Some(LabelElement::BarcodeUcpeConfig(bc)) => {
            Ok(Some(LabelElement::BarcodeUcpe(BarcodeUcpeWithData {
                reverse_print: field.reverse_print.clone(),
                barcode: bc.clone(),
                width: field.width,
                position: field.position.clone(),
                data: super::barcode_commands::upce_digits(text),
            })))
        }
        Some(LabelElement::GraphicSymbolConfig(gs)) => {
            to_graphic_symbol_text_field(text, field, gs)
        }
        Some(LabelElement::FieldBlockConfig(fb)) => to_text_field(text, f, Some(fb), decoding),
        _ => to_text_field(text, f, None, decoding),
    }
}

fn to_graphic_symbol_text_field(
    text: &str,
    field: &FieldInfo,
    gs: &GraphicSymbol,
) -> Result<Option<LabelElement>, String> {
    let gs_text = to_gs_text(text);
    if gs_text.is_empty() {
        return Ok(None);
    }

    let (face, advance_mult, dedot_zero) = super::zebra_fonts::resolve_designator("GS");
    let source_font = FontInfo {
        name: "GS".to_string(),
        resources: None,
        face,
        advance_mult,
        dedot_zero,
        width: gs.width,
        height: gs.height,
        orientation: gs.orientation,
    };
    let font = super::zebra_fonts::with_adjusted_sizes(&source_font);
    let flow = resolve_text_flow(field.text_flow, &source_font, &font);

    Ok(Some(LabelElement::Text(TextField {
        font,
        position: field.position.clone(),
        alignment: field.alignment,
        text: gs_text,
        flow,
        reverse_print: field.reverse_print.clone(),
        block: None,
    })))
}

fn maxicode_data(field: &RecalledField, mode: i32, text: &str) -> String {
    let bytes = field.data_bytes.as_deref();
    let charset = field.stored.field.current_charset;
    // In single-byte character sets every source octet is encodable, including
    // byte sequences that would combine or become U+FFFD if decoded as UTF-8.
    let text = match (charset, bytes) {
        (0..=13 | 27, Some(raw)) => return raw.iter().copied().map(char::from).collect(),
        (28, raw) if matches!(mode, 2..=4) => {
            String::from_utf8_lossy(raw.unwrap_or(field.data.as_bytes()))
        }
        _ => return text.to_owned(),
    };
    // The structured primary must still pass postal, country and service validation.
    // For the message, the UTF-8 printer path skips characters outside Latin-1.
    let message_start = if matches!(mode, 2 | 3) {
        text.find("[)>").unwrap_or(text.len())
    } else {
        0
    };
    let (primary, message) = text.split_at(message_start);
    let mut data = String::with_capacity(text.len());
    data.push_str(primary);
    data.extend(message.chars().filter(|&ch| u8::try_from(ch).is_ok()));
    data
}

fn to_gs_text(text: &str) -> String {
    let mut res = String::new();
    for c in text.chars() {
        if c == ' ' {
            res.push(c);
            continue;
        }
        if ('A'..='E').contains(&c) {
            res.push(c);
        }
        break;
    }
    res
}

/// Field-block controls apply to the resolved characters of a text field.
/// In particular, a doubled backslash takes precedence over a hard break.
fn field_block_data(data: &str) -> String {
    let mut out = String::with_capacity(data.len());
    let mut chars = data.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(match chars.next() {
                Some('&') => '\n',
                Some(c) => c,
                None => '\\',
            }),
            '\r' | '\n' => (),
            _ => out.push(c),
        }
    }
    out
}

/// Bounded blocks use angle-bracket escapes and physical line endings.
/// Keep an unmatched '<' literal so malformed data cannot hide a suffix.
fn text_block_data(data: &str) -> String {
    let clean = data
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{ad}', "")
        .replace('\t', "      ");
    let mut out = String::with_capacity(clean.len());
    let mut rest = clean.as_str();
    while let Some((plain, suffix)) = rest.split_once('<') {
        out.push_str(plain);
        let Some((code, tail)) = suffix.split_once('>') else {
            out.push('<');
            rest = suffix;
            break;
        };
        if code.trim_end() == "<" {
            out.push('<');
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// Automatic origin justification is distinct from bidirectional shaping.
/// The reference anchors an entirely RTL field to the right. Internal
/// separators and combining marks stay with it. Mixed text, numeric prices,
/// and neutral padding at an outer edge use the left origin.
fn automatic_alignment(value: &str) -> FieldAlignment {
    use unicode_bidi::{bidi_class, BidiClass::*};
    let mut leading = true;
    let mut rtl = false;
    for c in value.chars() {
        match bidi_class(c) {
            R | AL => rtl = true,
            L | EN | AN => return FieldAlignment::Left,
            _ if leading => return FieldAlignment::Left,
            NSM => (),
            _ => rtl = false,
        }
        leading = false;
    }
    if rtl {
        FieldAlignment::Right
    } else {
        FieldAlignment::Left
    }
}

fn to_text_field(
    text: &str,
    source: &RecalledField,
    fb: Option<&FieldBlock>,
    decoding: TextDecoding,
) -> Result<Option<LabelElement>, String> {
    let field = &source.stored.field;
    // Validate the entire field after hex escapes and substitutions, before
    // any lossy conversion can turn malformed input into plausible UTF-8.
    let (text, charset) = if decoding == TextDecoding::PreferUtf8 {
        match std::str::from_utf8(source.data_bytes.as_deref().unwrap_or(text.as_bytes())) {
            Ok(s) => (s, 28),
            Err(_) => (text, field.current_charset),
        }
    } else {
        (text, field.current_charset)
    };
    let input = charsets::field_input(text, source.data_bytes.as_deref(), charset);
    let text = input.as_ref();
    // Decode block controls before national character substitutions
    // turn e.g. the escape prefix into a currency sign.
    let block_data = fb
        .filter(|b| b.max_height.is_none())
        .map(|_| field_block_data(text));
    let text = block_data.as_deref().unwrap_or(text);
    let mapped: String;
    let text = if let Some(map) = &field.character_map {
        mapped = text
            .chars()
            .map(|c| u8::try_from(c).map_or(c, |b| char::from(map[b as usize])))
            .collect();
        &mapped
    } else {
        text
    };
    let unicode_text = charsets::to_unicode_text(text, charset)
        .map_err(|e| format!("failed to convert to unicode text: {}", e))?;
    let font = super::zebra_fonts::with_adjusted_sizes(&field.font);
    let mut block = fb.cloned();
    let mut flow = resolve_text_flow(field.text_flow, &field.font, &font);
    super::zebra_fonts::apply_cell_metrics(
        &font,
        block.as_ref().is_some_and(|b| b.overwrite_last_line),
        &mut flow,
    );
    let mut unicode_text = unicode_text;
    if let Some(block) = block.as_mut().filter(|b| b.max_height.is_some()) {
        let height = block.max_height.unwrap_or(1);
        // Line advance follows the resolved matrix and its magnification.
        // Keep fractional leading until layout, including for partial rows.
        let pitch = super::zebra_fonts::bounded_line_advance(&font);
        // The text box controls reading direction. A preceding field
        // parameter still supplies letter spacing, but applying its reverse
        // or vertical pen would send ink outside the local clipping box.
        flow.direction = TextDirection::Horizontal;
        flow.origin_width = 0.;
        flow.line_height = Some(pitch);
        block.max_lines = (f64::from(height) / pitch).ceil().max(1.0) as i32;
        unicode_text = text_block_data(&unicode_text);
    } else if block.is_some() {
        unicode_text = unicode_text.replace('\u{ad}', "-");
    }
    let alignment = match field.alignment {
        FieldAlignment::Auto if block.as_ref().is_some_and(|b| b.max_height.is_none()) => {
            FieldAlignment::Left
        }
        FieldAlignment::Auto => automatic_alignment(&unicode_text),
        other => other,
    };
    if let Some(b) = block.as_mut().filter(|b| b.max_height.is_some()) {
        use crate::elements::text_alignment::TextAlignment;
        b.alignment = match alignment {
            FieldAlignment::Right => TextAlignment::Right,
            FieldAlignment::Center => TextAlignment::Center,
            _ => TextAlignment::Left,
        };
    }
    let mut position = field.position.clone();
    position.right_anchored = alignment == FieldAlignment::Right;
    Ok(Some(LabelElement::Text(TextField {
        font,
        position,
        alignment,
        text: unicode_text,
        flow,
        block,
        reverse_print: field.reverse_print.clone(),
    })))
}

fn resolve_text_flow(mut flow: TextFlow, source_font: &FontInfo, font: &FontInfo) -> TextFlow {
    // Labelary drops excessive spacing instead of clamping it. Resolve this
    // after the final font selection, so command order and stored fields use
    // the same limit. An omitted width uses the font's derived cell width.
    let width = if source_font.width > 0.0 {
        source_font.width
    } else {
        font.width
    };
    let limit_height = super::zebra_fonts::spacing_limit_height(source_font, font);
    if flow.character_spacing as f64 > 10.0 * limit_height {
        flow.character_spacing = 0;
    }
    flow.wrap_spacing = flow.character_spacing as f64 * 10.0 / width.max(1.0);
    flow.origin_width = if matches!(
        flow.direction,
        TextDirection::Reverse | TextDirection::Vertical
    ) {
        if source_font.name == "0" {
            0.75 * font.width
        } else {
            font.width
        }
    } else {
        0.0
    };
    flow
}

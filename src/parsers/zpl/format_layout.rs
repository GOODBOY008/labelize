//! Ordered placement operations in downloaded formats. Coordinate values
//! are evaluated with the caller's units, defaults and active print buffer.
//! Payloads, object downloads and numbering are handled once by the parser.

use super::{
    charsets::TextDecoding,
    measurement_unit::MeasurementUnit,
    parser::ZplParser,
    stored_formats::{Assignments, ImplicitFields},
    virtual_printer::VirtualPrinter,
};
use crate::elements::{
    barcode_info::BarcodeDimensions,
    field_alignment::FieldAlignment,
    field_orientation::FieldOrientation,
    font::{FontInfo, TextProperties},
    label_element::LabelElement,
    label_position::LabelPosition,
};
use std::sync::Arc;

/// A media setting can be supplied twice, before and after the print
/// buffer opens. Replaying a nested format preserves that boundary.
#[derive(Default, Clone, Copy)]
pub(super) struct MediaAxis {
    pub selected: Option<i32>,
    pub locked: bool,
    later: Option<i32>,
}

impl MediaAxis {
    pub fn set(&mut self, value: i32) {
        if self.locked {
            self.later = Some(value);
        } else {
            self.selected = Some(value);
        }
    }

    /// Return this page's size and advance the persistent setting. A
    /// declaration on an empty format still belongs to the next print.
    fn finish(&mut self, default: &mut i32, printed: bool) -> i32 {
        let value = self.selected.unwrap_or(*default);
        *default = self.later.unwrap_or(value);
        self.selected = self.later.take().or(self.selected.filter(|_| !printed));
        self.locked = false;
        value
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Media {
    pub width: MediaAxis,
    pub length: MediaAxis,
}

impl Media {
    pub fn finish(p: &mut VirtualPrinter, printed: bool) -> (i32, i32) {
        let media = &mut p.media;
        (
            media.width.finish(&mut p.print_width, printed),
            media.length.finish(&mut p.label_length, printed),
        )
    }
}

/// Save only the defaults changed by placement commands. The object banks
/// and field data can contain large bitmaps and should never be cloned here.
pub(super) struct Defaults {
    home: LabelPosition,
    shift: i32,
    top: i32,
    units: MeasurementUnit,
    dpi: f64,
    inverted: bool,
    reverse: bool,
    orientation: FieldOrientation,
    alignment: FieldAlignment,
    configured: bool,
    font: FontInfo,
    last_font: FontInfo,
    charset: i32,
    character_map: Option<Arc<[u8; 256]>>,
    decoding: TextDecoding,
    text_properties: Option<TextProperties>,
    bars: BarcodeDimensions,
    bar_height: bool,
    media: Media,
}

impl Defaults {
    pub fn save(parser: &mut ZplParser) -> Self {
        let p = &mut parser.printer;
        // Only commands after the download name belong to the format.
        p.format_mirrored = None;
        Self {
            home: p.label_home_position.clone(),
            shift: p.label_shift,
            top: p.label_top,
            units: p.measurement_unit,
            dpi: p.dpi_conversion,
            inverted: p.label_inverted,
            reverse: p.label_reverse,
            orientation: p.default_orientation,
            alignment: p.default_alignment,
            configured: p.alignment_configured,
            font: p.default_font.clone(),
            last_font: p.last_field_font.clone(),
            charset: p.current_charset,
            character_map: p.character_map.clone(),
            decoding: parser.decoding,
            text_properties: p.fonts.properties.clone(),
            bars: p.default_barcode_dimensions.clone(),
            bar_height: p.barcode_height_explicit,
            media: std::mem::take(&mut p.media),
        }
    }

    pub fn restore(self, parser: &mut ZplParser) {
        let p = &mut parser.printer;
        parser.decoding = self.decoding;
        p.current_charset = self.charset;
        p.character_map = self.character_map;
        p.label_home_position = self.home;
        p.label_shift = self.shift;
        p.label_top = self.top;
        p.measurement_unit = self.units;
        p.dpi_conversion = self.dpi;
        p.label_inverted = self.inverted;
        p.label_reverse = self.reverse;
        p.default_orientation = self.orientation;
        p.default_alignment = self.alignment;
        p.alignment_configured = self.configured;
        p.default_font = self.font;
        p.last_field_font = self.last_font;
        p.fonts.properties = self.text_properties;
        p.default_barcode_dimensions = self.bars;
        p.barcode_height_explicit = self.bar_height;
        p.media = self.media;
    }
}

// The same bitmap can come from ^GF, ^XG, ^IM or ^IL. Preserve the
// command's placement rules even when the resulting elements look alike.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum FieldSource {
    Positioned,
    InlineGraphic,
    ImageLoad,
    // An ^FM exclusion still has a numbered slot in command-order mode.
    Excluded,
}

impl FieldSource {
    pub fn from_command(upper: &[u8]) -> Self {
        match upper.get(..3) {
            Some(b"^GF") => Self::InlineGraphic,
            Some(b"^IL") => Self::ImageLoad,
            _ => Self::Positioned,
        }
    }
}

#[derive(Clone)]
enum Step {
    Command {
        text: Arc<str>,
        delimiter: u8,
        deferred: bool,
    },
    Field(FieldSource),
    ReverseLast,
    Excluded(i32),
    Separator {
        printed: bool,
    },
}

#[derive(Default)]
pub(super) struct FormatLayout {
    steps: Vec<Step>,
    pub defaults: Assignments,
}

impl FormatLayout {
    /// Settings affecting the print run only execute at recall. Placement
    /// commands also run during download to build the stored field slots.
    pub fn command(&mut self, name: &[u8], text: &str, delimiter: u8) -> bool {
        let deferred = matches!(
            name.get(..3),
            Some(b"^PQ" | b"^ST" | b"^SO" | b"^SL" | b"^MC")
        );
        if deferred
            || matches!(
                name.get(..3),
                Some(
                    b"^LH"
                    | b"^LS"
                    | b"^LT"
                    | b"^FW"
                    | b"^PO"
                    | b"^LL"
                    | b"^PW"
                    | b"^MU"
                    | b"^LR"
                    | b"^CF"
                    | b"^CI"
                    // Rebind shaping and bidi settings with the font at
                    // each field, including resets inside nested formats.
                    | b"^PA"
                    | b"^FO"
                    | b"^FM"
                    | b"^FT"
                    | b"^FB"
                    | b"^TB"
                    | b"^FR"
                    | b"^FP"
                    | b"^GS"
                    | b"^GB"
                    | b"^GC"
                    | b"^GD"
                    | b"^GE"
                    | [b'^', b'A' | b'B', _]
                )
            )
        {
            self.steps.push(Step::Command {
                text: text.into(),
                delimiter,
                deferred,
            });
        }
        deferred
    }

    pub fn field(&mut self, source: FieldSource) {
        self.steps.push(Step::Field(source));
    }

    pub fn excluded(&mut self, number: i32) {
        self.steps.push(Step::Excluded(number));
    }

    pub fn reverse_last(&mut self) {
        self.steps.push(Step::ReverseLast);
    }

    pub fn separator(&mut self, printed: bool) {
        self.steps.push(Step::Separator { printed });
    }

    pub fn include(&mut self, nested: &Self) -> Result<(), String> {
        // Flatten recalled layouts while compiling, avoiding a recursive
        // interpreter. Bound repeated expansion even for settings-only jobs.
        if self.steps.len().saturating_add(nested.steps.len()) > 1_000_000 {
            return Err("Nested format exceeds the layout command limit".into());
        }
        self.steps.extend(nested.steps.iter().cloned());
        Ok(())
    }

    pub fn recall(
        &self,
        parser: &mut ZplParser,
        format: &mut crate::elements::stored_format::RecalledFormat,
        implicit: &mut ImplicitFields,
        excluded: &mut Vec<usize>,
        offset: usize,
    ) -> Result<(), String> {
        let elements = &mut format.elements;
        let mut slot = 0usize;
        let mut shape = None;
        for step in &self.steps {
            match step {
                Step::Command {
                    text,
                    delimiter,
                    deferred,
                } => {
                    if !deferred || parser.printer.next_download_format_name.is_empty() {
                        shape = parser.layout_command(text, *delimiter)?;
                    }
                }
                Step::Separator { printed } => {
                    let p = &mut parser.printer;
                    p.reset_field_state();
                    if *printed {
                        p.media.width.locked = true;
                        p.media.length.locked = true;
                    }
                }
                Step::Excluded(number) => {
                    // Consume data bound to a deliberately excluded slot.
                    // Otherwise ^FN would append it as ordinary text.
                    format.field_refs.entry(*number).or_default();
                }
                Step::ReverseLast => {
                    if let Some(el) = slot.checked_sub(1).and_then(|i| elements.get_mut(i)) {
                        el.set_reverse_print(parser.printer.get_reverse_print().value);
                    }
                }
                Step::Field(source) => {
                    if *source == FieldSource::Excluded {
                        excluded.push(offset + slot);
                    }
                    let el = elements
                        .get_mut(slot)
                        .ok_or("Stored format field is missing")?;
                    slot += 1;
                    let p = &mut parser.printer;
                    if let Some(new_shape) = shape.take() {
                        *el = new_shape;
                    } else if let LabelElement::RecalledField(f) = el {
                        // The bytes are stored verbatim. Select their charset
                        // in command order with the caller's initial settings.
                        let field = &mut f.stored.field;
                        let layout = p.get_field_info();
                        if parser.decoding == TextDecoding::PreferUtf8
                            && matches!(
                                layout.element.as_deref(),
                                None | Some(LabelElement::FieldBlockConfig(_))
                            )
                        {
                            implicit.insert(offset + slot - 1);
                        }
                        field.current_charset = layout.current_charset;
                        field.character_map = layout.character_map;
                        field.position = layout.position;
                        field.alignment = layout.alignment;
                        field.reverse_print = layout.reverse_print;
                        field.width = layout.width;
                        field.width_ratio = layout.width_ratio;
                        field.height = layout.height;
                        field.font = layout.font;
                        field.element = layout.element;
                        field.text_flow = layout.text_flow;
                    } else if *source != FieldSource::ImageLoad
                        && let Some(position) = el.position_mut()
                    {
                        *position = p.field_position();
                        el.set_reverse_print(p.get_reverse_print().value);
                    }
                    p.last_inline = *source == FieldSource::InlineGraphic;
                }
            }
        }
        Ok(())
    }
}

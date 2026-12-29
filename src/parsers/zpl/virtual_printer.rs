use std::collections::HashMap;

use super::measurement_unit::MeasurementUnit;
use crate::elements::barcode_info::BarcodeDimensions;
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_info::FieldInfo;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::font::FontInfo;
use crate::elements::label_element::LabelElement;
use crate::elements::label_position::{LabelPosition, PositionReference};
use crate::elements::raster_label::RasterLabel;
use crate::elements::reverse_print::ReversePrint;
use crate::elements::stored_format::StoredFormat;
use crate::elements::stored_graphics::StoredGraphics;
use crate::elements::text_flow::TextFlow;

/// First position of a ^FM list for a single PDF417 or MicroPDF417
/// symbol. An excluded position must not fall back to the label home.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PdfOrigin {
    At(i32, i32),
    Excluded,
}

pub struct VirtualPrinter {
    pub(super) fonts: super::objects::Fonts,
    pub stored_graphics: HashMap<String, StoredGraphics>,
    pub saved_images: HashMap<String, RasterLabel>,
    pub stored_formats: HashMap<String, StoredFormat>,
    pub label_home_position: LabelPosition,
    pub(super) media: super::format_layout::Media,
    pub(super) last_inline: bool,
    pub(super) pdf_origin: Option<PdfOrigin>,
    pub next_element_position: LabelPosition,
    pub default_font: FontInfo,
    pub last_field_font: FontInfo,
    pub default_orientation: FieldOrientation,
    pub default_alignment: FieldAlignment,
    pub(super) alignment_configured: bool,
    pub next_element_alignment: Option<FieldAlignment>,
    pub next_element_field_element: Option<Box<LabelElement>>,
    pub next_element_field_data: String,
    pub next_element_field_bytes: Option<Vec<u8>>,
    pub next_element_field_number: i32,
    pub next_font: Option<FontInfo>,
    pub next_download_format_name: String,
    pub next_hex_escape_char: u8,
    pub next_element_field_reverse: bool,
    pub next_text_flow: TextFlow,
    pub label_reverse: bool,
    pub default_barcode_dimensions: BarcodeDimensions,
    pub barcode_height_explicit: bool,
    pub current_charset: i32,
    pub(crate) character_map: Option<std::sync::Arc<[u8; 256]>>,
    pub(crate) sequence: Option<crate::elements::field_info::FieldSequence>,
    pub(crate) reference_delimiter: Option<char>,
    pub(super) pending_reference: Option<char>,
    pub(crate) variable: bool,
    pub(crate) clock_indicators: [Option<char>; 3],
    pub(super) clock: super::field_clock::FieldClock,
    pub(crate) keep_bitmap: bool,
    pub(crate) retained_image: Option<RasterLabel>,
    pub(crate) format_saves: HashMap<String, Vec<(String, bool)>>,
    pub print_width: i32,
    pub label_inverted: bool,
    /// `^PM` is printer state: it survives ^XA/^XZ until explicitly changed.
    pub label_mirrored: bool,
    /// Explicit ^PM in this format, retained for replay by ^XF. None means
    /// inherit the printer's setting at recall time, not at definition time.
    pub format_mirrored: Option<bool>,
    /// Printer resolution; must match the resolution the label is rendered at, since
    /// `^MU I`/`^MU M` need it to turn physical units into dots.
    pub dpmm: i32,
    /// Unit of measurement selected by `^MU` (parameter a).
    pub measurement_unit: MeasurementUnit,
    /// dpi conversion factor from `^MU`'s b (format base) and c (desired) parameters.
    pub dpi_conversion: f64,
    /// Label top offset from `^LT` (dots). Applied to every element position when a
    /// label is emitted, and it persists across formats like `^LH` (Labelary behavior).
    /// Zebra/Labelary cap the magnitude at 120 dots; larger values are ignored.
    pub label_top: i32,
    /// Horizontal shift for subsequent fields. Positive shifts left, clamped at zero.
    pub label_shift: i32,
    /// Font identifier map from `^CW` (identifier char -> font name).
    pub font_map: HashMap<String, String>,
    /// The last explicit filename passed to ^A@, retained across fields.
    pub named_font: Option<String>,
    /// Images saved from the completed format; the last print flag wins.
    pub image_saves: Vec<(String, bool)>,
    /// Labels to print from `^PQ` (parameter a). Emitted as that many copies of the
    /// label, including all serial replicates.
    pub print_quantity: i32,
    /// Number of consecutive copies that share each serial value.
    pub print_copies: i32,
    /// Last explicit numeric serial command, retained for diagnostics.
    pub serial_number: String,
    /// Last explicit field-serialization command.
    pub serial_format: String,
    /// Label length from `^LL` (dots). Recorded only: the rendered canvas size
    /// comes from the draw options, so ^LL has no visible effect (verified against
    /// Labelary, which also keeps the requested label size).
    pub label_length: i32,
}

impl Default for VirtualPrinter {
    fn default() -> Self {
        VirtualPrinter {
            fonts: Default::default(),
            stored_graphics: HashMap::new(),
            saved_images: HashMap::new(),
            stored_formats: HashMap::new(),
            label_home_position: LabelPosition::default(),
            media: Default::default(),
            last_inline: false,
            pdf_origin: None,
            next_element_position: LabelPosition::default(),
            default_font: FontInfo {
                name: "A".to_string(),
                ..FontInfo::default()
            },
            last_field_font: FontInfo::default(),
            default_orientation: FieldOrientation::Normal,
            default_alignment: FieldAlignment::Left,
            alignment_configured: false,
            next_element_alignment: None,
            next_element_field_element: None,
            next_element_field_data: String::new(),
            next_element_field_bytes: None,
            next_element_field_number: -1,
            next_font: None,
            next_download_format_name: String::new(),
            next_hex_escape_char: 0,
            next_element_field_reverse: false,
            next_text_flow: TextFlow::default(),
            label_reverse: false,
            default_barcode_dimensions: BarcodeDimensions::default(),
            barcode_height_explicit: false,
            current_charset: 0,
            character_map: None,
            sequence: None,
            reference_delimiter: None,
            pending_reference: None,
            clock_indicators: [None; 3],
            clock: Default::default(),
            variable: false,
            keep_bitmap: false,
            retained_image: None,
            format_saves: HashMap::new(),
            print_width: 0,
            label_inverted: false,
            label_mirrored: false,
            format_mirrored: None,
            dpmm: 8,
            measurement_unit: MeasurementUnit::default(),
            dpi_conversion: 1.0,
            label_top: 0,
            label_shift: 0,
            font_map: HashMap::new(),
            named_font: None,
            image_saves: Vec::new(),
            print_quantity: 1,
            print_copies: 1,
            serial_number: String::new(),
            serial_format: String::new(),
            label_length: 0,
        }
    }
}

impl VirtualPrinter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_dpmm(dpmm: i32) -> Self {
        VirtualPrinter {
            dpmm: if dpmm > 0 { dpmm } else { 8 },
            ..Self::default()
        }
    }

    /// Default QR and Aztec cell size for 150, 200, 300 and 600 dpi printers.
    pub(super) fn matrix_magnification(&self) -> i32 {
        match self.dpmm {
            24.. => 6,
            12.. => 3,
            8.. => 2,
            _ => 1,
        }
    }

    /// Factor converting a `^MU`-relative measurement into printer dots. The b/c dpi
    /// conversion applies to dots only -- inches and millimeters are absolute sizes.
    pub fn unit_scale(&self) -> f64 {
        match self.measurement_unit {
            MeasurementUnit::Dots => self.dpi_conversion,
            other => other.dots_per_unit(self.dpmm as f64),
        }
    }

    pub fn set_default_orientation(&mut self, orientation: FieldOrientation) {
        self.default_orientation = orientation;
        self.default_font.orientation = orientation;
        if let Some(ref mut f) = self.next_font {
            f.orientation = orientation;
        }
    }

    pub fn get_next_font_or_default(&self) -> FontInfo {
        self.next_font
            .clone()
            .unwrap_or_else(|| self.default_font.clone())
    }

    pub fn get_next_element_alignment_or_default(&self) -> FieldAlignment {
        // An unconfigured text box defaults to script-dependent alignment.
        // An explicit left default and a missing default are distinct here.
        let bounded = matches!(self.next_element_field_element.as_deref(),
            Some(LabelElement::FieldBlockConfig(block)) if block.max_height.is_some());
        self.next_element_alignment
            .unwrap_or(if bounded && !self.alignment_configured {
                FieldAlignment::Auto
            } else {
                self.default_alignment
            })
    }

    pub(super) fn active_pdf_origin(&self) -> Option<PdfOrigin> {
        use crate::elements::barcode_symbol::{BarcodeKind, BarcodeSymbol};
        match self.next_element_field_element.as_deref() {
            Some(
                LabelElement::BarcodePdf417Config(_)
                | LabelElement::BarcodeSymbolConfig(BarcodeSymbol {
                    kind: BarcodeKind::MicroPdf417 { .. },
                    ..
                }),
            ) => self.pdf_origin,
            _ => None,
        }
    }

    pub(super) fn field_position(&self) -> LabelPosition {
        // The home and horizontal shift in force when the field is
        // formatted apply even between an origin command and its data.
        let right_anchored = self.get_next_element_alignment_or_default() == FieldAlignment::Right;
        if let Some(PdfOrigin::At(x, y)) = self.active_pdf_origin() {
            return LabelPosition {
                x,
                y,
                right_anchored,
                reference: PositionReference::Page,
                ..Default::default()
            };
        }
        let mut position = self.next_element_position.add(&self.label_home_position);
        position.right_anchored = right_anchored;
        if !position.follows_x() {
            position.x = position.x.saturating_sub(self.label_shift).max(0);
        }
        position
    }

    pub fn get_reverse_print(&self) -> ReversePrint {
        ReversePrint {
            value: self.next_element_field_reverse || self.label_reverse,
        }
    }

    pub fn get_field_info(&self) -> FieldInfo {
        FieldInfo {
            reverse_print: self.get_reverse_print(),
            element: self.next_element_field_element.clone(),
            font: self.fonts.bind(self.get_next_font_or_default()),
            position: self.field_position(),
            alignment: self.get_next_element_alignment_or_default(),
            width: self.default_barcode_dimensions.module_width,
            width_ratio: self.default_barcode_dimensions.width_ratio,
            height: self.default_barcode_dimensions.height,
            current_charset: self.current_charset,
            character_map: self.character_map.clone(),
            sequence: self.sequence.clone(),
            reference_delimiter: self.reference_delimiter,
            clock_indicators: self.clock_indicators,
            variable: self.variable,
            text_flow: self.next_text_flow,
        }
    }

    pub fn reset_field_state(&mut self) {
        self.pdf_origin = None;
        self.next_element_position = LabelPosition::default();
        self.next_element_field_element = None;
        self.next_element_field_data = String::new();
        self.next_element_field_bytes = None;
        self.next_element_field_number = -1;
        self.sequence = None;
        self.reference_delimiter = None;
        self.clock_indicators = [None; 3];
        self.variable = false;
        self.next_element_alignment = None;
        // Save font used by the last field so ^GS can inherit it when no size specified
        self.last_field_font = self
            .next_font
            .clone()
            .unwrap_or_else(|| self.default_font.clone());
        self.next_font = None;
        self.next_element_field_reverse = false;
        self.next_text_flow = TextFlow::default();
        self.next_hex_escape_char = 0;
    }

    pub fn set_print_mirror(&mut self, mirrored: bool) {
        self.format_mirrored = Some(mirrored);
        // A downloaded format records the command without changing the printer.
        if self.next_download_format_name.is_empty() {
            self.label_mirrored = mirrored;
        }
    }

    pub fn reset_label_state(&mut self) {
        self.next_download_format_name = String::new();
        self.image_saves.clear();
        self.last_inline = false;
        self.format_mirrored = None;
        // ^PO and ^PM both persist across label formats.
        // ^PQ is scoped to the label format it appears in.
        self.print_quantity = 1;
        self.print_copies = 1;
    }
}

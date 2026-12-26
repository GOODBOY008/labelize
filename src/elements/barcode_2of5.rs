use super::field_alignment::FieldAlignment;
use super::field_orientation::FieldOrientation;
use super::label_position::LabelPosition;
use super::reverse_print::ReversePrint;

#[derive(Clone, Debug)]
pub struct Barcode2of5 {
    pub orientation: FieldOrientation,
    pub height: i32,
    pub line: bool,
    pub line_above: bool,
    pub check_digit: bool,
}

#[derive(Clone, Debug)]
pub struct Barcode2of5WithData {
    pub reverse_print: ReversePrint,
    pub barcode: Barcode2of5,
    pub width: i32,
    pub width_ratio: f64,
    pub position: LabelPosition,
    /// Alignment of the human-readable interpretation line relative
    /// to the barcode (ZPL/Labelary calibration centers it; TSC BARCODE
    /// exposes left/center/right).
    pub line_alignment: FieldAlignment,
    pub caption_style: super::barcode_symbol::CaptionStyle,
    pub check_handling: CheckDigitHandling,
    pub data: String,
}

/// How to handle the optional check digit when the symbology requests it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckDigitHandling {
    #[default]
    Append,
    Supplied,
    HideInCaption,
}

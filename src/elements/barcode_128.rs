use super::barcode_symbol::CaptionStyle;
use super::field_alignment::FieldAlignment;
use super::field_orientation::FieldOrientation;
use super::label_position::LabelPosition;
use super::reverse_print::ReversePrint;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BarcodeMode {
    #[default]
    No = 0,
    Ucc = 1,
    Automatic = 2,
    Ean = 3,
}

#[derive(Clone, Debug)]
pub struct Barcode128 {
    pub orientation: FieldOrientation,
    pub height: i32,
    pub line: bool,
    pub line_above: bool,
    pub check_digit: bool,
    pub mode: BarcodeMode,
}

#[derive(Clone, Debug)]
pub struct Barcode128WithData {
    pub reverse_print: ReversePrint,
    pub barcode: Barcode128,
    pub width: i32,
    pub position: LabelPosition,
    /// Alignment of the human-readable interpretation line relative
    /// to the barcode (ZPL/Labelary calibration centers it; TSC BARCODE
    /// exposes left/center/right).
    pub line_alignment: FieldAlignment,
    pub caption_style: CaptionStyle,
    /// Explicit start and data codewords, without Mod 103 or the stop pattern.
    /// When present, `data` provides the human-readable caption.
    pub codewords: Option<Vec<u8>>,
    pub data: String,
}

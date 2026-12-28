use super::field_orientation::FieldOrientation;
use super::label_position::LabelPosition;
use super::reverse_print::ReversePrint;

#[derive(Clone, Debug)]
pub struct BarcodeUca {
    pub orientation: FieldOrientation,
    pub height: i32,
    pub line: bool,
    pub line_above: bool,
    /// Include the check digit in the caption. The bars always encode it.
    pub check_digit: bool,
}

#[derive(Clone, Debug)]
pub struct BarcodeUcaWithData {
    pub reverse_print: ReversePrint,
    pub barcode: BarcodeUca,
    pub width: i32,
    pub guards: super::barcode_info::RetailGuards,
    pub position: LabelPosition,
    pub data: String,
}

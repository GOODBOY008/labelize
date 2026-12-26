use super::field_orientation::FieldOrientation;
use super::label_position::LabelPosition;
use super::reverse_print::ReversePrint;

#[derive(Clone, Debug)]
pub struct BarcodePdf417 {
    pub orientation: FieldOrientation,
    pub row_height: i32,
    pub security: i32,
    pub columns: i32,
    pub rows: i32,
    pub truncate: bool,
    /// Use byte compaction for the entire field, including ASCII runs.
    pub binary_compaction: bool,
    pub module_width: i32,
    pub by_height: i32,
}

#[derive(Clone, Debug)]
pub struct BarcodePdf417WithData {
    pub reverse_print: ReversePrint,
    pub barcode: BarcodePdf417,
    pub position: LabelPosition,
    pub data: String,
    /// Original payload if it cannot be represented by the UTF-8 text field.
    pub data_bytes: Option<Vec<u8>>,
}

impl BarcodePdf417WithData {
    pub fn from_bytes(
        barcode: BarcodePdf417,
        position: LabelPosition,
        reverse_print: ReversePrint,
        bytes: Vec<u8>,
    ) -> Self {
        let (data, data_bytes) = match String::from_utf8(bytes) {
            Ok(text) => (text, None),
            Err(error) => (
                String::from_utf8_lossy(error.as_bytes()).into_owned(),
                Some(error.into_bytes()),
            ),
        };
        Self {
            barcode,
            position,
            reverse_print,
            data,
            data_bytes,
        }
    }

    pub fn payload(&self) -> &[u8] {
        self.data_bytes.as_deref().unwrap_or(self.data.as_bytes())
    }
}

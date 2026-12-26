use super::field_orientation::FieldOrientation;
use super::label_position::LabelPosition;
use super::reverse_print::ReversePrint;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QrErrorCorrectionLevel {
    H,
    Q,
    M,
    L,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QrCharacterMode {
    Automatic,
    Binary,
    Numeric,
    Alphanumeric,
    Kanji,
}

/// A segment in an explicitly encoded Model 2 symbol. Binary bytes may
/// include NUL and non-UTF-8 data. Kanji bytes are double-byte Shift JIS.
#[derive(Clone, Debug)]
pub struct QrSegment {
    pub mode: QrCharacterMode,
    pub bytes: Vec<u8>,
}

/// Sequence information common to all segments of one structured symbol.
#[derive(Clone, Copy, Debug)]
pub struct QrStructuredAppend {
    /// One-based position, from 1 through `total`.
    pub position: u8,
    pub total: u8,
    pub parity: u8,
}

#[derive(Clone, Debug, Default)]
pub struct QrEncoding {
    /// None selects the lowest-penalty mask. Valid explicit indices are 0–7.
    pub mask: Option<u8>,
    /// Used only when field data does not provide its own level.
    pub default_level: Option<QrErrorCorrectionLevel>,
    /// Empty for ordinary text with automatic segmentation.
    pub segments: Vec<QrSegment>,
    pub structured_append: Option<QrStructuredAppend>,
}

#[derive(Clone, Debug)]
pub struct BarcodeQr {
    pub magnification: i32,
    /// Clockwise rotation of the symbol within its square field.
    pub orientation: FieldOrientation,
    pub encoding: QrEncoding,
}

impl BarcodeQr {
    pub fn new(magnification: i32, orientation: FieldOrientation) -> Self {
        Self {
            magnification,
            orientation,
            encoding: QrEncoding::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct BarcodeQrWithData {
    pub reverse_print: ReversePrint,
    pub barcode: BarcodeQr,
    /// Gap in dots between the field anchor and the nearest symbol edge,
    /// excluding the transparent quiet zone.
    pub height: i32,
    pub position: LabelPosition,
    /// Payload text, without field prefixes. For explicitly encoded data
    /// the segments in `barcode.encoding` hold the authoritative bytes.
    pub data: String,
    /// Effective error-correction level resolved by the parser.
    pub error_correction: QrErrorCorrectionLevel,
}

impl BarcodeQrWithData {
    /// Encoder inputs for this element: `(payload, error correction, mode)`.
    ///
    /// Historically this parsed the ZPL `^FD` format prefix (error-correction
    /// char, optional binary length); that resolution now happens in the
    /// parser, and `data`/`error_correction` already hold the resolved
    /// values. The method remains for source compatibility and simply
    /// reports them. Multiple segments cannot be described by a single mode.
    #[deprecated(
        since = "1.8.0",
        note = "payload prefixes are resolved by the parser; use the `data` and `error_correction` fields"
    )]
    pub fn get_input_data(
        &self,
    ) -> Result<(String, QrErrorCorrectionLevel, QrCharacterMode), String> {
        Ok((
            self.data.clone(),
            self.error_correction,
            match self.barcode.encoding.segments.as_slice() {
                [segment] => segment.mode,
                _ => QrCharacterMode::Automatic,
            },
        ))
    }
}

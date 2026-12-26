use super::field_orientation::FieldOrientation;
use super::label_position::LabelPosition;
use super::reverse_print::ReversePrint;

#[derive(Clone, Debug)]
pub struct BarcodeAztec {
    pub orientation: FieldOrientation,
    pub magnification: i32,
    pub size: i32,
}

#[derive(Clone, Debug)]
pub struct BarcodeAztecWithData {
    pub reverse_print: ReversePrint,
    pub barcode: BarcodeAztec,
    pub position: LabelPosition,
    pub data: String,
}

impl BarcodeAztec {
    /// Preserve arbitrary printer bytes without routing them through a text
    /// code page. ASCII fields keep the existing typed element and empty core.
    pub(crate) fn with_bytes(
        self,
        data: Vec<u8>,
        position: LabelPosition,
        reverse_print: ReversePrint,
    ) -> super::LabelElement {
        use super::barcode_symbol::{BarcodeKind, BarcodeSymbol, BarcodeSymbolWithData};
        use super::LabelElement;
        if data.is_ascii() {
            return LabelElement::BarcodeAztec(BarcodeAztecWithData {
                reverse_print,
                barcode: self,
                position,
                data: String::from_utf8(data).expect("ASCII barcode"),
            });
        }
        let module = self.magnification.max(1) as u32;
        LabelElement::BarcodeSymbol(BarcodeSymbolWithData {
            symbol: BarcodeSymbol {
                kind: BarcodeKind::Aztec {
                    size: self.size,
                    inverted: false,
                },
                module,
                height: module,
                orientation: self.orientation,
                ratio: 1.0,
                caption: false,
                caption_above: false,
                caption_alignment: crate::elements::field_alignment::FieldAlignment::Center,
                caption_checks: false,
            },
            position,
            reverse_print,
            data,
        })
    }
}

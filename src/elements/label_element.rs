use super::barcode_128::{Barcode128, Barcode128WithData};
use super::barcode_2of5::{Barcode2of5, Barcode2of5WithData};
use super::barcode_39::{Barcode39, Barcode39WithData};
use super::barcode_aztec::{BarcodeAztec, BarcodeAztecWithData};
use super::barcode_datamatrix::{BarcodeDatamatrix, BarcodeDatamatrixWithData};
use super::barcode_ean13::{BarcodeEan13, BarcodeEan13WithData};
use super::barcode_ean8::{BarcodeEan8, BarcodeEan8WithData};
use super::barcode_pdf417::{BarcodePdf417, BarcodePdf417WithData};
use super::barcode_qr::{BarcodeQr, BarcodeQrWithData};
use super::barcode_upca::{BarcodeUca, BarcodeUcaWithData};
use super::barcode_upce::{BarcodeUcpe, BarcodeUcpeWithData};
use super::field_block::FieldBlock;
use super::graphic_box::GraphicBox;
use super::graphic_circle::GraphicCircle;
use super::graphic_diagonal_line::GraphicDiagonalLine;
use super::graphic_ellipse::GraphicEllipse;
use super::graphic_field::GraphicField;
use super::graphic_symbol::GraphicSymbol;
use super::invert_region::InvertRegion;
use super::label_position::LabelPosition;
use super::maxicode::{Maxicode, MaxicodeWithData};
use super::raster_label::RasterLabel;
use super::stored_format::{RecalledField, RecalledFieldData, RecalledFormat, StoredField};
use super::text_field::TextField;

/// All drawable label elements and intermediate parser constructs
#[derive(Clone, Debug)]
pub enum LabelElement {
    // Drawable elements
    Text(TextField),
    GraphicBox(GraphicBox),
    GraphicCircle(GraphicCircle),
    GraphicEllipse(GraphicEllipse),
    DiagonalLine(GraphicDiagonalLine),
    InvertRegion(InvertRegion),
    GraphicField(GraphicField),
    RasterLabel(RasterLabel),
    Barcode128(Barcode128WithData),
    BarcodeEan13(BarcodeEan13WithData),
    BarcodeEan8(BarcodeEan8WithData),
    BarcodeUca(BarcodeUcaWithData),
    Barcode2of5(Barcode2of5WithData),
    Barcode39(Barcode39WithData),
    BarcodeSymbol(super::barcode_symbol::BarcodeSymbolWithData),
    BarcodePdf417(BarcodePdf417WithData),
    BarcodeAztec(BarcodeAztecWithData),
    BarcodeDatamatrix(BarcodeDatamatrixWithData),
    BarcodeQr(BarcodeQrWithData),
    Maxicode(MaxicodeWithData),
    BarcodeUcpe(BarcodeUcpeWithData),

    // Config elements (set on printer state, not drawn directly)
    Barcode128Config(Barcode128),
    BarcodeEan13Config(BarcodeEan13),
    BarcodeEan8Config(BarcodeEan8),
    BarcodeUcaConfig(BarcodeUca),
    Barcode2of5Config(Barcode2of5),
    Barcode39Config(Barcode39),
    BarcodeSymbolConfig(super::barcode_symbol::BarcodeSymbol),
    BarcodePdf417Config(BarcodePdf417),
    BarcodeAztecConfig(BarcodeAztec),
    BarcodeDatamatrixConfig(BarcodeDatamatrix),
    BarcodeQrConfig(BarcodeQr),
    MaxicodeConfig(Maxicode),
    BarcodeUcpeConfig(BarcodeUcpe),
    GraphicSymbolConfig(GraphicSymbol),
    FieldBlockConfig(FieldBlock),

    // Template elements
    StoredField(StoredField),
    RecalledFieldData(RecalledFieldData),
    RecalledField(RecalledField),
    RecalledFormat(RecalledFormat),
}

// Each drawable has one anchor, including fields still awaiting data.
// Keep the read and write views in sync as new elements are added.
macro_rules! field_position {
    ($element:expr, $($mut:ident)?) => {
        match $element {
            Self::Text(t) => & $($mut)? t.position,
            Self::GraphicBox(g) => & $($mut)? g.position,
            Self::GraphicCircle(g) => & $($mut)? g.position,
            Self::GraphicEllipse(g) => & $($mut)? g.position,
            Self::DiagonalLine(g) => & $($mut)? g.position,
            Self::GraphicField(g) => & $($mut)? g.position,
            Self::RasterLabel(g) => & $($mut)? g.position,
            Self::InvertRegion(g) => & $($mut)? g.position,
            Self::Barcode128(b) => & $($mut)? b.position,
            Self::BarcodeEan13(b) => & $($mut)? b.position,
            Self::BarcodeEan8(b) => & $($mut)? b.position,
            Self::BarcodeUca(b) => & $($mut)? b.position,
            Self::BarcodeUcpe(b) => & $($mut)? b.position,
            Self::Barcode2of5(b) => & $($mut)? b.position,
            Self::Barcode39(b) => & $($mut)? b.position,
            Self::BarcodeSymbol(b) => & $($mut)? b.position,
            Self::BarcodePdf417(b) => & $($mut)? b.position,
            Self::BarcodeAztec(b) => & $($mut)? b.position,
            Self::BarcodeDatamatrix(b) => & $($mut)? b.position,
            Self::BarcodeQr(b) => & $($mut)? b.position,
            Self::Maxicode(b) => & $($mut)? b.position,
            Self::StoredField(s) => & $($mut)? s.field.position,
            Self::RecalledField(r) => & $($mut)? r.stored.field.position,
            _ => return None,
        }
    };
}

impl LabelElement {
    pub(crate) fn position(&self) -> Option<&LabelPosition> {
        Some(field_position!(self,))
    }

    pub(crate) fn position_mut(&mut self) -> Option<&mut LabelPosition> {
        Some(field_position!(self, mut))
    }

    pub(crate) fn set_reverse_print(&mut self, value: bool) {
        match self {
            LabelElement::Text(t) => t.reverse_print.value = value,
            LabelElement::GraphicBox(g) => g.reverse_print.value = value,
            LabelElement::GraphicCircle(g) => g.reverse_print.value = value,
            LabelElement::GraphicEllipse(g) => g.reverse_print.value = value,
            LabelElement::DiagonalLine(g) => g.reverse_print.value = value,
            LabelElement::InvertRegion(_) => {}
            LabelElement::GraphicField(g) => g.reverse_print.value = value,
            LabelElement::RasterLabel(g) => g.reverse_print.value = value,
            LabelElement::Barcode128(b) => b.reverse_print.value = value,
            LabelElement::BarcodeEan13(b) => b.reverse_print.value = value,
            LabelElement::BarcodeEan8(b) => b.reverse_print.value = value,
            LabelElement::BarcodeUca(b) => b.reverse_print.value = value,
            LabelElement::Barcode2of5(b) => b.reverse_print.value = value,
            LabelElement::Barcode39(b) => b.reverse_print.value = value,
            LabelElement::BarcodeSymbol(b) => b.reverse_print.value = value,
            LabelElement::BarcodePdf417(b) => b.reverse_print.value = value,
            LabelElement::BarcodeAztec(b) => b.reverse_print.value = value,
            LabelElement::BarcodeDatamatrix(b) => b.reverse_print.value = value,
            LabelElement::BarcodeQr(b) => b.reverse_print.value = value,
            LabelElement::Maxicode(m) => m.reverse_print.value = value,
            LabelElement::BarcodeUcpe(b) => b.reverse_print.value = value,
            _ => {}
        }
    }

    pub fn is_reverse_print(&self) -> bool {
        match self {
            LabelElement::Text(t) => t.reverse_print.value,
            LabelElement::GraphicBox(g) => g.reverse_print.value,
            LabelElement::GraphicCircle(g) => g.reverse_print.value,
            LabelElement::GraphicEllipse(g) => g.reverse_print.value,
            LabelElement::DiagonalLine(g) => g.reverse_print.value,
            LabelElement::InvertRegion(_) => false,
            LabelElement::GraphicField(g) => g.reverse_print.value,
            LabelElement::RasterLabel(g) => g.reverse_print.value,
            LabelElement::Barcode128(b) => b.reverse_print.value,
            LabelElement::BarcodeEan13(b) => b.reverse_print.value,
            LabelElement::BarcodeEan8(b) => b.reverse_print.value,
            LabelElement::BarcodeUca(b) => b.reverse_print.value,
            LabelElement::Barcode2of5(b) => b.reverse_print.value,
            LabelElement::Barcode39(b) => b.reverse_print.value,
            LabelElement::BarcodeSymbol(b) => b.reverse_print.value,
            LabelElement::BarcodePdf417(b) => b.reverse_print.value,
            LabelElement::BarcodeAztec(b) => b.reverse_print.value,
            LabelElement::BarcodeDatamatrix(b) => b.reverse_print.value,
            LabelElement::BarcodeQr(b) => b.reverse_print.value,
            LabelElement::Maxicode(m) => m.reverse_print.value,
            LabelElement::BarcodeUcpe(b) => b.reverse_print.value,
            _ => false,
        }
    }
}

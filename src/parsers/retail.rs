//! Split a retail field before the primary encoder calculates its check digit.
//! The two symbols have independent captions and share a module pitch.
use super::linear::LinearField;
use crate::elements::barcode_ean13::{BarcodeEan13, BarcodeEan13WithData};
use crate::elements::barcode_ean8::{BarcodeEan8, BarcodeEan8WithData};
use crate::elements::barcode_symbol::BarcodeKind;
use crate::elements::barcode_upca::{BarcodeUca, BarcodeUcaWithData};
use crate::elements::barcode_upce::{BarcodeUcpe, BarcodeUcpeWithData};
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::label_element::LabelElement;

#[derive(Clone, Copy)]
pub(super) enum Retail {
    Ean13,
    Ean8,
    Upca,
    Upce { check_digit: bool },
}

impl Retail {
    fn dimensions(self) -> (usize, i32) {
        match self {
            Self::Ean13 => (12, 95),
            Self::Ean8 => (7, 67),
            Self::Upca => (11, 95),
            Self::Upce { .. } => (6, 51),
        }
    }

    pub(super) fn margins(self) -> crate::margins::MarginPolicy {
        use crate::margins::*;
        match self {
            Self::Ean13 => EAN13,
            Self::Ean8 => EAN8,
            Self::Upca => UPCA,
            Self::Upce { .. } => UPCE,
        }
    }

    /// Leading and trailing clear space, measured in modules.
    pub(super) fn quiet_zones(self) -> (i32, i32) {
        let [left, _, right, _] = self.margins().design_modules;
        (left.into(), right.into())
    }

    pub fn guard_height(self) -> i32 {
        use crate::elements::barcode_info::RetailGuards;
        match self {
            Self::Upce { .. } => i32::from(crate::barcodes::upce::GUARD_HEIGHT),
            _ => i32::from(RetailGuards::default().height),
        }
    }

    pub fn dot_width(self, module: i32, extra: usize) -> Result<i32, String> {
        let mut modules = self.dimensions().1;
        if extra != 0 {
            modules += GAP + supplement_modules(extra)?;
        }
        modules
            .checked_mul(module)
            .ok_or_else(|| "Barcode width overflow".into())
    }

    /// A single digit string carries both the body and any add-on.
    pub fn elements(
        self,
        field: LinearField,
        mut data: String,
        extra: usize,
    ) -> Result<Vec<LabelElement>, String> {
        if extra == 0 {
            return self.pair(field, data, None);
        }
        let (digits, _) = self.dimensions();
        if data.len() != digits + extra || !data.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "expected {digits} data digits followed by {extra} supplement digits"
            ));
        }
        let suffix = data.split_off(digits);
        self.pair(field, data, Some(&suffix))
    }

    /// A separated field can already contain a check digit or number
    /// system in the primary data. Preserve it for the retail encoder.
    pub fn pair(
        self,
        mut field: LinearField,
        data: String,
        extra: Option<&str>,
    ) -> Result<Vec<LabelElement>, String> {
        let (_, modules) = self.dimensions();
        let supplement = extra
            .map(|part| add_on(&mut field, modules, self.guard_height(), part))
            .transpose()?;
        let LinearField {
            orientation,
            height,
            position,
            module: width,
            caption,
            ..
        } = field;
        let line = caption.is_some();
        let primary = match self {
            Self::Ean13 => LabelElement::BarcodeEan13(BarcodeEan13WithData {
                guards: Default::default(),
                reverse_print: Default::default(),
                barcode: BarcodeEan13 {
                    orientation,
                    height,
                    line,
                    line_above: false,
                },
                width,
                position,
                data,
            }),
            Self::Ean8 => LabelElement::BarcodeEan8(BarcodeEan8WithData {
                guards: Default::default(),
                reverse_print: Default::default(),
                barcode: BarcodeEan8 {
                    orientation,
                    height,
                    line,
                    line_above: false,
                },
                width,
                position,
                data,
            }),
            Self::Upca => LabelElement::BarcodeUca(BarcodeUcaWithData {
                guards: Default::default(),
                reverse_print: Default::default(),
                barcode: BarcodeUca {
                    orientation,
                    height,
                    line,
                    line_above: false,
                    check_digit: true,
                },
                width,
                position,
                data,
            }),
            Self::Upce { check_digit } => LabelElement::BarcodeUcpe(BarcodeUcpeWithData {
                reverse_print: Default::default(),
                barcode: BarcodeUcpe {
                    orientation,
                    height,
                    line,
                    line_above: false,
                    check_digit,
                },
                width,
                position,
                data,
            }),
        };
        let mut elements = vec![primary];
        elements.extend(supplement);
        Ok(elements)
    }
}

// Nine clear modules are within the separation ranges for both EAN and UPC.
const GAP: i32 = 9;

fn supplement_modules(digits: usize) -> Result<i32, String> {
    match digits {
        2 => Ok(20),
        5 => Ok(47),
        _ => Err("expected two or five supplement digits".into()),
    }
}

fn add_on(
    field: &mut LinearField,
    primary: i32,
    guard: i32,
    data: &str,
) -> Result<LabelElement, String> {
    let modules = supplement_modules(data.len())?;
    // Keep the overall field origin fixed when the add-on comes first
    // on the page (180 or 270 degrees).
    if field.module > 32000 / (primary + GAP + modules) {
        return Err("retail barcode exceeds the image width limit".into());
    }
    let offset = (primary + GAP) * field.module;
    let lead = (modules + GAP) * field.module;
    let inset = if field.caption.is_some() {
        (12 * field.module + 8).min(field.height / 2)
    } else {
        0
    };
    let mut position = field.position.clone();
    match field.orientation {
        FieldOrientation::Normal => {
            position.x = position.x.saturating_add(offset);
            position.y = position.y.saturating_add(inset);
        }
        // The supplement ends level with the primary guards, which
        // project past the data bars on the left or top after rotation.
        FieldOrientation::Rotated90 => {
            position.x = position.x.saturating_sub(guard);
            position.y = position.y.saturating_add(offset);
        }
        FieldOrientation::Rotated180 => {
            position.y = position.y.saturating_sub(guard);
            field.position.x = position.x.saturating_add(lead);
        }
        FieldOrientation::Rotated270 => {
            position.x = position.x.saturating_add(inset);
            field.position.y = position.y.saturating_add(lead);
        }
    }
    let supplement = LinearField {
        position,
        height: (field.height - inset).saturating_add(guard),
        caption: field.caption.map(|_| FieldAlignment::Center),
        ..*field
    };
    let mut element = supplement.symbol(BarcodeKind::EanSupplement, data)?;
    if let LabelElement::BarcodeSymbol(b) = &mut element {
        b.symbol.caption_above = true;
    }
    Ok(element)
}

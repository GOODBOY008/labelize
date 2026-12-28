//! Shared field construction after a frontend resolves the barcode type and units.
use crate::elements::barcode_symbol::{BarcodeKind, BarcodeSymbol, BarcodeSymbolWithData};
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::label_element::LabelElement;
use crate::elements::label_position::LabelPosition;

pub(super) struct LinearField {
    pub position: LabelPosition,
    pub orientation: FieldOrientation,
    pub module: i32,
    pub height: i32,
    pub ratio: f64,
    pub caption: Option<FieldAlignment>,
}

impl LinearField {
    /// The guard letters participate in the optional Mod 16 calculation
    /// but the encoder receives them separately from the checked body.
    pub fn codabar(self, data: &str, check: bool) -> Result<LabelElement, String> {
        const ALPHABET: &[u8; 16] = b"0123456789-$:/.+";
        let (start, data, stop) = match data.as_bytes() {
            [first, body @ .., last]
                if matches!(first.to_ascii_uppercase(), b'A'..=b'D')
                    && matches!(last.to_ascii_uppercase(), b'A'..=b'D') =>
            {
                (first.to_ascii_uppercase(), body, last.to_ascii_uppercase())
            }
            body => (b'A', body, b'A'),
        };
        if data.is_empty() {
            return Err("empty Codabar data".into());
        }
        // Guards A–D have values 16–19, equivalent to 0–3 modulo 16.
        let mut sum = usize::from(start - b'A' + (stop - b'A'));
        for digit in data {
            sum += ALPHABET
                .iter()
                .position(|v| v == digit)
                .ok_or("invalid Codabar data or guard characters")?;
        }
        let mut bytes = data.to_vec();
        if check {
            bytes.push(ALPHABET[(16 - sum % 16) % 16]);
        }
        Ok(self.build(BarcodeKind::Codabar { start, stop }, bytes))
    }

    pub fn symbol(mut self, kind: BarcodeKind, data: &str) -> Result<LabelElement, String> {
        if matches!(kind, BarcodeKind::Postal(_)) {
            self.ratio = 2.5;
        }
        self.checked_symbol(kind, data)
    }

    pub fn postnet(mut self, data: &str, gap: u32) -> Result<LabelElement, String> {
        use crate::elements::barcode_symbol::PostalCode;
        self.ratio = 1.0 + f64::from(gap) / f64::from(self.module.max(1));
        self.checked_symbol(BarcodeKind::Postal(PostalCode::Postnet), data)
    }

    fn checked_symbol(self, kind: BarcodeKind, data: &str) -> Result<LabelElement, String> {
        use BarcodeKind::*;
        let mut bytes = data.as_bytes().to_vec();
        if matches!(kind, Plessey) {
            bytes.make_ascii_uppercase();
        }
        if matches!(kind, Postal(_)) {
            bytes.retain(|&b| b != b'-');
        }
        if bytes.is_empty() {
            return Err("empty linear barcode data".into());
        }
        if matches!(
            kind,
            Msi { .. } | Postal(_) | Industrial2of5 | Standard2of5 | EanSupplement
        ) && !bytes.iter().all(u8::is_ascii_digit)
        {
            return Err("barcode requires decimal digits".into());
        }
        if matches!(kind, Code93) && !bytes.is_ascii() {
            return Err("Code 93 requires 7-bit data".into());
        }
        Ok(self.build(kind, bytes))
    }

    fn build(self, kind: BarcodeKind, bytes: Vec<u8>) -> LabelElement {
        LabelElement::BarcodeSymbol(BarcodeSymbolWithData {
            symbol: BarcodeSymbol {
                kind,
                orientation: self.orientation,
                module: self.module.max(1) as u32,
                height: self.height.max(1) as u32,
                ratio: self.ratio,
                caption: self.caption.is_some(),
                caption_alignment: self.caption.unwrap_or(FieldAlignment::Center),
                caption_above: false,
                caption_checks: false,
            },
            position: self.position,
            reverse_print: Default::default(),
            data: bytes,
        })
    }
}

pub(super) fn full_code39(data: &str) -> Result<String, String> {
    let mut expanded = String::with_capacity(data.len());
    for byte in data.bytes() {
        crate::barcodes::code39::push_full_ascii(&mut expanded, byte)?;
    }
    Ok(expanded)
}

/// Return a field origin and the width of the encoded bars without
/// rendering a temporary image. Only alignment and explicit captions
/// need this information before layout.
pub(super) fn measure(element: &mut LabelElement) -> Result<(&mut LabelPosition, i32), String> {
    use crate::barcodes::{code128, code39, linear, linear_widths, twooffive};
    let (position, width) = match element {
        LabelElement::Barcode128(b) => {
            // Retain the chosen subsets so rendering uses the measured words.
            let count = match &b.codewords {
                Some(words) => words.len(),
                None => b.codewords.insert(code128::auto_words(&b.data)?).len(),
            };
            (&mut b.position, code128::dot_width(count, b.width as u64))
        }
        LabelElement::Barcode39(b) => {
            let (narrow, wide) = linear_widths(b.width, b.width_ratio)?;
            let count = b.data.bytes().filter(|&c| c != b'*').count()
                + 2
                + usize::from(b.barcode.check_digit);
            (&mut b.position, code39::dot_width(count, narrow, wide))
        }
        LabelElement::Barcode2of5(b) => {
            let (narrow, wide) = linear_widths(b.width, b.width_ratio)?;
            use crate::elements::barcode_2of5::CheckDigitHandling;
            let check = b.barcode.check_digit && b.check_handling != CheckDigitHandling::Supplied;
            let digits = b.data.bytes().filter(u8::is_ascii_digit).count();
            let count = (digits + usize::from(check)).next_multiple_of(2);
            (&mut b.position, twooffive::dot_width(count, narrow, wide))
        }
        LabelElement::BarcodeSymbol(b) => (
            &mut b.position,
            u64::from(linear::symbol_width(&b.symbol, &b.data)?),
        ),
        _ => return Err("Expected a linear barcode".into()),
    };
    Ok((
        position,
        i32::try_from(width).map_err(|_| "Barcode width overflow")?,
    ))
}

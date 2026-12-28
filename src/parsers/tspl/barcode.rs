//! TSC BARCODE control words. Manual subset A takes literal ASCII characters.
//! Only exclamation marks followed by a three-digit control are invocations.

use crate::barcodes::code128::{auto_words, literal_words, Set, Token, ESCAPE_FNC_1};
use crate::elements::barcode_128::BarcodeMode;
use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::label_position::LabelPosition;

pub(super) fn code128(
    kind: &str,
    data: String,
) -> Result<(BarcodeMode, Option<Vec<u8>>, String), String> {
    if kind == "EAN14" {
        if data.len() != 13 || !data.bytes().all(|b| b.is_ascii_digit()) {
            return Err("TSPL EAN14 requires 13 digits".into());
        }
        let check = crate::barcodes::code128::gs1_mod10_check(&data);
        let encoded = format!("{ESCAPE_FNC_1}01{data}{check}");
        return Ok((
            BarcodeMode::Ean,
            Some(auto_words(&encoded)?),
            format!("(01){data}{check}"),
        ));
    }
    let gs1 = kind.starts_with("EAN");
    let mode = if gs1 {
        BarcodeMode::Ucc
    } else {
        BarcodeMode::No
    };
    if kind.ends_with('M') {
        let (words, caption) = manual(data.as_bytes(), gs1)?;
        return Ok((mode, Some(words), caption));
    }
    if !gs1 {
        return Ok((BarcodeMode::Automatic, None, data));
    }
    // The payload may contain several identifiers or a variable-length lot.
    // Prefix FNC1 without treating it as a fixed-length shipping-container code.
    let body = data.replace("~1", &ESCAPE_FNC_1.to_string());
    let body = body.trim_start_matches(ESCAPE_FNC_1);
    let encoded = format!("{ESCAPE_FNC_1}{body}");
    Ok((
        mode,
        Some(auto_words(&encoded)?),
        body.replace(ESCAPE_FNC_1, ""),
    ))
}

fn invocation(input: &[u8]) -> Option<u8> {
    let [b'!', a @ b'0'..=b'1', b @ b'0'..=b'9', c @ b'0'..=b'9', ..] = input else {
        return None;
    };
    let value = (a - b'0') * 100 + (b - b'0') * 10 + (c - b'0');
    (96..=105).contains(&value).then_some(value)
}

fn manual(mut input: &[u8], gs1: bool) -> Result<(Vec<u8>, String), String> {
    use Set::*;
    let start = invocation(input).filter(|&word| word >= 103);
    if start.is_some() {
        input = &input[4..];
    }
    let set = match start {
        Some(103) => A,
        Some(105) => C,
        _ => B,
    };
    let mut tokens = Vec::new();
    if gs1 && invocation(input) != Some(102) {
        tokens.push(Token::Word(102));
    }
    while let Some(&byte) = input.first() {
        if tokens.len() >= 2 * (32000 / 11) {
            return Err("Code 128 input too long".into());
        }
        if let Some(word) = invocation(input) {
            tokens.push(Token::Word(word));
            input = &input[4..];
        } else {
            tokens.push(Token::Byte(byte));
            input = &input[1..];
        }
    }
    literal_words(Some(set), &tokens)
}

/// The optional ninth parameter anchors the bars along their displayed
/// width. The fifth parameter aligns the caption within that width.
pub(super) fn align(
    position: &mut LabelPosition,
    orientation: FieldOrientation,
    alignment: FieldAlignment,
    width: i32,
) {
    let offset = match alignment {
        FieldAlignment::Center => width / 2,
        FieldAlignment::Right => width,
        _ => return,
    };
    let axis = match orientation {
        FieldOrientation::Normal | FieldOrientation::Rotated180 => &mut position.x,
        FieldOrientation::Rotated90 | FieldOrientation::Rotated270 => &mut position.y,
    };
    *axis = axis.saturating_sub(offset);
}

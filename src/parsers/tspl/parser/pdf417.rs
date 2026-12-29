//! TSPL2 manual pp. 83–86. The printed area and caption coordinates
//! are separate from the symbol's row and column constraints.
use super::super::fonts;
use super::{
    command_args, parse_i32_arg, tspl_rotation, FieldAlignment, FieldOrientation, LabelElement,
    ReversePrint, TextField, TextFlow, TextOrigin, TsplState,
};
use crate::elements::barcode_pdf417::{BarcodePdf417, BarcodePdf417WithData};

#[derive(Default)]
struct Placement {
    center: bool,
    caption: Option<(i32, i32, usize)>,
}

pub(super) fn parse(
    header: &str,
    content: Vec<u8>,
    state: &mut TsplState,
    dpmm: i32,
) -> Result<(), String> {
    let flat = header.replace(['\r', '\n'], " ");
    let args = command_args(&flat, "PDF417");
    if args.len() < 5 {
        return Err(format!(
            "TSPL PDF417 command requires at least 6 parameters, got {}",
            args.len() + 1
        ));
    }
    let x = parse_i32_arg(&args[0]).unwrap_or(0);
    let y = parse_i32_arg(&args[1]).unwrap_or(0);
    let expected_height = parse_i32_arg(&args[3]).unwrap_or(10).max(1);
    let expected_width = parse_i32_arg(&args[2]).unwrap_or(0);
    // PDF417 angles are counterclockwise, unlike BARCODE and QRCODE.
    let orientation = match tspl_rotation(&args[4]) {
        FieldOrientation::Rotated90 => FieldOrientation::Rotated270,
        FieldOrientation::Rotated270 => FieldOrientation::Rotated90,
        other => other,
    };
    let mut barcode = BarcodePdf417 {
        binary_compaction: false,
        orientation,
        row_height: 0,
        security: 0,
        columns: 0,
        rows: 0,
        truncate: false,
        module_width: 2,
        by_height: expected_height,
    };

    let mut layout = Placement::default();
    for (index, option) in args.iter().enumerate().skip(5) {
        apply_pdf417_option(option, &mut barcode, &mut layout, &args[index + 1..]);
    }

    if !barcode.binary_compaction && std::str::from_utf8(&content).is_err() {
        return Err("TSPL PDF417 non-UTF-8 payload requires P1".into());
    }
    let mut position = state.position(x, y);
    if layout.center || layout.caption.is_some() {
        let (mut width, mut height) = crate::barcodes::pdf417::size(&content, &barcode)?;
        if layout.center {
            if matches!(
                orientation,
                FieldOrientation::Rotated90 | FieldOrientation::Rotated270
            ) {
                std::mem::swap(&mut width, &mut height);
            }
            position.translate(
                expected_width.saturating_sub(width).max(0) / 2,
                expected_height.saturating_sub(height).max(0) / 2,
            );
        }
    }
    let mut captions = Vec::new();
    if let Some((left, top, columns)) = layout.caption {
        // Preview the manual's monospaced caption using a resident cell.
        // Decode only the visible copy. P1 still receives the original bytes.
        let font = fonts::text_font("8", FieldOrientation::Normal, "1", "1", dpmm)?;
        let display = state
            .encoding
            .display(state.encoding.decode(&content)?.into_owned());
        let mut y = top;
        for line in display.lines() {
            let chars = line.chars().collect::<Vec<_>>();
            for row in chars.chunks(columns) {
                captions.push(LabelElement::Text(TextField {
                    font: font.clone(),
                    position: state.position(left, y),
                    text: row.iter().collect(),
                    flow: TextFlow {
                        origin: TextOrigin::TopLeft,
                        cell: fonts::emulated_cell(&font),
                        ..Default::default()
                    },
                    reverse_print: Default::default(),
                    alignment: FieldAlignment::Left,
                    block: None,
                }));
                y = y.saturating_add(font.height as i32);
            }
        }
    }
    state.elements.push(LabelElement::BarcodePdf417(
        BarcodePdf417WithData::from_bytes(barcode, position, ReversePrint::default(), content),
    ));
    state.elements.extend(captions);
    Ok(())
}

fn apply_pdf417_option(
    option: &str,
    barcode: &mut BarcodePdf417,
    layout: &mut Placement,
    tail: &[String],
) {
    // Options arrive either comma-separated (`E3,R4,C4`) or packed into one
    // compound token (`E3R4C4`, TSC's documented sample style). Split the
    // latter into single-letter runs and apply each; a trailing `L<len>` raw
    // length was already consumed by the splitter and is ignored here.
    let upper = option.trim().to_ascii_uppercase();
    let mut current: Option<(u8, String)> = None;
    for ch in upper.chars() {
        if ch.is_ascii_alphabetic() {
            if let Some((letter, digits)) = current {
                apply_pdf417_pair(letter, &digits, barcode, layout, tail);
            }
            current = Some((ch as u8, String::new()));
        } else if ch.is_ascii_digit() {
            let Some((letter, digits)) = current.as_ref() else {
                continue; // digits before any letter: malformed, skip
            };
            // The ECC level's domain is 0-8 — a single digit. A second
            // digit after `E` belongs to the next (often letterless)
            // parameter: TSC's documented sample `E30R4C4L26` reads as E3,
            // stray 0, R4, C4, L26.
            if letter == &b'E' && !digits.is_empty() {
                let (letter, digits) = current.take().unwrap();
                apply_pdf417_pair(letter, &digits, barcode, layout, tail);
                continue;
            }
            current.as_mut().unwrap().1.push(ch);
        }
        // anything else: ignored
    }
    if let Some((letter, digits)) = current {
        apply_pdf417_pair(letter, &digits, barcode, layout, tail);
    }
}

fn apply_pdf417_pair(
    letter: u8,
    digits: &str,
    barcode: &mut BarcodePdf417,
    layout: &mut Placement,
    tail: &[String],
) {
    if letter == b'L' {
        // Raw-data length — consumed by the command splitter, not an option.
        return;
    }
    let value = digits.parse::<i32>().unwrap_or(0);
    match letter {
        b'P' => barcode.binary_compaction = value == 1,
        b'M' => layout.center = value == 1,
        b'U' => {
            if let [y, c, ..] = tail
                && let Some(x) = parse_i32_arg(digits)
                && let Some(y) = parse_i32_arg(y)
                && let Some(c) = parse_i32_arg(c).filter(|n| *n > 0)
            {
                layout.caption = Some((x, y, c as usize));
            }
        }
        b'E' => barcode.security = value.clamp(0, 8),
        b'W' => barcode.module_width = value.max(1),
        b'H' => barcode.row_height = value.max(1),
        b'R' => barcode.rows = value,
        b'C' => barcode.columns = value,
        b'T' => barcode.truncate = value == 1,
        _ => {}
    }
}

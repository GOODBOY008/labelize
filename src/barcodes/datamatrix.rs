use super::datamatrix_field::{self, Token};
use crate::elements::barcode_datamatrix::DatamatrixRatio;
use datamatrix::placement::{Bitmap, MatrixMap};
use datamatrix::{DataMatrix, DataMatrixBuilder, EncodationType, Segment, SymbolList};
use image::{Rgba, RgbaImage};

mod compact;

enum EncodeError {
    Invalid(String),
    Capacity(datamatrix::data::DataEncodingError),
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
            Self::Capacity(error) => write!(f, "DataMatrix encoding failed: {error:?}"),
        }
    }
}

/// Generate a Data Matrix barcode image using a proper ECC 200 encoder.
///
/// Positive dimensions constrain the symbol in modules. Two fixed dimensions
/// determine its shape; otherwise the default is square. No out-of-size fallback.
///
/// Empty content encodes naturally to the smallest square symbol (10×10,
/// 54 dark modules). The label renderer skips empty fields instead of drawing
/// this raw encoder result.
pub fn encode(
    content: &str,
    magnification: i32,
    rows: i32,
    columns: i32,
) -> Result<RgbaImage, String> {
    encode_with_ratio(content, magnification, rows, columns, None)
}

/// Encode with explicit square/rectangular shape and ^BX dimension constraints.
/// With fixed rows and automatic columns, select the smallest matching standard
/// symbol before encoding; do not widen it to accommodate longer input.
/// Invalid constraints or content that does not fit return an error.
pub fn encode_with_ratio(
    content: &str,
    magnification: i32,
    rows: i32,
    columns: i32,
    ratio: Option<DatamatrixRatio>,
) -> Result<RgbaImage, String> {
    encode_bytes(content.as_bytes(), magnification, rows, columns, ratio)
        .map_err(|error| error.to_string())
}

fn symbol_list(
    rows: i32,
    columns: i32,
    ratio: Option<DatamatrixRatio>,
) -> Result<SymbolList, EncodeError> {
    if rows < 0 || columns < 0 {
        return Err(EncodeError::Invalid(
            "DataMatrix: rows and columns must be non-negative".into(),
        ));
    }
    let mut symbols = match ratio {
        Some(DatamatrixRatio::Square) => SymbolList::default().enforce_square(),
        Some(DatamatrixRatio::Rectangular) => SymbolList::default().enforce_rectangular(),
        None if rows > 0 && columns > 0 => SymbolList::default(),
        None => SymbolList::default().enforce_square(),
    };
    if rows > 0 {
        symbols = symbols.enforce_height_in(rows as usize..=rows as usize);
    }
    if columns > 0 {
        symbols = symbols.enforce_width_in(columns as usize..=columns as usize);
    }
    if symbols.is_empty() {
        return Err(EncodeError::Invalid(format!("DataMatrix: unsupported dimensions/ratio (rows={rows}, columns={columns}, ratio={ratio:?})")));
    }
    if rows > 0 && columns == 0 {
        // ZD421: c0/r12/a2 with ABC matches c26/r12; the D04 payload is
        // suppressed, although explicit c36/r12 prints. Labelary agrees.
        // The automatic column choice must precede payload fitting.
        let first = symbols.iter().next().expect("nonempty symbol list");
        symbols = first.into();
    }
    Ok(symbols)
}

fn encode_bytes(
    content: &[u8],
    magnification: i32,
    rows: i32,
    columns: i32,
    ratio: Option<DatamatrixRatio>,
) -> Result<RgbaImage, EncodeError> {
    let code = auto_symbol(content, rows, columns, ratio)?;
    render_bitmap(&code.bitmap(), magnification.max(1) as u32)
}

fn auto_symbol(
    content: &[u8],
    rows: i32,
    columns: i32,
    ratio: Option<DatamatrixRatio>,
) -> Result<DataMatrix, EncodeError> {
    // Build a symbol list: if rows/columns are specified, try to match
    // a specific size. Otherwise default to square-only (ZPL standard).
    let symbols = symbol_list(rows, columns, ratio)?;
    DataMatrix::encode(content, symbols.clone())
        .or_else(|error| {
            // Retry only allowed sizes when the multi-size planner cannot fit
            // compressible bytes. A row-only request already has one candidate.
            symbols
                .iter()
                .find_map(|size| DataMatrix::encode(content, size).ok())
                .ok_or(error)
        })
        .map_err(EncodeError::Capacity)
}

/// For uppercase identifiers, Labelary can prefer C40 where the automatic
/// planner can choose EDIFACT or X12. Keep the planner's symbol size: a
/// preference for a particular encoding must never enlarge the printed field.
fn zpl_c40_words(bytes: &[u8], auto: &DataMatrix) -> Option<Vec<u8>> {
    const C40: u8 = 230;
    const X12: u8 = 238;
    const EDIFACT: u8 = 240;
    const UNLATCH: u8 = 254;
    if !matches!(auto.data_codewords().first()?, &X12 | &EDIFACT)
        || !bytes.iter().all(|b| (b' '..=b'_').contains(b))
    {
        return None;
    }
    let data = [Segment::Data(bytes)];
    let symbols = auto.size.into();
    // The planner can prepend ASCII even when C40 fits the selected symbol.
    // Retry with C40 alone to keep the reference's starting mode.
    let mut words = [
        EncodationType::Ascii | EncodationType::C40,
        EncodationType::C40.into(),
    ]
    .into_iter()
    .find_map(|modes| {
        let (words, _) = datamatrix::data::encode_data(&data, &symbols, modes, false).ok()?;
        (words.first() == Some(&C40)).then_some(words)
    })?;

    // With two values left over, a C40 triplet can end with a nonprinting
    // shift before unlatching. Labelary uses Shift 1 (0), whereas the
    // library uses Shift 2 (1). Only normalize a whole-field C40 run.
    let values: usize = bytes
        .iter()
        .map(|b| match b {
            b' ' | b'0'..=b'9' | b'A'..=b'Z' => 1,
            _ => 2, // punctuation uses a shift followed by its value
        })
        .sum();
    let end = 1 + 2 * values.div_ceil(3);
    if values % 3 == 2
        && words.get(end) == Some(&UNLATCH)
        // A leading 254 ends the run. The second byte of a pair can itself
        // be 254, so only check the first byte of each packed triplet.
        && words[1..end].iter().step_by(2).all(|&hi| hi != UNLATCH)
    {
        // Three base-40 values are packed as 1600*a + 40*b + c + 1.
        let last = u16::from_be_bytes([words[end - 2], words[end - 1]]);
        if last % 40 == 2 {
            words[end - 2..end].copy_from_slice(&(last - 1).to_be_bytes());
        }
    }
    Some(words)
}

fn render_bitmap(bitmap: &Bitmap<bool>, mag: u32) -> Result<RgbaImage, EncodeError> {
    let bm_width = bitmap.width() as u32;
    let bm_height = bitmap.height() as u32;

    // Render to image (no quiet zone — Labelary omits it)
    let img_width = bm_width.saturating_mul(mag);
    let img_height = bm_height.saturating_mul(mag);
    let mut img = super::checked_image(img_width, img_height).map_err(EncodeError::Invalid)?;
    let black = Rgba([0, 0, 0, 255]);

    // pixels() yields (x, y) for each dark module
    for (col, row) in bitmap.pixels() {
        let px = col as u32 * mag;
        let py = row as u32 * mag;
        for dy in 0..mag {
            for dx in 0..mag {
                if px + dx < img_width && py + dy < img_height {
                    img.put_pixel(px + dx, py + dy, black);
                }
            }
        }
    }

    Ok(img)
}

/// Encode ZPL ECC 200 escapes after field-hex processing. The raw `encode`
/// entry point remains available for EPL and callers supplying literal text.
pub fn encode_zpl(
    content: &[u8],
    magnification: i32,
    rows: i32,
    columns: i32,
    escape: u8,
) -> Result<RgbaImage, String> {
    encode_zpl_with_ratio(content, magnification, rows, columns, escape, None)
}

/// Encode ZPL escapes with the same size/shape constraints as literal bytes.
pub fn encode_zpl_with_ratio(
    content: &[u8],
    magnification: i32,
    rows: i32,
    columns: i32,
    escape: u8,
    ratio: Option<DatamatrixRatio>,
) -> Result<RgbaImage, String> {
    encode_zpl_inner(content, magnification, rows, columns, escape, ratio)
        .map_err(|error| error.to_string())
}

/// Renderer policy for capacity-failure suppression: keep malformed escapes
/// and invalid constraints as errors, but a capacity failure in the
/// row-only rectangular selection mode suppresses the barcode field (a
/// reference-renderer behavior calibrated on ^BX).
pub(crate) fn render_field(
    content: &[u8],
    magnification: i32,
    rows: i32,
    columns: i32,
    escape: u8,
    ratio: Option<DatamatrixRatio>,
) -> Result<Option<RgbaImage>, String> {
    match encode_zpl_inner(content, magnification, rows, columns, escape, ratio) {
        Ok(image) => Ok(Some(image)),
        Err(EncodeError::Capacity(datamatrix::data::DataEncodingError::TooMuchOrIllegalData))
            if rows > 0 && columns == 0 && ratio == Some(DatamatrixRatio::Rectangular) =>
        {
            Ok(None)
        }
        Err(error) => Err(error.to_string()),
    }
}

fn encode_zpl_inner(
    content: &[u8],
    magnification: i32,
    rows: i32,
    columns: i32,
    escape: u8,
    ratio: Option<DatamatrixRatio>,
) -> Result<RgbaImage, EncodeError> {
    if escape == 0 {
        return encode_bytes(content, magnification, rows, columns, ratio);
    }
    let tokens = datamatrix_field::parse(content, escape).map_err(EncodeError::Invalid)?;
    if tokens.iter().all(|token| matches!(token, Token::Byte(_))) {
        let bytes: Vec<u8> = tokens
            .iter()
            .filter_map(|token| match token {
                Token::Byte(byte) => Some(*byte),
                _ => None,
            })
            .collect();
        let auto = auto_symbol(&bytes, rows, columns, ratio)?;
        if let Some(words) = zpl_c40_words(&bytes, &auto) {
            return render_words(words, auto.size, magnification);
        }
        let fixed = rows > 0 && columns > 0;
        // For automatic squares, require a full triplet of spaces followed
        // by a final ASCII space. Keep partial dimensions on the size planner.
        let space_padded = rows == 0
            && columns == 0
            && ratio != Some(DatamatrixRatio::Rectangular)
            && bytes.ends_with(&[b' '; 4]);
        if (fixed || space_padded)
            && let Some(words) = compact::mixed_words(&bytes, &auto, space_padded)
        {
            return render_words(words, auto.size, magnification);
        }
        return render_bitmap(&auto.bitmap(), magnification.max(1) as u32);
    }
    let mut words = datamatrix_field::ascii_codewords(&tokens);
    // Ask the existing encoder to select a size and expose its padded capacity.
    // ASCII 'A' consumes exactly one codeword; no private capacity table is copied.
    let placeholders = vec![b'A'; words.len()];
    let select = |symbols| {
        DataMatrixBuilder::new()
            .with_encodation_types(EncodationType::Ascii)
            .with_macros(false)
            .with_symbol_list(symbols)
            .encode(&placeholders)
    };
    let symbols = symbol_list(rows, columns, ratio)?;
    let selected = select(symbols).map_err(EncodeError::Capacity)?;
    let capacity = selected.data_codewords().len();
    // An explicit terminal PAD already starts the padding sequence. Inspect
    // its token, not just the last codeword (ECI/append parameters can be 129).
    let terminal_pad = matches!(
        tokens.last(),
        Some(Token::Codewords(codewords)) if codewords.as_slice() == [129]
    );
    pad_words(&mut words, capacity, terminal_pad);
    render_words(words, selected.size, magnification)
}

fn pad_words(words: &mut Vec<u8>, capacity: usize, terminal_pad: bool) {
    if words.len() < capacity && !terminal_pad {
        words.push(129);
    }
    words.extend((words.len()..capacity).map(randomized_pad));
}

fn randomized_pad(index: usize) -> u8 {
    let randomized = 129 + (149 * (index + 1) % 253) + 1;
    if randomized > 254 {
        (randomized - 254) as u8
    } else {
        randomized as u8
    }
}

fn render_words(
    mut words: Vec<u8>,
    size: datamatrix::SymbolSize,
    magnification: i32,
) -> Result<RgbaImage, EncodeError> {
    let ecc = datamatrix::errorcode::encode_error(&words, size);
    words.extend_from_slice(&ecc);
    let bitmap = MatrixMap::new_with_codewords(&words, size).bitmap();
    render_bitmap(&bitmap, magnification.max(1) as u32)
}

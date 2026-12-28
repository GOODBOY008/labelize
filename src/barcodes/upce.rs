use super::bit_matrix::BitMatrix;
use image::RgbaImage;

pub(crate) const GUARD_HEIGHT: u8 = 13;

// UPC-E encoding. The symbol is 51 modules: start guard 101, six 7-module digits
// (L or G parity selected by number system + check digit), end guard 010101.
// The check digit is NOT encoded as a digit -- it selects the digit parity, so the
// decoder derives it from the parity pattern.

static L_PATTERNS: [[u8; 7]; 10] = [
    [0, 0, 0, 1, 1, 0, 1],
    [0, 0, 1, 1, 0, 0, 1],
    [0, 0, 1, 0, 0, 1, 1],
    [0, 1, 1, 1, 1, 0, 1],
    [0, 1, 0, 0, 0, 1, 1],
    [0, 1, 1, 0, 0, 0, 1],
    [0, 1, 0, 1, 1, 1, 1],
    [0, 1, 1, 1, 0, 1, 1],
    [0, 1, 1, 0, 1, 1, 1],
    [0, 0, 0, 1, 0, 1, 1],
];

static G_PATTERNS: [[u8; 7]; 10] = [
    [0, 1, 0, 0, 1, 1, 1],
    [0, 1, 1, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 1, 1],
    [0, 1, 0, 0, 0, 0, 1],
    [0, 0, 1, 1, 1, 0, 1],
    [0, 1, 1, 1, 0, 0, 1],
    [0, 0, 0, 0, 1, 0, 1],
    [0, 0, 1, 0, 0, 0, 1],
    [0, 0, 0, 1, 0, 0, 1],
    [0, 0, 1, 0, 1, 1, 1],
];

/// Number system 0, indexed by check digit. A set bit selects G (even)
/// parity. Number system 1 swaps L and G at every position (ZXing
/// UPCEReader::NUMSYS_AND_CHECK_DIGIT_PATTERNS).
static PARITY_PATTERNS: [[u8; 6]; 10] = [
    [1, 1, 1, 0, 0, 0], // C0
    [1, 1, 0, 1, 0, 0], // C1
    [1, 1, 0, 0, 1, 0], // C2
    [1, 1, 0, 0, 0, 1], // C3
    [1, 0, 1, 1, 0, 0], // C4
    [1, 0, 0, 1, 1, 0], // C5
    [1, 0, 0, 0, 1, 1], // C6
    [1, 0, 1, 0, 1, 0], // C7
    [1, 0, 1, 0, 0, 1], // C8
    [1, 0, 0, 1, 0, 1], // C9
];

#[derive(Clone, Debug)]
pub struct UpceSymbol {
    pub image: RgbaImage,
    /// Number system digit (0 or 1) carried by the parity pattern.
    pub number_system: u8,
    /// The six encoded digits.
    pub digits: [u8; 6],
    /// Check digit (derived from the parity pattern for display).
    pub check_digit: u8,
    /// Height of the data bars (the image includes the guard extension below).
    pub data_height: u32,
}

/// Suppress zeros from the manufacturer and product codes. The last
/// UPC-E digit tells the decoder where to put those zeros back.
fn compress(upca: &[u8; 11]) -> (u8, [u8; 6]) {
    let [ns, a, b, c, d, e, _, _, x, y, z] = *upca;
    let digits = match (c, d, e) {
        (0..=2, 0, 0) => [a, b, x, y, z, c],
        (_, 0, 0) => [a, b, c, y, z, 3],
        (_, _, 0) => [a, b, c, d, z, 4],
        // With all five manufacturer digits present, 0–4 would select a
        // different expansion rule. Labelary uses 5 for these out-of-range
        // products. Valid product digits (5–9) pass through unchanged.
        _ => [a, b, c, d, e, z.max(5)],
    };
    (ns, digits)
}

/// Restore the full eleven UPC-A digits used to calculate parity.
fn expand(ns: u8, [a, b, c, d, e, f]: [u8; 6]) -> [u8; 11] {
    match f {
        0..=2 => [ns, a, b, f, 0, 0, 0, 0, c, d, e],
        3 => [ns, a, b, c, 0, 0, 0, 0, 0, d, e],
        4 => [ns, a, b, c, d, 0, 0, 0, 0, 0, e],
        _ => [ns, a, b, c, d, e, 0, 0, 0, 0, f],
    }
}

/// Resolve the number system and payload before choosing parity. A linked
/// retail symbol needs the same compressed digits as a standalone symbol.
pub(crate) fn compressed_digits(content: &str) -> Result<(u8, [u8; 6]), String> {
    let digits: Vec<u8> = content
        .chars()
        .filter(|c| c.is_ascii_digit())
        .map(|c| c as u8 - b'0')
        .collect();

    let (ns, code): (u8, [u8; 6]) = match digits.len() {
        6 => (0, digits.as_slice().try_into().expect("6 digits")),
        7 | 8 => (digits[0], digits[1..7].try_into().expect("6 digits")),
        // A manufacturer and product pair defaults to number system 0.
        // Longer forms include the system and optionally a check to recompute.
        10 => {
            let mut upca = [0; 11];
            upca[1..].copy_from_slice(&digits);
            compress(&upca)
        }
        11 | 12 => compress(digits[..11].try_into().expect("11 digits")),
        n => {
            return Err(format!(
                "UPC-E: expected 6, 7, 8, 10, 11 or 12 digits, got {n}"
            ))
        }
    };

    if ns > 1 {
        return Err("UPC-E: number system must be 0 or 1".into());
    }
    if digits.len() == 8 && digits[7] != super::upca::upca_check_digit(&expand(ns, code)) {
        return Err("UPC-E: supplied check digit does not match its data".into());
    }
    Ok((ns, code))
}

pub fn encode(content: &str, height: i32, bar_width: i32) -> Result<UpceSymbol, String> {
    let (ns, code) = compressed_digits(content)?;
    let check = super::upca::upca_check_digit(&expand(ns, code));
    let parity = &PARITY_PATTERNS[check as usize];

    // 51 modules: 3 start guard + 6x7 digits + 6 end guard (010101).
    let module_count = 51usize;
    let mut bm = BitMatrix::new(module_count, 1);
    let mut pos = 0;

    // Start guard 101
    bm.set(pos, 0, true);
    pos += 1;
    pos += 1; // space
    bm.set(pos, 0, true);
    pos += 1;

    for i in 0..6 {
        let digit = code[i] as usize;
        let pattern = if (parity[i] == 1) ^ (ns == 1) {
            &G_PATTERNS[digit]
        } else {
            &L_PATTERNS[digit]
        };
        for &bit in pattern {
            if bit == 1 {
                bm.set(pos, 0, true);
            }
            pos += 1;
        }
    }

    // End guard 010101
    pos += 1;
    bm.set(pos, 0, true);
    pos += 1;
    pos += 1;
    bm.set(pos, 0, true);
    pos += 1;
    pos += 1;
    bm.set(pos, 0, true);

    let image = super::retail_bars(
        &bm,
        height,
        bar_width,
        GUARD_HEIGHT,
        |m| matches!(m, 0..=2 | 45..=50),
    )?;

    Ok(UpceSymbol {
        data_height: height.max(1) as u32,
        image,
        number_system: ns,
        digits: code,
        check_digit: check,
    })
}

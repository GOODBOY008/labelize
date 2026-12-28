use super::bit_matrix::BitMatrix;
use crate::elements::barcode_info::RetailGuards;
use image::RgbaImage;

// UPC-A (^BU): a 95-module EAN-13-style symbol built from an 11-digit code
// (NS + manufacturer + product). The left half encodes the first six digits with
// L parity, the right half the remaining five plus the computed check digit.
// Calibrated against Labelary: the left half is the input's first six digits
// (number system included) with fixed L parity -- Labelary does not apply the
// EAN-13 first-digit parity table to ^BU.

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

static R_PATTERNS: [[u8; 7]; 10] = [
    [1, 1, 1, 0, 0, 1, 0],
    [1, 1, 0, 0, 1, 1, 0],
    [1, 1, 0, 1, 1, 0, 0],
    [1, 0, 0, 0, 0, 1, 0],
    [1, 0, 1, 1, 1, 0, 0],
    [1, 0, 0, 1, 1, 1, 0],
    [1, 0, 1, 0, 0, 0, 0],
    [1, 0, 0, 0, 1, 0, 0],
    [1, 0, 0, 1, 0, 0, 0],
    [1, 1, 1, 0, 1, 0, 0],
];

#[derive(Clone, Debug)]
pub struct UpcaSymbol {
    pub image: RgbaImage,
    /// The eleven encoded digits (NS + manufacturer + product).
    pub digits: [u8; 11],
    /// Check digit for the interpretation line.
    pub check_digit: u8,
    /// Height of the guard-bar extension below the data bars.
    pub guard_height: u32,
}

/// Check digit over an 11-digit UPC-A string ("NS M P"): weights alternate x3
/// starting from the last digit, per the EAN/UPC standard (same rule as UPC-E).
/// Verified against Labelary: "01234567890" -> 5, "11234567890" -> 2.
pub(super) fn upca_check_digit(digits: &[u8; 11]) -> u8 {
    let mut sum = 0u32;
    let n = digits.len();
    for (i, &d) in digits.iter().enumerate() {
        if (n - i).is_multiple_of(2) {
            sum += d as u32;
        } else {
            sum += d as u32 * 3;
        }
    }
    ((10 - (sum % 10)) % 10) as u8
}

pub fn encode(content: &str, height: i32, bar_width: i32) -> Result<UpcaSymbol, String> {
    encode_with_guards(content, height, bar_width, RetailGuards::default())
}

pub(crate) fn encode_with_guards(
    content: &str,
    height: i32,
    bar_width: i32,
    guards: RetailGuards,
) -> Result<UpcaSymbol, String> {
    let digits: Vec<u8> = content
        .chars()
        .filter(|c| c.is_ascii_digit())
        .map(|c| c as u8 - b'0')
        .collect();

    // 11 digits = NS + M5 + P5 (check computed); 12 digits = full UPC-A (the given
    // check digit is recomputed, matching Labelary's ^BU which uses the first 11).
    let body: [u8; 11] = match digits.len() {
        11 | 12 => digits[..11].try_into().expect("11 digits"),
        n => return Err(format!("UPC-A: expected 11 or 12 digits, got {}", n)),
    };

    let check = upca_check_digit(&body);

    // 95 modules: 3 start + 6x7 left + 5 center + 6x7 right + 3 end.
    let module_count = 95usize;
    let mut bm = BitMatrix::new(module_count, 1);
    let mut pos = 0;

    // Start guard 101
    bm.set(pos, 0, true);
    pos += 1;
    pos += 1;
    bm.set(pos, 0, true);
    pos += 1;

    // Left digits: the first six input digits, L parity (Labelary behavior).
    for i in 0..6 {
        let pattern = &L_PATTERNS[body[i] as usize];
        for &bit in pattern {
            if bit == 1 {
                bm.set(pos, 0, true);
            }
            pos += 1;
        }
    }

    // Center guard 01010
    pos += 1;
    bm.set(pos, 0, true);
    pos += 1;
    pos += 1;
    bm.set(pos, 0, true);
    pos += 1;
    pos += 1;

    // Right digits: remaining five digits + check digit, R parity.
    let right_digits = [body[6], body[7], body[8], body[9], body[10], check];
    for &digit in &right_digits {
        let pattern = &R_PATTERNS[digit as usize];
        for &bit in pattern {
            if bit == 1 {
                bm.set(pos, 0, true);
            }
            pos += 1;
        }
    }

    // End guard 101
    bm.set(pos, 0, true);
    pos += 1;
    pos += 1;
    bm.set(pos, 0, true);

    // UPC-A can also extend the number system (modules 3..=9) and the
    // check digit (85..=91) alongside the start, center and end guards.
    let image = super::retail_bars(&bm, height, bar_width, guards.height, |m| {
        matches!(m, 0..=2 | 45..=49 | 92..=94)
            || (guards.extend_upca_digits && matches!(m, 3..=9 | 85..=91))
    })?;

    Ok(UpcaSymbol {
        image,
        digits: body,
        check_digit: check,
        guard_height: guards.height.into(),
    })
}

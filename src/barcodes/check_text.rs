//! Human-readable check characters printed alongside the encoded checks.
const BASE: &[u8; 43] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%";

pub(crate) fn code93_pair(shift: u8, letter: u8) -> Option<u8> {
    match (shift, letter) {
        (0, b'A'..=b'Z') => Some(letter - 64),
        (1, b'A'..=b'E') => Some(letter - 38),
        (1, b'F'..=b'J') => Some(letter - 11),
        (1, b'K'..=b'O') => Some(letter + 16),
        (1, b'P'..=b'T') => Some(letter + 43),
        (1, b'U') => Some(0),
        (1, b'V') => Some(b'@'),
        (1, b'W') => Some(96),
        (1, b'X'..=b'Z') => Some(127),
        (2, b'A'..=b'O') => Some(letter - 32),
        (2, b'Z') => Some(b':'),
        (3, b'A'..=b'Z') => Some(letter + 32),
        _ => None,
    }
}

/// Append C and, when requested, K. K includes C at weight one.
/// The dash represents value ten in both the data and the check positions.
pub(super) fn append_code11(caption: &mut String, checks: u8) {
    for weights in [10, 9].into_iter().take(usize::from(checks)) {
        let sum: usize = caption
            .bytes()
            .rev()
            .enumerate()
            .map(|(i, digit)| {
                let value = if digit == b'-' { 10 } else { digit - b'0' };
                usize::from(value) * (1 + i % weights)
            })
            .sum();
        caption.push(char::from(b"0123456789-"[sum % 11]));
    }
}

pub(super) fn code93(data: &[u8]) -> String {
    let mut values = Vec::new();
    for &b in data {
        if let Some(n) = BASE.iter().position(|&c| c == b) {
            values.push(n);
            continue;
        }
        let pair = (0..4).find_map(|shift| {
            (b'A'..=b'Z')
                .find(|&ch| code93_pair(shift, ch) == Some(b))
                .map(|ch| (shift, ch))
        });
        if let Some((shift, ch)) = pair {
            values.extend([43 + shift as usize, 10 + (ch - b'A') as usize]);
        }
    }
    let mut result = String::new();
    for weights in [20, 15] {
        let value = values
            .iter()
            .rev()
            .enumerate()
            .map(|(i, &v)| (1 + i % weights) * v)
            .sum::<usize>()
            % 47;
        values.push(value);
        result.push(if value < 43 {
            BASE[value]
        } else {
            b"&'()"[value - 43]
        } as char);
    }
    result
}
pub(super) fn mod43(data: &[u8]) -> char {
    let sum: usize = data
        .iter()
        .filter_map(|b| BASE.iter().position(|c| c == b))
        .sum();
    BASE[sum % 43] as char
}
pub(super) fn msi(data: &[u8], scheme: u8) -> Result<String, String> {
    let steps: &[u8] = match scheme {
        b'A' => &[],
        b'C' => &[10, 10],
        b'D' => &[11, 10],
        _ => &[10],
    };
    msi_checks(data, steps)
}

pub(crate) fn msi_mod10_then_11(data: &[u8]) -> Result<String, String> {
    msi_checks(data, &[10, 11])
}

fn msi_checks(data: &[u8], steps: &[u8]) -> Result<String, String> {
    if !data.iter().all(u8::is_ascii_digit) {
        return Err("MSI requires decimal digits".into());
    }
    let mut digits: Vec<u32> = data.iter().map(|c| u32::from(c - b'0')).collect();
    let mut result = String::new();
    for &modulus in steps {
        let digit = if modulus == 11 {
            let s: u32 = digits
                .iter()
                .rev()
                .enumerate()
                .map(|(i, v)| v * (2 + i % 6) as u32)
                .sum();
            (11 - s % 11) % 11
        } else {
            let s: u32 = digits
                .iter()
                .rev()
                .enumerate()
                .map(|(i, &n)| {
                    if i % 2 == 0 {
                        n * 2 / 10 + n * 2 % 10
                    } else {
                        n
                    }
                })
                .sum();
            (10 - s % 10) % 10
        };
        if digit == 10 {
            // In Mod 11/10 both decimal digits enter the subsequent Luhn
            // pass. A final Mod 11 field has room for only one digit.
            if steps != [11, 10] {
                return Err("MSI mod-11 check digit is 10".into());
            }
            digits.extend([1, 0]);
            result.push_str("10");
            continue;
        }
        digits.push(digit);
        result.push(char::from(b'0' + digit as u8));
    }
    Ok(result)
}
pub(super) fn plessey(data: &[u8]) -> String {
    let mut bits: Vec<u8> = data
        .iter()
        .flat_map(|&c| {
            let v = (c as char).to_digit(16).unwrap_or(0) as u8;
            (0..4).map(move |n| (v >> n) & 1)
        })
        .collect();
    let data_bits = bits.len();
    bits.resize(data_bits + 8, 0);
    let poly = [1, 1, 1, 1, 0, 1, 0, 0, 1];
    for i in 0..data_bits {
        if bits[i] != 0 {
            for (j, &p) in poly.iter().enumerate() {
                bits[i + j] ^= p
            }
        }
    }
    bits[data_bits..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| {
            char::from_digit(
                chunk
                    .iter()
                    .enumerate()
                    .map(|(i, &b)| u32::from(b) << i)
                    .sum(),
                16,
            )
            .unwrap()
            .to_ascii_uppercase()
        })
        .collect()
}

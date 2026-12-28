use super::bit_matrix::BitMatrix;
use image::RgbaImage;

pub const ESCAPE_FNC_1: char = '\u{00F1}';

/// Prepare field data for ^BC mode U (UCC Case Mode).
///
/// Per ZPL spec: exactly 19 data digits are used (truncate or zero-pad),
/// a GS1 Mod-10 check digit is appended as the 20th character,
/// and FNC1 is prepended. The resulting string is ready for encode_auto().
pub fn prepare_ucc_mode_data(content: &str) -> String {
    // Filter to digits only, take first 19, pad with zeros on the right to 19
    let digits: String = content
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(19)
        .collect();
    let padded = format!("{:0<19}", digits);
    let check = gs1_mod10_check(&padded);
    format!("{}{}{}", ESCAPE_FNC_1, padded, check)
}

/// Prepare field data and human-readable text for ^BC mode D (UCC/EAN mode).
///
/// Parentheses and spaces are retained in the interpretation line but omitted
/// from the encoded symbol. The ZPL `>8` invocation inserts FNC1 into the
/// symbol and is not itself printable field data.
pub fn prepare_ean_mode_data(content: &str) -> (String, String) {
    let mut field = content.replace(">8", &ESCAPE_FNC_1.to_string());
    // An explicitly supplied leading FNC1 serves as the GS1 indicator.
    // Only the leading SSCC or GTIN contains a check-position placeholder.
    // Never consume digits from a following AI to complete a short field.
    let start = field.trim_start_matches([ESCAPE_FNC_1, ' ']);
    let mut digits = String::new();
    for (offset, ch) in start.char_indices() {
        match ch {
            ' ' | ')' => continue,
            '(' if digits.is_empty() => continue,
            '0'..='9' => digits.push(ch),
            _ => break,
        }
        if digits.len() < 2 {
            continue;
        }
        let length = match &digits[..2] {
            "00" => 20,
            "01" => 16,
            _ => break,
        };
        if digits.len() == length {
            let check = gs1_mod10_check(&digits[2..length - 1]);
            let index = field.len() - start.len() + offset;
            field.replace_range(index..=index, &check.to_string());
            break;
        }
    }
    let encoded: String = field
        .trim_start_matches([ESCAPE_FNC_1, ' '])
        .chars()
        .filter(|c| *c != '(' && *c != ')' && *c != ' ')
        .collect();
    let display = field.replace(ESCAPE_FNC_1, "");
    (format!("{}{}", ESCAPE_FNC_1, encoded), display)
}

/// GS1 Mod-10 check digit calculation.
/// Rightmost digit gets weight 3, alternating 3/1 from right to left.
pub(crate) fn gs1_mod10_check(digits: &str) -> char {
    let sum: u64 = digits
        .bytes()
        .rev()
        .enumerate()
        .map(|(i, c)| {
            let d = u64::from(c - b'0');
            if i % 2 == 0 {
                d * 3
            } else {
                d
            }
        })
        .sum();
    let check = (10 - (sum % 10)) % 10;
    char::from(b'0' + check as u8)
}

// Code 128 character set patterns
const CODE_A_START: u8 = 103;
const CODE_B_START: u8 = 104;
const CODE_C_START: u8 = 105;
const STOP: u8 = 106;

// Code 128 bar patterns (each code has 6 alternating bar/space widths)
static PATTERNS: [[u8; 6]; 108] = [
    [2, 1, 2, 2, 2, 2],
    [2, 2, 2, 1, 2, 2],
    [2, 2, 2, 2, 2, 1],
    [1, 2, 1, 2, 2, 3],
    [1, 2, 1, 3, 2, 2],
    [1, 3, 1, 2, 2, 2],
    [1, 2, 2, 2, 1, 3],
    [1, 2, 2, 3, 1, 2],
    [1, 3, 2, 2, 1, 2],
    [2, 2, 1, 2, 1, 3],
    [2, 2, 1, 3, 1, 2],
    [2, 3, 1, 2, 1, 2],
    [1, 1, 2, 2, 3, 2],
    [1, 2, 2, 1, 3, 2],
    [1, 2, 2, 2, 3, 1],
    [1, 1, 3, 2, 2, 2],
    [1, 2, 3, 1, 2, 2],
    [1, 2, 3, 2, 2, 1],
    [2, 2, 3, 2, 1, 1],
    [2, 2, 1, 1, 3, 2],
    [2, 2, 1, 2, 3, 1],
    [2, 1, 3, 2, 1, 2],
    [2, 2, 3, 1, 1, 2],
    [3, 1, 2, 1, 3, 1],
    [3, 1, 1, 2, 2, 2],
    [3, 2, 1, 1, 2, 2],
    [3, 2, 1, 2, 2, 1],
    [3, 1, 2, 2, 1, 2],
    [3, 2, 2, 1, 1, 2],
    [3, 2, 2, 2, 1, 1],
    [2, 1, 2, 1, 2, 3],
    [2, 1, 2, 3, 2, 1],
    [2, 3, 2, 1, 2, 1],
    [1, 1, 1, 3, 2, 3],
    [1, 3, 1, 1, 2, 3],
    [1, 3, 1, 3, 2, 1],
    [1, 1, 2, 3, 1, 3],
    [1, 3, 2, 1, 1, 3],
    [1, 3, 2, 3, 1, 1],
    [2, 1, 1, 3, 1, 3],
    [2, 3, 1, 1, 1, 3],
    [2, 3, 1, 3, 1, 1],
    [1, 1, 2, 1, 3, 3],
    [1, 1, 2, 3, 3, 1],
    [1, 3, 2, 1, 3, 1],
    [1, 1, 3, 1, 2, 3],
    [1, 1, 3, 3, 2, 1],
    [1, 3, 3, 1, 2, 1],
    [3, 1, 3, 1, 2, 1],
    [2, 1, 1, 3, 3, 1],
    [2, 3, 1, 1, 3, 1],
    [2, 1, 3, 1, 1, 3],
    [2, 1, 3, 3, 1, 1],
    [2, 1, 3, 1, 3, 1],
    [3, 1, 1, 1, 2, 3],
    [3, 1, 1, 3, 2, 1],
    [3, 3, 1, 1, 2, 1],
    [3, 1, 2, 1, 1, 3],
    [3, 1, 2, 3, 1, 1],
    [3, 3, 2, 1, 1, 1],
    [3, 1, 4, 1, 1, 1],
    [2, 2, 1, 4, 1, 1],
    [4, 3, 1, 1, 1, 1],
    [1, 1, 1, 2, 2, 4],
    [1, 1, 1, 4, 2, 2],
    [1, 2, 1, 1, 2, 4],
    [1, 2, 1, 4, 2, 1],
    [1, 4, 1, 1, 2, 2],
    [1, 4, 1, 2, 2, 1],
    [1, 1, 2, 2, 1, 4],
    [1, 1, 2, 4, 1, 2],
    [1, 2, 2, 1, 1, 4],
    [1, 2, 2, 4, 1, 1],
    [1, 4, 2, 1, 1, 2],
    [1, 4, 2, 2, 1, 1],
    [2, 4, 1, 2, 1, 1],
    [2, 2, 1, 1, 1, 4],
    [4, 1, 3, 1, 1, 1],
    [2, 4, 1, 1, 1, 2],
    [1, 3, 4, 1, 1, 1],
    [1, 1, 1, 2, 4, 2],
    [1, 2, 1, 1, 4, 2],
    [1, 2, 1, 2, 4, 1],
    [1, 1, 4, 2, 1, 2],
    [1, 2, 4, 1, 1, 2],
    [1, 2, 4, 2, 1, 1],
    [4, 1, 1, 2, 1, 2],
    [4, 2, 1, 1, 1, 2],
    [4, 2, 1, 2, 1, 1],
    [2, 1, 2, 1, 4, 1],
    [2, 1, 4, 1, 2, 1],
    [4, 1, 2, 1, 2, 1],
    [1, 1, 1, 1, 4, 3],
    [1, 1, 1, 3, 4, 1],
    [1, 3, 1, 1, 4, 1],
    [1, 1, 4, 1, 1, 3],
    [1, 1, 4, 3, 1, 1],
    [4, 1, 1, 1, 1, 3],
    [4, 1, 1, 3, 1, 1],
    [1, 1, 3, 1, 4, 1],
    [1, 1, 4, 1, 3, 1],
    [3, 1, 1, 1, 4, 1],
    [4, 1, 1, 1, 3, 1],
    [2, 1, 1, 4, 1, 2],
    [2, 1, 1, 2, 1, 4],
    [2, 1, 1, 2, 3, 2],
    [2, 3, 3, 1, 1, 1],
    [2, 1, 1, 1, 3, 2],
];

static STOP_PATTERN: [u8; 7] = [2, 3, 3, 1, 1, 1, 2];

fn encode_pattern(codes: &[u8]) -> BitMatrix {
    let mut total_width = 0usize;
    for &code in codes.iter().take(codes.len() - 1) {
        let pattern = &PATTERNS[code as usize];
        let pw: usize = pattern.iter().map(|&w| w as usize).sum();
        total_width += pw;
    }
    // Stop pattern
    let sw: usize = STOP_PATTERN.iter().map(|&w| w as usize).sum();
    total_width += sw;

    let mut bm = BitMatrix::new(total_width, 1);
    let mut pos = 0;

    for (i, &code) in codes.iter().enumerate() {
        let pattern = if i == codes.len() - 1 {
            &STOP_PATTERN[..]
        } else {
            &PATTERNS[code as usize][..]
        };

        let mut bar = true;
        for &w in pattern {
            for _ in 0..w {
                if bar {
                    bm.set(pos, 0, true);
                }
                pos += 1;
            }
            bar = !bar;
        }
    }

    bm
}

const CODE_A_SWITCH: u8 = 101;
const CODE_B_SWITCH: u8 = 100;
const CODE_C_SWITCH: u8 = 99;
const SHIFT: u8 = 98;
const FNC1: u8 = 102;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Set {
    A,
    B,
    C,
}

impl Set {
    fn start(self) -> u8 {
        match self {
            Self::A => CODE_A_START,
            Self::B => CODE_B_START,
            Self::C => CODE_C_START,
        }
    }
}

pub(crate) fn dot_width(word_count: usize, module: u64) -> u64 {
    // Start and data, one checksum, and a 13-module stop pattern.
    ((word_count as u64 + 1) * 11 + 13).saturating_mul(module)
}

/// All subsets share the same mandatory Mod 103 checksum. Compute it from
/// the actual codewords, including shifts and functions, exactly once.
pub(crate) fn finish(mut codes: Vec<u8>, height: i32, bar_width: i32) -> Result<RgbaImage, String> {
    let Some((&start, data)) = codes.split_first() else {
        return Err("Code 128 requires a start codeword".into());
    };
    if !(CODE_A_START..=CODE_C_START).contains(&start) || data.iter().any(|&word| word > FNC1) {
        return Err("invalid Code 128 codeword sequence".into());
    }
    let width = bar_width.max(1) as u64;
    let height = height.max(1) as u64;
    super::check_dimensions(dot_width(codes.len(), width), height)?;
    let checksum = codes
        .iter()
        .enumerate()
        .map(|(i, &code)| i.max(1) * usize::from(code))
        .sum::<usize>()
        % 103;
    codes.extend([checksum as u8, STOP]);
    Ok(encode_pattern(&codes).to_1d_image(width as usize, height as usize))
}

/// Select the codewords and caption once for rendering and size analysis.
pub(crate) fn field_words(
    field: &crate::elements::barcode_128::Barcode128WithData,
) -> Result<(Vec<u8>, String), String> {
    use crate::elements::barcode_128::BarcodeMode;
    if let Some(words) = &field.codewords {
        return Ok((words.clone(), field.data.clone()));
    }
    let content = &field.data;
    match field.barcode.mode {
        BarcodeMode::No => manual_words(content),
        BarcodeMode::Automatic => Ok((auto_words(content)?, content.clone())),
        BarcodeMode::Ucc => {
            let data = prepare_ucc_mode_data(content);
            Ok((auto_words(&data)?, data.chars().skip(1).collect()))
        }
        BarcodeMode::Ean => {
            let (data, caption) = prepare_ean_mode_data(content);
            Ok((auto_words(&data)?, caption))
        }
    }
}

pub fn encode_auto(content: &str, height: i32, bar_width: i32) -> Result<RgbaImage, String> {
    finish(auto_words(content)?, height, bar_width)
}

pub(crate) fn auto_words(content: &str) -> Result<Vec<u8>, String> {
    use Set::*;
    // Even with two digits per word, more than this cannot fit in 32K dots.
    if content.len() > 2 * (32000 / 11) {
        return Err("Code 128 input too long".into());
    }
    let chars: Vec<char> = content.chars().collect();
    let first = chars.iter().take_while(|&&c| c == ESCAPE_FNC_1).count();
    let digits = count_digits(&chars, first);
    // An initial GS1 identifier can use a pair even when the following
    // value is alphanumeric. A lone digit pair also fits in one word.
    let mut set = if digits >= 4 || (digits >= 2 && first > 0) || (digits == 2 && chars.len() == 2)
    {
        C
    } else if chars.get(first).is_some_and(|&c| c < ' ') {
        A
    } else {
        B
    };
    let mut codes = vec![set.start()];
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == ESCAPE_FNC_1 {
            // FNC1 is legal in C. Start the next GS1 identifier before the
            // separator when it follows a non-numeric variable-length field.
            if set != C
                && i > 0
                && !chars[i - 1].is_ascii_digit()
                && count_digits(&chars, i + 1) >= 2
            {
                codes.push(CODE_C_SWITCH);
                set = C;
            }
            codes.push(FNC1);
            i += 1;
            continue;
        }
        if !ch.is_ascii() {
            return Err("Code 128 requires ASCII data or a function character".into());
        }
        if set != C {
            // Defer an odd run by one digit to avoid an extra trailing switch.
            let run = count_digits(&chars, i);
            let paired_across_fnc = run == 2
                && (i == 0 || !chars[i - 1].is_ascii_digit())
                && chars.get(i + run) == Some(&ESCAPE_FNC_1)
                && count_digits(&chars, i + run + 1) >= 2;
            if (run >= 4 && run.is_multiple_of(2)) || paired_across_fnc {
                codes.push(CODE_C_SWITCH);
                set = C;
            }
        }
        if set == C && ch.is_ascii_digit() && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
            codes.push((ch as u8 - b'0') * 10 + (chars[i + 1] as u8 - b'0'));
            i += 2;
            continue;
        }

        // A covers C0 controls, B covers lower case and DEL. A single
        // character in the other subset only needs a temporary SHIFT.
        let next = chars.get(i + 1).copied();
        let required = match ch {
            '\0'..='\x1f' => A,
            '\x60'..='\x7f' => B,
            _ if set == A => A,
            _ => B,
        };
        if required != set {
            let shift = matches!(
                (set, next),
                (B, Some('\x20'..='\x7f')) | (A, Some('\0'..='\x5f'))
            );
            if shift {
                codes.push(SHIFT);
            } else {
                codes.push(if required == A {
                    CODE_A_SWITCH
                } else {
                    CODE_B_SWITCH
                });
                set = required;
            }
        }
        codes.push(if ch < ' ' {
            ch as u8 + 64
        } else {
            ch as u8 - 32
        });
        i += 1;
    }
    Ok(codes)
}

fn count_digits(chars: &[char], from: usize) -> usize {
    chars[from..]
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .count()
}

/// Literal ASCII input or explicit data, function and subset codewords.
/// Code set A uses ASCII here, unlike decimal codeword-pair input.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Token {
    Byte(u8),
    Word(u8),
    Fnc4,
}

/// Convert a printer's already-tokenized input to start and data codewords.
/// A fixed start is significant even if automatic packing would be shorter.
pub(crate) fn literal_words(
    start: Option<Set>,
    tokens: &[Token],
) -> Result<(Vec<u8>, String), String> {
    use Set::*;
    use Token::*;
    if tokens.len() > 2 * (32000 / 11) {
        return Err("Code 128 input too long".into());
    }
    if start.is_none()
        && tokens
            .iter()
            .all(|t| matches!(t, Byte(0..=127) | Word(FNC1)))
    {
        let data: String = tokens
            .iter()
            .map(|t| match *t {
                Byte(b) => char::from(b),
                _ => ESCAPE_FNC_1,
            })
            .collect();
        return Ok((auto_words(&data)?, data.replace(ESCAPE_FNC_1, "")));
    }
    let mut set = start.unwrap_or_else(|| match tokens.first() {
        Some(Byte(0..=31)) => A,
        _ => B,
    });
    let mut words = vec![set.start()];
    let mut caption = String::new();
    let mut shift = false;
    let mut input = tokens.iter().copied();
    while let Some(token) = input.next() {
        // A data codeword has the same bars in A and B but values 64–95
        // represent control characters in A. SHIFT applies to one word.
        if let Word(value @ 0..=95) = token
            && set != C
        {
            words.push(value);
            if value < 64 || (value < 95 && (set == B) ^ shift) {
                caption.push(char::from(value + 32));
            }
            shift = false;
            continue;
        }
        let Byte(byte) = token else {
            let word = match (set, token) {
                (A, Fnc4) => CODE_A_SWITCH,
                (B, Fnc4) => CODE_B_SWITCH,
                (_, Word(w @ 96..=102)) if set != C || w >= 100 => w,
                _ => return Err("invalid Code 128 control for the current subset".into()),
            };
            if shift {
                return Err("Code 128 SHIFT requires one following character".into());
            }
            match (set, word) {
                (A | B, SHIFT) => shift = true,
                (A | B, CODE_C_SWITCH) => set = C,
                (A | C, CODE_B_SWITCH) => set = B,
                (B | C, CODE_A_SWITCH) => set = A,
                _ => {}
            }
            words.push(word);
            continue;
        };
        if set == C {
            if !byte.is_ascii_digit() {
                return Err("Code 128 subset C requires decimal digits".into());
            }
            match input.next() {
                Some(Byte(second @ b'0'..=b'9')) => {
                    words.push((byte - b'0') * 10 + second - b'0');
                    caption.push(char::from(byte));
                    caption.push(char::from(second));
                    continue;
                }
                // Retain a final odd digit by switching to B. Never let
                // an unpaired digit consume a function or a subset change.
                None => {
                    words.push(CODE_B_SWITCH);
                    set = B;
                }
                _ => return Err("unpaired digit in Code 128 subset C".into()),
            }
        }
        let active = match (set, shift) {
            (A, true) => B,
            (B, true) => A,
            _ => set,
        };
        shift = false;
        let word = match (active, byte) {
            (A, 0..=31) => byte + 64,
            (A, 32..=95) | (B, 32..=127) => byte - 32,
            _ => return Err("character is outside the selected Code 128 subset".into()),
        };
        words.push(word);
        if !byte.is_ascii_control() {
            caption.push(char::from(byte));
        }
    }
    if shift {
        return Err("Code 128 SHIFT requires one following character".into());
    }
    Ok((words, caption))
}

/// Manual subset selection. In A and C the host supplies two decimal
/// digits per codeword. B takes printable characters directly.
pub fn encode_no_mode(
    content: &str,
    height: i32,
    bar_width: i32,
) -> Result<(RgbaImage, String), String> {
    let (codes, text) = manual_words(content)?;
    Ok((finish(codes, height, bar_width)?, text))
}

pub(crate) fn manual_words(content: &str) -> Result<(Vec<u8>, String), String> {
    use Set::*;
    let (mut set, rest) = match content.as_bytes() {
        [b'>', b'9', rest @ ..] => (A, rest),
        [b'>', b':', rest @ ..] => (B, rest),
        [b'>', b';', rest @ ..] => (C, rest),
        rest => (B, rest),
    };
    let mut codes = vec![set.start()];
    let mut text = String::new();
    let mut shift = false;
    let mut input = rest.iter().copied().peekable();
    while let Some(ch) = input.next() {
        let active = match (set, shift) {
            (A, true) => B,
            (B, true) => A,
            _ => set,
        };
        shift = false;
        let value = if ch == b'>' {
            match input.next() {
                Some(b'<') if active != C => 62, // caret
                Some(b'0') if active != C => 30, // greater-than
                Some(b'=') if active == B => 94, // tilde
                Some(v @ b'1'..=b'5') if active != C => 95 + (v - b'1'),
                Some(v @ b'6'..=b'8') => 100 + (v - b'6'),
                _ => continue,
            }
        } else if active == B {
            if !(32..=127).contains(&ch) {
                return Err("Code 128 subset B requires printable ASCII or an invocation".into());
            }
            ch - 32
        } else {
            if !ch.is_ascii_digit() {
                continue;
            }
            // A pending digit must never swallow a switch or an FNC.
            let Some(second) = input.next_if(|&next| next != b'>') else {
                continue;
            };
            if !second.is_ascii_digit() {
                continue;
            }
            (ch - b'0') * 10 + (second - b'0')
        };

        if codes.len() >= 32000 / 11 {
            return Err("Code 128 input too long".into());
        }
        codes.push(value);
        match (active, value) {
            (C, 0..=99) => {
                text.push(char::from(b'0' + value / 10));
                text.push(char::from(b'0' + value % 10));
            }
            (A, 0..=63) | (B, 0..=94) => text.push(char::from(value + 32)),
            (A | B, SHIFT) => shift = true,
            (A | B, CODE_C_SWITCH) => set = C,
            (A | C, CODE_B_SWITCH) => set = B,
            (B | C, CODE_A_SWITCH) => set = A,
            // Functions, including FNC4 in the current subset, and control
            // values have no printable glyph in the interpretation line.
            _ => {}
        }
    }
    Ok((codes, text))
}

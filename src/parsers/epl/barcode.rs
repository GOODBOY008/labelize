//! EPL2 B command, Table 1 and function characters (Programming Guide pp. 53–57).
use crate::barcodes::code128::{literal_words, Set, Token};

/// Read quoted data and function characters separately. “FCN1” inside
/// quotes is literal text, while FCN1 between strings emits one codeword.
pub(super) fn code128(kind: &str, mut input: &[u8]) -> Result<(Vec<u8>, String), String> {
    let start = match kind {
        "1A" => Some(Set::A),
        "1B" => Some(Set::B),
        "1C" => Some(Set::C),
        _ => None,
    };
    let mut tokens = Vec::new();
    let mut display = Vec::new();
    let mut quoted = false;
    let gs1 = kind == "1E";
    while let Some((&byte, rest)) = input.split_first() {
        if tokens.len() >= 2 * (32000 / 11) {
            return Err("Code 128 input too long".into());
        }
        input = rest;
        if byte == b'"' {
            quoted = !quoted;
        } else if quoted {
            let data = if byte == b'\\' {
                let (&escaped, tail) = rest.split_first().ok_or("missing EPL escaped byte")?;
                input = tail;
                escaped
            } else {
                byte
            };
            // Table 1 note 2 uses ACK as a variable-field delimiter.
            // Only the UCC/EAN variant gives that byte special meaning.
            if gs1 && data == 6 {
                tokens.push(Token::Word(102));
            } else {
                if !gs1 || !matches!(data, b'(' | b')' | b' ') {
                    tokens.push(Token::Byte(data));
                }
                display.push(data);
            }
        } else if byte == b'F'
            && let [b'C', b'N', digit, tail @ ..] = rest
        {
            tokens.push(match digit {
                b'1' => Token::Word(102),
                b'2' => Token::Word(97),
                b'3' => Token::Word(96),
                b'4' => Token::Fnc4,
                _ => return Err("invalid EPL Code 128 function".into()),
            });
            input = tail;
        } else if !byte.is_ascii_whitespace() {
            return Err("unsupported EPL Code 128 expression".into());
        }
    }
    if quoted {
        return Err("unterminated EPL Code 128 string".into());
    }
    if gs1 && tokens.first() != Some(&Token::Word(102)) {
        tokens.insert(0, Token::Word(102));
    }
    let (words, _) = if display.is_ascii() {
        literal_words(start, &tokens)?
    } else {
        extended(start, &tokens)?
    };
    Ok((words, String::from_utf8_lossy(&display).into_owned()))
}

/// Short runs shift a single character at a time. Five or more consecutive
/// bytes in the other half of the character set latch until the next change.
fn extended(start: Option<Set>, tokens: &[Token]) -> Result<(Vec<u8>, String), String> {
    use Token::*;
    if tokens.contains(&Fnc4) || start == Some(Set::C) {
        return Err("EPL extended ASCII cannot be combined with FCN4 or subset C".into());
    }
    let initial = start.unwrap_or(Set::B);
    let mut set = initial;
    let mut high = false;
    let mut expanded = Vec::new();
    for run in
        tokens.chunk_by(|a, b| matches!((a, b), (Byte(x), Byte(y)) if x.is_ascii() == y.is_ascii()))
    {
        for &item in run {
            let Byte(byte) = item else {
                expanded.push(item);
                continue;
            };
            let low = byte & 0x7f;
            if start.is_none() {
                if set == Set::B && low < 32 {
                    expanded.push(Word(101));
                    set = Set::A;
                } else if set == Set::A && low >= 96 {
                    expanded.push(Word(100));
                    set = Set::B;
                }
            }
            if high == byte.is_ascii() {
                expanded.push(Fnc4);
                if run.len() >= 5 {
                    expanded.push(Fnc4);
                    high = !high;
                }
            }
            expanded.push(Byte(low));
        }
    }
    literal_words(Some(initial), &expanded)
}

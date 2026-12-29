use std::io::Read;

const B_IN_MB: usize = 1024 * 1024;
const MAX_EMBEDDED_IMAGE_SIZE_MB: usize = 3 * B_IN_MB;

/// Decode ^FH directly to bytes. Invalid/incomplete escapes remain literal,
/// matching the text decoder, but valid byte sequences are never UTF-8 decoded.
pub fn decode_escaped_bytes(value: &[u8], escape_char: u8) -> Vec<u8> {
    fn digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let mut result = Vec::with_capacity(value.len());
    let mut index = 0;
    while index < value.len() {
        if escape_char != 0
            && value[index] == escape_char
            && index + 2 < value.len()
            && let (Some(high), Some(low)) = (digit(value[index + 1]), digit(value[index + 2]))
        {
            result.push(high * 16 + low);
            index += 3;
            continue;
        }
        result.push(value[index]);
        index += 1;
    }
    result
}

pub fn decode_escaped_string(value: &str, escape_char: u8) -> Result<String, String> {
    let esc = escape_char as char;
    let mut result = String::new();
    let chars: Vec<char> = value.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == esc && i + 2 < chars.len() {
            // Collect consecutive hex-escaped bytes for proper multi-byte UTF-8 decoding
            let mut bytes = Vec::new();
            while i < chars.len() && chars[i] == esc && i + 2 < chars.len() {
                let hex_str: String = chars[i + 1..i + 3].iter().collect();
                if let Ok(decoded) = hex_decode::decode(&hex_str) {
                    if let Some(&b) = decoded.first() {
                        bytes.push(b);
                        i += 3;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            if bytes.is_empty() {
                // Escape char present but no valid hex followed — emit it literally and advance
                result.push(chars[i]);
                i += 1;
            } else {
                match String::from_utf8(bytes.clone()) {
                    Ok(s) => result.push_str(&s),
                    Err(_) => {
                        // Fallback: push bytes as Latin-1 characters
                        for b in bytes {
                            result.push(b as char);
                        }
                    }
                }
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    Ok(result)
}

fn compress_counts() -> &'static std::collections::HashMap<u8, usize> {
    use std::sync::OnceLock;
    static COUNTS: OnceLock<std::collections::HashMap<u8, usize>> = OnceLock::new();
    COUNTS.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        m.insert(b'G', 1);
        m.insert(b'H', 2);
        m.insert(b'I', 3);
        m.insert(b'J', 4);
        m.insert(b'K', 5);
        m.insert(b'L', 6);
        m.insert(b'M', 7);
        m.insert(b'N', 8);
        m.insert(b'O', 9);
        m.insert(b'P', 10);
        m.insert(b'Q', 11);
        m.insert(b'R', 12);
        m.insert(b'S', 13);
        m.insert(b'T', 14);
        m.insert(b'U', 15);
        m.insert(b'V', 16);
        m.insert(b'W', 17);
        m.insert(b'X', 18);
        m.insert(b'Y', 19);
        m.insert(b'g', 20);
        m.insert(b'h', 40);
        m.insert(b'i', 60);
        m.insert(b'j', 80);
        m.insert(b'k', 100);
        m.insert(b'l', 120);
        m.insert(b'm', 140);
        m.insert(b'n', 160);
        m.insert(b'o', 180);
        m.insert(b'p', 200);
        m.insert(b'q', 220);
        m.insert(b'r', 240);
        m.insert(b's', 260);
        m.insert(b't', 280);
        m.insert(b'u', 300);
        m.insert(b'v', 320);
        m.insert(b'w', 340);
        m.insert(b'x', 360);
        m.insert(b'y', 380);
        m.insert(b'z', 400);
        m
    })
}

pub fn decode_graphic_field_data(data: &str, row_bytes: i32) -> Result<Vec<u8>, String> {
    let data = data.trim();
    if data.starts_with(":B64:") || data.starts_with(":Z64:") {
        // Inline graphics historically allow an absent or placeholder CRC.
        // Downloaded objects check the checksum before calling the decoder.
        let body = data[5..].split(':').next().unwrap_or_default();
        let bytes = decode_base64_body(
            body.as_bytes(),
            data.as_bytes()[1] == b'Z',
            MAX_EMBEDDED_IMAGE_SIZE_MB,
        )?;
        validate_embedded_image_size(0, bytes.len() * 2)?;
        return Ok(bytes);
    }

    let counts = compress_counts();
    let mut result = String::new();
    let mut line = String::new();
    let mut prev_line = String::new();
    let mut compress_count: usize = 0;
    let row_hex = row_bytes.max(0) as usize * 2;

    for ch in data.bytes() {
        // ASCII-hex graphics can contain literal backslashes, including
        // between a repeat count and its digit or after the final row.
        if matches!(ch, b' ' | b'\t' | b'\r' | b'\n' | b'\\') {
            continue;
        }

        if line.len() >= row_hex {
            validate_embedded_image_size(result.len() + line.len(), 0)?;
            prev_line = line.clone();
            result.push_str(&prev_line);
            line.clear();
        }

        if let Some(&c) = counts.get(&ch) {
            compress_count += c;
            continue;
        }

        match ch {
            b',' | b'!' => {
                let remaining = row_hex.saturating_sub(line.len());
                validate_embedded_image_size(result.len() + line.len(), remaining)?;
                let nibble = if ch == b',' { '0' } else { 'F' };
                line.extend(std::iter::repeat_n(nibble, remaining));
            }
            b':' => {
                validate_embedded_image_size(result.len() + line.len(), prev_line.len())?;
                line.push_str(&prev_line);
            }
            _ => {
                let l = compress_count.max(1);
                validate_embedded_image_size(result.len() + line.len(), l)?;
                let c = ch as char;
                for _ in 0..l {
                    line.push(c);
                }
                compress_count = 0;
            }
        }
    }

    if !line.is_empty() {
        validate_embedded_image_size(result.len() + line.len(), 0)?;
        result.push_str(&line);
    }

    hex_decode::decode(&result).map_err(|e| format!("hex decode error: {}", e))
}

fn validate_embedded_image_size(current: usize, additional: usize) -> Result<(), String> {
    if current + additional > 2 * MAX_EMBEDDED_IMAGE_SIZE_MB {
        Err(format!(
            "embedded image size cannot be greater than {} MB",
            MAX_EMBEDDED_IMAGE_SIZE_MB / B_IN_MB
        ))
    } else {
        Ok(())
    }
}

pub(crate) fn decode_base64_body(
    body: &[u8],
    compressed: bool,
    limit: usize,
) -> Result<Vec<u8>, String> {
    use base64::Engine;
    // Allow for base64 expansion, compression overhead and line wrapping.
    if body.len() > limit.saturating_mul(2).saturating_add(1024) {
        return Err("Encoded graphic exceeds input limit".into());
    }
    let compact: Vec<_> = body
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(compact)
        .map_err(|e| format!("base64 decode error: {e}"))?;
    if !compressed {
        return Ok(bytes);
    }
    // Older downloads use gzip, current generators generally emit zlib.
    let reader: Box<dyn Read> = if bytes.starts_with(&[0x1f, 0x8b]) {
        Box::new(flate2::read::GzDecoder::new(bytes.as_slice()))
    } else {
        Box::new(flate2::read::ZlibDecoder::new(bytes.as_slice()))
    };
    let mut result = Vec::new();
    // One extra byte lets the caller detect oversize output without
    // expanding an untrusted stream to completion.
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut result)
        .map_err(|e| format!("zlib decompress error: {e}"))?;
    Ok(result)
}

// Minimal hex module to avoid external dependency
mod hex_decode {
    pub fn decode(s: &str) -> Result<Vec<u8>, String> {
        let s = s.trim();
        if !s.len().is_multiple_of(2) {
            // Pad with trailing zero
            let padded = format!("{}0", s);
            return decode_even(&padded);
        }
        decode_even(s)
    }

    fn decode_even(s: &str) -> Result<Vec<u8>, String> {
        let mut result = Vec::with_capacity(s.len() / 2);
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let hi = hex_val(bytes[i])
                .ok_or_else(|| format!("invalid hex char: {}", bytes[i] as char))?;
            let lo = if i + 1 < bytes.len() {
                hex_val(bytes[i + 1])
                    .ok_or_else(|| format!("invalid hex char: {}", bytes[i + 1] as char))?
            } else {
                0
            };
            result.push((hi << 4) | lo);
            i += 2;
        }
        Ok(result)
    }

    fn hex_val(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
}

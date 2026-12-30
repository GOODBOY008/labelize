use super::ZplFieldMode;
use crate::elements::field_info::FieldSequence;
use crate::elements::stored_format::RecalledField;
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;

/// Native slices count graphemes. Labelary's ^FE offsets count UTF-16
/// units. At a split surrogate, keep the scalar intact with its first unit.
/// An undecodable byte remains one opaque position in either mode.
fn boundaries(data: &[u8], mode: ZplFieldMode) -> Vec<usize> {
    let mut boundaries = Vec::new();
    let mut offset = 0;
    for chunk in data.utf8_chunks() {
        match mode {
            ZplFieldMode::Printer => boundaries.extend(
                chunk
                    .valid()
                    .grapheme_indices(true)
                    .map(|(i, _)| offset + i),
            ),
            ZplFieldMode::Labelary => {
                for (i, ch) in chunk.valid().char_indices() {
                    boundaries.push(offset + i);
                    if ch.len_utf16() == 2 {
                        boundaries.push(offset + i + ch.len_utf8());
                    }
                }
            }
        }
        offset += chunk.valid().len();
        boundaries.extend(offset..offset + chunk.invalid().len());
        offset += chunk.invalid().len();
    }
    boundaries.push(data.len());
    boundaries
}

pub(super) fn serialize(
    value: &[u8],
    rule: &FieldSequence,
    index: usize,
    mode: ZplFieldMode,
) -> Vec<u8> {
    match rule {
        FieldSequence::Numeric { increment, pad } => {
            let Some(last) = value.iter().rposition(u8::is_ascii_digit) else {
                return value.to_vec();
            };
            let end = last + 1;
            let width = value[..end]
                .iter()
                .rev()
                .take(12)
                .take_while(|b| b.is_ascii_digit())
                .count();
            let start = end - width;
            let number = value[start..end]
                .iter()
                .fold(0i128, |n, &b| n * 10 + i128::from(b - b'0'));
            // Labelary holds the original number of columns even for N:
            // 009 becomes "  9", then " 10". A one-digit 9 wraps to 0.
            let fixed = mode == ZplFieldMode::Labelary;
            let modulus = if fixed {
                10_i128.pow(width as u32)
            } else {
                1_000_000_000_000
            };
            let next = (number + i128::from(*increment) * index as i128).rem_euclid(modulus);
            let mut result = value[..start].to_vec();
            if fixed && !pad {
                result.extend(format!("{next:width$}").bytes());
            } else {
                let width = if *pad { width } else { 0 };
                result.extend(format!("{next:0width$}").bytes());
            }
            result.extend_from_slice(&value[end..]);
            result
        }
        FieldSequence::Masked { mask, increment } => {
            let mut result = value.to_vec();
            if index == 0 {
                return result;
            }
            let mut masks = mask.chars().rev();
            let mut increments = increment.chars().rev();
            let mut carry = u64::from(increment.is_empty()) * index as u64;
            for span in boundaries(value, ZplFieldMode::Printer).windows(2).rev() {
                let cluster = &value[span[0]..span[1]];
                let first = std::str::from_utf8(cluster)
                    .ok()
                    .and_then(|s| s.chars().next());
                // Control bytes such as GS separate barcode components
                // without consuming a mask or increment position.
                if first.is_some_and(char::is_control)
                    || matches!(
                        first,
                        Some(
                            '\u{200e}'
                            | '\u{200f}'
                            | '\u{202a}'..='\u{202e}'
                            | '\u{2066}'..='\u{2069}',
                        )
                    )
                {
                    continue;
                }
                let mask = masks.next().unwrap_or('%');
                let add = increments.next();
                let alphabet: &[u8] = match mask {
                    'd' | 'D' => b"0123456789",
                    'o' | 'O' => b"01234567",
                    'h' => b"0123456789abcdef",
                    'H' => b"0123456789ABCDEF",
                    'a' => b"abcdefghijklmnopqrstuvwxyz",
                    'A' => b"ABCDEFGHIJKLMNOPQRSTUVWXYZ",
                    'n' => b"0123456789abcdefghijklmnopqrstuvwxyz",
                    'N' => b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ",
                    _ => continue,
                };
                let digit = |c: char| {
                    alphabet
                        .iter()
                        .position(|&b| char::from(b).eq_ignore_ascii_case(&c))
                };
                let Some(current) = first.and_then(digit) else {
                    continue;
                };
                let sum =
                    current as u64 + add.and_then(digit).unwrap_or(0) as u64 * index as u64 + carry;
                carry = sum / alphabet.len() as u64;
                result[span[0]] = alphabet[(sum % alphabet.len() as u64) as usize];
            }
            result
        }
    }
}

fn split_marker<'a>(data: &'a [u8], marker: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let start = data.windows(marker.len()).position(|w| w == marker)?;
    Some((&data[..start], &data[start + marker.len()..]))
}

/// Text for display and the original bytes for barcode fields must be
/// interpolated independently, even when a supplier used a different charset.
#[derive(Default)]
pub(super) struct References {
    pub text: HashMap<i32, Vec<u8>>,
    pub bytes: HashMap<i32, Vec<u8>>,
}

impl References {
    pub fn expand(
        &self,
        field: &mut RecalledField,
        delimiter: char,
        remaining: &mut usize,
        mode: ZplFieldMode,
    ) -> Result<(), &'static str> {
        let source = field.data_bytes.as_deref().unwrap_or(field.data.as_bytes());
        field.data_bytes = Some(interpolate(
            source,
            delimiter,
            &self.bytes,
            remaining,
            mode,
        )?);
        field.data = String::from_utf8(interpolate(
            field.data.as_bytes(),
            delimiter,
            &self.text,
            remaining,
            mode,
        )?)
        .expect("text field references preserve UTF-8");
        Ok(())
    }
}

fn interpolate(
    data: &[u8],
    delimiter: char,
    values: &HashMap<i32, Vec<u8>>,
    remaining: &mut usize,
    mode: ZplFieldMode,
) -> Result<Vec<u8>, &'static str> {
    let mut marker = [0; 4];
    let marker = delimiter.encode_utf8(&mut marker).as_bytes();
    let mut result = Vec::with_capacity(data.len());
    let mut rest = data;
    let mut offsets_by_field = HashMap::new();
    while let Some((before, tail)) = split_marker(rest, marker) {
        result.extend_from_slice(before);
        let Some((expression, after)) = split_marker(tail, marker) else {
            result.extend_from_slice(marker);
            rest = tail;
            break;
        };
        let mut parts = std::str::from_utf8(expression).unwrap_or("").split(',');
        let Some(id) = parts.next().and_then(|p| p.parse::<i32>().ok()) else {
            if mode == ZplFieldMode::Labelary {
                rest = after;
            } else {
                result.extend_from_slice(marker);
                rest = tail;
            }
            continue;
        };
        let value = values.get(&id).map(Vec::as_slice).unwrap_or_default();
        rest = after;
        let insert = match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (None, None, None, None) => value,
            (Some(dir), Some(pos), Some(len), None) => {
                let (Ok(pos), Ok(len)) = (pos.parse::<usize>(), len.parse::<usize>()) else {
                    continue;
                };
                let offsets = offsets_by_field
                    .entry(id)
                    .or_insert_with(|| boundaries(value, mode));
                let count = offsets.len() - 1;
                if pos == 0 || pos > count {
                    continue;
                }
                let (start, end) = if dir.eq_ignore_ascii_case("f") {
                    (pos - 1, (pos - 1).saturating_add(len).min(count))
                } else if dir.eq_ignore_ascii_case("b") {
                    let end = count + 1 - pos;
                    // Labelary counts back to the starting character, then
                    // reads forward. Zebra's ^FE example 3 takes a suffix.
                    match mode {
                        ZplFieldMode::Printer => (end.saturating_sub(len), end),
                        ZplFieldMode::Labelary => {
                            (end - 1, (end - 1).saturating_add(len).min(count))
                        }
                    }
                } else {
                    continue;
                };
                &value[offsets[start]..offsets[end]]
            }
            _ => continue,
        };
        *remaining = remaining
            .checked_sub(insert.len())
            .ok_or("ZPL field concatenation exceeds expansion limit")?;
        result.extend_from_slice(insert);
    }
    result.extend_from_slice(rest);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concatenation_bounds_repeated_values_and_slices_before_copying() {
        let values = HashMap::from([(1, b"01234".to_vec())]);
        let data = b"#1##1,b,1,2#";
        assert_eq!(
            interpolate(data, '#', &values, &mut 7, ZplFieldMode::Printer).unwrap(),
            b"0123434"
        );
        assert!(interpolate(data, '#', &values, &mut 6, ZplFieldMode::Printer).is_err());
    }
}

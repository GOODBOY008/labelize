//! Model 2 encoding for explicit segments and structured append.
use crate::elements::barcode_qr::{QrCharacterMode, QrEncoding, QrSegment, QrStructuredAppend};
use qrcode::bits::Bits;
use qrcode::types::{EcLevel, QrError, QrResult, Version};

pub(super) fn codewords(
    data: &[u8],
    ec: EcLevel,
    encoding: &QrEncoding,
) -> QrResult<(Version, Vec<u8>)> {
    let append = encoding.structured_append;
    let mut length = 0usize;
    for segment in &encoding.segments {
        length = length.saturating_add(segment.bytes.len());
        if length > 7089 {
            return Err(QrError::DataTooLong);
        }
        validate(segment)?;
    }
    if encoding.segments.is_empty() && data.len() > 7089 {
        return Err(QrError::DataTooLong);
    }
    if let Some(header) = append
        && (!(2..=16).contains(&header.total) || !(1..=header.total).contains(&header.position))
    {
        return Err(QrError::InvalidCharacter);
    }

    // Character counts and optimal segmentation change only at versions
    // 10 and 27. Encode once per group, then check capacities in order.
    for (first, last) in [(1, 9), (10, 26), (27, 40)] {
        let mut bits = Bits::new(Version::Normal(first));
        let result = if encoding.segments.is_empty() {
            bits.push_optimal_data(data)
        } else {
            encoding.segments.iter().try_for_each(|segment| {
                let bytes = &segment.bytes;
                match segment.mode {
                    QrCharacterMode::Binary => bits.push_byte_data(bytes),
                    QrCharacterMode::Numeric => bits.push_numeric_data(bytes),
                    QrCharacterMode::Alphanumeric => bits.push_alphanumeric_data(bytes),
                    QrCharacterMode::Kanji => bits.push_kanji_data(bytes),
                    QrCharacterMode::Automatic => bits.push_optimal_data(bytes),
                }
            })
        };
        if matches!(result, Err(QrError::DataTooLong)) {
            continue;
        }
        result?;
        let used = bits.len() + if append.is_some() { 20 } else { 0 };
        for number in first..=last {
            let version = Version::Normal(number);
            let capacity = Bits::new(version).max_len(ec)?;
            if used <= capacity {
                return Ok((version, finalize(bits, append, used, capacity)));
            }
        }
    }
    Err(QrError::DataTooLong)
}

/// The bit writer assumes validated input (in particular, numeric and
/// Kanji mode subtract a base value without checking it first).
fn validate(segment: &QrSegment) -> QrResult<()> {
    let data = &segment.bytes;
    let valid = match segment.mode {
        QrCharacterMode::Numeric => data.iter().all(u8::is_ascii_digit),
        QrCharacterMode::Alphanumeric => data.iter().all(|byte| {
            byte.is_ascii_digit() || byte.is_ascii_uppercase() || b" $%*+-./:".contains(byte)
        }),
        QrCharacterMode::Kanji => {
            data.len().is_multiple_of(2) && data.as_chunks::<2>().0.iter().all(|pair| {
                matches!(u16::from_be_bytes([pair[0], pair[1]]), 0x8140..=0x9ffc | 0xe040..=0xebbf)
                    && matches!(pair[1], 0x40..=0x7e | 0x80..=0xfc)
            })
        }
        _ => true,
    };
    if valid && !data.is_empty() {
        Ok(())
    } else {
        Err(QrError::InvalidCharacter)
    }
}

/// The QR library writes segment headers but has no public writer for
/// the 16 bits after a structured-append indicator. Prefix the unpadded
/// stream with 0011, two zero-based four-bit numbers and the parity byte.
fn finalize(
    bits: Bits,
    header: Option<QrStructuredAppend>,
    used: usize,
    capacity: usize,
) -> Vec<u8> {
    let mut words = if let Some(header) = header {
        let sequence = (header.position - 1) << 4 | (header.total - 1);
        let mut words = Vec::with_capacity(capacity / 8);
        words.push(0x30 | (sequence >> 4));
        words.push((sequence << 4) | (header.parity >> 4));
        let mut carry = header.parity << 4;
        for byte in bits.into_bytes() {
            words.push(carry | (byte >> 4));
            carry = byte << 4;
        }
        words.push(carry);
        words
    } else {
        bits.into_bytes()
    };
    // A zero terminator occupies up to four bits. Then align to the
    // next byte before alternating the two standard pad codewords.
    words.resize((used + 4).min(capacity).div_ceil(8), 0);
    let padding = capacity / 8 - words.len();
    words.extend([0xec, 0x11].into_iter().cycle().take(padding));
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(mode: QrCharacterMode, len: usize) -> QrEncoding {
        QrEncoding {
            segments: vec![QrSegment {
                mode,
                bytes: vec![b'1'; len],
            }],
            ..Default::default()
        }
    }

    #[test]
    fn count_width_and_padding_follow_the_selected_version() {
        use QrCharacterMode::{Binary, Numeric};
        for (mode, len, number) in [
            (Binary, 17, 1),
            (Binary, 18, 2),
            (Binary, 230, 9),
            (Binary, 231, 10),
            (Binary, 1367, 26),
            (Binary, 1368, 27),
            (Binary, 2953, 40),
            (Numeric, 41, 1),
            (Numeric, 7089, 40),
        ] {
            let options = single(mode, len);
            let (version, words) = codewords(b"", EcLevel::L, &options).unwrap();
            assert_eq!(version, Version::Normal(number), "{mode:?} {len}");
            let mut direct = Bits::new(version);
            let bytes = &options.segments[0].bytes;
            if mode == Binary {
                direct.push_byte_data(bytes).unwrap();
            } else {
                direct.push_numeric_data(bytes).unwrap();
            }
            direct.push_terminator(EcLevel::L).unwrap();
            assert_eq!(words, direct.into_bytes());
        }
        for (mode, len) in [(Binary, 2954), (Numeric, 7090)] {
            assert_eq!(
                codewords(b"", EcLevel::L, &single(mode, len)),
                Err(QrError::DataTooLong)
            );
        }
    }

    #[test]
    fn append_header_can_fill_the_last_bits_of_a_version() {
        // 20 header + 12 mode/count + 15 bytes = exactly 152 data bits at 1-L.
        let mut options = single(QrCharacterMode::Binary, 15);
        options.structured_append = Some(QrStructuredAppend {
            position: 2,
            total: 3,
            parity: 0x5a,
        });
        let (version, words) = codewords(b"", EcLevel::L, &options).unwrap();
        assert_eq!(version, Version::Normal(1));
        assert_eq!(&words[..4], &[0x31, 0x25, 0xa4, 0x0f]);
        assert_eq!(&words[4..], &[b'1'; 15]);
        options.segments[0].bytes.push(b'2');
        assert_eq!(
            codewords(b"", EcLevel::L, &options).unwrap().0,
            Version::Normal(2)
        );
    }
}

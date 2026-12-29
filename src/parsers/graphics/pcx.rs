use crate::{job::ScanError, reverse::InkBitmap};

/// ZSoft PCX scanlines are padded per plane. Graphic storage uses MSB-first
/// ink bits with the image width rounded up to complete bytes.
pub(crate) fn pcx(bytes: &[u8]) -> Result<(InkBitmap, usize), ScanError> {
    if bytes.len() < 128 || bytes[0] != 0x0a || bytes[2] > 1 {
        return Err("Invalid PCX header".into());
    }
    let word = |i| u16::from_le_bytes([bytes[i], bytes[i + 1]]) as usize;
    let w = word(8).checked_sub(word(4)).ok_or("Invalid PCX width")? + 1;
    let h = word(10).checked_sub(word(6)).ok_or("Invalid PCX height")? + 1;
    let bits = bytes[3] as usize;
    let planes = bytes[65] as usize;
    let stride = word(66);
    if w > 32000 || h > 32000 || w * h > 16 * 1024 * 1024 {
        return Err(ScanError::Limit("Unsupported PCX layout"));
    }
    if !matches!((bits, planes), (1, 1..=4) | (8, 1 | 3)) || stride < (w * bits).div_ceil(8) {
        return Err("Unsupported PCX layout".into());
    }
    if planes * stride > 64 * 1024 * 1024 / h {
        return Err(ScanError::Limit("PCX scanlines exceed decoding limits"));
    }
    let row_bytes = w.div_ceil(8);
    let mut image = InkBitmap {
        width: w as u32,
        height: h as u32,
        row_bytes,
        bits: vec![0; row_bytes * h],
    };
    // One-bit files address only the first two RGB entries. Pillow
    // leaves both zero and writes white into unused slots. A nonzero
    // pair is explicit, even when both entries are the same color.
    let missing_palette = bits == 1 && planes == 1 && bytes[16..22] == [0; 6];
    let mut pos = 128;
    // The 256-colour palette follows the last scanline. The remainder
    // of the input can contain other commands or another image.
    let mut indices = Vec::new();
    let mut line = Vec::with_capacity(planes * stride);
    for y in 0..h {
        line.clear();
        while line.len() < planes * stride {
            let b = *bytes
                .get(pos)
                .ok_or(ScanError::Truncated("Truncated PCX"))?;
            pos += 1;
            let (n, byte) = if bytes[2] == 1 && b & 192 == 192 {
                let v = *bytes
                    .get(pos)
                    .ok_or(ScanError::Truncated("Truncated PCX run"))?;
                pos += 1;
                ((b & 63) as usize, v)
            } else {
                (1, b)
            };
            if n == 0 || line.len() + n > planes * stride {
                return Err("Invalid PCX run".into());
            }
            line.resize(line.len() + n, byte);
        }
        if bits == 8 && planes == 1 {
            indices.extend_from_slice(&line[..w]);
            continue;
        }
        for x in 0..w {
            let rgb = if planes == 3 && bits == 8 {
                [line[x], line[stride + x], line[2 * stride + x]]
            } else {
                let idx = (0..planes).fold(0, |v, p| {
                    v | ((((line[p * stride + x / 8] >> (7 - x % 8)) & 1) as usize) << p)
                });
                if missing_palette {
                    [255 * idx as u8; 3]
                } else {
                    palette_entry(&bytes[16..64], idx)
                }
            };
            if dark(rgb) {
                image.bits[y * row_bytes + x / 8] |= 128 >> (x % 8);
            }
        }
    }
    if !indices.is_empty() {
        let palette = bytes
            .get(pos..pos + 769)
            .filter(|p| p[0] == 12)
            .ok_or("Missing PCX palette")?;
        for (i, &idx) in indices.iter().enumerate() {
            if dark(palette_entry(&palette[1..], usize::from(idx))) {
                image.bits[i / w * row_bytes + (i % w) / 8] |= 128 >> (i % w % 8);
            }
        }
        pos += 769;
    }
    Ok((image, pos))
}

fn palette_entry(pal: &[u8], index: usize) -> [u8; 3] {
    let p = &pal[index * 3..];
    [p[0], p[1], p[2]]
}

fn dark([r, g, b]: [u8; 3]) -> bool {
    299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) < 128000
}

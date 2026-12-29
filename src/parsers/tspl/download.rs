//! Counted TSPL files stay inside the current job. The payload starts at
//! the very next byte after the size separator, even for whitespace.
use crate::{
    job::ScanError,
    parsers::graphics::{self, ImageStore},
    reverse::InkBitmap,
};
use std::ops::Range;

pub(super) struct Download {
    key: String,
    pub(super) payload: Range<usize>,
}

fn memory(m: &str) -> Result<char, ScanError> {
    match m.to_ascii_uppercase().as_str() {
        "" | "D" => Ok('D'),
        "E" => Ok('E'),
        "F" => Ok('F'),
        _ => Err("Invalid TSPL download memory".into()),
    }
}

fn split(bytes: &[u8], separator: u8) -> Option<(&[u8], &[u8])> {
    let i = bytes.iter().position(|&b| b == separator)?;
    Some((&bytes[..i], &bytes[i + 1..]))
}

pub(super) fn layout(data: &[u8], start: usize) -> Result<Download, ScanError> {
    let header = data[start..]
        .split(|&b| matches!(b, b'\r' | b'\n'))
        .next()
        .unwrap_or_default();
    let (prefix, rest) = split(header, b'"').ok_or("Missing TSPL download name")?;
    let location = match prefix.trim_ascii() {
        [] => 'D',
        [m, b','] => memory(std::str::from_utf8(&[*m]).map_err(|_| "Invalid TSPL memory")?)?,
        _ => return Err("Invalid TSPL download memory".into()),
    };
    let (name, rest) = split(rest, b'"').ok_or("Unclosed TSPL download name")?;
    let name = std::str::from_utf8(name).map_err(|_| "Invalid TSPL filename")?;
    if name.is_empty() || name.len() > 255 {
        return Err("Invalid TSPL filename".into());
    }
    let rest = rest
        .trim_ascii_start()
        .strip_prefix(b",")
        .ok_or("TSPL DOWNLOAD requires a byte count")?;
    let (size, tail) = split(rest, b',').ok_or("Missing TSPL download size")?;
    let size = std::str::from_utf8(size.trim_ascii())
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or("Invalid TSPL download size")?;
    if size > graphics::MAX_FILE_BYTES {
        return Err(ScanError::Limit("TSPL download exceeds 16 MiB"));
    }
    let offset = start + (header.len() - tail.len());
    if size > data.len() - offset {
        return Err(ScanError::Truncated("Truncated TSPL download"));
    }
    Ok(Download {
        key: format!("{location}:{name}"),
        payload: offset..offset + size,
    })
}

impl Download {
    pub(super) fn store(self, data: &[u8], images: &mut ImageStore) -> Result<(), ScanError> {
        let bytes = &data[self.payload];
        let ext = self.key.rsplit('.').next().unwrap_or_default();
        let image = if ext.eq_ignore_ascii_case("pcx")
            || (bytes.len() >= 128 && matches!(bytes, [10, 0..=5, 0..=1, 1 | 8, ..]))
        {
            graphics::pcx(bytes)?.0
        } else if ext.eq_ignore_ascii_case("png")
            || ext.eq_ignore_ascii_case("bmp")
            || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || bytes.starts_with(b"BM")
        {
            crate::reverse::packed_image(bytes)?
        } else {
            // Non-graphic files are opaque, including embedded printer commands.
            images.remove(&self.key);
            return Ok(());
        };
        images.put(self.key, image)
    }
}

pub(super) fn recall(images: &mut ImageStore, name: &str) -> Result<InkBitmap, ScanError> {
    for location in ["D", "F", "E"] {
        if let Some(image) = images.get(&format!("{location}:{name}"))? {
            return Ok(image);
        }
    }
    Err(format!("Unresolved TSPL image {name:?}").into())
}

pub(super) fn kill(images: &mut ImageStore, args: &[String]) -> Result<(), ScanError> {
    let (location, name) = match args {
        [name] => ('D', name.as_str()),
        [m, name] => (memory(m)?, name.as_str()),
        _ => return Err("TSPL KILL requires a filename".into()),
    };
    let prefix = format!("{location}:");
    if let Some(suffix) = name.strip_prefix('*') {
        images.remove_matching(|key| key.starts_with(&prefix) && key.ends_with(suffix));
    } else {
        images.remove(&format!("{prefix}{name}"));
    }
    Ok(())
}

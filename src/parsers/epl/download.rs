//! EPL PCX file framing. A GM header ends at a record separator.
//! The next byte is part of the file regardless of its value.
use crate::{
    elements::{label_element::LabelElement, label_position::LabelPosition},
    job::ScanError,
    parsers::graphics::{self, ImageStore},
};
use std::ops::Range;

pub(super) struct Download<'a> {
    pub(super) name: &'a str,
    pub(super) payload: Range<usize>,
}

fn quoted_name(s: &str) -> Result<&str, ScanError> {
    s.trim()
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .filter(|v| (1..=8).contains(&v.len()) && !v.contains('"'))
        .ok_or_else(|| "Expected an EPL graphic name in quotes (1 to 8 bytes)".into())
}

pub(super) fn layout(data: &[u8], start: usize) -> Result<Download<'_>, ScanError> {
    let eol = data[start..]
        .iter()
        .position(|b| matches!(b, b'\r' | b'\n'))
        .ok_or(ScanError::Truncated("Missing EPL GM file"))?
        + start;
    let header = std::str::from_utf8(&data[start + 2..eol]).map_err(|_| "Invalid EPL GM header")?;
    let end_name = header.rfind('"').ok_or("Missing EPL GM name")? + 1;
    let name = quoted_name(&header[..end_name])?;
    let count: usize = header[end_name..]
        .trim()
        .parse()
        .map_err(|_| "Invalid EPL GM byte count")?;
    if count > graphics::MAX_FILE_BYTES {
        return Err(ScanError::Limit("EPL GM exceeds 16 MiB"));
    }
    // A PCX file itself starts with LF. Only strip the LF in CRLF
    // when the following byte is the actual file signature.
    let payload = eol + 1 + usize::from(data[eol..].starts_with(b"\r\n\n"));
    if count > data.len() - payload {
        return Err(ScanError::Truncated("Truncated EPL GM file"));
    }
    Ok(Download {
        name,
        payload: payload..payload + count,
    })
}

#[derive(Default)]
pub(super) struct Files {
    images: ImageStore,
    pending_delete: Option<String>,
}

impl Files {
    pub(super) fn download(&mut self, data: &[u8], file: Download<'_>) -> Result<(), ScanError> {
        let (image, _) = graphics::pcx(&data[file.payload])?;
        self.pending_delete = None;
        self.images.put(file.name.to_owned(), image)
    }

    pub(super) fn erase(&mut self, s: &str) -> Result<(), ScanError> {
        let name = quoted_name(s)?;
        // Flash printers require a second delete for an individual file.
        if name == "*" {
            self.images.remove_matching(|_| true);
            self.pending_delete = None;
        } else if self.pending_delete.as_deref() == Some(name) {
            self.images.remove(name);
            self.pending_delete = None;
        } else {
            self.pending_delete = Some(name.to_owned());
        }
        Ok(())
    }

    pub(super) fn recall(
        &mut self,
        s: &str,
        ref_x: i32,
        ref_y: i32,
    ) -> Result<LabelElement, ScanError> {
        let mut args = s.splitn(3, ',').map(str::trim);
        let mut coordinate = |offset: i32| {
            args.next()
                .and_then(|s| s.parse::<i32>().ok())
                .map(|v| v.saturating_add(offset))
                .ok_or("Invalid EPL GG coordinate")
        };
        let position = LabelPosition {
            x: coordinate(ref_x)?,
            y: coordinate(ref_y)?,
            ..Default::default()
        };
        let name = quoted_name(args.next().ok_or("Missing EPL GG name")?)?;
        let image = self
            .images
            .get(name)?
            .ok_or_else(|| format!("Unresolved EPL image {name:?}"))?;
        Ok(LabelElement::GraphicField(graphics::field(image, position)))
    }
}

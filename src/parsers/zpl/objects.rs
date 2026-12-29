use super::virtual_printer::VirtualPrinter;
use crate::elements::{
    font::{FontInfo, FontResources, TextProperties},
    stored_graphics::StoredGraphics,
};
use crate::job::ScanError;
use std::{collections::HashMap, sync::Arc};

pub(super) const MAX_BYTES: usize = 16 * 1024 * 1024;

struct StoredFont {
    bytes: Arc<[u8]>,
    cell: Option<(u16, u16)>,
}

#[derive(Default)]
pub(super) struct Fonts {
    files: HashMap<String, StoredFont>,
    legacy: HashMap<String, Vec<u8>>,
    links: Vec<(String, String)>,
    pub properties: Option<TextProperties>,
}

fn key(name: &str, ext: &str) -> String {
    let name = name.trim().to_ascii_uppercase();
    let mut name = if name.contains(':') {
        name
    } else {
        format!("R:{name}")
    };
    if name.ends_with(':') {
        name.push_str("UNKNOWN")
    }
    if !name.contains('.') {
        name.push('.');
        name.push_str(ext)
    }
    name
}

pub(super) fn wildcard(pattern: &str, value: &str) -> bool {
    let (p, s) = (pattern.as_bytes(), value.as_bytes());
    let (mut i, mut j, mut star, mut back) = (0, 0, None, 0);
    while j < s.len() {
        if i < p.len() && (p[i] == b'?' || p[i] == s[j]) {
            i += 1;
            j += 1
        } else if p.get(i) == Some(&b'*') {
            star = Some(i);
            i += 1;
            back = j
        } else if let Some(k) = star {
            back += 1;
            j = back;
            i = k + 1
        } else {
            return false;
        }
    }
    p[i..].iter().all(|b| *b == b'*')
}

impl Fonts {
    pub fn find(&self, name: &str) -> Option<String> {
        let k = key(name, "FNT");
        (self.files.contains_key(&k) || self.legacy.contains_key(&k)).then_some(k)
    }
    pub fn remove(&mut self, name: &str) {
        if !name.contains('.') {
            return;
        }
        let key = key(name, "FNT");
        if key.contains('*') {
            self.files.retain(|k, _| !wildcard(&key, k));
            self.legacy.retain(|k, _| !wildcard(&key, k));
        } else {
            self.files.remove(&key);
            self.legacy.remove(&key);
        }
    }
    pub fn needs_intellifont(&self, name: &str) -> bool {
        self.legacy.contains_key(&key(name, "FNT"))
    }
    fn store(
        &mut self,
        name: String,
        bytes: Vec<u8>,
        cell: Option<(u16, u16)>,
    ) -> Result<(), String> {
        if ab_glyph::FontRef::try_from_slice(&bytes).is_err() {
            return Err(format!("Invalid or unsupported downloadable font {name}"));
        }
        self.legacy.remove(&name);
        self.files.insert(
            name,
            StoredFont {
                bytes: bytes.into(),
                cell,
            },
        );
        Ok(())
    }
    pub fn link(&mut self, p: &[&str]) {
        if p.len() < 3 {
            return;
        }
        let ext = key(p[0], "TTF");
        let base = if p[1].contains(':') {
            key(p[1], "FNT")
        } else if p[1].starts_with('*') {
            format!("*:{}", p[1].trim().to_ascii_uppercase())
        } else {
            key(p[1], "FNT")
        };
        match p[2].trim() {
            "1" if !self.links.contains(&(base.clone(), ext.clone())) => {
                self.links.push((base, ext))
            }
            "0" => self.links.retain(|(b, e)| b != &base || e != &ext),
            _ => {}
        }
    }
    pub fn bind(&self, mut font: FontInfo) -> FontInfo {
        let family = super::zebra_fonts::international_family(&font.name);
        let calibrated_latin = font.face == crate::elements::font_face::FontFace::CondensedBold;
        if family.is_none()
            && self.files.is_empty()
            && self.links.is_empty()
            && self.properties.is_none()
        {
            if calibrated_latin {
                static LATIN: std::sync::LazyLock<Arc<FontResources>> =
                    std::sync::LazyLock::new(|| {
                        Arc::new(FontResources {
                            calibrated_latin: true,
                            ..Default::default()
                        })
                    });
                font.resources = Some(LATIN.clone());
            }
            return font;
        }
        let name = match font.name.as_str() {
            "E" | "H" => format!("Z:{}8.FNT", font.name),
            "GS" => "Z:GS.FNT".to_owned(),
            f if f.len() == 1 => format!("Z:{f}.FNT"),
            _ => key(&font.name, "FNT"),
        };
        // Retain compatibility with links and objects addressed by the
        // shorter OCR filenames. Prefer the explicit 8 dpmm object.
        let short = match font.name.as_str() {
            "E" => Some("Z:E.FNT"),
            "H" => Some("Z:H.FNT"),
            _ => None,
        };
        let primary = self
            .files
            .get(&name)
            .or_else(|| short.and_then(|s| self.files.get(s)));
        let fallbacks: Vec<_> = self
            .links
            .iter()
            .filter(|(base, _)| wildcard(base, &name) || short.is_some_and(|s| wildcard(base, s)))
            .filter_map(|(_, ext)| self.files.get(ext).map(|f| f.bytes.clone()))
            .take(5)
            .collect();
        if calibrated_latin
            || family.is_some()
            || primary.is_some()
            || !fallbacks.is_empty()
            || self.properties.is_some()
        {
            font.resources = Some(Arc::new(FontResources {
                calibrated_latin: calibrated_latin && primary.is_none(),
                family: family.filter(|_| primary.is_none()),
                primary: primary.map(|f| f.bytes.clone()),
                native_cell: primary.and_then(|f| f.cell),
                fallbacks,
                properties: self.properties.clone().unwrap_or_default(),
            }));
        }
        font
    }
}

pub(super) fn unhex(data: &[u8]) -> Result<Vec<u8>, ScanError> {
    let mut bytes = Vec::new();
    let mut high = None;
    for &b in data {
        if b.is_ascii_whitespace() {
            continue;
        }
        let nibble = char::from(b)
            .to_digit(16)
            .ok_or("Invalid hexadecimal object")? as u8;
        if let Some(first) = high.take() {
            if bytes.len() == MAX_BYTES {
                return Err(ScanError::Limit("Downloaded object exceeds 16 MiB"));
            }
            bytes.push(first << 4 | nibble)
        } else {
            high = Some(nibble);
        }
    }
    if high.is_some() {
        return Err(ScanError::Truncated(
            "Incomplete hexadecimal byte in object",
        ));
    }
    Ok(bytes)
}

fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

pub(super) fn ascii_bytes(data: &[u8], expected: usize) -> Result<Vec<u8>, ScanError> {
    if !data.starts_with(b":Z64:") && !data.starts_with(b":B64:") {
        return unhex(data);
    }
    let tail = &data[5..];
    let end = tail
        .iter()
        .position(|&b| b == b':')
        .ok_or("Missing object CRC")?;
    let body = &tail[..end];
    if body.len() > MAX_BYTES * 2 {
        return Err(ScanError::Limit("Encoded object exceeds 16 MiB"));
    }
    let checksum = tail[end + 1..].trim_ascii_end();
    let checksum = std::str::from_utf8(checksum)
        .ok()
        .filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|s| u16::from_str_radix(s, 16).ok())
        .ok_or("Invalid object CRC")?;
    if crc16(body) != checksum {
        return Err("Downloaded object CRC mismatch".into());
    }
    crate::hex::decode_base64_body(body, data[1] == b'Z', expected).map_err(Into::into)
}

fn count(s: &[u8]) -> Result<usize, ScanError> {
    let length = std::str::from_utf8(s)
        .ok()
        .and_then(|p| p.trim().parse().ok())
        .ok_or("Invalid downloaded object size")?;
    if length > MAX_BYTES {
        return Err(ScanError::Limit("Invalid downloaded object size"));
    }
    Ok(length)
}

pub(super) fn download(
    printer: &mut VirtualPrinter,
    command: &[u8],
    delim: u8,
) -> Result<(), ScanError> {
    let cmd = command[2].to_ascii_uppercase();
    if cmd == b'B' {
        let bitmap = super::bitmap_font::decode(&command[3..], delim)?;
        let name = key(&bitmap.name, "FNT");
        super::fs::validate_device(&name)?;
        return printer
            .fonts
            .store(name, bitmap.font, Some(bitmap.cell))
            .map_err(ScanError::from);
    }
    let mut fields = command[3..].splitn(if cmd == b'Y' { 6 } else { 3 }, |&b| b == delim);
    let path = std::str::from_utf8(fields.next().unwrap_or_default())
        .map_err(|_| "Invalid object filename")?;
    let (encoding, extension, length, row) = if cmd == b'Y' {
        let code = |s: Option<&[u8]>| {
            s.and_then(|s| s.first())
                .map(u8::to_ascii_uppercase)
                .unwrap_or_default()
        };
        let transport = code(fields.next());
        let kind = match fields
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase()
            .as_slice()
        {
            b"PAC" | b"NRD" | b"C" | b"F" | b"H" => 0, // Non-renderable device objects
            [c @ (b'B' | b'E' | b'G' | b'P' | b'T' | b'X')] => *c,
            [] if transport == b'P' => b'P',
            _ => b'G',
        };
        let length = count(fields.next().ok_or("Missing object size")?)?;
        let row = fields.next().unwrap_or_default();
        (
            transport,
            kind,
            length,
            if row.is_empty() { 0 } else { count(row)? },
        )
    } else {
        (
            b'A',
            b'T',
            count(fields.next().ok_or("Missing font size")?)?,
            0,
        )
    };
    let input = fields.next().ok_or("Missing downloaded object data")?;
    let bytes = match encoding {
        b'A' | b'P' => ascii_bytes(input, length)?,
        b'B' => input.to_vec(),
        b'C' => return Err("Unsupported AR-compressed object".into()),
        _ => return Err("Unknown object transport encoding".into()),
    };
    if bytes.len() < length {
        return Err(ScanError::Truncated(
            "Downloaded object length differs from declared size",
        ));
    }
    if bytes.len() != length {
        return Err("Downloaded object length differs from declared size".into());
    }
    let ext = match (cmd, extension) {
        (b'T', _) => "DAT",
        (b'U' | b'S', _) => "FNT",
        (_, b'P') => "PNG",
        (_, b'B') => "BMP",
        (_, b'X') => "PCX",
        (_, b'T') => "TTF",
        (_, b'E') => "TTE",
        _ => "GRF",
    };
    let name = key(path, ext);
    super::fs::validate_device(&name)?;
    if cmd == b'S' {
        printer.fonts.files.remove(&name);
        printer.fonts.legacy.insert(name, bytes);
        return Ok(());
    }
    if matches!(extension, b'T' | b'E') {
        return printer
            .fonts
            .store(name, bytes, None)
            .map_err(ScanError::from);
    }
    let (row_bytes, data) = match extension {
        b'G' => {
            if row == 0 || length == 0 || !length.is_multiple_of(row) {
                return Err("Invalid downloaded graphic row width".into());
            }
            (row, bytes)
        }
        b'B' | b'P' | b'X' => {
            let image = if extension == b'X' {
                crate::parsers::graphics::pcx(&bytes)?.0
            } else {
                crate::reverse::packed_image(&bytes)?
            };
            (image.row_bytes, image.bits)
        }
        _ => return Ok(()),
    };
    printer.saved_images.remove(&name);
    printer.stored_graphics.insert(
        name,
        StoredGraphics {
            total_bytes: data.len() as i32,
            row_bytes: row_bytes as i32,
            data,
        },
    );
    Ok(())
}

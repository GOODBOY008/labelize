//! Write the byte directory and printer stream as one unit. The same
//! field encoder validates samples, literal fields and bound variables.
use super::*;
use crate::template::{native_encoding, native_sample};
use image::GrayImage;
use std::io::Write;

mod dpl;

/// Native directory templates for EPL, TSPL, CPCL and DPL. ZPL uses
/// inline field markers and does not have a byte directory.
pub struct TemplateWriter {
    target: Target,
    charset: &'static str,
    body: Vec<u8>,
    slots: Vec<Slot>,
}

struct Slot {
    offset: usize,
    length: usize,
    object: usize,
    kind: String,
    codec: String,
    parameters: String,
}

impl Target {
    /// Select a device charset. UTF-8 is available for CPCL and TSPL.
    pub fn template(self, utf8: bool) -> Result<TemplateWriter> {
        let charset = if utf8 { "UTF-8" } else { "US-ASCII" };
        native_encoding(self.language, charset).map_err(error)?;
        Ok(TemplateWriter {
            target: self,
            charset,
            body: Vec::new(),
            slots: Vec::new(),
        })
    }
}

impl TemplateWriter {
    /// Append an object after checking its sample. A variable expression
    /// contains {{name}} and _HH-encoded literal bytes. With no expression,
    /// the encoded sample is a fixed field outside the directory.
    pub fn push(
        &mut self,
        object: usize,
        kind: &str,
        command: Command,
        expression: Option<&str>,
        sample: &str,
    ) -> Result<()> {
        if command.target != self.target || object == 0 || object > i32::MAX as usize {
            return Err(error("Invalid native field target or object number"));
        }
        if kind != command.base_kind && !(command.base_kind == "text" && kind.ends_with("-caption"))
        {
            return Err(error("The field kind does not match the printer command"));
        }
        let encoded = native_sample(
            self.target.language,
            self.charset,
            kind,
            &command,
            expression,
            sample,
        )
        .map_err(error)?;
        let value = expression.map(str::as_bytes).unwrap_or(&encoded);
        let size = command
            .head
            .len()
            .saturating_add(value.len())
            .saturating_add(command.tail.len());
        if self.body.len().saturating_add(size) > i32::MAX as usize {
            return Err(error("Template exceeds the field directory range"));
        }
        self.body.extend_from_slice(command.head.as_bytes());
        if expression.is_some() {
            self.slots.push(Slot {
                offset: self.body.len(),
                length: value.len(),
                object,
                kind: kind.into(),
                codec: command.codec,
                parameters: command.parameters,
            });
        }
        self.body.extend_from_slice(value);
        self.body.extend_from_slice(command.tail.as_bytes());
        Ok(())
    }

    /// Add stock commands and an optional monochrome background. The canvas
    /// supplies the page width. Pixels below 128 are ink. A blank canvas
    /// produces no image command. All offsets count bytes after the directory.
    pub fn finish(self, media: Media, canvas: &GrayImage) -> Result<Vec<u8>> {
        if self.slots.is_empty() {
            return Err(error("No variable fields in this template"));
        }
        let target = self.target;
        let (width, height) = canvas.dimensions();
        let frame = target.page(width, media)?;
        if height != target.page_height || width * height > 16 * 1024 * 1024 {
            return Err(error("Invalid native background dimensions"));
        }
        let mut prefix = frame.start.into_bytes();
        let mut suffix = frame.end.as_bytes().to_vec();
        if target.language == Language::Dpl {
            prefix = target.dpl_background(canvas, prefix, &mut suffix)?;
        } else {
            if target.language == Language::Cpcl && self.charset == "UTF-8" {
                prefix.extend_from_slice(b"COUNTRY UTF-8\r\n");
            }
            if canvas.pixels().any(|p| p[0] < 128) {
                prefix.extend_from_slice(&target.bitmap(width, &packed(canvas))?);
            }
            if target.language == Language::Tspl {
                let code = if self.charset == "UTF-8" {
                    "UTF-8"
                } else {
                    "1252"
                };
                prefix.extend_from_slice(format!("CODEPAGE {code}\r\n").as_bytes());
            }
        }
        if prefix.len().saturating_add(self.body.len()) > i32::MAX as usize {
            return Err(error("Template exceeds the field directory range"));
        }
        let mut bytes = format!(
            "LABELIZE-TPL/1 {} {}\n",
            target.language.name(),
            self.charset
        )
        .into_bytes();
        for slot in self.slots {
            writeln!(
                bytes,
                "{} {} {} {} {} {}",
                prefix.len() + slot.offset,
                slot.length,
                slot.object,
                slot.kind,
                slot.codec,
                slot.parameters
            )
            .expect("writing to memory");
        }
        bytes.push(b'\n');
        bytes.extend(prefix);
        bytes.extend(self.body);
        bytes.extend(suffix);
        Ok(bytes)
    }
}

fn packed(image: &GrayImage) -> Vec<u8> {
    let row = image.width().div_ceil(8) as usize;
    let mut bits = vec![0; row * image.height() as usize];
    for (x, y, p) in image.enumerate_pixels() {
        if p[0] < 128 {
            bits[y as usize * row + x as usize / 8] |= 0x80 >> (x % 8);
        }
    }
    bits
}

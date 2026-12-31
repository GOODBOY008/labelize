//! Write the byte directory and printer stream as one unit. The same
//! field encoder validates samples, literal fields and bound variables.
use super::*;
use crate::template::{
    marker, native_encoding, native_sample, FieldOrigin, NativeBarcode, PrintTemplate,
};
use image::GrayImage;
use std::io::Write;

mod dpl;
mod zpl;
pub use zpl::ZplText;

/// A single-page template using inline markers for ZPL or a byte directory
/// for EPL, TSPL, CPCL and DPL.
pub struct TemplateWriter {
    target: Target,
    charset: &'static str,
    body: Vec<u8>,
    slots: Vec<Slot>,
    origins: Vec<FieldOrigin>,
    fixed_barcodes: Vec<NativeBarcode>,
}

struct WrittenPage {
    bytes: Vec<u8>,
    origins: Vec<FieldOrigin>,
    fixed: Vec<NativeBarcode>,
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
        self.template_checked(utf8).map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::template].
    pub fn template_checked(self, utf8: bool) -> DeviceResult<TemplateWriter> {
        let charset = if utf8 { "UTF-8" } else { "US-ASCII" };
        native_encoding(self.language, charset)
            .map_err(|e| DeviceIssue::invalid("device.encoding", e).at(self))?;
        Ok(TemplateWriter::new(self, charset))
    }
}

impl TemplateWriter {
    fn new(target: Target, charset: &'static str) -> Self {
        Self {
            target,
            charset,
            body: Vec::new(),
            slots: Vec::new(),
            origins: Vec::new(),
            fixed_barcodes: Vec::new(),
        }
    }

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
        self.push_field(
            FieldOrigin {
                object: Some(object),
                expected: None,
            },
            kind,
            command,
            expression,
            sample,
        )
    }

    /// Add a native field and retain optional provenance in memory. Object
    /// numbers in a directory are required by its existing wire format.
    pub fn push_field(
        &mut self,
        origin: FieldOrigin,
        kind: &str,
        command: Command,
        expression: Option<&str>,
        sample: &str,
    ) -> Result<()> {
        self.push_field_checked(origin, kind, command, expression, sample)
            .map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::push_field].
    pub fn push_field_checked(
        &mut self,
        origin: FieldOrigin,
        kind: &str,
        command: Command,
        expression: Option<&str>,
        sample: &str,
    ) -> DeviceResult<()> {
        let invalid_sample = |msg| {
            let mut problem = DeviceIssue::invalid("field.encoding", msg).at(self.target);
            if !matches!(command.base_kind, "text" | "block") {
                problem.symbology = Some(command.base_kind);
            }
            problem
        };
        if let Some(b) = origin.expected
            && (b.right <= b.left || b.bottom <= b.top)
        {
            return Err(
                DeviceIssue::invalid("field.region", "Empty template field region").at(self.target),
            );
        }
        if command.target != self.target
            || origin
                .object
                .is_some_and(|n| n == 0 || n > i32::MAX as usize)
        {
            return Err(DeviceIssue::invalid(
                "field.target",
                "Invalid native field target or object number",
            )
            .at(self.target));
        }
        if kind != command.base_kind
            && !(matches!(command.base_kind, "text" | "block") && kind.ends_with("-caption"))
        {
            return Err(DeviceIssue::invalid(
                "field.kind",
                "The field kind does not match the printer command",
            )
            .at(self.target));
        }
        if self.target.language == Language::Zpl {
            let expression = expression.ok_or_else(|| {
                DeviceIssue::invalid(
                    "field.expression",
                    "ZPL markers require a variable expression",
                )
                .at(self.target)
            })?;
            let field = marker(kind, &command, expression, sample).map_err(invalid_sample)?;
            if self.body.len().saturating_add(field.len()) > i32::MAX as usize {
                return Err(
                    DeviceIssue::invalid("field.size", "Template exceeds the field range")
                        .at(self.target),
                );
            }
            self.body.extend_from_slice(&field);
            self.origins.push(origin);
            return Ok(());
        }
        let object = origin.object.ok_or_else(|| {
            DeviceIssue::invalid(
                "field.origin",
                "A directory field requires an object number",
            )
            .at(self.target)
        })?;
        let encoded = native_sample(
            self.target.language,
            self.charset,
            kind,
            &command,
            expression,
            sample,
        )
        .map_err(invalid_sample)?;
        let value = expression.map(str::as_bytes).unwrap_or(&encoded);
        let size = command
            .head
            .len()
            .saturating_add(value.len())
            .saturating_add(command.tail.len());
        if self.body.len().saturating_add(size) > i32::MAX as usize {
            return Err(DeviceIssue::invalid(
                "field.size",
                "Template exceeds the field directory range",
            )
            .at(self.target));
        }
        if expression.is_none() && !matches!(command.base_kind, "text" | "block") {
            self.fixed_barcodes.push(NativeBarcode {
                object,
                bytes: self.body.len()..self.body.len() + size,
            });
        }
        self.body.extend_from_slice(command.head.as_bytes());
        if expression.is_some() {
            self.origins.push(origin);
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
        self.write_page(media, canvas, false).map(|page| page.bytes)
    }

    /// Compile the same bytes as [Self::finish] and keep the source table
    /// attached. A new instance loaded only from the file cannot recover
    /// design-only origins.
    pub fn finish_with_origins(self, media: Media, canvas: &GrayImage) -> Result<PrintTemplate> {
        let language = self.target.language;
        let page = self.write_page(media, canvas, false)?;
        PrintTemplate::load(language, &page.bytes)?
            .with_origins(page.origins.into_iter(), page.fixed)
    }

    /// Finish a proof of only the fixed layer before any variable fields
    /// are added. This is an ordinary printer program without a template
    /// directory. The returned barcode offsets address that exact program.
    /// Check each real record independently after binding the complete template.
    pub fn finish_fixed(
        self,
        media: Media,
        canvas: &GrayImage,
    ) -> Result<(Vec<u8>, Vec<NativeBarcode>)> {
        let page = self.write_page(media, canvas, true)?;
        Ok((page.bytes, page.fixed))
    }

    /// Finish with the same validation and bytes as [Self::finish].
    pub fn finish_checked(self, media: Media, canvas: &GrayImage) -> DeviceResult<Vec<u8>> {
        Ok(self.checked_page(media, canvas, false)?.bytes)
    }

    /// Finish and preserve origin intervals. A failure in the writer or
    /// its directory never permits a fallback.
    pub fn finish_with_origins_checked(
        self,
        media: Media,
        canvas: &GrayImage,
    ) -> DeviceResult<PrintTemplate> {
        let target = self.target;
        let page = self.checked_page(media, canvas, false)?;
        PrintTemplate::load(target.language, &page.bytes)
            .and_then(|file| file.with_origins(page.origins.into_iter(), page.fixed))
            .map_err(|e| {
                DeviceIssue::wrapping("template.directory", e)
                    .at(target)
                    .failure()
            })
    }

    /// Retain device reasons when finishing the fixed-layer proof.
    pub fn finish_fixed_checked(
        self,
        media: Media,
        canvas: &GrayImage,
    ) -> DeviceResult<(Vec<u8>, Vec<NativeBarcode>)> {
        let page = self.checked_page(media, canvas, true)?;
        Ok((page.bytes, page.fixed))
    }

    fn frame(
        &self,
        media: Media,
        canvas: &GrayImage,
        fixed_only: bool,
    ) -> DeviceResult<PageCommands> {
        let target = self.target;
        if fixed_only && (!self.origins.is_empty() || !self.slots.is_empty()) {
            return Err(DeviceIssue::invalid(
                "template.unexpected_variable",
                "Cannot include variables in a fixed layer",
            )
            .at(target));
        }
        if !fixed_only && self.origins.is_empty() {
            return Err(DeviceIssue::invalid(
                "template.no_variables",
                "No variable fields in this template",
            )
            .at(target));
        }
        let (width, height) = canvas.dimensions();
        let frame = target.page_checked(width, media)?;
        if height != target.page_height || width * height > 16 * 1024 * 1024 {
            return Err(DeviceIssue::invalid(
                "template.canvas",
                "Invalid native background dimensions",
            )
            .at(target));
        }
        Ok(frame)
    }

    fn write_page(self, media: Media, canvas: &GrayImage, fixed_only: bool) -> Result<WrittenPage> {
        let frame = self.frame(media, canvas, fixed_only)?;
        self.emit(frame, canvas, fixed_only)
    }

    fn checked_page(
        self,
        media: Media,
        canvas: &GrayImage,
        fixed_only: bool,
    ) -> DeviceResult<WrittenPage> {
        let frame = self.frame(media, canvas, fixed_only)?;
        let target = self.target;
        self.emit(frame, canvas, fixed_only).map_err(|e| {
            DeviceIssue::wrapping("template.writer", e)
                .at(target)
                .failure()
        })
    }

    fn emit(
        self,
        frame: PageCommands,
        canvas: &GrayImage,
        fixed_only: bool,
    ) -> Result<WrittenPage> {
        let target = self.target;
        let width = canvas.width();
        if target.language == Language::Zpl {
            let mut bytes = if canvas.pixels().any(|p| p[0] < 128) {
                target.zpl_background(canvas, &frame)?
            } else {
                frame.start.into_bytes()
            };
            bytes.extend_from_slice(b"^CI28\n");
            bytes.extend(self.body);
            bytes.extend_from_slice(frame.end.as_bytes());
            return Ok(WrittenPage {
                bytes,
                origins: self.origins,
                fixed: Vec::new(),
            });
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
        let mut bytes = if fixed_only {
            Vec::new()
        } else {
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
            bytes
        };
        // Ranges are relative to the printer program, excluding the directory.
        let mut fixed = self.fixed_barcodes;
        for symbol in &mut fixed {
            symbol.bytes.start += prefix.len();
            symbol.bytes.end += prefix.len();
        }
        bytes.extend(prefix);
        bytes.extend(self.body);
        bytes.extend(suffix);
        Ok(WrittenPage {
            bytes,
            origins: self.origins,
            fixed,
        })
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

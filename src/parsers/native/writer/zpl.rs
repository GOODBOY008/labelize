//! Inline variable fields use the same grammar as the legacy reader.
//! Text block positioning is in local dots before applying the orientation.
use super::*;

/// Input for a ZPL variable text field. A named font is a path on the
/// printer. No local font file or sample text is embedded in the result.
#[derive(Debug, Clone, Copy)]
pub struct ZplText<'a> {
    pub font: &'a str,
    pub size: u32,
    pub horizontal: Align,
    pub vertical: Align,
    pub wrap: bool,
    pub line_spacing: f64,
    pub reverse: bool,
}

impl Default for ZplText<'_> {
    fn default() -> Self {
        Self {
            font: "",
            size: 24,
            horizontal: Align::Start,
            vertical: Align::Start,
            wrap: false,
            line_spacing: 1.,
            reverse: false,
        }
    }
}

impl Target {
    /// Start a ZPL template. Unlike a directory target this uses inline
    /// field markers and UTF-8. The regular directory API remains unchanged.
    pub fn zpl_template(self) -> Result<TemplateWriter> {
        self.zpl_template_checked().map_err(Into::into)
    }

    /// Start an inline template while preserving the target on error.
    pub fn zpl_template_checked(self) -> DeviceResult<TemplateWriter> {
        if self.language != Language::Zpl {
            return Err(
                DeviceIssue::invalid("device.inline_template", "Expected a ZPL target").at(self),
            );
        }
        Ok(TemplateWriter::new(self, "UTF-8"))
    }

    /// A complete bitmap-only program, with explicit media and dot density.
    pub fn zpl_bitmap(self, canvas: &GrayImage) -> Result<Vec<u8>> {
        let frame = self.page(canvas.width(), Media::Printer)?;
        let mut bytes = self.zpl_background(canvas, &frame)?;
        bytes.extend_from_slice(frame.end.as_bytes());
        Ok(bytes)
    }

    pub(super) fn zpl_background(
        self,
        canvas: &GrayImage,
        frame: &PageCommands,
    ) -> Result<Vec<u8>> {
        if self.language != Language::Zpl
            || canvas.height() != self.page_height
            || u64::from(canvas.width()) * u64::from(canvas.height()) > 16 * 1024 * 1024
        {
            return Err(error("Invalid ZPL background dimensions"));
        }
        let mut program = frame.start.clone();
        crate::reverse::zpl_fields(
            &mut program,
            &packed(canvas),
            canvas.width().div_ceil(8) as usize,
        );
        Ok(program.into_bytes())
    }

    /// Use the sample for line count and alignment, never for field data.
    pub fn zpl_text(self, area: InkBox, style: ZplText<'_>, sample: &str) -> Result<Command> {
        self.zpl_text_checked(area, style, sample)
            .map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::zpl_text].
    pub fn zpl_text_checked(
        self,
        area: InkBox,
        style: ZplText<'_>,
        sample: &str,
    ) -> DeviceResult<Command> {
        area.displayed()
            .map_err(|e| DeviceIssue::wrapping("field.bounds", e).at(self))?;
        if style.font.is_empty() && sample.chars().any(|ch| ch as u32 > 255) {
            return Err(DeviceIssue::invalid(
                "font.required",
                "Set the device font path for this Unicode text (for example E:MYFONT.TTF)",
            )
            .at(self));
        }
        if style.wrap && style.vertical != Align::Start {
            return Err(DeviceIssue::invalid(
                "text.alignment",
                "Wrapped variable text requires top vertical alignment",
            )
            .at(self));
        }
        let step = (f64::from(style.size) * style.line_spacing).ceil();
        if !step.is_finite()
            || step <= 0.
            || step > u32::MAX as f64
            || style.size == 0
            || style.size > area.height
        {
            return Err(
                DeviceIssue::invalid("font.size", "Invalid text size or line spacing").at(self),
            );
        }
        let step = step as u32;
        let lines = u32::try_from(sample.lines().count().max(1))
            .map_err(|_| DeviceIssue::invalid("text.lines", "Too many text lines").at(self))?;
        let extra = area.height - style.size;
        if lines - 1 > extra / step {
            return Err(
                DeviceIssue::invalid("text.height", "Text height exceeds the object").at(self),
            );
        }
        let height = style.size + (lines - 1) * step;
        let top = style.vertical.offset(area.height - height);
        let pos = area
            .locate(
                0,
                top,
                area.width,
                if style.wrap { area.height } else { height },
            )
            .map_err(|e| DeviceIssue::wrapping("field.bounds", e).at(self))?;
        let block = style.wrap
            || lines > 1
            || pos.orientation != Normal
            || style.horizontal != Align::Start;
        let max = if style.wrap { 1 + extra / step } else { lines };
        self.text_command(
            pos,
            style,
            block.then_some((max, i64::from(step) - i64::from(style.size))),
        )
    }

    /// A linear symbol's human-readable line is an independent, centered field.
    pub fn zpl_caption(
        self,
        area: InkBox,
        style: ZplText<'_>,
        top: u32,
        height: u32,
    ) -> Result<Command> {
        self.zpl_caption_checked(area, style, top, height)
            .map_err(Into::into)
    }

    /// Preserve structured constraints from [Self::zpl_caption].
    pub fn zpl_caption_checked(
        self,
        area: InkBox,
        style: ZplText<'_>,
        top: u32,
        height: u32,
    ) -> DeviceResult<Command> {
        let pos = area
            .locate(0, top, area.width, height)
            .map_err(|e| DeviceIssue::wrapping("caption.fit", e).at(self))?;
        self.text_command(
            pos,
            ZplText {
                horizontal: Align::Center,
                ..style
            },
            Some((1, 0)),
        )
    }

    fn text_command(
        self,
        pos: InkBox,
        style: ZplText<'_>,
        block: Option<(u32, i64)>,
    ) -> DeviceResult<Command> {
        if self.language != Language::Zpl
            || (!style.font.is_empty()
                && !self
                    .font_path()
                    .is_some_and(|rule| rule.accepts(style.font)))
            || !(1..=32000).contains(&style.size)
        {
            return Err(DeviceIssue::invalid(
                "font.path",
                "Expected a ZPL target, a valid size and a printer font path such as E:MYFONT.TTF",
            )
            .at(self));
        }
        let reverse = if style.reverse { "^FR" } else { "" };
        let mut head = format!("^FO{},{}{reverse}", pos.x, pos.y);
        let r = ["N", "R", "I", "B"][pos.orientation as usize];
        let s = style.size;
        if style.font.is_empty() {
            head.push_str(&format!("^A0{r},{s},{s}"));
        } else {
            head.push_str(&format!("^A@{r},{s},{s},{}", style.font));
        }
        let base_kind = if let Some((lines, spacing)) = block {
            if lines > 9999 || !(-9999..=9999).contains(&spacing) {
                return Err(DeviceIssue::invalid(
                    "text.block",
                    "Invalid field block line count or spacing",
                )
                .at(self));
            }
            let align = match style.horizontal {
                Align::Start => 'L',
                Align::Center => 'C',
                Align::End => 'R',
            };
            head.push_str(&format!("^FB{},{lines},{spacing},{align},0", pos.width));
            "block"
        } else {
            "text"
        };
        head.push_str("^FH^FD");
        Ok(Command {
            target: self,
            base_kind,
            head,
            tail: "^FS\n",
            codec: "zpl".into(),
            parameters: "-".into(),
        })
    }
}

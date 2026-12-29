//! Inline variable fields use the same grammar as the legacy reader.
//! Text block positioning is in local dots before applying the orientation.
use super::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

impl Align {
    pub fn offset(self, free: u32) -> u32 {
        match self {
            Self::Start => 0,
            Self::Center => free / 2,
            Self::End => free,
        }
    }
}

impl InkBox {
    /// Bounds on the paper, with width and height exchanged at a quarter turn.
    pub fn displayed(self) -> Result<Bounds> {
        if self.width == 0
            || self.height == 0
            || [self.x, self.y, self.width, self.height]
                .into_iter()
                .any(|n| n > 32000)
        {
            return Err(error("Invalid native field bounds"));
        }
        let (w, h) = match self.orientation {
            Rotated90 | Rotated270 => (self.height, self.width),
            _ => (self.width, self.height),
        };
        Ok(Bounds {
            left: self.x as i32,
            top: self.y as i32,
            right: (self.x + w) as i32,
            bottom: (self.y + h) as i32,
        })
    }

    /// Locate an unrotated subfield inside this object. Transform its
    /// top left exactly once, before device-specific anchor conversion.
    pub fn locate(self, left: u32, top: u32, width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(error("Empty native field"));
        }
        self.locate_inner(left, top, width, height, 0)
    }

    fn locate_inner(
        self,
        left: u32,
        top: u32,
        width: u32,
        height: u32,
        slack: u32,
    ) -> Result<Self> {
        self.displayed()?;
        if u64::from(left) + u64::from(width) > u64::from(self.width)
            || u64::from(top) + u64::from(height) > u64::from(self.height + slack)
        {
            return Err(error("Field exceeds its expected area"));
        }
        let right = self.width - left - width;
        let bottom = self.height.saturating_sub(top + height);
        let (dx, dy) = match self.orientation {
            Normal => (left, top),
            Rotated90 => (bottom, left),
            Rotated180 => (right, bottom),
            Rotated270 => (top, right),
        };
        let placed = Self {
            x: self.x + dx,
            y: self.y + dy,
            width,
            height,
            ..self
        };
        // Empty sample text still has a valid alignment point.
        if placed.x > 32000 || placed.y > 32000 {
            return Err(error("Invalid native field position"));
        }
        Ok(placed)
    }
}

impl ResidentFont {
    /// Align a measured line. A caption can supply a top chosen by barcode
    /// layout. Its lower edge may round by one dot on the resident font grid.
    pub fn aligned_command(
        &self,
        area: InkBox,
        extent: TextExtent,
        horizontal: Align,
        vertical: Align,
        caption_top: Option<u32>,
    ) -> Result<Command> {
        if extent.width > area.width || extent.height > area.height {
            return Err(error(
                "Sample text exceeds the object at this device font size",
            ));
        }
        let x = horizontal.offset(area.width - extent.width);
        let y = caption_top.unwrap_or_else(|| vertical.offset(area.height - extent.height));
        let pos = area.locate_inner(
            x,
            y,
            extent.width,
            extent.height,
            u32::from(caption_top.is_some()),
        )?;
        self.command(pos.x, pos.y, pos.orientation, extent)
    }
}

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

pub(in crate::parsers::native) fn valid_font(font: &str) -> bool {
    let b = font.as_bytes();
    b.is_empty()
        || ((3..=128).contains(&b.len())
            && b"REBAZ".contains(&b[0])
            && b[1] == b':'
            && b[2..]
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(c)))
}

impl Target {
    /// Start a ZPL template. Unlike a directory target this uses inline
    /// field markers and UTF-8. The regular directory API remains unchanged.
    pub fn zpl_template(self) -> Result<TemplateWriter> {
        if self.language != Language::Zpl {
            return Err(error("Expected a ZPL target"));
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
        area.displayed()?;
        if style.font.is_empty() && sample.chars().any(|ch| ch as u32 > 255) {
            return Err(error(
                "Set the device font path for this Unicode text (for example E:MYFONT.TTF)",
            ));
        }
        if style.wrap && style.vertical != Align::Start {
            return Err(error(
                "Wrapped variable text requires top vertical alignment",
            ));
        }
        let step = (f64::from(style.size) * style.line_spacing).ceil();
        if !step.is_finite()
            || step <= 0.
            || step > u32::MAX as f64
            || style.size == 0
            || style.size > area.height
        {
            return Err(error("Invalid text size or line spacing"));
        }
        let step = step as u32;
        let lines = u32::try_from(sample.lines().count().max(1))
            .map_err(|_| error("Too many text lines"))?;
        let extra = area.height - style.size;
        if lines - 1 > extra / step {
            return Err(error("Text height exceeds the object"));
        }
        let height = style.size + (lines - 1) * step;
        let top = style.vertical.offset(area.height - height);
        let pos = area.locate(
            0,
            top,
            area.width,
            if style.wrap { area.height } else { height },
        )?;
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
        let pos = area.locate(0, top, area.width, height)?;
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
    ) -> Result<Command> {
        if self.language != Language::Zpl
            || !valid_font(style.font)
            || !(1..=32000).contains(&style.size)
        {
            return Err(error(
                "Expected a ZPL target, a valid size and a printer font path such as E:MYFONT.TTF",
            ));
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
                return Err(error("Invalid field block line count or spacing"));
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

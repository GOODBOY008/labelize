use super::text_alignment::TextAlignment;

#[derive(Clone, Debug)]
pub struct FieldBlock {
    pub max_width: i32,
    pub max_lines: i32,
    /// Physical block height in dots, when constrained by the source.
    pub max_height: Option<i32>,
    pub line_spacing: i32,
    pub alignment: TextAlignment,
    pub hanging_indent: i32,
    /// Break words that exceed the line width at character boundaries.
    pub wrap_long_words: bool,
    /// Draw excess lines over the final line slot instead of discarding them.
    pub overwrite_last_line: bool,
}

impl FieldBlock {
    /// Alignment-only fields keep all text even if it exceeds the range.
    pub(crate) fn alignment_only(&self) -> bool {
        !self.wrap_long_words && !self.overwrite_last_line && self.max_height.is_none()
    }

    /// Hanging indents reduce the space for continuation lines. Center
    /// and right alignment still use the full field as their reference.
    pub(crate) fn wrap_width(&self, line: usize) -> f32 {
        let width = self.max_width.max(0);
        let indent = self.line_indent(line);
        if indent < width {
            (width - indent) as f32
        } else {
            width as f32
        }
    }

    fn line_indent(&self, line: usize) -> i32 {
        if line == 0 {
            0
        } else {
            self.hanging_indent.max(0)
        }
    }

    pub(crate) fn line_offset(&self, line: usize, advance: f32) -> f32 {
        let slack = self.max_width as f32 - advance;
        if self.alignment_only() && slack < 0. {
            return 0.;
        }
        match self.alignment {
            TextAlignment::Center => slack / 2.0,
            TextAlignment::Right => slack,
            TextAlignment::Left | TextAlignment::Justified => self.line_indent(line) as f32,
        }
    }

    /// Word-wrapped, overprinting blocks centre the word separators along
    /// with the words. Alignment-only and height-bounded blocks centre ink.
    pub(crate) fn centers_word_separators(&self) -> bool {
        self.alignment == TextAlignment::Center && self.wrap_long_words && self.overwrite_last_line
    }

    pub(crate) fn line_limit(&self) -> usize {
        if self.overwrite_last_line {
            usize::MAX
        } else {
            self.max_lines.max(1) as usize
        }
    }
}

impl Default for FieldBlock {
    fn default() -> Self {
        FieldBlock {
            max_width: 0,
            max_lines: 1,
            max_height: None,
            line_spacing: 0,
            alignment: TextAlignment::Left,
            hanging_indent: 0,
            wrap_long_words: false,
            overwrite_last_line: false,
        }
    }
}

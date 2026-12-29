use super::field_alignment::FieldAlignment;
use super::field_block::FieldBlock;
use super::font::FontInfo;
use super::label_position::LabelPosition;
use super::reverse_print::ReversePrint;
use super::text_flow::TextFlow;

#[derive(Clone, Debug)]
pub struct TextField {
    pub reverse_print: ReversePrint,
    pub font: FontInfo,
    pub position: LabelPosition,
    pub alignment: FieldAlignment,
    pub text: String,
    pub flow: TextFlow,
    pub block: Option<FieldBlock>,
}

impl TextField {
    pub(crate) fn is_knockout(&self) -> bool {
        self.reverse_print.value
            && self.flow.reverse_inset.is_some()
            && self.block.as_ref().is_some_and(|b| b.max_height.is_some())
    }

    pub(crate) fn vertical_pitch(&self) -> f64 {
        self.flow.line_height.unwrap_or(self.font.height)
    }
}

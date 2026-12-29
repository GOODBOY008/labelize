use super::label_position::LabelPosition;
use super::reverse_print::ReversePrint;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicFieldFormat {
    Hex = 1,
    Raw = 2,
    AR = 3,
}

/// How a graphic field combines with what is already on the canvas.
/// `Overwrite` paints both paper and ink. `Or` adds ink without clearing
/// existing content, and `Xor` toggles only the ink pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GraphicFieldMode {
    #[default]
    Overwrite,
    Or,
    Xor,
}

#[derive(Clone, Debug)]
pub struct GraphicField {
    pub reverse_print: ReversePrint,
    pub position: LabelPosition,
    pub format: GraphicFieldFormat,
    pub data_bytes: i32,
    pub total_bytes: i32,
    pub row_bytes: i32,
    pub data: Vec<u8>,
    pub magnification_x: i32,
    pub magnification_y: i32,
    /// Blend with existing canvas content (default: overwrite).
    pub mode: GraphicFieldMode,
    /// When true, cleared bits print black. Otherwise set bits print black.
    pub zero_bits_black: bool,
}

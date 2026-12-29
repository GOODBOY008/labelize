/// Coordinate reference before whole-page rotation and reflection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PositionReference {
    /// Use local coordinates, or both previous axes for automatic placement.
    #[default]
    Field,
    /// Only the X coordinate is automatic.
    PreviousX,
    /// Only the Y coordinate is automatic.
    PreviousY,
    /// Explicit print-buffer coordinates, independent of field offsets.
    Page,
}

/// Local operation about a field's anchor, before printing the page.
/// Cardinal field orientations still control the reading direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldTransform {
    #[default]
    None,
    /// Reflect a text or barcode field about the vertical line through its origin.
    MirrorX,
    /// Rotate scalable text clockwise, in degrees.
    Rotate(u16),
}

#[derive(Clone, Debug, Default)]
pub struct LabelPosition {
    pub x: i32,
    pub y: i32,
    pub calculate_from_bottom: bool,
    /// Continue from the preceding field, on both axes by default.
    pub automatic_position: bool,
    pub reference: PositionReference,
    pub transform: FieldTransform,
    /// Anchor a graphic or barcode at its right edge, or at the end of its
    /// rotated baseline for typeset fields. Text uses `TextField::alignment`.
    pub right_anchored: bool,
    /// `y` is measured upward from the label's bottom edge (Datamax-style
    /// bottom-left home). The renderer anchors the object's bottom edge
    /// there once the canvas and object heights are known. Orthogonal to
    /// `calculate_from_bottom` (^FT-style baseline anchoring in top-down
    /// coordinates).
    pub from_bottom: bool,
}

/// Left edge of a half-open interval reflected about a vertical line.
pub(crate) fn reflected_x(axis: i32, x: i32, width: i32) -> i32 {
    let left = 2 * i64::from(axis) - i64::from(x) - i64::from(width);
    left.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

impl LabelPosition {
    pub(crate) fn follows_x(&self) -> bool {
        self.automatic_position
            && matches!(
                self.reference,
                PositionReference::Field | PositionReference::PreviousX
            )
    }

    pub(crate) fn follows_y(&self) -> bool {
        self.automatic_position
            && matches!(
                self.reference,
                PositionReference::Field | PositionReference::PreviousY
            )
    }

    /// Translate fixed coordinates only. A continued axis already includes
    /// any translation applied to the preceding field.
    pub(crate) fn translate(&mut self, dx: i32, dy: i32) {
        if self.reference == PositionReference::Page {
            return;
        }
        if !self.follows_x() {
            self.x = self.x.saturating_add(dx);
        }
        if !self.follows_y() {
            self.y = self.y.saturating_add(dy);
        }
    }

    pub fn add(&self, other: &LabelPosition) -> LabelPosition {
        let mut result = self.clone();
        result.translate(other.x, other.y);
        result
    }
}

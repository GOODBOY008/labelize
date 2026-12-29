//! Half-open rectangles in output dots. Negative margins matter when ink
//! fits on the paper but there is insufficient whitespace to scan it.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Barcode {
    /// Leading, trailing and side margins in modules, before rotation.
    /// Non-retail margins follow the label designer's conservative defaults.
    fn quiet(self) -> (i32, i32, i32) {
        if let Some(retail) = self.retail() {
            let (left, right) = retail.quiet_zones();
            return (left, right, 0);
        }
        let margin = match self {
            Qr(_) => 4,
            DataMatrix { .. } => 1,
            Pdf417 { .. } | Aztec => 2,
            _ => 10,
        };
        (margin, margin, if self.matrix() { margin } else { 0 })
    }

    /// Recommended modules on each end for a symmetrically padded design.
    pub fn symmetric_quiet(self) -> u16 {
        let (start, end, _) = self.quiet();
        start.max(end) as u16
    }
}

impl Bounds {
    fn with_margins(self, kind: Barcode, module: u32, orientation: FieldOrientation) -> Self {
        let (a, b, s) = kind.quiet();
        let (left, top, right, bottom) = match orientation {
            Normal => (a, s, b, s),
            Rotated90 => (s, a, s, b),
            Rotated180 => (b, s, a, s),
            Rotated270 => (s, b, s, a),
        };
        let pitch = module as i32;
        Self {
            left: self.left - left * pitch,
            top: self.top - top * pitch,
            right: self.right + right * pitch,
            bottom: self.bottom + bottom * pitch,
        }
    }
}

impl Target {
    // Convert back from the actual device grid so the caller can decide
    // whether rounding or a quiet margin crossing the paper edge is acceptable.
    pub(super) fn bounds(
        self,
        ink: InkBox,
        kind: Barcode,
        module: u32,
        device: (u32, u32, u32, u32),
    ) -> (Bounds, Bounds) {
        let (column, row, bars, guard) = device;
        let mut left = ink.x as i32;
        let mut top = ink.y as i32;
        let mut width = ink.width as i32;
        let mut height = ink.height as i32;
        if self.language == Language::Dpl {
            let dots = |units: u32| ((units * self.dpmm + 5) / 10) as i32;
            if !kind.matrix() {
                height = dots(bars) + guard as i32;
            }
            let (dx, dy) = field_anchor(width, height, ink.orientation, true, false);
            left = dots(column) - dx;
            top = self.page_height as i32 - dots(row) - dy;
        }
        if matches!(ink.orientation, Rotated90 | Rotated270) {
            std::mem::swap(&mut width, &mut height);
        }
        let visible = Bounds {
            left,
            top,
            right: left + width,
            bottom: top + height,
        };
        (visible, visible.with_margins(kind, module, ink.orientation))
    }
}

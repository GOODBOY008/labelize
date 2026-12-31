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
    /// Geometry before rotation. The final native check can have a different
    /// scope from the recommended blank space in the design.
    pub fn margin_policy(self) -> MarginPolicy {
        use crate::margins::*;
        match self {
            Code128 => CODE128,
            Code39 => CODE39,
            Itf => ITF,
            Ean13 => EAN13,
            Ean8 => EAN8,
            Upca => UPCA,
            Qr(_) => QR,
            DataMatrix { .. } => DATAMATRIX,
            Pdf417 { .. } => PDF417,
            Aztec => AZTEC,
        }
    }

    pub(super) fn quiet(self) -> (i32, i32, i32) {
        let [l, t, r, _] = self.margin_policy().design_modules;
        (l.into(), r.into(), t.into())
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

    pub(super) fn locate_inner(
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

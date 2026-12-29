use crate::elements::field_alignment::FieldAlignment;
use crate::elements::field_orientation::FieldOrientation;
use crate::elements::label_position::LabelPosition;
use crate::elements::text_field::TextField;

#[derive(Clone)]
pub struct DrawerState {
    pub auto_pos_x: f64,
    pub auto_pos_y: f64,
}

impl Default for DrawerState {
    fn default() -> Self {
        DrawerState {
            auto_pos_x: 0.0,
            auto_pos_y: 0.0,
        }
    }
}

impl DrawerState {
    pub fn new() -> Self {
        Self::default()
    }

    fn anchor(&self, p: &LabelPosition) -> (f64, f64) {
        let x = if p.follows_x() {
            self.auto_pos_x
        } else {
            f64::from(p.x)
        };
        let y = if p.follows_y() {
            self.auto_pos_y
        } else {
            f64::from(p.y)
        };
        (x, y)
    }

    pub(crate) fn resolve(&self, p: &mut LabelPosition) {
        let (x, y) = self.anchor(p);
        p.x = x as i32;
        p.y = y as i32;
        p.automatic_position = false;
    }

    /// Track the other end of the baseline in page coordinates. A typeset
    /// field gives us one endpoint directly. A page origin gives us a
    /// corner of the displayed rectangle, even when the pen runs upward.
    pub(crate) fn advance(
        &mut self,
        p: &LabelPosition,
        orientation: FieldOrientation,
        right: bool,
        width: f64,
        height: f64,
        ascent: f64,
    ) {
        use FieldOrientation::*;
        let (x, y) = self.anchor(p);
        let w = if right { -width } else { width };
        let (dx, dy) = if p.calculate_from_bottom {
            match orientation {
                Normal => (w, 0.),
                Rotated90 => (0., w),
                Rotated180 => (-w, 0.),
                Rotated270 => (0., -w),
            }
        } else {
            let (left, end) = if right { (-height, 0.) } else { (0., width) };
            match orientation {
                Normal => (w, ascent),
                Rotated90 => (left + height - ascent, end),
                Rotated180 => (0., height - ascent),
                Rotated270 => (left + ascent, width - end),
            }
        };
        self.auto_pos_x = x + dx;
        self.auto_pos_y = y + dy;
    }

    pub(crate) fn advance_symbol(
        &mut self,
        position: &LabelPosition,
        orientation: FieldOrientation,
        (width, height): (u32, u32),
    ) {
        self.advance(
            position,
            orientation,
            position.right_anchored,
            width.into(),
            height.into(),
            height.into(),
        );
    }

    pub fn update_automatic_text_position(&mut self, text: &TextField, w: f64) {
        self.advance_text(text, w, text.font.height);
    }

    pub(crate) fn advance_text(&mut self, text: &TextField, w: f64, ascent: f64) {
        self.advance(
            &text.position,
            text.font.orientation,
            text.alignment == FieldAlignment::Right,
            w,
            text.font.height,
            ascent,
        );
        // With a left-justified ^FO the pen leaves the cell through
        // its low edge for I/B. The next dot is just outside the box.
        // ^FT already names a baseline point in the reading direction.
        if !text.position.calculate_from_bottom && text.alignment != FieldAlignment::Right {
            match text.font.orientation {
                FieldOrientation::Rotated180 => self.auto_pos_x -= 1.,
                FieldOrientation::Rotated270 => self.auto_pos_y -= 1.,
                _ => {}
            }
        }
    }

    pub fn get_text_position(&self, text: &TextField) -> (f64, f64) {
        self.anchor(&text.position)
    }

    /// Sloped text rotates in a frame centered on the field. Add its
    /// page origin only after rotation. Otherwise a whole-dot move can
    /// round glyph coverage across the monochrome threshold.
    pub(crate) fn text_layout_origin(&self, text: &TextField) -> (f64, f64) {
        use crate::elements::label_position::FieldTransform;
        if matches!(text.position.transform, FieldTransform::Rotate(_)) {
            (0., 0.)
        } else {
            self.get_text_position(text)
        }
    }
}

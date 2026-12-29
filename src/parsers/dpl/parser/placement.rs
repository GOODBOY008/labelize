//! DPL configuration that changes the printed geometry. Keep physical
//! settings in millimetres across subsequent metric / imperial switches.
use super::*;

#[derive(Default)]
pub(super) struct Placement {
    pub(super) column_mm: f64,
    pub(super) row_mm: f64,
    pub(super) mirror: bool,
    rotate: bool,
    width_mm: Option<f64>,
    length_mm: Option<f64>,
    continuous: bool,
    changed: [bool; 2],
}

impl DplState {
    pub(super) fn column(&self, units: f64) -> i32 {
        ((self.mm(units) + self.placement.column_mm) * self.dpmm).round() as i32
    }

    pub(super) fn row(&self, units: f64) -> i32 {
        ((self.mm(units) + self.placement.row_mm) * self.dpmm).round() as i32
    }

    pub(super) fn configure(&mut self, command: &[u8]) {
        let dims = &mut self.placement;
        match command {
            b"m" => self.metric = true,
            b"n" => self.metric = false,
            [b'c', value @ ..] if value.len() == 4 => {
                if let Some(length) = number(value) {
                    let unit = if self.metric { 0.1 } else { 0.254 };
                    dims.length_mm = Some(length * unit).filter(|l| *l > 0.);
                    dims.continuous = dims.length_mm.is_some();
                    dims.changed[1] = true;
                }
            }
            [b'K', b'W', value @ ..] => {
                if let Some(width) = number(value).filter(|w| *w > 0.) {
                    // KW uses whole millimetres in metric mode.
                    dims.width_mm = Some(if self.metric { width } else { width * 0.254 });
                    dims.changed[0] = true;
                }
            }
            [b'K', b'c', settings @ ..] => {
                for setting in settings.split(|&b| b == b';') {
                    dims.set(setting.trim_ascii());
                }
            }
            // STX M is the maximum travel during media sensing.
            _ => {}
        }
    }

    pub(super) fn take_label(
        &mut self,
        elements: Vec<LabelElement>,
        meta: &mut crate::job::PageTrace,
    ) -> LabelInfo {
        let dims = &mut self.placement;
        meta.width_inherited = !dims.changed[0];
        meta.height_inherited = !dims.changed[1];
        dims.changed = [false; 2];
        LabelInfo {
            mirrored: false,
            print_width: 0,
            inverted: dims.rotate,
            label_width_mm: dims.width_mm,
            label_height_mm: if dims.continuous {
                dims.length_mm
            } else {
                None
            },
            elements,
        }
    }
}

impl Placement {
    fn set(&mut self, setting: &[u8]) {
        // The Kc parameter table specifies hundredths of an inch even in
        // a job that sends metric print records.
        let inches = |value: &[u8]| number(value).map(|n| n * 0.254);
        match setting {
            b"LRY" => self.rotate = true,
            b"LRN" => self.rotate = false,
            b"STC" | b"STE" | b"STR" => {
                self.continuous = setting == b"STC";
                self.changed[1] = true;
            }
            [b'C', b'L', value @ ..] => {
                if let Some(length) = inches(value) {
                    self.length_mm = Some(length).filter(|l| *l > 0.);
                    self.changed[1] = true;
                }
            }
            [b'L', b'W', value @ ..] => {
                if let Some(width) = inches(value).filter(|w| *w > 0.) {
                    self.width_mm = Some(width);
                    self.changed[0] = true;
                }
            }
            [b'C', b'O', value @ ..] => {
                if let Some(offset) = inches(value) {
                    self.column_mm = offset;
                }
            }
            [b'R', b'O', value @ ..] => {
                if let Some(offset) = inches(value) {
                    self.row_mm = offset;
                }
            }
            _ => {}
        }
    }
}

fn number(bytes: &[u8]) -> Option<f64> {
    if !(1..=4).contains(&bytes.len()) {
        return None;
    }
    decimal_field(bytes).map(|n| n as f64)
}

/// A record may expand to several shapes. Reflect them about the original
/// column together, including any padding in the final byte of a bitmap.
pub(super) fn mirror(fields: &mut [LabelElement], column: i32) {
    for field in fields {
        match field {
            LabelElement::GraphicBox(b) => {
                b.position.x = reflected_x(column, b.position.x, b.width);
            }
            LabelElement::GraphicCircle(c) => {
                c.position.x = reflected_x(column, c.position.x, c.circle_diameter);
            }
            LabelElement::GraphicField(g) => {
                let width = g
                    .row_bytes
                    .saturating_mul(8)
                    .saturating_mul(g.magnification_x.max(1));
                g.position.x = reflected_x(column, g.position.x, width);
                for row in g.data.chunks_exact_mut(g.row_bytes.max(1) as usize) {
                    row.reverse();
                    for byte in row {
                        *byte = byte.reverse_bits();
                    }
                }
            }
            _ => {
                if let Some(p) = field.position_mut() {
                    p.transform = crate::elements::label_position::FieldTransform::MirrorX;
                }
            }
        }
    }
}

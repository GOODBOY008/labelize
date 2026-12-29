//! CPCL for Link-OS, pp. 120, 127, 138, 156 and 289.
use super::{header_dpmm, parse_num, CpclSession, Flow};
use std::borrow::Cow;

/// In a label session X, Y and XY remove the corresponding tokens from
/// later headers. A zero coordinate is valid. -1 restores the argument.
#[derive(Default)]
pub(super) struct Coordinates {
    pub axes: [Option<u16>; 2],
}

impl Coordinates {
    pub fn set(&mut self, name: &str, args: &[u8]) {
        let mut values = args
            .split(u8::is_ascii_whitespace)
            .filter(|v| !v.is_empty());
        for (i, axis) in ["X", "Y"].into_iter().enumerate() {
            if name != axis && name != "XY" {
                continue;
            }
            if let Some(token) = values.next()
                && let Ok(s) = std::str::from_utf8(token)
                && let Ok(n @ -1..=65535) = s.parse::<i32>()
            {
                self.axes[i] = u16::try_from(n).ok();
            }
        }
    }

    /// Restore omitted numbers immediately before the normal command
    /// parser. Copy the data suffix verbatim, including spaces, multibyte
    /// characters and non-UTF-8 barcode controls. The source cursor and
    /// formatter always see the original, unexpanded bytes.
    pub fn expand<'a>(&self, line: &'a [u8]) -> Cow<'a, [u8]> {
        if self.axes == [None; 2] {
            return Cow::Borrowed(line);
        }
        let mut words = line
            .split(u8::is_ascii_whitespace)
            .filter(|w| !w.is_empty());
        let name = words.next().unwrap_or_default().to_ascii_uppercase();
        let first = words.next().unwrap_or_default().to_ascii_uppercase();
        // Count the command name and every parameter before [X] [Y].
        let prefix = match name.as_slice() {
            b"BOX" | b"L" | b"LINE" | b"IL" | b"RL" | b"INVERSE-LINE" | b"REVERSE-LINE"
            | b"CONCAT" | b"VCONCAT" => 1,
            b"T" | b"TEXT" | b"VT" | b"VTEXT" | b"T90" | b"TEXT90" | b"T180" | b"TEXT180"
            | b"T270" | b"TEXT270" => {
                if first.ends_with(b".TTF") || first.ends_with(b".FNT") {
                    4
                } else {
                    3
                }
            }
            b"ST" | b"VST" | b"SCALE-TEXT" | b"VSCALE-TEXT" | b"STF" | b"VSTF"
            | b"SCALE-TO-FIT" | b"VSCALE-TO-FIT" => 4,
            b"B" | b"VB" | b"BARCODE" | b"VBARCODE" => match first.as_slice() {
                b"QR" | b"PDF-417" | b"PDF417" | b"AZTEC" | b"MAXICODE" | b"DATAMATRIX" => 2,
                _ => 5,
            },
            _ => return Cow::Borrowed(line),
        };
        let mut tail = line;
        for _ in 0..prefix + usize::from(self.axes[0].is_none()) {
            tail = tail.trim_ascii_start();
            let n = tail
                .iter()
                .position(u8::is_ascii_whitespace)
                .unwrap_or(tail.len());
            tail = &tail[n..];
        }
        let mut expanded = line[..line.len() - tail.len()].to_vec();
        for coordinate in self.axes.iter().flatten() {
            expanded.push(b' ');
            expanded.extend_from_slice(coordinate.to_string().as_bytes());
        }
        expanded.extend_from_slice(tail);
        Cow::Owned(expanded)
    }
}

impl CpclSession {
    /// Shared by label commands and the one-line ! U1 utility form.
    pub(super) fn layout_setting(&mut self, name: &str, args: &[&str]) -> Result<Flow, String> {
        match name {
            "PW" | "PAGE-WIDTH" => {
                if let Some(width) = args.first().and_then(|s| parse_num(s).ok())
                    && width > 0.
                    && width <= 65535.
                {
                    // No width sensor: zero retains the last nonzero setting.
                    self.page_width_mm = Some(self.x_mm(width));
                    self.settings.width_mm = self.page_width_mm;
                    self.settings.width_changed = true;
                }
            }
            "MOVE" | "TEMP-MOVE" => {
                let [right, up, ..] = args else {
                    return Err(format!(
                        "CPCL {name} requires horizontal and vertical offsets"
                    ));
                };
                let density = header_dpmm(self.hdpi);
                let native_x = self.x_mm(parse_num(right)?) * density;
                // The printhead moves in bytes. A sub-byte adjustment has
                // no effect. Do this at device density before resampling.
                let x = if native_x.abs() < 8. {
                    0.
                } else {
                    (native_x / 8.).round() * 8.
                };
                let shift = (
                    (x / density * self.dpmm).round() as i32,
                    self.y(-parse_num(up)?),
                );
                if name == "MOVE" {
                    self.settings.shift = shift;
                } else {
                    self.settings.temp_shift = shift;
                }
            }
            "PERSIST" => {
                if let Some(value) = args.first() {
                    if value.eq_ignore_ascii_case("OFF") {
                        self.settings.persist = false;
                        self.settings.previous = None;
                        self.elements.clear();
                        return Ok(Flow::Clear);
                    } else if value.eq_ignore_ascii_case("ON") {
                        self.settings.persist = true;
                    }
                }
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }
}

/// Right angles use the ordinary field orientation, preserving whole dots.
pub(super) fn extra_rotation(angle: Option<u16>) -> super::FieldTransform {
    use super::FieldTransform;
    match angle {
        Some(n) if n % 90 != 0 => FieldTransform::Rotate(360 - n),
        _ => FieldTransform::None,
    }
}

/// Convert a displacement in the text's reading frame to a page offset.
pub(super) fn offset(
    turn: super::FieldOrientation,
    transform: super::FieldTransform,
    x: i32,
    y: i32,
) -> (i32, i32) {
    use super::FieldOrientation::*;
    if let super::FieldTransform::Rotate(degrees) = transform {
        let (s, c) = f64::from(degrees).to_radians().sin_cos();
        let (x, y) = (f64::from(x), f64::from(y));
        return (
            (x * c - y * s).round() as i32,
            (x * s + y * c).round() as i32,
        );
    }
    match turn {
        Normal => (x, y),
        Rotated90 => (y.saturating_neg(), x),
        Rotated180 => (x.saturating_neg(), y.saturating_neg()),
        Rotated270 => (y, x.saturating_neg()),
    }
}

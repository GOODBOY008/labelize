//! CPCL for Link-OS pp. 40–42. Special values are single printer bytes,
//! including the values that stand in for NUL, LF and CR on a command line.
use super::{CpclSession, FieldAlignment, Justify, LabelElement, LabelPosition, TextField};

use crate::barcodes::code128::{literal_words, Set, Token};

pub(super) fn code128(kind: &str, raw: &[u8]) -> Result<(Vec<u8>, String), String> {
    let start = match kind {
        "128A" => Some(Set::A),
        "128B" => Some(Set::B),
        "128C" => Some(Set::C),
        _ => None,
    };
    let mut tokens = Vec::new();
    if kind.starts_with("UCCEAN") && raw.first() != Some(&134) {
        tokens.push(Token::Word(102));
    }
    for &byte in raw {
        if tokens.len() >= 2 * (32000 / 11) {
            return Err("Code 128 input too long".into());
        }
        tokens.push(match byte {
            0 => continue,
            1..=127 => Token::Byte(byte),
            128..=134 => Token::Word(byte - 32),
            135 => Token::Byte(0),
            136 => Token::Byte(b'\n'),
            137 => Token::Byte(b'\r'),
            _ => return Err("invalid CPCL Code 128 control byte".into()),
        });
    }
    literal_words(start, &tokens)
}

/// The space before a supplement is significant. It distinguishes its first
/// digit from a check digit at the end of the primary field.
pub(super) fn retail<'a>(
    code: &str,
    data: &'a str,
) -> Result<(crate::parsers::retail::Retail, String, Option<&'a str>), String> {
    use crate::parsers::retail::Retail;
    let bad = || format!("invalid CPCL {code} primary data or supplement");
    let mut parts = data.split_ascii_whitespace();
    let body = parts.next().ok_or_else(bad)?;
    let suffix = parts.next();
    let (name, expected) = if let Some(name) = code.strip_suffix('2') {
        (name, 2)
    } else if let Some(name) = code.strip_suffix('5') {
        (name, 5)
    } else {
        (code, 0)
    };
    let (kind, valid_lengths) = match name {
        "EAN13" => (Retail::Ean13, 12..=13),
        "EAN8" => (Retail::Ean8, 6..=8),
        "UPCA" => (Retail::Upca, 11..=12),
        "UPCE" => (Retail::Upce { check_digit: false }, 6..=7),
        _ => return Err(bad()),
    };
    if !valid_lengths.contains(&body.len())
        || !body.bytes().all(|b| b.is_ascii_digit())
        || suffix.map_or(0, str::len) != expected
        || parts.next().is_some()
    {
        return Err(bad());
    }
    let body = if matches!(kind, Retail::Ean8) && body.len() == 6 {
        format!("0{body}")
    } else {
        body.to_owned()
    };
    Ok((kind, body, suffix))
}

#[derive(Clone)]
pub(super) enum Annotation {
    Off,
    Default,
    Text {
        face: CaptionFont,
        horizontal_gap: i32,
        vertical_gap: i32,
    },
}

#[derive(Clone)]
pub(super) enum CaptionFont {
    Resident { name: String, size: usize },
    Scaled { x: f64, y: f64 },
}

impl Annotation {
    pub(super) fn parse(s: &CpclSession, args: &[&str]) -> Result<Self, String> {
        use super::parse_num;
        let (face, offset) = match args {
            [off, ..] if off.eq_ignore_ascii_case("OFF") => return Ok(Self::Off),
            [name, x, y, offset, ..]
                if name.rsplit_once('.').is_some_and(|(_, ext)| {
                    ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("fnt")
                }) =>
            {
                (
                    CaptionFont::Scaled {
                        x: parse_num(x)?,
                        y: parse_num(y)?,
                    },
                    offset,
                )
            }
            [name, size, offset, ..] => (
                CaptionFont::Resident {
                    name: (*name).to_owned(),
                    size: size.parse().unwrap_or(0),
                },
                offset,
            ),
            // Preserve the compact BT toggle accepted by earlier versions.
            _ => return Ok(Self::Default),
        };
        let gap = parse_num(offset)?;
        Ok(Self::Text {
            face,
            horizontal_gap: s.w(gap),
            vertical_gap: s.h(gap),
        })
    }

    /// A requested printer font is an ordinary centered text field.
    /// It labels the complete group once, even for a two-part symbol.
    pub(super) fn field(
        s: &CpclSession,
        origin: &LabelPosition,
        vertical: bool,
        width: i32,
        height: i32,
        data: &str,
    ) -> Option<LabelElement> {
        let Self::Text {
            face,
            horizontal_gap,
            vertical_gap,
        } = &s.settings.hri_text
        else {
            return None;
        };
        let orientation = super::orientation_for(vertical);
        let mut flow = crate::elements::text_flow::TextFlow::default();
        let font = match face {
            CaptionFont::Resident { name, size } => {
                if s.settings.mag_h > 127. {
                    return None;
                }
                flow.character_spacing = s.spacing;
                flow.overstrike = s.bold;
                super::resident_font(s, name, *size, orientation)
            }
            CaptionFont::Scaled { x, y } => super::scalable_font(
                x * s.dpmm / super::header_dpmm(s.hdpi),
                y * s.dpmm / super::header_dpmm(s.vdpi),
                orientation,
            ),
        };
        let mut position = origin.clone();
        let (dx, dy) = if vertical {
            (height.saturating_add(*horizontal_gap), width / 2)
        } else {
            (width / 2, height.saturating_add(*vertical_gap))
        };
        position.x = position.x.saturating_add(dx);
        position.y = position.y.saturating_add(dy);
        Some(LabelElement::Text(TextField {
            reverse_print: Default::default(),
            font,
            position,
            alignment: FieldAlignment::Center,
            text: data.to_owned(),
            flow,
            block: None,
        }))
    }
}

/// Horizontal fields read towards the printhead's right edge. A vertical
/// field starts at the supplied y and reads upwards towards the top of form.
pub(super) fn place(s: &CpclSession, position: &mut LabelPosition, vertical: bool, width: i32) {
    let (start, end) = if vertical {
        (&mut position.y, (s.vertical_end_mm * s.dpmm).round() as i32)
    } else {
        (
            &mut position.x,
            ((s.horizontal_end() + s.offset_mm) * s.dpmm).round() as i32,
        )
    };
    // A field that cannot fit in the specified range remains left aligned.
    let available = if vertical {
        start.saturating_sub(end)
    } else {
        end.saturating_sub(*start)
    };
    let justify = if width > available {
        Justify::Left
    } else {
        s.justify
    };
    *start = match (justify, vertical) {
        (Justify::Center, _) => start.midpoint(end).saturating_sub(width / 2),
        (Justify::Left, false) => *start,
        (Justify::Left, true) => start.saturating_sub(width),
        (Justify::Right, false) => end.saturating_sub(width),
        (Justify::Right, true) => end,
    };
}

/// The origin includes the outer quiet zones. The shared field builder
/// positions the first bar and already includes the inter-symbol gap.
/// GS1 General Specifications, EAN/UPC quiet zones in X-dimensions.
pub(super) fn place_retail(
    s: &CpclSession,
    position: &mut LabelPosition,
    vertical: bool,
    kind: crate::parsers::retail::Retail,
    module: i32,
    bars: i32,
    supplement: bool,
) {
    use crate::parsers::retail::Retail;
    let (left, right) = match kind {
        Retail::Ean13 => (11, 7),
        Retail::Ean8 => (7, 7),
        Retail::Upca => (9, 9),
        Retail::Upce { .. } => (9, 7),
    };
    let right = if supplement { 5 } else { right };
    let width = bars.saturating_add(module.saturating_mul(left + right));
    place(s, position, vertical, width);
    if vertical {
        position.y = position.y.saturating_add(module * right);
    } else {
        position.x = position.x.saturating_add(module * left);
    }
}

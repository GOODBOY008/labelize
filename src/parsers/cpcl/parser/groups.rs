//! Link-OS sections 6.8 and 6.12. A font group supplies alternatives
//! for the available line length. A concatenation is justified as a unit.
use super::{
    apply_justify, field_data, line_extent, next_token, parse_num, resident_font, rotated_by,
    scalable_font, text_flow, CpclLines, CpclSession, FieldOrientation, Flow, FontInfo, Justify,
    LabelElement, LabelPosition, TextField,
};
use crate::drawers::renderer::text_layout::resident_advance;

pub(super) type Definitions = [Vec<(String, usize)>; 10];

pub(super) fn define(s: &mut CpclSession, args: &[&str]) -> Result<Flow, String> {
    let (number, pairs) = args.split_first().ok_or("missing FONT-GROUP number")?;
    let index: usize = number.parse().map_err(|_| "invalid FONT-GROUP number")?;
    let Some(slot) = s.settings.groups.get_mut(index) else {
        return Ok(Flow::Continue);
    };
    let (pairs, extra) = pairs.as_chunks::<2>();
    if pairs.is_empty() || !extra.is_empty() {
        return Err("FONT-GROUP needs font and size pairs".into());
    }
    *slot = pairs
        .iter()
        .take(10)
        .map(|pair| {
            let size = pair[1]
                .parse::<u16>()
                .map_err(|_| "invalid FONT-GROUP size")?;
            Ok((pair[0].to_owned(), usize::from(size)))
        })
        .collect::<Result<_, String>>()?;
    Ok(Flow::Continue)
}

fn choices(
    s: &CpclSession,
    number: &str,
    orientation: FieldOrientation,
) -> Result<Vec<FontInfo>, String> {
    let entries = number
        .parse::<usize>()
        .ok()
        .and_then(|n| s.settings.groups.get(n))
        .filter(|group| !group.is_empty())
        .ok_or_else(|| format!("undefined FONT-GROUP {number}"))?;
    let mut faces: Vec<_> = entries
        .iter()
        .map(|(name, size)| resident_font(s, name, *size, orientation))
        .collect();
    // Prefer the largest cell independently of definition order. SETMAG
    // has already replaced the selected size's per-axis magnification.
    // Equal-area cells may have different pitches. Try the wider
    // alternative first so the narrower one can still rescue a long line.
    faces.sort_by(|a, b| {
        (b.height * b.width)
            .total_cmp(&(a.height * a.width))
            .then_with(|| b.width.total_cmp(&a.width))
    });
    Ok(faces)
}

fn field(
    font: FontInfo,
    data: String,
    position: LabelPosition,
    bold: u16,
    reverse: bool,
) -> TextField {
    let mut flow = text_flow(0);
    flow.overstrike = bold;
    TextField {
        font,
        position,
        text: data,
        flow,
        reverse_print: super::ReversePrint { value: reverse },
        block: None,
        alignment: Default::default(),
    }
}

/// One face and one gap must work for *all* rows of a MULTILINE group.
/// Reduce a requested extra gap as needed, down to the native cell pitch.
pub(super) fn text(
    s: &mut CpclSession,
    header: &str,
    orientation: FieldOrientation,
    rows: Option<Vec<(i32, String)>>,
) -> Result<(), String> {
    let (_, rest) = next_token(header);
    let (number, rest) = next_token(rest);
    let (x, rest) = next_token(rest);
    let (y, rest) = next_token(rest);
    let origin = s.position(parse_num(x)?, parse_num(y)?);
    let fonts = choices(s, number, orientation)?;
    if s.settings.mag_h > 127. {
        return Ok(());
    }
    let rows = rows.unwrap_or_else(|| vec![(0, field_data(rest).to_owned())]);
    let mut fields: Vec<_> = rows
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(dy, value)| {
            let mut position = origin.clone();
            position.y = position.y.saturating_add(dy);
            field(
                FontInfo::default(),
                s.encoding.display(value),
                position,
                s.bold,
                s.settings.xor,
            )
        })
        .collect();
    'candidate: for font in fonts {
        let mut gap = s.spacing;
        for t in &mut fields {
            t.font = font.clone();
            let limit = f64::from(line_extent(s, &t.position, orientation, true));
            let extra = limit - resident_advance(t)?;
            if extra.round() < 0. {
                continue 'candidate;
            }
            let n = t.text.chars().count();
            gap = gap.min(((extra + 0.5) / n as f64).floor() as i32);
        }
        for mut t in fields {
            t.flow.character_spacing = gap;
            t.flow.wrap_spacing = f64::from(gap);
            let t = apply_justify(s, t);
            s.elements.push(LabelElement::Text(t));
        }
        break;
    }
    Ok(())
}

struct Part {
    text: TextField,
    offset: f64,
    scaled: bool,
    grouped: bool,
    gap: i32,
    width: f64,
    smaller: Vec<(FontInfo, f64)>,
}

impl Part {
    fn parse(s: &CpclSession, raw: &[u8], bytes_left: &mut usize) -> Result<Option<Self>, String> {
        let mut rest = raw;
        // Read the prefix as ASCII so the payload limit counts original bytes.
        let mut token = || {
            rest = rest.trim_ascii_start();
            let n = rest
                .iter()
                .position(u8::is_ascii_whitespace)
                .unwrap_or(rest.len());
            let (word, tail) = rest.split_at(n);
            rest = tail;
            std::str::from_utf8(word).unwrap_or_default()
        };
        let first = token().to_ascii_uppercase();
        let scaled = matches!(first.as_str(), "ST" | "VST" | "SCALE-TEXT" | "VSCALE-TEXT");
        let orientation = FieldOrientation::Normal;
        let mut gap = s.spacing;
        let fonts = if scaled {
            let name = token();
            let scale = s.dpmm * 25.4 / 72.;
            let w = (parse_num(token())? * scale).round();
            let h = (parse_num(token())? * scale).round();
            if !(1.0..=32000.).contains(&w) || !(1.0..=32000.).contains(&h) {
                return Err("invalid CONCAT scaled text size".into());
            }
            let mut font = scalable_font(w, h, orientation);
            font.name = name.into();
            gap = if name.to_ascii_uppercase().ends_with(".TTF") {
                0
            } else {
                s.settings.scaled_spacing
            };
            vec![font]
        } else if first == "FG" {
            choices(s, token(), orientation)?
        } else if first.parse::<u16>().is_ok() || first.ends_with(".CPF") {
            let size = token()
                .parse::<u16>()
                .map_err(|_| "invalid CONCAT font size")?;
            vec![resident_font(s, &first, usize::from(size), orientation)]
        } else {
            return Ok(None);
        };
        let offset = parse_num(token())?;
        let raw = rest.get(1..).unwrap_or_default();
        if raw.len() > *bytes_left {
            *bytes_left = 0;
            return Ok(None);
        }
        *bytes_left -= raw.len();
        if raw.is_empty() || (!scaled && s.settings.mag_h > 127.) {
            return Ok(None);
        }
        let data = s.encoding.display(s.encoding.decode(raw)?.into_owned());
        let mut text = field(
            FontInfo::default(),
            data,
            LabelPosition::default(),
            if scaled { 0 } else { s.bold },
            s.settings.xor && !scaled,
        );
        // Only pre-scaled runs can surrender extra spacing to make a
        // concatenation fit. Keep a scalable run's measured gap fixed.
        if scaled {
            text.flow = text_flow(gap);
            gap = 0;
        }
        // Drop alternatives which take as much room as a larger font.
        let mut smaller = Vec::new();
        let mut previous = f64::INFINITY;
        for font in fonts {
            text.font = font;
            let width = resident_advance(&text)?;
            if width < previous {
                smaller.push((text.font.clone(), width));
                previous = width;
            }
        }
        smaller.reverse();
        let (font, width) = smaller.pop().ok_or("empty CONCAT font group")?;
        text.font = font;
        Ok(Some(Self {
            text,
            offset,
            scaled,
            grouped: first == "FG",
            gap,
            width,
            smaller,
        }))
    }
}

/// Keep fixed parts intact. If several groups compete for the remaining
/// width, take the single reduction that frees the most space each time.
fn fit(parts: &mut [Part], limit: f64) -> Option<f64> {
    let mut width: f64 = parts.iter().map(|p| p.width).sum();
    while width.round() > limit {
        let part = parts
            .iter_mut()
            .filter(|p| !p.smaller.is_empty())
            .max_by(|a, b| {
                let saving = |p: &Part| p.width - p.smaller.last().unwrap().1;
                saving(a).total_cmp(&saving(b))
            })?;
        let (font, narrow) = part.smaller.pop()?;
        width -= part.width - narrow;
        part.text.font = font;
        part.width = narrow;
    }
    let remaining = (limit - width).max(0.);
    let extra: f64 = parts
        .iter()
        .map(|p| f64::from(p.gap) * p.text.text.chars().count() as f64)
        .sum();
    for p in parts {
        let gap = if extra > remaining {
            (f64::from(p.gap) * remaining / extra).floor() as i32
        } else {
            p.gap
        };
        if !p.scaled {
            p.text.flow.character_spacing = gap;
            p.text.flow.wrap_spacing = f64::from(gap);
        }
        let add = f64::from(gap) * p.text.text.chars().count() as f64;
        p.width += add;
        width += add;
    }
    Some(width)
}

pub(super) fn concat(
    s: &mut CpclSession,
    args: &[&str],
    lines: &mut CpclLines,
    vertical: bool,
) -> Result<Flow, String> {
    use FieldOrientation::*;
    let [x, y, ..] = args else {
        return Err("CONCAT requires an origin".into());
    };
    let origin = s.position(parse_num(x)?, parse_num(y)?);
    let mut parts = Vec::new();
    let mut left = 2024;
    let mut count = 0;
    loop {
        let Some(raw) = lines.next_line_bytes() else {
            lines.missing = Some("ENDCONCAT");
            return Err("CPCL CONCAT missing ENDCONCAT".into());
        };
        if raw.trim_ascii().eq_ignore_ascii_case(b"ENDCONCAT") {
            break;
        }
        if raw.trim_ascii().is_empty() {
            continue;
        }
        count += 1;
        if count <= 40
            && left != 0
            && let Some(part) = Part::parse(s, &s.settings.clock.expand(raw), &mut left)?
        {
            parts.push(part);
        }
    }
    let mut turn = if vertical { Rotated270 } else { Normal };
    let mut transform = super::FieldTransform::None;
    if parts.iter().all(|p| p.scaled) {
        if s.rotate_deg.is_some_and(|n| n != 0)
            && parts
                .iter()
                .any(|p| p.text.font.name.to_ascii_uppercase().ends_with(".TTF"))
        {
            return Err("ROTATE with TrueType in CONCAT is unsupported".into());
        }
        turn = rotated_by(s.rotate_deg, turn);
        transform = super::placement::extra_rotation(s.rotate_deg);
    }
    let available = f64::from(line_extent(
        s,
        &origin,
        turn,
        parts.iter().any(|p| p.grouped),
    ));
    let Some(width) = fit(&mut parts, available) else {
        return Ok(Flow::Continue);
    };
    let mut cursor = match s.justify {
        Justify::Left => 0.,
        Justify::Center => (available - width) / 2.,
        Justify::Right => available - width,
    };
    for mut p in parts {
        let along = cursor.round() as i32;
        let across = match turn {
            Normal | Rotated180 => s.h(p.offset),
            Rotated90 | Rotated270 => s.w(p.offset),
        };
        let (dx, dy) = super::placement::offset(turn, transform, along, across);
        p.text.position.transform = transform;
        p.text.font.orientation = turn;
        p.text.position.x = origin.x.saturating_add(dx);
        p.text.position.y = origin.y.saturating_add(dy);
        s.elements.push(LabelElement::Text(p.text));
        cursor += p.width;
    }
    Ok(Flow::Continue)
}

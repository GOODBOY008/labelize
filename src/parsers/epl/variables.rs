//! EPL form inputs are printer bytes. Resolve expressions only in a command's
//! data argument, before selecting a text encoding or a barcode code set.

use super::clock::Clock;
use crate::job::ScanError;
use std::borrow::Cow;

#[derive(Clone, Copy)]
pub(super) struct Field {
    width: usize,
    justify: u8,
    step: Option<i8>,
}

#[derive(Default)]
pub(super) struct Definitions {
    variables: Vec<Field>,
    counters: Vec<Field>,
}

impl Definitions {
    pub fn fields(&self) -> impl Iterator<Item = Field> + '_ {
        self.variables.iter().chain(&self.counters).copied()
    }

    pub fn is_empty(&self) -> bool {
        self.variables.is_empty() && self.counters.is_empty()
    }

    pub fn declare(&mut self, line: &[u8]) -> Result<(), ScanError> {
        let mut input = line;
        let (counter, index) = reference(&mut input)?;
        let mut params = input
            .strip_prefix(b",")
            .ok_or("Missing EPL field parameters")?
            .splitn(if counter { 4 } else { 3 }, |b| *b == b',')
            .map(<[u8]>::trim_ascii);
        let max = if counter { 29 } else { 99 };
        let width = params
            .next()
            .and_then(decimal)
            .filter(|n| (1..=max).contains(n))
            .ok_or("Invalid EPL field length")? as usize;
        let Some(&[justify @ (b'L' | b'R' | b'C' | b'N')]) = params.next() else {
            return Err("Invalid EPL field justification".into());
        };
        let step = if counter {
            let Some(&[sign @ (b'+' | b'-'), digit @ b'0'..=b'9']) = params.next() else {
                return Err("Invalid EPL counter step".into());
            };
            Some((digit - b'0') as i8 * if sign == b'-' { -1 } else { 1 })
        } else {
            if !self.counters.is_empty() {
                return Err("EPL variables must precede counters".into());
            }
            None
        };
        if !params
            .next()
            .is_some_and(|p| p.len() >= 2 && p.starts_with(b"\"") && p.ends_with(b"\""))
        {
            return Err("Missing EPL field prompt".into());
        }
        let fields = if counter {
            &mut self.counters
        } else {
            &mut self.variables
        };
        if index != fields.len() {
            return Err("EPL fields must be defined in sequence starting at zero".into());
        }
        fields.push(Field {
            width,
            justify,
            step,
        });
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Values<'a> {
    variables: Vec<(Field, &'a [u8])>,
    counters: Vec<(Field, &'a [u8])>,
}

fn decimal(input: &[u8]) -> Option<i32> {
    if input.is_empty() || !input.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(input).ok()?.parse().ok()
}

fn reference(input: &mut &[u8]) -> Result<(bool, usize), ScanError> {
    let counter = input.starts_with(b"C");
    let len = if counter { 2 } else { 3 };
    let Some((token, rest)) = input.split_at_checked(len) else {
        return Err("Incomplete EPL field reference".into());
    };
    if !counter && token[0] != b'V' {
        return Err("Invalid EPL field reference".into());
    }
    let index = decimal(&token[1..]).ok_or("Invalid EPL field number")?;
    *input = rest;
    Ok((counter, index as usize))
}

impl Field {
    fn format(self, data: &[u8], zeros: bool) -> Vec<u8> {
        if data.len() > self.width {
            return vec![b'X'; self.width];
        }
        if self.justify == b'N' && !zeros {
            return data.to_vec();
        }
        let gap = self.width - data.len();
        let start = match self.justify {
            _ if zeros => gap,
            b'R' => gap,
            b'C' => gap / 2,
            _ => 0,
        };
        let mut result = vec![if zeros { b'0' } else { b' ' }; self.width];
        result[start..start + data.len()].copy_from_slice(data);
        result
    }
}

impl<'a> Values<'a> {
    pub fn answer(&mut self, field: Field, value: &'a [u8]) -> Result<(), ScanError> {
        if value.len() > field.width || value.contains(&0) {
            return Err("Invalid EPL answer length or NUL byte".into());
        }
        if field.step.is_some() {
            if value.is_empty() || !value.iter().all(u8::is_ascii_digit) {
                return Err("EPL counter input must be numeric".into());
            }
            self.counters.push((field, value));
        } else {
            self.variables.push((field, value));
        }
        Ok(())
    }

    fn lookup(&self, input: &mut &[u8]) -> Result<(Field, &'a [u8]), ScanError> {
        let (counter, index) = reference(input)?;
        let fields = if counter {
            &self.counters
        } else {
            &self.variables
        };
        fields
            .get(index)
            .copied()
            .ok_or_else(|| "Undefined EPL form field".into())
    }

    pub fn advancing(&self) -> bool {
        self.counters.iter().any(|(field, _)| field.step != Some(0))
    }

    // Counters can hold 29 digits. Expressions on Vnn use signed 32-bit math.
    fn operand(
        &self,
        input: &mut &[u8],
        set: usize,
    ) -> Result<(Field, Cow<'a, [u8]>, bool), ScanError> {
        let (field, raw) = self.lookup(input)?;
        let zeros = field.step.is_some() && raw.starts_with(b"0") && raw.len() > 1;
        let Some(step) = field.step.filter(|&n| n != 0 && set > 0) else {
            return Ok((field, Cow::Borrowed(raw), zeros));
        };
        let start = raw
            .iter()
            .fold(0i128, |n, &digit| n * 10 + i128::from(digit - b'0'));
        let next = start + i128::from(step) * set as i128;
        if next < 0 || next >= 10i128.pow(field.width as u32) {
            return Err("EPL counter exceeds its declared digit range".into());
        }
        Ok((field, Cow::Owned(next.to_string().into_bytes()), zeros))
    }

    // The first variable supplies the output width. A failed evaluation
    // fills that entire cell with Xs (EPL Programming Guide pp. 48–49).
    fn expression(&self, input: &mut &[u8], set: usize) -> Result<Vec<u8>, ScanError> {
        let (field, raw, zeros) = self.operand(input, set)?;
        if !matches!(input.first(), Some(b'+' | b'-')) {
            return Ok(field.format(&raw, zeros));
        }
        if field.step.is_some() {
            let [op, digit @ b'0'..=b'9', rest @ ..] = *input else {
                return Err("Expected a one-digit EPL counter adjustment".into());
            };
            let value = raw
                .iter()
                .fold(0i128, |n, &d| n * 10 + i128::from(d - b'0'));
            let n = value + if *op == b'+' { 1 } else { -1 } * i128::from(digit - b'0');
            *input = rest;
            return Ok(field.format(n.to_string().as_bytes(), zeros && n >= 0));
        }
        let mut result = decimal(&raw);
        while let Some((&op @ (b'+' | b'-'), rest)) = input.split_first() {
            *input = rest;
            let rhs = if matches!(rest.first(), Some(b'V' | b'C')) {
                decimal(&self.operand(input, set)?.1)
            } else {
                let end = rest.iter().take_while(|b| b.is_ascii_digit()).count();
                *input = &rest[end..];
                Some(decimal(&rest[..end]).ok_or("Invalid EPL expression constant")?)
            };
            result = result.zip(rhs).and_then(|(lhs, rhs)| {
                if op == b'+' {
                    lhs.checked_add(rhs)
                } else {
                    lhs.checked_sub(rhs)
                }
            });
        }
        Ok(match result {
            Some(n) => field.format(n.to_string().as_bytes(), zeros && n >= 0),
            None => vec![b'X'; field.width],
        })
    }

    pub fn print(&self, args: &[u8]) -> Result<Vec<u8>, ScanError> {
        let mut command = vec![b'P'];
        for (i, part) in args.split(|b| *b == b',').enumerate() {
            if i > 1 {
                return Err("Too many EPL PA parameters".into());
            }
            let mut part = part.trim_ascii();
            let n = if part.starts_with(b"V") {
                let value = self.lookup(&mut part)?.1;
                if !part.is_empty() {
                    return Err("Invalid EPL PA variable".into());
                }
                decimal(value)
            } else {
                decimal(part)
            };
            let n = n
                .filter(|v| (1..=9999).contains(v))
                .ok_or("EPL PA quantity must be 1 to 9999")?;
            if i != 0 {
                command.push(b',');
            }
            command.extend(n.to_string().as_bytes());
        }
        Ok(command)
    }

    /// Preserve quoted bytes and Code 128 function tokens. Emit every answer
    /// as a quoted literal so its contents cannot become commands or FCN codes.
    pub fn expand(
        &self,
        line: &'a [u8],
        clock: Clock<'a>,
        set: usize,
        budget: &mut usize,
    ) -> Result<Cow<'a, [u8]>, ScanError> {
        let parameters = match line.first() {
            Some(b'A') => 7,
            Some(b'B') => 8,
            Some(b'b') => 3,
            Some(b'G') if line.starts_with(b"GG") => 2,
            _ => return Ok(Cow::Borrowed(line)),
        };
        let mut commas = line
            .iter()
            .enumerate()
            .filter(|(_, ch)| **ch == b',')
            .map(|(i, _)| i + 1);
        let Some(mut start) = commas.nth(parameters - 1) else {
            return Ok(Cow::Borrowed(line));
        };
        if line[0] == b'b' {
            while !matches!(
                line[start..].trim_ascii_start().first(),
                Some(b'"' | b'V' | b'C' | b'T')
            ) {
                let Some(next) = commas.next() else {
                    return Ok(Cow::Borrowed(line));
                };
                start = next;
            }
        }
        let mut input = &line[start..];
        let mut result = Vec::new();
        let mut quoted = false;
        let mut copied = 0;
        while let Some((&ch, rest)) = input.split_first() {
            match ch {
                b'"' => quoted = !quoted,
                b'\\' if quoted => {
                    input = rest.get(1..).ok_or("Incomplete EPL escape")?;
                    continue;
                }
                b'C' | b'V' | b'T'
                    if !quoted && (ch != b'T' || matches!(rest.first(), Some(b'D' | b'T'))) =>
                {
                    let offset = line.len() - input.len();
                    let value = if ch == b'T' {
                        clock.value(&mut input)?
                    } else {
                        self.expression(&mut input, set)?
                    };
                    let charge = value.len() * 2 + 2;
                    *budget = budget
                        .checked_sub(charge)
                        .ok_or(ScanError::Limit("EPL form expansion limit exceeded"))?;
                    result.extend_from_slice(&line[copied..offset]);
                    result.push(b'"');
                    for byte in value {
                        if matches!(byte, b'"' | b'\\') {
                            result.push(b'\\');
                        }
                        result.push(byte);
                    }
                    result.push(b'"');
                    copied = line.len() - input.len();
                    continue;
                }
                b'F' if !quoted && rest.starts_with(b"CN") => {
                    input = rest.get(3..).ok_or("Incomplete EPL function code")?;
                    continue;
                }
                _ => {}
            }
            input = rest;
        }
        if quoted {
            return Err("Unterminated EPL form literal".into());
        }
        if result.is_empty() {
            return Ok(Cow::Borrowed(line));
        }
        result.extend_from_slice(&line[copied..]);
        Ok(Cow::Owned(result))
    }
}

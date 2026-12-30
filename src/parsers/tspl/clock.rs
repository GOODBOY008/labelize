//! TSPL2 real-time clock registers. Handle the printer's data argument,
//! leaving quoted register names, counted bytes and BASIC programs alone.
use super::quoted;
use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
use std::borrow::Cow;

const NAMES: [&[u8]; 7] = [
    b"@YEAR", b"@MONTH", b"@DATE", b"@HOUR", b"@MINUTE", b"@SECOND", b"@DAY",
];

pub(super) struct Clock([u32; 6]);

impl Clock {
    pub fn new(at: NaiveDateTime) -> Self {
        Self([
            at.year() as u32,
            at.month(),
            at.day(),
            at.hour(),
            at.minute(),
            at.second(),
        ])
    }

    pub fn assign(&mut self, line: &[u8]) -> Result<(), String> {
        let Some(eq) = line.iter().position(|b| *b == b'=') else {
            return Ok(());
        };
        let Some(index) = NAMES[..6]
            .iter()
            .position(|k| k.eq_ignore_ascii_case(line[..eq].trim_ascii()))
        else {
            return Ok(());
        };
        let value = line[eq + 1..].trim_ascii();
        let digits = value
            .strip_prefix(b"\"")
            .and_then(|v| v.strip_suffix(b"\""))
            .unwrap_or(value);
        let limits = [0..=99, 1..=12, 1..=31, 0..=23, 0..=59, 0..=59];
        let n = std::str::from_utf8(digits)
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|n| {
                digits.len() == 2
                    && digits.iter().all(u8::is_ascii_digit)
                    && limits[index].contains(n)
            })
            .ok_or("Invalid TSPL clock register")?;
        self.0[index] = if index == 0 { 2000 + n } else { n };
        Ok(())
    }

    fn value(&self, index: usize) -> Result<String, String> {
        if index == 6 {
            let [y, m, d, ..] = self.0;
            let date =
                NaiveDate::from_ymd_opt(y as i32, m, d).ok_or("Invalid TSPL date for @DAY")?;
            return Ok(date.weekday().number_from_sunday().to_string());
        }
        Ok(format!("{:02}", self.0[index] % 100))
    }

    /// Concatenate literal segments and bare clock variables only. Keep
    /// original quote escapes for the normal payload decoder to handle once.
    pub fn expand<'a>(&self, line: &'a [u8]) -> Result<Cow<'a, [u8]>, String> {
        if !line.contains(&b'@') {
            return Ok(Cow::Borrowed(line));
        }
        let mut start = 0;
        loop {
            let end = quoted::argument_end(line, start);
            if end == line.len() {
                break;
            }
            start = end + 1;
        }
        let mut input = line[start..].trim_ascii();
        let mut result = Vec::new();
        let mut inserted = false;
        while !input.is_empty() {
            if input[0] == b'"' {
                let Some(end) = quoted::closing_quote(input, 1) else {
                    return Ok(Cow::Borrowed(line));
                };
                result.extend_from_slice(&input[1..end]);
                input = &input[end + 1..];
            } else {
                let end = input
                    .iter()
                    .position(|c| *c == b'+' || c.is_ascii_whitespace())
                    .unwrap_or(input.len());
                let Some(index) = NAMES
                    .iter()
                    .position(|k| k.eq_ignore_ascii_case(&input[..end]))
                else {
                    return Ok(Cow::Borrowed(line));
                };
                inserted = true;
                result.extend_from_slice(self.value(index)?.as_bytes());
                input = &input[end..];
            }
            input = input.trim_ascii_start();
            if input.is_empty() {
                break;
            }
            let Some(rest) = input.strip_prefix(b"+") else {
                return Ok(Cow::Borrowed(line));
            };
            input = rest.trim_ascii_start();
            if input.is_empty() {
                return Ok(Cow::Borrowed(line));
            }
        }
        if !inserted {
            return Ok(Cow::Borrowed(line));
        }
        let mut output = line[..start].to_vec();
        output.push(b'"');
        output.extend_from_slice(&result);
        output.push(b'"');
        Ok(Cow::Owned(output))
    }
}

//! EPL Programming Guide pp. 145–147. Use one UTC snapshot per input stream,
//! including the job's pinned timestamp when present. TS is local to the job.
use crate::job::ScanError;
use chrono::{Duration, NaiveDate, NaiveDateTime};

#[derive(Clone, Copy)]
pub(super) struct Clock<'a> {
    at: NaiveDateTime,
    date: &'a [u8],
    time: &'a [u8],
}

impl<'a> Clock<'a> {
    pub fn new(at: NaiveDateTime) -> Self {
        Self {
            at,
            date: b"mn-dd-y4",
            time: b"h:m:s",
        }
    }

    pub fn configure(&mut self, line: &'a [u8]) -> Result<(), ScanError> {
        if let Some(args) = line.strip_prefix(b"TS") {
            let mut values = args.split(|b| *b == b',');
            let mut next = || {
                values
                    .next()
                    .and_then(|v| std::str::from_utf8(v).ok()?.trim().parse::<u32>().ok())
                    .ok_or("Invalid EPL TS component")
            };
            let (month, day, year) = (next()?, next()?, next()?);
            let (h, m, s) = (next()?, next()?, next()?);
            if year > 99 || values.next().is_some() {
                return Err("Invalid EPL TS date or time".into());
            }
            let year = year as i32 + if year >= 90 { 1900 } else { 2000 };
            self.at = NaiveDate::from_ymd_opt(year, month, day)
                .and_then(|d| d.and_hms_opt(h, m, s))
                .ok_or("Invalid EPL TS date or time")?;
        } else if let Some(layout) = line.strip_prefix(b"TD") {
            self.date = layout;
            self.format(true, 0)?;
        } else if let Some(layout) = line.strip_prefix(b"TT") {
            self.time = layout;
            self.format(false, 0)?;
        }
        Ok(())
    }

    pub fn value(&self, input: &mut &[u8]) -> Result<Vec<u8>, ScanError> {
        let date = input.starts_with(b"TD");
        *input = &input[2..];
        let offset = if let Some(rest) = input.strip_prefix(b"+") {
            let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
            *input = &rest[digits..];
            std::str::from_utf8(&rest[..digits])
                .ok()
                .and_then(|v| v.parse::<u16>().ok())
                .filter(|n| !date || *n <= 253)
                .ok_or("Invalid EPL clock offset")?
        } else {
            0
        };
        self.format(date, offset)
    }

    fn format(&self, date: bool, offset: u16) -> Result<Vec<u8>, ScanError> {
        let delta = if date {
            Duration::days(i64::from(offset))
        } else {
            Duration::minutes(i64::from(offset))
        };
        let at = self
            .at
            .checked_add_signed(delta)
            .ok_or("Invalid EPL clock offset")?;
        let am_pm = !date && self.time.ends_with(b"+");
        let mut layout = if date {
            self.date
        } else if am_pm {
            &self.time[..self.time.len() - 1]
        } else {
            self.time
        };
        let mut output = String::new();
        let size = if date { 2 } else { 1 };
        for i in 0..3 {
            let (component, rest) = layout
                .split_at_checked(size)
                .ok_or("Incomplete EPL clock layout")?;
            let format = match component {
                b"y2" => "%y",
                b"y4" => "%Y",
                b"me" => "%b",
                b"mn" => "%m",
                b"dd" => "%d",
                b"h" if am_pm => "%I",
                b"h" => "%H",
                b"m" => "%M",
                b"s" => "%S",
                _ => return Err("Invalid EPL clock component".into()),
            };
            output.push_str(&at.format(format).to_string());
            if rest.is_empty() {
                if am_pm {
                    if i == 0 {
                        output.push(' ');
                    }
                    output.push_str(&at.format("%p").to_string());
                }
                output.make_ascii_uppercase();
                return Ok(output.into_bytes());
            }
            if !(32..=63).contains(&rest[0]) {
                return Err("Invalid EPL clock separator".into());
            }
            output.push(rest[0] as char);
            layout = &rest[1..];
        }
        Err("Too many EPL clock components".into())
    }
}

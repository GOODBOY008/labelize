//! Class Series 2 Programmer's Manual, pp. 17, 137–138, 143–145.
//! STX A sets the clock. A lower-case t selects a separate adjusted date.
use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime};
use std::borrow::Cow;

pub(super) struct Clock {
    now: NaiveDateTime,
    adjusted: NaiveDateTime,
    weekday: u32,
    julian: Option<u32>,
}

impl Clock {
    pub fn new(now: NaiveDateTime) -> Self {
        Self {
            now,
            adjusted: now,
            weekday: now.weekday().number_from_monday(),
            julian: None,
        }
    }

    pub fn set(&mut self, value: &[u8]) -> Result<(), String> {
        if value.len() != 16 || !value.iter().all(u8::is_ascii_digit) {
            return Err("Invalid DPL STX A clock setting".into());
        }
        let number = |i, j| {
            value[i..j]
                .iter()
                .fold(0u32, |n, &b| n * 10 + u32::from(b - b'0'))
        };
        let day = number(0, 1);
        if !(1..=7).contains(&day) {
            return Err("Invalid DPL day of week".into());
        }
        self.now = NaiveDate::from_ymd_opt(number(5, 9) as i32, number(1, 3), number(3, 5))
            .and_then(|date| date.and_hms_opt(number(9, 11), number(11, 13), 0))
            .ok_or("Invalid DPL date or time")?;
        self.adjusted = self.now;
        self.weekday = day;
        self.julian = Some(number(13, 16)).filter(|&n| n != 0);
        Ok(())
    }

    pub fn reset_offset(&mut self) {
        self.adjusted = self.now;
    }

    pub fn adjust(&mut self, unit: u8, arg: &[u8]) -> Result<(), String> {
        let digits = arg.strip_prefix(b"-").unwrap_or(arg);
        if digits.len() != 4 || !digits.iter().all(u8::is_ascii_digit) {
            return Err("Invalid DPL date offset".into());
        }
        let n = std::str::from_utf8(arg)
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .ok_or("Invalid DPL date offset")?;
        self.adjusted = match unit {
            b'D' => self.now.checked_add_signed(Duration::days(i64::from(n))),
            b'W' => self.now.checked_add_signed(Duration::weeks(i64::from(n))),
            b'M' | b'Y' => {
                let months = Months::new(n.unsigned_abs() * if unit == b'Y' { 12 } else { 1 });
                if n < 0 {
                    self.now.checked_sub_months(months)
                } else {
                    self.now.checked_add_months(months)
                }
            }
            _ => None,
        }
        .filter(|dt| (0..=9999).contains(&dt.year()))
        .ok_or("DPL date offset out of range")?;
        Ok(())
    }

    fn markers(&self, date: NaiveDateTime) -> String {
        let days = (date - self.now).num_days();
        let day = (i64::from(self.weekday) - 1 + days).rem_euclid(7) as usize;
        let name = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"][day];
        let month = date.format("%B").to_string();
        let ordinal = self.julian.unwrap_or_else(|| date.ordinal());
        format!(
            "{}{name}{:02}{month:<9}{:02}{:04}{}{ordinal:03}{}",
            day + 1,
            date.month(),
            date.day(),
            date.year().rem_euclid(10000),
            date.format("%H%I%M%p"),
            date.format("%S")
        )
        .to_ascii_uppercase()
    }

    pub fn expand<'a>(&self, data: &'a [u8]) -> Cow<'a, [u8]> {
        if !data.windows(2).any(|p| matches!(p, b"\x02T" | b"\x02D")) {
            return Cow::Borrowed(data);
        }
        let normal = self.markers(self.now);
        let adjusted = self.markers(self.adjusted);
        let mut output = Vec::with_capacity(data.len());
        let mut input = data;
        while let Some((&ch, rest)) = input.split_first() {
            input = rest;
            if ch != 2 || !matches!(input.first(), Some(b'T' | b'D')) {
                output.push(ch);
                continue;
            }
            let markers = if input[0] == b'T' {
                normal.as_bytes()
            } else {
                adjusted.as_bytes()
            };
            input = &input[1..];
            let end = input.iter().position(|&b| b == 2).unwrap_or(input.len());
            output.extend(input[..end].iter().map(|&b| match b {
                b'A'..=b'Z' => markers[(b - b'A') as usize],
                b'a'..=b'h' => markers[(b - b'a' + 26) as usize],
                _ => b,
            }));
            input = &input[end + usize::from(end < input.len())..];
        }
        Cow::Owned(output)
    }
}

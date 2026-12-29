//! CPCL for Link-OS sections 11.2.1–2, 11.22 and 11.23.
//! Utility settings last for this stream only. Invalid settings have no effect.
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use std::borrow::Cow;

#[derive(Clone)]
pub(super) struct Clock(pub NaiveDateTime);

impl Clock {
    pub fn set(&mut self, command: &str, value: &str) {
        let value = value.trim();
        if command.eq_ignore_ascii_case("SET-DATE")
            && value.len() == 10
            && let Ok(date) = NaiveDate::parse_from_str(value, "%m-%d-%Y")
            && (1990..=2089).contains(&date.year())
        {
            self.0 = date.and_time(self.0.time());
        } else if command.eq_ignore_ascii_case("SET-TIME")
            && value.len() == 8
            && let Ok(time) = NaiveTime::parse_from_str(value, "%H:%M:%S")
        {
            self.0 = self.0.date().and_time(time);
        }
    }

    pub fn expand<'a>(&self, raw: &'a [u8]) -> Cow<'a, [u8]> {
        let (prefix, token) = raw.split_at(raw.len().saturating_sub(6));
        let format = if token.eq_ignore_ascii_case(b"!<DATE") {
            "%m-%d-%Y"
        } else if token.eq_ignore_ascii_case(b"!<TIME") {
            "%H:%M:%S"
        } else {
            return Cow::Borrowed(raw);
        };
        let mut data = prefix.to_vec();
        data.extend(self.0.format(format).to_string().bytes());
        Cow::Owned(data)
    }
}

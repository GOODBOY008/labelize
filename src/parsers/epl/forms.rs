//! One-pass EPL record framing with non-recursive replay of stored forms.
//! Keep ranges in the original job so errors still point to the source
//! command, and never scan a prompt answer as executable printer input.

use super::clock::Clock;
use super::download::{self, Download};
use super::parser::{gw_span, GwError, GwSpan};
use super::variables::{Definitions, Values};
use crate::job::{ScanError, Trace};
use std::rc::Rc;
use std::{borrow::Cow, collections::HashMap, ops::Range};

pub(super) enum Command<'a> {
    Text(Cow<'a, [u8]>),
    File(Download<'a>),
    Graphic(GwSpan),
}

pub(super) struct Record<'a> {
    pub command: Command<'a>,
    pub bytes: Range<usize>,
    pub finish: usize,
}

/// Return the content range and advance past LF, CR or a single CRLF.
/// Do not swallow empty records. A blank line can be a variable value.
pub(super) fn line(data: &[u8], cursor: &mut usize) -> Range<usize> {
    let start = *cursor;
    let end = data[start..]
        .iter()
        .position(|b| matches!(b, b'\r' | b'\n'))
        .map_or(data.len(), |n| start + n);
    *cursor = end + usize::from(end < data.len()) + usize::from(data[end..].starts_with(b"\r\n"));
    start..end
}

/// For GW the byte immediately after the separator belongs to the bitmap.
pub(super) fn header_end(end: usize, next: usize) -> usize {
    end.max(next.saturating_sub(1))
}

fn read<'a>(
    data: &'a [u8],
    cursor: &mut usize,
    trace: &mut Trace,
    page: usize,
) -> Result<Option<Record<'a>>, String> {
    while *cursor < data.len() {
        let range = line(data, cursor);
        let raw = &data[range.clone()];
        let value = raw.trim_ascii();
        if value.is_empty() {
            continue;
        }
        let start = range.end - raw.trim_ascii_start().len();
        let mut end = start + value.len();
        trace.cursor.at(Some(page), start..end);
        let command = if value.starts_with(b"GM") {
            let file = download::layout(data, start)
                .map_err(|e| trace.cursor.scan_error(e, data, start))?;
            end = file.payload.end;
            *cursor = end;
            Command::File(file)
        } else if let Some(span) = gw_span(data, range.start, header_end(range.end, *cursor))
            .map_err(|e| {
                let (code, end) = match e {
                    GwError::Truncated { .. } => ("data.truncated", data.len()),
                    GwError::Invalid(_) => ("job.invalid", range.end),
                };
                trace.cursor.fail(code, page, range.start..end);
                e.to_string()
            })?
        {
            end = span.data_end;
            *cursor = end;
            Command::Graphic(span)
        } else {
            Command::Text(Cow::Borrowed(value))
        };
        trace.cursor.at(Some(page), start..end);
        return Ok(Some(Record {
            command,
            bytes: start..end,
            finish: end,
        }));
    }
    Ok(None)
}

struct Form {
    body: Range<usize>,
    replay_cost: usize,
    definitions: Definitions,
}

struct Replay<'a> {
    end: usize,
    resume: usize,
    finish: usize,
    values: Rc<Values<'a>>,
}

pub(super) struct Stream<'a> {
    data: &'a [u8],
    cursor: usize,
    forms: HashMap<&'a [u8], Form>,
    selected: Option<&'a [u8]>,
    pending_delete: Option<&'a [u8]>,
    replay: Option<Replay<'a>>,
    pub remaining: usize,
    pub clock: Clock<'a>,
}

fn name(line: &[u8]) -> Result<&[u8], String> {
    line[2..]
        .trim_ascii()
        .strip_prefix(b"\"")
        .and_then(|v| v.strip_suffix(b"\""))
        .filter(|v| (1..=8).contains(&v.len()) && !v.contains(&b'"') && !v.contains(&0))
        .ok_or_else(|| "Expected an EPL form name in quotes (1 to 8 bytes)".into())
}

impl<'a> Stream<'a> {
    pub fn new(data: &'a [u8], clock: Clock<'a>) -> Self {
        Self {
            data,
            cursor: 0,
            forms: HashMap::new(),
            selected: None,
            pending_delete: None,
            replay: None,
            remaining: super::super::graphics::MAX_JOB_BYTES,
            clock,
        }
    }

    fn store(&mut self, key: &'a [u8], trace: &mut Trace, page: usize) -> Result<(), String> {
        if self.forms.contains_key(key) {
            return Err("EPL form already exists. Delete it before replacing it.".into());
        }
        self.pending_delete = None;
        let begin = self.cursor;
        let mut definitions = Definitions::default();
        let mut body = begin;
        let mut started = false;
        let mut commands = 0usize;
        let mut automatic = false;
        while self.cursor < self.data.len() {
            let before = self.cursor;
            let Some(record) = read(self.data, &mut self.cursor, trace, page)? else {
                break;
            };
            let cmd = &self.data[record.bytes];
            if cmd == b"FE" {
                // Short records can create large element lists after many FRs.
                // Account for the replayed records as well as their wire size.
                let size = std::mem::size_of::<crate::elements::LabelElement>();
                let replay_cost = (before - body).saturating_add(commands.saturating_mul(size));
                self.forms.insert(
                    key,
                    Form {
                        body: body..before,
                        replay_cost,
                        definitions,
                    },
                );
                return Ok(());
            }
            if automatic {
                return Err("EPL PA must end the stored form".into());
            }
            if cmd.contains(&0) {
                return Err("NUL in an EPL stored form".into());
            }
            if cmd.starts_with(b"V")
                || cmd.starts_with(b"C") && cmd.get(1).is_some_and(u8::is_ascii_digit)
            {
                if started {
                    return Err("EPL declarations must precede form commands".into());
                }
                definitions
                    .declare(cmd)
                    .map_err(|e| trace.cursor.command_error(e))?;
                body = self.cursor;
            } else {
                // Global commands and recursive retrievals cannot be stored.
                if matches!(cmd, b"?" | b"N" | b"C")
                    || matches!(
                        cmd.get(..2),
                        Some(b"FS" | b"FR" | b"FK" | b"GM" | b"GK" | b"TS")
                    )
                    || cmd.starts_with(b"P") && !cmd.starts_with(b"PA")
                {
                    return Err("Invalid global command in an EPL form".into());
                }
                automatic = cmd.starts_with(b"PA");
                started = true;
                commands += 1;
            }
        }
        trace.cursor.unfinished("FE", page, begin..self.data.len());
        Err("Incomplete EPL stored form: missing FE".into())
    }

    fn recall(
        &mut self,
        prompt: bool,
        mut finish: usize,
        trace: &mut Trace,
        page: usize,
    ) -> Result<(), String> {
        let key = self.selected.ok_or("EPL ? requires a retrieved form")?;
        let form = self.forms.get(key).ok_or("Unresolved EPL form")?;
        let mut values = Values::default();
        if !form.definitions.is_empty() && !prompt {
            let mut range = line(self.data, &mut self.cursor);
            while self.cursor < self.data.len() && self.data[range.clone()].trim_ascii().is_empty()
            {
                range = line(self.data, &mut self.cursor);
            }
            if self.data[range.clone()].trim_ascii() != b"?" {
                trace.cursor.unfinished("?", page, range);
                return Err("EPL form requires variable answers after ?".into());
            }
        }
        for field in form.definitions.fields() {
            if self.cursor >= self.data.len() {
                trace
                    .cursor
                    .unfinished("variable data", page, self.cursor..self.cursor);
                return Err("Missing EPL form answer".into());
            }
            let range = line(self.data, &mut self.cursor);
            finish = range.end;
            trace.cursor.at(Some(page), range.clone());
            values
                .answer(field, &self.data[range])
                .map_err(|e| trace.cursor.command_error(e))?;
        }
        self.remaining = self
            .remaining
            .checked_sub(form.replay_cost)
            .ok_or_else(|| {
                trace
                    .cursor
                    .command_error(ScanError::Limit("EPL form replay limit exceeded"))
            })?;
        self.replay = Some(Replay {
            end: form.body.end,
            resume: self.cursor,
            finish,
            values: Rc::new(values),
        });
        self.cursor = form.body.start;
        Ok(())
    }

    pub fn values(&self) -> Option<&Rc<Values<'a>>> {
        self.replay.as_ref().map(|r| &r.values)
    }

    pub fn next(&mut self, trace: &mut Trace, page: usize) -> Result<Option<Record<'a>>, String> {
        loop {
            if let Some(replay) = &self.replay
                && self.cursor >= replay.end
            {
                self.cursor = replay.resume;
                self.replay = None;
            }
            let Some(mut record) = read(self.data, &mut self.cursor, trace, page)? else {
                return Ok(None);
            };
            let raw = &self.data[record.bytes.clone()];
            if let Some(replay) = &self.replay {
                if let Command::Text(line) = &mut record.command
                    && let Some(args) = raw.strip_prefix(b"PA")
                {
                    *line = Cow::Owned(
                        replay
                            .values
                            .print(args)
                            .map_err(|e| trace.cursor.command_error(e))?,
                    );
                    record.finish = replay.finish;
                }
                return Ok(Some(record));
            }
            if raw.starts_with(b"FS") {
                self.store(name(raw)?, trace, page)?;
                continue;
            }
            if raw.starts_with(b"FK") {
                let key = name(raw)?;
                if key == b"*" {
                    self.forms.clear();
                    self.selected = None;
                    self.pending_delete = None;
                } else if self.pending_delete == Some(key) {
                    self.forms.remove(key);
                    self.pending_delete = None;
                    if self.selected == Some(key) {
                        self.selected = None;
                    }
                } else {
                    self.pending_delete = Some(key);
                }
                continue;
            }
            trace.cursor.opened.get_or_insert(record.bytes.start);
            if raw.starts_with(b"FR") || raw == b"?" {
                if raw != b"?" {
                    self.selected = Some(name(raw)?);
                }
                self.recall(raw == b"?", record.finish, trace, page)?;
                continue;
            }
            if raw == b"FE" {
                return Err("Unmatched EPL FE".into());
            }
            return Ok(Some(record));
        }
    }
}

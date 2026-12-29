//! Diagnostic cursor over the original input. Only a language's own scanner
//! knows which bytes are commands and which are data.
use super::Trace;
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Cursor {
    pub opened: Option<usize>,
    pub expected: Option<String>,
    pub completed: usize,
    pub page: Option<usize>,
    pub bytes: Option<Range<usize>>,
    pub code: Option<&'static str>,
}

impl Cursor {
    pub fn at(&mut self, page: Option<usize>, bytes: Range<usize>) {
        self.page = page;
        self.bytes = Some(bytes);
        self.code = None;
        self.expected = None;
    }

    pub fn fail(&mut self, code: &'static str, page: usize, bytes: Range<usize>) {
        self.at(Some(page), bytes);
        self.code = Some(code);
    }

    pub fn unfinished(&mut self, expected: impl Into<String>, page: usize, boundary: Range<usize>) {
        self.fail("job.incomplete", page, boundary);
        self.expected = Some(expected.into());
    }

    pub fn scan_error(&mut self, error: ScanError, data: &[u8], start: usize) -> String {
        let end = match error {
            ScanError::Truncated(_) => data.len(),
            _ => data[start..]
                .iter()
                .position(|b| matches!(b, b'\n' | b'\r'))
                .map_or(data.len(), |n| start + n),
        };
        self.bytes = Some(start..end);
        self.command_error(error)
    }

    /// Keep the exact range when the scanner has already framed the command.
    pub fn command_error(&mut self, error: ScanError) -> String {
        self.code = Some(error.code());
        error.message()
    }
}

impl Trace {
    /// Called by the language parser at the original command boundary,
    /// before a missing field could disappear from the layout entirely.
    pub fn barcode_result(&mut self, rendered: bool) {
        if self.enabled && !rendered && self.omitted_barcode.is_none() {
            self.omitted_barcode = self.cursor.bytes.clone();
        }
    }

    /// Resolve the pending field only when the buffer is actually used.
    /// Clearing or aborting a format can legitimately discard its contents.
    pub fn check_barcodes(&mut self, page: usize) -> Result<(), String> {
        if let Some(span) = self.omitted_barcode.take() {
            self.cursor.fail("job.invalid", page, span);
            return Err(format!(
                "Barcode on page {page} would not print. Check the data and command parameters."
            ));
        }
        Ok(())
    }

    /// Closing, clearing and storing are not necessarily printing. Count
    /// printable formats only, after the parser has decided how many pages.
    pub fn finish(&mut self, pages: Range<usize>, end: usize) {
        let start = self.cursor.opened.take();
        if !self.enabled || pages.is_empty() {
            return;
        }
        self.cursor.completed += 1;
        let format = self.cursor.completed;
        for index in pages {
            let page = self.page(index);
            if page.format == 0 {
                page.format = format;
            }
            page.source_bytes = start.map(|begin| begin..end);
            // Count copies only after every field in the format has resolved.
            // Until then an error's page needs just the preceding batches.
            if let Some(batch) = page.batch {
                self.quantities.extra += batch.sets * batch.copies_per_set - 1;
            }
        }
    }
}

/// A counted field can end anywhere in the stream. Propagate this fact from
/// the byte reader, never from words in the (possibly localized) message.
#[derive(Debug)]
pub(crate) enum ScanError {
    Invalid(String),
    Truncated(&'static str),
    Limit(&'static str),
}

impl ScanError {
    fn code(&self) -> &'static str {
        match self {
            Self::Truncated(_) => "data.truncated",
            Self::Limit(_) => "limit.exceeded",
            Self::Invalid(_) => "job.invalid",
        }
    }

    fn message(self) -> String {
        match self {
            Self::Invalid(s) => s,
            Self::Limit(s) | Self::Truncated(s) => s.into(),
        }
    }
}
impl From<String> for ScanError {
    fn from(message: String) -> Self {
        Self::Invalid(message)
    }
}
impl From<&str> for ScanError {
    fn from(message: &str) -> Self {
        Self::Invalid(message.into())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{prepare_traced, JobOptions, Trace};
    use crate::Language;

    #[test]
    fn unfinished_records_keep_the_opener_and_active_terminator() {
        for (language, prior, tail, expected) in [
            (
                Language::Zpl,
                b"^XA^FDa^FS^XZ^CC!".as_slice(),
                b"!XA!FDpart!FS".as_slice(),
                "!XZ",
            ),
            (
                Language::Epl,
                b"N\nLO0,1,2,2\nP1\r\n",
                b"N\rLO0,1,2,2\n",
                "P",
            ),
            (
                Language::Tspl,
                b"CLS\nBAR 1,2,3,4\nPRINT 1\n",
                b"SIZE 20 mm,30 mm\nCLS\nBAR 1,1,2,3",
                "PRINT",
            ),
            (
                Language::Cpcl,
                b"! 0 203 203 40 1\nLINE 0 0 3 3 1\nPRINT\r\n",
                b"! 0 203 203 50 1\n",
                "PRINT or END",
            ),
            (
                Language::Dpl,
                b"\x02L\r1X1100000400005L020005\rE\r",
                b"\x02L\rD11\r",
                "E or X",
            ),
        ] {
            let input = [prior, tail].concat();
            let mut trace = Trace::active();
            let error = prepare_traced(
                &input,
                &JobOptions {
                    language: Some(language),
                    ..Default::default()
                },
                false,
                &mut trace,
            )
            .unwrap_err();
            assert_eq!((error.code, error.page), ("job.incomplete", Some(2)));
            assert_eq!(trace.cursor.opened, Some(prior.len()));
            assert_eq!(trace.cursor.expected.as_deref(), Some(expected));
            assert_eq!(trace.cursor.completed, 1);
        }
    }
}

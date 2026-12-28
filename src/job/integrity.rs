//! Verify a printer's declared batches before exposing any prepared page.
//! Store one record per printable format. Only the parser expands copies.
use super::Trace;
use std::ops::Range;

#[derive(Default)]
pub(crate) struct PrintPlan {
    formats: Vec<Format>,
}

struct Format {
    copies: usize,
    bytes: Range<usize>,
}

impl PrintPlan {
    /// Called after the parser checks the page budget and before it resolves
    /// fields. Setup, downloads and save-only operations have no page number.
    pub fn expect(&mut self, copies: usize, bytes: Range<usize>) -> usize {
        debug_assert!(copies > 0);
        self.formats.push(Format { copies, bytes });
        self.formats.len()
    }

    pub fn reconcile(self, trace: &mut Trace, output_pages: usize) -> Result<(), String> {
        let mut index = 0;
        for (position, format) in self.formats.iter().enumerate() {
            for copy in 1..=format.copies {
                if index >= output_pages
                    || !trace.pages.get(index).is_some_and(|p| {
                        p.format == position + 1 && p.copy == copy && p.copies == format.copies
                    })
                {
                    trace
                        .cursor
                        .fail("job.invalid", index + 1, format.bytes.clone());
                    return Err(
                        "The output does not match the requested label order and copies.".into(),
                    );
                }
                index += 1;
            }
        }
        if output_pages != index || trace.pages.len() != index {
            return Err("Unexpected extra pages in the print job.".into());
        }

        // Only the new API can prove that each affected page still has ink.
        // Legacy callers have no way to represent this additional loss.
        if trace.verify_integrity {
            trace.parsed_pages = Some(index);
            return Ok(());
        }

        // The v2 protocol cannot express consent to an omitted barcode.
        // Fail closed and locate the first affected run, even if there is
        // other ink. A later substitution or recall may have different data.
        for (index, page) in trace.pages.iter().enumerate() {
            let Some(omission) = page.omitted_pdf417.first() else {
                continue;
            };
            let first = index + 1;
            let last = first
                + trace.pages[first..]
                    .iter()
                    .take_while(|p| {
                        p.format == page.format && p.omitted_pdf417.first() == Some(omission)
                    })
                    .count();
            let location = if last == first {
                format!("page {first}")
            } else {
                format!("pages {first}-{last}")
            };
            trace
                .cursor
                .fail("job.invalid", first, omission.bytes.clone());
            return Err(format!(
                "Label {} cannot fit PDF417 on {location} of {output_pages}. Check data length, rows, columns and error correction.",
                page.format
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_duplicate_and_reordered_pages_fail_before_delivery() {
        for output in [
            vec![(1, 1)],
            vec![(1, 1), (1, 1)],
            vec![(1, 2), (1, 1)],
            vec![(2, 1), (1, 2)],
            vec![(1, 1), (1, 2), (1, 2)],
        ] {
            let mut plan = PrintPlan::default();
            plan.expect(2, 0..40);
            let mut trace = Trace::active();
            for (i, (format, copy)) in output.iter().enumerate() {
                let page = trace.page(i);
                page.format = *format;
                page.copy = *copy;
                page.copies = 2;
            }
            assert!(
                plan.reconcile(&mut trace, output.len()).is_err(),
                "{output:?}"
            );
        }
    }
}

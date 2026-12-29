//! Capture quantity in the language scanner. Raw bitmap contents, text
//! and comments are opaque here. ZPL already expands at field resolution.
use super::{ParsePolicy, Trace};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopyPolicy {
    /// Preserve the file and desktop convention. ZPL expands ^PQ. Other
    /// frontends emit one page for each printable format.
    #[default]
    Compatible,
    /// Expand EPL P, TSPL PRINT, CPCL header quantity and DPL Q exactly
    /// once. Only identical repeats are supported for these languages.
    Declared,
}

/// Logical grouping for a physical page. Sets advance before the next
/// format. Pages in each set have consecutive one-based copy numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Batch {
    pub sets: usize,
    pub copies_per_set: usize,
}

#[derive(Default)]
pub(super) struct Quantities {
    pub policy: CopyPolicy,
    pending: Option<(Option<Batch>, Range<usize>)>,
    counter: Option<Range<usize>>,
    persistent_counter: Option<Range<usize>>,
    pub extra: usize,
}

impl Quantities {
    pub fn new(policy: CopyPolicy) -> Self {
        Self {
            policy,
            ..Default::default()
        }
    }
}

fn count(raw: &str, max: usize) -> Option<usize> {
    let value = raw.trim();
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|n| (1..=max).contains(n))
}

impl Trace {
    pub fn declared(&self) -> bool {
        self.quantities.policy == CopyPolicy::Declared
    }

    /// Keep only the last setting in a format. Do not fail a discarded
    /// format or allocate based on a quantity read from the wire.
    pub fn quantity(&mut self, sets: &str, copies: &str, max: usize) {
        if self.declared()
            && let Some(bytes) = self.cursor.bytes.clone()
        {
            let batch = count(sets, max)
                .zip(count(copies, max))
                .map(|(sets, copies_per_set)| Batch {
                    sets,
                    copies_per_set,
                });
            self.quantities.pending = Some((batch, bytes));
        }
    }

    pub fn sets(&mut self, args: &str, max: usize) {
        let (sets, copies) = args.split_once(',').unwrap_or((args, "1"));
        self.quantity(sets, copies, max);
    }

    pub fn counter(&mut self) {
        if self.declared() {
            self.quantities.counter = self.cursor.bytes.clone();
        }
    }

    pub fn persistent_counter(&mut self) {
        if self.declared() {
            self.quantities.persistent_counter = self.cursor.bytes.clone();
        }
    }

    pub fn clear_quantity(&mut self) {
        self.quantities.pending = None;
        self.quantities.counter = None;
    }

    /// Check the entire batch against the receiver's physical page budget
    /// before cloning any page metadata. Each label shares its immutable IR.
    pub fn commit_batch(&mut self, index: usize, policy: ParsePolicy) -> Result<(), String> {
        if !self.declared() {
            return policy.check_count(index + 1, self);
        }
        let counter = self
            .quantities
            .counter
            .take()
            .or_else(|| self.quantities.persistent_counter.clone());
        let Some((batch, bytes)) = self.quantities.pending.take() else {
            if policy
                .max_labels
                .is_some_and(|n| index + self.quantities.extra >= n)
            {
                self.cursor.page = Some(index + 1);
                self.cursor.code = Some("limit.exceeded");
                return Err("Print quantity exceeds the page limit".into());
            }
            return Ok(());
        };
        let Some(batch) = batch else {
            self.cursor.fail("job.invalid", index + 1, bytes);
            return Err("Expected a positive printer quantity within the device range".into());
        };
        let total = batch.sets.checked_mul(batch.copies_per_set);
        let limit = policy.max_labels.unwrap_or(usize::MAX);
        let Some(total) =
            total.filter(|n| *n <= limit.saturating_sub(index + self.quantities.extra))
        else {
            self.cursor.fail("limit.exceeded", index + 1, bytes);
            return Err(format!("Print quantity exceeds the {limit} page limit"));
        };
        if total > 1
            && let Some(source) = counter
        {
            self.cursor.fail("job.invalid", index + 1, source);
            return Err(
                "This printer counter cannot be expanded safely. Supply the resolved labels."
                    .into(),
            );
        }
        self.page(index).batch = Some(batch);
        self.quantities.extra += total - 1;
        Ok(())
    }
}

//! Opt-in accounting for symbols known before flattening. Supply the
//! independent source inventory, never one inferred from the finished image.
//! Printer commands alone establish only native coverage, even if all the
//! native elements were checked. An image alone establishes neither.
use crate::{error::Result, LabelizeError};
use std::collections::BTreeSet;

mod bound;
mod surface;
pub use crate::margins::{MarginInspection, MarginStatus};
pub use bound::{prepare_with_intents, IntentJob, IntentMap, NativePlacement};
pub use surface::{inspect_composition, DotChange, SymbolEvidence, SymbolIntent, SymbolMask};

/// Where the inventory came from, independent of the outcome of any check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
#[non_exhaustive]
pub enum Scope {
    Document,
    NativeOnly,
    Unknown,
}

/// One physical occurrence. All numbers are one-based. A caption shares its
/// symbol's id. Distinct occurrences of identical data have distinct ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SymbolId {
    pub page: usize,
    pub format: usize,
    pub copy: usize,
    /// An opaque caller-assigned id local to the source snapshot.
    pub source: usize,
    pub instance: usize,
}

impl SymbolId {
    /// First instance on the first page of a single-format job.
    pub fn single(source: usize) -> Self {
        Self {
            page: 1,
            format: 1,
            copy: 1,
            source,
            instance: 1,
        }
    }

    fn validate(self) -> Result<()> {
        if [
            self.page,
            self.format,
            self.copy,
            self.source,
            self.instance,
        ]
        .contains(&0)
        {
            return Err(LabelizeError::Render(
                "Symbol identifiers must be one-based".into(),
            ));
        }
        Ok(())
    }
}

/// Exactly one outcome for the body. Missing means proven absent. Uncertain
/// means a concrete conflict was observed but couldn't be fully quantified.
/// Margins and captions never add another body to the inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
#[non_exhaustive]
pub enum Body {
    Intact,
    Damaged,
    Missing,
    Uncertain,
    Unassessed,
}

/// Reasons are stable diagnostic codes. The caller decides which outcomes
/// require confirmation and how to present them.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct SymbolCheck {
    pub id: SymbolId,
    pub body: Body,
    pub reason: Option<&'static str>,
}

impl SymbolCheck {
    pub fn new(id: SymbolId, body: Body, reason: Option<&'static str>) -> Self {
        Self { id, body, reason }
    }
}

/// Reconciled by identity, including explicit gaps in inspection.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct CoverageReport {
    pub scope: Scope,
    /// Total expected in the document, if the document was provided.
    pub expected: Option<usize>,
    /// Includes proven omissions and concrete uncertain results.
    pub checked: usize,
    pub unassessed: usize,
    pub symbols: Vec<SymbolCheck>,
}

/// Maximum number of distinct, detailed occurrences in an inventory.
pub const MAX_SYMBOLS: usize = 2048;

/// Require an exact one-to-one correspondence. A different copy, duplicated
/// source or missing result is an error even if total counts agree.
/// Use [Body::Unassessed] and an explicit reason for an unavailable check.
///
/// ```
/// use labelize::job::coverage::{reconcile, Body, Scope, SymbolCheck, SymbolId};
/// let id = SymbolId::single(3);
/// let checks = [SymbolCheck::new(id, Body::Intact, None)];
/// let report = reconcile(Scope::Document, &[id], &checks)?;
/// assert_eq!(report.expected, Some(1));
/// # Ok::<(), labelize::LabelizeError>(())
/// ```
pub fn reconcile(
    scope: Scope,
    inventory: &[SymbolId],
    checks: &[SymbolCheck],
) -> Result<CoverageReport> {
    let mismatch = || LabelizeError::Render("Inconsistent symbol evidence".into());
    if inventory.len() > MAX_SYMBOLS
        || inventory.len() != checks.len()
        || (scope == Scope::Unknown && !inventory.is_empty())
    {
        return Err(mismatch());
    }
    let mut remaining = BTreeSet::new();
    for id in inventory {
        id.validate()?;
        if !remaining.insert(*id) {
            return Err(mismatch());
        }
    }
    let mut unassessed = 0;
    for check in checks {
        if !remaining.remove(&check.id)
            || check
                .reason
                .is_some_and(|s| s.trim().is_empty() || s.len() > 128)
            || (check.body == Body::Intact) != check.reason.is_none()
        {
            return Err(mismatch());
        }
        unassessed += usize::from(check.body == Body::Unassessed);
    }
    let mut symbols = checks.to_vec();
    symbols.sort_unstable_by_key(|s| s.id);
    Ok(CoverageReport {
        scope,
        expected: (scope == Scope::Document).then_some(inventory.len()),
        checked: inventory.len() - unassessed,
        unassessed,
        symbols,
    })
}

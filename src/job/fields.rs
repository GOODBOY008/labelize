//! Correlate ink with an optional, ordered template map. Layout facts never
//! replace composition, physical clipping or integrity evidence.
use super::*;
use crate::{native::Bounds, template::BoundField};

/// Output byte interval and expected paper region for one field. Preserve the
/// order of the fields returned by [crate::PrintTemplate::bind]. The caller
/// is responsible for associating this map with the exact job that produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldConstraint {
    pub bytes: Range<usize>,
    pub expected: Option<Bounds>,
}

impl From<&BoundField> for FieldConstraint {
    fn from(value: &BoundField) -> Self {
        Self {
            bytes: value.bytes.clone(),
            expected: value.source.expected,
        }
    }
}

/// A printed field on one page. Coordinates are half-open printer dots
/// before paper clipping and output scaling. A field may print several
/// times or have no attributable ink, e.g. an empty text replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct FieldPlacement {
    /// One-based field ordinal, independent of the object and element numbers.
    pub field: usize,
    pub page: usize,
    pub element: usize,
    pub bounds_dots: [i64; 4],
    pub quiet_dots: Option<[i64; 4]>,
    /// Ink or symbol body only. Exceeding a design rectangle alone is
    /// informational, and does not establish a damaged or clipped symbol.
    pub exceeds_object: Option<bool>,
}

/// Perform [prepare_with_quality] and compare each unambiguous printer
/// command with its field constraint. Binary payloads are never scanned.
/// Unattributable commands are omitted, never assigned by display order.
pub fn prepare_with_field_layout(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
    copies: CopyPolicy,
    fields: &[FieldConstraint],
) -> Result<(CheckedJob, Vec<FieldPlacement>), IntegrityError> {
    prepare_tracking_symbols(bytes, options, target, copies, fields, |_, _, _, _| {})
}

pub(super) fn prepare_tracking_symbols(
    bytes: &[u8],
    options: &JobOptions,
    target: &AnalysisTarget,
    copies: CopyPolicy,
    fields: &[FieldConstraint],
    mut record: impl FnMut(
        usize,
        usize,
        Range<usize>,
        (
            crate::margins::MarginPolicy,
            crate::margins::MarginInspection,
        ),
    ),
) -> Result<(CheckedJob, Vec<FieldPlacement>), IntegrityError> {
    let mut cursor = 0;
    for field in fields {
        let r = &field.bytes;
        if r.start < cursor
            || r.end < r.start
            || r.end > bytes.len()
            || field
                .expected
                .is_some_and(|b| b.left >= b.right || b.top >= b.bottom)
        {
            return Err(IntegrityError {
                error: JobError::new("options.invalid", "Invalid template field constraints"),
                context: Box::default(),
            });
        }
        cursor = r.end;
    }
    let verified =
        verification::verify(bytes, options, target, copies, verification::Check::Fields)?;
    let mut placements = Vec::new();
    for (page, proof) in verified
        .prepared()
        .pages()
        .iter()
        .zip(&verified.analyzed.proofs)
    {
        for p in &proof.placements {
            let Some(command) = page.command_range(p.element) else {
                continue;
            };
            if let Some(margins) = p.margins {
                record(page.number, p.element, command.clone(), margins);
            }
            let i = fields.partition_point(|f| f.bytes.end <= command.start);
            let Some(field) = fields.get(i) else { continue };
            if field.bytes.start >= command.end
                || field.bytes.is_empty()
                || fields
                    .get(i + 1)
                    .is_some_and(|next| next.bytes.start < command.end)
            {
                continue;
            }
            let [l, t, r, b] = p.bounds;
            let exceeds_object = field.expected.map(|area| {
                l < i64::from(area.left)
                    || t < i64::from(area.top)
                    || r > i64::from(area.right)
                    || b > i64::from(area.bottom)
            });
            placements.push(FieldPlacement {
                field: i + 1,
                page: page.number,
                element: p.element,
                bounds_dots: p.bounds,
                quiet_dots: p.quiet,
                exceeds_object,
            });
        }
    }
    Ok((quality::checked(verified, target)?, placements))
}

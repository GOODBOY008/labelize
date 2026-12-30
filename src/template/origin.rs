//! Opt-in provenance. A marker is a field, never an inferred design object.
//! The printer file stays self-contained and does not need a sidecar.
use super::*;

/// What this field prints. A caption and its symbol have distinct ordinals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
#[non_exhaustive]
pub enum FieldRole {
    Text,
    Barcode,
    Caption,
}

/// Optional, caller-supplied information about a design field.
/// The writer never inserts it into the command stream. Directory templates
/// carry an object number in the file and require one when written.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FieldOrigin {
    /// One-based source number. The engine does not interpret this identifier.
    pub object: Option<usize>,
    /// Expected region in displayed printer dots. Half-open, before output scaling.
    pub expected: Option<crate::native::Bounds>,
}

/// Location of one replacement. Ranges and numbers follow printer order.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct FieldSource {
    /// One-based ordinal, counting each marker or directory entry once.
    pub field: usize,
    pub object: Option<usize>,
    pub kind: String,
    pub role: FieldRole,
    /// Half-open replacement interval in the original file, including the
    /// directory offset. For inline markers this includes the marker line.
    pub template_bytes: Range<usize>,
    pub expected: Option<crate::native::Bounds>,
}

/// The output interval is computed while escaping and encoding the value.
/// An empty text replacement may occupy zero bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct BoundField {
    pub source: FieldSource,
    pub bytes: Range<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct FieldProblem {
    pub reason: FieldProblemReason,
    pub source: FieldSource,
    pub fields: Vec<String>,
    pub message: String,
}

/// Stable categories for a record error. Use the message as a fallback
/// when the target-specific value restriction is more precise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
#[non_exhaustive]
pub enum FieldProblemReason {
    MissingValue,
    EmptyBarcode,
    ExpansionLimit,
    InvalidValue,
}

/// No program is returned for a record with one or more invalid fields.
#[derive(Debug)]
pub enum Binding {
    Bound {
        bytes: Vec<u8>,
        fields: Vec<BoundField>,
    },
    Invalid {
        problems: Vec<FieldProblem>,
    },
}

impl PrintTemplate {
    /// Exact input file. Reopening these bytes retains directory object IDs
    /// but drops design-only hints, including all ZPL object numbers.
    pub fn as_bytes(&self) -> &[u8] {
        &self.body
    }

    /// All occurrences, including several fields using the same variable.
    pub fn sources(&self) -> impl ExactSizeIterator<Item = FieldSource> + '_ {
        (0..self.slots.len()).map(|index| self.source(index))
    }

    fn source(&self, index: usize) -> FieldSource {
        let slot = &self.slots[index];
        let kind = &slot.usage.kind;
        let role = match kind.as_str() {
            "text" | "block" => FieldRole::Text,
            _ if kind.ends_with("-caption") => FieldRole::Caption,
            _ => FieldRole::Barcode,
        };
        FieldSource {
            field: index + 1,
            object: slot.origin.object,
            expected: slot.origin.expected,
            kind: kind.clone(),
            role,
            template_bytes: self.start + slot.range.start..self.start + slot.range.end,
        }
    }

    /// Bind once, returning exact ranges in the completed job or located
    /// problems. The output budget includes all unmodified printer data.
    pub fn bind(
        &self,
        values: &TemplateValues,
        max_bytes: usize,
    ) -> Result<Binding, LabelizeError> {
        let mut fields = Vec::new();
        let mut invalid = Vec::new();
        let outcome = self.encode_job(values, max_bytes, false, |i, output| match output {
            Ok(bytes) => fields.push(BoundField {
                source: self.source(i),
                bytes,
            }),
            Err(reason) => invalid.push((i, reason)),
        });
        match outcome {
            Ok(bytes) => Ok(Binding::Bound { bytes, fields }),
            Err(FillError::Fields(errors)) => Ok(Binding::Invalid {
                problems: invalid
                    .into_iter()
                    .zip(errors)
                    .map(|((i, reason), p)| FieldProblem {
                        reason,
                        source: self.source(i),
                        fields: p.fields,
                        message: p.message,
                    })
                    .collect(),
            }),
            Err(e) => Err(LabelizeError::Encode(e.to_string())),
        }
    }

    pub(crate) fn with_origins(
        mut self,
        origins: impl ExactSizeIterator<Item = FieldOrigin>,
    ) -> Result<Self, LabelizeError> {
        if self.slots.len() != origins.len() {
            return Err(LabelizeError::Encode(
                "Template source map does not match the emitted fields".into(),
            ));
        }
        for (slot, origin) in self.slots.iter_mut().zip(origins) {
            slot.origin = origin;
        }
        Ok(self)
    }
}

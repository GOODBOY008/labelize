//! Fill a template exported by Labelize Studio with one record of string values.
//! The same filled bytes can be sent to a printer or passed to [`crate::render_png`].
use crate::{LabelizeError, Language};
use std::{collections::BTreeMap, fmt, ops::Range};

pub(crate) mod barcode;
mod expression;
mod native;
pub(crate) use native::{native_encoding, native_sample};
mod origin;
#[cfg(feature = "template-json")]
mod request;
mod zpl;
use barcode::*;
use expression::Expression;
pub use expression::{encode_expression, ExpressionPart};
pub use origin::{
    Binding, BoundField, FieldOrigin, FieldProblem, FieldProblemReason, FieldRole, FieldSource,
    NativeBarcode,
};
#[cfg(feature = "template-json")]
pub use request::{
    fill_json_job, fill_json_request, FilledTemplateJob, TemplateRequestError,
    MAX_TEMPLATE_OUTPUT_BYTES, MAX_TEMPLATE_REQUEST_BYTES,
};
pub(crate) use zpl::marker;

/// One input record. Identifiers such as order numbers retain their leading zeros.
pub type TemplateValues = BTreeMap<String, String>;

/// A native field using a variable, including human-readable barcode captions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateUse {
    /// One-based Studio design object number, or marker order for ZPL.
    pub object: usize,
    /// Studio field kind, for example `text`, `code128`, or `ean13-caption`.
    pub kind: String,
}

/// A named variable and all the native fields that use its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateField {
    pub name: String,
    pub uses: Vec<TemplateUse>,
}

/// A missing or invalid value for one occurrence in the printer template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateProblem {
    pub usage: TemplateUse,
    pub fields: Vec<String>,
    pub message: String,
}

impl fmt::Display for TemplateProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (object {}, {}): {}",
            self.fields.join(", "),
            self.usage.object,
            self.usage.kind,
            self.message
        )
    }
}

#[derive(Debug)]
enum Encoder {
    Zpl(zpl::Field),
    Native(native::Field),
}

#[derive(Debug)]
struct Slot {
    origin: FieldOrigin,
    range: Range<usize>,
    usage: TemplateUse,
    expr: Expression,
    encoder: Encoder,
}

impl Slot {
    fn encode(
        &self,
        values: &TemplateValues,
    ) -> Result<Vec<u8>, (FieldProblemReason, TemplateProblem)> {
        let missing: Vec<_> = self
            .expr
            .names
            .iter()
            .filter(|name| !values.contains_key(*name))
            .cloned()
            .collect();
        if !missing.is_empty() {
            return Err((
                FieldProblemReason::MissingValue,
                TemplateProblem {
                    usage: self.usage.clone(),
                    fields: missing,
                    message: "Missing required value".into(),
                },
            ));
        }
        let problem = |reason, message| {
            (
                reason,
                TemplateProblem {
                    usage: self.usage.clone(),
                    fields: self.expr.names.clone(),
                    message,
                },
            )
        };
        let value = self
            .expr
            .expand(values)
            .map_err(|e| problem(FieldProblemReason::ExpansionLimit, e))?;
        let encoded = match &self.encoder {
            Encoder::Zpl(field) => field.encode(&self.usage.kind, &value),
            Encoder::Native(field) => field.encode(&self.usage.kind, &value),
        };
        encoded.map_err(|e| {
            let reason =
                if value.is_empty() && !matches!(self.usage.kind.as_str(), "text" | "block") {
                    FieldProblemReason::EmptyBarcode
                } else {
                    FieldProblemReason::InvalidValue
                };
            problem(reason, e)
        })
    }
}

/// An immutable, reusable printer template. Parsing and field discovery happen once.
#[derive(Debug)]
pub struct PrintTemplate {
    start: usize,
    body: Vec<u8>,
    slots: Vec<Slot>,
    fields: Vec<TemplateField>,
    fixed_barcodes: Vec<NativeBarcode>,
}

enum FillError {
    Fields(Vec<TemplateProblem>),
    TooLarge,
}

enum FillMode {
    CollectProblems,
    #[cfg(feature = "template-json")]
    FailFast {
        max_bytes: usize,
    },
}

impl fmt::Display for FillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("Filled printer job exceeds the output limit"),
            Self::Fields(problems) => {
                for (i, problem) in problems.iter().enumerate() {
                    if i != 0 {
                        writeln!(f)?;
                    }
                    write!(f, "{problem}")?;
                }
                Ok(())
            }
        }
    }
}

impl PrintTemplate {
    /// Load ZPL field markers or a Studio `LABELIZE-TPL/1` directory.
    pub fn load(language: Language, bytes: &[u8]) -> Result<Self, LabelizeError> {
        let (start, slots) = match language {
            Language::Zpl => zpl::load(bytes),
            _ => native::load(language, bytes),
        }
        .map_err(LabelizeError::Parse)?;
        if slots.is_empty() {
            return Err(LabelizeError::Parse(
                "No variable fields in this template".into(),
            ));
        }
        let mut fields = Vec::new();
        let mut indices = BTreeMap::new();
        for slot in &slots {
            for name in &slot.expr.names {
                let index = *indices.entry(name.as_str()).or_insert_with(|| {
                    fields.push(TemplateField {
                        name: name.clone(),
                        uses: Vec::new(),
                    });
                    fields.len() - 1
                });
                fields[index].uses.push(slot.usage.clone());
            }
        }
        Ok(Self {
            start,
            body: bytes.to_vec(),
            slots,
            fields,
            fixed_barcodes: Vec::new(),
        })
    }

    /// Variables in first-use order. Repetitions in a single expression count as one use.
    pub fn fields(&self) -> &[TemplateField] {
        &self.fields
    }

    /// Report all invalid occurrences in printer order. Extra record keys are ignored.
    pub fn validate(&self, values: &TemplateValues) -> Vec<TemplateProblem> {
        self.slots
            .iter()
            .filter_map(|slot| slot.encode(values).err().map(|(_, p)| p))
            .collect()
    }

    /// Return a new native printer job for one record. All fields must validate.
    pub fn fill(&self, values: &TemplateValues) -> Result<Vec<u8>, LabelizeError> {
        self.fill_job(values, FillMode::CollectProblems)
            .map_err(|err| LabelizeError::Encode(err.to_string()))
    }

    fn fill_job(&self, values: &TemplateValues, mode: FillMode) -> Result<Vec<u8>, FillError> {
        let (limit, fail_fast) = match mode {
            FillMode::CollectProblems => (usize::MAX, false),
            #[cfg(feature = "template-json")]
            FillMode::FailFast { max_bytes } => (max_bytes, true),
        };
        self.encode_job(values, limit, fail_fast, |_, _| {})
    }

    fn encode_job(
        &self,
        values: &TemplateValues,
        limit: usize,
        fail_fast: bool,
        mut record: impl FnMut(usize, Result<Range<usize>, FieldProblemReason>),
    ) -> Result<Vec<u8>, FillError> {
        let body = &self.body[self.start..];
        let mut job = Vec::with_capacity(body.len().min(limit));
        let mut append = |chunk: &[u8]| {
            if chunk.len() > limit - job.len() {
                return Err(FillError::TooLarge);
            }
            let end = job.len() + chunk.len();
            if end > job.capacity() {
                // Geometric growth for many fields, bounded even on the final allocation.
                let next = job.capacity().saturating_mul(2).max(end).min(limit);
                job.reserve_exact(next - job.len());
            }
            job.extend_from_slice(chunk);
            Ok(end - chunk.len()..end)
        };
        let mut problems = Vec::new();
        let mut cursor = 0;
        for (index, slot) in self.slots.iter().enumerate() {
            match slot.encode(values) {
                Ok(data) if problems.is_empty() => {
                    append(&body[cursor..slot.range.start])?;
                    record(index, Ok(append(&data)?));
                }
                Ok(_) => {}
                Err((reason, problem)) => {
                    if fail_fast {
                        return Err(FillError::Fields(vec![problem]));
                    }
                    record(index, Err(reason));
                    problems.push(problem);
                }
            }
            cursor = slot.range.end;
        }
        if !problems.is_empty() {
            return Err(FillError::Fields(problems));
        }
        append(&body[cursor..])?;
        Ok(job)
    }
}

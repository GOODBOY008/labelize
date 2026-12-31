//! Machine-readable native validation. The human-readable detail is never
//! the source of a decision. The established writer still returns Encode.
use super::*;

/// How a native constraint affects representation. Only the caller knows
/// whether a field is fixed and can be included in verified artwork.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
#[non_exhaustive]
pub enum Disposition {
    Invalid,
    FixedArtwork,
    Failure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
#[non_exhaustive]
pub enum Unit {
    Modules,
    Dots,
    DotsPerMm,
    Degrees,
    Columns,
    Level,
    Bytes,
    Magnification,
    DeviceUnits,
}

/// Structured failure of encoding, measurement or field construction.
/// `minimum` and `maximum` are inclusive. Some devices only support a
/// subset inside those bounds. Use the target for the final decision.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Encode error: {detail}")]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct DeviceIssue {
    pub code: &'static str,
    pub disposition: Disposition,
    pub language: Option<Language>,
    pub symbology: Option<&'static str>,
    pub actual: Option<i64>,
    pub minimum: Option<i64>,
    pub maximum: Option<i64>,
    pub unit: Option<Unit>,
    /// Diagnostic fallback. May change independently of the stable code.
    pub detail: String,
}

pub type DeviceResult<T> = std::result::Result<T, DeviceIssue>;

impl DeviceIssue {
    pub(super) fn invalid(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            disposition: Disposition::Invalid,
            language: None,
            symbology: None,
            actual: None,
            minimum: None,
            maximum: None,
            unit: None,
        }
    }

    pub(super) fn fixed(mut self) -> Self {
        self.disposition = Disposition::FixedArtwork;
        self
    }

    pub(super) fn failure(mut self) -> Self {
        self.disposition = Disposition::Failure;
        self
    }

    pub(super) fn symbol(mut self, symbol: Barcode) -> Self {
        self.symbology = Some(symbol.name());
        self
    }

    /// Supply the destination when encoding or measuring separately.
    pub fn at(mut self, target: Target) -> Self {
        self.language = Some(target.language);
        self
    }

    pub(super) fn value(
        mut self,
        unit: Unit,
        value: impl Into<i64>,
        minimum: Option<i64>,
        maximum: Option<i64>,
    ) -> Self {
        self.unit = Some(unit);
        self.actual = Some(value.into());
        self.minimum = minimum;
        self.maximum = maximum;
        self
    }

    /// The *same* fixed field can be tried as verified artwork. Never
    /// flatten a variable or a failed write on the strength of this flag.
    pub fn permits_fixed_artwork(&self) -> bool {
        self.disposition == Disposition::FixedArtwork
    }

    pub(super) fn wrapping(code: &'static str, original: LabelizeError) -> Self {
        let detail = match original {
            LabelizeError::Encode(s) => s,
            other => other.to_string(),
        };
        Self::invalid(code, detail)
    }
}

impl From<DeviceIssue> for LabelizeError {
    fn from(issue: DeviceIssue) -> Self {
        error(issue.detail)
    }
}

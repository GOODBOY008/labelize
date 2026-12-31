//! Symbol geometry shared by the encoder, planner and composition review.
//! Policy is in the symbol's original orientation. Results are in paper space.

/// All arrays are ordered left, top, right, bottom. A non-zero design
/// reservation need not be part of the encoder image or a required check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct MarginPolicy {
    pub symbology: &'static str,
    pub design_modules: [u16; 4],
    /// Transparent padding in the original encoder image. An encoded
    /// native field's trimmed module bitmap excludes this border.
    pub encoder_modules: [u16; 4],
    /// Only these margins are examined in a bound native command.
    pub inspection_modules: Option<[u16; 4]>,
    pub unchecked_reason: Option<UncheckedMargin>,
}

const fn inspect(symbology: &'static str, margins: [u16; 4]) -> MarginPolicy {
    MarginPolicy {
        symbology,
        design_modules: margins,
        encoder_modules: [0; 4],
        inspection_modules: Some(margins),
        unchecked_reason: None,
    }
}

const fn linear(symbology: &'static str, left: u16, right: u16) -> MarginPolicy {
    inspect(symbology, [left, 0, right, 0])
}

pub(crate) const CODE128_QUIET: u16 = 10;
pub(crate) const CODE128: MarginPolicy = linear("code128", CODE128_QUIET, CODE128_QUIET);
pub(crate) const CODE39: MarginPolicy = linear("code39", 10, 10);
pub(crate) const ITF: MarginPolicy = linear("itf", 10, 10);
pub(crate) const LINEAR: MarginPolicy = linear("linear", 10, 10);
pub(crate) const EAN13: MarginPolicy = linear("ean13", 11, 7);
pub(crate) const EAN8: MarginPolicy = linear("ean8", 7, 7);
pub(crate) const UPCA: MarginPolicy = linear("upca", 9, 9);
pub(crate) const UPCE: MarginPolicy = linear("upce", 9, 7);
pub(crate) const PDF417: MarginPolicy = inspect("pdf417", [2; 4]);
pub(crate) const MICRO_PDF417: MarginPolicy = inspect("micro_pdf417", [2; 4]);
pub(crate) const DATAMATRIX: MarginPolicy = inspect("datamatrix", [1; 4]);
pub(crate) const QR: MarginPolicy = MarginPolicy {
    encoder_modules: [4; 4],
    ..inspect("qr", [4; 4])
};
pub(crate) const AZTEC: MarginPolicy = MarginPolicy {
    inspection_modules: None,
    unchecked_reason: Some(UncheckedMargin::NotRequired),
    ..inspect("aztec", [2; 4])
};
pub(crate) const fn unsupported(symbology: &'static str) -> MarginPolicy {
    MarginPolicy {
        inspection_modules: None,
        unchecked_reason: Some(UncheckedMargin::Unsupported),
        ..inspect(symbology, [0; 4])
    }
}

/// Why a native symbol has no additional quiet-zone probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub enum UncheckedMargin {
    #[cfg_attr(feature = "serde", serde(rename = "quiet.not_required"))]
    NotRequired,
    #[cfg_attr(feature = "serde", serde(rename = "quiet.unsupported"))]
    Unsupported,
}

impl UncheckedMargin {
    pub(crate) fn inspection(self) -> MarginInspection {
        match self {
            Self::NotRequired => {
                MarginInspection::unavailable(MarginStatus::NotRequired, "quiet.not_required")
            }
            Self::Unsupported => {
                MarginInspection::unavailable(MarginStatus::Unsupported, "quiet.unsupported")
            }
        }
    }
}

/// Outcome for the margin only. It never changes the body count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
#[non_exhaustive]
pub enum MarginStatus {
    NotRequired,
    Unsupported,
    Checked,
    Intruded,
    Clipped,
    Failed,
}

/// Inspection of a particular physical occurrence, after page transforms.
/// A custom artwork mask may explicitly request more space than the native
/// policy. Only the paper-space dots actually available are reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct MarginInspection {
    pub status: MarginStatus,
    pub reason: Option<&'static str>,
    /// Left, top, right, bottom in paper dots. Zero on an unchecked axis.
    /// Absence means the margin could not or need not be checked.
    pub widths_dots: Option<[i64; 4]>,
    /// Can accompany an intrusion on the remaining part of a margin.
    pub clipped: bool,
}

impl MarginInspection {
    pub(crate) fn unavailable(status: MarginStatus, reason: &'static str) -> Self {
        Self {
            status,
            reason: Some(reason),
            widths_dots: None,
            clipped: false,
        }
    }

    pub(crate) fn measure(body: [i64; 4], zone: [i64; 4], sheet: [i64; 4]) -> Self {
        let [l, t, r, b] = body;
        if l >= sheet[2] || r <= sheet[0] || t >= sheet[3] || b <= sheet[1] {
            return Self::unavailable(MarginStatus::Failed, "quiet.body_missing");
        }
        let widths = [
            (l - zone[0].max(sheet[0])).max(0),
            (t - zone[1].max(sheet[1])).max(0),
            (zone[2].min(sheet[2]) - r).max(0),
            (zone[3].min(sheet[3]) - b).max(0),
        ];
        let clipped = widths != [l - zone[0], t - zone[1], zone[2] - r, zone[3] - b]
            || body[0] < sheet[0]
            || body[1] < sheet[1]
            || body[2] > sheet[2]
            || body[3] > sheet[3];
        Self {
            status: if clipped {
                MarginStatus::Clipped
            } else {
                MarginStatus::Checked
            },
            reason: clipped.then_some("quiet.clipped"),
            widths_dots: Some(widths),
            clipped,
        }
    }

    pub(crate) fn intruded(mut self) -> Self {
        self.status = MarginStatus::Intruded;
        self.reason = Some("barcode.quiet_zone_intrusion");
        self
    }
}

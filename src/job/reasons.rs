//! Presentation data, deliberately separate from the legacy report schemas.
use super::*;

/// Why a printer-dependent media request is approximated. Lengths are in
/// unscaled printer dots. A missing parameter was absent or not interpreted.
/// The original diagnostic still supplies its code, severity and byte range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(tag = "code"))]
#[non_exhaustive]
pub enum MediaReason {
    #[cfg_attr(feature = "serde", serde(rename = "media.continuous"))]
    Continuous { feed_dots: u16 },
    #[cfg_attr(feature = "serde", serde(rename = "media.black_mark"))]
    BlackMark {
        mark_dots: Option<u16>,
        offset_dots: Option<i32>,
    },
    #[cfg_attr(feature = "serde", serde(rename = "media.offset"))]
    Offset { offset_dots: i32 },
    #[cfg_attr(feature = "serde", serde(rename = "media.extension"))]
    VariableLength,
    #[cfg_attr(feature = "serde", serde(rename = "media.calibration"))]
    Calibration,
}

impl MediaReason {
    /// English fallback for existing consumers. Never parse this string to
    /// determine which mode was selected.
    fn message(self) -> &'static str {
        match self {
            Self::Continuous { .. } => "EPL continuous media uses the configured height.",
            Self::BlackMark {
                mark_dots: Some(_), ..
            } => "EPL black mark sensing and offset are not simulated.",
            Self::BlackMark {
                mark_dots: None, ..
            } => "ZPL ^MNM mark sensing and offset are not simulated.",
            Self::Offset { .. } => "EPL media offset is not simulated.",
            Self::VariableLength => "ZPL ^MNV automatic page extension is not simulated.",
            Self::Calibration => "ZPL ^MNA automatic media calibration is not simulated.",
        }
    }
}

impl Trace {
    /// Both languages select one active tracking mode at print time.
    pub(crate) fn approximate_media(
        &mut self,
        index: usize,
        bytes: Option<Range<usize>>,
        reason: MediaReason,
    ) {
        if self.enabled {
            let page = self.page(index);
            page.media_reason = Some((page.diagnostics.len(), reason));
            self.warn(index, "media.approximate", bytes, reason.message());
        }
    }
}

impl PreparedPage {
    /// Structured localization arguments for the diagnostic at this
    /// zero-based index in [Self::diagnostics]. Unknown diagnostics return
    /// None. This optional detail does not change any warning count.
    pub fn media_reason(&self, index: usize) -> Option<MediaReason> {
        self.media_reason
            .filter(|(i, _)| *i == index)
            .map(|(_, r)| r)
    }
}

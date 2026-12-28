//! Character decoding for declared printer text fields. Opaque payloads
//! are consumed separately by the individual language's byte cursor.
mod dos;
pub(super) use dos::CP850;
use std::borrow::Cow;

use encoding_rs::{GB18030, GBK};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum TextEncoding {
    #[default]
    Unspecified,
    Utf8,
    Gbk,
    Gb18030,
    Dos {
        high: &'static [char; 128],
        arabic_percent: bool,
    },
    /// Replacements in national seven-bit alphabets, in NATIONAL_KEYS order.
    National(&'static str),
    Latin1,
    Page(&'static encoding_rs::Encoding),
}

const NATIONAL_KEYS: &str = "#$@[\\]^`{|}~";

impl TextEncoding {
    /// National substitutions are display operations. Decode quoted
    /// escapes and hard breaks first, since 5C, 5B and 5D may all change.
    pub(super) fn display(self, text: String) -> String {
        let Self::National(row) = self else {
            return text;
        };
        debug_assert_eq!(row.chars().count(), NATIONAL_KEYS.len());
        text.chars()
            .map(|c| {
                NATIONAL_KEYS
                    .find(c)
                    .and_then(|i| row.chars().nth(i))
                    .unwrap_or(c)
            })
            .collect()
    }

    /// ISO 646 variants common to seven-bit text commands, in printer order.
    pub(super) fn national(index: usize) -> Self {
        match index {
            1 => Self::National("£$@[\\]^`{|}‾"),
            2 => Self::National("#$§ÄÖÜ^`äöüß"),
            3 => Self::National("£$à°ç§^µéùè¨"),
            4 => Self::National("#$@ÆØÅ^`æøå~"),
            5 => Self::National("£$§°çé^ùàòèì"),
            6 => Self::National("£$§¡Ñ¿^`°ñç~"),
            7 => Self::National("#¤ÉÄÖÅÜéäöåü"),
            8 => Self::National("ù$àéçêîôäöüû"),
            _ => Self::Unspecified,
        }
    }

    pub(super) fn decode(self, bytes: &[u8]) -> Result<Cow<'_, str>, &'static str> {
        let (encoding, error) = match self {
            Self::Unspecified | Self::National(_) => return Ok(String::from_utf8_lossy(bytes)),
            Self::Utf8 => {
                return std::str::from_utf8(bytes)
                    .map(Cow::Borrowed)
                    .map_err(|_| "invalid UTF-8 text")
            }
            Self::Latin1 | Self::Dos { .. } => {
                if bytes.is_ascii()
                    && !matches!(
                        self,
                        Self::Dos {
                            arabic_percent: true,
                            ..
                        }
                    )
                {
                    return Ok(String::from_utf8_lossy(bytes));
                }
                return Ok(Cow::Owned(
                    bytes
                        .iter()
                        .map(|&b| match (self, b) {
                            (Self::Dos { high, .. }, 128..=255) => high[usize::from(b - 128)],
                            (
                                Self::Dos {
                                    arabic_percent: true,
                                    ..
                                },
                                b'%',
                            ) => '٪',
                            _ => char::from(b),
                        })
                        .collect(),
                ));
            }
            Self::Page(page) => {
                return page
                    .decode_without_bom_handling_and_without_replacement(bytes)
                    .ok_or("invalid byte sequence for the selected code page")
            }
            Self::Gbk => (GBK, "invalid GBK (CODEPAGE 936) text"),
            Self::Gb18030 => (GB18030, "invalid GB18030 text"),
        };

        // encoding_rs shares the WHATWG decoder for both encodings. Restrict
        // four-byte characters to GB18030 and the standalone 0x80 to CP936.
        let mut remaining = bytes;
        while !remaining.is_empty() {
            remaining = &remaining[self.gb_char_len(remaining).ok_or(error)?..];
        }
        encoding
            .decode_without_bom_handling_and_without_replacement(bytes)
            .ok_or(error)
    }

    pub(super) fn gb_char_len(self, bytes: &[u8]) -> Option<usize> {
        match bytes {
            [0x00..=0x7f, ..] => Some(1),
            [0x80, ..] if self == Self::Gbk => Some(1),
            [0x81..=0xfe, 0x40..=0x7e | 0x80..=0xfe, ..] => Some(2),
            [0x81..=0xfe, b'0'..=b'9', 0x81..=0xfe, b'0'..=b'9', ..] if self == Self::Gb18030 => {
                Some(4)
            }
            _ => None,
        }
    }
}

use crate::parsers::text_encoding::CP850;

/// The policy is distinct from the printer's numeric code page. A field
/// with an explicit ^CI0 still has code page zero but never probes UTF-8.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextDecoding {
    #[default]
    Printer,
    PreferUtf8,
}

/// Decode the resolved *display* bytes once. Keep CP850 as one character
/// per byte until field controls and any custom character map are applied.
/// An ASCII-looking byte inside a multibyte character is never an escape.
pub(super) fn field_input<'a>(
    text: &'a str,
    raw: Option<&'a [u8]>,
    charset: i32,
) -> std::borrow::Cow<'a, str> {
    use std::borrow::Cow;
    let Some(raw) = raw else {
        return Cow::Borrowed(text);
    };
    let encoding = match charset {
        0..=13 => {
            if raw.is_ascii() && raw == text.as_bytes() {
                return Cow::Borrowed(text);
            }
            return Cow::Owned(raw.iter().copied().map(char::from).collect());
        }
        15 => encoding_rs::SHIFT_JIS,
        17 | 29 => encoding_rs::UTF_16BE,
        27 => encoding_rs::WINDOWS_1252,
        28 => encoding_rs::UTF_8,
        30 => encoding_rs::UTF_16LE,
        31 => encoding_rs::WINDOWS_1250,
        33 => encoding_rs::WINDOWS_1251,
        34 => encoding_rs::WINDOWS_1253,
        35 => encoding_rs::WINDOWS_1254,
        36 => encoding_rs::WINDOWS_1255,
        _ => return Cow::Borrowed(text),
    };
    encoding.decode_with_bom_removal(raw).0
}

/// Translate an octet-preserving string for single-byte printer fonts.
/// Wide input has already been decoded by the time controls are applied.
pub fn to_unicode_text(text: &str, charset: i32) -> Result<String, String> {
    match charset {
        0..=13 => {
            let converted: String = text
                .chars()
                .map(|c| match c as usize {
                    n @ 128..=255 => CP850[n - 128],
                    _ => c,
                })
                .collect();
            if charset < 13 {
                Ok(apply_charset_substitutions(&converted, charset as usize))
            } else {
                Ok(converted)
            }
        }
        _ => Ok(text.to_owned()),
    }
}

static CHARACTER_SETS_013: [[&str; 11]; 14] = [
    ["#", "0", "@", "[", "\u{00A2}", "]", "^", "`", "{", "|", "}"],
    [
        "#", "0", "@", "\u{2153}", "\u{00A2}", "\u{2154}", "^", "`", "\u{00BC}", "\u{00BD}",
        "\u{00BE}",
    ],
    [
        "\u{00A3}", "0", "@", "[", "\u{00A2}", "]", "^", "`", "{", "|", "}",
    ],
    [
        "\u{0192}", "0", "\u{00A7}", "[", "IJ", "]", "^", "`", "{", "ij", "}",
    ],
    [
        "#", "0", "@", "\u{00C6}", "\u{00D8}", "\u{00C5}", "^", "`", "\u{00E6}", "\u{00F8}",
        "\u{00E5}",
    ],
    [
        "\u{00DC}", "0", "\u{00C9}", "\u{00C4}", "\u{00D6}", "\u{00C5}", "\u{00DC}", "\u{00E9}",
        "\u{00E4}", "\u{00F6}", "\u{00E5}",
    ],
    [
        "#", "0", "\u{00A7}", "\u{00C4}", "\u{00D6}", "\u{00DC}", "^", "`", "\u{00E4}", "\u{00F6}",
        "\u{00FC}",
    ],
    [
        "\u{00A3}", "0", "\u{00E0}", "[", "\u{00E7}", "]", "^", "`", "\u{00E9}", "|", "\u{00F9}",
    ],
    [
        "#", "0", "\u{00E0}", "\u{00E2}", "\u{00E7}", "\u{00EA}", "\u{00EE}", "\u{00F4}",
        "\u{00E9}", "\u{00F9}", "\u{00E8}",
    ],
    [
        "\u{00A3}", "0", "\u{00A7}", "[", "\u{00E7}", "\u{00E9}", "^", "\u{00F9}", "\u{00E0}",
        "\u{00F2}", "\u{00E8}",
    ],
    [
        "#", "0", "\u{00A7}", "\u{00A1}", "\u{00D1}", "\u{00BF}", "^", "`", "{", "\u{00F1}",
        "\u{00E7}",
    ],
    [
        "\u{00A3}", "0", "\u{00C9}", "\u{00C4}", "\u{00D6}", "\u{00DC}", "^", "\u{00E4}",
        "\u{00EB}", "\u{00EF}", "\u{00F6}",
    ],
    ["#", "0", "@", "[", "\u{00A5}", "]", "^", "`", "{", "|", "}"],
    ["#", "0", "@", "[", "\\", "]", "^", "`", "{", "|", "}"],
];

fn apply_charset_substitutions(text: &str, charset: usize) -> String {
    let search = &CHARACTER_SETS_013[13];
    let replace = &CHARACTER_SETS_013[charset];
    let mut result = text.to_string();
    for (i, s) in search.iter().enumerate() {
        result = result.replace(s, replace[i]);
    }
    result
}

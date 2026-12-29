//! EPL fixed pitch matrices. The body is scaled independently along
//! each axis. Character advance includes the inter-character space.
static EPL_FONT_SIZES: &[(i32, i32, i32)] = &[
    // (font_num, width, height)
    (1, 8, 12),
    (2, 10, 16),
    (3, 12, 20),
    (4, 14, 24),
    (5, 32, 48),
];

pub fn epl_font_size(font_num: i32) -> (i32, i32) {
    for &(n, w, h) in EPL_FONT_SIZES {
        if n == font_num {
            return (w, h);
        }
    }
    (8, 12) // default to font 1
}

/// Body width, cell height and character advance in printer dots. Use
/// the published characters per inch to include the separator columns.
pub(crate) fn text_cell(id: i32, dpmm: i32) -> (i32, i32, i32) {
    if dpmm >= 12 {
        let (w, h) = match id {
            2 => (16, 28),
            3 => (20, 36),
            4 => (24, 44),
            5 => (48, 80),
            6 | 7 => (14, 19),
            8 | 9 => (36, 36),
            _ => (12, 20),
        };
        return (w, h, w);
    }
    match id {
        6 | 7 => (14, 19, 14),
        8 | 9 => (24, 24, 24),
        _ => {
            let (w, h) = epl_font_size(id);
            (w, h, w + if id == 5 { 4 } else { 2 })
        }
    }
}

use crate::parsers::text_encoding::TextEncoding;

#[derive(Clone, Copy, Default)]
pub(super) struct TextSettings {
    pub(super) encoding: TextEncoding,
    pub(super) asian_spacing: i32,
    pub(super) marked_zero: bool,
}

impl TextSettings {
    // I selects the character set. Its third parameter controls the
    // keyboard unit, independently of the encoding of the print data.
    pub(super) fn select(&mut self, parameters: &str) {
        let mut args = parameters.split(',').map(str::trim);
        self.encoding = match (args.next(), args.next()) {
            (Some("7"), Some(page)) => TextEncoding::national(page.parse().unwrap_or(0)),
            (Some("8"), Some(page)) => match page.as_bytes() {
                [letter @ b'A'..=b'F'] => TextEncoding::Page(
                    [
                        encoding_rs::WINDOWS_1252,
                        encoding_rs::WINDOWS_1250,
                        encoding_rs::WINDOWS_1251,
                        encoding_rs::WINDOWS_1253,
                        encoding_rs::WINDOWS_1254,
                        encoding_rs::WINDOWS_1255,
                    ][usize::from(letter - b'A')],
                ),
                _ => page
                    .parse::<usize>()
                    .ok()
                    .and_then(|idx| {
                        [
                            437, 850, 852, 860, 863, 865, 857, 861, 862, 855, 866, 737, 851, 869,
                        ]
                        .get(idx)
                        .copied()
                    })
                    .map_or(TextEncoding::Unspecified, TextEncoding::dos),
            },
            _ => TextEncoding::Unspecified,
        };
    }
}

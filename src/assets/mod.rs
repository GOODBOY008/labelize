use std::io::Read;
use std::sync::LazyLock;

/// Static Roboto Flex 3.200 subset (SIL OFL 1.1) for calibrated Latin ink.
pub static FONT_ZERO_LATIN: &[u8] = include_bytes!("fonts/RobotoFlexFont0.ttf");
/// Font 0 spacing and remaining glyphs: Roboto Condensed Bold 3.008 with the calibrated
/// character map and vertical metrics from tools/fonts/subset_roboto.py.
/// Apache-2.0; see licenses/Roboto-Condensed-Apache2.txt.
pub static FONT_ZERO_SUBSTITUTE: &[u8] = include_bytes!("fonts/RobotoCondensedBoldFont0.ttf");
pub static FONT_DEJAVU_SANS_MONO: &[u8] = include_bytes!("fonts/DejaVuSansMono.ttf");
pub static FONT_DEJAVU_SANS_MONO_BOLD: &[u8] = include_bytes!("fonts/DejaVuSansMonoBold.ttf");
/// Tsukurimashou OCR-B digit subset for human-readable EAN and UPC captions.
pub(crate) static FONT_OCR_B_DIGITS: LazyLock<std::sync::Arc<[u8]>> =
    LazyLock::new(|| std::sync::Arc::from(&include_bytes!("fonts/OcrBDigits.ttf")[..]));
pub static FONT_ZPL_GS: &[u8] = include_bytes!("fonts/ZplGSCustom.ttf");

/// Dual-width outlines for East Asian bitmap cells. Only inflate the subset
/// when a field selects it. Native and WASM consumers use the same bytes.
pub(crate) static FONT_EAST_ASIAN_BITMAP: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let compressed = include_bytes!("fonts/EastAsianBitmap.otf.zlib");
    let mut font = Vec::new();
    flate2::read::ZlibDecoder::new(&compressed[..])
        .read_to_end(&mut font)
        .expect("invalid embedded East Asian bitmap font");
    font
});

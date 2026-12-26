use image::{Rgba, RgbaImage};

use super::pdf417_encoding::build_with_compaction;
use crate::elements::barcode_pdf417::BarcodePdf417;

/// Resolve the effective row height for PDF417 rendering.
pub(crate) fn resolve_row_height(row_height: i32, total_height: i32, rows: usize) -> u32 {
    if row_height > 0 {
        row_height as u32
    } else {
        (total_height.max(1) as u32 / rows.max(1) as u32).max(1)
    }
}

/// Generate a PDF417 image (ISO/IEC 15438) at one dot per horizontal module.
pub fn encode(
    content: &str,
    row_height: i32,
    security_level: i32,
    column_count: i32,
    row_count: i32,
    truncated: bool,
    by_height: i32,
) -> Result<RgbaImage, String> {
    encode_bytes(
        content.as_bytes(),
        &BarcodePdf417 {
            orientation: Default::default(),
            row_height,
            by_height,
            module_width: 1,
            security: security_level,
            columns: column_count,
            rows: row_count,
            truncate: truncated,
            binary_compaction: false,
        },
    )
}

/// Encode original payload bytes and expand the modules only after checking
/// both final dimensions. Orientation is handled by the shared field layout.
pub fn encode_bytes(data: &[u8], config: &BarcodePdf417) -> Result<RgbaImage, String> {
    let symbol = build_with_compaction(
        data,
        config.security,
        config.columns,
        config.rows,
        config.truncate,
        config.binary_compaction,
    )?;
    let row_h = resolve_row_height(config.row_height, config.by_height, symbol.rows.len());
    let module = config.module_width.max(1) as u32;
    let width = (symbol.rows[0].len() as u32).saturating_mul(module);
    let height = (symbol.rows.len() as u32).saturating_mul(row_h);
    let mut image = super::checked_image(width, height)?;
    let black = Rgba([0, 0, 0, 255]);
    for (y, modules) in symbol.rows.iter().enumerate() {
        let top = y as u32 * row_h;
        for (x, &on) in modules.iter().enumerate() {
            if on {
                let left = x as u32 * module;
                for dy in 0..row_h {
                    for dx in 0..module {
                        image.put_pixel(left + dx, top + dy, black);
                    }
                }
            }
        }
    }
    Ok(image)
}

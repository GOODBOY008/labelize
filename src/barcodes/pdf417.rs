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

/// Physical extent before rotation, using the same compaction and row
/// sizing as the encoder. This does not allocate a bitmap.
pub(crate) fn size(data: &[u8], config: &BarcodePdf417) -> Result<(i32, i32), String> {
    let (columns, rows) =
        super::pdf417_encoding::dimensions(data, config).map_err(|e| e.to_string())?;
    // 17 modules each for start, left indicator and each data column.
    // The truncated stop is one dot in place of a right indicator and stop.
    let modules = 17 * (columns + 2) + if config.truncate { 1 } else { 35 };
    let row = resolve_row_height(config.row_height, config.by_height, rows as usize) as i32;
    Ok((
        modules.saturating_mul(config.module_width.max(1)),
        rows.saturating_mul(row),
    ))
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

pub mod aztec;
pub mod bit_matrix;
pub mod code128;
pub mod code39;
pub mod datamatrix;
mod datamatrix_field;
pub mod datamatrix_legacy;
pub mod ean13;
pub mod ean8;
pub mod maxicode;
pub mod pdf417;
pub mod pdf417_encoding;
mod qr_mask;
mod qr_segments;
pub mod qrcode;
pub mod twooffive;
pub mod upca;
pub mod upce;

pub use bit_matrix::BitMatrix;

mod codablock;
pub(crate) mod linear;
pub(crate) mod symbols;

mod code49;

mod gs1_composite;

mod tlc39;

mod composite_field;

pub(crate) mod check_text;

use image::{Rgba, RgbaImage};

fn check_dimensions(width: u64, height: u64) -> Result<(), String> {
    if width == 0
        || height == 0
        || width > 32000
        || height > 32000
        || width * height > 16 * 1024 * 1024
    {
        return Err(format!(
            "Barcode dimensions {width} x {height} exceed the supported image size"
        ));
    }
    Ok(())
}

pub(crate) fn checked_image(width: u32, height: u32) -> Result<RgbaImage, String> {
    check_dimensions(width.into(), height.into())?;
    Ok(RgbaImage::new(width, height))
}

/// Extend only inked modules, preserving the encoded spaces in each long bar group.
fn retail_bars(
    pattern: &BitMatrix,
    height: i32,
    bar_width: i32,
    guard_height: u8,
    extends: impl Fn(usize) -> bool,
) -> Result<RgbaImage, String> {
    let module = bar_width.max(1) as u32;
    let width = pattern.width() as u64 * u64::from(module);
    let data_height = height.max(1) as u32;
    let total_height = data_height + u32::from(guard_height);
    check_dimensions(width, total_height.into())?;
    let mut image = RgbaImage::new(width as u32, total_height);
    for m in 0..pattern.width() {
        if !pattern.get(m, 0) {
            continue;
        }
        let left = m as u32 * module;
        let bottom = if extends(m) {
            total_height
        } else {
            data_height
        };
        for y in 0..bottom {
            for x in left..left + module {
                image.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
    }
    Ok(image)
}

/// Bound the run lengths before doing width arithmetic, including on 32-bit targets.
pub(crate) fn linear_widths(module: i32, ratio: f64) -> Result<(usize, usize), String> {
    let narrow = module.max(1) as u32;
    let wide = (f64::from(narrow) * ratio).round().max(2.0) as u32;
    if !ratio.is_finite() || narrow > 32000 || wide > 32000 {
        return Err("Barcode module width out of range".into());
    }
    Ok((narrow as usize, wide as usize))
}

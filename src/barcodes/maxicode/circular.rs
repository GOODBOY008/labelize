//! Circular module appearance used by the existing low-level encoder and fields
//! whose producer has not selected hexagonal plotting.
use super::{module_is_dark, SymbolGeometry, BITNR};
use image::{Rgba, RgbaImage};

const BULLSEYE_RINGS: [(u32, u32); 3] = [(4, 9), (14, 19), (24, 29)];

/// Calibrated module centers shared by pixel and vector consumers.
fn module_positions(codewords: &[u8; 144], geometry: &SymbolGeometry) -> Vec<(u32, u32)> {
    let col_pitch = geometry.width as f32 / 30.0;
    let row_pitch = geometry.height as f32 / 33.0;
    let mut centers = Vec::new();
    for (row_idx, bitnr_row) in BITNR.iter().enumerate() {
        let x_half_off = if row_idx % 2 == 1 {
            col_pitch / 2.0
        } else {
            0.0
        };
        for (col_idx, &bit_nr) in bitnr_row.iter().enumerate() {
            if module_is_dark(codewords, bit_nr) {
                let px = (col_idx as f32 * col_pitch + x_half_off + col_pitch / 2.0).round() as u32;
                let py = (row_idx as f32 * row_pitch + row_pitch / 2.0).round() as u32;
                centers.push((px, py));
            }
        }
    }
    centers
}

pub(super) fn rasterize(geometry: &SymbolGeometry, codewords: &[u8; 144]) -> RgbaImage {
    let scale = geometry.width as f32 / 200.0;
    let mut img = RgbaImage::new(geometry.width, geometry.height);
    let black = Rgba([0, 0, 0, 255]);
    for (inner, outer) in BULLSEYE_RINGS {
        draw_ring(
            &mut img,
            geometry.width / 2,
            geometry.height / 2,
            inner as f32 * scale,
            outer as f32 * scale,
            black,
        );
    }
    for (x, y) in module_positions(codewords, geometry) {
        draw_ring(&mut img, x, y, 0.0, 3.0 * scale, black);
    }
    img
}

fn draw_ring(img: &mut RgbaImage, cx: u32, cy: u32, inner_r: f32, outer_r: f32, color: Rgba<u8>) {
    let r2_outer = outer_r * outer_r;
    let r2_inner = inner_r * inner_r;
    let d = outer_r.ceil() as i32;
    for dy in -d..=d {
        for dx in -d..=d {
            let dist2 = (dx * dx + dy * dy) as f32;
            if dist2 >= r2_inner && dist2 <= r2_outer {
                let px = cx as i32 + dx;
                let py = cy as i32 + dy;
                if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height() {
                    img.put_pixel(px as u32, py as u32, color);
                }
            }
        }
    }
}

#[cfg(feature = "vector")]
pub(super) fn paths(
    geometry: &SymbolGeometry,
    codewords: &[u8; 144],
) -> Vec<(tiny_skia::Path, tiny_skia::FillRule)> {
    use tiny_skia::{FillRule, PathBuilder};
    let scale = geometry.width as f32 / 200.0;
    let mut modules = PathBuilder::new();
    for (x, y) in module_positions(codewords, geometry) {
        modules.push_circle(x as f32 + 0.5, y as f32 + 0.5, 3.0 * scale);
    }
    let mut paths = vec![(
        modules.finish().expect("fixed orientation marks"),
        FillRule::Winding,
    )];
    let cx = (geometry.width / 2) as f32 + 0.5;
    let cy = (geometry.height / 2) as f32 + 0.5;
    for (inner, outer) in BULLSEYE_RINGS {
        let mut ring = PathBuilder::new();
        ring.push_circle(cx, cy, outer as f32 * scale);
        ring.push_circle(cx, cy, inner as f32 * scale);
        paths.push((ring.finish().expect("finder ring"), FillRule::EvenOdd));
    }
    paths
}

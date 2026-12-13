use image::GrayImage;
use labelize::{render_png, Language, RenderOptions};

/// A one-dot neighborhood allows different choices of rasterized edge pixels.
fn has_ink_near(image: &GrayImage, x: u32, y: u32) -> bool {
    (y - 1..=y + 1).any(|row| (x - 1..=x + 1).any(|col| image.get_pixel(col, row)[0] < 128))
}

#[test]
fn circle_and_ellipses_follow_their_declared_bounds() {
    // TSC TSPL/TSPL2 Programming Manual v3.0, printed pp. 72–73. The example
    // frames show the intended bounds. Leave the frames out of these labels
    // so their lines cannot supply ink for a missing or misplaced curve.
    for (command, width, height) in [
        ("CIRCLE 13,11,40,3", 40, 40),
        ("ELLIPSE 13,11,80,30,3", 80, 30),
        ("ELLIPSE 13,11,30,80,3", 30, 80),
    ] {
        let source = format!("SIZE 112 dot,104 dot\nDIRECTION 1\nCLS\n{command}\nPRINT 1\n");
        for (dpmm, antialias) in [(8, false), (12, false), (8, true), (12, true)] {
            let options = RenderOptions {
                language: Some(Language::Tspl),
                dpmm,
                antialias,
                ..Default::default()
            };
            let png = render_png(source.as_bytes(), options).unwrap();
            let image = image::load_from_memory(&png.bytes).unwrap().to_luma8();
            assert_eq!(image.dimensions(), (112, 104));

            assert_eq!(
                image.iter().any(|&value| !matches!(value, 0 | 255)),
                antialias,
                "{command} at {dpmm} dpmm"
            );

            let (left, top) = (13, 11);
            let (right, bottom) = (left + width, top + height);
            let (rx, ry) = (width / 2, height / 2);
            let (cx, cy) = (left + rx, top + ry);
            // Four tangent points plus four points on the arcs. The latter
            // follow (4/5)^2 + (3/5)^2 = 1 on the normalized ellipse.
            for (x, y) in [
                (left, cy),
                (right, cy),
                (cx, top),
                (cx, bottom),
                (cx - 4 * rx / 5, cy - 3 * ry / 5),
                (cx + 4 * rx / 5, cy - 3 * ry / 5),
                (cx - 4 * rx / 5, cy + 3 * ry / 5),
                (cx + 4 * rx / 5, cy + 3 * ry / 5),
            ] {
                assert!(
                    has_ink_near(&image, x, y),
                    "{command} at {dpmm} dpmm: missing arc near ({x}, {y})"
                );
            }

            for (x, y, pixel) in image.enumerate_pixels() {
                let outside = x + 1 < left || x > right + 1 || y + 1 < top || y > bottom + 1;
                let dx = x.abs_diff(cx);
                let dy = y.abs_diff(cy);
                let center = dx <= rx / 3 && dy <= ry / 3;
                let corner = dx >= 4 * rx / 5 && dy >= 4 * ry / 5;
                if outside || center || corner {
                    assert_eq!(
                        pixel[0], 255,
                        "{command} at {dpmm} dpmm: unexpected ink at ({x}, {y})"
                    );
                }
            }
        }
    }
}

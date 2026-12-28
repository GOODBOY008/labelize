//! Check retail barcode modules and isolated captions independently of page-level limits.
use image::{imageops::crop_imm, GrayImage};
use labelize::{render_png_with_output, OutputMode, OutputOptions, RenderOptions};

fn render(source: &[u8], mode: OutputMode) -> GrayImage {
    let output = render_png_with_output(
        source,
        RenderOptions {
            width_mm: Some(101.625),
            height_mm: Some(203.25),
            dpmm: 8,
            ..Default::default()
        },
        OutputOptions {
            mode,
            ..Default::default()
        },
    )
    .unwrap();
    let image = image::load_from_memory(&output.bytes).unwrap().into_luma8();
    assert!(image.iter().all(|&v| v == 0 || v == 255));
    image
}

#[test]
fn upce_guards_parity_and_caption_ink_match_labelary() {
    let reference = image::load_from_memory(include_bytes!("../testdata/unit/upce.png"))
        .unwrap()
        .into_luma8();
    for mode in [
        OutputMode::Raster,
        #[cfg(feature = "vector")]
        OutputMode::Vector,
    ] {
        let actual = render(include_bytes!("../testdata/unit/upce.zpl"), mode);
        // All of the third symbol including its unprinted text area, then
        // the complete data bars of the rotated number-system-1 symbol.
        for (x, y, w, h) in [(0, 405, 200, 154), (50, 600, 110, 102)] {
            assert_eq!(
                crop_imm(&actual, x, y, w, h).to_image(),
                crop_imm(&reference, x, y, w, h).to_image()
            );
        }
        // Compare just the six inner digit cells, away from both guards.
        // Preserve the original coordinates even for rotated captions.
        for (x, y, w, h) in [
            (56, 170, 84, 22),
            (56, 350, 84, 22),
            (28, 606, 22, 84),
            (59, 890, 126, 30),
            (160, 1038, 30, 126),
            (68, 1170, 126, 30),
        ] {
            assert_caption_ink(&actual, &reference, (x, y, w, h), 0.85);
        }
    }
}

#[test]
fn upce_check_digit_flag_hides_only_the_last_digit() {
    // The check digit encodes parity whether or not it is printed.
    let with = render(
        b"^XA^BY3^FO80,40^B9N,80,Y,N,Y^FD0425261^FS^XZ",
        OutputMode::Raster,
    );
    let without = render(
        b"^XA^BY3^FO80,40^B9N,80,Y,N,N^FD0425261^FS^XZ",
        OutputMode::Raster,
    );
    let right = 80 + 51 * 3;
    assert_eq!(
        crop_imm(&with, 0, 0, right, 160).to_image(),
        crop_imm(&without, 0, 0, right, 160).to_image()
    );
    let has_check = |image: &GrayImage| crop_imm(image, right, 120, 35, 30).to_image().contains(&0);
    assert!(has_check(&with));
    assert!(!has_check(&without));
}

#[test]
fn wide_upce_captions_use_different_cells_above_and_below() {
    let page = render(
        b"^XA^BY8^FO120,120^B9N,60,Y,Y^FD0000000^FS^FO120,300^B9N,60,Y,N^FD0000000^FS^XZ",
        OutputMode::Raster,
    );
    // Eight evenly spaced digits fit above the data. Below the data, the
    // number system and check digit sit outside the 408-dot symbol.
    let ink_runs = |top, height| {
        let mut runs = Vec::new();
        let mut start = None;
        for x in 0..page.width() {
            let ink = (top..top + height).any(|y| page.get_pixel(x, y)[0] == 0);
            if ink {
                start.get_or_insert(x);
            } else if let Some(left) = start.take() {
                runs.push((left, x - left));
            }
        }
        runs
    };
    let above = (0..8).map(|i| (130 + 48 * i, 36)).collect::<Vec<_>>();
    assert_eq!(ink_runs(0, 120), above);
    let below = ink_runs(373, 42); // after the guard extension
    assert_eq!(below.len(), 8);
    assert_eq!(below[0], (41, 28));
    assert_eq!(below[7], (545, 28));
}

fn assert_caption_ink(
    actual: &GrayImage,
    reference: &GrayImage,
    (x, y, w, h): (u32, u32, u32, u32),
    min_iou: f64,
) {
    let mut intersection = 0;
    let mut union = 0;
    for j in y..y + h {
        for i in x..x + w {
            let a = actual.get_pixel(i, j)[0] < 128;
            let b = reference.get_pixel(i, j)[0] < 128;
            intersection += u32::from(a && b);
            union += u32::from(a || b);
        }
    }
    let iou = f64::from(intersection) / f64::from(union);
    assert!(iou >= min_iou, "caption at ({x}, {y}) ink IoU {iou:.3}");
}

#[test]
fn narrow_retail_digits_and_supplements_match_labelary() {
    let reference = image::load_from_memory(include_bytes!("../testdata/unit/retail_captions.png"))
        .unwrap()
        .into_luma8();
    for mode in [
        OutputMode::Raster,
        #[cfg(feature = "vector")]
        OutputMode::Vector,
    ] {
        let actual = render(include_bytes!("../testdata/unit/retail_captions.zpl"), mode);
        // First digit group only, excluding the taller guard bars. A thin
        // font or a missing digit can easily pass a whole-page threshold.
        for rect in [
            (66, 120, 86, 19),
            (366, 120, 58, 19),
            (80, 320, 72, 19),
            (363, 320, 43, 14),
            (63, 480, 28, 14),
            (370, 480, 36, 14),
        ] {
            assert_caption_ink(&actual, &reference, rect, 0.83);
        }
        // Two- and five-digit supplements at both mono and OCR-B sizes,
        // including all three rotated orientations.
        for rect in [
            (60, 550, 40, 30),
            (260, 550, 94, 30),
            (60, 740, 141, 40),
            (360, 760, 20, 20),
            (60, 900, 376, 80),
            (140, 1180, 25, 40),
            (300, 1260, 141, 30),
            (500, 1180, 40, 141),
        ] {
            assert_caption_ink(&actual, &reference, rect, 0.70);
        }
        for (x, y, width, height) in [(60, 580, 40, 100), (260, 580, 94, 100), (60, 780, 141, 80)] {
            assert_eq!(
                crop_imm(&actual, x, y, width, height).to_image(),
                crop_imm(&reference, x, y, width, height).to_image(),
                "supplement bars at ({x}, {y})"
            );
        }
    }
}

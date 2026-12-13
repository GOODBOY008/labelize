//! A carrier-label page tolerance can hide a completely different Data Matrix.
use labelize::{render_png_with_output, OutputMode, OutputOptions, RenderOptions};
use rxing::{common::BitMatrix, datamatrix::decoder::Decoder};

#[test]
fn dhl_ecommerce_data_matrix_matches_labelary_and_scans_inverted() {
    let reference =
        image::load_from_memory(include_bytes!("../testdata/labels/dhlecommercetr.png"))
            .unwrap()
            .into_luma8();
    for mode in [
        OutputMode::Raster,
        #[cfg(feature = "vector")]
        OutputMode::Vector,
    ] {
        let output = render_png_with_output(
            include_bytes!("../testdata/labels/dhlecommercetr.zpl"),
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
        let page = image::load_from_memory(&output.bytes).unwrap().into_luma8();
        // ^FT567,617^BXI,7,200 anchors the 18×18 symbol at its top right.
        let mut modules = BitMatrix::new(18, 18).unwrap();
        for y in 0..126 {
            for x in 0..126 {
                let pixel = page.get_pixel(441 + x, 617 + y);
                assert_eq!(
                    pixel,
                    reference.get_pixel(441 + x, 617 + y),
                    "{mode:?} at {x},{y}"
                );
                if x % 7 == 3 && y % 7 == 3 {
                    modules.set_bool(17 - x / 7, 17 - y / 7, pixel[0] == 0);
                }
            }
        }
        let scanned = Decoder::new().decode(&modules).unwrap();
        assert_eq!(scanned.getText(), "D@5BBLQZJNBNDSAAA6J");
        assert_eq!(scanned.getSymbologyModifier(), 1);
    }
}

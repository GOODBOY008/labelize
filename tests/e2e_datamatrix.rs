//! A carrier-label page tolerance can hide a completely different Data Matrix.
use labelize::{render_png_with_output, OutputMode, OutputOptions, RenderOptions};
use rxing::{common::BitMatrix, datamatrix::decoder::Decoder};

struct Symbol {
    origin: (u32, u32),
    side: u32,
    scale: u32,
    inverted: bool,
    payload: &'static str,
}

fn check_symbols(zpl: &[u8], reference: &[u8], symbols: &[Symbol]) {
    let reference = image::load_from_memory(reference).unwrap().into_luma8();
    for mode in [
        OutputMode::Raster,
        #[cfg(feature = "vector")]
        OutputMode::Vector,
    ] {
        let output = render_png_with_output(
            zpl,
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
        assert_eq!(page.dimensions(), reference.dimensions());
        for symbol in symbols {
            let (left, top) = symbol.origin;
            let (side, scale) = (symbol.side, symbol.scale);
            let mut modules = BitMatrix::new(side, side).unwrap();
            for y in 0..side * scale {
                for x in 0..side * scale {
                    let pixel = page.get_pixel(left + x, top + y);
                    assert_eq!(
                        pixel,
                        reference.get_pixel(left + x, top + y),
                        "{mode:?} {side}×{side} origin ({left},{top}) at {x},{y}"
                    );
                    if x % scale == scale / 2 && y % scale == scale / 2 {
                        modules.set_bool(x / scale, y / scale, pixel[0] == 0);
                    }
                }
            }
            if symbol.inverted {
                modules.rotate180();
            }
            let scanned = Decoder::new().decode(&modules).unwrap();
            assert_eq!(scanned.getText(), symbol.payload);
            assert_eq!(scanned.getSymbologyModifier(), 1);
        }
    }
}

#[test]
fn dhl_ecommerce_data_matrix_matches_labelary_and_scans_inverted() {
    check_symbols(
        include_bytes!("../testdata/labels/dhlecommercetr.zpl"),
        include_bytes!("../testdata/labels/dhlecommercetr.png"),
        &[Symbol {
            // ^FT567,617^BXI,7,200 anchors the symbol at its top right.
            origin: (441, 617),
            side: 18,
            scale: 7,
            inverted: true,
            payload: "D@5BBLQZJNBNDSAAA6J",
        }],
    );
}

#[test]
fn glsdk_return_data_matrices_match_labelary_and_scan_with_trailing_spaces() {
    let zpl = include_str!("../testdata/labels/glsdk_return.zpl");
    // Both ^FD fields are literal ASCII, including 33 and 62 trailing spaces.
    let mut fields = zpl
        .split("^BXN,4,200^FR^FD")
        .skip(1)
        .map(|field| field.split_once("^FS").unwrap().0);
    let tracking = fields.next().unwrap();
    let address = fields.next().unwrap();
    assert_eq!((tracking.len(), address.len()), (123, 113));
    check_symbols(
        zpl.as_bytes(),
        include_bytes!("../testdata/labels/glsdk_return.png"),
        &[
            Symbol {
                origin: (80, 224),
                side: 36,
                scale: 4,
                inverted: false,
                payload: tracking,
            },
            Symbol {
                origin: (614, 224),
                side: 36,
                scale: 4,
                inverted: false,
                payload: address,
            },
        ],
    );
}

#[test]
fn posteit_data_matrices_match_labelary_and_scan() {
    let zpl = include_str!("../testdata/labels/posteit.zpl");
    // The long field is plain ASCII. Include all separators and the trailing pipe.
    let (_, field) = zpl.split_once("^BXN,3,200,64,64,1,~^FH^FD").unwrap();
    let (payload, _) = field.split_once("^FS").unwrap();
    assert_eq!(payload.len(), 191);
    check_symbols(
        zpl.as_bytes(),
        include_bytes!("../testdata/labels/posteit.png"),
        &[
            Symbol {
                origin: (506, 43),
                side: 18,
                scale: 6,
                inverted: false,
                payload: "3UW1TM2039429",
            },
            Symbol {
                origin: (620, 43),
                side: 64,
                scale: 3,
                inverted: false,
                payload,
            },
        ],
    );
}

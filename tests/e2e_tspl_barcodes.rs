use image::GrayImage;
use labelize::{render_png, Language, RenderOptions};
use rxing::{helpers::detect_in_luma, BarcodeFormat};

#[test]
fn retail_and_interleaved_barcodes_scan_at_both_resolutions() {
    let cases = [
        ("EAN8", "9638507", BarcodeFormat::EAN_8, "96385074"),
        ("UPCA", "01234567890", BarcodeFormat::UPC_A, "012345678905"),
        ("25", "001234", BarcodeFormat::ITF, "001234"),
    ];
    for (kind, data, format, expected) in cases {
        let label = format!(
            "SIZE 50 mm,30 mm\nCLS\nBARCODE 10,10,\"{kind}\",40,0,0,2,3,\"{data}\"\nPRINT 1,1\n"
        );
        for dpmm in [8, 12] {
            let options = RenderOptions {
                language: Some(Language::Tspl),
                dpmm,
                ..Default::default()
            };
            let png = render_png(label.as_bytes(), options).unwrap();
            let pixels = image::load_from_memory(&png.bytes).unwrap().to_luma8();
            let (width, height) = pixels.dimensions();
            let scanned = detect_in_luma(pixels.into_raw(), width, height, Some(format))
                .unwrap_or_else(|e| panic!("scan {kind} at {dpmm} dpmm: {e}"));
            assert_eq!(scanned.getText(), expected, "{kind} at {dpmm} dpmm");
        }
    }
}

#[test]
fn plain_interleaved_2_of_5_requires_digit_pairs() {
    for data in ["", "00123", "00A123"] {
        let input = format!("BARCODE 10,10,\"25\",40,0,0,2,3,\"{data}\"");
        let error = Language::Tspl.parse(input.as_bytes(), 8).unwrap_err();
        assert!(error.to_string().contains("even number of decimal digits"));
    }
}

fn assert_printed_modules(image: &GrayImage, columns: u32, rows: u32, cell: u32, command: &str) {
    let (x0, y0) = (37, 29);
    let (x1, y1) = (x0 + columns * cell, y0 + rows * cell);
    let ink = image.enumerate_pixels().filter(|(_, _, p)| p[0] == 0);
    let bounds = ink.fold(
        (image.width(), image.height(), 0, 0),
        |(left, top, right, bottom), (x, y, _)| {
            (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1))
        },
    );
    assert_eq!(bounds, (x0, y0, x1, y1), "printed bounds of {command}");

    // Every cell must occupy a solid square on the expected dot grid.
    // A decoder can still recover data from uneven or damaged cells.
    for y in y0..y1 {
        for x in x0..x1 {
            let cell_x = x - (x - x0) % cell;
            let cell_y = y - (y - y0) % cell;
            assert_eq!(
                image.get_pixel(x, y),
                image.get_pixel(cell_x, cell_y),
                "uneven module at ({x},{y}) in {command}"
            );
        }
    }
}

#[test]
fn qr_and_datamatrix_scan_at_the_requested_position_and_cell_width() {
    // TSC TSPL/TSPL2 Programming Manual v3.0, printed pp. 76–78 and 96–99.
    // The layout leaves white space around the symbols for the scanner.
    // For this short payload QR Model 2 fits version 1 (21×21 modules).
    let payload = "LOT-42";
    for cell in [3, 5] {
        let cases = [
            (
                format!("QRCODE 37,29,M,{cell},A,0,M2,\"{payload}\""),
                BarcodeFormat::QR_CODE,
                21,
                21,
            ),
            (
                format!("DMATRIX 37,29,160,100,x{cell},a1,8,32,\"{payload}\""),
                BarcodeFormat::DATA_MATRIX,
                32,
                8,
            ),
        ];
        for (command, format, columns, rows) in cases {
            let label = format!("SIZE 240 dot,160 dot\nDIRECTION 1\nCLS\n{command}\nPRINT 1,1\n");
            let options = RenderOptions {
                language: Some(Language::Tspl),
                dpmm: 8,
                ..Default::default()
            };
            let png = render_png(label.as_bytes(), options).unwrap();
            let pixels = image::load_from_memory(&png.bytes).unwrap().into_luma8();
            let (width, height) = pixels.dimensions();
            assert_eq!((width, height), (240, 160));
            assert_printed_modules(&pixels, columns, rows, cell, &command);
            let scanned = detect_in_luma(pixels.into_raw(), width, height, Some(format))
                .unwrap_or_else(|e| panic!("scan {command}: {e}"));
            assert_eq!(scanned.getText(), payload, "{command}");
        }
    }
}

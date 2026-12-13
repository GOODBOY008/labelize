mod common;

use common::render_helpers;
use labelize::elements::drawer_options::DrawerOptions;
use labelize::elements::graphic_box::GraphicBox;
use labelize::elements::graphic_circle::GraphicCircle;
use labelize::elements::label_element::LabelElement;
use labelize::elements::label_info::LabelInfo;
use labelize::elements::label_position::LabelPosition;
use labelize::elements::line_color::LineColor;
use labelize::elements::reverse_print::ReversePrint;

fn default_options() -> DrawerOptions {
    render_helpers::default_options()
}

fn empty_label() -> LabelInfo {
    LabelInfo {
        print_width: 0,
        inverted: false,
        mirrored: false,
        label_width_mm: None,
        label_height_mm: None,
        elements: vec![],
    }
}

fn render_label(label: &LabelInfo, options: DrawerOptions) -> Vec<u8> {
    render_helpers::render_label_to_png(label, options)
}

fn decode_png(png: &[u8]) -> image::RgbaImage {
    image::load_from_memory(png).expect("decode png").to_rgba8()
}

// --- Canvas dimensions ---

#[test]
fn empty_label_produces_correct_canvas_dimensions() {
    let opts = DrawerOptions {
        label_width_mm: 50.0,
        label_height_mm: 30.0,
        dpmm: 8,
        enable_inverted_labels: false,
        ..Default::default()
    };
    let png = render_label(&empty_label(), opts.clone());
    let img = decode_png(&png);
    let expected_w = (50.0 * 8.0_f64).ceil() as u32;
    let expected_h = (30.0 * 8.0_f64).ceil() as u32;
    assert_eq!(img.width(), expected_w);
    assert_eq!(img.height(), expected_h);
}

#[test]
fn dpmm_6_scales_canvas() {
    let opts = DrawerOptions {
        label_width_mm: 100.0,
        label_height_mm: 150.0,
        dpmm: 6,
        enable_inverted_labels: false,
        ..Default::default()
    };
    let png = render_label(&empty_label(), opts);
    let img = decode_png(&png);
    assert_eq!(img.width(), 600);
    assert_eq!(img.height(), 900);
}

// --- GraphicBox rendering ---

#[test]
fn graphic_box_renders_black_pixels_in_box_region() {
    let label = LabelInfo {
        print_width: 0,
        inverted: false,
        mirrored: false,
        label_width_mm: None,
        label_height_mm: None,
        elements: vec![LabelElement::GraphicBox(GraphicBox {
            reverse_print: ReversePrint { value: false },
            position: LabelPosition {
                x: 10,
                y: 10,
                calculate_from_bottom: false,
                automatic_position: false,
                from_bottom: false,
            },
            width: 100,
            height: 50,
            border_thickness: 3,
            corner_rounding: 0,
            line_color: LineColor::Black,
        })],
    };
    let png = render_label(&label, default_options());
    let img = decode_png(&png);

    // Check that some pixels inside the box border are black
    let pixel = img.get_pixel(10, 10);
    assert!(
        pixel[0] < 128,
        "expected black pixel at box border, got {:?}",
        pixel
    );

    // Check that a pixel far outside the box is white
    let outside = img.get_pixel(img.width() - 1, img.height() - 1);
    assert!(
        outside[0] > 128,
        "expected white pixel outside box, got {:?}",
        outside
    );
}

// --- GraphicCircle rendering ---

#[test]
fn graphic_circle_renders_non_white_pixels() {
    let label = LabelInfo {
        print_width: 0,
        inverted: false,
        mirrored: false,
        label_width_mm: None,
        label_height_mm: None,
        elements: vec![LabelElement::GraphicCircle(GraphicCircle {
            reverse_print: ReversePrint { value: false },
            position: LabelPosition {
                x: 50,
                y: 50,
                calculate_from_bottom: false,
                automatic_position: false,
                from_bottom: false,
            },
            circle_diameter: 80,
            border_thickness: 3,
            line_color: LineColor::Black,
        })],
    };
    let png = render_label(&label, default_options());
    let img = decode_png(&png);

    // At least some non-white pixels should exist
    let has_dark = img.pixels().any(|p| p[0] < 128);
    assert!(has_dark, "expected non-white pixels for circle");
}

// --- Text rendering ---

#[test]
fn text_renders_non_white_pixels() {
    let zpl = "^XA^FO50,50^A0N,40,40^FDRendered Text^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    let has_dark = img.pixels().any(|p| p[0] < 128);
    assert!(has_dark, "expected non-white pixels for text");
}

// --- Barcode rendering ---

#[test]
fn barcode_renders_at_position() {
    let zpl = "^XA^FO100,100^BCN,100,Y,N,N^FD123456^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    // Check there are dark pixels in the barcode region
    let mut dark_in_region = false;
    for y in 100..200u32 {
        for x in 100..300u32 {
            if x < img.width() && y < img.height() && img.get_pixel(x, y)[0] < 128 {
                dark_in_region = true;
                break;
            }
        }
        if dark_in_region {
            break;
        }
    }
    assert!(dark_in_region, "expected barcode pixels in region");
}

// --- Label inversion ---

#[test]
fn inverted_label_produces_different_output() {
    let zpl = "^XA^FO50,50^A0N,40,40^FDInvert^FS^XZ";
    let opts_normal = DrawerOptions {
        enable_inverted_labels: true,
        ..default_options()
    };

    let mut parser = labelize::ZplParser::new();
    let labels = parser.parse(zpl.as_bytes()).expect("parse");

    let normal_png = render_helpers::render_label_to_png(&labels[0], opts_normal.clone());

    // Create an inverted version
    let mut inverted_label = labels[0].clone();
    inverted_label.inverted = true;
    let inverted_png = render_helpers::render_label_to_png(&inverted_label, opts_normal);

    // The two renders should be different
    assert_ne!(
        normal_png, inverted_png,
        "inverted should differ from normal"
    );
}

// --- Print width centering ---

#[test]
fn print_width_smaller_than_label_width() {
    let zpl = "^XA^PW400^FO10,10^GB380,50,3^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);
    // Image should still be full label width (101.625mm × 8 dpmm = 813px)
    let expected_w = (101.625 * 8.0_f64).ceil() as u32;
    assert_eq!(img.width(), expected_w);
}

// ====================================================================
// Issue-specific regression tests
// ====================================================================

// --- Issue #1: Label inversion (^POI) should flip the image ---

#[test]
fn poi_inverted_label_flips_content() {
    let zpl = "^XA^POI^FO10,10^GB100,50,50,B,0^FS^XZ";
    let opts = DrawerOptions {
        enable_inverted_labels: true,
        ..default_options()
    };
    let png = render_helpers::render_zpl_to_png(zpl, opts);
    let img = decode_png(&png);

    // The black box at (10,10) should appear rotated 180° into the bottom-right area.
    let top_left = img.get_pixel(10, 10);
    assert!(
        top_left[0] > 128,
        "top-left should be white in inverted label, got {:?}",
        top_left
    );

    let mut dark_in_lower_right = false;
    let w = img.width();
    let h = img.height();
    for y in (h - 100)..h {
        for x in (w - 200)..w {
            if img.get_pixel(x, y)[0] < 128 {
                dark_in_lower_right = true;
                break;
            }
        }
        if dark_in_lower_right {
            break;
        }
    }
    assert!(
        dark_in_lower_right,
        "expected dark pixels in lower-right for inverted label"
    );
}

// --- Issue #2: Barcode backgrounds should be transparent ---

#[test]
fn barcode_background_is_transparent_text_shows_through() {
    // Place text, then a barcode overlapping the same region.
    let zpl = "^XA\
        ^FO100,100^A0N,80,80^FDBIG^FS\
        ^FO100,100^BCN,80,N,N,N^FD12345^FS\
        ^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    let mut dark_count = 0u32;
    for y in 100..180u32 {
        for x in 100..300u32 {
            if x < img.width() && y < img.height() && img.get_pixel(x, y)[0] < 128 {
                dark_count += 1;
            }
        }
    }
    assert!(
        dark_count > 100,
        "expected dark pixels from both text and barcode, got {}",
        dark_count
    );
}

// --- Issue #3: ^FT positions text by baseline (using font ascent) ---

#[test]
fn ft_baseline_positions_text_with_margin_from_top() {
    // ^FT30,30 with font height 28: baseline at y=30.
    // Top of text = 30 - ascent, leaving margin from y=0.
    let zpl = "^XA^FT30,30^A0N,,28^FDGOGREEN^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    // Row 0 and row 1 should be white: text should not touch the very top edge
    let mut row0_has_dark = false;
    let mut row1_has_dark = false;
    for x in 0..img.width() {
        if img.get_pixel(x, 0)[0] < 128 {
            row0_has_dark = true;
        }
        if img.get_pixel(x, 1)[0] < 128 {
            row1_has_dark = true;
        }
    }
    assert!(
        !row0_has_dark,
        "row 0 should be white: text should not touch the top edge"
    );
    assert!(
        !row1_has_dark,
        "row 1 should be white: there should be margin from top"
    );
}

// --- Issue #5: Diagonal line with thick border draws filled triangle ---

#[test]
fn diagonal_line_thick_border_draws_triangle() {
    // ^GD115,120,120,B,L — thickness (120) >= min(115,120)=115 → filled diagonal
    // With dual-triangle drawing: primary (B=Black) fills one half, opposite (White) fills the other.
    // L direction (top_to_bottom=true) = "\" direction (top-left to bottom-right):
    //   - Primary (Black): upper-right triangle [TL, TR, BR]
    //   - Opposite (White): lower-left triangle [TL, BL, BR]
    let zpl = "^XA^FO100,100^GD115,120,120,B,L^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    // Top-right corner should be black (inside the primary upper-right triangle)
    let tr = img.get_pixel(210, 105);
    assert!(
        tr[0] < 128,
        "top-right of triangle should be black, got {:?}",
        tr
    );

    // Bottom-left corner should be white (inside the opposite lower-left triangle)
    let bl = img.get_pixel(105, 215);
    assert!(
        bl[0] > 128,
        "bottom-left should be white (opposite triangle), got {:?}",
        bl
    );

    // Upper-right region should be black
    let upper_right = img.get_pixel(200, 110);
    assert!(
        upper_right[0] < 128,
        "upper-right region should be black, got {:?}",
        upper_right
    );
}

// --- Issue #7: QR code should include quiet zone ---

#[test]
fn qr_code_has_quiet_zone() {
    // QR code per ZPL spec includes a 4-module quiet zone around the code.
    // With magnification=10, the quiet zone is 40 pixels wide.
    // ^FO0,0 with default ^BY height=10: QR modules start at (x=0, y=10).
    // The quiet zone extends to the left/top of the field origin (partially off-canvas).
    let zpl = "^XA^FO0,0^BQN,2,10^FDQA,Test Data^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    // Before the QR modules (y=0..9 = before FO_y + by_height), canvas is white.
    let mut all_white_before_modules = true;
    for y in 0..10u32 {
        for x in 0..10u32 {
            if x < img.width() && y < img.height() && img.get_pixel(x, y)[0] < 128 {
                all_white_before_modules = false;
                break;
            }
        }
        if !all_white_before_modules {
            break;
        }
    }
    assert!(
        all_white_before_modules,
        "rows before QR module start should be white"
    );

    // Dark pixels (QR modules) should appear starting at y=10 (FO_y + by_height).
    let mut has_dark_at_modules = false;
    for y in 10..20u32 {
        for x in 0..20u32 {
            if x < img.width() && y < img.height() && img.get_pixel(x, y)[0] < 128 {
                has_dark_at_modules = true;
                break;
            }
        }
        if has_dark_at_modules {
            break;
        }
    }
    assert!(
        has_dark_at_modules,
        "QR should have dark modules starting at y=FO_y+by_height=10"
    );
}

// --- Issue #8: Barcode interpretation line rotates with barcode ---

#[test]
fn barcode_interpretation_line_rotates_with_barcode() {
    // ^BCI = Code128, Rotated180, with interpretation line
    let zpl = "^XA^FO200,200^BCI,100,Y,N,N^FD12345^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    // The barcode and interpretation line should produce dark pixels
    let has_dark_pixels = img.pixels().any(|p| p[0] < 128);
    assert!(
        has_dark_pixels,
        "barcode with rotated interpretation line should render"
    );

    // Compare: render same barcode with Normal orientation
    let zpl_normal = "^XA^FO200,200^BCN,100,Y,N,N^FD12345^FS^XZ";
    let png_normal = render_helpers::render_zpl_to_png(zpl_normal, default_options());

    // The rotated version should differ from normal
    assert_ne!(
        png, png_normal,
        "rotated barcode should differ from normal orientation"
    );
}

// --- Issue #9: EAN-13 guard bars should be taller than data bars ---

#[test]
fn ean13_guard_bars_taller_than_data_bars() {
    let sym =
        labelize::barcodes::ean13::encode("123456789012", 200, 2).expect("ean13 encode failed");

    // Image should be taller than 200px to accommodate guard bar extension
    let total_height = sym.image.height();
    assert!(
        total_height > 200,
        "EAN-13 image height ({}) should exceed barcode height (200) for guard bars",
        total_height
    );

    // Guard bars at start (modules 0-2) should have dark pixels in the extension area
    let bar_width = 2usize;
    let extended_row = 205u32; // in the guard bar extension area
    let has_guard_extension = (0..bar_width).any(|x| {
        x < sym.image.width() as usize
            && extended_row < sym.image.height()
            && sym.image.get_pixel(x as u32, extended_row)[0] < 128
    });
    assert!(
        has_guard_extension,
        "guard bar at start should extend below data bar area"
    );
}

// --- Issue #11: Code39 interpretation line should show asterisks ---

#[test]
fn code39_interpretation_line_shows_asterisks() {
    // ^B3N with interpretation line, data "ABC"
    // Should display *ABC* in the interpretation line
    // ^B3 params: orientation, check_digit, height, line, line_above
    let zpl = "^XA^FO100,100^B3N,,100,Y^FDABC^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    // Interpretation line should render dark pixels below the barcode
    let mut text_dark_count = 0u32;
    for y in 202..220u32 {
        for x in 0..img.width() {
            if y < img.height() && img.get_pixel(x, y)[0] < 128 {
                text_dark_count += 1;
            }
        }
    }
    assert!(
        text_dark_count > 0,
        "interpretation line should render below barcode"
    );
}

// --- Issue #4 & #10: text block center alignment ---

#[test]
fn text_block_center_alignment_centers_text() {
    let zpl = "^XA^FO100,100^A0N,40,40^FB400,1,0,C,^FDCenter^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    // Find leftmost and rightmost dark pixels in the text area
    let mut left_most = img.width();
    let mut right_most = 0u32;
    for y in 100..140u32 {
        for x in 100..500u32 {
            if x < img.width() && y < img.height() && img.get_pixel(x, y)[0] < 128 {
                left_most = left_most.min(x);
                right_most = right_most.max(x);
            }
        }
    }

    // Text center should be near block center (100 + 200 = 300)
    let text_center = (left_most + right_most) / 2;
    let diff = (text_center as i32 - 300i32).unsigned_abs();
    assert!(
        diff < 30,
        "text center ({}) should be near block center (300), diff={}",
        text_center,
        diff
    );
}

#[test]
fn text_block_overflow_matches_labelary_header() {
    let zpl = include_str!("../testdata/unit/fb_single_line_overflow.zpl");
    let actual = decode_png(&render_helpers::render_zpl_to_png(zpl, default_options()));
    let expected = decode_png(include_bytes!(
        "../testdata/unit/fb_single_line_overflow.png"
    ));
    // Compare the header itself: the surrounding blank canvas must not dilute
    // a regression. The old unbroken identifier differs by 29% in this region.
    let mut differences = 0;
    for y in 20..100 {
        for x in 20..440 {
            if (actual.get_pixel(x, y)[0] as i16 - expected.get_pixel(x, y)[0] as i16)
                .unsigned_abs()
                > 32
            {
                differences += 1;
            }
        }
    }
    let percent = differences as f64 * 100.0 / (420.0 * 80.0);
    assert!(
        percent < 8.0,
        "header differs from Labelary by {percent:.2}%"
    );
}

#[test]
fn text_block_overflow_overprints_last_slot_in_all_orientations() {
    for orientation in ['N', 'R', 'I', 'B'] {
        for (origin, alignment, spacing) in [("FO", "L", 3), ("FT", "R", -48)] {
            for max_lines in [1, 2] {
                let field = |data: &str| {
                    format!(
                        "^{origin}300,400^A0{orientation},32,32^FB150,{max_lines},{spacing},{alignment}^FD{data}^FS"
                    )
                };
                let actual = format!("^XA^CI28{}^XZ", field("II\\&WW\\&ÁjgQ"));
                // Independent fields put the excess text in the final slot.
                // It must survive even when it has wider/taller/deeper ink than
                // the earlier lines used to size a rotated field's buffer.
                let expected = if max_lines == 1 {
                    format!("^XA^CI28{}{}{}^XZ", field("II"), field("WW"), field("ÁjgQ"))
                } else {
                    format!("^XA^CI28{}{}^XZ", field("II\\&WW"), field("\\&ÁjgQ"))
                };
                let options = DrawerOptions {
                    label_width_mm: 75.0,
                    label_height_mm: 100.0,
                    antialias: true,
                    ..default_options()
                };
                let actual = render_helpers::render_zpl_to_png(&actual, options.clone());
                let expected = render_helpers::render_zpl_to_png(&expected, options);
                // Three independent fields round source-over coverage after
                // each layer; one overflowing buffer rounds it on compositing.
                // Compare coverage before thresholding to allow those two
                // grey levels while still detecting shifted or clipped ink.
                assert!(
                    decode_png(&actual)
                        .pixels()
                        .zip(decode_png(&expected).pixels())
                        .all(|(a, e)| (a[0] as i16 - e[0] as i16).unsigned_abs() <= 2),
                    "overflow layout differs for {orientation}/{origin}/{max_lines}"
                );
            }
        }
    }
}

#[test]
fn text_block_wraps_long_unicode_words_within_width() {
    let zpl = "^XA^CI28^FO30,30^A0N,32,32^FB56,20,0,L^FDÄéÄéÄéÄéÄéÄé^FS^XZ";
    let img = decode_png(&render_helpers::render_zpl_to_png(zpl, default_options()));
    let mut last_y = 0;
    for (x, y, pixel) in img.enumerate_pixels() {
        if pixel[0] < 128 {
            assert!(x < 90, "long word overflows the block at x={x}");
            last_y = last_y.max(y);
        }
    }
    assert!(
        last_y > 120,
        "long word was not wrapped over multiple lines"
    );
}

// --- Issue #6: Font "0" width ratio is approximately 60% ---

#[test]
fn font_0_width_ratio_produces_narrower_text() {
    // Render same text with font "0" — the text should be ~60% of font height wide per char.
    // Render "WWWWW" at height=40, width=40 → effective scale_x = 0.6*40/40 = 0.6
    let zpl = "^XA^FO10,10^A0N,40,40^FDWWWWW^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    // Find the rightmost dark pixel to measure actual text width
    let mut right_most = 0u32;
    for y in 10..50u32 {
        for x in 10..img.width() {
            if y < img.height() && img.get_pixel(x, y)[0] < 128 {
                right_most = right_most.max(x);
            }
        }
    }
    let text_width = right_most - 10;
    // Guards against font 0 rendering at full 1:1 width, which would put 5 'W's at
    // ~200 px. The bound is loose because the exact width tracks the calibrated
    // `tuning::FONT0_RATIO` and the per-character advance table; it only has to stay
    // clear of the 1:1 case it was written to catch.
    assert!(
        text_width < 175,
        "font 0 text width ({}) should reflect the condensed width ratio, not full 1:1",
        text_width
    );
}

// --- Issue #10: Rotated90 ^FT text positions inside black box ---

#[test]
fn rotated90_ft_text_positions_within_expected_region() {
    // ^FWB = Rotated90, ^FT = baseline position, ^FB = field block centered
    // Text "HELLO" should be positioned so the rotated column spans upward from y=500
    let zpl = "^XA\
        ^FO400,100^GB80,400,80,B^FS\
        ^FWB^FT440,500^A0,,60^FB400,1,0,C,^FDHELLO^FS\
        ^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    // The text should be inside the black box region (y=100 to y=500)
    // With the fix, y_top = 500 - 400 = 100, so text spans y=100..500
    let mut dark_in_box = 0u32;
    for y in 100..500u32 {
        for x in 400..480u32 {
            if x < img.width() && y < img.height() && img.get_pixel(x, y)[0] < 128 {
                dark_in_box += 1;
            }
        }
    }
    assert!(
        dark_in_box > 50,
        "rotated text should have dark pixels inside the box region, got {}",
        dark_in_box
    );

    // Text should NOT appear significantly below y=500
    let mut dark_below = 0u32;
    for y in 550..700u32 {
        for x in 400..480u32 {
            if x < img.width() && y < img.height() && img.get_pixel(x, y)[0] < 128 {
                dark_below += 1;
            }
        }
    }
    assert!(
        dark_below < 10,
        "rotated text should not appear below the box, got {} dark pixels",
        dark_below
    );
}

// --- Empty 2D barcode fields: skip like Labelary, never fail the label ---

/// Count dark pixels in a rectangle of the rendered (white-background) canvas.
fn dark_pixels_in(img: &image::RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> u32 {
    let mut n = 0;
    for y in y0..y1.min(img.height()) {
        for x in x0..x1.min(img.width()) {
            if img.get_pixel(x, y)[0] < 128 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn empty_qr_field_skips_barcode_but_renders_rest_of_label() {
    // Labelary draws nothing for a QR field with no data (`^FD^FS`); before
    // the fix this failed the whole label with "invalid qr barcode data".
    let zpl = "^XA^FO50,50^BQN,2,5^FD^FS^FO50,300^GB200,100,4^FS^FT300,370^A0N,30,30^FDTEXT^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    assert!(
        dark_pixels_in(&img, 50, 300, 250, 400) > 0,
        "^GB box should still render"
    );
    assert!(
        dark_pixels_in(&img, 280, 330, 600, 375) > 0,
        "^FT text should still render"
    );
    assert_eq!(
        dark_pixels_in(&img, 50, 50, 300, 280),
        0,
        "empty QR field should draw nothing"
    );
}

#[test]
fn qr_prefix_only_field_data_skips_barcode() {
    // `^FDQA,` carries the format prefix but no payload — parses to an empty
    // QR payload, which draws nothing instead of failing the label.
    let zpl = "^XA^FO50,50^BQN,2,5^FDQA,^FS^FO50,300^GB200,100,4^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    assert!(
        dark_pixels_in(&img, 50, 300, 250, 400) > 0,
        "^GB box should still render"
    );
    assert_eq!(
        dark_pixels_in(&img, 50, 50, 300, 280),
        0,
        "prefix-only QR field should draw nothing"
    );
}

#[test]
fn empty_datamatrix_field_skips_barcode_but_renders_rest_of_label() {
    // Labelary draws nothing for an empty ^BX field — the renderer skips it
    // even though the encoder can encode b"" naturally.
    let zpl = "^XA^FO50,50^BXN,5^FD^FS^FO50,300^GB200,100,4^FS^FT300,370^A0N,30,30^FDTEXT^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    assert!(
        dark_pixels_in(&img, 50, 300, 250, 400) > 0,
        "^GB box should still render"
    );
    assert!(
        dark_pixels_in(&img, 280, 330, 600, 375) > 0,
        "^FT text should still render"
    );
    assert_eq!(
        dark_pixels_in(&img, 50, 50, 300, 280),
        0,
        "empty DataMatrix field should draw nothing"
    );
}

#[test]
fn empty_aztec_field_draws_labelary_core_symbol() {
    // Labelary renders a fixed 11×11 bullseye core for an empty ^BO field,
    // placed 2 modules inside the field origin. At mag 5 the core occupies
    // (FO+10 .. FO+65) with 1725 dark pixels.
    let zpl = "^XA^FO50,50^BON,5^FD^FS^FO50,300^GB200,100,4^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    assert!(
        dark_pixels_in(&img, 50, 300, 250, 400) > 0,
        "^GB box should still render"
    );
    // 2-module transparent margin around the core
    assert_eq!(
        dark_pixels_in(&img, 50, 50, 125, 60),
        0,
        "margin above the Aztec core should be empty"
    );
    assert_eq!(
        dark_pixels_in(&img, 50, 115, 125, 125),
        0,
        "margin below the Aztec core should be empty"
    );
    // The core itself: 69 dark modules × 5² px
    assert_eq!(
        dark_pixels_in(&img, 60, 60, 115, 115),
        1725,
        "empty Aztec should draw the 11×11 core (69 modules at mag 5)"
    );
}

#[test]
fn empty_maxicode_field_skips_barcode_but_renders_rest_of_label() {
    // Labelary draws nothing for an empty ^BD field.
    let zpl = "^XA^FO50,50^BDN,4^FD^FS^FO50,300^GB200,100,4^FS^FT300,370^A0N,30,30^FDTEXT^FS^XZ";
    let png = render_helpers::render_zpl_to_png(zpl, default_options());
    let img = decode_png(&png);

    assert!(
        dark_pixels_in(&img, 50, 300, 250, 400) > 0,
        "^GB box should still render"
    );
    assert!(
        dark_pixels_in(&img, 280, 330, 600, 375) > 0,
        "^FT text should still render"
    );
    assert_eq!(
        dark_pixels_in(&img, 50, 50, 300, 280),
        0,
        "empty MaxiCode field should draw nothing"
    );
}

#[test]
fn maxicode_keeps_its_physical_size_at_each_print_density() {
    let labels = render_helpers::parse_zpl(b"^XA^BY7,,300^FO20,20^BD4^FDTEST123^FS^XZ");
    // Right and bottom ink edges from Labelary at each density, relative to FO.
    for (dpmm, right, bottom) in [(6, 149, 143), (8, 199, 192), (12, 299, 288), (24, 599, 578)] {
        let options = DrawerOptions {
            dpmm,
            label_width_mm: 40.0,
            label_height_mm: 40.0,
            ..Default::default()
        };
        let check_extent = |png: &[u8]| {
            let image = decode_png(png);
            let extent = image
                .enumerate_pixels()
                .filter(|(_, _, pixel)| pixel[0] < 128)
                .fold((0, 0), |(right, bottom), (x, y, _)| {
                    (x.max(right), y.max(bottom))
                });
            assert_eq!(extent, (20 + right, 20 + bottom), "{dpmm} dots/mm");
        };
        check_extent(&render_label(&labels[0], options.clone()));
        #[cfg(feature = "vector")]
        {
            let scene = labelize::LabelScene::new(&labels[0], options).unwrap();
            assert_eq!(scene.stats().images, 0);
            check_extent(&scene.to_png(Default::default()).unwrap());
        }
    }
}

#[test]
fn maxicode_mode3_matches_the_reference_inside_the_symbol() {
    use anyd::{codes::maxicode::scan, GrayFrame};

    let label =
        &render_helpers::parse_zpl(include_bytes!("../testdata/unit/maxicode_mode3_bytes.zpl"))[0];
    let reference =
        image::load_from_memory(include_bytes!("../testdata/maxicode/mode3-12dpmm.png"))
            .unwrap()
            .to_luma8();
    assert_eq!(reference.dimensions(), (300, 289));
    for antialias in [false, true] {
        let options = DrawerOptions {
            dpmm: 12,
            label_width_mm: 32.0,
            label_height_mm: 32.0,
            antialias,
            ..Default::default()
        };
        let check_symbol = |png: &[u8]| {
            let page = image::load_from_memory(png).unwrap().to_luma8();
            let symbol = scan(
                &GrayFrame::new(&page, page.width() as usize, page.height() as usize).unwrap(),
            )
            .unwrap();
            assert_eq!(
                symbol.payload_bytes(),
                b"[)>\x1e01\x1d96TEST\xef\xbf\xbd\x1d\x1e\x04"
            );
            let anyd::symbol::SymbolMeta::MaxiCode(meta) = symbol.meta else {
                panic!("expected MaxiCode")
            };
            assert_eq!(meta.mode, 3);
            let carrier = meta.carrier.unwrap();
            assert_eq!(
                (carrier.postcode.as_str(), carrier.country, carrier.service),
                ("12345 ", 999, 1)
            );

            // Sample the staggered grid before error correction. All 864 data
            // and parity modules have solid centres in the reference. Only
            // the reserved finder area contains fractional centre samples.
            for row in 0..33 {
                let y = ((0.4862 + f64::from(row) * 0.7259) * 12.0) as u32;
                for col in 0..(30 - row % 2) {
                    let offset = f64::from(col) + f64::from(row % 2) / 2.0;
                    let x = ((0.4182 + offset * 0.8364) * 12.0) as u32;
                    let tone = reference.get_pixel(x, y)[0];
                    if matches!(tone, 0 | 255) {
                        assert_eq!(
                            page.get_pixel(24 + x, 24 + y)[0] <= 128,
                            tone == 0,
                            "module ({col}, {row})"
                        );
                    }
                }
            }

            let errors = reference
                .enumerate_pixels()
                .filter(|(x, y, reference)| {
                    let actual = page.get_pixel(24 + x, 24 + y)[0];
                    // Both PNG modes must preserve binary scanner modules.
                    assert!(matches!(actual, 0 | 255), "gray module at {x},{y}");
                    (actual <= 128) != (reference[0] <= 128)
                })
                .count();
            // The denominator is the 86,700-dot symbol, including its finder.
            assert!(
                errors <= 260,
                "{errors} differing dots exceed 0.30% (antialias={antialias})"
            );
        };
        check_symbol(&render_label(label, options.clone()));
        #[cfg(feature = "vector")]
        {
            let scene = labelize::LabelScene::new(label, options).unwrap();
            assert_eq!(scene.stats().images, 0);
            check_symbol(
                &scene
                    .to_png(labelize::ScenePngOptions {
                        antialias,
                        ..Default::default()
                    })
                    .unwrap(),
            );
        }
    }
}

// --- ^FB line pitch for bitmap fonts ---

/// Bottom-most dark row of the canvas, or None when blank.
fn last_ink_row(img: &image::RgbaImage) -> Option<u32> {
    (0..img.height())
        .rev()
        .find(|&y| (0..img.width()).any(|x| img.get_pixel(x, y)[0] < 128))
}

/// A multi-line ^FB block in a bitmap font advances by the font cell height
/// plus the ^FB line spacing (Zebra printers and Labelary). The cap-scaled em
/// used to draw the glyphs must not leak into the pitch, or long blocks run
/// past their box into the following fields.
#[test]
fn fb_bitmap_font_line_pitch_is_cell_height_plus_spacing() {
    // (font, cell height in dots, ^FB line spacing, line count)
    let cases = [
        ("A", 9, 0, 30),
        ("C", 18, 2, 40),
        ("D", 18, 4, 20),
        ("E", 28, 2, 8),
        ("F", 26, 0, 10),
    ];
    let top = 40;
    for (font, cell, spacing, lines) in cases {
        let fd = (1..=lines)
            .map(|i| format!("{font} {i:02}"))
            .collect::<Vec<_>>()
            .join("\\&");
        let zpl = format!("^XA^CI28^A{font}N^FO20,{top}^FB400,{lines},{spacing},L,0^FD{fd}^FS^XZ");
        let img = decode_png(&render_helpers::render_zpl_to_png(
            &zpl,
            render_helpers::unit_options(),
        ));
        let pitch = cell + spacing;
        let block_end = top + lines * pitch;
        let last = last_ink_row(&img).expect("block rendered no ink") as i32;
        assert!(
            last < block_end,
            "^A{font} ^FB block ink reaches y={last}, past its box end y={block_end} (pitch {pitch})"
        );
        assert!(
            last >= block_end - pitch,
            "^A{font} ^FB last line ends at y={last}, above its last line slot starting at y={}",
            block_end - pitch
        );
    }
}

// --- bitmap font advance + zero glyph calibration ---

/// Start x of every dark-pixel run across one horizontal band of the canvas.
fn ink_run_starts(img: &image::RgbaImage, y0: u32, y1: u32) -> Vec<u32> {
    let cols: Vec<bool> = (0..img.width())
        .map(|x| (y0..y1).any(|y| img.get_pixel(x, y)[0] < 128))
        .collect();
    let mut starts = Vec::new();
    for i in 1..cols.len() {
        if cols[i] && !cols[i - 1] {
            starts.push(i as u32);
        }
    }
    if cols[0] {
        starts.insert(0, 0);
    }
    starts
}

/// Labelary advances the resident bitmap fonts by a per-font cell step that is
/// wider than the coded cell width (measured over 9-gap `HHHHHHHHHH` runs at
/// 1x and 2x against Labelary; 2x confirms the step scales linearly). The
/// substitute face's cell advance equals the width parameter, so the
/// calibrated multiplier must land the 10th glyph at start + 9 × advance.
#[test]
fn bitmap_font_advance_matches_labelary_cell_step() {
    // (font, cell advance in dots at 1x)
    let cases = [
        ("A", 6),
        ("B", 9),
        ("C", 12),
        ("D", 12),
        ("E", 20),
        ("F", 16),
        ("H", 19),
    ];
    for (font, adv) in cases {
        let zpl = format!("^XA^CI28^PW799^FO50,60^A{font}N^FDHHHHHHHHHH^FS^XZ");
        let img = decode_png(&render_helpers::render_zpl_to_png(
            &zpl,
            render_helpers::unit_options(),
        ));
        let starts = ink_run_starts(&img, 40, 130);
        assert_eq!(
            starts.len(),
            10,
            "^A{font}: expected 10 H runs, got {starts:?}"
        );
        let span = starts[9] - starts[0];
        assert!(
            (span as i64 - 9 * adv).abs() <= 1,
            "^A{font}: H run span {span}px != 9 × {adv} advance"
        );
    }
}

/// Labelary's bitmap-font zeros are not uniform: E (and A/B/D/H) measure
/// clean, so the DejaVu substitute's center dot must be removed there; C
/// carries a 2x2 interior dot in the reference bitmaps, so the substitute's
/// dot must STAY. Pin both directions via the middle row of a rendered `0`:
/// two ink runs (the ring's sides) for E, three (walls + dot) for C.
#[test]
fn bitmap_font_zero_dot_policy_matches_labelary() {
    for (font, expected_runs) in [("E", 2), ("C", 3)] {
        let zpl = format!("^XA^CI28^PW799^FO50,60^A{font}N^FD0^FS^XZ");
        let img = decode_png(&render_helpers::render_zpl_to_png(
            &zpl,
            render_helpers::unit_options(),
        ));
        let ys: Vec<u32> = (0..img.height())
            .filter(|&y| (0..img.width()).any(|x| img.get_pixel(x, y)[0] < 128))
            .collect();
        assert!(!ys.is_empty(), "font {font}: no zero rendered");
        let mid = ys[ys.len() / 2];
        let runs = ink_run_starts(&img, mid, mid + 1);
        assert_eq!(
            runs.len(),
            expected_runs,
            "font {font} zero's middle row shows {} ink runs, expected {expected_runs}",
            runs.len()
        );
    }
}

#[test]
fn canvas_dimensions_tolerate_float_roundoff_and_keep_fractional_dots() {
    for (mm, dpmm, expected) in [
        (7.0 / 24000.0, 24000, 7),
        (13.0 / 24.0, 24, 13),
        (1.000001, 8, 9),
        (1.01, 8, 9),
    ] {
        let png = render_label(
            &empty_label(),
            DrawerOptions {
                label_width_mm: mm,
                label_height_mm: mm,
                dpmm,
                ..Default::default()
            },
        );
        assert_eq!(decode_png(&png).dimensions(), (expected, expected));
    }
}

#[test]
fn dpl_preview_uses_the_requested_density_for_bar_height() {
    let source = b"\x02L\rD11\r1a6210000000050590PCS\rE\r";
    for (dpmm, x, height) in [(8, 102, 203), (12, 152, 305)] {
        let png = render_helpers::render_dpl_to_png(
            source,
            DrawerOptions {
                dpmm,
                label_width_mm: 50.0,
                label_height_mm: 50.0,
                ..Default::default()
            },
        );
        let image = image::load_from_memory(&png).unwrap().to_luma8();
        let first_row = image.height() - height;
        assert_eq!(image.get_pixel(x, first_row - 1)[0], 255);
        assert_eq!(image.get_pixel(x - 1, first_row)[0], 255);
        assert!((first_row..image.height()).all(|y| image.get_pixel(x, y)[0] == 0));
    }
}

#[test]
fn bottom_anchored_ink_is_clipped_at_the_top_without_moving_the_field() {
    // The order's first Code 39 starts 52 dots above the short canvas.
    // A shorter page must show the same bottom rows for text, bars and boxes.
    let source = include_bytes!("../testdata/unit/dpl_real_manual_order.dpl");
    let label = labelize::DplParser::with_dpi(300)
        .parse(source)
        .unwrap()
        .remove(0);
    let options = |height| DrawerOptions {
        antialias: false,
        dpmm: 12,
        label_width_mm: 944.0 / 12.0 - 1e-6,
        label_height_mm: f64::from(height) / 12.0 - 1e-6,
        ..Default::default()
    };
    let check = |render: &dyn Fn(i32) -> Vec<u8>| {
        let tall = image::load_from_memory(&render(1500)).unwrap().to_luma8();
        for height in [1358, 1000] {
            let actual = image::load_from_memory(&render(height)).unwrap().to_luma8();
            let expected =
                image::imageops::crop_imm(&tall, 0, 1500 - height as u32, 944, height as u32);
            assert!(
                actual == expected.to_image(),
                "clipped page height {height}"
            );
            if height == 1358 {
                assert_eq!(actual.get_pixel(360, 0)[0], 0);
                assert_eq!(actual.get_pixel(360, 97)[0], 0);
                assert_eq!(actual.get_pixel(360, 98)[0], 255);
            }
        }
    };
    check(&|height| render_helpers::render_label_to_png(&label, options(height)));
    #[cfg(feature = "vector")]
    check(&|height| {
        labelize::LabelScene::new(&label, options(height))
            .unwrap()
            .to_png(labelize::ScenePngOptions {
                antialias: false,
                ..Default::default()
            })
            .unwrap()
    });
}

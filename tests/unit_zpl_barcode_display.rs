//! Check ink inside each barcode field. Whole-page limits can miss a
//! single lost check digit or a caption on the wrong side of the symbol.
use image::{imageops, GrayImage};
use labelize::{render_png_with_output, Language, OutputMode, OutputOptions, RenderOptions};

const MODES: &[OutputMode] = &[
    OutputMode::Raster,
    #[cfg(feature = "vector")]
    OutputMode::Vector,
];

fn render(fields: &str, width: u32, height: u32, dpmm: i32, mode: OutputMode) -> GrayImage {
    let job = format!("^XA{fields}^XZ");
    let png = render_png_with_output(
        job.as_bytes(),
        RenderOptions {
            language: Some(Language::Zpl),
            width_mm: Some(f64::from(width) / f64::from(dpmm)),
            height_mm: Some(f64::from(height) / f64::from(dpmm)),
            dpmm,
            ..Default::default()
        },
        OutputOptions {
            mode,
            ..Default::default()
        },
    )
    .unwrap_or_else(|err| panic!("{fields} {mode:?} {err}"));
    image::load_from_memory(&png.bytes).unwrap().into_luma8()
}

fn bounds(image: &GrayImage) -> [u32; 4] {
    let mut b = [image.width(), image.height(), 0, 0];
    for (x, y, _) in image.enumerate_pixels().filter(|(_, _, p)| p[0] < 128) {
        b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
    }
    assert!(b[0] < b[2] && b[1] < b[3], "empty barcode or caption");
    b
}

fn strip(page: &GrayImage, index: u32, height: u32) -> GrayImage {
    imageops::crop_imm(page, 0, index * height, page.width(), height).to_image()
}

#[test]
fn rotations_keep_the_entire_ink_pattern_including_checks_and_guards() {
    // Each of the four fields uses its own orientation at the same origin.
    // Check the complete rotated mask independently of the placement tests.
    for (spec, data) in [
        ("B0@,3,N,300", "42"),
        ("B1@,N,60,Y,N", "12-34"),
        ("B2@,60,Y,Y,Y", "12345"),
        ("B3@,Y,60,Y,N", "AB-12"),
        ("B4@,4,A,A", "AB12"),
        ("B5@,60,Y,Y", "12345678901"),
        ("B7@,5,2,4,8,N", "LOT-123"),
        ("B8@,60,Y,Y", "9638507"),
        ("B9@,60,Y,N,N", "2300000451"),
        ("BA@,60,Y,N,Y", "ABC-12"),
        ("BB@,8,Y,8,2,F", "BLOCK42"),
        ("BC@,60,Y,N,N,A", "12345678"),
        ("BC@,60,Y,Y,N,D", "(01)09501101530003"),
        ("BE@,60,Y,N", "400638133393"),
        ("BF@,3,0", "ABC"),
        ("BI@,60,Y,N", "12345"),
        ("BJ@,60,Y,Y", "12345"),
        ("BK@,N,60,Y,N,B,D", "B1234D"),
        ("BL@,60,Y", "abc12"),
        ("BM@,D,60,Y,N,Y", "6"),
        ("BO@,3,N,102", "ABC"),
        ("BP@,Y,60,Y,Y", "1abc"),
        ("BR@,3,2,1", "0123456789012"),
        ("BR@,8,2", "2300000451|101234567"),
        ("BS@,60,Y,N", "1234"),
        ("BS@,60", "03"),
        ("BT@", "123456,SERIAL12"),
        ("BU@,60,Y,N,N", "01234567890"),
        ("BX@,4,200", "LOT-42"),
        ("BZ@,60,Y,N,0", "12345"),
        ("BZ@,60,Y,Y,3", "01234567094987654321"),
    ] {
        let mut fields = String::from("^BY2,2.5,60");
        for (i, o) in ["N", "R", "I", "B"].iter().enumerate() {
            fields.push_str(&format!(
                "^FO60,{}^{}^FD{data}^FS",
                i * 416 + 60,
                spec.replace('@', o)
            ));
        }
        let page = render(&fields, 416, 4 * 416, 8, OutputMode::Raster);
        #[cfg(feature = "vector")]
        let scene = render(&fields, 416, 4 * 416, 8, OutputMode::Vector);
        let crop = |i| {
            let field = strip(&page, i, 416);
            let [x, y, r, b] = bounds(&field);
            assert!(x > 0 && y > 0 && r < 416 && b < 416, "clipped {spec} {i}");
            // The scene rasterizes the rotated outlines in device space.
            // Curved letter edges can straddle a neighboring dot.
            #[cfg(feature = "vector")]
            for (actual, expected) in bounds(&strip(&scene, i, 416)).into_iter().zip([x, y, r, b]) {
                assert!(actual.abs_diff(expected) <= 1, "{spec} vector rotation {i}");
            }
            imageops::crop_imm(&field, x, y, r - x, b - y).to_image()
        };
        let n = crop(0);
        for (i, expected) in [
            (1, imageops::rotate90(&n)),
            (2, imageops::rotate180(&n)),
            (3, imageops::rotate270(&n)),
        ] {
            assert!(crop(i) == expected, "{spec} rotation {i}");
        }
    }
}

#[test]
fn fixed_orientation_matrix_codes_ignore_default_rotation() {
    for cmd in ["BQN,2,4^FDQA,SKU123", "BD4^FDSKU123"] {
        let page = render(
            &format!("^FO40,40^{cmd}^FS^FWR^FO40,300^{cmd}^FS"),
            300,
            520,
            8,
            OutputMode::Raster,
        );
        let normal = strip(&page, 0, 260);
        assert!(normal.contains(&0));
        assert!(normal == strip(&page, 1, 260), "{cmd}");
    }
}

#[test]
fn upc_check_flag_removes_only_the_printed_check_cell() {
    for (kind, input, modules, above_x) in
        [("BU", "01234567890", 95, 76), ("B9", "2300000451", 51, 42)]
    {
        for pitch in [1, 2, 3, 8] {
            let fields = ["Y,N", "Y,N,N", "Y,Y,Y", "Y,Y,N", "N,N,Y", "N,Y,N"]
                .iter()
                .enumerate()
                .map(|(i, flags)| {
                    format!(
                        "^FO100,{}^BY{pitch}^{kind}N,60,{flags}^FD{input}^FS",
                        i * 240 + 100
                    )
                })
                .collect::<String>();
            for &mode in MODES {
                let page = render(&fields, 200 + modules * pitch, 240 * 6, 8, mode);
                let bars = strip(&page, 4, 240);
                assert!(bars == strip(&page, 5, 240));
                assert_eq!(bounds(&bars), [100, 100, 100 + modules * pitch, 173]);
                for i in [0, 2] {
                    let show = strip(&page, i, 240);
                    let hide = strip(&page, i + 1, 240);
                    let mut changed = 0;
                    for (x, y, pixel) in show.enumerate_pixels() {
                        let other = hide.get_pixel(x, y);
                        if pixel != other {
                            changed += 1;
                            assert!(pixel[0] < other[0]);
                            let in_cell = if i == 0 {
                                y >= 160 && x >= 100 + modules * pitch
                            } else {
                                y < 100
                                    && (100 + above_x * pitch..100 + (above_x + 7) * pitch)
                                        .contains(&x)
                            };
                            assert!(in_cell, "{kind} {pitch} {i} at {x},{y}");
                        }
                        if (100..160).contains(&y) {
                            assert_eq!(pixel, bars.get_pixel(x, y));
                        }
                    }
                    assert!(changed > 0 && hide != bars, "{kind} {pitch} {i} {mode:?}");
                }
            }
        }
    }
}

#[test]
fn retail_font_tracks_printhead_density_and_module_pitch() {
    // Ink height of the outer UPC-A zero and the two add-on zeros.
    // The measurements straddle the OCR-B thresholds at each density.
    for (dpmm, pitch, expected) in [
        (6, 1, 7),
        (6, 2, 16),
        (6, 8, 33),
        (8, 2, 14),
        (8, 3, 21),
        (8, 8, 44),
        (12, 4, 29),
        (12, 5, 32),
        (12, 8, 63),
        (24, 8, 58),
        (24, 9, 63),
    ] {
        let fields =
            format!("^BY{pitch}^FO120,20^BUN,50,Y,N^FD00000000000^FS^FO120,265^BSN,40^FD00^FS");
        for &mode in MODES {
            let page = render(&fields, 1100, 320, dpmm, mode);
            let outside = imageops::crop_imm(&page, 0, 70, 120, 90).to_image();
            let supplement = imageops::crop_imm(&page, 0, 170, 360, 95).to_image();
            for caption in [outside, supplement] {
                let [_, top, _, bottom] = bounds(&caption);
                assert!(
                    (bottom - top).abs_diff(expected) <= 1,
                    "{dpmm} dpmm pitch {pitch} {mode:?} height {}",
                    bottom - top
                );
            }
        }
    }
}

#[test]
fn primary_height_is_fixed_for_retail_and_in_dots_for_gs1_128() {
    for (variant, data, modules) in [
        (7, "01234567890", 74),
        (8, "2300000451", 74),
        (9, "400638133393", 74),
        (10, "9638507", 60),
        (11, "0109501101530003", 0),
        (12, "0109501101530003", 0),
    ] {
        for pitch in [1, 3] {
            let fields = format!("^FO40,40^BRN,{variant},{pitch},1,53^FD{data}^FS^FO40,340^BRN,{variant},{pitch},1,12^FD{data}^FS");
            let page = render(&fields, 700, 600, 8, OutputMode::Raster);
            for (i, height) in [53, 12].into_iter().enumerate() {
                let [left, top, _, bottom] = bounds(&strip(&page, i as u32, 300));
                assert_eq!(left, 40 + pitch * if modules == 0 { 10 } else { 7 });
                assert_eq!(top, 40);
                assert_eq!(
                    bottom - top,
                    if modules == 0 {
                        height
                    } else {
                        pitch * modules
                    }
                );
            }
        }
    }
}

#[test]
fn caption_switches_select_the_requested_side_without_changing_bars() {
    // Each entry has a different parameter list. Omit the field height
    // to exercise ^BY inheritance on the same labels.
    for (spec, data) in [
        ("B1N,N,,@", "12-34"),
        ("B2N,,@,Y", "12345"),
        ("B3N,Y,,@", "AB-12"),
        ("B4N,5,@,A", "AB12"),
        ("B5N,,@", "12345678901"),
        ("B8N,,@", "9638507"),
        ("B9N,,@,Y", "2300000451"),
        ("BAN,,@,Y", "ABC-12"),
        ("BCN,,@,N,A", "12345678"),
        ("BCN,,@,N,D", "(01)09501101530003"),
        ("BEN,,@", "400638133393"),
        ("BIN,,@", "12345"),
        ("BJN,,@", "12345"),
        ("BKN,N,,@,B,D", "B1234D"),
        ("BLN,,@", "abc12"),
        ("BMN,D,,@,Y", "6"),
        ("BPN,Y,,@", "1abc"),
        ("BSN,,@", "3"),
        ("BSN,,@", "12345"),
        ("BUN,,@,Y", "01234567890"),
        ("BZN,,@,0", "12345"),
        ("BZN,,@,1", "12345678901"),
        ("BZN,,@,3", "01234567094987654321"),
    ] {
        let values: &[&str] = if spec.starts_with("B4") {
            &["A", "B", "N"]
        } else if spec.starts_with("BL") {
            // LOGMARS has only a placement flag. Its line is mandatory.
            &["Y", "N"]
        } else {
            &["Y,Y", "Y,N", "N,N", "N,Y"]
        };
        let mut fields = String::from("^BY2,2.5,60");
        for (i, value) in values.iter().enumerate() {
            fields.push_str(&format!(
                "^FO64,{}^{}^FD{data}^FS",
                i * 200 + 72,
                spec.replace('@', value)
            ));
        }
        for &mode in MODES {
            let page = render(&fields, 512, 200 * values.len() as u32, 8, mode);
            let above = strip(&page, 0, 200);
            let below = strip(&page, 1, 200);
            let [_, top, _, bottom] = bounds(&above);
            let [_, start, _, end] = bounds(&below);
            assert!(
                top < start && end > bottom,
                "{spec} {mode:?} {top} {start} {bottom} {end}"
            );
            assert_eq!(start, 72, "{spec}");
            if !spec.starts_with("B4") {
                assert!(bottom >= start + 60, "{spec}");
            }
            // The bottom digits of a retail symbol share rows with
            // its long guard bars. Compare the common data-bar area.
            let data_height = if spec.starts_with("B4") {
                bottom - start
            } else {
                60
            };
            let bars = |image: &GrayImage| {
                imageops::crop_imm(image, 0, start, image.width(), data_height).to_image()
            };
            assert!(bars(&above) == bars(&below), "{spec} {mode:?}");
            if values.len() >= 3 {
                let hidden = strip(&page, 2, 200);
                assert_eq!(bounds(&hidden)[1], start, "{spec}");
                assert_eq!(bounds(&hidden)[3], bottom, "{spec}");
                assert!(bars(&hidden) == bars(&above), "{spec} {mode:?}");
                for (x, y, p) in hidden.enumerate_pixels().filter(|(_, _, p)| p[0] == 0) {
                    assert_eq!(above.get_pixel(x, y), p, "{spec}");
                    assert_eq!(below.get_pixel(x, y), p, "{spec}");
                }
                if values.len() == 4 {
                    assert!(hidden == strip(&page, 3, 200), "{spec} {mode:?}");
                }
            }
        }
    }
}

#[test]
fn reverse_print_preserves_retail_guards_captions_and_composite_patterns() {
    for (cmd, data) in [
        ("BUN,60,Y,N,N", "01234567890"),
        ("B9N,60,Y,Y,N", "234510"),
        ("BSN,60,Y,N", "03"),
        ("BEN,60,Y,N", "400638133393"),
        ("B8N,60,Y,Y", "9638507"),
        ("BMN,D,60,Y,Y,Y", "6"),
        ("BRN,8,2", "234510|101234567"),
    ] {
        let field = format!("^BY2^FO55,75^{cmd}^FD{data}^FS");
        // Both output paths perform reverse printing on the source-dot
        // mask. Native vector glyph outlines can cover different edge pixels.
        let mut expected = render(&field, 400, 300, 8, OutputMode::Raster);
        imageops::invert(&mut expected);
        for &mode in MODES {
            let reverse = render(
                &format!("^FO0,0^GB400,300,300^FS^FR{field}"),
                400,
                300,
                8,
                mode,
            );
            assert!(expected == reverse, "{cmd} {mode:?}");
        }
    }
}

#[test]
fn omitted_orientation_height_and_caption_flags_use_field_defaults() {
    for (kind, data, flags) in [
        ("BE", "400638133393", "Y,N"),
        ("B8", "9638507", "Y,N"),
        ("BU", "01234567890", "Y,N,Y"),
        ("B9", "02345109", "Y,N,Y"),
        ("BS", "123", "Y,Y"),
    ] {
        let inherited = format!("^FWR^BY3,2,65^FO120,40^{kind}^FD{data}");
        let explicit = format!("^BY3^FO120,40^{kind}R,65,{flags}^FD{data}^FS");
        let a = render(&inherited, 240, 360, 8, OutputMode::Raster);
        let b = render(&explicit, 240, 360, 8, OutputMode::Raster);
        assert!(a == b && a.contains(&0), "{kind}");
    }
}

#[test]
fn composite_checks_and_number_systems_are_validated_before_printing() {
    for field in [
        "^BRN,8,2^FD02345100",
        "^BRN,8,2^FD02345100|101234567",
        "^BRN,8,2^FD023451099|101234567",
        "^BRN,8,2^FD023000004510|101234567",
        "^BRN,7,2^FD012345678955|101234567",
        "^BRN,10,2^FD96385070",
        "^B9N,70^FD9234510",
        "^B9N,70^FD023451099",
    ] {
        let job = format!("^XA^FO40,30{field}^FS^XZ");
        assert!(
            labelize::render_png(job.as_bytes(), RenderOptions::default()).is_err(),
            "{field}"
        );
    }
}

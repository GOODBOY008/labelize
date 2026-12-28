//! Dot-level checks for field anchors. Reference coordinates are from
//! synthetic Labelary captures at 8 dpmm, with exclusive right/bottom edges.
use image::GrayImage;
use labelize::{render_label_with_output, DrawerOptions, OutputMode, OutputOptions, ZplParser};

const MODES: &[OutputMode] = &[
    OutputMode::Raster,
    #[cfg(feature = "vector")]
    OutputMode::Vector,
];

fn render(fields: &str, mode: OutputMode) -> GrayImage {
    let job = format!("^XA{fields}^FS^XZ");
    let pages = ZplParser::new().parse(job.as_bytes()).unwrap();
    let png = render_label_with_output(
        &pages[0],
        DrawerOptions {
            label_width_mm: 55.0,
            label_height_mm: 55.0,
            ..Default::default()
        },
        OutputOptions {
            mode,
            ..Default::default()
        },
        false,
    )
    .unwrap();
    image::load_from_memory(&png).unwrap().into_luma8()
}

fn bounds(image: &GrayImage) -> [u32; 4] {
    let mut b = [image.width(), image.height(), 0, 0];
    for (x, y, _) in image.enumerate_pixels().filter(|(_, _, p)| p[0] < 128) {
        b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
    }
    assert!(b[0] < b[2] && b[1] < b[3], "empty field");
    b
}

#[test]
fn centered_blocks_measure_the_word_separator_only_when_present_or_available() {
    for &mode in MODES {
        let start = |width, gap, text: &str| {
            let field = format!("^FO10,40^A0N,60^FPH,{gap}^FB{width},2,0,C^FD{text}");
            bounds(&render(&field, mode))[0]
        };
        // Same half-space shift as in the 500-dot example, on a smaller page.
        let plain = start(250, 0, "Centred");
        assert!(plain.abs_diff(36) <= 1);
        assert_eq!(start(250, 0, "Centred\\&"), plain + 9);
        assert_eq!(start(250, 0, "Centred \\&"), plain);
        assert_eq!(start(250, 0, "Centred "), plain);
        assert_eq!(start(250, 0, "Centred  "), plain - 9);
        assert_eq!(start(195, 0, "Centred"), start(195, 0, "Centred\\&"));
        assert_eq!(start(250, 4, "Centred\\&"), start(250, 4, "Centred") + 11);
        assert_eq!(start(250, 0, "A B"), start(250, 0, "A  B") + 9);
        let marked = render(
            "^CI27^FO0,40^A0N,65,55^FB408,1,0,C^FH^FDPRIORITY MAIL_AE",
            mode,
        );
        assert!(bounds(&marked)[0].abs_diff(14) <= 1);
        for orientation in ['N', 'R', 'I', 'B'] {
            let block = format!("^FO60,80^A0{orientation},60^FB250,1,0,C^FDCentred");
            let plain = bounds(&render(&block, mode));
            let hard = bounds(&render(&format!("{block}\\&"), mode));
            let delta = (
                hard[0] as i32 - plain[0] as i32,
                hard[1] as i32 - plain[1] as i32,
            );
            let expected = match orientation {
                'N' => (9, 0),
                'R' => (0, 9),
                'I' => (-9, 0),
                _ => (0, -9),
            };
            assert_eq!(delta, expected, "{orientation} {mode:?}");
        }
    }
}

#[test]
fn bitmap_letters_use_their_body_matrix_and_share_regular_outlines() {
    for &mode in MODES {
        let b = render("^FO20,20^ABN,33,21^FDFont B 123", mode);
        let [left, _, right, _] = bounds(&b);
        assert_eq!((left, right - left), (20, 265));
        for orientation in ['N', 'R', 'I', 'B'] {
            let sample = |face| {
                render(
                    &format!("^FO80,80^A{face}{orientation},36,20^FDRegular 123"),
                    mode,
                )
            };
            assert!(sample('C') == sample('D'), "{orientation} {mode:?}");
        }
        let high = render("^FO20,20^ACN,300,20^FDx", mode);
        assert!(high == render("^FO20,20^ACN,180,20^FDx", mode));
    }
}

#[test]
fn right_justified_text_uses_the_displayed_width_or_the_baseline_end() {
    // Substitute letter outlines can differ by a few dots at the edges.
    for &mode in MODES {
        for (field, expected) in [
            ("^FT220,220,1^A0N,40^FDWord", [136, 190, 218, 221]),
            ("^FT220,220,1^A0R,40^FDWord", [219, 136, 250, 218]),
            ("^FT220,220,1^A0I,40^FDWord", [221, 219, 303, 250]),
            ("^FT220,220,1^A0B,40^FDWord", [190, 221, 221, 303]),
            ("^FO220,220,1^A0R,40^FDWord", [189, 221, 220, 303]),
            ("^FO220,220,1^A0B,40^FDWord", [180, 221, 211, 303]),
            ("^FWN,1^FT220,220^A0,40^FDWord", [136, 190, 218, 221]),
            ("^FWN,1^FT220,220,0^A0,40^FDWord", [221, 190, 303, 221]),
            (
                "^FT220,220,1^A0R,40^TBR,110,80^FDWord",
                [269, 136, 300, 218],
            ),
            (
                "^FT220,220,1^A0I,40^TBI,110,80^FDWord",
                [222, 269, 304, 300],
            ),
            (
                "^FT220,220,1^A0B,40^TBB,110,80^FDWord",
                [140, 222, 171, 304],
            ),
        ] {
            let actual = bounds(&render(field, mode));
            assert!(
                actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 3),
                "{field} {mode:?}: {actual:?}"
            );
        }
    }
}

#[test]
fn right_justification_uses_the_page_edge_or_the_rotated_baseline() {
    for &mode in MODES {
        for (orientation, origin, typeset) in [
            ('N', [62, 220, 220, 280], [62, 160, 220, 220]),
            ('R', [160, 220, 220, 378], [220, 62, 280, 220]),
            ('I', [62, 220, 220, 280], [220, 220, 378, 280]),
            ('B', [160, 220, 220, 378], [160, 220, 220, 378]),
        ] {
            for (command, expected) in [("FO", origin), ("FT", typeset)] {
                let field = format!("^{command}220,220,1^BY2^BC{orientation},60,N^FD1234");
                assert_eq!(bounds(&render(&field, mode)), expected, "{field} {mode:?}");
            }
        }
        for (field, expected) in [
            ("^FWN,1^FT220,220^BXN,5,200^FDDATA", [160, 160, 220, 220]),
            ("^FO220,220,1^BXN,5,200^FDDATA", [160, 220, 220, 280]),
            ("^FWN,1^FO220,220,0^BXN,5,200^FDDATA", [220, 220, 280, 280]),
            // The 21-module QR occupies 24 modules in the field, without the quiet zone.
            ("^FT220,220,1^BQN,2,4^FDQA,ABC", [124, 124, 208, 208]),
            ("^FO220,220,1^GFA,4,4,2,FFFFFFFF", [204, 220, 220, 222]),
            ("^FWN,1^FT220,220^GFA,4,4,2,FFFFFFFF", [204, 218, 220, 220]),
            (
                "~DGR:T.GRF,2,2,FFFF^FT220,220,1^XGR:T.GRF,3,2",
                [172, 218, 220, 220],
            ),
            ("^FO5,10,1^GFA,2,2,2,FFFF", [0, 10, 16, 11]),
            (
                "^DFR:B.ZPL^FS^FT220,220,1^BY2^BCN,60,N^FN1^FS^XZ\
                 ^XA^XFR:B.ZPL^FS^FN1^FD1234",
                [62, 160, 220, 220],
            ),
        ] {
            assert_eq!(bounds(&render(field, mode)), expected, "{field} {mode:?}");
        }
        // Compare entire outlines against the equivalent unanchored field
        // so each backend uses its own curve and stroke rasterization.
        for (anchor, origin, shape) in [
            ("^FO220,220,1", "^FO120,220", "^GB100,50,3"),
            ("^FT220,220,1", "^FO160,160", "^GC60,3"),
            ("^FWN,1^FT220,220", "^FO120,170", "^GE100,50,3"),
            ("^FT220,220,1", "^FO120,170", "^GD100,50,3"),
        ] {
            let actual = render(&format!("{anchor}{shape}"), mode);
            let expected = render(&format!("{origin}{shape}"), mode);
            assert!(actual == expected, "{shape} {mode:?}");
        }
    }
}

#[test]
fn off_page_field_starts_move_to_the_edge_but_reverse_advances_clip() {
    for &mode in MODES {
        for (field, expected) in [
            ("^FO50,140,1^BY2^BCN,80,N^FD1234", [0, 140, 158, 220]),
            ("^FO50,260,1^BXN,8,200^FD1234", [0, 260, 80, 340]),
            ("^FO30,30,1^BY2^BCR,80,N^FD1234", [0, 30, 30, 188]),
            ("^FO30,30,1^BY2^BCI,80,N^FD1234", [0, 30, 30, 110]),
            ("^FO30,30,1^BY2^BCB,80,N^FD1234", [0, 30, 80, 188]),
            ("^FT30,30,1^BY2^BCN,80,N^FD1234", [0, 0, 158, 80]),
            ("^FT30,30,1^BY2^BCR,80,N^FD1234", [30, 0, 110, 158]),
            ("^FT30,30,1^BY2^BCI,80,N^FD1234", [30, 30, 188, 110]),
            ("^FT30,30,1^BY2^BCB,80,N^FD1234", [0, 30, 80, 188]),
            ("^FT30,30^BY2^BCI,80,N^FD1234", [0, 30, 30, 110]),
            ("^FT30,30^BY2^BCB,80,N^FD1234", [0, 0, 80, 30]),
            // A QR field also includes three modules of byte padding.
            ("^FT30,30,1^BQN,2,5^FDQA,1234", [0, 0, 90, 90]),
            ("^FT5,1,1^GFA,4,4,2,FFFFFFFF", [0, 0, 16, 2]),
            ("~DGR:T.GRF,2,2,FFFF^FT5,1,1^XGR:T.GRF,3,2", [0, 0, 48, 2]),
        ] {
            assert_eq!(bounds(&render(field, mode)), expected, "{field} {mode:?}");
        }
        for (anchor, origin, content) in [
            ("^FO50,20,1", "^FO0,20", "^GB200,60,4"),
            ("^FT300,30", "^FO300,0", "^GB200,60,4"),
            ("^FT30,30,1", "^FO0,0", "^GC80,4"),
            ("^FT30,30,1", "^FO0,0", "^GE100,80,4"),
            ("^FT30,30,1", "^FO0,0", "^GD100,80,4"),
            ("^FT30,30,1", "^FO0,0", "^BY2^BCN,80,N^FD1234"),
            ("^FO50,260,1", "^FO0,260", "^BXN,8,200^FD1234"),
        ] {
            let actual = render(&format!("{anchor}{content}"), mode);
            let expected = render(&format!("{origin}{content}"), mode);
            assert!(actual == expected, "{anchor}{content} {mode:?}");
        }
    }
}

#[test]
fn right_anchored_qr_applies_label_offsets_before_clipping_and_byte_padding() {
    for &mode in MODES {
        let qr = "^BQN,2,5^FDQA,1234";
        // 21 modules occupy 105 dots. The three modules of byte padding
        // still clip 15 dots on the left after clamping the anchor.
        let original = render(&format!("^FT30,150,1{qr}"), mode);
        assert_eq!(bounds(&original), [0, 30, 90, 135]);
        let lower = render(&format!("^FT30,151,1{qr}"), mode);
        assert_eq!(bounds(&lower), [0, 31, 90, 136]);
        for field in [
            format!("^LT1^FT30,150,1{qr}"),
            format!("^FT30,150,1{qr}^FS^LT1"),
            format!("^DFR:Q.ZPL^FS^FT30,150,1{qr}^FS^XZ^XA^LT1^XFR:Q.ZPL"),
            "^DFR:V.ZPL^FS^FT30,150,1^BQN,2,5^FN1^FS^XZ^XA^LT1^XFR:V.ZPL^FS^FN1^FDQA,1234"
                .to_owned(),
        ] {
            assert!(render(&field, mode) == lower, "{field} {mode:?}");
        }
        for (start, shift, expected) in [(130, 20, 110), (30, -40, 70), (30, -100, 130)] {
            let shifted = render(&format!("^LS{shift}^FT{start},150,1{qr}"), mode);
            let direct = render(&format!("^FT{expected},150,1{qr}"), mode);
            assert!(shifted == direct, "shift {shift} from {start}, {mode:?}");
        }
    }
}

#[test]
fn automatic_typesetting_continues_from_the_opposite_end_of_right_aligned_fields() {
    for &mode in MODES {
        let first = "^FT220,220,1^GSN,40,40^FDA^FS";
        let automatic = render(&format!("{first}^FT^A0N,40^FDX"), mode);
        let positioned = render(&format!("{first}^FT168,220^A0N,40^FDX"), mode);
        assert!(automatic == positioned);
        let reverse = render("^FT220,220,1^A0N,40^FPR^FDWord^FS^FT^A0N,90^FDX", mode);
        // The taller X exposes the continuation point above the first field.
        let above = image::imageops::crop_imm(&reverse, 0, 0, 440, 175).to_image();
        assert!(bounds(&above)[0].abs_diff(246) <= 2);
    }
}

#[test]
fn retail_baseline_excludes_guards_and_keeps_captions_with_bars() {
    for (kind, data, width) in [
        ("BE", "123456789012", 190),
        ("B8", "1234567", 134),
        ("BU", "12345678901", 190),
        ("B9", "0123456", 102),
    ] {
        // Compare against the equivalent top-left data-bar origin. Guards
        // project beyond the 60-dot data area in every rotation.
        for (orientation, x, y) in [
            ('N', 220, 160),
            ('R', 220, 220),
            ('I', 220 - width, 220),
            ('B', 160, 220 - width),
        ] {
            let field = format!("^BY2^{kind}{orientation},60,Y^FD{data}");
            let a = render(&format!("^FT220,220{field}"), OutputMode::Raster);
            let b = render(&format!("^FO{x},{y}{field}"), OutputMode::Raster);
            assert!(a == b, "typeset origin for {field}");
        }
    }
}

#[test]
fn retail_bars_crossing_the_baseline_match_the_encoded_digits() {
    // Black module indices below the baseline, read from the reference.
    // Changing the UPC-A number system and check digit changes both ends.
    let cases: &[(&str, &str, u32, &[u32])] = &[
        ("BE", "123456789012", 95, &[0, 2, 46, 48, 92, 94]),
        ("B8", "1234567", 67, &[0, 2, 32, 34, 64, 66]),
        ("B9", "0425261", 51, &[0, 2, 46, 48, 50]),
        (
            "BU",
            "12345678901",
            95,
            &[0, 2, 5, 6, 9, 46, 48, 85, 86, 88, 89, 92, 94],
        ),
        (
            "BU",
            "01234567890",
            95,
            &[0, 2, 6, 7, 9, 46, 48, 85, 88, 89, 90, 92, 94],
        ),
    ];
    for &mode in MODES {
        for &(kind, data, modules, extended) in cases {
            let field = format!("^FT220,220,1^BY2^{kind}N,60,N^FD{data}");
            let bars = render(&field, mode);
            let left = 220 - 2 * modules;
            assert_eq!(bounds(&bars), [left, 160, 220, 233], "{field} {mode:?}");
            let last_data_row = bars.rows().nth(219).unwrap();
            assert!(last_data_row.filter(|p| p[0] == 0).count() > extended.len() * 2);
            for y in 220..233 {
                for x in left..220 {
                    let expected = if extended.contains(&((x - left) / 2)) {
                        0
                    } else {
                        255
                    };
                    assert_eq!(
                        bars.get_pixel(x, y)[0],
                        expected,
                        "{field} {mode:?} ({x}, {y})"
                    );
                }
            }
        }
    }
}

#[test]
fn stacked_databar_has_full_height_data_rows_and_scans() {
    use anyd::{codes::databar::scan, GrayFrame};
    for &mode in MODES {
        for (args, heights, payload) in [
            ("3,2", &[10, 2, 14][..], "01234567890128"),
            ("4,2", &[66, 2, 2, 2, 66], "01234567890128"),
            ("6,2,1,1,4", &[68, 2, 2, 2, 68], "0123456789012"),
            ("6,2,2,1,4", &[68, 2, 2, 2, 68], "0123456789012"),
            ("6,2,1,1,10", &[68], "0123456789012"),
            (
                "6,2,1,1,2",
                &[68, 2, 2, 2, 68, 2, 2, 2, 68],
                "0123456789012",
            ),
            ("3,3,2", &[15, 6, 21], "01234567890128"),
            ("4,1,2", &[33, 2, 2, 2, 33], "01234567890128"),
        ] {
            let field = format!("^FO20,20^BRN,{args}^FD0123456789012");
            let image = render(&field, mode);
            let [_, top, right, bottom] = bounds(&image);
            assert_eq!(top, 20);
            let rows: Vec<_> = image
                .as_raw()
                .chunks_exact(image.width() as usize)
                .collect();
            let actual: Vec<_> = rows[top as usize..bottom as usize]
                .chunk_by(|a, b| a == b)
                .map(|group| group.len())
                .collect();
            assert_eq!(actual, heights, "{field} {mode:?}");
            let crop = image::imageops::crop_imm(&image, 0, 0, right + 20, bottom + 20).to_image();
            let frame =
                GrayFrame::new(&crop, crop.width() as usize, crop.height() as usize).unwrap();
            let hits = scan(&frame, &Default::default());
            assert!(
                hits.iter()
                    .any(|hit| hit.payload_bytes() == payload.as_bytes()),
                "{field} {mode:?}: {hits:?}"
            );
        }
    }
}

#[test]
fn initial_glyph_strokes_are_solid_and_counters_stay_clear() {
    // Sample inside strokes and in the open spaces between them, away from
    // antialiased edges. Each field starts with a problematic integral bearing.
    let image = render(
        "^FO10,10^A0N,96,75^FDHello^FS^FO10,100^A0N,96,150^FDHello^FS\
         ^FO10,190^A0N,40,40^FDTotal^FS^FO10,240^A0N,40,195^FDI^FS\
         ^FO10,300^A0N,96,165^FDl",
        OutputMode::Raster,
    );
    for (x, y) in [(18, 20), (30, 110), (20, 200), (35, 260), (30, 340)] {
        assert_eq!(image.get_pixel(x, y)[0], 0, "stroke at {x},{y}");
    }
    for (x, y) in [(32, 20), (55, 110), (14, 200)] {
        assert_eq!(image.get_pixel(x, y)[0], 255, "gap at {x},{y}");
    }
}

#[test]
fn symbols_anchor_the_whole_cell_and_scale_the_ink_independently() {
    for &mode in MODES {
        for (field, expected) in [
            ("^FO220,120^GSN,40,40^FDA", [220, 120, 250, 150]),
            ("^FT220,220^GSN,60,60^FDC", [220, 148, 277, 178]),
            ("^FT220,220,1^GSN,60,60^FDB", [142, 148, 187, 193]),
            ("^FT220,220,1^GSR,60,60^FDA", [247, 142, 292, 187]),
            ("^FO220,120,1^GSN,24,48^FDD", [168, 120, 216, 144]),
            ("^FT220,220^GSN,48,48^FDE", [220, 172, 264, 220]),
            ("^FT220,220,1^GSN,48,48^FD A", [168, 172, 198, 202]),
            ("^FT220,20^GSN,24,24^FDA", [220, 0, 235, 11]),
        ] {
            assert_eq!(bounds(&render(field, mode)), expected, "{field} {mode:?}");
        }
    }
}

#[test]
fn inverted_block_reserves_empty_lines_and_includes_signed_line_spacing() {
    for &mode in MODES {
        for (data, origin_y, typeset_y) in [
            ("1^FDone", 109, 99),
            ("2^FDone", 149, 139),
            ("4^FDone", 229, 219),
            ("2,-6^FDone", 137, 133),
            ("3,6^FDone", 207, 191),
            ("3,6^FDone\\&two", 161, 145),
            ("3,-46^FDone", 51, 87),
        ] {
            for (command, expected) in [("FO", origin_y), ("FT", typeset_y)] {
                let field = format!("^{command}220,100^A0I,40^FB150,{data}");
                let top = bounds(&render(&field, mode))[1];
                assert!(top.abs_diff(expected) <= 1, "{field} {mode:?}: {top}");
            }
        }
    }
}

#[test]
fn right_justified_reverse_text_uses_the_measured_advance() {
    for &mode in MODES {
        for (text, left, right) in [
            ("^A0N,40^FPR^FDWord", 191, 274),
            ("^A0N,40^FPR^FDHi", 192, 222),
            ("^A0N,40^FPR,8^FDWord", 191, 298),
            ("^A0N,50,30^FPR^FDWWW", 198, 270),
        ] {
            for command in ["FO", "FT"] {
                let field = format!("^{command}220,220,1{text}");
                let [x, _, end, _] = bounds(&render(&field, mode));
                assert!(
                    x.abs_diff(left) <= 2 && end.abs_diff(right) <= 2,
                    "{field} {mode:?}: {x}..{end}"
                );
            }
        }
    }
}

#[test]
fn shaped_text_shares_reverse_and_inverted_block_anchors() {
    for &mode in MODES {
        let reverse = render("^CI28^PA0,0,1,1^FT220,220,1^A0R,40^FPR,4^FDWord", mode);
        let [_, start, _, end] = bounds(&reverse);
        assert!(start.abs_diff(191) <= 2 && end.abs_diff(286) <= 2);
        let block = render("^CI28^PA0,0,1,1^FT220,100^A0I,40^FB140,4^FDone", mode);
        assert!(bounds(&block)[1].abs_diff(219) <= 1);
    }
}

//! Display geometry at 8 dpmm. Use field-sized checks so a displaced line
//! cannot hide inside the white area of a whole-label comparison.
use image::GrayImage;
use labelize::elements::label_element::LabelElement;
use labelize::{render_label_with_output, DrawerOptions, OutputMode, OutputOptions, ZplParser};

const MODES: &[OutputMode] = &[
    OutputMode::Raster,
    #[cfg(feature = "vector")]
    OutputMode::Vector,
];

fn render(fields: &str, mode: OutputMode) -> GrayImage {
    let job = format!("^XA{fields}^FS^XZ");
    let labels = ZplParser::new().parse(job.as_bytes()).unwrap();
    let png = render_label_with_output(
        &labels[0],
        DrawerOptions {
            label_width_mm: 60.0,
            label_height_mm: 60.0,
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

fn bounds(img: &GrayImage, top: u32, bottom: u32) -> [i32; 4] {
    let mut b = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    for (x, y, p) in img.enumerate_pixels() {
        if p[0] < 128 && (top..bottom).contains(&y) {
            let (x, y) = (x as i32, y as i32);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
        }
    }
    assert!(b[0] < b[2], "no ink at rows {top}..{bottom}");
    b
}

fn text_fields(fields: &str) -> Vec<(String, f64, f64, String)> {
    let job = format!("^XA{fields}^FS^XZ");
    ZplParser::new().parse(job.as_bytes()).unwrap()[0]
        .elements
        .iter()
        .filter_map(|e| match e {
            LabelElement::Text(t) => Some((
                t.font.name.clone(),
                t.font.height,
                t.font.width,
                t.text.clone(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn default_dimensions_apply_independently_before_bitmap_magnification() {
    let cases = [
        ("^A0N", "0", 48., 28.),
        ("^A0N,36", "0", 36., 28.),
        ("^A0N,,36", "0", 48., 36.),
        ("^A0N,0,0", "0", 48., 28.),
        ("^A0N,30,44", "0", 30., 44.),
        ("^AAN", "A", 45., 36.),
        ("^ABN,33", "B", 33., 36.),
        ("^ADN,,20", "D", 54., 20.),
        ("^AQN", "Q", 56., 24.),
        ("^AJN,,18", "J", 48., 18.),
    ];
    for (command, name, h, w) in cases {
        let fields = text_fields(&format!("^CF0,48,28^FO5,5{command}^FDABC^FS^FO0,120^FDXYZ"));
        assert_eq!(
            fields[0],
            (name.to_string(), h, w, "ABC".to_string()),
            "{command}"
        );
        assert_eq!(fields[1], ("0".to_string(), 48., 28., "XYZ".to_string()));
    }
    for (command, h, w) in [
        ("^CF0,,18", 18., 18.),
        ("^CF0,38", 38., 38.),
        ("^CFA,,20", 36., 24.),
        ("^CF0", 48., 28.),
    ] {
        let fields = text_fields(&format!("^CF0,48,28{command}^FO1,1^FDX"));
        assert_eq!((fields[0].1, fields[0].2), (h, w), "{command}");
    }
}

#[test]
fn hanging_indent_moves_only_the_following_lines_along_the_reading_axis() {
    for &mode in MODES {
        for prefix in ["", "^CI28^PA0,0,1,1"] {
            for direction in ["^FPH", "^FPV", "^FPR"] {
                for align in ['L', 'C', 'R', 'J'] {
                    let field = |indent| {
                        render(
                            &format!(
                                r"{prefix}^FO240,50^A0N,32,30{direction}^FB200,4,6,{align},{indent}^FDABC\&\&ABC"
                            ),
                            mode,
                        )
                    };
                    let (plain, indented) = (field(0), field(40));
                    let start = |img: &GrayImage, y| bounds(img, y, y + 36)[0];
                    let shift = match (align, direction) {
                        ('L' | 'J', "^FPR") => -40,
                        ('L' | 'J', _) => 40,
                        _ => 0,
                    };
                    assert_eq!(start(&plain, 45), start(&indented, 45));
                    assert_eq!(
                        start(&indented, 121) - start(&plain, 121),
                        shift,
                        "{mode:?} {prefix} {align} {direction}"
                    );
                }
            }
        }
    }
}

#[test]
fn continuation_width_controls_wrapping_even_for_center_and_right_alignment() {
    for &mode in MODES {
        for prefix in ["", "^PA0,0,1,1"] {
            for align in ['L', 'C', 'R', 'J'] {
                let block = |indent| {
                    render(
                        &format!(
                            r"{prefix}^FO45,24^A0N,36,30^FB165,5,3,{align},{indent}^FDAB\&ABC DEF GH"
                        ),
                        mode,
                    )
                };
                assert!(bounds(&block(0), 0, 480)[3] < 100);
                assert!(
                    bounds(&block(32), 0, 480)[3] > 110,
                    "{mode:?} {prefix} {align}"
                );
            }
        }
    }
}

#[test]
fn block_spaces_survive_hex_decoding_and_alignment() {
    for &mode in MODES {
        for block in [
            "^FB300,2,0,L",
            "^FB300,2,0,C",
            "^FB300,2,0,R",
            "^FB300,2,0,J",
            "^TBN,300,90",
        ] {
            let field = |data| render(&format!("^FO60,50^A0N,32,32{block}^FH^FD{data}"), mode);
            let wide = field("A   B");
            assert!(wide == field("A_20_20_20B"));
            let width = |img: &GrayImage| {
                let b = bounds(img, 0, 480);
                b[2] - b[0]
            };
            let delta = width(&wide) - width(&field("A B"));
            assert!((17..=21).contains(&delta), "{block} {mode:?} {delta}");
        }
    }
}

#[test]
fn reverse_blocks_measure_alignment_to_the_left_of_the_origin() {
    for &mode in MODES {
        for prefix in ["", "^CI28^PA0,0,1,1"] {
            for (align, expected) in [('L', 337), ('C', 260), ('R', 176)] {
                let page = render(
                    &format!(r"{prefix}^FO385,45^A0N,32,30^FPR^FB210,3,2,{align}^FDXYZ\&ABC"),
                    mode,
                );
                let left = bounds(&page, 73, 120)[0];
                assert!(
                    left.abs_diff(expected) <= 3,
                    "{mode:?} {prefix} {align} at {left}"
                );
            }
        }
    }
}

#[test]
fn clockwise_blocks_reserve_all_slots_for_bitmap_and_shaped_text() {
    for &mode in MODES {
        for prefix in ["", "^PA0,0,1,1"] {
            for face in ["0", "A", "B", "D", "Q"] {
                let (height, width) = match face {
                    "B" => (33, 21),
                    "Q" => (28, 24),
                    _ => (36, 20),
                };
                for origin in ["FO", "FT"] {
                    let edge = |lines| {
                        let page=render(&format!("{prefix}^{origin}120,100^A{face}R,{height},{width}^FB200,{lines},5,L^FDMilk"),mode);
                        bounds(&page, 0, 480)[2]
                    };
                    let delta = edge(4) - edge(1);
                    let pitch = if face == "Q" { 24 } else { height };
                    assert!(
                        delta.abs_diff(3 * (pitch + 5)) <= 1,
                        "{prefix} {origin} {face} {mode:?} {delta}"
                    );
                }
            }
        }
    }
}

#[test]
fn controls_belong_to_their_own_block_syntax() {
    for (spec, data, value) in [
        ("", r"A\&B", r"A\&B"),
        ("", "A_5C_26B", r"A\&B"),
        ("^FB200,3", r"A\&B", "A\nB"),
        ("^FB200,3", "A_5C_26B", "A\nB"),
        ("^FB200,3", r"A\\&B", r"A\&B"),
        ("^FB200,3", r"A\\B\&C\\D", "A\\B\nC\\D"),
        ("^FB200,3", "A_C2_ADB", "A-B"),
        ("^TBN,200,90", r"A\&B", r"A\&B"),
        ("^TBN,200,90", "A_0DB_0AC_0D_0AD", "A\nB\nC\nD"),
        ("^TBN,200,90", "A<XX>B<< >C_C2_ADD", "AB<CD"),
        ("^TBN,200,90", "A<100", "A<100"),
        ("^FB200,3", "A<XX>B", "A<XX>B"),
    ] {
        let fields = text_fields(&format!("^CI28^FO1,1^A0N,32,29{spec}^FH^FD{data}"));
        assert_eq!(fields[0].3, value, "{spec} {data}");
    }
}

#[test]
fn leading_spaces_indent_text_boxes_but_not_wrapping_field_blocks() {
    for &mode in MODES {
        for prefix in ["", "^PA0,0,1,1"] {
            for (spec, delta) in [("^TBN,240,120", 28), ("^FB240,3", 0)] {
                let start = |s| {
                    bounds(
                        &render(&format!("{prefix}^FO50,50^A0N,32,32{spec}^FD{s}"), mode),
                        0,
                        110,
                    )[0]
                };
                assert!(
                    (start("   ABC") - start("ABC")).abs_diff(delta) <= 1,
                    "{spec} {prefix} {mode:?}"
                );
            }
        }
    }
}

#[test]
fn proportional_matrices_vary_the_advance_and_keep_their_baselines() {
    for &mode in MODES {
        for (face, cap, baseline, pitch) in [
            ('P', 12, 15, 17),
            ('Q', 17, 21, 24),
            ('R', 22, 27, 30),
            ('S', 25, 31, 34),
            ('T', 31, 37, 40),
            ('U', 38, 46, 50),
            ('V', 50, 62, 67),
        ] {
            let sample = |data| {
                bounds(
                    &render(&format!("^FT40,150^A{face}N^FD{data}"), mode),
                    0,
                    480,
                )
            };
            let n = sample("IIIII");
            let w = sample("WWWWW");
            assert!(
                w[2] - w[0] > (n[2] - n[0]) * 2,
                "{face} {mode:?}: {n:?} {w:?}"
            );
            assert!((n[3] - n[1]).abs_diff(cap) <= 1 && n[3].abs_diff(150) <= 1);
            let origin = bounds(
                &render(&format!("^FO40,150^A{face}N^FDIIIII"), mode),
                0,
                480,
            );
            assert!((origin[3] - n[3]).abs_diff(baseline) <= 1);
            let block = bounds(
                &render(&format!(r"^FO40,70^A{face}N^FB400,3,0,L^FDH\&\&H"), mode),
                0,
                480,
            );
            assert!(
                (block[3] - block[1]).abs_diff(cap + 2 * pitch) <= 1,
                "{face}: {block:?}"
            );
        }
    }
}

#[test]
fn named_sizes_are_proportional_and_ocr_aliases_use_their_native_cells() {
    let fields = text_fields(concat!(
        "^CF0,48,29^FO3,5^A@N,36,,Z:0.FNT^FDA^FS",
        "^FO3,65^A0N,36^FDB^FS^FO3,120^A@N,,28^FDC^FS",
        "^FO3,175^A@N,,,Z:B.FNT^FDD^FS^FO3,230^A@N,36^FDE"
    ));
    for (i, expected) in [
        ("0", 36., 36.),
        ("0", 36., 29.),
        ("0", 28., 28.),
        ("B", 44., 36.),
        ("B", 33., 27.),
    ]
    .into_iter()
    .enumerate()
    {
        let (name, h, w, _) = &fields[i];
        assert_eq!((name.as_str(), *h, *w), expected);
    }
    for (id, file) in [('H', "Z:H8.FNT"), ('E', "z:e8.fnt")] {
        let direct = text_fields(&format!("^FO0,0^A{id}N,32,20^FD12"));
        for alias in [
            format!("^FO0,0^A@N,32,20,{file}"),
            format!("^CWX,{file}^FO0,0^AXN,32,20"),
            format!("^CWX,{file}^CFX,32,20^FO0,0"),
        ] {
            assert_eq!(text_fields(&format!("{alias}^FD12")), direct, "{alias}");
        }
    }
    assert_eq!(
        text_fields("^CF0,32^FO0,0^A@N,32,20,R:H8.FNT^FD12")[0].0,
        "0"
    );
}

#[test]
fn ocr_a_keeps_blank_cells_and_bold_matrix_uses_capitals() {
    for &mode in MODES {
        for prefix in ["", "^CI28^PA0,0,1,1"] {
            let sample =
                |face, data| render(&format!("{prefix}^FO20,30^A{face}N,42,26^FD{data}"), mode);
            let gap = sample('H', " B");
            assert!(sample('H', "aB") == gap, "{prefix} {mode:?}");
            assert_eq!(
                bounds(&gap, 0, 480)[0] - bounds(&sample('H', "B"), 0, 480)[0],
                38
            );
            assert!(sample('B', "aB") == sample('B', "AB"));
        }
    }
}

#[test]
fn bounded_lines_accumulate_fractional_leading_before_rounding_and_clip_at_height() {
    for &mode in MODES {
        for (face, h, rows) in [
            ('A', 36, [0, 38, 77, 115]),
            ('B', 33, [0, 35, 69, 104]),
            ('D', 36, [0, 38, 76, 113]),
            ('F', 42, [0, 52, 104, 156]),
        ] {
            let limit = rows[3] + 12;
            let img = render(
                &format!("^FO20,40^A{face}N,{h},20^TBN,180,{limit}^FH^FDH_0DH_0DH_0DH_0DH"),
                mode,
            );
            let starts = img
                .rows()
                .enumerate()
                .filter_map(|(i, mut row)| row.any(|p| p[0] < 128).then_some(i as i32 - 40))
                .collect::<Vec<_>>();
            let lines = starts
                .iter()
                .enumerate()
                .filter_map(|(i, &v)| (i == 0 || v > starts[i - 1] + 1).then_some(v))
                .collect::<Vec<_>>();
            // Scan conversion of the substitute outline can change its
            // first black row by one dot. The line pitch itself is exact.
            assert_eq!(lines.len(), rows.len());
            assert!(lines[0].abs() <= 1);
            for (y, expected) in lines.iter().zip(rows) {
                assert_eq!(y - lines[0], expected, "{face} {mode:?}");
            }
            assert_eq!(starts.last(), Some(&(limit - 1)));
        }
    }
}

#[test]
fn reverse_flow_keeps_paragraph_order_and_soft_wraps_from_the_end() {
    for &mode in MODES {
        for prefix in ["", "^CI28^PA0,0,1,1"] {
            let block = |align, data| {
                render(
                    &format!(r"{prefix}^FO320,40^A0N,30,32^FPR,4^FB210,4,2,{align}^FD{data}"),
                    mode,
                )
            };
            let hard = block('L', r"AB\&\&ZZZZZ");
            let soft = block('L', "AB WWWWWWW");
            let two = block('L', "AB  WWWWWWW");
            let justified = block('J', r"A B\&ZZZZZ");
            let span = |p: &GrayImage, top| {
                let b = bounds(p, top, top + 29);
                b[2] - b[0]
            };
            assert!(span(&hard, 40) < 45 && span(&hard, 104) > 85);
            assert!(span(&soft, 40) > 195 && span(&soft, 72) < 45);
            let delta = bounds(&soft, 40, 69)[0] - bounds(&two, 40, 69)[0];
            assert!(delta.abs_diff(13) <= 1, "{prefix} {mode:?} {delta}");
            let b = bounds(&justified, 40, 69);
            assert!(
                b[0].abs_diff(106) <= 3 && b[2].abs_diff(316) <= 3,
                "{prefix} {mode:?} {b:?}"
            );
        }
    }
}

#[test]
fn text_boxes_control_orientation_keep_letter_spacing_and_expand_tabs() {
    for &mode in MODES {
        for align in [0, 1] {
            for o in ['N', 'R', 'I', 'B'] {
                let sample = |d, space, data| {
                    render(
                        &format!(
                            "^FO235,230,{align}^A0N,36,25^FP{d},{space}^TB{o},180,97^FH^FD{data}"
                        ),
                        mode,
                    )
                };
                let h = sample('H', 4, "AB_0DXYZ");
                bounds(&h, 0, 480);
                assert!(sample('V', 4, "AB_0DXYZ") == h);
                assert!(sample('R', 4, "AB_0DXYZ") == h);
                assert!(sample('H', 0, "AB_0DXYZ") != h);
                assert!(sample('H', 0, "I_09B") == sample('H', 0, "I      B"));
            }
        }
    }
}

#[test]
fn negative_pitch_keeps_the_first_line_fixed_as_rows_are_added() {
    for &mode in MODES {
        for origin in ["FO", "FT"] {
            for (orientation, axis) in [('R', 0), ('I', 1)] {
                let draw = |s| {
                    let page = render(
                        &format!("^{origin}250,240^AD{orientation},18,10^FB100,3,-58,L^FD{s}"),
                        mode,
                    );
                    bounds(&page, 0, 480)
                };
                let first = draw("H");
                let three = draw(r"H\&H\&H");
                assert_eq!(three[axis], first[axis], "{mode:?} {origin} {orientation}");
                assert_eq!(three[axis + 2] - first[axis + 2], 80);
            }
        }
    }
}

#[test]
fn oversized_rotated_blocks_fail_before_allocating_a_surface() {
    for &mode in MODES {
        for fb in ["500000,2,0", "100,3,2147483647", "100,3,-2147483647"] {
            let job = format!(r"^XA^FO100,100^ADR,18,10^FB{fb}^FDX\&Y\&Z^FS^XZ");
            let labels = ZplParser::new().parse(job.as_bytes()).unwrap();
            let err = render_label_with_output(
                &labels[0],
                DrawerOptions::default(),
                OutputOptions {
                    mode,
                    ..Default::default()
                },
                false,
            )
            .unwrap_err();
            assert!(err.to_string().contains("too large"), "{err}");
        }
    }
}

#[test]
fn script_dependent_anchors_use_the_actual_field_and_explicit_defaults_win() {
    // Four columns of ^FO / ^FT with omitted, 0, 1 and 2 justification.
    // Arabic alone is right-anchored on the automatic path. Adding a
    // numeric price keeps the mixed string to the right of the origin.
    for &mode in MODES {
        for origin in ["FO", "FT"] {
            let draw = |fw: &str, z: &str, b: &str, value: &str| {
                render(
                    &format!("^CI28^PA1,1,1,1{fw}^{origin}220,200{z}^ALN,32,30{b}^FD{value}"),
                    mode,
                )
            };
            let tb = "^TBN,160,62";
            for block in ["", tb] {
                let right = draw("", ",1", block, "سعر");
                let left = draw("", ",0", block, "سعر");
                assert!(bounds(&right, 0, 480)[2] <= 225);
                assert!(bounds(&left, 0, 480)[0] >= 215);
                assert!(draw("", ",2", block, "سعر") == right);
                assert!(draw("^FWN,2", "", block, "سعر") == right);
                assert!(draw("^FWN,2", ",0", block, "سعر") == left);
                assert!(draw("^FWN,0", "", block, "سعر") == left);
                assert!(
                    &draw("", "", block, "سعر") == if block.is_empty() { &left } else { &right }
                );
                assert!(draw("", ",2", block, "سعر 2") == draw("", ",0", block, "سعر 2"));
            }
            assert!(draw("", ",2", "^FB160,1", "سعر") == draw("", ",0", "^FB160,1", "سعر"));
        }
    }
}

#[test]
fn automatic_justification_resolves_after_escapes_and_recalled_values() {
    use labelize::elements::field_alignment::FieldAlignment::{Left, Right};
    use labelize::elements::text_alignment::TextAlignment;
    let source = concat!(
        "^XA^DFR:WORD.ZPL^FS^CI28^FO210,50,2^ALN,32,30^TBN,160,60^FN1^FS^XZ",
        "^XA^CI28^XFR:WORD.ZPL^FS^FN1^FDמחיר בחנות^FS^XZ",
        "^XA^CI28^XFR:WORD.ZPL^FS^FN1^FDמחיר 7^FS^XZ",
        "^XA^CI28^FO210,50,2^FH^FD_D7_90_D7_91^FS^XZ"
    );
    let pages = ZplParser::new().parse(source.as_bytes()).unwrap();
    assert_eq!(pages.len(), 3);
    for (p, expected) in pages.iter().zip([Right, Left, Right]) {
        let LabelElement::Text(t) = &p.elements[0] else {
            panic!("missing recalled text")
        };
        assert_eq!(t.alignment, expected);
        if let Some(block) = &t.block {
            assert_eq!(
                block.alignment,
                if expected == Right {
                    TextAlignment::Right
                } else {
                    TextAlignment::Left
                }
            );
        }
    }
}

#[test]
fn ocr_links_keep_short_filenames_and_accept_resident_object_aliases() {
    for f in ["E", "H"] {
        for qualified in [f.to_owned(), format!("{f}8")] {
            let job=format!("~DBR:T.FNT,N,5,4,4,4,1,TEST,#4E2D.5.4.0.4.4.F090F09090^XA^CI28^FLR:T.FNT,Z:{qualified}.FNT,1^FO40,40^A{f}N,42,26^FD中^FS^XZ");
            let label = &ZplParser::new().parse(job.as_bytes()).unwrap()[0];
            let LabelElement::Text(t) = &label.elements[0] else {
                panic!("missing text")
            };
            assert_eq!(t.font.resources.as_ref().unwrap().fallbacks.len(), 1);
        }
    }
}

#[test]
fn labelary_text_references_keep_their_original_bytes() {
    use sha2::{Digest, Sha256};
    let unit = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/unit");
    let manifest: serde_json::Value =
        serde_json::from_slice(include_bytes!("../testdata/unit/zpl-text-provenance.json"))
            .unwrap();
    let mut seen = std::collections::HashSet::new();
    for pair in manifest["fixtures"].as_array().unwrap() {
        let name = pair["fixture"].as_str().unwrap();
        assert!(seen.insert(name), "duplicate {name}");
        let src = unit.join(name);
        for (path, key) in [
            (src.clone(), "source_sha256"),
            (src.with_extension("png"), "reference_sha256"),
        ] {
            let digest = Sha256::digest(std::fs::read(&path).unwrap());
            let hex = digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            assert_eq!(hex, pair[key].as_str().unwrap(), "{}", path.display());
        }
    }
    assert_eq!(seen.len(), 12);
}

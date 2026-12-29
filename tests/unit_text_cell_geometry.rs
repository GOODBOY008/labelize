//! Pin the printer cell, anchor and alignment independently of the
//! substitute outlines. Measurements here are in 203 dpi printer dots.
use image::GrayImage;
use labelize::elements::{label_element::LabelElement, text_field::TextField};
use labelize::{
    format_source, render_label_with_output, DrawerOptions, Language, OutputMode, OutputOptions,
};

const MODES: &[OutputMode] = &[
    OutputMode::Raster,
    #[cfg(feature = "vector")]
    OutputMode::Vector,
];

fn page(lang: Language, src: &str, mode: OutputMode) -> GrayImage {
    let labels = lang.parse(src.as_bytes(), 8).unwrap();
    let data = render_label_with_output(
        &labels[0],
        DrawerOptions {
            label_width_mm: 60.,
            label_height_mm: 60.,
            ..Default::default()
        },
        OutputOptions {
            mode,
            ..Default::default()
        },
        false,
    )
    .unwrap();
    image::load_from_memory(&data).unwrap().into_luma8()
}

fn bounds(img: &GrayImage) -> [i32; 4] {
    let mut b = [480, 480, 0, 0];
    for (x, y, p) in img.enumerate_pixels() {
        if p[0] < 128 {
            let (x, y) = (x as i32, y as i32);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
        }
    }
    assert!(b[2] > b[0], "missing text");
    b
}

fn fields(lang: Language, src: &str, dpmm: i32) -> Vec<TextField> {
    lang.parse(src.as_bytes(), dpmm)
        .unwrap()
        .into_iter()
        .flat_map(|label| label.elements)
        .filter_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .collect()
}

#[test]
fn text_rotates_around_the_first_cell_in_all_four_directions() {
    // All jobs use the same pivot (240,240). The DPL origin is the
    // lower left, while the other three origins are the upper left.
    for &mode in MODES {
        for lang in [Language::Epl, Language::Tspl, Language::Cpcl, Language::Dpl] {
            let sample = |turn: usize| {
                let source = match lang {
                    Language::Tspl => format!(
                        "DIRECTION 1\nTEXT 240,240,\"3\",{},1,1,\"HIII\"\nPRINT 1\n",
                        90 * turn
                    ),
                    Language::Epl => format!("N\nA240,240,{turn},3,1,1,N,\"HIII\"\nP1\n"),
                    Language::Cpcl => format!(
                        "! 0 203 203 480 1\n{} 7 0 240 240 HIII\nPRINT\n",
                        ["T", "T270", "T180", "T90"][turn]
                    ),
                    Language::Dpl => format!("\x02L\rm\r{}21100003000300HIII\rE\r", turn + 1),
                    _ => unreachable!(),
                };
                bounds(&page(lang, &source, mode))
            };
            let [l, t, r, b] = sample(0);
            assert!(
                l >= 239
                    && if lang == Language::Dpl {
                        b <= 241
                    } else {
                        t >= 239
                    }
            );
            for (i, expected) in [
                [480 - b, l, 480 - t, r],
                [480 - r, 480 - b, 480 - l, 480 - t],
                [t, 480 - r, b, 480 - l],
            ]
            .into_iter()
            .enumerate()
            {
                let actual = sample(i + 1);
                assert!(
                    actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
                    "{lang:?} {i} {mode:?} {actual:?} expected {expected:?}"
                );
            }
        }
    }
}

#[test]
fn fixed_pitch_does_not_change_with_glyph_or_vertical_magnification() {
    for &mode in MODES {
        for lang in [Language::Epl, Language::Tspl, Language::Cpcl, Language::Dpl] {
            let dots = match lang {
                Language::Epl => 14,
                Language::Tspl => 16,
                Language::Cpcl => 12,
                Language::Dpl => 12,
                _ => unreachable!(),
            };
            for (x, y) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
                let start = |text: &str| {
                    let src = match lang {
                        Language::Epl => format!("N\nA25,30,0,3,{x},{y},N,\"{text}\"\nP1\n"),
                        Language::Tspl => {
                            format!("DIRECTION 1\nTEXT 25,30,\"3\",0,{x},{y},\"{text}\"\nPRINT 1\n")
                        }
                        Language::Cpcl => format!(
                            "! 0 203 203 480 1\nSETMAG {x} {y}\nT 7 0 25 30 {text}\nPRINT\n"
                        ),
                        Language::Dpl => format!("\x02L\rm\r12{x}{y}00003000300{text}\rE\r"),
                        _ => unreachable!(),
                    };
                    bounds(&page(lang, &src, mode))[2]
                };
                for text in ["IIIIH", "WWWWH"] {
                    assert!(
                        (start(text) - start("H")).abs_diff(4 * x * dots) <= 1,
                        "{lang:?} {mode:?} {x} {y} {text}"
                    );
                }
            }
        }
    }
}

#[test]
fn dense_printheads_select_native_body_and_separator_tables() {
    for (id, w, h, advance) in [
        (1, 12., 20., 12.),
        (2, 16., 28., 16.),
        (3, 20., 36., 20.),
        (4, 24., 44., 24.),
        (5, 48., 80., 48.),
    ] {
        let src = format!("N\nA5,5,0,{id},1,1,N,\"X\"\nP1\n");
        let f = &fields(Language::Epl, &src, 12)[0].font;
        assert_eq!(
            (f.width, f.height, f.width * f.advance_mult),
            (w, h, advance)
        );
    }
    for (id, w, h, gap) in [
        (0, 7., 10., 1.),
        (1, 10., 19., 3.),
        (2, 15., 27., 3.),
        (3, 21., 40., 3.),
        (4, 27., 53., 4.),
        (5, 27., 77., 4.),
        (6, 47., 95., 6.),
        (7, 22., 47., 7.),
        (8, 22., 41., 7.),
    ] {
        let src = format!("\x02L\rm\r1{id}1100003000300HI\rE\r");
        for factor in [1, 2] {
            let f = &fields(Language::Dpl, &src, 12 * factor)[0].font;
            let factor = f64::from(factor);
            assert_eq!((f.width, f.height), (w * factor, h * factor));
            assert_eq!((f.width * f.advance_mult).round(), (w + gap) * factor);
        }
    }
}

#[test]
fn tspl_points_and_block_layout_survive_formatting_and_codepages() {
    let src="DIRECTION 1\nTEXT 10,10,\"0\",0,12,18,\"Milk\"\nTEXT 10,80,\"Roman.TTF\",0,2,18.5,\"2L\"\nBLOCK 10,150,210,130,\"3\",0,1,1,6,3,1,\"SKU, 19\\[R]\\[L]12.50\"\nPRINT 1\n";
    let (_, fmt) = format_source(src.as_bytes(), Some(Language::Tspl));
    for job in [src, std::str::from_utf8(&fmt).unwrap()] {
        for d in [8, 12, 24] {
            let t = fields(Language::Tspl, job, d);
            let dots = |v: f64| (v * f64::from(d) * 25.4 / 72.).round();
            assert_eq!((t[0].font.width, t[0].font.height), (dots(12.), dots(18.)));
            assert_eq!(
                (t[1].font.width, t[1].font.height),
                (dots(18.5), dots(18.5))
            );
            assert_eq!(t[2].text, "SKU, 19\n12.50");
            let block = t[2].block.as_ref().unwrap();
            assert_eq!(
                (block.max_width, block.max_height, block.line_spacing),
                (210, Some(130), 6)
            );
            assert_eq!(
                t[2].flow.fit,
                labelize::elements::text_flow::TextFit::Shrink
            );
        }
    }
    let gbk = b"CODEPAGE 936\nBLOCK 10,10,160,48,\"TSS24.BF2\",0,1,1,\"\x81\x5c\"\nPRINT 1\n";
    let (_, fmt) = format_source(gbk, Some(Language::Tspl));
    for s in [gbk.as_slice(), &fmt] {
        let labels = Language::Tspl.parse(s, 8).unwrap();
        let LabelElement::Text(t) = &labels[0].elements[0] else {
            panic!()
        };
        assert_eq!(t.text, "乗");
    }
}

#[test]
fn tspl_shrinks_only_when_requested_and_clips_before_rotation() {
    for &mode in MODES {
        for (angle, (left, top, w, h)) in [
            (0, (240, 240, 128, 52)),
            (90, (188, 240, 52, 128)),
            (180, (112, 188, 128, 52)),
            (270, (240, 112, 52, 128)),
        ] {
            let draw = |fit, tail| {
                page(Language::Tspl,&format!("DIRECTION 1\nBLOCK 240,240,128,52,\"3\",{angle},1,1,2,3,{fit},\"ITEM\\[L]MILK\\[L]{tail}\"\nPRINT 1\n"),mode)
            };
            let clipped = draw(0, "12.50");
            let fitted = draw(1, "12.50");
            assert!(clipped == draw(0, "99999"));
            assert!(fitted != draw(1, "99999"));
            for src in [clipped, fitted] {
                let b = bounds(&src);
                assert!(
                    b[0] >= left && b[1] >= top && b[2] <= left + w && b[3] <= top + h,
                    "{mode:?} {angle}: {b:?}"
                );
            }
        }
    }
}

#[test]
fn tspl_shrink_counts_empty_rows_before_clipping() {
    use labelize::{render_png_with_text_options, RenderOptions, TextOptions};

    for &mode in MODES {
        for (text, options, expected) in [
            (r"A\[L]\[L]B", TextOptions::default(), [true, false, true]),
            (r"\[L]\[L]B", TextOptions::default(), [false, false, true]),
            // The CJK character selects the fallback layout path.
            (r"A\[L]\[L]B中", TextOptions::unicode(), [true, false, true]),
            (r"A\[L]\[L]", TextOptions::default(), [true, false, false]),
        ] {
            let job = format!(
                "CODEPAGE UTF-8\nDIRECTION 1\nBLOCK 0,0,80,24,\"3\",0,1,1,0,0,1,\"{text}\"\nPRINT 1\n"
            );
            let png = render_png_with_text_options(
                job.as_bytes(),
                RenderOptions {
                    language: Some(Language::Tspl),
                    width_mm: Some(10.),
                    height_mm: Some(3.),
                    antialias: false,
                    ..Default::default()
                },
                OutputOptions {
                    mode,
                    ..Default::default()
                },
                options,
            )
            .unwrap();
            // Each of the three rows gets eight dots. Sample the interiors
            // so a rounded outline on a cell boundary does not count twice.
            let page = image::load_from_memory(&png.bytes).unwrap().into_luma8();
            assert_eq!(page.dimensions(), (80, 24));
            let ink = [0, 8, 16].map(|y| {
                page.rows()
                    .skip(y + 1)
                    .take(6)
                    .flatten()
                    .any(|p| p[0] < 128)
            });
            assert_eq!(ink, expected, "{mode:?} {text}");
        }
    }
}

#[test]
fn tspl_text_and_block_select_the_same_emulation_files() {
    for (file, w, h) in [
        ("1.eft", 10, 12),
        ("2.EFT", 12, 16),
        ("3.EFT", 14, 20),
        ("4.EFT", 16, 24),
        ("5.EFT", 36, 48),
        ("A.FNT", 6, 9),
        ("B.FNT", 9, 11),
        ("D.FNT", 12, 18),
        ("E8.FNT", 20, 28),
        ("F.FNT", 16, 26),
        ("G.FNT", 48, 60),
        ("H8.FNT", 19, 21),
        ("GS.FNT", 26, 24),
    ] {
        let source = format!("TEXT 10,10,\"{file}\",0,2,3,\"A\"\nBLOCK 10,210,360,210,\"{file}\",0,2,3,\"A\"\nPRINT 1\n");
        let records = fields(Language::Tspl, &source, 8);
        assert_eq!(records.len(), 2);
        for t in records {
            assert_eq!(
                (t.font.width * t.font.advance_mult).round() as i32,
                2 * w,
                "{file}"
            );
            assert_eq!(t.font.height as i32, 3 * h, "{file}");
        }
    }
}

#[test]
fn proportional_price_spacing_is_independent_of_cell_height() {
    for &mode in MODES {
        for (f, w, h, delta) in [('P', 18, 20, 40), ('Q', 24, 28, 56), ('V', 71, 80, 164)] {
            for prefix in ["", "^CI28^PA0,0,1,1"] {
                let end = |size, line| {
                    bounds(&page(
                        Language::Zpl,
                        &format!("^XA{prefix}^FO10,10^A{f}N,{size},{w}^FD{line}^FS^XZ"),
                        mode,
                    ))[2]
                };
                for size in [h, h * 2] {
                    // 2 digits, a separator, a space and a percent sign.
                    let advance = end(size, "I12. %I") - end(size, "II");
                    assert!(
                        advance.abs_diff(delta) <= 1,
                        "{f} {size} {prefix} {mode:?}: {advance}"
                    );
                }
            }
        }
    }
}

fn mobile(lines: &str) -> String {
    format!("! 0 203 203 480 1\r\nPAGE-WIDTH 480\r\n{lines}\r\nPRINT\r\n")
}

#[test]
fn cpcl_fitted_text_uses_physical_units_and_rotates_the_whole_line() {
    for &mode in MODES {
        for (command, expected) in [
            ("SCALE-TO-FIT", [120, 300, 360, 348]),
            ("STF", [120, 300, 360, 348]),
            ("VSCALE-TO-FIT", [120, 60, 168, 300]),
            ("VSTF", [120, 60, 168, 300]),
        ] {
            for data in ["IT", "Member discount 25%"] {
                let src = mobile(&format!("{command} Shop.TTF 240 48 120 300 {data}"));
                let actual = bounds(&page(Language::Cpcl, &src, mode));
                assert!(
                    actual.iter().zip(expected).all(|(p, e)| p.abs_diff(e) <= 2),
                    "{mode:?} {command} {data} {actual:?}"
                );
            }
        }
        let aligned = mobile("RIGHT 400\r\nIN-MILLIMETERS\r\nSTF price.csf 30 6 2 15 SALE");
        let b = bounds(&page(Language::Cpcl, &aligned, mode));
        assert!(
            b.iter()
                .zip([160, 120, 400, 168])
                .all(|(p, e)| p.abs_diff(e) <= 2),
            "{mode:?} {b:?}"
        );
    }
}

#[test]
fn cpcl_magnification_spacing_and_bold_have_distinct_lifetimes() {
    let src=mobile("SETMAG 2 3\r\nSETSP 259\r\nSETBOLD 2\r\nT 7 1 1 2 AB\r\nT Head.TTF 24 38 3 4 A\r\nST ROM.CSF 10 0 6 7 B\r\nBT 7 1 6\r\nB 39 1 1 22 1 50 CODE")
        +&mobile("T 7 1 10 10 D\r\nST ROM.CSF 10 10 0 0 C\r\nSETMAG 0 0\r\nT 7 1 10 10 E");
    let t = fields(Language::Cpcl, &src, 8);
    let metric = |i: usize| {
        let f = &t[i];
        (
            f.font.width,
            f.font.height,
            f.flow.character_spacing,
            f.flow.overstrike,
        )
    };
    assert_eq!(metric(0), (24., 72., 3, 2));
    assert_eq!(metric(1), (24., 38., 0, 0));
    assert_eq!((t[1].position.x, t[1].position.y), (3, 4));
    assert_eq!(metric(2), (28., 3., 259, 0));
    assert_eq!(metric(3), metric(0));
    assert_eq!(metric(4), (24., 72., 0, 0));
    assert_eq!(metric(5), (28., 28., 259, 0));
    assert_eq!(metric(6), (12., 48., 0, 0));
}

#[test]
fn cpcl_overstrike_moves_right_on_the_page_without_expanding_the_pitch() {
    for &mode in MODES {
        for cmd in ["T", "VT", "T180", "T270"] {
            let actual = page(
                Language::Cpcl,
                &mobile(&format!("SETBOLD 3\r\n{cmd} 7 0 240 240 ABCDE")),
                mode,
            );
            let stamps = (240..=243)
                .map(|x| format!("{cmd} 7 0 {x} 240 ABCDE"))
                .collect::<Vec<_>>()
                .join("\r\n");
            let expected = page(Language::Cpcl, &mobile(&stamps), mode);
            bounds(&actual);
            assert!(actual == expected, "{cmd} {mode:?}");
        }
    }
}

#[test]
fn cpcl_alignment_preserves_the_entire_line_and_falls_back_on_invalid_ranges() {
    for &mode in MODES {
        let sample = |align: &str, cmd: &str| {
            page(
                Language::Cpcl,
                &mobile(&format!("{align}\r\n{cmd} 7 0 120 240 ABCDEF")),
                mode,
            )
        };
        let normal = sample("LEFT", "T");
        for a in ["RIGHT 140", "CENTER 140", "CENTER -1", "RIGHT NaN"] {
            assert!(normal == sample(a, "T"), "{a} {mode:?}");
        }
        let left = bounds(&normal);
        let center = bounds(&sample("CENTER 312", "T"));
        let right = bounds(&sample("RIGHT 312", "T"));
        assert_eq!((center[0] - left[0], right[0] - left[0]), (60, 120));
        let v = bounds(&sample("LEFT", "VT"));
        let aligned = bounds(&sample("RIGHT 48", "VT"));
        assert_eq!(v[1] - aligned[1], 120);
    }
}

#[test]
fn epl_tall_latin_cells_keep_mixed_case_and_advance_in_each_direction() {
    for &mode in MODES {
        for (font, sx, sy, pitch) in [
            (1, 1, 3, 10),
            (2, 2, 6, 24),
            (3, 1, 4, 14),
            // Even a tiny rounding error in a 16- or 32-dot advance
            // can change edge coverage after three leading spaces.
            (4, 1, 9, 16),
            (4, 2, 6, 32),
            (4, 3, 9, 48),
        ] {
            for (turn, dx, dy) in [(0, 1, 0), (1, 0, 1), (2, -1, 0), (3, 0, -1)] {
                let print = |x, y, text: &str| {
                    let sample = format!("N\nA{x},{y},{turn},{font},{sx},{sy},N,\"{text}\"\nP1\n");
                    page(Language::Epl, &sample, mode)
                };
                let a = print(240, 240, "   n0");
                let b = print(240 + dx * 3 * pitch, 240 + dy * 3 * pitch, "n0");
                assert!(a == b, "{mode:?} font {font}, turn {turn}");
                assert!(a != print(240, 240, "   N0"));
            }
        }
    }
}

#[test]
fn epl_route_numbers_use_plain_zeros_without_changing_the_character_pitch() {
    // The default zero is unmarked. oR0 switches to the marked variant.
    // The setting survives N and P but is local to the print job.
    let job = "N\nA30,45,0,2,2,6,N,\"0100\"\noR0\nP1\n\
               N\nA30,45,0,3,1,4,N,\"75T00\"\noR0\nA30,140,0,3,1,4,N,\"75T00\"\n\
               oR0\noR\nA30,235,0,4,1,2,N,\"04\"\nP1\n";
    let text = fields(Language::Epl, job, 8);
    assert_eq!(text.len(), 4);
    assert!(text[0].font.dedot_zero);
    assert!(!text[1].font.dedot_zero);
    assert!(text[2].font.dedot_zero && text[3].font.dedot_zero);
    assert_eq!(text[1].text, text[2].text);
    for &mode in MODES {
        for matrix in ["1,3,6", "2,2,6", "3,1,4", "4,2,3"] {
            let print = |option: &str| {
                let src = format!("N\n{option}A30,45,0,{matrix},N,\"00\"\nP1\n");
                page(Language::Epl, &src, mode)
            };
            let plain = print("");
            let marked = print("oR0\n");
            assert_eq!(bounds(&plain), bounds(&marked), "{mode:?} {matrix}");
            assert!(plain != marked, "{mode:?} {matrix}");
            assert!(plain == print("oR0\noR0\n"));
        }
    }
}

#[test]
fn epl_reverse_uses_the_rotated_cell_background_and_knocks_out_glyphs() {
    for &mode in MODES {
        for (r, expected) in [
            (0, [180, 180, 300, 216]),
            (1, [144, 180, 180, 300]),
            (2, [60, 144, 180, 180]),
            (3, [180, 60, 216, 180]),
        ] {
            let src = format!("N\nR20,30\nA160,150,{r},1,2,3,R,\"SAVE 2\"\nP1\n");
            let img = page(Language::Epl, &src, mode);
            assert_eq!(bounds(&img), expected, "{mode:?} {r}");
            let ink = img.pixels().filter(|p| p[0] < 128).count();
            assert!(
                (2200..4100).contains(&ink),
                "lost reverse text, {mode:?} {r}: {ink}"
            );
        }
    }
}

#[test]
fn epl_reverse_keeps_accents_and_descenders_inside_the_black_border() {
    use image::imageops::{crop_imm, rotate180, rotate270, rotate90};
    for &mode in MODES {
        // Font 3, a 14 by 20 cell at 2x, as in the reverse example
        // on page 45 of the EPL guide. Restore each field to upright.
        for r in 0..4 {
            let source = format!("N\nA240,240,{r},3,2,2,R,\"ÄAÉEgjpÜ\"\nP1\n");
            let img = page(Language::Epl, &source, mode);
            let [l, t, right, b] = bounds(&img);
            let plate =
                crop_imm(&img, l as u32, t as u32, (right - l) as u32, (b - t) as u32).to_image();
            let upright = match r {
                1 => rotate270(&plate),
                2 => rotate180(&plate),
                3 => rotate90(&plate),
                _ => plate,
            };
            assert_eq!(upright.dimensions(), (224, 40));
            let ink = |i: u32| {
                let mut field = crop_imm(&upright, i * 28, 0, 28, 40).to_image();
                image::imageops::invert(&mut field);
                bounds(&field)
            };
            for i in 0..8 {
                let [_, top, _, bottom] = ink(i);
                assert!(top >= 2 && bottom <= 38, "{mode:?} {r} {i} {top}..{bottom}");
            }
            assert!(ink(0)[1] < ink(1)[1] && ink(2)[1] < ink(3)[1]);
            assert!(ink(4)[3] > ink(3)[3] && ink(6)[3] > ink(3)[3]);
        }
    }
}

#[test]
fn epl_reverse_off_page_cannot_wrap_the_background_onto_the_label() {
    for &mode in MODES {
        for (x, y) in [
            (i32::MAX, 20),
            (10, i32::MAX),
            (i32::MIN, 30),
            (10, i32::MIN),
        ] {
            let src = format!("N\nA{x},{y},0,1,2,3,R,\"TEA\"\nP1\n");
            let image = page(Language::Epl, &src, mode);
            assert!(image.pixels().all(|pixel| pixel[0] == 255));
        }
    }
}

#[test]
fn epl_asian_fonts_change_matrix_for_latin_text_at_300_dpi() {
    for face in [8, 9] {
        let src = format!("N\nA10,30,1,{face},2,1,N,\"A茶B\"\nP1\n");
        let t = fields(Language::Epl, &src, 12);
        let matrices = t
            .iter()
            .map(|e| {
                (
                    e.text.as_str(),
                    e.position.x,
                    e.position.y,
                    e.font.width,
                    e.font.height,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            matrices,
            [
                ("A", 10, 30, 48., 26.),
                ("茶", 10, 78, 72., 36.),
                ("B", 10, 150, 48., 26.)
            ]
        );
    }
}

#[test]
fn dpl_smooth_codes_and_direct_dot_sizes_do_not_share_rescaling() {
    for dpmm in [8, 12, 24] {
        let source="\x02L\r1911S010030000000640038Dots\r1911U0000300000P024P012Points\r1911A4800300000A\r191101000300000B\rE\r";
        let t = fields(Language::Dpl, source, dpmm);
        let dots = |n: f64| n / 72.307 * 25.4 * f64::from(dpmm);
        assert_eq!((t[0].font.height, t[0].font.width), (64., 38.));
        assert_eq!((t[1].font.height, t[1].font.width), (dots(24.), dots(12.)));
        assert_eq!(t[2].font.height, dots(48.));
        assert_eq!(t[3].font.height, dots(48.));
        if dpmm >= 12 {
            for (code, size) in [("A04", 4.), ("A05", 5.), ("000", 5.), ("A72", 72.)] {
                let src = format!("\x02L\r1911{code}00300000Price\rE\r");
                assert_eq!(fields(Language::Dpl, &src, dpmm)[0].font.width, dots(size));
            }
        }
    }
}

#[test]
fn dpl_font_multipliers_are_case_sensitive_and_plain_zero_is_format_local() {
    let src="\x02L\r10Z100000300000a0\r10a100000300000b0\rz\r13z100000300000lot0\r1911A1800300000Sku0\rE\r\x02L\r131100000300000sku0\rE\r";
    let t = fields(Language::Dpl, src, 8);
    assert_eq!(
        (t[0].font.width, t[1].font.width, t[2].font.width),
        (35. * 5., 36. * 5., 61. * 14.)
    );
    assert_eq!(
        (&t[0].text[..], &t[2].text[..], &t[3].text[..]),
        ("a0", "LOT0", "Sku0")
    );
    assert!(t[2].font.dedot_zero);
    for i in [0, 1, 3, 4] {
        assert!(!t[i].font.dedot_zero);
    }
}

#[test]
fn asian_spacing_scales_along_the_reading_axis_only_for_the_selected_matrices() {
    for &mode in MODES {
        for (face, step) in [(1, 0), (8, 6), (9, 6)] {
            let draw = |n| {
                page(
                    Language::Epl,
                    &format!("N\ni{n}\nA180,40,1,{face},2,1,N,\"ABC\"\nP1\n"),
                    mode,
                )
            };
            assert_eq!(bounds(&draw(3))[3] - bounds(&draw(0))[3], 2 * step);
        }
    }
    let t = fields(Language::Epl, "N\ni3\nA10,30,1,8,2,1,N,\"A茶B\"\nP1\n", 12);
    assert_eq!(
        t.iter().map(|t| t.position.y).collect::<Vec<_>>(),
        [30, 84, 162]
    );
}

#[test]
fn epl_vertical_matrices_apply_the_gap_before_the_column_rotates() {
    for &mode in MODES {
        for face in [8, 9] {
            let sample = |rotation, gap, reverse| {
                let source =
                    format!("N\ni{gap}\nA240,240,{rotation},{face},2,3,{reverse},\"茶茶\"\nP1\n");
                bounds(&page(Language::Epl, &source, mode))
            };
            let [l, t, r, b] = sample(4, 3, "N");
            assert_eq!(b - sample(4, 0, "N")[3], 9);
            assert!(l >= 240 && r <= 288 && t >= 240 && b <= 402);
            assert_eq!(sample(4, 3, "R"), [240, 240, 288, 402]);
            assert_eq!(sample(5, 3, "R"), [78, 240, 240, 288]);
            for (rotation, expected) in [
                (5, [480 - b, l, 480 - t, r]),
                (6, [480 - r, 480 - b, 480 - l, 480 - t]),
                (7, [t, 480 - r, b, 480 - l]),
            ] {
                let actual = sample(rotation, 3, "N");
                assert!(
                    actual.iter().zip(expected).all(|(x, y)| x.abs_diff(y) <= 1),
                    "{mode:?} rotation {rotation} {actual:?} expected {expected:?}"
                );
            }
        }
    }
    let t = fields(Language::Epl, "N\ni3\nA600,50,5,8,2,3,N,\"A茶B\"\nP1\n", 12);
    assert_eq!(
        t.iter().map(|f| f.position.x).collect::<Vec<_>>(),
        [600, 513, 396]
    );
    let t = fields(Language::Epl, "N\nA10,20,0,5,1,1,N,\"Lot 03\"\nP1\n", 8);
    assert_eq!(t[0].text, "LOT 03");
}

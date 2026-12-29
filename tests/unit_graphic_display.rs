//! Check individual dots and field boundaries that a whole-page diff can miss.
use image::GrayImage;
use labelize::elements::label_element::LabelElement;
use labelize::{
    render_png_with_output, Language, OutputMode, OutputOptions, RenderOptions, ZplParser,
};

const MODES: &[OutputMode] = &[
    OutputMode::Raster,
    #[cfg(feature = "vector")]
    OutputMode::Vector,
];

fn render(job: &[u8], language: Language, mode: OutputMode, antialias: bool) -> GrayImage {
    let png = render_png_with_output(
        job,
        RenderOptions {
            language: Some(language),
            width_mm: Some(16.),
            height_mm: Some(12.),
            dpmm: 8,
            antialias,
            ..Default::default()
        },
        OutputOptions {
            mode,
            ..Default::default()
        },
    )
    .unwrap_or_else(|e| panic!("{mode:?} {e}"));
    image::load_from_memory(&png.bytes).unwrap().into_luma8()
}

fn zpl(fields: &str, mode: OutputMode, antialias: bool) -> GrayImage {
    render(
        format!("^XA{fields}^XZ").as_bytes(),
        Language::Zpl,
        mode,
        antialias,
    )
}

#[cfg(feature = "vector")]
#[test]
fn antialiased_vector_diagonals_stay_inside_the_labelary_field() {
    let unit = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/unit");
    for name in ["graphic_flags", "graphic_white_mask", "graphic_anchors"] {
        let reference = image::open(unit.join(format!("{name}.png")))
            .unwrap()
            .into_luma8();
        let source = std::fs::read(unit.join(format!("{name}.zpl"))).unwrap();
        let png = render_png_with_output(
            &source,
            RenderOptions {
                language: Some(Language::Zpl),
                dpmm: 8,
                width_mm: Some(101.625),
                height_mm: Some(203.25),
                antialias: true,
            },
            OutputOptions {
                mode: OutputMode::Vector,
                ..Default::default()
            },
        )
        .unwrap();
        let actual = image::load_from_memory(&png.bytes).unwrap().into_luma8();
        assert_eq!(actual.dimensions(), reference.dimensions());
        let changed = actual
            .iter()
            .zip(reference.iter())
            .filter(|(a, b)| a.abs_diff(**b) > 32)
            .count();
        assert_eq!(changed, 0, "{name} vector pixels differing by more than 32");
    }
}

#[test]
fn shape_flags_use_the_first_nonblank_character_and_both_cases() {
    for &mode in MODES {
        for field in ["^GB80,60,6", "^GC60,6", "^GE80,60,6", "^GD80,60,6"] {
            let draw = |flag: &str| {
                zpl(
                    &format!("^FO0,0^GB128,96,96^FS^FO8,8{field},{flag}^FS"),
                    mode,
                    true,
                )
            };
            let white = draw("W");
            assert!(white.iter().any(|&value| value == 255), "{field}");
            assert!(white == draw(" w "), "{field}");
            assert!(white == draw("white"), "{field}");
            assert!(white != draw("b"), "{field}");
        }
        let draw = |flag: &str| zpl(&format!("^FO8,8^GD88,56,5,B,{flag}^FS"), mode, true);
        assert!(draw("l") == draw("L"));
        assert!(draw(" L ") == draw("\\"));
        assert!(draw("r") == draw("/"));
        assert!(draw("R") != draw("L"));
    }
}

#[test]
fn monochrome_reversed_diagonals_clear_the_original_stroke() {
    for &mode in MODES {
        for slope in ["L", "R"] {
            for thickness in [1, 4] {
                let stroke = format!("^GD20,20,{thickness},B,{slope}^FS");
                let first = format!("^FO5,8{stroke}");
                assert!(zpl(&first, mode, false).iter().any(|&px| px == 0));
                let overlaid = format!("{first}^FO5,8^FR{stroke}");
                let output = zpl(&overlaid, mode, false);
                assert!(output.iter().all(|&px| px == 255), "{mode:?} {overlaid}");
            }
        }
        for line in ["6 10 26 30 3", "26 10 6 30 3", "8 4 97 17 1"] {
            let job = cpcl(format!("LINE {line}\r\nINVERSE-LINE {line}").as_bytes());
            let output = render(&job, Language::Cpcl, mode, false);
            assert!(output.iter().all(|&px| px == 255), "{mode:?} {line}");
        }
    }
}

#[test]
fn reverse_binds_to_the_open_field_including_recalled_images() {
    let setup = "~DGR:I.GRF,4,1,F0F0F00F^FO0,0^GB48,96,48^FS";
    for &mode in MODES {
        for suffix in ["^FR", "^LRy"] {
            let draw = |p: &str, q: &str| {
                zpl(
                    &format!("{setup}^FO8,8{p}^GFA,4,4,1,F0F0F00F{q}^FS"),
                    mode,
                    true,
                )
            };
            assert!(draw("", suffix) == draw("", ""));
            assert!(draw(suffix, "") != draw("", ""));
        }
        for graphic in [
            "^GB80,60,6",
            "^GB80,60,6,B,5",
            "^GC60,6",
            "^GE80,60,6",
            "^GD80,60,6,B,L",
            "^XGR:I.GRF,8,8",
            "^IMR:I.GRF",
        ] {
            let draw = |prefix: &str, suffix: &str| {
                zpl(
                    &format!("{setup}^FO8,8{prefix}{graphic}{suffix}^FS"),
                    mode,
                    true,
                )
            };
            let reversed = draw("^FR", "");
            assert!(reversed != draw("", ""), "{mode:?} {graphic}");
            assert!(reversed == draw("", "^FR"), "{mode:?} {graphic}");
            assert!(reversed == draw("", "^LRy"), "{mode:?} {graphic}");
            assert!(draw("^LRY", "^LRn") == draw("", ""), "{mode:?} {graphic}");
            assert!(draw("", "^FS^FR") == draw("", ""), "{mode:?} {graphic}");
        }
    }
    let labels = ZplParser::new().parse(b"^XA^DFR:F.ZPL^FS^FO0,0^GB5,5,2^FS^XZ^XA^XFR:F.ZPL^FS^FO4,4^GC8^FR^FS^FO12,4^GE8,6^FS^XZ").unwrap();
    let flags: Vec<_> = labels[0]
        .elements
        .iter()
        .map(LabelElement::is_reverse_print)
        .collect();
    assert_eq!(flags, [false, true, false]);
}

#[test]
fn white_strokes_do_not_toggle_ink_and_round_outlines_leave_their_interior_alone() {
    for &mode in MODES {
        for aa in [false, true] {
            let bg = "^FO0,0^GB48,96,48^FS";
            let original = zpl(bg, mode, aa);
            for field in [
                "^GB80,60,6,W,6",
                "^GC60,6,W",
                "^GE80,60,6,W",
                "^GD80,60,6,W",
            ] {
                assert!(
                    zpl(&format!("{bg}^FO8,8^FR{field}^FS"), mode, aa) == original,
                    "{mode:?} {aa} {field}"
                );
            }
            for color in ["B", "W"] {
                let image = zpl(&format!("{bg}^FO8,8^GB80,60,6,{color},5^FS"), mode, aa);
                assert_eq!(image.get_pixel(35, 40)[0], 0);
                assert_eq!(image.get_pixel(65, 40)[0], 255);
                assert_eq!(
                    image.get_pixel(40, 10)[0],
                    if color == "W" { 255 } else { 0 }
                );
            }
        }
    }
}

#[test]
fn shape_defaults_and_limits_are_applied_after_unit_conversion() {
    let labels = ZplParser::new().parse(b"^XA^GB,,8^FS^GC0,0^FS^GE1,2,1^FS^MUM^GC9999,9999^FS^GD9999,9999,9999^FS^GB9999,9999,9999^FS^XZ").unwrap();
    let [LabelElement::GraphicBox(b), LabelElement::GraphicCircle(c), LabelElement::GraphicEllipse(e), LabelElement::GraphicCircle(big), LabelElement::DiagonalLine(d), LabelElement::GraphicBox(wide)] =
        labels[0].elements.as_slice()
    else {
        panic!()
    };
    assert_eq!((b.width, b.height, b.border_thickness), (8, 8, 8));
    assert_eq!((c.circle_diameter, c.border_thickness), (3, 1));
    assert_eq!((e.width, e.height), (3, 3));
    assert_eq!((big.circle_diameter, big.border_thickness), (4095, 4095));
    assert_eq!(
        (d.width, d.height, d.border_thickness),
        (32000, 32000, 32000)
    );
    assert_eq!(
        (wide.width, wide.height, wide.border_thickness),
        (32000, 32000, 32000)
    );
}

#[test]
fn equivalent_base64_raw_hex_and_run_length_images_keep_the_same_pixels() {
    for &mode in MODES {
        let draw = |data: &str| {
            zpl(
                &format!(
            "~DGR:LOGO.GRF,4,2,{data}^FT84,56,1^XGR:LOGO.GRF,4,6^FS^FO8,68^GFA,4,4,2,{data}^FS"
        ),
                mode,
                false,
            )
        };
        let expected = draw("FF00FF00");
        assert_eq!(expected.get_pixel(20, 44)[0], 0);
        assert_eq!(expected.get_pixel(52, 44)[0], 255);
        assert_eq!(expected.get_pixel(8, 68)[0], 0);
        for data in ["HF,:", ":B64:/wD/\r\nAA==:0000"] {
            assert!(expected == draw(data), "{mode:?} {data}");
        }
    }
}

#[test]
fn compressed_graphic_input_is_bounded_and_allows_gzip_wrapping() {
    use base64::Engine;
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;
    let decode = |bytes: &[u8]| {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(bytes).unwrap();
        let body = base64::engine::general_purpose::STANDARD.encode(encoder.finish().unwrap());
        labelize::hex::decode_graphic_field_data(&format!(":Z64:{body}:0000"), 1)
    };
    assert_eq!(decode(&[0x81, 0x42]).unwrap(), [0x81, 0x42]);
    assert!(decode(&vec![0xff; 3 * 1024 * 1024 + 1]).is_err());
    assert!(labelize::hex::decode_graphic_field_data(":B64:/w!0:0000", 1).is_err());
}

fn dots(image: &GrayImage, x: u32, y: u32, n: u32) -> String {
    (x..x + n)
        .map(|col| match image.get_pixel(col, y)[0] {
            0 => '#',
            255 => '.',
            _ => '?',
        })
        .collect()
}

#[test]
fn tspl_bitmap_modes_distinguish_paper_from_unpainted_dots() {
    // Both the left and right halves contain paper and ink in the source.
    for &mode in MODES {
        for (blend, expected) in [(0, "..##..##"), (1, "####..##"), (2, "##....##")] {
            for binary in [false, true] {
                let mut job =
                    format!("DIRECTION 1\nCLS\nBAR 3,5,4,1\nBITMAP 3,5,1,1,{blend},").into_bytes();
                job.extend_from_slice(if binary { b"\xcc" } else { b"CC" });
                job.extend_from_slice(b"\nPRINT 1\n");
                let image = render(&job, Language::Tspl, mode, false);
                assert_eq!(dots(&image, 3, 5, 8), expected, "{mode:?} {blend}");
            }
        }
    }
}

#[test]
fn tspl_flip_and_print_direction_transform_the_composited_page() {
    for &mode in MODES {
        for (direction, x, y) in [
            ("1,0", 3, 7),
            ("1,1", 124, 7),
            ("0,0", 124, 88),
            ("0,1", 3, 88),
        ] {
            let job = format!("DIRECTION {direction}\nCLS\nBAR 3,7,2,1\nERASE 4,7,1,1\nPRINT 1\n");
            let image = render(job.as_bytes(), Language::Tspl, mode, true);
            assert_eq!(image.iter().filter(|&&v| v == 0).count(), 1);
            assert_eq!(image.get_pixel(x, y)[0], 0, "{mode:?} {direction}");
        }
    }
    let pages = labelize::parse_labels(Language::Tspl,b"DIRECTION 1,1\nBAR 1,2,3,4\nPRINT 1\nCLS\nBAR 1,2,3,4\nPRINT 1\nDIRECTION 1\nBAR 1,2,3,4\nPRINT 1\n",8).unwrap();
    assert_eq!(
        pages.iter().map(|p| p.mirrored).collect::<Vec<_>>(),
        [true, true, false]
    );
}

#[test]
fn tspl_box_radius_is_in_dots_and_line_endpoints_can_be_reversed() {
    for &mode in MODES {
        let draw = |commands: &str| {
            render(
                format!("CLS\nREFERENCE 2,3\n{commands}\nPRINT 1\n").as_bytes(),
                Language::Tspl,
                mode,
                true,
            )
        };
        let normal = draw("BOX 4,5,118,90,2,2\nDIAGONAL 10,10,80,75,4");
        assert!(normal == draw("BOX 118,90,4,5,2,2\nDIAGONAL 80,75,10,10,4"));
        assert!(
            normal.get_pixel(6, 8)[0] > 128,
            "small radius got rounded to zero"
        );
        assert_eq!(normal.get_pixel(10, 8)[0], 0);
        assert!(normal.get_pixel(49, 46)[0] < 128);
        let other = draw("DIAGONAL 10,75,80,10,4");
        assert!(other == draw("DIAGONAL 80,10,10,75,4"));
        assert!(other != draw("DIAGONAL 10,10,80,75,4"));
    }
}

#[test]
fn epl_and_tspl_axis_aligned_diagonals_cover_both_endpoints() {
    for &mode in MODES {
        for (lang,job) in [(Language::Epl,"N\nR2,3\nLS8,3,2,4,3\nLS3,9,2,3,7\nLS10,7,2,10,7\nP1\n"),
            (Language::Tspl,"CLS\nREFERENCE 2,3\nDIAGONAL 8,3,4,3,2\nDIAGONAL 3,9,3,7,2\nDIAGONAL 10,7,10,7,2\nPRINT 1\n")] {
            let image = render(job.as_bytes(),lang,mode,false);
            assert_eq!(dots(&image,4,6,8),"..#####.");
            assert_eq!(dots(&image,4,10,11),".##.....##.");
            assert_eq!(dots(&image,4,12,11),".##........");
            assert_eq!(image.iter().filter(|&&v|v==0).count(),20);
        }
    }
}

// A 5×3 one-plane file, with inverted palette order, two bytes per plane,
// literal CR/LF in the first scanline and a run in the second. Padding
// (three bits and a whole extra byte) must never become visible.
fn pcx() -> Vec<u8> {
    let mut bytes = vec![0; 128];
    bytes[..4].copy_from_slice(&[10, 5, 1, 1]);
    bytes[8] = 4;
    bytes[10] = 2;
    bytes[16..19].fill(255);
    bytes[65] = 1;
    bytes[66] = 2;
    bytes[80..93].copy_from_slice(b"\nPRINT 1\nN\nP1");
    bytes.extend_from_slice(&[13, 10, 0xc2, 0xff, 0x80, 0]);
    bytes
}

fn check_file(job: &[u8], language: Language, payload: &[u8]) {
    let (detected, formatted) = labelize::format_source(job, None);
    assert_eq!(detected, language);
    assert!(formatted.windows(payload.len()).any(|v| v == payload));
    for bytes in [job, formatted.as_slice()] {
        let labels = labelize::parse_labels(language, bytes, 8).unwrap();
        assert_eq!(labels.len(), 1);
        for &mode in MODES {
            let image = render(bytes, language, mode, false);
            assert_eq!(dots(&image, 5, 9, 8), "....#...");
            assert_eq!(dots(&image, 5, 10, 8), "#####...");
            assert_eq!(dots(&image, 5, 11, 8), "#.......");
            assert_eq!(dots(&image, 0, 19, 6), "..#...");
            assert_eq!(dots(&image, 0, 20, 6), "###...");
            assert_eq!(dots(&image, 0, 21, 6), "......");
            assert_eq!(image.iter().filter(|&&v| v == 0).count(), 11);
        }
    }
}

#[test]
fn pcx_downloads_are_counted_job_local_case_sensitive_and_clipped() {
    let file = pcx();
    for (language,header,commands,recall,delete) in [
        (Language::Tspl, format!("DOWNLOAD F,\"Mark.PCX\",{},",file.len()),
            "\r\nCLS\r\nREFERENCE 2,3\r\nPUTPCX 3,6,\"Mark.PCX\"\r\nPUTPCX -4,16,\"Mark.PCX\"\r\nPRINT 1\r\n",
            "PUTPCX 3,6,\"Mark.PCX\"\nPRINT 1\n","KILL F,\"*.PCX\"\n"),
        (Language::Epl, format!("GM\"Mark.PCX\"{}\r\n",file.len()),
            "\r\nN\r\nR2,3\r\nGG3,6,\"Mark.PCX\"\r\nGG-4,16,\"Mark.PCX\"\r\nP1\r\n",
            "GG3,6,\"Mark.PCX\"\nP1\n","GK\"Mark.PCX\"\nGK\"Mark.PCX\"\n"),
    ] {
        let mut job = header.into_bytes();
        job.extend_from_slice(&file);
        assert!(labelize::parse_labels(language,&job[..job.len()-1],8).is_err());
        let input = [job.as_slice(),commands.as_bytes()].concat();
        check_file(&input, language, &file);
        let two = [input.as_slice(),recall.as_bytes()].concat();
        assert_eq!(labelize::parse_labels(language,&two,8).unwrap().len(),2);
        assert!(labelize::parse_labels(language,recall.as_bytes(),8).is_err());
        assert!(labelize::parse_labels(language,&[input.as_slice(),delete.as_bytes(),recall.as_bytes()].concat(),8).is_err());
        let wrong = recall.replace("Mark","mark");
        assert!(labelize::parse_labels(language,&[input.as_slice(),wrong.as_bytes()].concat(),8).is_err());
    }
}

#[test]
fn tspl_bmp_and_transparent_png_keep_odd_row_width_and_command_boundaries() {
    for (extension, format) in [
        ("BMP", image::ImageFormat::Bmp),
        ("PNG", image::ImageFormat::Png),
    ] {
        let mut img = image::RgbaImage::from_pixel(5, 3, image::Rgba([255; 4]));
        if extension == "PNG" {
            img.get_pixel_mut(0, 0).0 = [0; 4];
        }
        for (x, y) in [(4, 0), (0, 1), (1, 1), (2, 1), (3, 1), (4, 1), (0, 2)] {
            img.get_pixel_mut(x, y).0 = [0, 0, 0, 255];
        }
        let mut file = std::io::Cursor::new(Vec::new());
        img.write_to(&mut file, format).unwrap();
        let file = file.into_inner();
        let mut job = format!("DOWNLOAD \"Art.{extension}\",{},", file.len()).into_bytes();
        job.extend_from_slice(&file);
        job.extend_from_slice(format!("\nCLS\nPUT{extension} 5,9,\"Art.{extension}\"\nPUT{extension} -2,19,\"Art.{extension}\"\nPRINT 1\n").as_bytes());
        check_file(&job, Language::Tspl, &file);
    }
}

fn cpcl(body: &[u8]) -> Vec<u8> {
    [
        b"! 0 203 203 96 1\r\nPAGE-WIDTH 128\r\n".as_slice(),
        body,
        b"\r\nPRINT\r\n",
    ]
    .concat()
}

#[test]
fn cpcl_vertical_bitmaps_preserve_the_raw_data_and_read_upwards() {
    let bytes = [0x81, 0x40, 0x0a, 0x0d, 0x00, 0xff];
    for cmd in ["VEG", "VEXPANDED-GRAPHICS", "VCG", "VCOMPRESSED-GRAPHICS"] {
        let mut body = format!("{cmd} 1 6 5 14 ").into_bytes();
        if cmd.starts_with("VE") {
            body.extend_from_slice(b"8140 0a\r\n0D00FF");
        } else {
            body.extend_from_slice(&bytes);
        }
        body.extend_from_slice(b"\r\nLINE 23 25 24 25 0");
        let job = cpcl(&body);
        let (_, formatted) = labelize::format_source(&job, None);
        if cmd.starts_with("VC") {
            assert!(formatted.windows(6).any(|w| w == bytes));
        }
        for &mode in MODES {
            let image = render(&job, Language::Cpcl, mode, false);
            assert!(image == render(&formatted, Language::Cpcl, mode, false));
            for (i, &b) in bytes.iter().enumerate() {
                for bit in 0..8 {
                    assert_eq!(
                        image.get_pixel(5 + i as u32, 13 - bit)[0] == 0,
                        b & (0x80 >> bit) != 0,
                        "{cmd}"
                    );
                }
            }
            assert_eq!(dots(&image, 22, 25, 4), ".##.");
        }
    }
}

#[test]
fn cpcl_pcx_rotates_real_dots_without_byte_padding_and_respects_page_width() {
    let mut file = pcx();
    // Off-centre last row distinguishes 90° from 270° and 180° from 0°.
    file[132] = 0x40;
    for (cmd, rows) in [
        ("PCX 5 8", vec!["....#", "#####", ".#..."]),
        ("PCX90 5 8", vec!["##.", ".#.", ".#.", ".##", ".#."]),
        ("PCX180 5 8", vec!["...#.", "#####", "#...."]),
        ("PCX270 5 8", vec![".#.", "##.", ".#.", ".#.", ".##"]),
        (
            "PCXMAG 5 8 2 1",
            vec!["........##", "##########", "..##......"],
        ),
    ] {
        let body = [
            cmd.as_bytes(),
            b" ",
            file.as_slice(),
            b"\r\nLINE 60 20 65 20 0",
        ]
        .concat();
        let job = cpcl(&body);
        let (_, formatted) = labelize::format_source(&job, None);
        assert!(formatted.windows(file.len()).any(|s| s == file));
        for &mode in MODES {
            let image = render(&job, Language::Cpcl, mode, false);
            for (i, row) in rows.iter().enumerate() {
                assert_eq!(
                    dots(&image, 5, 8 + i as u32, row.len() as u32),
                    *row,
                    "{cmd}"
                );
            }
            assert_eq!(dots(&image, 60, 20, 7), "######.");
        }
    }
    let job = cpcl(
        &[
            b"PAGE-WIDTH 4\nPCX 0 0 ".as_slice(),
            &file,
            b"\nLINE 0 20 1 20 0",
        ]
        .concat(),
    );
    let label = labelize::parse_labels(Language::Cpcl, &job, 8).unwrap();
    assert_eq!(label[0].elements.len(), 1);
}

#[test]
fn cpcl_justifies_boxes_axes_and_images_without_moving_diagonals() {
    let body = b"CENTER 100\nBOX 10 2 29 12 1\nRIGHT 100\nLINE 10 20 29 20 1\nEG 1 1 5 32 FF\nLINE 5 40 7 42 0\nLEFT\nBOX 29 60 10 50 1";
    for &mode in MODES {
        let image = render(&cpcl(body), Language::Cpcl, mode, false);
        assert_eq!(dots(&image, 44, 2, 22), ".####################.");
        assert_eq!(dots(&image, 44, 4, 22), ".##................##.");
        assert_eq!(dots(&image, 44, 12, 22), "......................");
        assert_eq!(dots(&image, 79, 20, 22), ".####################.");
        assert_eq!(dots(&image, 91, 32, 10), ".########.");
        assert_eq!(image.get_pixel(5, 40)[0], 0);
        assert_eq!(dots(&image, 9, 50, 22), ".####################.");
    }
}

#[test]
fn cpcl_image_xor_persists_but_patterns_reset_and_skip_inverse_strokes() {
    let job = [
        cpcl(b"PATTERN 50\nBOX 0 9 15 25 7\nIMAGE XOR\nLINE 0 8 15 8 7\nRL 0 8 15 8 7"),
        cpcl(b"IMAGE invalid\nL 1 4 5 4 1\nT 0 0 8 10 X\nIMAGE OR\nT 0 0 20 10 X"),
    ]
    .concat();
    let labels = labelize::parse_labels(Language::Cpcl, &job, 8).unwrap();
    assert_eq!(labels.len(), 2);
    let [LabelElement::GraphicField(tile), a, b] = labels[0].elements.as_slice() else {
        panic!()
    };
    assert_eq!(tile.position.y, 8);
    assert!(a.is_reverse_print() && b.is_reverse_print());
    assert_eq!(
        labels[1]
            .elements
            .iter()
            .map(LabelElement::is_reverse_print)
            .collect::<Vec<_>>(),
        [true, true, false]
    );
    let img = render(
        &cpcl(b"PATTERN 50\nBOX 0 9 15 25 7\nIMAGE XOR\nLINE 0 8 15 8 7\nRL 0 8 15 8 7"),
        Language::Cpcl,
        OutputMode::Raster,
        false,
    );
    for y in 8..24 {
        assert_eq!(
            dots(&img, 0, y, 8),
            if y % 2 == 0 { ".#.#.#.#" } else { "#.#.#.#." }
        );
    }
    assert_eq!(img.iter().filter(|&&v| v == 0).count(), 128);
}

fn dpl(body: &str) -> Vec<u8> {
    format!("\x02L\rm\r{body}\rE\r").into_bytes()
}

#[test]
fn dpl_polygons_close_in_bottom_up_coordinates_and_preserve_concavities() {
    // At 8 dpmm in metric mode every 5 units give 4 dots. The concave
    // corner is at column 20 and row 20 before the offsets.
    let job = dpl("C0005\rR0010\r1X1100100100010P00100010010004000250040002500250040002500400010");
    for &mode in MODES {
        let image = render(&job, Language::Dpl, mode, false);
        for (x, y, p) in image.enumerate_pixels() {
            let row = 95 - y;
            let expected =
                (12..=36).contains(&x) && (16..=40).contains(&row) && (x <= 24 || row <= 28);
            assert_eq!(p[0] == 0, expected, "({x},{y}) {mode:?}");
        }
        let line = render(
            &dpl("1X1100000100010P001000100300030"),
            Language::Dpl,
            mode,
            false,
        );
        assert_eq!(line.iter().filter(|&&v| v == 0).count(), 17);
        for x in 8..=24 {
            assert_eq!(line.get_pixel(x, 95 - x)[0], 0);
        }
    }
}

#[test]
fn dpl_circle_uses_center_and_radius_and_clips_at_the_origin() {
    for &mode in MODES {
        let image = render(
            &dpl("1X1100000500050C00100010020\r1X1100100000000C00100010010"),
            Language::Dpl,
            mode,
            true,
        );
        assert_eq!(image.get_pixel(40, 55)[0], 255);
        assert!((23..=25).any(|x| image.get_pixel(x, 55)[0] < 128));
        assert!((70..=72).any(|y| image.get_pixel(40, y)[0] < 128));
        assert_eq!(image.get_pixel(0, 95)[0], 0);
        assert_eq!(image.get_pixel(9, 95)[0], 255);
        assert_eq!(image.get_pixel(0, 86)[0], 255);
    }
}

#[test]
fn dpl_fill_density_is_measured_inside_the_stroke_and_bad_records_fail() {
    for (pattern, count) in [
        (0, 0),
        (1, 256),
        (2, 16),
        (3, 32),
        (4, 64),
        (5, 96),
        (6, 128),
    ] {
        let image = render(
            &dpl(&format!(
                "1X11{pattern:03}00100010P0010001004000100040004000100040"
            )),
            Language::Dpl,
            OutputMode::Raster,
            false,
        );
        let ink = image
            .enumerate_pixels()
            .filter(|(x, y, p)| (12..28).contains(x) && (12..28).contains(&(95 - y)) && p[0] == 0)
            .count();
        assert_eq!(ink, count, "pattern {pattern}");
    }
    for bad in [
        "1X1100000100010C0010001000",
        "1X1100000100010C00100010000",
        "1X1101200100010C00100010010",
        "1X1100000100010P0010001",
        "1X1100000100010P0010001002000",
        "1X1100000100010P001000199999999",
        "1X1100000100010P00100010000NaN0",
        "2X1100000100010C00100010010",
    ] {
        assert!(
            labelize::parse_labels(Language::Dpl, &dpl(bad), 8).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn dpl_xor_does_not_cancel_asymmetric_corners_or_leak_to_the_next_format() {
    let job =
        dpl("1X1100000100010L050030\rA1\r1X1100000100010B050030005010\rA2\r1X1100000100010L005005");
    for &mode in MODES {
        let image = render(&job, Language::Dpl, mode, false);
        for (x, y, p) in image.enumerate_pixels() {
            let row = 95 - y;
            let ink = ((16..40).contains(&x) && (12..28).contains(&row))
                || ((8..12).contains(&x) && (8..12).contains(&row));
            assert_eq!(p[0] == 0, ink, "{x},{y} {mode:?}");
        }
    }
    let two = [
        dpl("A1\r1X1100000100010L010010"),
        dpl("1X1100000100010L010010"),
    ]
    .concat();
    let pages = labelize::parse_labels(Language::Dpl, &two, 8).unwrap();
    assert!(pages[0].elements[0].is_reverse_print());
    assert!(!pages[1].elements[0].is_reverse_print());
}

#[test]
fn dpl_pcx_header_does_not_eat_the_file_signature_or_rotate_padding() {
    let mut file = pcx();
    file[132] = 0x40;
    for (kind, rows) in [
        ('p', ["....#", "#####", ".#..."]),
        ('P', ["...#.", "#####", "#...."]),
    ] {
        for eol in ["\r", "\r\n"] {
            let job = [
                format!("\x02ID{kind}Logo{eol}").as_bytes(),
                &file,
                b"\r\x02L\rm\r1Y1100000050010Logo\rE\r",
            ]
            .concat();
            let (_, formatted) = labelize::format_source(&job, None);
            assert!(formatted.windows(file.len()).any(|v| v == file));
            for input in [&job, &formatted] {
                let image = render(input, Language::Dpl, OutputMode::Raster, false);
                for (y, row) in rows.iter().enumerate() {
                    assert_eq!(dots(&image, 8, 89 + y as u32, 5), *row);
                }
            }
        }
    }
}

#[test]
fn labelary_graphics_captures_match_their_manifest() {
    use sha2::{Digest, Sha256};
    let unit = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/unit");
    let manifest: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../testdata/unit/zpl-graphic-provenance.json"
    ))
    .unwrap();
    let mut names = std::collections::HashSet::new();
    for entry in manifest["fixtures"].as_array().unwrap() {
        let name = entry["fixture"].as_str().unwrap();
        assert!(names.insert(name));
        let src = unit.join(name);
        for (path, key) in [
            (src.clone(), "source_sha256"),
            (src.with_extension("png"), "reference_sha256"),
        ] {
            let digest = Sha256::digest(std::fs::read(&path).unwrap());
            assert_eq!(
                digest
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>(),
                entry[key].as_str().unwrap(),
                "{}",
                path.display()
            );
        }
    }
    assert_eq!(names.len(), 8);
}

#[test]
fn delete_patterns_respect_device_and_extension_for_saved_and_downloaded_graphics() {
    let setup = b"^XA^DFR:logo.ZPL^FO10,10^GB1,1,1^FS^XZ\
        ^XA^FO1,1^GB2,2,2^FS^ISR:LOGOA.GRF,N^XZ\
        ~DGR:LOGOB.GRF,1,1,80~DGE:LOGOB.GRF,1,1,40~DGR:OTHER.GRF,1,1,20";
    let mut parser = ZplParser::new();
    parser.parse(setup).unwrap();
    let labels = parser
        .parse(
            b"^XA^IDlog*^FS^ILLOGOA^FS^FO2,2^IMLOGOA^FS^XGLOGOB,2,2^FS\
        ^IME:LOGOB^FS^IMOTHER^FS^XFR:logo.ZPL^FS^XZ",
        )
        .unwrap();
    assert!(matches!(&labels[0].elements[..],
        [LabelElement::GraphicField(a), LabelElement::GraphicField(b), LabelElement::GraphicBox(_)]
        if a.data == [0x40] && b.data == [0x20]));
    let labels = parser
        .parse(b"^XA^IDR:log*.*^FS^XFR:logo.ZPL^FS^IMOTHER^FS^XZ")
        .unwrap();
    assert!(matches!(&labels[0].elements[..], [LabelElement::GraphicField(b)] if b.data == [0x20]));
    let labels = parser
        .parse(b"^XA^IDR:*.GRF^FS^IMOTHER^FS^IME:LOGOB^FS^XZ")
        .unwrap();
    assert!(matches!(&labels[0].elements[..], [LabelElement::GraphicField(b)] if b.data == [0x40]));
}

#[test]
fn monochrome_pcx_respects_the_two_active_palette_entries() {
    for (gray, expected_ink) in [(255, 0), (1, 15), (0, 8)] {
        // Five real pixels on each of three lines, with both bit values.
        let mut file = pcx();
        file[16..22].fill(gray);
        if gray == 0 {
            // Pillow writes white padding into unused palette entries 8–15.
            file[40..64].fill(255);
        }
        let size = file.len();
        let jobs = [
            (
                Language::Zpl,
                [
                    format!("~DYR:I,B,X,{size},,").as_bytes(),
                    &file,
                    b"^XA^FO2,3^IMI.PCX^FS^XZ",
                ]
                .concat(),
            ),
            (
                Language::Epl,
                [
                    format!("GM\"I\"{size}\n").as_bytes(),
                    &file,
                    b"\nN\nGG2,3,\"I\"\nP1\n",
                ]
                .concat(),
            ),
            (
                Language::Tspl,
                [
                    format!("DOWNLOAD \"I.PCX\",{size},").as_bytes(),
                    &file,
                    b"\nCLS\nPUTPCX 2,3,\"I.PCX\"\nPRINT 1\n",
                ]
                .concat(),
            ),
            (
                Language::Cpcl,
                cpcl(&[b"PCX 2 3 ".as_slice(), &file].concat()),
            ),
            (
                Language::Dpl,
                [
                    b"\x02IDpLogo\r".as_slice(),
                    &file,
                    b"\r\x02L\rm\r1Y1100000050010Logo\rE\r",
                ]
                .concat(),
            ),
        ];
        for (language, job) in jobs {
            for &mode in MODES {
                let image = render(&job, language, mode, false);
                let count = image.iter().filter(|&&v| v == 0).count();
                assert_eq!(count, expected_ink, "{language:?} {mode:?} palette {gray}");
            }
        }
    }
}

#[test]
fn epl_missing_palette_and_all_header_separators_preserve_the_first_pcx_byte() {
    let mut file = pcx();
    file[16..64].fill(0);
    for separator in ["\r", "\n", "\r\n"] {
        let mut job = format!("GM\"M\"{}{separator}", file.len()).into_bytes();
        job.extend(&file);
        job.extend(b"\nN\nGG2,3,\"M\"\nP1\n");
        let (_, formatted) = labelize::format_source(&job, Some(Language::Epl));
        assert!(formatted.windows(file.len()).any(|w| w == file));
        for bytes in [&job, &formatted] {
            let image = render(bytes, Language::Epl, OutputMode::Raster, false);
            assert_eq!(dots(&image, 2, 3, 8), "####....");
            assert_eq!(dots(&image, 2, 4, 8), "........");
            assert_eq!(dots(&image, 2, 5, 8), ".####...");
        }
    }
    let truncated = b"GW0,0,2,9,\r\n  N \x00\xff\n ";
    assert_eq!(
        labelize::format_source(truncated, Some(Language::Epl)).1,
        truncated
    );
}

#[test]
fn pcx_colour_indices_use_the_trailing_palette_without_swallowing_commands() {
    let mut file = pcx();
    file.truncate(128);
    file[3] = 8;
    file[10] = 0;
    file[66] = 6;
    file.extend([0, 1, 1, 0, 1, 1, 12]);
    file.extend([255, 255, 255, 32, 64, 96]);
    file.resize(128 + 6 + 769, 0);
    let cpcl_job = cpcl(&[b"PCX 3 4 ".as_slice(), &file].concat());
    assert!(labelize::parse_labels(Language::Cpcl, &cpcl_job, 8).is_err());
    let mut job = format!("DOWNLOAD \"M.PCX\",{},", file.len()).into_bytes();
    job.extend(&file);
    assert!(labelize::parse_labels(Language::Tspl, &job[..job.len() - 10], 8).is_err());
    job.extend(b"\r\nCLS\nPUTPCX 3,4,\"M.PCX\"\nBAR 10,4,3,1\nPRINT 1\n");
    let (_, formatted) = labelize::format_source(&job, Some(Language::Tspl));
    assert!(formatted.windows(file.len()).any(|w| w == file));
    let image = render(&formatted, Language::Tspl, OutputMode::Raster, false);
    assert_eq!(dots(&image, 3, 4, 11), ".##.#..###.");
}

#[test]
fn distant_diagonals_only_visit_visible_dots_and_preserve_their_slope() {
    for &mode in MODES {
        for aa in [false, true] {
            for t in [1, 4] {
                let job = format!(
                    "N\nLS-900000000,-900000000,{t},900000000,900000000\n\
                    LS2147483600,2147483600,2,2147483647,2147483647\nP1\n"
                );
                let image = render(job.as_bytes(), Language::Epl, mode, aa);
                assert_eq!(
                    image.iter().filter(|&&v| v == 0).count(),
                    96 * t,
                    "{mode:?}"
                );
                assert_eq!(image.get_pixel(0, 0)[0], 0);
                assert_eq!(image.get_pixel(95, 95)[0], 0);
            }
        }
    }
}

#[test]
fn downloaded_pcx_roundtrips_as_binary_and_ignores_unrelated_graphic_deletions() {
    let mut pcx = pcx();
    pcx[80..90].copy_from_slice(b"^XZ~EG^XA\0");
    let payload = [
        format!("~DYR:TAG,B,X,{},,", pcx.len()).as_bytes(),
        &pcx,
        b"^XA^ID*.GRF^FS^FO2,3^IMtag.pcx^FS^FO20,10^XGR:TAG.PCX,3,2^FS\
        ^IDR:TAG.*^FS^FO40,20^IMTAG.PCX^FS^XZ",
    ]
    .concat();
    let (_, formatted) = labelize::format_source(&payload, Some(Language::Zpl));
    assert!(formatted.windows(pcx.len()).any(|part| part == pcx));
    for input in [&payload, &formatted] {
        let labels = labelize::parse_labels(Language::Zpl, input, 8).unwrap();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].elements.len(), 2);
        for &mode in MODES {
            let im = render(input, Language::Zpl, mode, false);
            assert_eq!(dots(&im, 2, 3, 8), "....#...");
            assert_eq!(dots(&im, 20, 11, 16), "............###.");
            assert_eq!(dots(&im, 20, 12, 16), "###############.");
            assert_eq!(dots(&im, 20, 15, 16), "###.............");
            assert_eq!(im.iter().filter(|&&px| px == 0).count(), 49);
        }
    }
}

#[test]
fn truncated_and_oversized_graphic_streams_fail_without_printing_embedded_commands() {
    for lang in [
        Language::Tspl,
        Language::Epl,
        Language::Cpcl,
        Language::Zpl,
        Language::Dpl,
    ] {
        for fault in ["truncated run", "long run", "huge plane"] {
            let mut file = pcx();
            match fault {
                "truncated run" => {
                    file.truncate(131);
                }
                "long run" => file[130] = 0xff,
                _ => file[8..10].copy_from_slice(&64000_u16.to_le_bytes()),
            }
            let (header, tail) = match lang {
                Language::Tspl => (
                    format!("DOWNLOAD \"T.PCX\",{},", file.len()),
                    "\nCLS\nPRINT 1\n",
                ),
                Language::Epl => (format!("GM\"T\"{}\r\n", file.len()), "\nN\nP1\n"),
                Language::Cpcl => ("! 0 203 203 96 1\nPCX 1 1 ".to_owned(), "\nPRINT\n"),
                Language::Zpl => (format!("~DYR:T,B,X,{},,", file.len()), "^XA^IMT.PCX^FS^XZ"),
                Language::Dpl => ("\x02IDpT\r".to_owned(), "\r\x02L\r1Y1100000200020T\rE\r"),
            };
            // DPL has no PCX byte count or mandatory trailing separator.
            // EOF is the only unambiguous way to truncate a binary run.
            let tail = if lang == Language::Dpl && fault == "truncated run" {
                ""
            } else {
                tail
            };
            let job = [header.as_bytes(), &file, tail.as_bytes()].concat();
            assert!(
                labelize::parse_labels(lang, &job, 8).is_err(),
                "{lang:?} {fault}"
            );
        }
    }
}

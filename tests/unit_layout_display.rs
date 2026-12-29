//! Geometry and state transitions, in addition to full-page reference images.
use image::{imageops, GrayImage};
use labelize::elements::label_element::LabelElement;
use labelize::job::{
    prepare, prepare_with_report, AnalysisTarget, JobOptions, MediaPolicy, Source, Visibility,
};
use labelize::{DrawerOptions, LabelInfo, Language, OutputMode, Renderer};

const MODES: &[OutputMode] = &[
    OutputMode::Raster,
    #[cfg(feature = "vector")]
    OutputMode::Vector,
];

fn draw(label: &LabelInfo, mode: OutputMode, w: u32, h: u32, aa: bool) -> GrayImage {
    let opts = DrawerOptions {
        label_width_mm: f64::from(w) / 8.,
        label_height_mm: f64::from(h) / 8.,
        antialias: aa,
        ..DrawerOptions::default()
    };
    let bytes = match mode {
        #[cfg(feature = "vector")]
        OutputMode::Vector => labelize::LabelScene::new(label, opts)
            .unwrap()
            .to_png(labelize::ScenePngOptions {
                scale: 1.,
                antialias: aa,
            })
            .unwrap(),
        _ => {
            let mut png = vec![];
            Renderer::new()
                .draw_label_as_png(label, &mut png, opts)
                .unwrap();
            png
        }
    };
    image::load_from_memory(&bytes).unwrap().into_luma8()
}

fn page(lang: Language, job: &str, mode: OutputMode) -> GrayImage {
    let labels = lang.parse(job.as_bytes(), 8).unwrap();
    assert_eq!(labels.len(), 1, "{job}");
    draw(&labels[0], mode, 480, 320, false)
}

fn bounds(img: &GrayImage) -> [u32; 4] {
    let mut b = [img.width(), img.height(), 0, 0];
    for (x, y, _) in img.enumerate_pixels().filter(|(_, _, p)| p[0] < 128) {
        b = [
            x.min(b[0]),
            y.min(b[1]),
            (x + 1).max(b[2]),
            (y + 1).max(b[3]),
        ];
    }
    assert!(b[2] > b[0] && b[3] > b[1], "page lost all ink");
    b
}

#[test]
fn labelary_layout_sources_and_captures_are_pinned_together() {
    use sha2::{Digest, Sha256};
    let unit = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/unit");
    let manifest: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../testdata/unit/zpl-layout-provenance.json"
    ))
    .unwrap();
    let mut names = std::collections::HashSet::new();
    for pair in manifest["fixtures"].as_array().unwrap() {
        let name = pair["fixture"].as_str().unwrap();
        assert!(names.insert(name));
        let source = unit.join(name);
        for (path, key) in [
            (source.clone(), "source_sha256"),
            (source.with_extension("png"), "reference_sha256"),
        ] {
            let digest = Sha256::digest(std::fs::read(&path).unwrap());
            assert_eq!(
                digest
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>(),
                pair[key],
                "{}",
                path.display()
            );
        }
    }
    assert_eq!(names.len(), 22);
}

#[test]
fn zpl_page_settings_survive_copies_formats_and_explicit_resets() {
    let mut parser = labelize::ZplParser::new();
    let data = b"^XA^PO i ^PMY^LH21,32^FO7,11^GB101,38,38^FS^PQ2^XZ\
                 ^XA^FO7,11^GB101,38,38^FS^XZ\
                 ^XA^FO7,11^GB101,38,38^FS^PON^XZ";
    let labels = parser.parse(data).unwrap();
    assert_eq!(labels.len(), 4);
    let reset = parser.parse(b"^XA^PMN^FO7,11^GB101,38,38^FS^XZ").unwrap();
    for &mode in MODES {
        let normal = draw(&reset[0], mode, 481, 321, false);
        assert_eq!(bounds(&normal), [28, 43, 129, 81]);
        for label in &labels[..3] {
            assert!(draw(label, mode, 481, 321, false) == imageops::flip_vertical(&normal));
        }
        assert!(draw(&labels[3], mode, 481, 321, false) == imageops::flip_horizontal(&normal));
    }
}

#[cfg(feature = "vector")]
#[test]
fn integral_page_edges_reflect_the_finished_scene_samples_at_each_scale() {
    use labelize::{LabelScene, ScenePngOptions};
    let opts = DrawerOptions {
        label_width_mm: 40.,
        label_height_mm: 26.,
        ..DrawerOptions::default()
    };
    let build = |ops: &str| {
        let job = format!(
            "^XA^PW251^FO23,22^A0N,41,39^FD9.99^FS^FO4,93^GE152,58,4^FS\
             ^FO212,99^GD96,81,4,B,R^FS{ops}^XZ"
        );
        let label = Language::Zpl.parse(job.as_bytes(), 8).unwrap();
        LabelScene::new(&label[0], opts.clone()).unwrap()
    };
    let page = build("");
    for (setting, transform) in [
        (
            "^PMY",
            imageops::flip_horizontal::<GrayImage> as fn(&GrayImage) -> GrayImage,
        ),
        ("^POI", imageops::rotate180),
        ("^POI^PMY", imageops::flip_vertical),
    ] {
        let target = build(setting);
        for (scale, antialias) in [(1., false), (1.5, true), (3., true)] {
            let render = |scene: &LabelScene| {
                let png = scene.to_png(ScenePngOptions { scale, antialias }).unwrap();
                image::load_from_memory(&png).unwrap().into_luma8()
            };
            assert!(
                render(&target) == transform(&render(&page)),
                "{setting} {scale}"
            );
        }
    }
}

#[test]
fn zpl_continuation_resolves_only_the_omitted_coordinate() {
    for &mode in MODES {
        // The lower-right corner, including home and both shifts, is (160,110).
        let start = "^XA^LH40,20^LS10^LT20^FO30,10^GB100,60,60^FS";
        for (short, full) in [
            ("", "130,70"),
            (",127", "130,127"),
            ("196,", "196,70"),
            ("0,", "0,70"),
            (",0", "130,0"),
            (",176,1", "130,176,1"),
        ] {
            for tail in [
                "^GB35,21,18^FS",
                "^A0N,24,24^FD123^FS",
                "^BY2^BCR,41,N^FD1234^FS",
                "^BQN,2,3^FDQA,1234^FS",
                "^GFA,8,8,1,F0783C1E0F1E3C78^FS",
            ] {
                let render =
                    |pos: &str| page(Language::Zpl, &format!("{start}^FT{pos}{tail}^XZ"), mode);
                assert!(render(short) == render(full), "{mode:?} {short} {tail}");
            }
        }
    }
}

#[test]
fn zpl_maxicode_continues_at_the_symbol_edge() {
    // The 8 dpmm symbol is 200 × 193 dots. Start with an unrelated endpoint
    // so a backend that forgets to advance draws a visible misplaced marker.
    for &mode in MODES {
        for (anchor, x, y) in [
            ("^FO38,29", 238, 222),
            ("^FO418,29,1", 218, 222),
            ("^FT38,228", 238, 228),
            ("^FT418,228,1", 218, 228),
        ] {
            let render = |pos: &str| {
                page(
                    Language::Zpl,
                    &format!("^XA^FO55,8^GB34,6,6^FS{anchor}^BD4^FDHELLO WORLD^FS^FT{pos}^GB20,9,9^FS^XZ"),
                    mode,
                )
            };
            for (short, full) in [
                (",294", format!("{x},294")),
                ("447,", format!("447,{y}")),
                ("", format!("{x},{y}")),
            ] {
                assert!(render(short) == render(&full), "{mode:?} {anchor} {short}");
            }
        }
    }
}

#[test]
fn zpl_recalled_downloads_preserve_page_and_field_origins() {
    let bitmap = "~DGR:A.GRF,16,2,FFFF800180018001800180018001FFFF\n";
    let offsets = "^LH18,25^LS3";
    for &mode in MODES {
        for (command, expected) in [
            ("^IL", [0, 0, 16, 8]),
            ("^IM", [55, 75, 71, 83]),
            ("^XG", [55, 75, 71, 83]),
        ] {
            let field = format!("^FO40,50{command}R:A.GRF^FS");
            for transform in ["", "^LT7", "^LT9^PMY", "^POI^LT6"] {
                let direct = format!("{bitmap}^XA{offsets}{field}{transform}^XZ");
                let stored = format!(
                    "{bitmap}^XA^DFR:LOAD.ZPL^FS{field}^XZ^XA{offsets}^XFR:LOAD.ZPL^FS{transform}^XZ"
                );
                let control = page(Language::Zpl, &direct, mode);
                if transform.is_empty() {
                    assert_eq!(bounds(&control), expected);
                }
                assert!(
                    control == page(Language::Zpl, &stored, mode),
                    "{mode:?} {command} {transform}"
                );
            }
        }
    }
}

#[test]
fn zpl_fixed_cells_advance_to_whole_dots_after_every_field() {
    // The final dot of a positive run belongs to the field. Following
    // fields start there, even if the preceding glyph is a space.
    for &mode in MODES {
        for (code, size, data, width) in [
            ("GS", "24,48", "A", 52),
            ("AB", "22,21", "7", 27),
            ("AA", "18,20", "7", 24),
            ("AD", "18,20", "7", 24),
        ] {
            let cell = format!("^{code}N,{size}^FD{data}^FS");
            let chain = format!("^FT65,92{cell}{}", format!("^FT{cell}").repeat(5));
            let run = format!("^FT65,92^{code}N,{size}^FD     {data}^FS");
            for (fields, x) in [(chain, 65 + 6 * (width - 1)), (run, 65 + 6 * width - 1)] {
                let render = |x: &str| {
                    page(
                        Language::Zpl,
                        &format!("^XA{fields}^FT{x},180^GB16,14,14^FS^XZ"),
                        mode,
                    )
                };
                assert!(render("") == render(&x.to_string()), "{mode:?} {fields}");
            }
        }
    }
}

#[test]
fn zpl_reversed_text_continues_at_the_dot_outside_the_cell() {
    for &mode in MODES {
        for (orientation, size, align, implicit, explicit) in [
            ('I', 40, 0, ",300", "364,300"),
            ('B', 40, 0, "450,", "450,199"),
            ('I', 40, 1, ",300", "365,300"),
            ('R', 22, 0, ",300", "371,300"),
            ('I', 22, 0, "450,", "450,206"),
            ('B', 22, 0, ",300", "381,300"),
        ] {
            let render = |pos: &str| {
                page(
                    Language::Zpl,
                    &format!("^XA^FO365,200,{align}^A0{orientation},{size},{size}^FD123^FS^FT{pos}^GB9,14,9^FS^XZ"),
                    mode,
                )
            };
            assert!(
                render(implicit) == render(explicit),
                "{mode:?} {orientation} {size} {align}"
            );
        }
    }
}

#[test]
fn zpl_media_is_chosen_at_the_first_field_not_retroactively() {
    use Source::*;
    let job = prepare(
        b"^XA^PW400^LL280^FO10,10^GB50,20,8^FS^PW300^LL240^PQ2^XZ\
          ^XA^FO20,10^GB32,42,7^FS^XZ^XA^FO20,10^GB32,42,7^FS^XZ",
        &JobOptions::default(),
    )
    .unwrap();
    for (i, p) in job.pages().iter().enumerate() {
        let g = p.geometry();
        let source = if i == 3 { Inherited } else { Declared };
        assert_eq!(g.size(), if i < 2 { (400, 280) } else { (300, 240) });
        assert_eq!((g.width_source, g.height_source), (source, source));
    }
    assert_eq!(job.pages().len(), 4);
}

#[test]
fn zpl_recalled_media_respects_declaration_order() {
    let input = b"^XA^DFR:SIZE.ZPL^FS^PW410^LL210^FO10,10^GB40,55,7^FS^PW320^LL270^XZ\
        ^XA^PW280^LL180^FO10,10^GB40,55,7^FS^XZ\
        ^XA^XFR:SIZE.ZPL^FS^XZ^XA^FO10,10^GB40,55,7^FS^XZ\
        ^XA^PW350^LL200^FO4,8^GB11,43,4^FS^XFR:SIZE.ZPL^FS^XZ";
    let job = prepare(input, &JobOptions::default()).unwrap();
    let sizes: Vec<_> = job.pages().iter().map(|p| p.geometry().size()).collect();
    assert_eq!(sizes, [(280, 180), (410, 210), (320, 270), (350, 200)]);
}

#[test]
fn nested_formats_resolve_local_offsets_fixed_angles_and_bound_fields_once() {
    let nested = "^XA^DFR:A.ZPL^FS^FO240,150^BY2^BC,60,N^FN1^FS^XZ\
        ^XA^DFR:B.ZPL^FS^LH26,25^XFR:A.ZPL^FS^FN1^FD1234^FS^FO60,30^GB24,50,18^FS^XZ\
        ^XA^LH85,40^LS11^LT12^FWR,1^XFR:B.ZPL^FS^XZ";
    let flat =
        "^XA^LH26,25^LS11^LT12^FWR,1^FO240,150^BY2^BC,60,N^FD1234^FS^FO60,30^GB24,50,18^FS^XZ";
    for &mode in MODES {
        assert!(
            page(Language::Zpl, nested, mode) == page(Language::Zpl, flat, mode),
            "{mode:?}"
        );
    }
}

#[test]
fn zpl_half_dots_round_before_coordinate_signs_and_offsets() {
    let job = "^XA^LH-15.5,15.5^LS-15.5^LT-15.5^FO-15.5,15.5^GB12,18,12^FS\
               ^FT-0.5,60.5^GB30,4,4^FS^XZ";
    let expected = "^XA^FO45,17^GB12,18,12^FS^FT30,62^GB30,4,4^FS^XZ";
    for &mode in MODES {
        assert!(page(Language::Zpl, job, mode) == page(Language::Zpl, expected, mode));
    }
}

#[test]
fn zpl_metric_origins_and_lengths_share_the_output_density() {
    for density in [6, 8, 12, 24] {
        let data = b"^XA^MUM^PW60^LL40^LH5,3^LS1^LT2^FO4,8^GB15,4,4^FS^XZ";
        let opts = JobOptions {
            dpmm: density,
            ..JobOptions::default()
        };
        let job = prepare(data, &opts).unwrap();
        let d = density as u32;
        assert_eq!(job.pages()[0].geometry().size(), (60 * d, 40 * d));
        let label = &Language::Zpl.parse(data, density).unwrap()[0];
        let LabelElement::GraphicBox(b) = &label.elements[0] else {
            panic!()
        };
        assert_eq!((b.position.x, b.position.y), (8 * density, 13 * density));
        assert_eq!((b.width, b.height), (15 * density, 4 * density));
    }
}

#[test]
fn zpl_format_replay_uses_local_delimiters_and_caller_defaults() {
    let bar = "^FO15,20^BC,36,N^FD1234^FS";
    let shape = "^FO9,12^GB25,14,10^FS";
    for (before, body, after) in [
        ("^BY3", bar, "^FO34,150^BC,48,N^FD456^FS"),
        ("^MUM", shape, "^MUD^FO80,90^GB41,80,8^FS"),
        ("^FO0,0^GB230,160,160^FS^LRY", shape, "^LRN"),
        ("^FO0,0^GB230,160,160^FS", "^FO12,26^GB70,44,8^FR^FS", ""),
        ("^LH30,27^FWR", "^FO46,60^A0,32,24^FD44^FS", shape),
        (
            "^LH52,35",
            "^FO10,12^GFA,4,4,1,F0808000^FS^FT^GB22,15,8^FS",
            shape,
        ),
    ] {
        let stored = format!("^XA^DFR:JOB.ZPL^FS{body}^XZ^XA{before}^XFR:JOB.ZPL^FS{after}^XZ");
        let inline = format!("^XA{before}{body}{after}^XZ");
        for &mode in MODES {
            let render = |job: &str| page(Language::Zpl, job, mode);
            let expected = render(&inline);
            bounds(&expected);
            assert!(render(&stored) == expected, "{mode:?} {stored}");
        }
    }
    let stored = "^XA^CD;^DFR:R.ZPL^FS^FO155;112^A0R;31;24^FN2^FS^CD,^XZ\
                  ^XA^LH80,20^XFR:R.ZPL^FS^FN2^FDS;1,2^FS^FO50,31^GB32,25,8^FS^XZ";
    let inline = "^XA^LH80,20^FO155,112^A0R,31,24^FDS;1,2^FS^FO50,31^GB32,25,8^FS^XZ";
    for &mode in MODES {
        assert!(page(Language::Zpl, stored, mode) == page(Language::Zpl, inline, mode));
    }
}

#[test]
fn zpl_stored_text_properties_apply_in_order_at_recall_only() {
    let on = "^PA0,1,1,1";
    let off = "^PA0,0,0,0";
    let first = "^FO15,18^ALN,40,40^FDسلام 123^FS";
    let second = "^FO15,118^ALN,40,40^FDسلام 123^FS";
    let recall = "^XFR:TEXT.ZPL^FS";
    let save = |body: &str| format!("^XA^CI28^DFR:TEXT.ZPL^FS{body}^XZ");
    for &mode in MODES {
        let render = |prefix: &str, body: &str| {
            page(Language::Zpl, &format!("{prefix}^XA^CI28{body}^XZ"), mode)
        };
        let shaped = render("", &format!("{on}{first}"));
        let plain = render("", &format!("{off}{first}"));
        assert!(shaped != plain);

        // Downloading must not change the caller's defaults. An omitted
        // setting inherits them, and an explicit reset overrides them.
        let stored = save(&format!("{on}{first}"));
        assert!(render(&stored, first) == plain);
        assert!(render(&stored, &format!("{off}{recall}")) == shaped);
        assert!(render(&save(first), &format!("{on}{recall}")) == shaped);
        assert!(render(&save(&format!("{off}{first}")), &format!("{on}{recall}")) == plain);

        let mixed = format!("{on}{first}{off}{second}");
        assert!(render(&save(&mixed), &format!("{off}{recall}")) == render("", &mixed));
        let nested = format!("{stored}^XA^CI28^DFR:OUT.ZPL^FS{recall}{second}^XZ");
        assert!(
            render(&nested, &format!("{off}^XFR:OUT.ZPL^FS"))
                == render("", &format!("{on}{first}{second}"))
        );
    }
}

fn finding(data: &[u8], mode: OutputMode) -> labelize::job::Finding {
    let opts = JobOptions {
        width_mm: 60.,
        height_mm: 40.,
        media: MediaPolicy::Fixed,
        ..JobOptions::default()
    };
    let target = AnalysisTarget {
        output: labelize::OutputOptions {
            mode,
            ..Default::default()
        },
        antialias: false,
        ..Default::default()
    };
    let job = prepare_with_report(data, &opts, &target).unwrap();
    let findings = &job.report().pages[0].findings;
    findings
        .iter()
        .find(|f| f.visibility.is_some())
        .unwrap_or_else(|| panic!("{findings:?}"))
        .clone()
}

#[test]
fn translating_rotated_text_keeps_every_ink_sample_in_the_same_cell() {
    // A 225 degree stroke used to cross the monochrome threshold when
    // its field moved by an integral number of printer dots.
    for &mode in MODES {
        for (command, w, h) in [
            ("ROTATE 225\nST VERAMONO.TTF 25 25 507 341", 640, 480),
            ("ROTATE 45\nST VERAMONO.TTF 25 25 507 73", 640, 480),
            ("ROTATE 125\nSTF PLL_LAT.CSF 100 28 305 301", 640, 480),
            // Clipping the last glyph must not change the preceding scan lines.
            ("ROTATE 270\nST VERAMONO.TTF 25 25 81 475", 880, 576),
        ] {
            let job = format!("! 0 203 203 {h} 1\nPW {w}\n{command} MID7\nPRINT\n");
            for aa in [false, true] {
                let render = |prefix: &str| {
                    let job = format!("{prefix}{job}");
                    let labels = Language::Cpcl.parse(job.as_bytes(), 8).unwrap();
                    draw(&labels[0], mode, w, h, aa)
                };
                let original = render("");
                let moved = render("! U1 MOVE 16 -8\n");
                bounds(&original);
                assert!(
                    imageops::crop_imm(&original, 0, 0, w - 16, h - 8).to_image()
                        == imageops::crop_imm(&moved, 16, 8, w - 16, h - 8).to_image(),
                    "{mode:?} {command} antialias={aa}"
                );
            }
        }
    }
}

#[test]
fn cpcl_positive_angles_turn_scalable_text_counterclockwise_around_its_origin() {
    for &mode in MODES {
        let render = |command: &str| {
            page(Language::Cpcl,
            &format!("! 0 200 200 320 1\nPW 480\nXY 128 186\n{command} VERAMONO.TTF 14 14 LOT7\nPRINT\n"),mode)
        };
        let diag = render("ROTATE 45\nST");
        assert!(diag == render("R 405\nVST"));
        let [l, t, r, b] = bounds(&diag);
        assert!(
            l >= 128 && t < 140 && r > 185 && b > 186 && b < 212,
            "{l} {t} {r} {b}"
        );
        // Both axes contribute to the sloped reading line.
        let (mut n, mut x, mut y, mut xy) = (0i64, 0, 0, 0);
        for (i, j, _) in diag.enumerate_pixels().filter(|(_, _, p)| p[0] < 128) {
            n += 1;
            x += i64::from(i);
            y += i64::from(j);
            xy += i64::from(i * j);
        }
        assert!(xy * n < x * y);
        assert!(render("R 90\nST") == render("VST"));
        assert!(render("R 360\nVST") == render("ST"));
        let clipped =
            b"! 0 200 200 320 1\nPW 480\nR 45\nST VERAMONO.TTF 14 14 128 20 LOT7\nPRINT\n";
        let f = finding(clipped, mode);
        assert_eq!(f.visibility, Some(Visibility::Partial));
        let ink = f.bounds_dots.unwrap();
        assert!(
            ink[1] < 0 && ink[3] > 0 && ink[0] >= 125 && ink[2] <= 210,
            "{ink:?}"
        );
    }
}

#[test]
fn cpcl_preset_axes_do_not_consume_symbol_options_or_field_data() {
    for &mode in MODES {
        for (header, data) in [
            ("B QR", " U 4\nMA,HELLO\nENDQR"),
            ("VBARCODE PDF-417", " XD 1 YD 6 C 2 S 1\nSKU123\nENDPDF"),
            ("B DATAMATRIX", " S 200 C 14 H 3\nABC\nENDDATAMATRIX"),
            ("VB 128 1 1 33", " MID7"),
            ("ML 32 T 7 0", "\nLINE 1\nLINE 2\nENDML"),
            ("CONCAT", "\n7 0 3 PROMO\n7 1 0 48\nENDCONCAT"),
        ] {
            let draw = |preset: &str, coordinates: &str| {
                page(
                    Language::Cpcl,
                    &format!(
                        "! 0 203 203 320 1\nPW 480\n{preset}{header}{coordinates}{data}\nPRINT\n"
                    ),
                    mode,
                )
            };
            let explicit = draw("", " 220 180");
            let ink = bounds(&explicit);
            if header == "B QR" {
                // U 4 sets the module size, even with no numeric origin left.
                assert_eq!(ink, [220, 180, 304, 264]);
            }
            for (preset, coords) in [
                ("X 220\n", " 180"),
                ("Y 180\n", " 220"),
                ("XY 220 180\n", ""),
            ] {
                assert!(
                    explicit == draw(preset, coords),
                    "{mode:?} {header} after {preset:?}"
                );
            }
        }
    }
}

#[test]
fn cpcl_counted_payloads_and_resets_keep_their_original_bytes() {
    let src = b"!0 200 200 320 1\r\nXY 30 40\r\nCG 2 3 \r\n\x80\x00 Y\r\nPRINT\r\n\
              !0 200 200 320 1\r\nEG 1 2 61 80 80FF\r\nPRINT\r\n";
    let (_, formatted) = labelize::format_source(src, Some(Language::Cpcl));
    for data in [src.as_slice(), formatted.as_slice()] {
        let labels = Language::Cpcl.parse(data, 8).unwrap();
        assert_eq!(labels.len(), 2);
        for (label, expected, bytes) in [
            (&labels[0], (30, 40), &b"\r\n\x80\x00 Y"[..]),
            (&labels[1], (61, 80), &b"\x80\xFF"[..]),
        ] {
            let LabelElement::GraphicField(g) = &label.elements[0] else {
                panic!()
            };
            assert_eq!((g.position.x, g.position.y), expected);
            assert_eq!(g.data.as_slice(), bytes);
        }
    }
}

#[test]
fn cpcl_move_and_media_survive_a_print_but_temporary_offsets_do_not() {
    let data =
        b"! U1 MOVE 16 3\n! 0 200 200 240 1\nPW 360\nL 15 40 86 40 10\nTEMP-MOVE 8 -7\nPRINT\n\
               ! 0 200 200 240 1\nPW 0\nL 15 40 86 40 10\nPRINT\n\
               ! 0 200 200 240 1\nMOVE 7 0\nL 15 40 86 40 10\nPRINT\n";
    let job = prepare(data, &JobOptions::default()).unwrap();
    let labels = Language::Cpcl.parse(data, 8).unwrap();
    assert_eq!(labels.len(), 3);
    for (i, (label, xy)) in labels
        .iter()
        .zip([(39, 44), (31, 37), (15, 40)])
        .enumerate()
    {
        let geometry = job.pages()[i].geometry();
        assert_eq!(geometry.size(), (360, 240));
        assert_eq!(
            geometry.width_source,
            if i == 0 {
                Source::Declared
            } else {
                Source::Inherited
            }
        );
        let [x, y, ..] = bounds(&draw(label, OutputMode::Raster, 360, 240, false));
        assert_eq!((x, y), xy);
    }
}

#[test]
fn dpl_mirror_reflects_rotated_records_around_the_column_once() {
    // Metric column 0300 is 240 dots, the midline of this 480-dot page.
    for record in [
        "a4206002000300A1",
        "A4206002000300A1",
        "02200002000300ABC7",
        "W1D3300002000300H0M,N0123456789",
        "W1c33000020003002000000000DATAMATRIX DATA",
        "W1f33000020003000000AZTEC DATA",
        "z0000002000300F1000000TEST",
        "u0000002000300327895555840611THIS PACKAGE IS GOING TO DATAMAXCORP",
        "X1100002000300B178130016010",
        "X1100002000300C00100010074",
        "X1100102000300C00100010074",
        "X1100302000300C00100010074",
    ] {
        let turns = if record.starts_with(['X', 'u']) { 1 } else { 4 };
        for turn in 1..=turns {
            for &mode in MODES {
                let render = |toggle: &str| {
                    page(
                        Language::Dpl,
                        &format!("\x02L\rm\r{toggle}{turn}{record}\rE\r"),
                        mode,
                    )
                };
                let expected = imageops::flip_horizontal(&render(""));
                let mirrored = render("M\r");
                let context = format!("{mode:?} {turn}{record}");
                assert_eq!(bounds(&mirrored), bounds(&expected), "{context}");
                if (record.starts_with("X11000") || record.starts_with("X11001"))
                    && record.contains('C')
                {
                    // A 119-dot circle centered on column 240 reflects
                    // to the same circle centered on 239 (0299 metric).
                    let shifted = record.replacen("0300C", "0299C", 1);
                    let plain = page(Language::Dpl, &format!("\x02L\rm\r1{shifted}\rE\r"), mode);
                    assert!(mirrored == plain, "{context}");
                    continue;
                }
                let changed = mirrored
                    .iter()
                    .zip(expected.iter())
                    .filter(|(a, b)| a != b)
                    .count();
                // Scan-converting a reflected curve can change boundary pixels
                // at exact half-pixel ties. Integer modules must be identical.
                let allowance = if mode != OutputMode::Raster && record.starts_with(['A', '0']) {
                    2
                } else {
                    0
                };
                assert!(changed <= allowance, "{context} changed {changed}");
            }
        }
    }
}

#[test]
fn dpl_retains_physical_size_and_separates_print_rotation_from_record_mirror() {
    let data = b"\x02m\x02c0400\x02KW60\r\x02KcLRY\r\x02L\rM\r1X1100001200300L100050\rM\rE\r\
               \x02n\x02M1100\x02L\r1X1100000500100L080030\rE\r\
               \x02KcLRN;STC;CL0200;LW0300\r\x02L\r1X1100000500100L080030\rE\r\
               \x02c0000\x02L\r1X1100000500100L080030\rE\r";
    let opts = JobOptions {
        height_mm: 80.,
        ..JobOptions::default()
    };
    let job = prepare(data, &opts).unwrap();
    let labels = Language::Dpl.parse(data, 8).unwrap();
    assert_eq!(job.pages().len(), 4);
    for (i, (page, size)) in job
        .pages()
        .iter()
        .zip([(480, 320), (480, 320), (610, 407), (610, 640)])
        .enumerate()
    {
        let g = page.geometry();
        assert_eq!(g.size(), size, "page {i}");
        assert_eq!(
            g.width_source,
            if i % 2 == 0 {
                Source::Declared
            } else {
                Source::Inherited
            }
        );
        assert_eq!(labels[i].inverted, i < 2);
        assert!(!labels[i].mirrored);
    }
    let normal = page(
        Language::Dpl,
        "\x02L\rm\r1X1100001200300L100050\rE\r",
        OutputMode::Raster,
    );
    assert!(
        draw(&labels[0], OutputMode::Raster, 480, 320, false) == imageops::flip_vertical(&normal)
    );
}

#[test]
fn dpl_and_tspl_preflight_uses_the_final_visible_edges() {
    for &mode in MODES {
        for (data,expected) in [
            (&b"\x02m\x02KcLRY\r\x02L\rM\r1X1100001000050L125050\rE\r"[..],[440,80,540,120]),
            (&b"SIZE 480 dot,320 dot\nDIRECTION 0,1\nCLS\nBAR 15,60,100,30\nSHIFT -40,11\nPRINT 1\n"[..],[-25,219,75,249]),
        ]{
            let f=finding(data,mode);
            assert_eq!(f.visibility,Some(Visibility::Partial));
            assert_eq!(f.bounds_dots,Some(expected));
        }
    }
}

#[test]
fn tspl_print_direction_and_offsets_apply_to_all_fields_on_odd_media() {
    let fields = "REFERENCE 15,9\nBAR 0,10,96,30\nTEXT 120,150,\"2\",90,1,1,\"AB7\"\n\
                QRCODE 300,110,M,4,A,90,J5,\"LOT-2\"\nSHIFT 7,3\nSHIFT 12\n";
    for &mode in MODES {
        let render = |dir: &str| {
            let job = format!("SIZE 481 dot,321 dot\nCLS\n{fields}DIRECTION {dir}\nPRINT 1\n");
            let labels = Language::Tspl.parse(job.as_bytes(), 8).unwrap();
            draw(&labels[0], mode, 481, 321, false)
        };
        let normal = render("1,0");
        let [x, y, ..] = bounds(&normal);
        assert_eq!((x, y), (22, 31));
        for (dir, expected) in [
            ("0", imageops::rotate180(&normal)),
            ("1,1", imageops::flip_horizontal(&normal)),
            ("0,1", imageops::flip_vertical(&normal)),
        ] {
            let actual = render(dir);
            assert_eq!(bounds(&actual), bounds(&expected));
            assert!(actual == expected, "{mode:?} {dir}");
        }
    }
}

#[test]
fn fixed_pitch_rows_end_at_the_same_dot_as_a_directly_placed_final_cell() {
    for (language, pitch) in [
        (Language::Epl, 28),
        (Language::Tspl, 32),
        (Language::Cpcl, 24),
        (Language::Dpl, 24),
    ] {
        let field = |x, prefix: usize| {
            let text = format!("{}H", "I".repeat(prefix));
            let job = match language {
                Language::Epl => format!("N\nA{x},30,0,3,2,2,N,\"{text}\"\nP1\n"),
                Language::Tspl => {
                    format!("DIRECTION 1\nTEXT {x},30,\"3\",0,2,2,\"{text}\"\nPRINT 1\n")
                }
                Language::Cpcl => {
                    format!("! 0 203 203 180 1\nPW 1512\nSETMAG 2 2\nT 7 0 {x} 30 {text}\nPRINT\n")
                }
                Language::Dpl => format!("\x02L\rm\r12220000120{:04}{text}\rE\r", x * 10 / 8),
                _ => unreachable!(),
            };
            language.parse(job.as_bytes(), 8).unwrap().remove(0)
        };
        for &mode in MODES {
            let render = |x, n| draw(&field(x, n), mode, 1512, 180, true);
            let single = render(24, 0);
            let window =
                |page: &GrayImage, x| imageops::crop_imm(page, x, 0, pitch, 180).to_image();
            let expected = window(&single, 24);
            assert!(expected.pixels().any(|p| p[0] < 128));
            for n in [10, 20, 30, 40] {
                let actual = window(&render(24, n), 24 + n as u32 * pitch);
                assert!(actual == expected, "{language:?} {mode:?} {n}");
            }
        }
    }
}

#[test]
fn epl_magnified_cells_keep_their_exact_pitch_at_the_page_edge() {
    // Font 4 advances (14 + 2) × 3 = 48 dots. At column 140, the
    // fifteenth cell starts at 812 even when the field runs vertically.
    for &mode in MODES {
        for (rot, x, y, x_end, y_end) in [
            (0, 140, 40, 812, 40),
            (1, 150, 140, 150, 812),
            (2, 813, 150, 141, 150),
            (3, 40, 813, 40, 141),
        ] {
            let input = |x: i32, y: i32, spaces: usize| {
                let job = format!(
                    "N\nZB\nA{x},{y},{rot},4,3,4,N,\"{}T\"\nP1\n",
                    " ".repeat(spaces)
                );
                Language::Epl.parse(job.as_bytes(), 8).unwrap().remove(0)
            };
            let field = input(x, y, 14);
            let direct = input(x_end, y_end, 0);
            for size in [813, 908] {
                let actual = draw(&field, mode, size, size, true);
                let expected = draw(&direct, mode, size, size, true);
                assert!(actual == expected, "{mode:?} {rot} {size}");
                if size == 908 {
                    assert!(actual.pixels().any(|p| p[0] < 128));
                }
            }
        }
    }
}

#[test]
fn epl_carrier_prints_are_the_upright_buffers_rotated_180_degrees() {
    for src in [
        &include_bytes!("../testdata/labels/dpduk.epl")[..],
        &include_bytes!("../testdata/labels/epl2_showcase.epl")[..],
    ] {
        let label = &Language::Epl.parse(src, 8).unwrap()[0];
        assert!(label.inverted);
        let mut opts = DrawerOptions {
            label_width_mm: 101.625,
            label_height_mm: 203.25,
            antialias: false,
            ..Default::default()
        };
        let render = |opts| {
            let mut png = vec![];
            Renderer::new()
                .draw_label_as_png(label, &mut png, opts)
                .unwrap();
            image::load_from_memory(&png).unwrap().into_luma8()
        };
        let printed = render(opts.clone());
        opts.enable_inverted_labels = false;
        let upright = render(opts);
        assert!(printed != upright);
        assert!(printed == imageops::rotate180(&upright));
    }
}

#[test]
fn epl_zb_and_margins_survive_n_and_reset_independently() {
    let data =
        b"ZB\nR23,18\nN\nLO4,24,121,42\nP1\nN\nLO4,24,121,42\nP1\nN\nZT\nLO4,24,121,42\nP1\n";
    assert_eq!(labelize::detect_language(data), Language::Epl);
    let labels = Language::Epl.parse(data, 8).unwrap();
    assert_eq!(labels.len(), 3);
    for &mode in MODES {
        let normal = draw(&labels[2], mode, 481, 321, false);
        assert_eq!(bounds(&normal), [27, 42, 148, 84]);
        for label in &labels[..2] {
            assert!(draw(label, mode, 481, 321, false) == imageops::rotate180(&normal));
        }
    }
}

#[test]
fn cpcl_maxicode_uses_the_full_symbol_width_even_with_a_vertical_prefix() {
    let body = "CC 840\nMSG PRIORITY\nSC 001\nPOST 02886\nENDMAXICODE";
    for &mode in MODES {
        let sample = |align: &str, cmd: &str, x: i32| {
            page(
                Language::Cpcl,
                &format!(
                    "! 0 200 200 320 1\nPW 480\n{align}\n{cmd} MAXICODE {x} 45\n{body}\nPRINT\n"
                ),
                mode,
            )
        };
        // 200-dot symbol at 8 dpmm. A range smaller than the symbol
        // keeps the supplied origin.
        for (align, x) in [
            ("CENTER 400", 110),
            ("RIGHT", 280),
            ("RIGHT 100", 20),
            ("CENTER 0", 150),
        ] {
            let actual = sample(align, "VB", 20);
            bounds(&actual);
            assert!(actual == sample("LEFT", "B", x), "{mode:?} {align}");
        }
    }
}

#[test]
fn cpcl_left_range_sizes_font_groups_without_moving_fixed_fields() {
    for &mode in MODES {
        let render = |range: &str, text: &str| {
            page(
                Language::Cpcl,
                &format!("! 0 200 200 320 1\nPW 480\nFG 0 6 0 7 0\nLEFT {range}\n{text}\nPRINT\n"),
                mode,
            )
        };
        let large = render("", "T 6 0 20 45 ABCDEF");
        let small = render("", "T 7 0 20 45 ABCDEF");
        assert!(small != large);
        for instruction in [
            "T FG 0 20 45 ABCDEF",
            "CONCAT 20 45\nFG 0 0 ABCDEF\nENDCONCAT",
        ] {
            assert!(render("", instruction) == large);
            assert!(render("105", instruction) == small);
        }
        assert!(render("105", "CONCAT 20 45\n6 0 0 ABCDEF\nENDCONCAT") == large);
    }
}

#[test]
fn zpl_multiple_origins_select_the_first_pdf_symbol_and_consume_exclusions() {
    for &mode in MODES {
        for command in ["^B7N,6,2,4,6,N", "^BFN,3,5"] {
            let stored = format!(
                "^XA^DFR:PDF.ZPL^FS^FMe,e,12,23{command}^FN1^FS\
                                ^FM50,74,95,180{command}^FN2^FS^XZ\
                                ^XA^BY2^LH25,32^LS-8^XFR:PDF.ZPL^FS^FN1^FDOMITTED^FS\
                                ^FN2^FDHELLO123^FS^FO91,172^GB63,45,12^FS^LT12^XZ"
            );
            let plain =
                format!("^XA^BY2^FO50,74{command}^FDHELLO123^FS^FO124,216^GB63,45,12^FS^XZ");
            let actual = page(Language::Zpl, &stored, mode);
            assert!(
                actual == page(Language::Zpl, &plain, mode),
                "{mode:?} {command}"
            );
        }
        // Other field types retain their own origin (ZPL guide p.197).
        let graphic = page(
            Language::Zpl,
            "^XA^FO87,56^FM10,33,66,77^GB32,78,7^FS^XZ",
            mode,
        );
        assert_eq!(bounds(&graphic), [87, 56, 119, 134]);
    }
}

#[test]
fn tspl_pdf417_centers_the_actual_rotated_symbol_and_wraps_the_separate_caption() {
    let print = |parameters: &str| {
        format!("SIZE 480 dot,320 dot\nDIRECTION 1\nREFERENCE 5,9\nCLS\n{parameters}\nSHIFT 8,3\nPRINT 1\n")
    };
    for &mode in MODES {
        let render = |cmd: &str| page(Language::Tspl, &print(cmd), mode);
        // Six letters + length and E1 take four rows at two columns.
        // At W2 H8 the unrotated symbol is 206 by 32 dots.
        let centered = render("PDF417 8,10,260,260,90,E1M1W2H8C2U300,40,3,\"LAYOUT\"");
        let direct = render(
            "PDF417 122,37,260,260,90,E1,M0,W2,H8,C2,\"LAYOUT\"\n\
                          TEXT 300,40,\"8\",0,1,1,\"LAY\"\nTEXT 300,65,\"8\",0,1,1,\"OUT\"",
        );
        assert!(centered == direct);
        let normal = render("PDF417 8,10,260,260,0,E1M1W2H8C2,\"LAYOUT\"");
        assert_eq!(bounds(&normal), [48, 136, 254, 168]);
        let upright = imageops::crop_imm(&normal, 48, 136, 206, 32).to_image();
        let rotated = imageops::crop_imm(&centered, 135, 49, 32, 206).to_image();
        assert!(rotated == imageops::rotate270(&upright));
        let narrow = render("PDF417 8,10,10,10,0,E1M1W2H8C2,\"LAYOUT\"");
        assert_eq!(bounds(&narrow), [21, 22, 227, 54]);
    }
}

#[test]
fn tspl_pdf417_print_options_preserve_the_original_counted_bytes() {
    let data=b"SIZE 480 dot,320 dot\nDIRECTION 1\nCLS\nPDF417 0,0,400,240,270,P1,E1M1,U31,21,2,H8,C2,T1,L6,A\xFF\x00,B!\nPRINT 1\n";
    let label = &Language::Tspl.parse(data, 8).unwrap()[0];
    let LabelElement::BarcodePdf417(code) = &label.elements[0] else {
        panic!()
    };
    assert_eq!(code.payload(), b"A\xFF\x00,B!");
    let shape = labelize::barcodes::pdf417::encode_bytes(code.payload(), &code.barcode).unwrap();
    assert_eq!(code.position.x, (400 - shape.height() as i32) / 2);
    assert_eq!(code.position.y, (240 - shape.width() as i32) / 2);
    assert_eq!(label.elements.len(), 4);
}

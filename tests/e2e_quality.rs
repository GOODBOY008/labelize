//! Frozen native printer programs from two independent Studio releases.
//! These must never be regenerated with the SDK under test.
use labelize::{
    job::{prepare_with_integrity, AnalysisTarget, JobOptions, MediaPolicy},
    render_label_with_output, Language, OutputOptions, PrintTemplate, TemplateValues,
};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

fn sha(bytes: Vec<u8>) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new("testdata/quality").join(name)).unwrap()
}

fn filled(language: Language, stem: &str, code: &str) -> Vec<u8> {
    let bytes = fixture(&format!("bytes/{stem}.tpl"));
    let template = PrintTemplate::load(language, &bytes).unwrap();
    template
        .fill(&TemplateValues::from([("code".into(), code.into())]))
        .unwrap()
}

fn stock(language: Language) -> JobOptions {
    JobOptions {
        language: Some(language),
        width_mm: 100.,
        height_mm: 40.,
        media: MediaPolicy::Fixed,
        ..Default::default()
    }
}

fn pixels(language: Language, raw: &[u8]) -> image::GrayImage {
    let checked =
        prepare_with_integrity(raw, &stock(language), &AnalysisTarget::default()).unwrap();
    let [page] = checked.prepared().pages() else {
        panic!("expected one 100 x 40 mm label")
    };
    let bytes = render_label_with_output(
        page.label(),
        page.geometry().drawer_options(false),
        OutputOptions::default(),
        false,
    )
    .unwrap();
    image::load_from_memory(&bytes).unwrap().into_luma8()
}

#[test]
fn historical_inputs_and_record_bytes_are_stable() {
    for entry in include_str!("../testdata/quality/SHA256SUMS").lines() {
        let (digest, name) = entry.split_once("  ").unwrap();
        let got = sha(fixture(name));
        assert_eq!(got, digest, "{name}");
    }
    let hashes: serde_json::Value = serde_json::from_slice(&fixture("filled.json")).unwrap();
    for lang in [
        Language::Zpl,
        Language::Epl,
        Language::Tspl,
        Language::Cpcl,
        Language::Dpl,
    ] {
        for shape in ["mark", "blank"] {
            let stem = format!("{}-{shape}", lang.name());
            for code in ["ABC123", "ABCDEFGHIJKL"] {
                let digest = sha(filled(lang, &stem, code));
                assert_eq!(digest, hashes[&stem][code], "{stem} {code}");
            }
        }
    }
}

#[test]
fn historical_width_and_variable_length_change_the_actual_ink() {
    let lang = Language::Cpcl;
    for shape in ["mark", "blank"] {
        let stem = format!("cpcl-legacy-{shape}");
        assert_eq!(
            filled(lang, &stem, "ABC123"),
            fixture(&format!("bytes/{stem}.job"))
        );
    }
    // Scan the unobstructed symbol. A page bounding box would include the mark.
    for (stem, value, right) in [
        ("cpcl-legacy-blank", "ABC123", 382),
        ("cpcl-blank", "ABC123", 281),
        ("cpcl-blank", "ABCDEFGHIJKL", 413),
    ] {
        let image = pixels(lang, &filled(lang, stem, value));
        let ink = |x: &u32| image.get_pixel(*x, 100)[0] == 0;
        assert_eq!((0..800).find(ink), Some(79));
        assert_eq!((0..800).rfind(ink), Some(right - 1));
    }
}

#[test]
fn reverse_video_is_the_exact_module_complement_even_over_existing_ink() {
    use labelize::job::{prepare_with_quality, CopyPolicy};
    let read = |name: &str| String::from_utf8(fixture(&format!("bytes/aztec-{name}.job"))).unwrap();
    for mode in [labelize::OutputMode::Raster, labelize::OutputMode::Vector] {
        if !cfg!(feature = "vector") && mode == labelize::OutputMode::Vector {
            continue;
        }
        for media in [MediaPolicy::Fixed, MediaPolicy::Follow] {
            let options = JobOptions {
                media,
                ..stock(Language::Epl)
            };
            let render = |job: &str, pdf: bool| {
                let target = AnalysisTarget {
                    output: OutputOptions {
                        mode,
                        ..Default::default()
                    },
                    pdf,
                    ..Default::default()
                };
                let checked =
                    prepare_with_quality(job.as_bytes(), &options, &target, CopyPolicy::Declared)
                        .unwrap();
                assert_eq!(
                    checked.quality().warnings,
                    0,
                    "{job}: {:?}",
                    checked.quality()
                );
                let page = &checked.verified().prepared().pages()[0];
                render_label_with_output(
                    page.label(),
                    page.geometry().drawer_options(false),
                    target.output,
                    pdf,
                )
                .unwrap()
            };
            let image = |job: &str| {
                assert!(render(job, true).starts_with(b"%PDF"));
                image::load_from_memory(&render(job, false))
                    .unwrap()
                    .into_luma8()
            };
            let normal = image(&read("normal"));
            let reverse = image(&read("reverse"));
            let large = image(&read("larger"));
            let covered = image(&read("reverse").replace("b32", "LO30,30,49,49\nb32"));
            let mut white = 0;
            for (x, y, dot) in normal.enumerate_pixels() {
                let inside = (32..77).contains(&x) && (32..77).contains(&y);
                let background = (30..79).contains(&x) && (30..79).contains(&y);
                let expected = if inside { 255 - dot[0] } else { 255 };
                assert_eq!(
                    reverse.get_pixel(x, y)[0],
                    expected,
                    "reverse {mode:?} {x},{y}"
                );
                assert_eq!(
                    covered.get_pixel(x, y)[0],
                    if background && !inside { 0 } else { expected },
                    "backing {mode:?} {x},{y}"
                );
                white += usize::from(inside && expected == 255);
            }
            assert!(white > 0 && white < 45 * 45);
            let larger = image(&read("reverse").replace(",r,", ",rd4,"));
            assert_eq!(larger, image(&read("reverse").replace(",r,", ",d4r,")));
            for y in 32..92 {
                for x in 32..92 {
                    assert_eq!(larger.get_pixel(x, y)[0], 255 - large.get_pixel(x, y)[0]);
                }
            }
        }
    }
}

fn verify_ink(raw: &[u8], language: Language, mark: bool, right: usize) {
    use labelize::job::{prepare_with_quality, CopyPolicy, QualityFinding};
    for mode in [labelize::OutputMode::Raster, labelize::OutputMode::Vector] {
        if !cfg!(feature = "vector") && mode == labelize::OutputMode::Vector {
            continue;
        }
        for pdf in [false, true] {
            let target = AnalysisTarget {
                output: OutputOptions {
                    mode,
                    ..Default::default()
                },
                pdf,
                ..Default::default()
            };
            let checked =
                prepare_with_quality(raw, &stock(language), &target, CopyPolicy::Compatible)
                    .unwrap();
            let q = checked.quality();
            let p = &q.pages[0];
            assert_eq!(q.missing_barcodes, 0);
            assert_eq!(p.checked_barcodes, 1);
            assert_eq!(
                q.damaged_barcodes,
                usize::from(mark),
                "{language:?} {target:?} {q:?}"
            );
            let losses = p
                .findings
                .iter()
                .filter_map(|f| match f {
                    QualityFinding::BarcodeOccluded(loss) => Some(loss),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if !mark {
                assert!(p.findings.is_empty(), "{language:?} {q:?}");
                continue;
            }
            let [loss] = losses[..] else {
                panic!("{language:?} {q:?}")
            };
            assert_eq!(loss.symbology, "code128");
            let bytes = loss
                .bytes
                .clone()
                .unwrap_or_else(|| panic!("missing origin {language:?} {q:?}"));
            let command = &raw[bytes];
            assert!(
                command.windows(6).any(|w| w == b"ABC123" || w == b"ABCDEF") && command.len() < 160,
                "{language:?}: {command:?}"
            );
            assert_eq!(
                loss.bounds_dots,
                [79, 80, right as i64, 160],
                "{language:?} {q:?}"
            );
            assert_eq!(
                loss.intersection_dots,
                Some([336, 80, right as i64, 160]),
                "{language:?} {q:?}"
            );
            assert!(loss.changed_dots > 0 && loss.changed_dots < (right as u64 - 336) * 80);
            assert!(loss.other_element.is_some());
        }
    }
}

#[test]
fn compare_actual_ink_on_the_original_cpcl_jobs_and_both_export_generations() {
    for shape in ["mark", "blank"] {
        let raw = fixture(&format!("bytes/cpcl-legacy-{shape}.job"));
        verify_ink(&raw, Language::Cpcl, shape == "mark", 382);
    }
    for lang in [
        Language::Zpl,
        Language::Epl,
        Language::Tspl,
        Language::Cpcl,
        Language::Dpl,
    ] {
        for (value, shape, risk) in [
            ("ABC123", "mark", false),
            ("ABCDEFGHIJKL", "mark", true),
            ("ABCDEFGHIJKL", "blank", false),
        ] {
            let job = filled(lang, &format!("{}-{shape}", lang.name()), value);
            verify_ink(&job, lang, risk, 413);
        }
    }
}

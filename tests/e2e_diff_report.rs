/// Render the fixture suites and write comparisons and reports.
/// - `testdata/diffs/diff_report_labels.txt` — carrier/real-world labels (813×1626)
/// - `testdata/diffs/diff_report_unit.txt` — unit/synthetic tests
/// - `testdata/diffs/diff_report_reverse.txt` — exact round trips
/// - `testdata/diffs/diff_report_labelary_i18n.txt` — original FAQ canvases
///
/// Only ordinary fixtures can bootstrap missing references. Fixed captures,
/// including the FAQ samples, must already exist.
///
/// Run with:
///   cargo test --test e2e_diff_report diff_report -- --nocapture
mod common;
#[path = "common/language_goldens.rs"]
mod language_goldens;
#[path = "common/reverse_golden.rs"]
mod reverse_golden;

use common::image_compare;
use common::labelary_client;
use common::render_helpers;
use std::fmt::Write as FmtWrite;
use std::io::Write;

/// Entry for a single test case in the report.
struct ReportEntry {
    name: String,
    ext: String,
    diff_percent: f64,
    actual_dims: (u32, u32),
    expected_dims: (u32, u32),
    status: &'static str,
}

/// Canvas size produced by `default_options()` (813×1626 px).
const CANVAS_W: u32 = 813;
const CANVAS_H: u32 = 1626;

// Labelary supplies grayscale PNGs. The other suites use monochrome
// printer-dot baselines and should explicitly exercise the print path.
fn comparison_options(ext: &str) -> labelize::DrawerOptions {
    labelize::DrawerOptions {
        antialias: ext == "zpl",
        ..render_helpers::default_options()
    }
}

/// Generate a reference PNG for `path` if it does not already exist.
///
/// ZPL: tries Labelary first at `default_options()` dimensions. If Labelary returns a
/// PNG at a different size (e.g. 812×1624 due to server-side rounding) it is padded to
/// 813×1626 with white so the reference always matches our renderer canvas and
/// size-mismatch noise is eliminated from diff results.
/// EPL: always uses the renderer (Labelary is ZPL-only).
fn ensure_ref_png(path: &std::path::Path, content: &[u8], ext: &str) {
    if path.exists() {
        return;
    }
    let opts = comparison_options(ext);
    let name = path.file_stem().unwrap().to_string_lossy().to_string();
    let text = || std::str::from_utf8(content).expect("text fixture");
    let png = if ext == "tspl" {
        // TSPL: renderer baseline (no public reference renderer exists); the
        // fixture's own SIZE command drives the canvas via render_tspl_to_png.
        eprintln!("[bootstrap] {}: TSPL — renderer baseline", name);
        render_helpers::render_sized_to_png(labelize::Language::Tspl, content, opts)
    } else if ext == "cpcl" {
        language_goldens::bootstrap_preview(labelize::Language::Cpcl, content, opts, (812, 1624))
    } else if ext == "dpl" && name.starts_with("dpl_real_") {
        language_goldens::bootstrap_evolabel_dpl(&name, content)
    } else if ext == "dpl" {
        // Synthetic DPL uses the unit canvas.
        eprintln!("[bootstrap] {}: DPL — renderer baseline", name);
        render_helpers::render_dpl_to_png(content, render_helpers::unit_options())
    } else if ext != "epl" {
        // Labelary renders this size natively at 813×1626 — the exact default_options
        // canvas (see LABELARY_LABEL_SIZE_IN for why the mm-derived inch values must
        // not be used).
        let (w, h) = render_helpers::LABELARY_LABEL_SIZE_IN;
        labelary_client::labelary_render(text(), opts.dpmm as u8, w, h)
            .map(|fetched| {
                let normalized = labelary_client::pad_png_to_size(&fetched, CANVAS_W, CANVAS_H);
                eprintln!(
                    "[bootstrap] {}: fetched from Labelary, normalized to {}×{}",
                    name, CANVAS_W, CANVAS_H
                );
                normalized
            })
            .unwrap_or_else(|| {
                eprintln!(
                    "[bootstrap] {}: Labelary unavailable — renderer baseline",
                    name
                );
                render_helpers::render_zpl_to_png(text(), opts)
            })
    } else {
        eprintln!("[bootstrap] {}: EPL — renderer baseline", name);
        render_helpers::render_epl_to_png(content, opts)
    };
    std::fs::create_dir_all(path.parent().unwrap()).ok();
    std::fs::write(path, &png).expect("write auto-generated ref PNG");
}

/// Scan a set of directories for ZPL/EPL files, render, and compare against reference PNGs.
/// Always uses `default_options()` (813×1626) for both rendering and Labelary fetches so
/// that the render canvas and the reference image are the same size.
fn scan_dirs(dirs: &[std::path::PathBuf]) -> Vec<ReportEntry> {
    let mut entries: Vec<ReportEntry> = Vec::new();

    let mut label_files: Vec<_> = dirs
        .iter()
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
        .filter(|e| {
            let ext = e
                .path()
                .extension()
                .map(|x| x.to_string_lossy().to_string());
            matches!(
                ext.as_deref(),
                Some("zpl") | Some("epl") | Some("tspl") | Some("cpcl") | Some("dpl")
            )
        })
        .map(|e| e.path())
        .collect();
    label_files.sort();

    for path in &label_files {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let ext = path.extension().unwrap().to_string_lossy().to_string();
        let ref_png = path.parent().unwrap().join(format!("{}.png", name));

        let content =
            std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let text = || std::str::from_utf8(&content).expect("text fixture");

        // Auto-generate the reference PNG if missing (Labelary → renderer fallback).
        let fixed = language_goldens::fixed_tolerance(&ext, &name);
        if fixed.is_none() {
            ensure_ref_png(&ref_png, &content, &ext);
        }

        if !ref_png.exists() {
            // Should only happen if both Labelary and renderer failed unexpectedly.
            entries.push(ReportEntry {
                name: name.clone(),
                ext: ext.clone(),
                diff_percent: -1.0,
                actual_dims: (0, 0),
                expected_dims: (0, 0),
                status: "SKIP(no ref)",
            });
            continue;
        }

        let opts = comparison_options(&ext);

        let actual_png = match ext.as_str() {
            _ if fixed.is_some() => std::panic::catch_unwind(|| {
                language_goldens::render_unit(
                    labelize::Language::from_name(&ext).unwrap(),
                    &content,
                )
            }),
            "epl" => std::panic::catch_unwind(|| {
                render_helpers::render_epl_to_png(&content, opts.clone())
            }),
            "tspl" => std::panic::catch_unwind(|| {
                render_helpers::render_sized_to_png(
                    labelize::Language::Tspl,
                    &content,
                    opts.clone(),
                )
            }),
            "cpcl" => std::panic::catch_unwind(|| {
                render_helpers::render_sized_to_png(
                    labelize::Language::Cpcl,
                    &content,
                    opts.clone(),
                )
            }),
            "dpl" => std::panic::catch_unwind(|| {
                if name.starts_with("dpl_real_") {
                    let (width, height) =
                        image::image_dimensions(&ref_png).expect("DPL reference size");
                    language_goldens::render_evolabel_dpl(&content, width, height)
                } else {
                    render_helpers::render_dpl_to_png(&content, render_helpers::unit_options())
                }
            }),
            _ => {
                std::panic::catch_unwind(|| render_helpers::render_zpl_to_png(text(), opts.clone()))
            }
        };

        let actual_png = match actual_png {
            Ok(png) => png,
            Err(_) => {
                entries.push(ReportEntry {
                    name: name.clone(),
                    ext: ext.clone(),
                    diff_percent: -1.0,
                    actual_dims: (0, 0),
                    expected_dims: (0, 0),
                    status: "ERR(render)",
                });
                continue;
            }
        };

        let expected_png = std::fs::read(&ref_png).expect("read reference");
        let result = if fixed == Some(0.0) {
            image_compare::compare_images_exact(&actual_png, &expected_png)
        } else {
            image_compare::compare_images(&actual_png, &expected_png, 0.0)
        };

        if let Some(ref diff_img) = result.diff_image {
            image_compare::save_diff_image(&name, diff_img);
        }

        if let (Some(expected_img), Some(actual_img)) =
            (&result.expected_image, &result.actual_image)
        {
            image_compare::save_comparison_image(&name, expected_img, actual_img);
        }

        let status = if result.diff_percent == 0.0 {
            "PERFECT"
        } else if result.diff_percent < 1.0 {
            "GOOD(<1%)"
        } else if result.diff_percent < 5.0 {
            "MINOR(<5%)"
        } else if result.diff_percent < 15.0 {
            "MODERATE(<15%)"
        } else {
            "HIGH(>=15%)"
        };

        entries.push(ReportEntry {
            name: name.clone(),
            ext: ext.clone(),
            diff_percent: result.diff_percent,
            actual_dims: result.actual_dims,
            expected_dims: result.expected_dims,
            status,
        });
    }

    entries
}

fn format_report(title: &str, entries: &[ReportEntry]) -> String {
    let mut report = String::new();
    writeln!(
        report,
        "╔══════════════════════════════════════════════════════════════════════════════╗"
    )
    .unwrap();
    writeln!(report, "║ {:^76} ║", title).unwrap();
    writeln!(
        report,
        "╠══════════════════════════════════════════════════════════════════════════════╣"
    )
    .unwrap();
    writeln!(
        report,
        "║ {:30} │ {:4} │ {:>8} │ {:>13} │ {:>13} │ {:12} ║",
        "Name", "Ext", "Diff%", "Actual(WxH)", "Expected(WxH)", "Status"
    )
    .unwrap();
    writeln!(
        report,
        "╠══════════════════════════════════════════════════════════════════════════════╣"
    )
    .unwrap();

    let mut perfect = 0usize;
    let mut good = 0usize;
    let mut minor = 0usize;
    let mut moderate = 0usize;
    let mut high = 0usize;
    let mut skipped = 0usize;
    let mut errored = 0usize;

    for e in entries {
        let dims_actual = if e.actual_dims == (0, 0) {
            "N/A".to_string()
        } else {
            format!("{}x{}", e.actual_dims.0, e.actual_dims.1)
        };
        let dims_expected = if e.expected_dims == (0, 0) {
            "N/A".to_string()
        } else {
            format!("{}x{}", e.expected_dims.0, e.expected_dims.1)
        };
        let diff_str = if e.diff_percent < 0.0 {
            "N/A".to_string()
        } else {
            format!("{:.2}%", e.diff_percent)
        };

        writeln!(
            report,
            "║ {:30} │ {:4} │ {:>8} │ {:>13} │ {:>13} │ {:12} ║",
            e.name, e.ext, diff_str, dims_actual, dims_expected, e.status
        )
        .unwrap();

        match e.status {
            "PERFECT" => perfect += 1,
            "GOOD(<1%)" => good += 1,
            "MINOR(<5%)" => minor += 1,
            "MODERATE(<15%)" => moderate += 1,
            "HIGH(>=15%)" => high += 1,
            "SKIP(no ref)" => skipped += 1,
            _ => errored += 1,
        }
    }

    let total = entries.len();
    writeln!(
        report,
        "╠══════════════════════════════════════════════════════════════════════════════╣"
    )
    .unwrap();
    writeln!(report, "║ Summary: {} total │ {} perfect │ {} good │ {} minor │ {} moderate │ {} high │ {} skip │ {} err",
        total, perfect, good, minor, moderate, high, skipped, errored).unwrap();
    writeln!(
        report,
        "╚══════════════════════════════════════════════════════════════════════════════╝"
    )
    .unwrap();

    report
}

fn save_report(filename: &str, report: &str) {
    let report_path = render_helpers::testdata_dir().join("diffs").join(filename);
    std::fs::create_dir_all(report_path.parent().unwrap()).ok();
    let mut f = std::fs::File::create(&report_path).expect("create report file");
    f.write_all(report.as_bytes()).expect("write report");
    println!("Report saved to: {}", report_path.display());
}

fn check_high_diffs(entries: &[ReportEntry]) {
    let high_diffs: Vec<&ReportEntry> = entries
        .iter()
        .filter(|e| e.status == "HIGH(>=15%)")
        .collect();
    if !high_diffs.is_empty() {
        let mut msg = String::from("HIGH diff entries (>=15%):\n");
        for e in &high_diffs {
            writeln!(msg, "  - {}.{}: {:.2}%", e.name, e.ext, e.diff_percent).unwrap();
        }
        eprintln!("{}", msg);
    }
}

#[test]
fn diff_report_labels() {
    let dir = render_helpers::testdata_dir();
    let dirs = vec![dir.clone(), dir.join("labels")];
    let entries = scan_dirs(&dirs);
    let report = format_report("Labels Diff Report (813×1626)", &entries);

    println!("\n{}", report);
    save_report("diff_report_labels.txt", &report);
    check_high_diffs(&entries);
}

#[test]
fn diff_report_unit() {
    let dir = render_helpers::testdata_dir();
    let unit_dir = dir.join("unit");
    for &(ext, name, _) in language_goldens::FIXED_REFERENCES {
        language_goldens::require_fixture(&unit_dir, ext, name);
    }
    let entries = scan_dirs(&[unit_dir]);
    let report = format_report("Unit Diff Report (813×1626)", &entries);

    println!("\n{}", report);
    save_report("diff_report_unit.txt", &report);
    check_high_diffs(&entries);
    for &(ext, name, tolerance) in language_goldens::FIXED_REFERENCES {
        let row = entries
            .iter()
            .find(|row| row.ext == ext && row.name == name)
            .unwrap_or_else(|| panic!("missing independent {ext} report entry: {name}"));
        assert!(
            (0.0..=tolerance).contains(&row.diff_percent),
            "{name}: {:.6}% difference from independent reference (limit {tolerance}%)",
            row.diff_percent
        );
    }
}

#[test]
fn diff_report_reverse() {
    let mut entries = Vec::new();
    for case in reverse_golden::CASES {
        for language in [
            labelize::ReverseLanguage::Zpl,
            labelize::ReverseLanguage::Tspl,
        ] {
            let result = reverse_golden::compare(case, language);
            let name = format!("reverse_{}_{}", case.name, language.file_extension());
            image_compare::save_diff_image(&name, result.diff_image.as_ref().unwrap());
            image_compare::save_comparison_image(
                &name,
                result.expected_image.as_ref().unwrap(),
                result.actual_image.as_ref().unwrap(),
            );
            entries.push(ReportEntry {
                name,
                ext: language.file_extension().to_string(),
                diff_percent: result.diff_percent,
                actual_dims: result.actual_dims,
                expected_dims: result.expected_dims,
                status: if result.diff_percent == 0.0 {
                    "PERFECT"
                } else {
                    "ERR(reverse)"
                },
            });
        }
    }
    let report = format_report("Reverse Rendering Diff Report (zero tolerance)", &entries);
    println!("\n{report}");
    save_report("diff_report_reverse.txt", &report);
    assert!(
        entries.iter().all(|e| e.diff_percent == 0.0),
        "reverse goldens must match exactly"
    );
}

#[path = "common/labelary_i18n.rs"]
mod labelary_i18n;

#[test]
fn diff_report_labelary_i18n() {
    let mut report = String::from(
        "Labelary FAQ international text (8 dpmm)\n\n\
         Sample       Font      Canvas    Page diff   Max diff    Ink IoU    Min IoU\n",
    );
    let cases = labelary_i18n::CASES["fixtures"].as_object().unwrap();
    let mut comparisons = Vec::new();
    for (name, case) in cases {
        let (result, image) = labelary_i18n::compare(name);
        let stem = format!("labelary_i18n_{name}");
        image_compare::save_diff_image(&stem, image.diff_image.as_ref().unwrap());
        image_compare::save_comparison_image(
            &stem,
            image.expected_image.as_ref().unwrap(),
            image.actual_image.as_ref().unwrap(),
        );
        let (w, h) = image.actual_dims;
        writeln!(
            report,
            "{name:<13}{:>4}  {:>10}  {:>10.4}%  {:>8.2}%  {:>8.2}%  {:>8.2}%",
            case["font"].as_str().unwrap(),
            format!("{w}x{h}"),
            image.diff_percent,
            result.max_diff,
            result.ink_iou,
            result.min_ink_iou
        )
        .unwrap();
        comparisons.push((name, result));
    }
    println!("{report}");
    save_report("diff_report_labelary_i18n.txt", &report);
    for (name, result) in comparisons {
        result.check(name);
    }
}

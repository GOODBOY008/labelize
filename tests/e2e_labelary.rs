mod common;
#[path = "common/language_goldens.rs"]
mod language_goldens;

use common::image_compare;
use common::labelary_client;
use common::render_helpers;

/// Tolerance for Labelary comparison tests.
const LABELARY_TOLERANCE: f64 = 15.0;

fn compare_against_labelary(zpl: &str, name: &str) {
    let opts = render_helpers::default_options();
    let (width_in, height_in) = render_helpers::LABELARY_LABEL_SIZE_IN;

    let labelary_png =
        match labelary_client::labelary_render(zpl, opts.dpmm as u8, width_in, height_in) {
            Some(png) => png,
            None => {
                eprintln!("SKIP {}: Labelary API unreachable", name);
                return;
            }
        };

    let actual_png = render_helpers::render_zpl_to_png(zpl, opts);
    let result = image_compare::compare_images(&actual_png, &labelary_png);

    eprintln!(
        "Labelary comparison '{}': {:.2}% pixel diff, dims match: {}",
        name, result.diff_percent, result.dimensions_match
    );

    if result.diff_percent > LABELARY_TOLERANCE {
        image_compare::save_diff_image(&format!("labelary_{}", name), &result.diff_image);
    }

    assert!(
        result.diff_percent <= LABELARY_TOLERANCE,
        "Labelary comparison '{}' FAILED: {:.2}% pixel diff (tolerance: {:.2}%)",
        name,
        result.diff_percent,
        LABELARY_TOLERANCE,
    );
}

#[test]
#[ignore = "requires network access to Labelary API"]
fn labelary_text_label() {
    compare_against_labelary("^XA^FO50,50^A0N,40,40^FDHello World^FS^XZ", "text_label");
}

#[test]
#[ignore = "requires network access to Labelary API"]
fn labelary_barcode128() {
    compare_against_labelary("^XA^FO50,50^BCN,100,Y,N,N^FD123456789^FS^XZ", "barcode128");
}

#[test]
#[ignore = "requires network access to Labelary API"]
fn labelary_graphic_box() {
    compare_against_labelary("^XA^FO50,50^GB200,100,3^FS^XZ", "graphic_box");
}

#[test]
#[ignore = "requires network access to Labelary API"]
fn labelary_qr_code() {
    compare_against_labelary("^XA^FO50,50^BQN,2,5^FDQA,Hello^FS^XZ", "qr_code");
}

#[test]
#[ignore = "requires network access to Labelary API"]
fn labelary_mixed_label() {
    compare_against_labelary(
        "^XA^FO50,50^A0N,30,30^FDShipping Label^FS^FO50,100^BCN,80,Y,N,N^FD12345^FS^FO50,250^GB300,100,3^FS^XZ",
        "mixed_label",
    );
}

#[test]
#[ignore = "requires network access to Labelary API"]
fn labelary_gd_thin_right() {
    compare_against_labelary("^XA^FO50,50^GD200,200,5,B,R^FS^XZ", "gd_thin_right");
}

#[test]
#[ignore = "requires network access to Labelary API"]
fn labelary_gd_thin_left() {
    compare_against_labelary("^XA^FO50,50^GD200,200,5,B,L^FS^XZ", "gd_thin_left");
}

#[test]
#[ignore = "requires network access to Labelary API"]
fn labelary_gd_thick_fill() {
    compare_against_labelary(
        "^XA^FO50,50^GD200,300,200,B,R^FS^FO300,50^GD200,300,200,B,L^FS^XZ",
        "gd_thick_fill",
    );
}

#[test]
#[ignore = "requires network access to Labelary API"]
fn labelary_gd_default_params() {
    compare_against_labelary(
        "^XA^FO50,50^GD300,400,10^FS^FO400,50^GD300,400,10,B,L^FS^XZ",
        "gd_default_params",
    );
}

/// Download Labelary reference PNGs (813×1626) for every ZPL file in testdata/unit/.
/// Uses default_options() dimensions so the reference size matches our renderer output,
/// eliminating the systematic size-mismatch diff.
/// Run with: cargo test --test e2e_labelary update_unit_golden_pngs -- --ignored --nocapture
#[test]
#[ignore = "requires network access; updates unit golden PNGs in place"]
fn update_unit_golden_pngs() {
    let opts = render_helpers::default_options();
    let (width_in, height_in) = render_helpers::LABELARY_LABEL_SIZE_IN;
    let unit_dir = render_helpers::testdata_dir().join("unit");

    let mut paths: Vec<_> = std::fs::read_dir(&unit_dir)
        .expect("read unit dir")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("zpl"))
        .collect();
    paths.sort();

    let mut updated = 0usize;
    let mut failed = 0usize;

    for zpl_path in &paths {
        let name = zpl_path.file_stem().unwrap().to_string_lossy().to_string();
        if language_goldens::fixed_tolerance("zpl", &name).is_some() {
            language_goldens::require_fixture(&unit_dir, "zpl", &name);
            continue;
        }
        let zpl = std::fs::read(zpl_path).expect("read zpl");
        eprint!("  {}: ", name);

        match labelary_client::labelary_bytes(&zpl, opts.dpmm as u8, width_in, height_in) {
            Some(png) => {
                let out = unit_dir.join(format!("{}.png", name));
                std::fs::write(&out, &png).expect("write png");
                eprintln!("OK ({} bytes)", png.len());
                updated += 1;
            }
            None => {
                eprintln!("FAILED (API unreachable or error)");
                failed += 1;
            }
        }
    }

    eprintln!("\nDone — updated: {}, failed: {}", updated, failed);
    assert_eq!(
        failed, 0,
        "{} unit golden PNGs could not be fetched from Labelary",
        failed
    );
}

/// Bootstrap Labelary reference PNGs for any ZPL file that does not yet have a matching PNG.
/// Scans both testdata/unit/ (→ 813×1626) and testdata/labels/ (→ 813×1626).
/// Uses default_options() for both directories so reference size matches our renderer output.
/// Safe to re-run: existing PNGs are never overwritten.
///
/// Run with:
///   cargo test --test e2e_labelary bootstrap_golden_pngs -- --ignored --nocapture
///
/// After this, regenerate diff images:
///   cargo test --test e2e_diff_report -- --nocapture
#[test]
#[ignore = "requires network access to Labelary API"]
fn bootstrap_golden_pngs() {
    struct DirConfig {
        dir: std::path::PathBuf,
        opts: labelize::DrawerOptions,
        label: &'static str,
    }

    let testdata = render_helpers::testdata_dir();
    let configs = vec![
        DirConfig {
            dir: testdata.join("unit"),
            opts: render_helpers::default_options(),
            label: "unit (813×1626)",
        },
        DirConfig {
            dir: testdata.join("labels"),
            opts: render_helpers::default_options(),
            label: "labels (813×1626)",
        },
    ];

    let mut bootstrapped = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;

    for cfg in &configs {
        if !cfg.dir.exists() {
            continue;
        }
        let (width_in, height_in) = render_helpers::LABELARY_LABEL_SIZE_IN;

        let mut paths: Vec<_> = std::fs::read_dir(&cfg.dir)
            .expect("read dir")
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("zpl"))
            .collect();
        paths.sort();

        eprintln!("\n[{}]", cfg.label);
        for zpl_path in &paths {
            let name = zpl_path.file_stem().unwrap().to_string_lossy().to_string();
            let png_path = cfg.dir.join(format!("{}.png", name));

            if language_goldens::fixed_tolerance("zpl", &name).is_some() {
                language_goldens::require_fixture(&cfg.dir, "zpl", &name);
                skipped += 1;
                continue;
            }
            if png_path.exists() {
                skipped += 1;
                continue;
            }

            let zpl = std::fs::read(zpl_path).expect("read zpl");
            eprint!("  {} [NEW]: ", name);

            match labelary_client::labelary_bytes(&zpl, cfg.opts.dpmm as u8, width_in, height_in) {
                Some(png) => {
                    std::fs::write(&png_path, &png).expect("write png");
                    eprintln!("OK ({} bytes)", png.len());
                    bootstrapped += 1;
                }
                None => {
                    eprintln!("FAILED (API unreachable or error)");
                    failed += 1;
                }
            }
        }
    }

    eprintln!(
        "\nDone — bootstrapped: {}, already existed: {}, failed: {}",
        bootstrapped, skipped, failed
    );
    assert_eq!(
        failed, 0,
        "{} golden PNGs could not be fetched from Labelary",
        failed
    );
}

fn check_digest(path: &std::path::Path, expected: &str) {
    use sha2::{Digest, Sha256};

    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(
        Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
        expected,
        "{}",
        path.display()
    );
}

/// Offline provenance check. Never accept a Labelize-rendered PNG as the
/// expected image for a ZPL job, even when updating other local snapshots.
#[test]
fn forward_zpl_captures_match_the_audited_requests() {
    use std::collections::BTreeSet;
    use std::fs;

    let dir = render_helpers::testdata_dir();
    let mut pending = BTreeSet::new();
    for group in ["labels", "unit"] {
        for entry in fs::read_dir(dir.join(group)).unwrap() {
            let source = entry.unwrap().path();
            if source.extension().is_some_and(|ext| ext == "zpl") {
                pending.insert(source);
            }
        }
    }
    let manifest = include_str!("../testdata/labelary/forward.tsv");
    for line in manifest.lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        let [name, source_hash, png_hash] = fields.as_slice() else {
            panic!("invalid Labelary capture row {line}");
        };
        let source = dir.join(name);
        assert!(
            pending.remove(&source),
            "unknown or duplicate request {name}"
        );
        let png = source.with_extension("png");
        check_digest(&source, source_hash);
        check_digest(&png, png_hash);
        assert_eq!(
            image::image_dimensions(&png).unwrap(),
            (813, 1626),
            "{name}"
        );
    }
    assert!(pending.is_empty(), "missing Labelary records: {pending:?}");
}

/// Indirect comparisons complement the native goldens. The form and clock
/// controls have their own manifest and test in e2e_syntax_display.
#[test]
fn indirect_labelary_captures_cover_the_other_native_jobs() {
    use std::collections::BTreeSet;
    use std::fs;

    let dir = render_helpers::testdata_dir();
    let controls = dir.join("syntax-display/controls");
    let mut pending = BTreeSet::new();
    for group in ["labels", "unit", "reverse"] {
        for entry in fs::read_dir(dir.join(group)).unwrap() {
            let source = entry.unwrap().path();
            let extension = source.extension().and_then(|ext| ext.to_str());
            if matches!(extension, Some("epl" | "tspl" | "cpcl" | "dpl"))
                && !(group == "unit" && controls.join(source.file_name().unwrap()).is_file())
            {
                pending.insert(source);
            }
        }
    }
    let manifest = include_str!("../testdata/labelary/indirect.tsv");
    for line in manifest.lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        let [name, request, response, url, native_hash, request_hash, png_hash, method, notes] =
            fields.as_slice()
        else {
            panic!("invalid indirect Labelary record {line}");
        };
        let source = dir.join(name);
        assert!(pending.remove(&source), "unknown or duplicate job {name}");
        assert!(!method.is_empty() && !notes.is_empty(), "{name}");
        assert!(url.starts_with("https://api.labelary.com/v1/printers/") && url.ends_with("/0/"));
        let folder = if name.starts_with("reverse/") {
            dir.join("reverse")
        } else {
            dir.join("labelary/indirect")
        };
        let zpl = folder
            .join(source.file_stem().unwrap())
            .with_extension("zpl");
        let png = zpl.with_extension("png");
        assert_eq!(dir.join(request), zpl);
        assert_eq!(dir.join(response), png);
        check_digest(&source, native_hash);
        check_digest(&zpl, request_hash);
        check_digest(&png, png_hash);
        assert_eq!(
            image::image_dimensions(&png).unwrap(),
            image::image_dimensions(source.with_extension("png")).unwrap(),
            "{name}"
        );
    }
    assert!(pending.is_empty(), "missing indirect records: {pending:?}");
}

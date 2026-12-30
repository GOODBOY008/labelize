//! The ordinary goldens keep printer semantics. These use the same original
//! requests and immutable Labelary captures with command-order binding.
use labelize::{InputOptions, Language, RenderOptions, ZplFieldMode};
use std::{fs, path::Path};

const FIXTURES: &str = "testdata/syntax-display/fields";

fn render(path: &Path, mode: ZplFieldMode) -> image::RgbaImage {
    let out = InputOptions::new(Default::default(), mode)
        .render_png(
            &fs::read(path).unwrap(),
            RenderOptions {
                language: Some(Language::Zpl),
                width_mm: Some(101.625),
                height_mm: Some(203.25),
                dpmm: 8,
                antialias: true,
            },
            Default::default(),
            Default::default(),
        )
        .unwrap();
    assert_eq!(out.labels, 1, "{path:?}");
    image::load_from_memory(&out.bytes).unwrap().into_rgba8()
}

fn changed(a: &image::Rgba<u8>, b: &image::Rgba<u8>) -> bool {
    a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 32)
}

fn compare(path: &Path, actual: &image::RgbaImage, max_pixels: usize) {
    let reference = image::open(path.with_extension("png"))
        .unwrap()
        .into_rgba8();
    assert_eq!(reference.dimensions(), (813, 1626), "{path:?}");
    assert_eq!(actual.dimensions(), reference.dimensions(), "{path:?}");
    let changed = actual
        .pixels()
        .zip(reference.pixels())
        .filter(|(a, b)| changed(a, b))
        .count();
    assert!(
        changed <= max_pixels,
        "{path:?}: {changed} pixels, limit {max_pixels}"
    );
}

fn fields(name: &str, original_limit: usize, portable_limit: usize) {
    use ZplFieldMode::{Labelary, Printer};
    let base = Path::new(FIXTURES);
    let source = Path::new("testdata/unit").join(format!("zpl_syntax_{name}.zpl"));
    let portable = base.join("portable").join(format!("{name}.zpl"));
    let visible = base.join("visible").join(format!("{name}.zpl"));
    let preview = render(&source, Labelary);
    compare(&source, &preview, original_limit);
    // Independently spell out the visible fields. Labelary returns exactly
    // the same RGBA page for this request as for the original commands.
    assert!(
        preview == render(&visible, Printer),
        "{name}: field contents or placement"
    );
    let native = render(&source, Printer);
    assert!(
        preview != native,
        "{name}: lost the distinction between modes"
    );
    compare(&portable, &native, portable_limit);
    for mode in [Printer, Labelary] {
        assert!(
            native == render(&portable, mode),
            "{name}: portable {mode:?}"
        );
    }
}

#[test]
fn golden_zpl_labelary_recall() {
    fields("recall", 1302, 2221);
}
#[test]
fn golden_zpl_labelary_replace() {
    fields("replace", 2667, 3004);
}

#[test]
fn golden_zpl_labelary_assignment_order() {
    use labelize::elements::LabelElement;
    use ZplFieldMode::{Labelary, Printer};

    let root = Path::new(FIXTURES);
    let reversed = root.join("order/replace_reversed.zpl");
    // Check the tiny second value explicitly. Losing it would change very
    // few pixels in the full-page comparison. ^FO positions are top-left,
    // while the Labelary JSON fields below report their text baselines.
    for (path, trace, large, corner, last, corner_limit) in [
        (
            Path::new("testdata/unit/zpl_syntax_replace.zpl").to_owned(),
            "replace",
            "EAST-21",
            Some("WEST-09"),
            "WEST-09",
            43,
        ),
        (
            reversed.clone(),
            "replace_reversed",
            "WEST-09",
            Some("EAST-21"),
            "EAST-21",
            58,
        ),
        (
            root.join("portable/replace.zpl"),
            "replace_portable",
            "WEST-09",
            None,
            "WEST-09",
            0,
        ),
    ] {
        let preview = render(&path, Labelary);
        let printer = render(&path, Printer);
        if path == reversed {
            compare(&path, &preview, 3062);
            compare(&path, &printer, 8716);
        }
        // Isolate the top margin above the heading. A blank corner alone
        // differs from the original and reversed API images by 149 and
        // 123 pixels, even if the large type happens to match perfectly.
        let reference = image::open(path.with_extension("png"))
            .unwrap()
            .into_rgba8();
        let margin = 18 * 813;
        assert!(
            printer.pixels().take(margin).all(|p| p.0 == [255; 4]),
            "{trace}"
        );
        let delta = preview
            .pixels()
            .zip(reference.pixels())
            .take(margin)
            .filter(|(a, b)| changed(a, b))
            .count();
        assert!(
            delta <= corner_limit,
            "{trace}: {delta} pixels in the top margin"
        );
        let bytes = fs::read(path).unwrap();
        let positions = |mode| {
            let labels = InputOptions::new(Default::default(), mode)
                .parse_labels(Language::Zpl, &bytes, 8, Default::default())
                .unwrap();
            assert_eq!(labels.len(), 1);
            labels[0]
                .elements
                .iter()
                .filter_map(|item| match item {
                    LabelElement::Text(t) => Some((t.position.x, t.position.y, t.text.clone())),
                    _ => None,
                })
                .skip(1)
                .collect::<Vec<_>>()
        };
        assert_eq!(positions(Printer), [(32, 104, last.to_owned())]);
        let mut expected = vec![(32, 104, large.to_owned())];
        let mut baselines = vec![serde_json::json!({"x":32,"y":160,"data":large})];
        if let Some(small) = corner {
            expected.push((0, 0, small.to_owned()));
            baselines.push(serde_json::json!({"x":0,"y":7,"data":small}));
        }
        assert_eq!(positions(Labelary), expected);
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join(format!("json/{trace}.json"))).unwrap())
                .unwrap();
        assert_eq!(
            &json["labels"][0]["fields"].as_array().unwrap()[1..],
            baselines
        );
    }
}

#[test]
fn golden_zpl_labelary_inline() {
    fields("inline", 2063, 3162);
}
#[test]
fn golden_zpl_labelary_clock() {
    fields("clock", 3853, 2888);
}

#[test]
fn golden_zpl_font_a_origin_and_baseline() {
    for axis in ["fo", "ft"] {
        for (direction, limit) in [("n", 15427), ("r", 15481), ("i", 15460), ("b", 15422)] {
            let path = Path::new(FIXTURES).join(format!("font-a/{axis}-{direction}.zpl"));
            compare(&path, &render(&path, ZplFieldMode::Printer), limit);
        }
    }
}

#[test]
fn field_capture_inputs_and_labelary_responses_are_pinned() {
    use sha2::{Digest, Sha256};
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../testdata/syntax-display/fields/manifest.json"
    ))
    .unwrap();
    let hashes = manifest["sha256"].as_object().unwrap();
    for (file, hash) in hashes {
        let bytes = fs::read(file).unwrap();
        let hex = Sha256::digest(&bytes)
            .iter()
            .map(|n| format!("{n:02x}"))
            .collect::<String>();
        assert_eq!(&hex, hash, "{file}");
    }
    let captures = manifest["captures"].as_array().unwrap();
    assert_eq!(captures.len(), 17);
    for row in captures {
        let req = row["request"].as_str().unwrap();
        let png = row["response"].as_str().unwrap();
        assert_eq!(
            row["endpoint"],
            "https://api.labelary.com/v1/printers/8dpmm/labels/4.005x8.01/0/"
        );
        assert!(hashes.contains_key(req) && hashes.contains_key(png));
        let path = Path::new(req);
        let expected = if row["kind"] == "visible" {
            let stem = path.file_stem().unwrap().to_str().unwrap();
            Path::new("testdata/unit").join(format!("zpl_syntax_{stem}.png"))
        } else {
            path.with_extension("png")
        };
        assert_eq!(Path::new(png), expected);
    }
}

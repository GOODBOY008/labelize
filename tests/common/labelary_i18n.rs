//! Fixed captures from the international text section of the Labelary FAQ.
//! This suite never contacts a service or bootstraps a missing reference.
use crate::common::image_compare::{compare_images, CompareResult};
use labelize::{
    render_png_with_text_options, FontFamily, FontRegistry, Language, RenderOptions, TextOptions,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{path::Path, sync::LazyLock};

pub static CASES: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../testdata/labelary_i18n/cases.json")).unwrap()
});

// Register the family defaults once, just as a server with a Noto manifest does.
// No language hint is needed for the explicit ^CFN, ^CFJ and ^CFL selections.
static FAMILIES: LazyLock<TextOptions> = LazyLock::new(|| {
    let mut builder = FontRegistry::builder().with_embedded_fonts();
    for (family, name) in [
        (FontFamily::Sans, "sans.ttf"),
        (FontFamily::Cjk, "cjk.otf"),
        (FontFamily::Arabic, "arabic.ttf"),
    ] {
        builder = builder
            .register_family_bytes(family, name, read(&format!("fonts/{name}")), &[])
            .unwrap();
    }
    TextOptions::default().with_font_registry(builder.build().unwrap())
});

fn read(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/labelary_i18n")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub struct Metrics {
    pub page_diff: f64,
    pub ink_iou: f64,
    pub max_diff: f64,
    pub min_ink_iou: f64,
}

impl Metrics {
    pub fn passes(&self) -> bool {
        self.page_diff <= self.max_diff && self.ink_iou >= self.min_ink_iou
    }

    pub fn check(&self, name: &str) {
        assert!(
            self.passes(),
            "{name}: {:.4}% page diff (max {}%), {:.2}% ink IoU (min {}%)",
            self.page_diff,
            self.max_diff,
            self.ink_iou,
            self.min_ink_iou
        );
    }
}

pub fn compare(name: &str) -> (Metrics, CompareResult) {
    let case = &CASES["fixtures"][name];
    let source = read(&format!("{name}.zpl"));
    let reference = read(&format!("{name}.png"));
    for (bytes, key) in [(&source, "source_sha256"), (&reference, "reference_sha256")] {
        assert_eq!(
            Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            case[key].as_str().unwrap(),
            "{name}: {key} differs from the fixed capture"
        );
    }
    let dpmm = CASES["dpmm"].as_i64().unwrap() as i32;
    // Labelary uses 203 dots per inch at 8 dpmm. A literal 25.4 mm/in
    // conversion would add pixels to several of the FAQ canvases.
    assert_eq!(dpmm, 8);
    let dots = |key: &str| case[key].as_u64().unwrap() as u32 * 203;
    let (width, height) = (dots("width_in"), dots("height_in"));
    let options = RenderOptions {
        language: Some(Language::Zpl),
        width_mm: Some(f64::from(width) / f64::from(dpmm)),
        height_mm: Some(f64::from(height) / f64::from(dpmm)),
        dpmm,
        ..Default::default()
    };
    let font = case["font"].as_str().unwrap();
    assert!(
        std::str::from_utf8(&source)
            .unwrap()
            .contains(&format!("^CF{font},")),
        "{name}: wrong default font in the manifest"
    );
    let text = match font {
        // The embedded condensed font has no Hebrew glyphs. Exercise actual
        // grapheme fallback and the original ^PA,1, without editing the job.
        "0" if name == "hebrew" => {
            let registry = FontRegistry::builder()
                .register_bytes("hebrew", read("fonts/hebrew.ttf"), &[])
                .unwrap()
                .build()
                .unwrap();
            TextOptions::from_params("unicode", None, true)
                .unwrap()
                .with_font_registry(registry)
        }
        "0" => TextOptions::default(),
        "N" | "J" | "L" => FAMILIES.clone(),
        other => panic!("unexpected font {other} for {name}"),
    };
    let actual = render_png_with_text_options(&source, options, Default::default(), text)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(actual.labels, 1, "{name}: expected one label");
    let image = compare_images(&actual.bytes, &reference);
    assert_eq!(image.expected_dims, (width, height), "{name}");
    assert!(image.dimensions_match, "{name}: unexpected canvas size");
    // Whitespace dominates these small text samples. The page threshold alone
    // could accept an empty label, so independently compare foreground masks.
    let mut intersection = 0u32;
    let mut union = 0u32;
    let expected = &image.expected_image;
    let rendered = &image.actual_image;
    for (a, b) in expected.pixels().zip(rendered.pixels()) {
        let (a, b) = (a[0] < 128, b[0] < 128);
        intersection += u32::from(a && b);
        union += u32::from(a || b);
    }
    let metrics = Metrics {
        ink_iou: 100.0 * f64::from(intersection) / f64::from(union.max(1)),
        page_diff: image.diff_percent,
        max_diff: case["max_diff_pct"].as_f64().unwrap(),
        min_ink_iou: case["min_ink_iou_pct"].as_f64().unwrap(),
    };
    (metrics, image)
}

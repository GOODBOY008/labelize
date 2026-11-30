use crate::common::{labelary_client, labelixa_client, render_helpers};
use labelize::{DrawerOptions, Language};
use std::path::Path;

/// Maximum percent difference from each committed independent reference.
pub const FIXED_REFERENCES: &[(&str, &str, f64)] = &[
    // Analytical dot patterns must match exactly.
    ("tspl", "tspl_bitmap_hex", 0.0),
    ("tspl", "tspl_bitmap_manual", 0.0),
    ("tspl", "tspl_spec_direction_0", 0.0),
    ("tspl", "tspl_spec_direction_1", 0.0),
    ("tspl", "tspl_spec_regions", 0.0),
    ("cpcl", "cpcl_spec_inverse_order", 0.0),
    ("cpcl", "cpcl_spec_diagonals", 0.0),
    ("cpcl", "cpcl_spec_eg", 0.0),
    ("cpcl", "cpcl_spec_cg", 0.0),
    // Captured Labelixa previews use the bounds documented in DIFF_THRESHOLDS.md.
    ("tspl", "tspl_real_drybox", 8.5),
    ("tspl", "tspl_real_probe_full", 12.5),
    ("tspl", "tspl_real_probe_text", 2.0),
    ("tspl", "tspl_real_sklad", 9.0),
    ("tspl", "tspl_real_te210", 9.0),
    ("cpcl", "cpcl_manual_examples", 15.0),
    ("cpcl", "cpcl_shipping", 17.5),
    ("cpcl", "cpcl_real_asset_tag", 18.5),
    ("cpcl", "cpcl_real_route_label", 13.0),
    ("cpcl", "cpcl_real_receipt", 10.5),
];

pub fn fixed_tolerance(ext: &str, name: &str) -> Option<f64> {
    FIXED_REFERENCES
        .iter()
        .find(|(language, case, _)| *language == ext && *case == name)
        .map(|(_, _, tolerance)| *tolerance)
}

pub fn require_fixture(dir: &Path, language: &str, name: &str) {
    for ext in [language, "png"] {
        let path = dir.join(format!("{name}.{ext}"));
        assert!(
            path.is_file(),
            "missing independent {language} fixture: {}",
            path.display()
        );
    }
}

/// Fetch a preview for a new snapshot and pad it to the declared canvas.
/// Callers require existing artwork for all fixed references.
pub fn bootstrap_preview(
    language: Language,
    source: &[u8],
    options: DrawerOptions,
    fallback: (u32, u32),
) -> Vec<u8> {
    let preview = labelixa_client::render_via_labelixa(language.name(), source);
    if let Some(png) = preview {
        let labels = language.parse(source, options.dpmm).expect("parse fixture");
        let (width, height) = labels
            .first()
            .and_then(|label| label.label_width_mm.zip(label.label_height_mm))
            .map(|(w, h)| {
                (
                    (w * f64::from(options.dpmm)).ceil() as u32,
                    (h * f64::from(options.dpmm)).ceil() as u32,
                )
            })
            .unwrap_or(fallback);
        eprintln!(
            "[bootstrap] {}: Labelixa preview, padded to {width}x{height}",
            language.name()
        );
        labelary_client::pad_png_to_size(&png, width, height)
    } else {
        eprintln!("[bootstrap] {}: renderer baseline", language.name());
        render_helpers::render_sized_to_png(language, source, options)
    }
}

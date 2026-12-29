use crate::common::{labelary_client, labelixa_client, render_helpers};
use labelize::{DrawerOptions, Language};
use std::path::Path;

/// Maximum percent difference from each committed independent reference.
pub const FIXED_REFERENCES: &[(&str, &str, f64)] = &[
    // Direct ^A@ request. Keep the separate ^A0 fallback gate at 0.5%.
    ("zpl", "zpl_named_font", 1.17979),
    // Labelary rendered the original ZPL. Rounding up to 0.00001% on the
    // 813 × 1626 canvas leaves less than one extra pixel. The same tests
    // separately require an exact match with the original literal controls.
    ("zpl", "zpl_syntax_charset", 0.20001),
    ("zpl", "zpl_syntax_clock", 1.78481),
    ("zpl", "zpl_syntax_fields", 0.28428),
    ("zpl", "zpl_syntax_inline", 0.38406),
    ("zpl", "zpl_syntax_lookup", 0.24192),
    ("zpl", "zpl_syntax_recall", 1.81045),
    ("zpl", "zpl_syntax_replace", 0.66252),
    // Indirect comparisons. Labelary rendered hand-written ZPL equivalents.
    // The same tests also require exact native controls for all four languages.
    ("epl", "epl_syntax_answers", 0.35657),
    ("epl", "epl_syntax_batch", 0.5046),
    ("epl", "epl_syntax_clock", 0.63291),
    ("epl", "epl_syntax_codes", 0.33883),
    ("epl", "epl_syntax_items", 0.51999),
    ("epl", "epl_syntax_literals", 0.32586),
    ("epl", "epl_syntax_numbers", 0.55548),
    ("epl", "epl_syntax_recall", 0.36522),
    ("tspl", "tspl_syntax_clock", 1.71993),
    ("cpcl", "cpcl_syntax_clock", 1.46963),
    ("dpl", "dpl_syntax_clock", 0.45),
    // Fixed references with a zero tolerance must match every pixel.
    ("cpcl", "cpcl_layout_axes", 0.0),
    ("cpcl", "cpcl_layout_bytes", 0.0),
    ("cpcl", "cpcl_layout_move", 0.0),
    ("cpcl", "cpcl_layout_persist", 0.0),
    ("dpl", "dpl_layout_mirror", 0.0),
    ("dpl", "dpl_layout_page", 0.0),
    ("dpl", "dpl_layout_turns", 0.0),
    ("dpl", "dpl_layout_units", 0.0),
    ("epl", "epl_layout_bottom", 0.0),
    ("epl", "epl_layout_reference", 0.0),
    ("epl", "epl_layout_width", 0.0),
    ("tspl", "tspl_layout_mirror", 0.0),
    ("tspl", "tspl_layout_pdf_area", 0.0),
    ("tspl", "tspl_layout_qr_area", 0.0),
    ("tspl", "tspl_layout_qr_grid", 0.0),
    ("tspl", "tspl_layout_shift", 0.0),
    ("zpl", "layout_axes", 0.0),
    ("zpl", "layout_baseline_turns", 0.0),
    ("zpl", "layout_cell_chain", 0.0),
    ("zpl", "layout_cell_turns", 0.0),
    ("zpl", "layout_defaults", 0.0),
    ("zpl", "layout_field_turns", 0.0),
    ("zpl", "layout_fractional", 0.0),
    ("zpl", "layout_half_dots", 0.0),
    ("zpl", "layout_home", 0.0),
    ("zpl", "layout_images", 0.0),
    ("zpl", "layout_invert", 0.0),
    ("zpl", "layout_media", 0.0),
    ("zpl", "layout_metric", 0.0),
    ("zpl", "layout_mirror", 0.0),
    ("zpl", "layout_multi_origin", 0.0),
    ("zpl", "layout_recall", 0.0),
    ("zpl", "layout_recall_nested", 0.0),
    ("zpl", "layout_recall_page", 0.0),
    ("zpl", "layout_recall_scale", 0.0),
    ("zpl", "layout_recall_turn", 0.0),
    ("zpl", "layout_shift", 0.0),
    ("zpl", "layout_symbol_edges", 0.0),
    ("epl", "epl_graphic_axes", 0.0),
    ("epl", "epl_graphic_files", 0.0),
    ("epl", "epl_spec_line_order", 0.0),
    ("epl", "epl_spec_gw", 0.0),
    ("dpl", "dpl_graphic_circles", 0.0),
    ("dpl", "dpl_graphic_files", 0.0),
    ("dpl", "dpl_graphic_paths", 0.0),
    ("dpl", "dpl_graphic_xor", 0.0),
    ("dpl", "dpl_spec_offsets", 0.0),
    ("dpl", "dpl_spec_recall", 0.0),
    ("zpl", "zpl_spec_field_reverse", 0.0),
    ("zpl", "zpl_spec_by_defaults", 0.0),
    ("zpl", "ean_upc_guards", 0.0),
    ("zpl", "field_edges", 0.0),
    ("zpl", "graphic_base64", 0.0),
    ("zpl", "graphic_recall_reverse", 0.0),
    ("zpl", "graphic_reverse", 0.0),
    ("zpl", "linear_field_data", 0.0),
    ("zpl", "postal_plessey_widths", 0.0),
    ("zpl", "retail_databar", 0.0),
    ("zpl", "retail_short_fields", 0.0),
    ("zpl", "upce_compression", 0.0),
    ("tspl", "tspl_graphic_files", 0.0),
    ("tspl", "tspl_graphic_mirror", 0.0),
    ("tspl", "tspl_graphic_modes", 0.0),
    ("tspl", "tspl_bitmap_hex", 0.0),
    ("tspl", "tspl_bitmap_manual", 0.0),
    ("tspl", "tspl_spec_direction_0", 0.0),
    ("tspl", "tspl_spec_direction_1", 0.0),
    ("tspl", "tspl_spec_regions", 0.0),
    ("cpcl", "cpcl_graphic_axes", 0.0),
    ("cpcl", "cpcl_graphic_layout", 0.0),
    ("cpcl", "cpcl_graphic_patterns", 0.0),
    ("cpcl", "cpcl_graphic_pcx", 0.0),
    ("cpcl", "cpcl_graphic_vertical", 0.0),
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

/// Render the same canvas in the golden assertion and the visual diff report.
pub fn render_unit(language: Language, source: &[u8]) -> Vec<u8> {
    let options = match language {
        Language::Tspl | Language::Cpcl => {
            return render_helpers::render_sized_to_png(
                language,
                source,
                render_helpers::unit_options(),
            );
        }
        Language::Zpl => render_helpers::default_options(), // Labelary 4.005 × 8.01 inches
        Language::Epl | Language::Dpl => render_helpers::unit_options(),
    };
    let labels = language
        .parse(source, options.dpmm)
        .expect("parse unit fixture");
    render_helpers::render_label_to_png(labels.first().expect("empty unit fixture"), options)
}

/// Both report and golden tests must bootstrap missing previews at the
/// same physical size. Never use the generic 8 dot/mm unit page here.
pub fn bootstrap_evolabel_dpl(name: &str, source: &[u8]) -> Vec<u8> {
    let (width, height) = match name {
        "dpl_real_manual_component" => (100, 50),
        "dpl_real_manual_order" => (80, 115),
        _ => panic!("missing DPL preview dimensions for {name}"),
    };
    crate::common::evolabel_client::evolabel_render(source, width, height).unwrap_or_else(|| {
        eprintln!("[bootstrap] '{name}': using renderer baseline for DPL");
        let dots = |mm| (f64::from(mm) * 300.0 / 25.4).floor() as u32;
        render_evolabel_dpl(source, dots(width), dots(height))
    })
}

/// The stored layout previews have three pixels per hundredth of an inch.
/// Parse at their exact 300 dpi. The integer dpmm below only allocates the
/// reference-sized canvas for the already positioned elements.
pub fn render_evolabel_dpl(source: &[u8], width: u32, height: u32) -> Vec<u8> {
    let labels = labelize::DplParser::with_dpi(300)
        .parse(source)
        .expect("parse DPL preview fixture");
    let options = DrawerOptions {
        label_width_mm: f64::from(width) / 12.0 - 1e-6,
        label_height_mm: f64::from(height) / 12.0 - 1e-6,
        dpmm: 12,
        ..render_helpers::unit_options()
    };
    render_helpers::render_label_to_png(labels.first().expect("empty DPL fixture"), options)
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

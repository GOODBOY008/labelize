//! Each catalog row with a limit remains an individually filterable Cargo test.
mod common;
mod golden;
#[path = "common/labelary_i18n.rs"]
mod labelary_i18n;
#[path = "common/language_goldens.rs"]
mod language_goldens;
#[path = "common/reverse_golden.rs"]
mod reverse_golden;
#[path = "common/zpl_field_goldens.rs"]
mod zpl_field_goldens;

use golden::Limit::Fixed;

macro_rules! cases {
    ($suite:ident; $($lang:ident { $($test:tt: $name:literal => $limit:tt,)* })*) => {
        $($(golden_test!($test, $suite, $lang, $name, $limit);)*)*
    };
}

macro_rules! golden_test {
    (_, $suite:ident, $lang:ident, $name:literal, ReportOnly) => {};
    ($test:ident, $suite:ident, $lang:ident, $name:literal, $limit:tt) => {
        #[test]
        fn $test() {
            check(golden::Case::new(
                stringify!($suite),
                labelize::Language::$lang,
                $name,
                $limit,
            ));
        }
    };
}

include!("golden/labels.rs");
include!("golden/unit.rs");

fn dpduk_prints() -> impl Iterator<Item = (labelize::OutputMode, image::GrayImage)> {
    use labelize::{render_png_with_output, Language, OutputMode, OutputOptions, RenderOptions};

    [
        OutputMode::Raster,
        #[cfg(feature = "vector")]
        OutputMode::Vector,
    ]
    .into_iter()
    .map(|mode| {
        let png = render_png_with_output(
            include_bytes!("../testdata/labels/dpduk.epl"),
            RenderOptions {
                language: Some(Language::Epl),
                width_mm: Some(101.625),
                height_mm: Some(203.25),
                dpmm: 8,
                antialias: false,
            },
            OutputOptions {
                mode,
                ..Default::default()
            },
        )
        .unwrap();
        let printed = image::load_from_memory(&png.bytes).unwrap().into_luma8();
        // ZB rotates the printed sheet. The saved reference precedes it.
        (mode, image::imageops::rotate180(&printed))
    })
}

#[test]
fn golden_dpduk_code128_matches_the_upright_capture_dot_for_dot() {
    use rxing::{helpers::detect_in_luma, BarcodeFormat};

    // The whole-page limit allows for differences between resident fonts.
    // The 200 bar rows, both quiet zones and one blank row on each edge
    // must agree exactly, including the encoded data and check symbol.
    let strip =
        |image: &image::GrayImage| image::imageops::crop_imm(image, 0, 549, 813, 202).to_image();
    let reference = strip(
        &image::open("testdata/labels/dpduk.png")
            .unwrap()
            .into_luma8(),
    );
    let decoded = detect_in_luma(
        reference.as_raw().clone(),
        reference.width(),
        reference.height(),
        Some(BarcodeFormat::CODE_128),
    )
    .unwrap();
    assert_eq!(decoded.getText(), "%007500122001234567890101901");
    for (mode, page) in dpduk_prints() {
        assert!(strip(&page) == reference, "DPD UK Code 128 ({mode:?})");
    }
}

#[test]
fn golden_dpduk_routing_fields_fit_beside_service_and_above_the_bars() {
    let reference = image::open("testdata/labels/dpduk.png")
        .unwrap()
        .into_luma8();
    // These two lines have no spaces. A blank column separates each
    // character. Also check ink coverage so a correctly positioned but
    // very thin substitute cannot pass on the whole-page score alone.
    for (mode, page) in dpduk_prints() {
        for (text, x, y, end_x, end_y, tolerance) in [
            ("FR-EXP-0100-TST0", 130, 386, 735, 471, 8),
            ("75T00", 669, 465, 813, 539, 4),
        ] {
            let measure = |image: &image::GrayImage| {
                let mut bounds = [end_x, end_y, x, y];
                let mut count = 0;
                let mut pixels = 0_u32;
                let mut previous = false;
                for col in x..end_x {
                    let mut ink = false;
                    for row in y..end_y {
                        if image.get_pixel(col, row)[0] < 128 {
                            ink = true;
                            pixels += 1;
                            bounds[0] = bounds[0].min(col);
                            bounds[1] = bounds[1].min(row);
                            bounds[2] = col + 1;
                            bounds[3] = bounds[3].max(row + 1);
                        }
                    }
                    count += usize::from(ink && !previous);
                    previous = ink;
                }
                assert_eq!(count, text.len(), "{mode:?} {text}");
                (bounds, pixels)
            };
            let (actual, ink) = measure(&page);
            let (expected, target) = measure(&reference);
            assert!(
                ink.abs_diff(target) * 10 <= target,
                "{mode:?} {text} ink {ink} vs {target} dots"
            );
            assert!(
                actual
                    .iter()
                    .zip(expected)
                    .all(|(&a, b)| a.abs_diff(b) <= tolerance),
                "{mode:?} {text} {actual:?} vs {expected:?}"
            );
        }
    }
}

// These printer-layout masks include an explicitly centered print buffer.
// Keep them independent of the ordinary file conversion default.
#[cfg(feature = "vector")]
#[test]
fn layout_vector_previews_match_the_independent_pages() {
    use labelize::{
        render_png_with_origin, EplOrigin, Language, OutputMode, OutputOptions, RenderOptions,
    };

    let mut checked = 0;
    for &(extension, name, limit) in language_goldens::FIXED_REFERENCES {
        if !name.starts_with("layout_") && !name.contains("_layout_") {
            continue;
        }
        assert_eq!(limit, 0., "{name}");
        let language = Language::from_name(extension).unwrap();
        let input = golden::Case::new("unit", language, name, Fixed).input();
        let reference = image::open(input.with_extension("png"))
            .unwrap()
            .into_luma8();
        let png = render_png_with_origin(
            &std::fs::read(input).unwrap(),
            RenderOptions {
                language: Some(language),
                width_mm: Some(f64::from(reference.width()) / 8.),
                height_mm: Some(f64::from(reference.height()) / 8.),
                dpmm: 8,
                antialias: language == Language::Zpl,
            },
            OutputOptions {
                mode: OutputMode::Vector,
                scale: 1.,
                all_pages: false,
            },
            Default::default(),
            EplOrigin::Centered,
        )
        .unwrap();
        let actual = image::load_from_memory(&png.bytes).unwrap().into_luma8();
        assert!(actual == reference, "vector layout differs for {name}");
        checked += 1;
    }
    assert!(checked >= 38);
}

fn check(case: golden::Case) {
    let limit = case.limit.expect("named golden requires a limit");
    let (result, actual) = case.compare();
    if case.name.contains("_syntax_") {
        // The report uses the original Labelary response. Independently
        // check every pixel against the old build's hand-expanded job.
        let control = common::render_helpers::testdata_dir()
            .join("syntax-display/local")
            .join(format!("{}.png", case.name));
        let expected = image::open(&control).unwrap().into_rgba8();
        assert!(
            result.dimensions_match,
            "{}: Labelary canvas mismatch",
            case.name
        );
        assert!(
            result.actual_image == expected,
            "{}: differs from the literal control {}",
            case.name,
            control.display()
        );
    }
    if case.name == "zpl_named_font" {
        let fallback = include_bytes!("../testdata/labelary/zpl_named_font-fallback.png");
        let control = common::image_compare::compare_images(&actual, fallback);
        assert!(
            control.diff_percent <= 0.5,
            "^A0 fallback differs by {}%",
            control.diff_percent
        );
    }
    if case.can_update()
        && result.diff_percent > 0.0
        && std::env::var("LABELIZE_UPDATE_GOLDEN").is_ok()
    {
        std::fs::write(case.input().with_extension("png"), actual).expect("update golden PNG");
        return;
    }
    assert!(
        result.diff_percent <= limit,
        "{}: {:.6}% difference (limit {}%), rendered {:?}, reference {:?}. Run cargo test --test e2e_diff_report diff_report_{} to inspect.",
        case.input().display(), result.diff_percent, limit, result.actual_dims,
        result.expected_dims, case.suite,
    );
}

#[test]
fn golden_epl_syntax_batch_second_page() {
    let pages = labelize::Language::Epl
        .parse(include_bytes!("../testdata/unit/epl_syntax_batch.epl"), 8)
        .unwrap();
    assert_eq!(pages.len(), 2);
    let actual = common::render_helpers::render_label_to_png(
        &pages[1],
        common::render_helpers::unit_options(),
    );
    let reference = include_bytes!("../testdata/syntax-display/labelary/epl_syntax_batch-2.png");
    let local = include_bytes!("../testdata/syntax-display/local/epl_syntax_batch-2.png");
    let result = common::image_compare::compare_images(&actual, reference);
    assert!(result.dimensions_match && result.diff_percent <= 0.5024);
    assert_eq!(
        common::image_compare::compare_images_exact(&actual, local).diff_percent,
        0.0
    );
}

macro_rules! reverse_tests {
    ($($name:literal => $zpl:ident, $tspl:ident;)*) => {$(
        #[test]
        fn $zpl() { check_reverse($name, labelize::ReverseLanguage::Zpl); }
        #[test]
        fn $tspl() { check_reverse($name, labelize::ReverseLanguage::Tspl); }
    )*};
}

fn check_reverse(name: &str, language: labelize::ReverseLanguage) {
    let case = reverse_golden::CASES
        .iter()
        .find(|case| case.name == name)
        .unwrap();
    let result = reverse_golden::compare(case, language);
    assert_eq!(
        result.diff_percent, 0.0,
        "{name} {language:?}: expected identical pixels and dimensions"
    );
}

reverse_tests! {
    "shipping" => golden_reverse_shipping_zpl, golden_reverse_shipping_tspl;
    "rgba" => golden_reverse_rgba_zpl, golden_reverse_rgba_tspl;
    "threshold" => golden_reverse_threshold_zpl, golden_reverse_threshold_tspl;
    "field_block" => golden_reverse_field_block_zpl, golden_reverse_field_block_tspl;
}

mod golden_labelary_i18n {
    use super::labelary_i18n;

    macro_rules! samples {
        ($($name:ident),+ $(,)?) => {$(
            #[test]
            fn $name() {
                let name = stringify!($name);
                let (metrics, _) = labelary_i18n::compare(name);
                metrics.check(name);
            }
        )+};
    }

    samples!(
        german, french, italian, spanish, portuguese, swedish, danish, polish, hebrew, turkish,
        cyrillic, greek, vietnamese, chinese, japanese, korean, arabic,
    );
}

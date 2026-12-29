//! Each catalog row with a limit remains an individually filterable Cargo test.
mod common;
mod golden;
#[path = "common/labelary_i18n.rs"]
mod labelary_i18n;
#[path = "common/language_goldens.rs"]
mod language_goldens;
#[path = "common/reverse_golden.rs"]
mod reverse_golden;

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

#[test]
fn golden_dpduk_code128_matches_the_upright_capture_dot_for_dot() {
    use image::imageops::{crop_imm, rotate180};
    use labelize::{render_png_with_output, Language, OutputMode, OutputOptions, RenderOptions};
    use rxing::{helpers::detect_in_luma, BarcodeFormat};

    // The whole-page limit allows for differences between resident fonts.
    // The 200 bar rows, both quiet zones and one blank row on each edge
    // must agree exactly, including the encoded data and check symbol.
    let strip = |image: &image::GrayImage| crop_imm(image, 0, 549, 813, 202).to_image();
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

    let src = include_bytes!("../testdata/labels/dpduk.epl");
    for mode in [
        OutputMode::Raster,
        #[cfg(feature = "vector")]
        OutputMode::Vector,
    ] {
        let png = render_png_with_output(
            src,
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
        assert!(
            strip(&rotate180(&printed)) == reference,
            "DPD UK Code 128 ({mode:?})"
        );
    }
}

// Keep the scale-one scene path tied to the same whole-page masks as the
// default output, including binary inputs and partial field coordinates.
#[cfg(feature = "vector")]
#[test]
fn layout_vector_previews_match_the_independent_pages() {
    use labelize::{render_png_with_output, Language, OutputMode, OutputOptions, RenderOptions};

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
        let png = render_png_with_output(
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

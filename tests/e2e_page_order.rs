//! Each frontend must print the same two distinct pages, in order.
use labelize::{detect_language, format_source, parse_labels, DrawerOptions, Language, Renderer};
use std::io::Cursor;

#[test]
fn all_languages_preserve_two_pages_before_and_after_formatting() {
    let jobs: &[(Language, &[u8])] = &[
        (
            Language::Zpl,
            include_bytes!("../testdata/page-order/two_pages.zpl"),
        ),
        (
            Language::Epl,
            include_bytes!("../testdata/page-order/two_pages.epl"),
        ),
        (
            Language::Tspl,
            include_bytes!("../testdata/page-order/two_pages.tspl"),
        ),
        (
            Language::Cpcl,
            include_bytes!("../testdata/page-order/two_pages.cpcl"),
        ),
        (
            Language::Dpl,
            include_bytes!("../testdata/page-order/two_pages.dpl"),
        ),
    ];
    let references = [
        include_bytes!("../testdata/page-order/first.png").as_slice(),
        include_bytes!("../testdata/page-order/second.png").as_slice(),
    ]
    .map(|png| image::load_from_memory(png).unwrap().into_rgba8());
    let options = DrawerOptions {
        label_width_mm: 8.0,
        label_height_mm: 5.0,
        dpmm: 8,
        ..Default::default()
    };
    let renderer = Renderer::new();
    for &(language, source) in jobs {
        assert_eq!(detect_language(source), language);
        let (_, formatted) = format_source(source, Some(language));
        for (form, bytes) in [("original", source), ("formatted", formatted.as_slice())] {
            let labels = parse_labels(language, bytes, options.dpmm).unwrap();
            assert_eq!(labels.len(), 2, "{language:?} {form}: page count");
            for (index, (label, expected)) in labels.iter().zip(&references).enumerate() {
                let mut png = Cursor::new(Vec::new());
                renderer
                    .draw_label_as_png(label, &mut png, options.clone())
                    .unwrap();
                let actual = image::load_from_memory(png.get_ref()).unwrap().into_rgba8();
                assert_eq!(
                    actual.dimensions(),
                    expected.dimensions(),
                    "{language:?} {form} page {}",
                    index + 1
                );
                if let Some((x, y, _)) = actual
                    .enumerate_pixels()
                    .find(|(x, y, px)| *px != expected.get_pixel(*x, *y))
                {
                    panic!(
                        "{language:?} {form} page {} differs at ({x}, {y})",
                        index + 1
                    );
                }
            }
        }
    }
}

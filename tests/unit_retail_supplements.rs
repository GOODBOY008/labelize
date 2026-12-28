//! EAN/UPC check digits and add-ons are two independent pieces of data.
use image::{imageops, GrayImage};
use labelize::{parse_labels, render_png, Language, RenderOptions};
use rxing::{
    helpers::detect_in_luma, BarcodeFormat, RXingResultMetadataType, RXingResultMetadataValue,
};

fn render(lang: Language, kind: &str, rotation: u32, data: &str, caption: bool) -> GrayImage {
    let job = match lang {
        Language::Tspl => format!(
            "SIZE 60 mm,60 mm\nDIRECTION 1\nCLS\nBARCODE 40,40,\"{kind}\",120,{},{},2,4,\"{data}\"\nPRINT 1\n",
            if caption { 2 } else { 0 }, rotation * 90
        ),
        Language::Epl => format!("N\nB40,40,{rotation},{kind},2,4,120,{},\"{data}\"\nP1\n",
            if caption { "B" } else { "N" }
        ),
        Language::Cpcl => {
            // A one-dot argument gives two-dot bars. Back up over the
            // quiet zone so the first primary module starts at x=40.
            let x = if kind.starts_with("EAN13") { 18 } else if kind.starts_with("EAN8") {26} else {22};
            format!("! 0 200 200 480 1\r\nB {kind} 1 1 120 {x} 40 {data}\r\nPRINT\r\n")
        },
        _ => unreachable!(),
    };
    let options = RenderOptions {
        width_mm: Some(60.0),
        height_mm: Some(60.0),
        language: Some(lang),
        ..Default::default()
    };
    let out = render_png(job.as_bytes(), options).unwrap_or_else(|err| panic!("{kind}: {err}"));
    image::load_from_memory(&out.bytes).unwrap().into_luma8()
}

fn verify(img: GrayImage, format: BarcodeFormat, expected: &str, extra: &str) {
    let (w, h) = img.dimensions();
    let scan = detect_in_luma(img.into_raw(), w, h, Some(format))
        .unwrap_or_else(|err| panic!("{format:?} {expected} + {extra}: {err}"));
    assert_eq!(scan.getText(), expected);
    assert!(
        matches!(
            scan.getRXingResultMetadata().get(&RXingResultMetadataType::UPC_EAN_EXTENSION),
            Some(RXingResultMetadataValue::UpcEanExtension(value)) if value == extra
        ),
        "missing {extra} on {format:?} {expected}"
    );
}

#[test]
fn non_zpl_retail_fields_keep_twelve_dot_guards() {
    for (lang, kind) in [
        (Language::Epl, "UA0"),
        (Language::Tspl, "UPCA"),
        (Language::Cpcl, "UPCA"),
    ] {
        let img = render(lang, kind, 0, "12345678901", false);
        // Data bars start at y = 40 and are 120 dots high. Only the six
        // two-dot guard bars continue below them in these formats.
        for (y, row) in img.rows().enumerate().skip(160) {
            let ink = row.filter(|p| p[0] == 0).count();
            assert_eq!(ink, if y < 172 { 12 } else { 0 }, "{lang:?} row {y}");
        }
    }
}

#[test]
fn main_digit_is_calculated_before_appending_the_supplement() {
    use BarcodeFormat::*;
    for (tspl, epl, base, format, expected) in [
        ("EAN13", "E3", "400638133393", EAN_13, "4006381333931"),
        ("EAN8", "E8", "4012345", EAN_8, "40123455"),
        ("UPCA", "UA", "04210000526", UPC_A, "042100005264"),
        ("UPCE", "UE", "425261", UPC_E, "04252614"),
    ] {
        for extra in ["03", "51234"] {
            let data = format!("{base}{extra}");
            let a = render(
                Language::Tspl,
                &format!("{tspl}+{}", extra.len()),
                0,
                &data,
                false,
            );
            let b = render(
                Language::Epl,
                &format!("{epl}{}", extra.len()),
                0,
                &data,
                false,
            );
            let mobile = format!("{tspl}{}", extra.len());
            for primary in [base, if tspl == "UPCE" { "0425261" } else { expected }] {
                let c = render(
                    Language::Cpcl,
                    &mobile,
                    0,
                    &format!("{primary} {extra}"),
                    false,
                );
                assert!(a == c, "{mobile} {extra}");
            }
            assert!(a == b, "{tspl} {extra}");
            verify(a, format, expected, extra);
        }
    }
}

#[test]
fn rotations_preserve_separation_and_the_reading_direction() {
    use BarcodeFormat::*;
    for (kind, base, modules, format, expected) in [
        ("EAN13", "400638133393", 95, EAN_13, "4006381333931"),
        ("EAN8", "4012345", 67, EAN_8, "40123455"),
        ("UPCA", "04210000526", 95, UPC_A, "042100005264"),
        ("UPCE", "425261", 51, UPC_E, "04252614"),
    ] {
        for (extra, addon_modules) in [("03", 20), ("00123", 47)] {
            let code = format!("{kind}+{}", extra.len());
            let data = format!("{base}{extra}");
            let width = (modules + 9 + addon_modules) * 2;
            let mut normal = None;
            for rotation in 0..4 {
                let img = render(Language::Tspl, &code, rotation, &data, true);
                let epl = match kind {
                    "EAN13" => "E3",
                    "EAN8" => "E8",
                    "UPCA" => "UA",
                    _ => "UE",
                };
                let other = render(
                    Language::Epl,
                    &format!("{epl}{}", extra.len()),
                    rotation,
                    &data,
                    true,
                );
                assert!(img == other, "EPL {code} rotated {rotation}");
                // Align the whole symbol, including the nine-module gap.
                // The add-on comes first on the page for 180 and 270 degrees.
                for (alignment, shift) in [(2, width / 2), (3, width)] {
                    let (x, y) = if rotation % 2 == 0 {
                        (40 + shift, 40)
                    } else {
                        (40, 40 + shift)
                    };
                    let source = format!("SIZE 60 mm,60 mm\nDIRECTION 1\nCLS\nBARCODE {x},{y},\"{code}\",120,2,{},2,4,{alignment},\"{data}\"\nPRINT 1\n", rotation * 90);
                    let out = render_png(source.as_bytes(), RenderOptions::default()).unwrap();
                    let other = image::load_from_memory(&out.bytes).unwrap().into_luma8();
                    assert!(
                        img == other,
                        "{code} rotation {rotation}, anchor {alignment}"
                    );
                }
                let upright = match rotation {
                    1 => imageops::rotate270(&img),
                    2 => imageops::rotate180(&img),
                    3 => imageops::rotate90(&img),
                    _ => img,
                };
                // Remove white margins so the central scan line always crosses the bars.
                let (l, t, r, b) = upright
                    .enumerate_pixels()
                    .filter(|(_, _, p)| p[0] < 128)
                    .fold((480, 480, 0, 0), |(l, t, r, b), (x, y, _)| {
                        (l.min(x), t.min(y), r.max(x), b.max(y))
                    });
                assert!(
                    l > 0 && t > 0 && r < 479 && b < 479,
                    "clipped {code} {rotation}"
                );
                let ink = imageops::crop_imm(&upright, l, t, r - l + 1, b - t + 1).to_image();
                if let Some(ref expected) = normal {
                    assert!(expected == &ink, "{code} rotated {rotation}");
                } else {
                    normal = Some(ink);
                }
                let cropped = imageops::crop_imm(
                    &upright,
                    l.saturating_sub(20),
                    t.saturating_sub(8),
                    r - l + 41,
                    b - t + 17,
                )
                .to_image();
                verify(cropped, format, expected, extra);
            }
        }
    }
}

#[test]
fn invalid_supplements_are_not_absorbed_into_the_primary_symbol() {
    for data in [
        "400638133393",
        "4006381333932",
        "40063813339312X",
        "400638133393123",
    ] {
        let job = format!("N\nB40,40,0,E32,2,4,80,N,\"{data}\"\nP1\n");
        assert!(parse_labels(Language::Epl, job.as_bytes(), 8).is_err());
        let job = format!("BARCODE 40,40,\"EAN13+2\",80,0,0,2,4,\"{data}\"\nPRINT 1\n");
        assert!(parse_labels(Language::Tspl, job.as_bytes(), 8).is_err());
    }
}

#[test]
fn excessive_dimensions_fail_before_allocating_a_retail_image() {
    use labelize::barcodes::{ean13, ean8, upca, upce};
    for (height, width) in [(i32::MAX, 2), (80, i32::MAX), (30_000, 200)] {
        assert!(ean13::encode("400638133393", height, width).is_err());
        assert!(ean8::encode("4012345", height, width).is_err());
        assert!(upca::encode("04210000526", height, width).is_err());
        assert!(upce::encode("425261", height, width).is_err());
    }
}

#[test]
fn cpcl_short_ean8_is_left_padded_and_requires_a_separator() {
    let short = render(Language::Cpcl, "EAN82", 0, "123456 03", false);
    let full = render(Language::Tspl, "EAN8+2", 0, "012345603", false);
    assert!(short == full);
    verify(short, BarcodeFormat::EAN_8, "01234565", "03");
    for field in [
        "12345603",
        "123456 3",
        "123456 003",
        "123456 0X",
        "123456 03 05",
    ] {
        let job = format!("! 0 200 200 480 1\r\nB EAN82 2 1 120 40 40 {field}\r\nPRINT\r\n");
        assert!(
            parse_labels(Language::Cpcl, job.as_bytes(), 8).is_err(),
            "{field}"
        );
    }
}

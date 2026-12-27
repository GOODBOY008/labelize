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
        Language::Cpcl => format!("! 0 200 200 480 1\r\nB {kind} 2 1 120 40 40 {data}\r\nPRINT\r\n"),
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
    for rotation in 0..4 {
        let img = render(
            Language::Tspl,
            "EAN13+5",
            rotation,
            "40063813339300123",
            true,
        );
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
        let cropped =
            imageops::crop_imm(&upright, l - 20, t - 8, r - l + 41, b - t + 17).to_image();
        verify(cropped, BarcodeFormat::EAN_13, "4006381333931", "00123");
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

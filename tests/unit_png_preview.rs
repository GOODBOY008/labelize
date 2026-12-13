//! PNG preview quality is applied per field. Symbols use binary modules even
//! on a page containing grayscale artwork and at fractional scene scales.
use image::GrayImage;
use labelize::{render_png, render_png_with_output, DrawerOptions, OutputOptions, RenderOptions};

fn options() -> RenderOptions {
    RenderOptions {
        width_mm: Some(48.0),
        height_mm: Some(25.0),
        ..Default::default()
    }
}

fn decode(bytes: &[u8]) -> GrayImage {
    image::load_from_memory(bytes).unwrap().to_luma8()
}

fn has_gray(image: &GrayImage) -> bool {
    image.iter().any(|&v| v != 0 && v != 255)
}

#[test]
fn default_preview_smooths_each_shape_and_print_mode_stays_binary() {
    assert!(DrawerOptions::default().antialias);
    assert!(options().antialias);
    for field in [
        "^A0N,36,36^FDAb8",
        "^GC46,4",
        "^GC45,24",
        "^GE80,46,3",
        "^GE80,46,24",
        "^GB80,46,4,B,6",
        "^GD68,37,1,B,L",
        "^GD68,37,4,B,R",
        "^GD68,37,5,B,L",
    ] {
        let src = format!("^XA^FO8,8{field}^FS^XZ");
        let preview = render_png(src.as_bytes(), options()).unwrap();
        let explicit = render_png_with_output(
            src.as_bytes(),
            RenderOptions {
                antialias: true,
                ..options()
            },
            OutputOptions::default(),
        )
        .unwrap();
        assert!(preview.bytes == explicit.bytes, "{field}");
        let print = render_png(
            src.as_bytes(),
            RenderOptions {
                antialias: false,
                ..options()
            },
        )
        .unwrap();
        let preview = decode(&preview.bytes);
        let print = decode(&print.bytes);
        assert!(has_gray(&preview), "no gray edges for {field}");
        assert!(!has_gray(&print), "gray in print output for {field}");
        assert_eq!(preview.dimensions(), print.dimensions());
        assert!(print.iter().any(|&v| v == 0));
    }
}

#[test]
fn white_rounded_edges_preserve_ink_in_the_hollow_center() {
    let src = b"^XA^FO0,0^GB140,120,120,B^FS^FO10,10^GB110,90,5,W,7^FS^XZ";
    let image = decode(&render_png(src, options()).unwrap().bytes);
    assert!(has_gray(&image));
    assert_eq!(image.get_pixel(50, 10)[0], 255);
    assert_eq!(image.get_pixel(60, 50)[0], 0);
    assert_eq!(image.get_pixel(10, 10)[0], 0);
}

#[test]
fn barcode_and_qr_modules_stay_binary_next_to_gray_fields() {
    let src = b"^XA^FO10,10^GC64,4^FS^FO100,8^GD64,50,4,B,L^FS^FO194,10^A0N,30,25^FDLabel^FS^FO11,101^BY3^BCN,32,Y,N,N^FDA45^FS^FO276,95^BQN,2,3^FDLA,Q123^FS^XZ";
    let check = |bytes: &[u8], scale: f64| {
        let page = decode(bytes);
        for (start, width, gray) in [
            (0, 88, true),
            (90, 94, true),
            (188, 180, true),
            (0, 264, false),
            (270, 114, false),
        ] {
            let (top, height) = if gray { (0, 82) } else { (85, 115) };
            let dots = |v: i32| (f64::from(v) * scale) as u32;
            let region =
                image::imageops::crop_imm(&page, dots(start), dots(top), dots(width), dots(height))
                    .to_image();
            assert!(region.iter().any(|&v| v == 0), "empty {start} at {scale}");
            assert_eq!(has_gray(&region), gray, "region {start},{top} at {scale}");
        }
    };
    check(&render_png(src, options()).unwrap().bytes, 1.0);
    #[cfg(feature = "vector")]
    {
        assert!(labelize::ScenePngOptions::default().antialias);
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let output = OutputOptions {
                mode: labelize::OutputMode::Vector,
                scale,
                all_pages: false,
            };
            let result = render_png_with_output(src, options(), output).unwrap();
            check(&result.bytes, scale);
            let print = render_png_with_output(
                src,
                RenderOptions {
                    antialias: false,
                    ..options()
                },
                output,
            )
            .unwrap();
            assert!(!has_gray(&decode(&print.bytes)));
        }
    }
}

#[test]
fn overlapping_text_is_binary_only_inside_the_symbol() {
    let text = "^FO28,26^A0N,24,18^FDOVERLAP 1234567890^FS";
    let qr = "^FO20,20^BQN,2,4^FDQA,OVERLAP^FS";
    for fields in [format!("{text}{qr}"), format!("{qr}{text}")] {
        let job = format!("^XA{fields}^XZ");
        let check = |bytes: &[u8]| {
            let page = decode(bytes);
            let symbol = image::imageops::crop_imm(&page, 20, 20, 84, 84).to_image();
            assert!(symbol.contains(&0) && symbol.contains(&255));
            assert!(!has_gray(&symbol));
            assert!(has_gray(&page));
        };
        check(&render_png(job.as_bytes(), options()).unwrap().bytes);
        #[cfg(feature = "vector")]
        check(
            &render_png_with_output(
                job.as_bytes(),
                options(),
                OutputOptions {
                    mode: labelize::OutputMode::Vector,
                    ..Default::default()
                },
            )
            .unwrap()
            .bytes,
        );
    }
}

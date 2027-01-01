//! Check the real CLI and Axum entry points against the Rust rendering API.
#![cfg(feature = "cli")]

use labelize::{render_png, render_png_with_text_options, RenderOptions, TextOptions};
use std::{fs, path::Path, process::Command};

const JOB: &str = "^XA^FO8,8^A0N,32,32^FD保温杯^FS^XZ";
const SECOND: &str = "^XA^CI28^FO8,8^A0N,32,32^FD中文^FS^XZ";
const MISSING: &str = "^XA^CI28^FO8,8^A0N,32,32^FD𠀀^FS^XZ";
const MIXED_SCRIPT: &str = "^XA^CI28^FO8,8^A0N,32,32^FDΩЖ^FS^XZ";
const CJK_FAMILY: &str = "^XA^CI28^FO8,8^AJN,32,32^FDΩЖ^FS^XZ";
const NUMBERED: &str = "^XA^FO15,19^A0N,32,26^FN7^FS^FN7^FDEAST^FS^FN7^FDWEST^FS^XZ";
const NUMBERED_PREVIEW: &str = "^XA^FO15,19^A0N,32,26^FDEAST^FS^FDWEST^FS^XZ";

fn size() -> RenderOptions {
    RenderOptions {
        width_mm: Some(36.0),
        height_mm: Some(12.0),
        ..RenderOptions::default()
    }
}

fn expected_png(job: &str) -> Vec<u8> {
    render_png_with_text_options(
        job.as_bytes(),
        size(),
        Default::default(),
        TextOptions::unicode(),
    )
    .unwrap()
    .bytes
}

fn cli(dir: &Path, args: &[&str]) {
    let result = run(dir, args);
    assert!(
        result.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_labelize"))
        .current_dir(dir)
        .args(args)
        .args(["--width", "36", "--height", "12"])
        .output()
        .unwrap()
}

#[test]
fn raw_chinese_zpl_renders_without_extra_options() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let raw = "^XA\n^CI28\n^FO20,20^AJN,36,36\n^FD商品：保温杯^FS\n^XZ";
    fs::write(dir.join("product.zpl"), raw).unwrap();
    cli(dir, &["convert", "product.zpl"]);
    let png = fs::read(dir.join("product.png")).unwrap();
    assert_eq!(png, render_png(raw.as_bytes(), size()).unwrap().bytes);
    let page = image::load_from_memory(&png).unwrap().to_luma8();
    assert!(page.contains(&0));
}

#[test]
fn numbered_fields_are_an_explicit_per_conversion_choice() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("job.zpl"), NUMBERED).unwrap();
    let printer = render_png(NUMBERED.as_bytes(), size()).unwrap().bytes;
    let preview = render_png(NUMBERED_PREVIEW.as_bytes(), size())
        .unwrap()
        .bytes;
    assert_ne!(printer, preview);
    for (mode, expected) in [("labelary", &preview), ("printer", &printer)] {
        cli(dir, &["convert", "job.zpl", "--zpl-fields", mode]);
        assert!(fs::read(dir.join("job.png")).unwrap() == *expected);
    }
    cli(dir, &["convert", "job.zpl"]);
    assert!(fs::read(dir.join("job.png")).unwrap() == printer);
    assert!(!run(dir, &["convert", "job.zpl", "--zpl-fields", "auto"])
        .status
        .success());
}

#[test]
fn convert_keeps_the_default_and_applies_fallback_to_every_output_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("job.zpl"), JOB).unwrap();
    cli(dir, &["convert", "job.zpl"]);
    let legacy = render_png(JOB.as_bytes(), size()).unwrap().bytes;
    assert_eq!(fs::read(dir.join("job.png")).unwrap(), legacy);

    let expected = expected_png(&JOB.replace("^XA", "^XA^CI28"));
    assert_ne!(expected, legacy);
    cli(dir, &["convert", "job.zpl", "--text-mode", "unicode"]);
    assert_eq!(fs::read(dir.join("job.png")).unwrap(), expected);

    fs::write(dir.join("job.zpl"), format!("{JOB}{SECOND}")).unwrap();
    cli(
        dir,
        &[
            "convert",
            "job.zpl",
            "--text-mode",
            "unicode",
            "--strict-glyphs",
        ],
    );
    assert_eq!(fs::read(dir.join("job_1.png")).unwrap(), expected);
    assert_eq!(
        fs::read(dir.join("job_2.png")).unwrap(),
        expected_png(SECOND)
    );
}

#[test]
fn strict_failure_on_the_second_label_preserves_numbered_destinations() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("job.zpl"), format!("{JOB}{MISSING}")).unwrap();
    fs::write(dir.join("preview_1.png"), b"previous").unwrap();
    let result = run(
        dir,
        &[
            "convert",
            "job.zpl",
            "--text-mode",
            "unicode",
            "--strict-glyphs",
            "-o",
            "preview.png",
        ],
    );
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(error.contains("label 2"), "{error}");
    assert!(error.contains("U+20000"), "{error}");
    assert!(result.stdout.is_empty());
    assert_eq!(fs::read(dir.join("preview_1.png")).unwrap(), b"previous");
    assert!(!dir.join("preview_2.png").exists());
    assert_eq!(
        fs::read_dir(dir).unwrap().count(),
        2,
        "temporary file leaked"
    );
}

fn font_config(dir: &Path) -> Vec<u8> {
    let registry = dir.join("registry");
    fs::create_dir(&registry).unwrap();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assets/fonts");
    let font = assets.join("DejaVuSansMono.ttf");
    fs::copy(&font, registry.join("mono.ttf")).unwrap();
    fs::copy(
        assets.join("DejaVuSansMonoBold.ttf"),
        registry.join("bold.ttf"),
    )
    .unwrap();
    fs::write(
        registry.join("fonts.json"),
        r#"{"fonts":[
            {"id":"regional","family":"cjk","path":"bold.ttf","locales":["zh-CN"]},
            {"id":"default","family":"cjk","path":"mono.ttf"},
            {"id":"bold","path":"bold.ttf"},
            {"id":"mono","path":"mono.ttf","locales":["ja"]}
        ]}"#,
    )
    .unwrap();
    let fonts = labelize::FontRegistry::builder()
        .with_embedded_fonts()
        .register_bytes("mono", fs::read(font).unwrap(), &["ja"])
        .unwrap()
        .build()
        .unwrap();
    let text = TextOptions::from_params("unicode", Some("ja"), true)
        .unwrap()
        .with_font_registry(fonts);
    let expected =
        render_png_with_text_options(MIXED_SCRIPT.as_bytes(), size(), Default::default(), text)
            .unwrap()
            .bytes;
    assert!(
        expected != expected_png(MIXED_SCRIPT),
        "test fixture must exercise the custom font"
    );
    expected
}

#[test]
fn local_font_paths_resolve_relative_to_the_manifest() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let expected = font_config(dir);
    fs::write(dir.join("job.zpl"), MIXED_SCRIPT).unwrap();
    cli(
        dir,
        &[
            "convert",
            "job.zpl",
            "--text-mode",
            "unicode",
            "--locale",
            "ja",
            "--strict-glyphs",
            "--font-config",
            "registry/fonts.json",
        ],
    );
    assert!(fs::read(dir.join("job.png")).unwrap() == expected);
}

#[test]
fn family_fonts_override_only_the_requested_designator_and_region() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let generic_mono = font_config(dir);
    let convert = |job: &str, extra: &[&str]| {
        fs::write(dir.join("job.zpl"), job).unwrap();
        let args = [
            "convert",
            "job.zpl",
            "--text-mode",
            "unicode",
            "--strict-glyphs",
            "--font-config",
            "registry/fonts.json",
        ];
        cli(dir, &[args.as_slice(), extra].concat());
        fs::read(dir.join("job.png")).unwrap()
    };
    // The tagged entry comes first, but Auto uses the family default.
    let default = convert(CJK_FAMILY, &[]);
    cli(
        dir,
        &["convert", "job.zpl", "--font-config", "registry/fonts.json"],
    );
    assert_eq!(fs::read(dir.join("job.png")).unwrap(), default);
    assert_ne!(default, expected_png(CJK_FAMILY));
    assert_eq!(convert(CJK_FAMILY, &["--locale", "ko"]), default);
    assert_ne!(convert(CJK_FAMILY, &["--locale", "zh-CN"]), default);
    // A non-family field must skip both family entries. In particular,
    // the untagged mono face must not displace the general bold fallback.
    let ordinary = convert(MIXED_SCRIPT, &["--locale", "ko"]);
    assert_ne!(ordinary, generic_mono);
    assert_eq!(ordinary, convert(MIXED_SCRIPT, &[]));
}

/// Verify the actual regional outlines, including the CLI manifest loader.
/// Prepare the files explicitly so ordinary CI never downloads fonts.
#[test]
#[ignore = "run python3 tools/fonts/prepare_noto.py --regions all first"]
fn noto_pack_selects_regional_han_forms() {
    use labelize::{FontFamily, FontRegistry};

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("output/noto");
    let manifest = pack.join("fonts.json");
    let job = "^XA^CI28^FO8,8^AJN,26,26^FD骨直令返海路角遍商告^FS^XZ";
    fs::write(dir.join("region.zpl"), job).unwrap();
    // The ZPL alone selects J. The manifest installs its default face.
    cli(
        dir,
        &[
            "convert",
            "region.zpl",
            "--font-config",
            manifest.to_str().unwrap(),
        ],
    );
    let printer = fs::read(dir.join("region.png")).unwrap();
    let mut variants = std::collections::HashSet::new();
    for (region, locale) in [
        ("jp", None),
        ("sc", Some("zh-Hans-CN")),
        ("tc", Some("zh-TW")),
        ("hk", Some("zh-Hant-HK")),
        ("kr", Some("ko-KR")),
    ] {
        let mut args = vec![
            "convert",
            "region.zpl",
            "--text-mode",
            "unicode",
            "--strict-glyphs",
            "--font-config",
            manifest.to_str().unwrap(),
        ];
        if let Some(tag) = locale {
            args.extend(["--locale", tag]);
        }
        cli(dir, &args);
        let actual = fs::read(dir.join("region.png")).unwrap();
        if locale.is_none() {
            assert!(
                printer == actual,
                "plain ZPL must select the default J face"
            );
        }

        // Build the expected image with only the requested face. Registering
        // every variant with the same accidental font must also fail.
        let bytes = fs::read(pack.join(format!("NotoSansCJK{region}-Regular.otf"))).unwrap();
        let fonts = FontRegistry::builder()
            .register_family_bytes(FontFamily::Cjk, region, bytes, &[])
            .unwrap()
            .build()
            .unwrap();
        let expected = render_png_with_text_options(
            job.as_bytes(),
            size(),
            Default::default(),
            TextOptions::from_params("unicode", None, true)
                .unwrap()
                .with_font_registry(fonts),
        )
        .unwrap();
        assert!(actual == expected.bytes, "unexpected face for {locale:?}");
        assert!(
            variants.insert(actual),
            "duplicate regional image for {region}"
        );
    }
}

// Exercise the override without requiring or shipping any commercial font.
// Only the PostScript name on a temporary open-source test face is synthetic.
fn condensed_test_face(source: &[u8]) -> Vec<u8> {
    use rustybuzz::ttf_parser::RawFace;
    use write_fonts::{
        tables::name::{Name, NameRecord},
        types::{NameId, Tag},
        FontBuilder,
    };
    let name = Name::new(vec![NameRecord::new(
        3,
        1,
        0x409,
        NameId::POSTSCRIPT_NAME,
        "HelveticaNeue-CondensedBold".to_owned().into(),
    )]);
    let original = RawFace::parse(source, 0).unwrap();
    let mut font = FontBuilder::new();
    for record in original.table_records {
        font.add_raw(
            Tag::new(&record.tag.to_bytes()),
            original.table(record.tag).unwrap(),
        );
    }
    font.add_table(&name).unwrap().build()
}

#[test]
fn condensed_override_is_local_to_unicode_jobs_and_matches_the_manifest() {
    let font = condensed_test_face(include_bytes!("../src/assets/fonts/DejaVuSansMono.ttf"));
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::create_dir(dir.join("registry")).unwrap();
    fs::write(dir.join("registry/face.ttf"), &font).unwrap();
    fs::write(
        dir.join("registry/fonts.json"),
        r#"{"fonts":[],"helvetica_neue_condensed_bold":"face.ttf"}"#,
    )
    .unwrap();
    let builder = labelize::FontRegistry::builder()
        .with_embedded_fonts()
        .with_helvetica_neue_condensed_bold(font.as_slice())
        .unwrap();
    assert!(builder
        .clone()
        .with_helvetica_neue_condensed_bold(font)
        .is_err());
    let registry = builder.build().unwrap();
    assert!(registry.entries().is_empty());
    assert!(format!("{registry:?}").len() < 512);
    let job = "^XA^CI28^FO8,8^A0N,32,32^FDAbZ 205^FS^XZ";
    fs::write(dir.join("job.zpl"), job).unwrap();
    cli(
        dir,
        &[
            "convert",
            "job.zpl",
            "--text-mode",
            "unicode",
            "--font-config",
            "registry/fonts.json",
        ],
    );
    let render = |mode: TextOptions, input: &str| {
        render_png_with_text_options(
            input.as_bytes(),
            size(),
            Default::default(),
            mode.with_font_registry(registry.clone()),
        )
        .unwrap()
        .bytes
    };
    let pixel_bytes = render(TextOptions::unicode(), job);
    assert!(fs::read(dir.join("job.png")).unwrap() == pixel_bytes);
    assert!(pixel_bytes != expected_png(job));
    assert!(
        render(TextOptions::default(), job) == render_png(job.as_bytes(), size()).unwrap().bytes
    );
    assert!(render(TextOptions::unicode(), MIXED_SCRIPT) == expected_png(MIXED_SCRIPT));

    #[cfg(feature = "vector")]
    {
        let output = labelize::OutputOptions {
            mode: labelize::OutputMode::Vector,
            ..Default::default()
        };
        let bytes = labelize::render_pdf_with_text_options(
            job.as_bytes(),
            size(),
            output,
            TextOptions::unicode().with_font_registry(registry),
        )
        .unwrap()
        .bytes;
        let pdf = lopdf::Document::load_mem(&bytes).unwrap();
        let page = pdf.get_pages()[&1];
        let fonts = pdf.get_page_fonts(page).unwrap();
        assert!(fonts.values().any(|f| f
            .get(b"BaseFont")
            .unwrap()
            .as_name()
            .unwrap()
            .ends_with(b"+HelveticaNeue-CondensedBold")));
        assert_eq!(pdf.extract_text(&[1]).unwrap().replace('\n', ""), "AbZ 205");
    }
}

#[test]
fn condensed_override_rejects_an_incomplete_face() {
    let symbols = condensed_test_face(include_bytes!("../src/assets/fonts/ZplGSCustom.ttf"));
    let error = labelize::FontRegistry::builder()
        .with_helvetica_neue_condensed_bold(symbols)
        .unwrap_err();
    assert!(error.to_string().contains("lacks an outline"), "{error}");
}

#[test]
fn invalid_text_options_and_font_manifests_fail_before_replacing_output() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("job.zpl"), JOB).unwrap();
    fs::write(dir.join("job.png"), b"previous").unwrap();
    fs::write(dir.join("fonts.json"), r#"{"fonts":[]}"#).unwrap();
    for args in [
        &["--text-mode", "other"][..],
        &["--strict-glyphs"],
        &["--locale", "ja"],
        &["--text-mode", "unicode", "--locale", "ja_JP"],
        &["--font-config", "fonts.json"],
    ] {
        let result = run(dir, &[&["convert", "job.zpl"][..], args].concat());
        assert!(!result.status.success(), "{args:?}");
    }
    let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assets/fonts/DejaVuSansMono.ttf");
    fs::copy(font, dir.join("mono.ttf")).unwrap();
    fs::File::create(dir.join("large.ttf"))
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    let args = [
        "convert",
        "job.zpl",
        "--text-mode",
        "unicode",
        "--font-config",
        "fonts.json",
    ];
    for (entries, message) in [
        (
            r#"{"id":"a","path":"mono.ttf"},{"id":"a","path":"mono.ttf"}"#,
            "duplicate",
        ),
        (
            r#"{"id":"a","path":"mono.ttf","locales":["ja_JP"]}"#,
            "locale",
        ),
        (
            r#"{"id":"a","path":"mono.ttf","family":"unknown"}"#,
            "family",
        ),
        (
            r#"{"id":"a","path":"mono.ttf","locale":"ja"}"#,
            "unknown field",
        ),
        (r#"{"id":"a","path":"missing.ttf"}"#, "missing.ttf"),
        (r#"{"id":"a","path":"job.zpl"}"#, "job.zpl"),
        (r#"{"id":"a","path":"large.ttf"}"#, "16 MiB"),
    ] {
        fs::write(
            dir.join("fonts.json"),
            format!(r#"{{"fonts":[{entries}]}}"#),
        )
        .unwrap();
        let result = run(dir, &args);
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{entries}");
        assert!(error.contains(message), "{entries}: {error}");
    }
    for (path, message) in [
        ("mono.ttf", "HelveticaNeue-CondensedBold"),
        ("large.ttf", "16 MiB"),
        ("missing.ttf", "missing.ttf"),
    ] {
        fs::write(
            dir.join("fonts.json"),
            format!(r#"{{"fonts":[],"helvetica_neue_condensed_bold":"{path}"}}"#),
        )
        .unwrap();
        let result = run(dir, &args);
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{path}");
        assert!(error.contains(message), "{path}: {error}");
    }
    assert_eq!(fs::read(dir.join("job.png")).unwrap(), b"previous");
}

#[test]
fn template_render_uses_fallback_for_a_missing_named_font() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(
        dir.join("job.tpl.zpl"),
        "^XA\n^CI28\n^FXLabelize field text^FS\n^FO8,8^A@N,32,32,E:F.TTF^FH^FD{{product}}^FS\n^XZ\n",
    )
    .unwrap();
    fs::write(dir.join("data.json"), r#"{"product":"保温杯"}"#).unwrap();
    let render = [
        "template",
        "render",
        "job.tpl.zpl",
        "--data",
        "data.json",
        "--text-mode",
        "unicode",
        "--strict-glyphs",
        "-o",
    ];
    cli(dir, &[&render[..], &["job.png"]].concat());
    let job = "^XA^CI28^FO8,8^A@N,32,32,E:F.TTF^FD保温杯^FS^XZ";
    let expected = expected_png(job);
    assert_ne!(expected, render_png(job.as_bytes(), size()).unwrap().bytes);
    assert_eq!(fs::read(dir.join("job.png")).unwrap(), expected);
    #[cfg(feature = "vector")]
    {
        cli(
            dir,
            &[&render[..], &["job.pdf", "--mode", "vector"]].concat(),
        );
        assert_pdf(&fs::read(dir.join("job.pdf")).unwrap(), job, 1);
    }
}

#[cfg(feature = "vector")]
fn assert_pdf(bytes: &[u8], job: &str, pages: usize) {
    let pdf = lopdf::Document::load_mem(bytes).unwrap();
    assert_eq!(pdf.get_pages().len(), pages);
    let output = labelize::OutputOptions {
        mode: labelize::OutputMode::Vector,
        all_pages: pages > 1,
        ..Default::default()
    };
    let expected = labelize::render_pdf_with_text_options(
        job.as_bytes(),
        size(),
        output,
        TextOptions::unicode(),
    )
    .unwrap();
    assert!(bytes == expected.bytes, "vector PDF differs from the SDK");
}

#[cfg(feature = "vector")]
#[test]
fn convert_applies_fallback_to_all_pdf_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("job.zpl"), format!("{JOB}{SECOND}")).unwrap();
    let args = [
        "convert",
        "job.zpl",
        "--text-mode",
        "unicode",
        "--strict-glyphs",
        "-t",
        "pdf",
        "--mode",
        "vector",
        "--all-pages",
    ];
    cli(dir, &args);
    let previous = fs::read(dir.join("job.pdf")).unwrap();
    assert_pdf(&previous, &format!("{JOB}{SECOND}"), 2);
    fs::write(dir.join("job.zpl"), format!("{JOB}{MISSING}")).unwrap();
    let failed = run(dir, &args);
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("label 2"));
    assert!(fs::read(dir.join("job.pdf")).unwrap() == previous);
}

#[cfg(feature = "serve")]
#[test]
fn http_text_options_are_validated_and_scoped_to_one_request() {
    use std::{net::TcpListener, process::Child, time::Duration};

    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let custom = font_config(dir);
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let _server = Server(
        Command::new(env!("CARGO_BIN_EXE_labelize"))
            .current_dir(dir)
            .args([
                "serve",
                "--font-config",
                "registry/fonts.json",
                "--host",
                "127.0.0.1",
                "--port",
                &port.to_string(),
            ])
            .spawn()
            .unwrap(),
    );
    let base = format!("http://127.0.0.1:{port}");
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap();
    assert!(
        (0..150).any(|_| {
            if client
                .get(format!("{base}/health"))
                .send()
                .is_ok_and(|r| r.status() == 200)
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
            false
        }),
        "server did not start on {base}"
    );
    // The server must have loaded the manifest at startup.
    fs::remove_dir_all(dir.join("registry")).unwrap();
    let post = |query: &str, source: &str| {
        client
            .post(format!("{base}/convert?width=36&height=12{query}"))
            .header("content-type", "application/zpl")
            .body(source.to_owned())
            .send()
            .unwrap()
    };
    let legacy = render_png(JOB.as_bytes(), size()).unwrap().bytes;
    let enabled = expected_png(JOB);
    for (query, expected) in [
        ("&zpl_fields=labelary", NUMBERED_PREVIEW),
        ("", NUMBERED),
        ("&zpl_fields=printer", NUMBERED),
    ] {
        let response = post(query, NUMBERED);
        assert_eq!(response.status(), 200);
        assert!(
            response.bytes().unwrap().as_ref()
                == render_png(expected.as_bytes(), size()).unwrap().bytes
        );
    }
    for query in [
        "&zpl_fields=guess",
        "&zpl_fields=",
        "&zpl_fields=labelary&zpl_fields=printer",
    ] {
        assert_eq!(post(query, NUMBERED).status(), 400, "{query}");
    }
    assert_ne!(enabled, legacy);
    for (query, expected) in [
        ("&text_mode=unicode", &enabled),
        ("", &legacy),
        ("&text_mode=printer&strict_glyphs=false", &legacy),
    ] {
        let response = post(query, JOB);
        assert_eq!(response.status(), 200, "{query}");
        assert_eq!(response.bytes().unwrap().as_ref(), expected, "{query}");
    }
    let custom_response = post(
        "&text_mode=unicode&locale=ja-JP&strict_glyphs=true",
        MIXED_SCRIPT,
    );
    assert_eq!(custom_response.status(), 200);
    assert!(custom_response.bytes().unwrap().as_ref() == custom);
    let family_png = |query: &str| {
        let response = post(query, CJK_FAMILY);
        assert_eq!(response.status(), 200, "{query}");
        response.bytes().unwrap()
    };
    let regional = family_png("&text_mode=unicode&locale=zh-CN");
    let default = family_png("&text_mode=unicode");
    assert_eq!(family_png(""), default);
    assert_eq!(family_png("&text_mode=printer"), default);
    assert_ne!(regional, default);
    assert_eq!(family_png("&text_mode=unicode&locale=ko"), default);
    // Auto uses manifest order, while an unrelated locale skips the ja entry.
    for query in ["&text_mode=unicode", "&text_mode=unicode&locale=ko"] {
        let response = post(query, MIXED_SCRIPT);
        assert_eq!(response.status(), 200);
        let bytes = response.bytes().unwrap();
        assert!(bytes.as_ref() != custom && bytes.as_ref() != expected_png(MIXED_SCRIPT));
    }
    let printer = post("&text_mode=printer", MIXED_SCRIPT);
    assert!(
        printer.bytes().unwrap().as_ref()
            == render_png(MIXED_SCRIPT.as_bytes(), size()).unwrap().bytes
    );
    for query in [
        "text_mode=",
        "text_mode=unknown",
        "text_mode=unicode&text_mode=printer",
        "locale=ja",
        "strict_glyphs=true",
        "text_mode=unicode&locale=ja_JP",
        "text_mode=unicode&locale=ja&locale=en",
        "text_mode=unicode&strict_glyphs=",
        "text_mode=unicode&strict_glyphs=1",
        "text_mode=unicode&strict_glyphs=TRUE",
        "text_mode=unicode&strict_glyphs=true&strict_glyphs=false",
    ] {
        assert_eq!(post(&format!("&{query}"), JOB).status(), 400, "{query}");
    }
    let missing = post("&text_mode=unicode&strict_glyphs=true", MISSING);
    assert_eq!(missing.status(), 400);
    assert!(missing.text().unwrap().contains("label 1"));
    assert_eq!(post("&text_mode=unicode", MISSING).status(), 200);
    #[cfg(feature = "vector")]
    {
        let response = post(
            "&text_mode=unicode&output=pdf&mode=vector&pages=all",
            &format!("{JOB}{SECOND}"),
        );
        assert_eq!(response.status(), 200);
        assert_pdf(&response.bytes().unwrap(), &format!("{JOB}{SECOND}"), 2);
    }
}

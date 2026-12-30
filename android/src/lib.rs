//! labelize compiled for Android, exposed through JNI.
//!
//! Mirrors the wasm surface (`wasm/src/lib.rs`): one raw `render` entry point
//! plus a version string, with everything else (String/ByteArray conveniences)
//! living on the Kotlin side in `lib/src/main/kotlin`. Error stage codes match
//! the wasm contract: `1:` = parse failure, `2:` = render failure.
//!
//! Each unmangled JNI symbol uniquely identifies a native method on
//! `com.goodboy008.labelize.Labelize`.

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};

use jni::objects::{JByteArray, JClass, JObjectArray, JString, JThrowable, JValue};
use jni::sys::{jboolean, jbyteArray, jdouble, jint, jstring};
use jni::JNIEnv;

/// `LabelizeException.STAGE_PARSE` — bad ZPL/EPL input (HTTP 400 analog).
const STAGE_PARSE: jint = 1;
/// `LabelizeException.STAGE_RENDER` — internal rendering failure (HTTP 500 analog).
const STAGE_RENDER: jint = 2;

fn render_payload(
    bytes: &[u8],
    width_mm: f64,
    height_mm: f64,
    dpmm: i32,
    antialias: bool,
    want_pdf: bool,
    is_epl: bool,
) -> Result<Vec<u8>, (jint, String)> {
    let language = if is_epl {
        labelize::Language::Epl
    } else {
        labelize::Language::Zpl
    };
    render_payload_lang(
        bytes, width_mm, height_mm, dpmm, antialias, want_pdf, language,
    )
}

fn render_payload_lang(
    bytes: &[u8],
    width_mm: f64,
    height_mm: f64,
    dpmm: i32,
    antialias: bool,
    want_pdf: bool,
    language: labelize::Language,
) -> Result<Vec<u8>, (jint, String)> {
    let labels = labelize::parse_labels_with_origin(
        language,
        bytes,
        dpmm,
        labelize::TextOptions::default(),
        labelize::EplOrigin::Legacy,
    )
    .map_err(|e| (STAGE_PARSE, e.to_string()))?;

    let label = labels
        .into_iter()
        .next()
        .ok_or_else(|| (STAGE_PARSE, "No labels found".to_string()))?;

    let options = labelize::DrawerOptions {
        label_width_mm: width_mm,
        label_height_mm: height_mm,
        dpmm,
        antialias,
        ..Default::default()
    };

    let renderer = labelize::Renderer::new();
    let mut png_buf = Cursor::new(Vec::new());
    renderer
        .draw_label_as_png(&label, &mut png_buf, options.clone())
        .map_err(|e| (STAGE_RENDER, e.to_string()))?;

    if want_pdf {
        let img = image::load_from_memory(png_buf.get_ref())
            .map_err(|e| (STAGE_RENDER, format!("image decode: {e}")))?
            .to_rgba8();
        let mut pdf_buf = Cursor::new(Vec::new());
        labelize::encode_pdf(&img, &options, &mut pdf_buf)
            .map_err(|e| (STAGE_RENDER, e.to_string()))?;
        Ok(pdf_buf.into_inner())
    } else {
        Ok(png_buf.into_inner())
    }
}

/// Throw `com.goodboy008.labelize.LabelizeException(stage, message)` on the
/// JVM. If raising it fails too (class missing, JVM shutting down), leave
/// whatever exception is pending — the caller must see *some* failure.
fn throw_labelize(env: &mut JNIEnv, stage: jint, message: &str) {
    let raise = |env: &mut JNIEnv| -> jni::errors::Result<()> {
        let class = env.find_class("com/goodboy008/labelize/LabelizeException")?;
        let msg = env.new_string(message)?;
        let exc = env.new_object(
            class,
            "(ILjava/lang/String;)V",
            &[JValue::Int(stage), JValue::Object(&msg)],
        )?;
        env.throw(JThrowable::from(exc))
    };
    let _ = raise(env);
}

/// Parse ZPL/EPL and render to PNG (or PDF when `pdf` is true).
///
/// Mapping for `Labelize.render(...)` in
/// `lib/src/main/kotlin/com/goodboy008/labelize/Labelize.kt`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_goodboy008_labelize_Labelize_render<'local>(
    mut env: JNIEnv<'local>,
    _this: JClass<'local>,
    src: JByteArray<'local>,
    width_mm: jdouble,
    height_mm: jdouble,
    dpmm: jint,
    antialias: jboolean,
    pdf: jboolean,
    epl: jboolean,
) -> jbyteArray {
    // A panic must never unwind across the JNI boundary; surface it as a
    // render-stage exception instead of aborting the app.
    let payload = catch_unwind(AssertUnwindSafe(|| {
        let bytes = match env.convert_byte_array(src) {
            Ok(b) => b,
            Err(e) => return Err((STAGE_RENDER, format!("jni: {e}"))),
        };
        render_payload(
            &bytes,
            width_mm,
            height_mm,
            dpmm,
            antialias != 0,
            pdf != 0,
            epl != 0,
        )
    }));

    let out = match payload {
        Ok(Ok(bytes)) => bytes,
        Ok(Err((stage, msg))) => {
            throw_labelize(&mut env, stage, &msg);
            return std::ptr::null_mut();
        }
        Err(_) => {
            throw_labelize(&mut env, STAGE_RENDER, "internal panic while rendering");
            return std::ptr::null_mut();
        }
    };

    // Errors as plain strings: every failure funnels into throw_labelize as a
    // render-stage exception, and no panic may cross the JNI boundary.
    let write = |env: &mut JNIEnv| -> Result<jbyteArray, String> {
        let len = jint::try_from(out.len())
            .map_err(|_| "rendered label exceeds 2 GiB (jsize::MAX)".to_string())?;
        let arr = env.new_byte_array(len).map_err(|e| format!("jni: {e}"))?;
        // JNI's byte arrays are signed; reinterpret without copying (u8 and
        // i8 have identical layout, so this is sound).
        let signed = unsafe { std::slice::from_raw_parts(out.as_ptr().cast::<i8>(), out.len()) };
        env.set_byte_array_region(&arr, 0, signed)
            .map_err(|e| format!("jni: {e}"))?;
        Ok(arr.into_raw())
    };
    match write(&mut env) {
        Ok(arr) => arr,
        Err(msg) => {
            throw_labelize(&mut env, STAGE_RENDER, &msg);
            std::ptr::null_mut()
        }
    }
}

/// Parse a named language (`"zpl"`, `"epl"`, `"tspl"`, `"cpcl"`, `"dpl"`) and render to PNG (or
/// PDF when `pdf` is true). Mapping for `Labelize.renderLang(...)` in
/// `lib/src/main/kotlin/com/goodboy008/labelize/Labelize.kt`. Unknown values
/// fall back to ZPL, matching the CLI's sniff fallback.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_goodboy008_labelize_Labelize_renderLang<'local>(
    mut env: JNIEnv<'local>,
    _this: JClass<'local>,
    src: JByteArray<'local>,
    width_mm: jdouble,
    height_mm: jdouble,
    dpmm: jint,
    antialias: jboolean,
    pdf: jboolean,
    lang: JString<'local>,
) -> jbyteArray {
    // A panic must never unwind across the JNI boundary; surface it as a
    // render-stage exception instead of aborting the app.
    let payload = catch_unwind(AssertUnwindSafe(|| {
        let lang_str: String = match env.get_string(&lang) {
            Ok(s) => s.into(),
            Err(e) => return Err((STAGE_RENDER, format!("jni: {e}"))),
        };
        let language = match lang_str.to_ascii_lowercase().as_str() {
            "epl" => labelize::Language::Epl,
            "tspl" => labelize::Language::Tspl,
            "cpcl" => labelize::Language::Cpcl,
            "dpl" => labelize::Language::Dpl,
            _ => labelize::Language::Zpl,
        };
        let bytes = match env.convert_byte_array(src) {
            Ok(b) => b,
            Err(e) => return Err((STAGE_RENDER, format!("jni: {e}"))),
        };
        render_payload_lang(
            &bytes,
            width_mm,
            height_mm,
            dpmm,
            antialias != 0,
            pdf != 0,
            language,
        )
    }));

    let out = match payload {
        Ok(Ok(bytes)) => bytes,
        Ok(Err((stage, msg))) => {
            throw_labelize(&mut env, stage, &msg);
            return std::ptr::null_mut();
        }
        Err(_) => {
            throw_labelize(&mut env, STAGE_RENDER, "internal panic while rendering");
            return std::ptr::null_mut();
        }
    };

    let write = |env: &mut JNIEnv| -> Result<jbyteArray, String> {
        let len = jint::try_from(out.len())
            .map_err(|_| "rendered label exceeds 2 GiB (jsize::MAX)".to_string())?;
        let arr = env.new_byte_array(len).map_err(|e| format!("jni: {e}"))?;
        // JNI's byte arrays are signed; reinterpret without copying (u8 and
        // i8 have identical layout, so this is sound).
        let signed = unsafe { std::slice::from_raw_parts(out.as_ptr().cast::<i8>(), out.len()) };
        env.set_byte_array_region(&arr, 0, signed)
            .map_err(|e| format!("jni: {e}"))?;
        Ok(arr.into_raw())
    };
    match write(&mut env) {
        Ok(arr) => arr,
        Err(msg) => {
            throw_labelize(&mut env, STAGE_RENDER, &msg);
            std::ptr::null_mut()
        }
    }
}

/// Shared-layout output with explicit backend, PNG scale and page selection.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_goodboy008_labelize_Labelize_renderOutput<'local>(
    env: JNIEnv<'local>,
    this: JClass<'local>,
    src: JByteArray<'local>,
    width_mm: jdouble,
    height_mm: jdouble,
    dpmm: jint,
    antialias: jboolean,
    pdf: jboolean,
    lang: JString<'local>,
    mode: JString<'local>,
    scale: jdouble,
    all_pages: jboolean,
) -> jbyteArray {
    Java_com_goodboy008_labelize_Labelize_renderTextNative(
        env,
        this,
        src,
        width_mm,
        height_mm,
        dpmm,
        antialias,
        pdf,
        lang,
        mode,
        scale,
        all_pages,
        JString::default(),
        JString::default(),
        0,
        JObjectArray::default(),
        JObjectArray::default(),
        JObjectArray::default(),
        JObjectArray::default(),
    )
}

fn jni_error(error: jni::errors::Error) -> (jint, String) {
    (STAGE_RENDER, format!("jni: {error}"))
}

fn text_error(error: labelize::LabelizeError) -> (jint, String) {
    (STAGE_PARSE, error.to_string())
}

// Arrays keep JNI independent of Kotlin field names and object lifetimes.
// The same checked builder is used at registration time and for each render.
fn registry(
    env: &mut JNIEnv,
    ids: &JObjectArray,
    bytes: &JObjectArray,
    locales: &JObjectArray,
    families: &JObjectArray,
) -> Result<labelize::FontRegistry, (jint, String)> {
    let count = env.get_array_length(ids).map_err(jni_error)?;
    if env.get_array_length(bytes).map_err(jni_error)? != count
        || env.get_array_length(locales).map_err(jni_error)? != count
        || env.get_array_length(families).map_err(jni_error)? != count
    {
        return Err((STAGE_PARSE, "font array length mismatch".into()));
    }
    let mut builder = labelize::FontRegistry::builder().with_embedded_fonts();
    for index in 0..count {
        let (id, data, tags, family) = env
            .with_local_frame(5, |env| -> jni::errors::Result<_> {
                let key = JString::from(env.get_object_array_element(ids, index)?);
                let id: String = env.get_string(&key)?.into();
                let font = JByteArray::from(env.get_object_array_element(bytes, index)?);
                let data = env.convert_byte_array(font)?;
                let names = JObjectArray::from(env.get_object_array_element(locales, index)?);
                let mut tags = Vec::new();
                for i in 0..env.get_array_length(&names)? {
                    let element = env.get_object_array_element(&names, i)?;
                    let tag = env.auto_local(JString::from(element));
                    tags.push(String::from(env.get_string(&tag)?));
                }
                let family = JString::from(env.get_object_array_element(families, index)?);
                let family = if family.is_null() {
                    None
                } else {
                    Some(String::from(env.get_string(&family)?))
                };
                Ok((id, data, tags, family))
            })
            .map_err(jni_error)?;
        let tags: Vec<_> = tags.iter().map(String::as_str).collect();
        builder = match family {
            Some(name) => {
                builder.register_family_bytes(name.parse().map_err(text_error)?, &id, data, &tags)
            }
            None => builder.register_bytes(&id, data, &tags),
        }
        .map_err(text_error)?;
    }
    builder.build().map_err(text_error)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_goodboy008_labelize_Labelize_validateFontsNative<'local>(
    mut env: JNIEnv<'local>,
    _this: JClass<'local>,
    ids: JObjectArray<'local>,
    bytes: JObjectArray<'local>,
    locales: JObjectArray<'local>,
    families: JObjectArray<'local>,
) {
    match catch_unwind(AssertUnwindSafe(|| {
        registry(&mut env, &ids, &bytes, &locales, &families)
    })) {
        Ok(Ok(_)) => {}
        Ok(Err((stage, message))) => throw_labelize(&mut env, stage, &message),
        Err(_) => throw_labelize(
            &mut env,
            STAGE_RENDER,
            "internal panic while registering fonts",
        ),
    }
}

// Keep the JNI signature used by existing Kotlin clients. The preview
// option is carried by a distinct native method so the old ABI stays valid.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_goodboy008_labelize_Labelize_renderTextNative<'local>(
    env: JNIEnv<'local>,
    this: JClass<'local>,
    src: JByteArray<'local>,
    width_mm: jdouble,
    height_mm: jdouble,
    dpmm: jint,
    antialias: jboolean,
    pdf: jboolean,
    lang: JString<'local>,
    mode: JString<'local>,
    scale: jdouble,
    all_pages: jboolean,
    text_mode: JString<'local>,
    locale: JString<'local>,
    strict_glyphs: jboolean,
    font_ids: JObjectArray<'local>,
    font_data: JObjectArray<'local>,
    font_locales: JObjectArray<'local>,
    font_families: JObjectArray<'local>,
) -> jbyteArray {
    Java_com_goodboy008_labelize_Labelize_renderFieldsNative(
        env,
        this,
        src,
        width_mm,
        height_mm,
        dpmm,
        antialias,
        pdf,
        lang,
        mode,
        scale,
        all_pages,
        text_mode,
        locale,
        strict_glyphs,
        font_ids,
        font_data,
        font_locales,
        font_families,
        JString::default(),
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_goodboy008_labelize_Labelize_renderFieldsNative<'local>(
    mut env: JNIEnv<'local>,
    _this: JClass<'local>,
    src: JByteArray<'local>,
    width_mm: jdouble,
    height_mm: jdouble,
    dpmm: jint,
    antialias: jboolean,
    pdf: jboolean,
    lang: JString<'local>,
    mode: JString<'local>,
    scale: jdouble,
    all_pages: jboolean,
    text_mode: JString<'local>,
    locale: JString<'local>,
    strict_glyphs: jboolean,
    font_ids: JObjectArray<'local>,
    font_data: JObjectArray<'local>,
    font_locales: JObjectArray<'local>,
    font_families: JObjectArray<'local>,
    zpl_fields: JString<'local>,
) -> jbyteArray {
    // A panic must never unwind across the JNI boundary; surface it as a
    // render-stage exception instead of aborting the app.
    let payload = catch_unwind(AssertUnwindSafe(|| {
        let lang_str: String = match env.get_string(&lang) {
            Ok(s) => s.into(),
            Err(e) => return Err((STAGE_RENDER, format!("jni: {e}"))),
        };
        let mode_str: String = env
            .get_string(&mode)
            .map_err(|e| (STAGE_RENDER, format!("jni: {e}")))?
            .into();
        let bytes = match env.convert_byte_array(src) {
            Ok(b) => b,
            Err(e) => return Err((STAGE_RENDER, format!("jni: {e}"))),
        };
        let fields = if zpl_fields.is_null() {
            labelize::ZplFieldMode::Printer
        } else {
            String::from(env.get_string(&zpl_fields).map_err(jni_error)?)
                .parse()
                .map_err(text_error)?
        };
        let text_mode = if text_mode.is_null() {
            "printer".to_owned()
        } else {
            String::from(env.get_string(&text_mode).map_err(jni_error)?)
        };
        let locale = if locale.is_null() {
            None
        } else {
            Some(String::from(env.get_string(&locale).map_err(jni_error)?))
        };
        let mut text =
            labelize::TextOptions::from_params(&text_mode, locale.as_deref(), strict_glyphs != 0)
                .map_err(text_error)?;
        if !font_ids.is_null() {
            let fonts = registry(
                &mut env,
                &font_ids,
                &font_data,
                &font_locales,
                &font_families,
            )?;
            if !text.is_unicode() && !fonts.has_family_defaults() {
                return Err((STAGE_PARSE, "fonts require Unicode mode".into()));
            }
            text = text.with_font_registry(fonts);
        }
        render_output_payload(
            &bytes,
            width_mm,
            height_mm,
            dpmm,
            antialias != 0,
            pdf != 0,
            &lang_str,
            &mode_str,
            scale,
            all_pages != 0,
            text,
            fields,
        )
    }));

    let out = match payload {
        Ok(Ok(bytes)) => bytes,
        Ok(Err((stage, msg))) => {
            throw_labelize(&mut env, stage, &msg);
            return std::ptr::null_mut();
        }
        Err(_) => {
            throw_labelize(&mut env, STAGE_RENDER, "internal panic while rendering");
            return std::ptr::null_mut();
        }
    };

    let write = |env: &mut JNIEnv| -> Result<jbyteArray, String> {
        let len = jint::try_from(out.len())
            .map_err(|_| "rendered label exceeds 2 GiB (jsize::MAX)".to_string())?;
        let arr = env.new_byte_array(len).map_err(|e| format!("jni: {e}"))?;
        // JNI's byte arrays are signed; reinterpret without copying (u8 and
        // i8 have identical layout, so this is sound).
        let signed = unsafe { std::slice::from_raw_parts(out.as_ptr().cast::<i8>(), out.len()) };
        env.set_byte_array_region(&arr, 0, signed)
            .map_err(|e| format!("jni: {e}"))?;
        Ok(arr.into_raw())
    };
    match write(&mut env) {
        Ok(arr) => arr,
        Err(msg) => {
            throw_labelize(&mut env, STAGE_RENDER, &msg);
            std::ptr::null_mut()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_output_payload(
    bytes: &[u8],
    width_mm: f64,
    height_mm: f64,
    dpmm: i32,
    antialias: bool,
    pdf: bool,
    lang: &str,
    mode: &str,
    scale: f64,
    all_pages: bool,
    text_options: labelize::TextOptions,
    fields: labelize::ZplFieldMode,
) -> Result<Vec<u8>, (jint, String)> {
    let language = if lang.is_empty() {
        None
    } else {
        Some(
            labelize::Language::from_name(lang)
                .ok_or_else(|| (STAGE_PARSE, "unknown label language".into()))?,
        )
    };
    let options = labelize::RenderOptions {
        language,
        width_mm: (width_mm != 0.0).then_some(width_mm),
        height_mm: (height_mm != 0.0).then_some(height_mm),
        dpmm,
        antialias,
    };
    let output = labelize::OutputOptions {
        mode: mode.parse().map_err(|e| (STAGE_PARSE, format!("{e}")))?,
        scale,
        all_pages,
    };
    let input = labelize::InputOptions::new(Default::default(), fields);
    let rendered = if pdf {
        input.render_pdf(bytes, options, output, text_options)
    } else {
        input.render_png(bytes, options, output, text_options)
    };
    rendered.map(|out| out.bytes).map_err(|e| match e {
        labelize::LabelizeError::Parse(msg) => (STAGE_PARSE, msg),
        e => (STAGE_RENDER, e.to_string()),
    })
}

/// Engine version, for support diagnostics. Maps to `Labelize.version()`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_goodboy008_labelize_Labelize_version<'local>(
    env: JNIEnv<'local>,
    _this: JClass<'local>,
) -> jstring {
    let version = format!(
        "labelize-android {} (labelize {})",
        env!("CARGO_PKG_VERSION"),
        labelize::VERSION
    );
    match env.new_string(version) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_ZPL: &str = "^XA^FO50,50^A0N,40,40^FDHELLO WORLD^FS^XZ";
    const SAMPLE_EPL: &str = include_str!("../../testdata/labels/dpduk.epl");
    const SAMPLE_TSPL: &str = include_str!("../../testdata/unit/tspl_real_probe_text.tspl");
    const PNG_MAGIC: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

    fn png(bytes: &[u8]) -> bool {
        bytes.len() >= 8 && bytes[..8] == PNG_MAGIC
    }

    #[test]
    fn renders_zpl_to_png() {
        let out = render_payload(SAMPLE_ZPL.as_bytes(), 102.0, 152.0, 8, false, false, false)
            .expect("render ok");
        assert!(png(&out), "expected PNG magic");
    }

    #[test]
    fn renders_epl_to_png() {
        let out = render_payload(SAMPLE_EPL.as_bytes(), 102.0, 152.0, 8, false, false, true)
            .expect("render ok");
        assert!(png(&out), "expected PNG magic");
    }

    #[test]
    fn every_android_entry_keeps_the_file_origin_on_wider_paper() {
        let job = b"N\nq384\nQ256,24\nLO10,10,80,24\nP1\n";
        for png in [
            render_payload(job, 60.0, 40.0, 8, false, false, true),
            render_payload_lang(job, 60.0, 40.0, 8, false, false, labelize::Language::Epl),
            render_output_payload(
                job,
                60.0,
                40.0,
                8,
                false,
                false,
                "epl",
                "raster",
                1.0,
                false,
                Default::default(),
                Default::default(),
            ),
        ] {
            let image = image::load_from_memory(&png.unwrap()).unwrap().to_luma8();
            assert_eq!(image.dimensions(), (480, 320));
            assert_eq!(
                image
                    .enumerate_pixels()
                    .find(|(_, _, p)| p[0] < 128)
                    .map(|(x, y, _)| (x, y)),
                Some((10, 10))
            );
        }
    }

    #[test]
    fn renders_tspl_to_png() {
        let out = render_payload_lang(
            SAMPLE_TSPL.as_bytes(),
            100.0,
            150.0,
            8,
            false,
            false,
            labelize::Language::Tspl,
        )
        .expect("render ok");
        assert!(png(&out), "expected PNG magic");
    }

    #[test]
    fn unicode_mode_is_opt_in() {
        let src = "^XA^CI28^FO10,10^A0N,32,32^FD中文^FS^XZ".as_bytes();
        for mode in ["unicode", "printer"] {
            let png = render_output_payload(
                src,
                20.0,
                10.0,
                8,
                false,
                false,
                "zpl",
                "raster",
                1.0,
                false,
                labelize::TextOptions::from_params(mode, None, false).unwrap(),
                Default::default(),
            )
            .unwrap();
            let image = image::load_from_memory(&png).unwrap().to_luma8();
            assert_eq!(image.iter().any(|&p| p < 128), mode == "unicode");
        }
    }

    #[test]
    fn renders_to_pdf() {
        let out = render_payload(SAMPLE_ZPL.as_bytes(), 102.0, 152.0, 8, false, true, false)
            .expect("render ok");
        assert!(out.starts_with(b"%PDF"), "expected PDF header");
    }

    #[test]
    fn parse_error_is_stage_1() {
        let err = render_payload(b"this is not a label", 102.0, 152.0, 8, false, false, false)
            .expect_err("garbage input must fail");
        assert_eq!(err.0, STAGE_PARSE);
    }

    #[test]
    fn empty_input_yields_no_labels_error() {
        let err = render_payload(b"", 102.0, 152.0, 8, false, false, false)
            .expect_err("empty input must fail");
        assert_eq!(err.1, "No labels found".to_string());
    }
}

//! JS text options and instance-local font ownership. No registry is shared
//! between calls unless the caller explicitly passes the same instance.
use js_sys::{Array, Reflect, Uint8Array};
use wasm_bindgen::{convert::TryFromJsValue, prelude::*};

#[wasm_bindgen(typescript_custom_section)]
const TEXT_OPTIONS: &str = r#"
export interface TextOptions {
    textMode?: "printer" | "unicode";
    locale?: string;
    strictGlyphs?: boolean;
    fonts?: FontRegistry;
}
"#;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "TextOptions")]
    pub type JsTextOptions;
    #[wasm_bindgen(typescript_type = "readonly string[]")]
    pub type LocaleList;
}

fn invalid(error: labelize::LabelizeError) -> String {
    format!("1:{error}")
}

/// A private ordered set of fonts, in addition to the built-in faces.
/// Release this instance with `free()` when it is no longer needed.
#[wasm_bindgen]
pub struct FontRegistry {
    builder: labelize::FontRegistryBuilder,
}

// Passing a wasm-bindgen class by value consumes its JS handle. Return a
// separate typed snapshot so the caller can continue using the registry.
#[wasm_bindgen(skip_typescript)]
pub struct FontSnapshot(labelize::FontRegistry);

#[wasm_bindgen]
impl FontRegistry {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            builder: labelize::FontRegistry::builder().with_embedded_fonts(),
        }
    }

    /// Validate and copy one font. Registration order is preserved.
    #[wasm_bindgen(js_name = registerBytes)]
    pub fn register_bytes(
        &mut self,
        id: &str,
        bytes: &Uint8Array,
        locales: &LocaleList,
    ) -> Result<(), String> {
        if !bytes.is_instance_of::<Uint8Array>() {
            return Err("1:font bytes must be a Uint8Array".into());
        }
        if bytes.length() > 16 * 1024 * 1024 {
            return Err(format!("1:font {id} exceeds 16 MiB"));
        }
        let locales = Vec::<String>::try_from_js_value_ref(locales.as_ref())
            .ok_or("1:locales must be an array of strings")?;
        let tags: Vec<_> = locales.iter().map(String::as_str).collect();
        self.builder = self
            .builder
            .clone()
            .register_bytes(id, bytes.to_vec(), &tags)
            .map_err(invalid)?;
        Ok(())
    }

    #[wasm_bindgen(getter, js_name = __fontSnapshot, skip_typescript)]
    pub fn snapshot(&self) -> Result<FontSnapshot, String> {
        self.builder
            .clone()
            .build()
            .map(FontSnapshot)
            .map_err(invalid)
    }
}

impl Default for FontRegistry {
    fn default() -> Self {
        Self::new()
    }
}

fn property(value: &JsValue, key: &str) -> Result<JsValue, String> {
    Reflect::get(value, &JsValue::from_str(key)).map_err(|_| format!("1:invalid {key}"))
}

pub fn options(value: &JsTextOptions) -> Result<labelize::TextOptions, String> {
    if !value.is_object() || Array::is_array(value) {
        return Err("1:text options must be an object".into());
    }
    let mode = Option::<String>::try_from_js_value(property(value, "textMode")?)
        .map_err(|_| "1:textMode must be a string")?;
    let locale = Option::<String>::try_from_js_value(property(value, "locale")?)
        .map_err(|_| "1:locale must be a string")?;
    let strict = Option::<bool>::try_from_js_value(property(value, "strictGlyphs")?)
        .map_err(|_| "1:strictGlyphs must be a boolean")?;
    let mut options = labelize::TextOptions::from_params(
        mode.as_deref().unwrap_or("printer"),
        locale.as_deref(),
        strict.unwrap_or(false),
    )
    .map_err(invalid)?;
    let fonts = property(value, "fonts")?;
    if !fonts.is_undefined() {
        if !options.is_unicode() {
            return Err("1:fonts require Unicode mode".into());
        }
        let snapshot =
            property(&fonts, "__fontSnapshot").map_err(|_| "1:invalid or released FontRegistry")?;
        let registry = FontSnapshot::try_from_js_value(snapshot)
            .map_err(|_| "1:fonts must be a FontRegistry")?;
        options = options.with_font_registry(registry.0);
    }
    Ok(options)
}

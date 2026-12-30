# labelize-android

Android support for labelize: parse ZPL/EPL/TSPL/CPCL/DPL and render labels to PNG/PDF
inside any Android app. This directory contains two things:

| Piece | What it is |
|-------|------------|
| `Cargo.toml` + `src/` | `labelize-android` — a JNI binding crate that mirrors the wasm surface (`wasm/src/lib.rs`) |
| `lib/` | A Gradle Android library module that packages the Kotlin API (`com.goodboy008.labelize`) plus the compiled `.so` files into a single AAR |
| `demo/` | A minimal demo app used for end-to-end verification on an emulator |

Output is bit-identical to the desktop/CLI builds — the same Rust engine runs
on the phone.

## Quick start (consume)

Grab `labelize-android-aar.zip` from the
[latest GitHub release](https://github.com/GOODBOY008/labelize/releases), unzip
into your app module, then:

```kotlin
// app/build.gradle.kts
repositories {
    flatDir { dirs("libs") }
}
dependencies {
    implementation(name = "labelize-android-release", ext = "aar")
}
```

```kotlin
val png = Labelize.renderZplToPng(zpl.toByteArray(), widthMm = 102.0, heightMm = 152.0)
val blackAndWhite = Labelize.renderZplToPng(zpl.toByteArray(), antialias = false)
```

All five language-specific PNG helpers and `renderScaledPng` smooth text,
curves and diagonal edges by default. Barcode bars and QR modules remain
black and white. Use `antialias = false` for black and white throughout.
The raw JNI entry points and `renderOutputWithTextOptions` take the flag
explicitly. PDF defaults are unchanged.

See the root README's *Use from Android* section for the full API.

### Unicode text and custom fonts

`renderOutputWithTextOptions` accepts the same arguments as `renderOutput`
plus a final `TextOptions` object. Existing methods retain printer mode.
For a local comparison with Labelary, use the overload with
`zplFields = "labelary"` after `textOptions`. This can omit a barcode when
its value precedes the recall. Omit the parameter or pass `"printer"` to
use the last supplied value for the whole label.

Use `TextOptions(textMode = "unicode")` for built-in font fallback in any
of the five printer languages. To add an app asset, pass its bytes to
an instance of `FontRegistry`.

```kotlin
import com.goodboy008.labelize.FontRegistry
import com.goodboy008.labelize.Labelize
import com.goodboy008.labelize.TextOptions

val fonts = FontRegistry().registerBytes(
    "shop", context.assets.open("shop.ttf").use { it.readBytes() }, listOf("ja", "zh-Hant"),
)
val png = Labelize.renderOutputWithTextOptions(
    src = "^XA^CI28^FO20,20^A0N,32,32^FD東京 A123^FS^XZ".toByteArray(),
    widthMm = 40.0, heightMm = 20.0, dpmm = 8,
    antialias = true, pdf = false, lang = "zpl", mode = "raster",
    scale = 1.0, allPages = false,
    textOptions = TextOptions(textMode = "unicode", locale = "ja", strictGlyphs = true, fonts = fonts),
)
```

Registration copies and validates a single TTF or OpenType face of up to
16 MiB. Use a unique ID and BCP 47 locale tags. Omit the list for a
general fallback. Fonts of equal priority are tried in registration order.
The registry is local to your app instance. Each render reads a snapshot.

For ZPL, `registerFamilyBytes` scopes a face to the
Labelary designator `N` (`"sans"`), `J` (`"cjk"`) or `L` (`"arabic"`).
In default Printer mode, `^CI28` decodes UTF-8 and an explicit `^AJN`
selects the untagged CJK face. With no pack, the embedded bitmap subset
covers common Chinese characters. If you supply a registry in Printer mode,
include at least one untagged family default. Tagged entries and general
fallback fonts are ignored. Use Unicode mode to select a regional variant.

The optional
[regional Noto pack](https://github.com/GOODBOY008/labelize/blob/main/docs/LANGUAGES.md#labelary-international-fonts)
is available separately. Keep its license notices when distributing fonts.

For a Japanese default and a Simplified Chinese override, copy both fonts
to your app's assets and use the imports from the previous example.

```kotlin
fun font(name: String) = context.assets.open(name).use { it.readBytes() }
val regional = FontRegistry()
    .registerFamilyBytes("cjk", "jp", font("NotoSansCJKjp-Regular.otf"))
    .registerFamilyBytes("cjk", "sc", font("NotoSansCJKsc-Regular.otf"), listOf("zh-CN", "zh-Hans"))
val chinese = Labelize.renderOutputWithTextOptions(
    src = "^XA\n^CI28\n^FO20,20^AJN,36,36\n^FD商品：保温杯^FS\n^XZ".toByteArray(),
    widthMm = 60.0, heightMm = 25.0, dpmm = 8,
    antialias = true, pdf = false, lang = "zpl", mode = "raster",
    scale = 1.0, allPages = false,
    textOptions = TextOptions(fonts = regional),
)
```

To use the SC face, pass
`TextOptions(textMode = "unicode", locale = "zh-CN", fonts = regional)`.
Set `strictGlyphs = true` to raise a parse-stage `LabelizeException` for
missing glyphs. Locale and strict checks require Unicode mode.

## Build from source

Requirements:

- Rust toolchain with the Android std libraries:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi \
      i686-linux-android x86_64-linux-android
  ```
- Android SDK + NDK r25+ (`$ANDROID_HOME/ndk/...`), JDK 17.

Then:

```bash
cd android
./build.sh                        # cross-compiles .so for all 4 ABIs into lib/src/main/jniLibs/
./gradlew :lib:assembleRelease    # → lib/build/outputs/aar/lib-release.aar
```

`./gradlew :demo:installDebug` installs the demo app, which renders a sample
ZPL label on device and saves `render.png` / `render.pdf` to the app's private
files directory — handy for `adb pull` byte-comparison against a desktop render.

## API surface

Kotlin (`com.goodboy008.labelize.Labelize`):

- `render(src, widthMm, heightMm, dpmm, antialias, pdf, epl): ByteArray` — raw (ZPL/EPL)
  entry point, same parameter order as the JS `lz_render` in
  `@goodboy008/labelize-wasm`
- `renderLang(src, widthMm, heightMm, dpmm, antialias, pdf, lang): ByteArray` — raw, language-explicit (`"zpl"` / `"epl"` / `"tspl"`, unknown falls back to ZPL)
- `renderZplToPng` / `renderEplToPng` / `renderTsplToPng` / `renderZplToPdf` / `renderEplToPdf` / `renderTsplToPdf` —
  conveniences with sensible 4×6" @ 8 dpmm defaults
- `version(): String` — engine/binding version for support diagnostics

Failures throw `LabelizeException(stage, message)` where `stage` is
`STAGE_PARSE` (bad label data, the HTTP-400 analog) or `STAGE_RENDER`
(engine error, the HTTP-500 analog) — the same `1:`/`2:` codes the wasm
binding uses.

## Notes

- The host JVM [JNI smoke check](../e2e/android/README.md) verifies the
  Kotlin/native boundary, vector output and exception stages.
- The AAR version tracks the engine version in the root `Cargo.toml`
  (`lib/build.gradle.kts`); the Rust binding crate itself stays `0.1.0`,
  like `wasm/`.
- `lib/src/main/jniLibs/` and `target/` are build outputs (gitignored) — CI
  rebuilds them on every run and attaches `labelize-android-aar.zip` to
  releases.

<p align="center"><img src="https://raw.githubusercontent.com/GOODBOY008/labelize/main/docs/logo-icon.svg" width="120" alt="Labelize logo" /></p>

# @goodboy008/labelize-wasm

The [Labelize](https://github.com/GOODBOY008/labelize) ZPL/EPL/TSPL/CPCL/DPL label engine compiled to WebAssembly.
Parse and render ZPL, EPL, TSPL/TSC, CPCL or DPL label data to PNG (or PDF) entirely in the browser, Node.js, or your
bundler — no server needed.

## Usage

The WebAssembly render functions require an explicit `antialias` flag.
Pass `true` to match the default PNG preview in Labelize, with grayscale
edges on text, curves and diagonals. Use `false` for pure black and white.
Barcode bars and QR modules stay black and white in either mode.

### Bundlers (webpack 5, Vite with `vite-plugin-wasm`)

```js
import { lz_render } from "@goodboy008/labelize-wasm";

const zpl = new TextEncoder().encode("^XA^FO50,50^A0N,40,40^FDHELLO WORLD^FS^XZ");
const png = lz_render(zpl, 102.0, 152.0, 8, true, false, false);
// png is a Uint8Array — pass it to an <img> via URL.createObjectURL
```

The package is the standard wasm-bindgen bundler output: `labelize_wasm.js` initializes
the engine at module top level and exports the rendering functions directly.

### Node.js (≥ 20)

```js
import { lz_render } from "@goodboy008/labelize-wasm/init";

const zpl = Buffer.from("^XA^FO50,50^A0N,40,40^FDHELLO WORLD^FS^XZ", "ascii");
const png = lz_render(zpl, 102.0, 152.0, 8, true, false, false);
```

The `/init` subpath instantiates the engine from the packaged `.wasm` directly,
without bundler support or Node flags.

### Unicode text and custom fonts

Use `lz_render_output_with_text_options` for any of the five printer languages.
Its first ten arguments match `lz_render_output`. The last argument is a
`TextOptions` object for this job. Existing calls retain printer mode.
Pass `{ textMode: "unicode" }` to use the built-in fallback fonts.

For a local preview of Labelary's numbered ZPL fields, pass
`{ zplFields: "labelary" }` in the same options object. The default
`"printer"` keeps the last supplied value across the format. In preview mode
an assignment before a recall can leave the barcode empty. Check the data
before printing. Neither mode sends the job to a remote service.

```js
import { readFileSync } from "node:fs";
import { FontRegistry, lz_render_output_with_text_options } from "@goodboy008/labelize-wasm/init";

const fonts = new FontRegistry();
try {
  fonts.registerBytes("shop", readFileSync("shop.ttf"), ["ja", "zh-Hant"]);
  const src = new TextEncoder().encode("^XA^CI28^FO20,20^A0N,32,32^FD東京 A123^FS^XZ");
  const png = lz_render_output_with_text_options(
    src, 40, 20, 8, true, false, "zpl", "raster", 1, false,
    { textMode: "unicode", locale: "ja", strictGlyphs: true, fonts },
  );
} finally {
  fonts.free();
}
```

In a browser, import the same exports from `@goodboy008/labelize-wasm`
and pass a `Uint8Array` for each font. Registration validates and copies
a single TTF or OpenType face of up to 16 MiB. Use a unique ID and
BCP 47 locale tags, or an empty array for a general fallback. Fonts of
equal priority are tried in registration order. Each registry belongs to
its caller and can be reused across renders.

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

With the imports from the previous example and the optional pack under
`output/noto/`, use the JP font by default and the SC font for `zh-CN`.

```js
const regional = new FontRegistry();
try {
  regional.registerFamilyBytes("cjk", "jp", readFileSync("output/noto/NotoSansCJKjp-Regular.otf"), []);
  regional.registerFamilyBytes("cjk", "sc", readFileSync("output/noto/NotoSansCJKsc-Regular.otf"), ["zh-CN", "zh-Hans"]);
  const src = new TextEncoder().encode("^XA\n^CI28\n^FO20,20^AJN,36,36\n^FD商品：保温杯^FS\n^XZ");
  const png = lz_render_output_with_text_options(
    src, 60, 25, 8, true, false, "zpl", "raster", 1, false,
    { fonts: regional },
  );
} finally {
  regional.free();
}
```

To use the SC face, pass
`{ textMode: "unicode", locale: "zh-CN", fonts: regional }`.
Set `strictGlyphs: true` to throw a `1:` error for missing glyphs. Locale
and strict checks require Unicode mode. The printer job bytes stay intact.

### Fill a printer template

Pass a Studio export and one record of string values to `lz_template_fill`.
The returned bytes can be sent to a printer or passed to `lz_render_lang` for
a preview. Base64 preserves binary artwork in the template.

```js
import { readFileSync, writeFileSync } from "node:fs";
import { lz_template_fill } from "@goodboy008/labelize-wasm/init";

const request = {
  language: "zpl",
  template_base64: readFileSync("shipping.tpl.zpl").toString("base64"),
  values: { order_no: "000123", product: "Thermal labels" },
};
const job = lz_template_fill(new TextEncoder().encode(JSON.stringify(request)));
writeFileSync("order.zpl", job);
```

### API

`lz_render(src, width_mm, height_mm, dpmm, antialias, want_pdf, is_epl) -> Uint8Array`

| param | meaning |
|---|---|
| `src` | raw label bytes (ZPL, or EPL when `is_epl = true`) |
| `width_mm` / `height_mm` | label canvas size in millimetres (defaults: 102 × 152) |
| `dpmm` | dots per millimetre (default 8) |
| `antialias` | `true` for grayscale previews or `false` for black and white |
| `want_pdf` | return a PDF instead of PNG |
| `is_epl` | parse input as EPL instead of ZPL |

`lz_render_lang(src, width_mm, height_mm, dpmm, antialias, want_pdf, lang) -> Uint8Array` is the
language-explicit variant: `lang` is `"zpl"`, `"epl"`, `"tspl"`, `"cpcl"`, or `"dpl"` (TSPL/TSC and CPCL labels; the label's own
`SIZE` in TSPL does not override the `width_mm`/`height_mm` you pass — size the canvas like any other
input). Unknown `lang` values fall back to ZPL.

```js
import { lz_render_lang } from "@goodboy008/labelize-wasm/init";

const tspl = Buffer.from('SIZE 101.6 mm,152.4 mm\nCLS\nTEXT 40,40,"4",0,1,1,"HELLO WORLD"\nPRINT 1', "ascii");
const png = lz_render_lang(tspl, 101.6, 152.4, 8, true, false, "tspl");
```

Errors throw a string prefixed with the failure stage: `1:` parse error, `2:` rendering error.

`lz_validate(src, dpmm, lang) -> string` syntax-checks without rendering and never throws —
the JSON report carries the outcome, so SDK callers get the exact parser error instead of a bare
thrown string:

```js
import { lz_validate } from "@goodboy008/labelize-wasm/init";

const report = JSON.parse(lz_validate(src, 8, "")); // "" = auto-detect the language
// { language: "zpl", ok: true,  labels: 1 }
// { language: "epl", ok: false, labels: 0, error: "Parse error: EPL X command requires 5 parameters, got 2" }

if (!report.ok) console.error(`[${report.language}] ${report.error}`);
```

`lz_format(src, lang) -> Uint8Array` pretty-prints the source: one command per line, `^XA`
blocks indented, CRLF normalized. Binary payloads (`^FD` data, `GW`/`BITMAP` graphics) pass
through byte-for-byte, so formatted source renders pixel-identically:

```js
import { lz_format } from "@goodboy008/labelize-wasm/init";

const pretty = new TextDecoder().decode(lz_format(src, "")); // "" = auto-detect
```

`lz_encode(src, dpmm, threshold, lang) -> Uint8Array` converts an encoded image
(PNG/JPEG/GIF/BMP) to printer code. `lang` must be `"zpl"` or `"tspl"` (case-insensitive);
unsupported targets, invalid images and invalid options throw a `1:` input error.
One image pixel becomes one printer dot. Threshold defaults are supplied by the caller:
128 makes composited luminance below 128 print black; transparent pixels print white.
Encoded inputs honor EXIF orientation. Images are limited to 16 Mi pixels, 32000
dots per dimension and 128 MiB of decoded data.

```js
import { readFileSync, writeFileSync } from "node:fs";
import { lz_encode } from "@goodboy008/labelize-wasm/init";

const source = readFileSync("logo.png");
writeFileSync("logo.zpl", lz_encode(source, 8, 128, "zpl"));
writeFileSync("logo.tspl", lz_encode(source, 8, 128, "tspl")); // binary BITMAP payload
```

Generated ZPL uses multiple graphic fields when needed to stay within Zebra's
99999-byte field limit. For a matching ZPL preview, set the canvas to the image
width/height divided by `dpmm` in millimetres. TSPL declares that size itself.

`lz_playground_html() -> string` returns the Labelize playground page (identical to the
HTTP server's `/`).

## Release assets

GitHub releases also attach `labelize-wasm-wasm32.zip` with the raw glue + `.wasm` files,
for direct use without npm. See `wasm/build.sh` to rebuild the engine:

```bash
cd wasm && ./build.sh   # requires Rust wasm32 target + wasm-bindgen-cli
```

## License

MIT AND BSD-3-Clause

<div align="center">

<img src="docs/logo-icon.svg" alt="Labelize logo" width="140"/>

# Labelize

**Open-source ZPL viewer for Zebra printers and TSPL viewer for TSC printers**

Preview ZPL, EPL, TSPL, CPCL and DPL labels online or offline. Export PNG or PDF without a printer.

[![CI](https://img.shields.io/github/actions/workflow/status/GOODBOY008/labelize/ci.yml?branch=main&label=CI)](https://github.com/GOODBOY008/labelize/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/labelize)](https://crates.io/crates/labelize)
[![npm](https://img.shields.io/npm/v/@goodboy008/labelize-wasm)](https://www.npmjs.com/package/@goodboy008/labelize-wasm)
[![Docker](https://img.shields.io/github/actions/workflow/status/GOODBOY008/labelize/docker.yml?branch=main&label=docker)](https://github.com/GOODBOY008/labelize/actions/workflows/docker.yml)
[![License](https://img.shields.io/github/license/GOODBOY008/labelize)](LICENSE)

[Project website](https://labelize.764629910.workers.dev/) · [Playground](https://labelize.764629910.workers.dev/playground/) · [📚 Documentation](https://labelize.764629910.workers.dev/docs/getting-started/) · [Rust API](https://docs.rs/labelize) · [API console](https://labelize.764629910.workers.dev/playground/#api) · [💬 Discussions](https://github.com/GOODBOY008/labelize/discussions) · [📜 Changelog](CHANGELOG.md) · [🚀 Releases](https://github.com/GOODBOY008/labelize/releases)

<a href="https://github.com/user-attachments/assets/83a32a73-93c4-46ae-bc45-4c51d89c30ed"><img src="docs/labelize-developer.webp" alt="Watch Labelize turn two orders into ZPL labels, PNG previews and a PDF with the CLI, HTTP API, Rust SDK and WebAssembly" width="860"/></a>

**[Watch the developer guide (2:56)](https://github.com/user-attachments/assets/83a32a73-93c4-46ae-bc45-4c51d89c30ed)** · [Run the examples and get subtitles](examples/developer-guide)

[Watch the Labelize and Labelize Studio workflow on YouTube (3:54)](https://youtu.be/a2DTFgKw-fw) · [Try the Studio sample orders](https://github.com/GOODBOY008/labelize-studio/tree/main/examples/parcel)

</div>

---

To convert ZPL to PNG or PDF, paste your printer code into the [free Playground](https://labelize.764629910.workers.dev/playground/). Match your printer’s label size and resolution to check text, barcodes and layout before printing.

For offline use, [install the CLI](#-quick-start) or embed the Rust engine with the [Rust SDK](docs/tutorials/rust-library.md), [WebAssembly](wasm/npm/README.md) or [Android library](android/README.md). You can also self-host the [HTTP API](docs/API.md) and try requests in the [API console](https://labelize.764629910.workers.dev/playground/#api).

## Which printer language should I choose?

| Printer family | Label language | What to look for in the print job |
| --- | --- | --- |
| Zebra | [ZPL](docs/LANGUAGES.md#zpl) (Zebra Programming Language) | A label starts with `^XA` and ends with `^XZ`. |
| Zebra mobile | [CPCL](docs/LANGUAGES.md#cpcl) | A session starts with a `!` header and typically ends with `PRINT`. |
| Eltron and Zebra printers with EPL support | [EPL](docs/LANGUAGES.md#epl) (Eltron Programming Language) | Commands such as `N`, `A` and `P1` appear on separate lines. |
| TSC | [TSPL](docs/LANGUAGES.md#tspl--tsc) | Look for `SIZE`, `CLS` and `PRINT`. |
| Datamax-O'Neil | [DPL](docs/LANGUAGES.md#dpl) | A label format begins with an STX byte followed by `L`. |

Choose the format your application sends. Supported commands vary by printer model and firmware. Check the [language examples](docs/LANGUAGES.md) for the subset Labelize renders and verify the result on your target printer.

## Labelize Studio

Labelize Studio (formerly Labelize Printer) is the standalone Rust + GPUI desktop app for Windows, macOS, and Linux. Design labels, open ZPL/EPL/TSPL/CPCL/DPL files in a multi-tab workspace, preview pages, and export PDF or PNG. It uses Labelize for printer-language parsing and rendering, and also provides the **Labelize Printer** virtual print queue; macOS/Linux system raster pages go directly to file output. [Studio project](https://github.com/GOODBOY008/labelize-studio) · [Installers and validation](https://github.com/GOODBOY008/labelize-studio/releases) · [Upgrade from Printer](https://github.com/GOODBOY008/labelize-studio/blob/main/MIGRATION.md)

To print from your application, export a template from Studio and fill each
order with the Labelize CLI, HTTP API or SDK. Send the returned bytes to the
printer and use the same job for its preview. [Template integration guide](docs/PRINT_TEMPLATES.md)

## ✨ Why Labelize?

Previewing thermal labels today usually means one of three compromises: send your label data to the [Labelary](http://labelary.com/) web API (third-party service, data-privacy concerns, ~400 ms per render), pay for a commercial SDK (often hundreds of dollars), or keep a physical printer around just to see what would print. Labelize is the self-hosted alternative:

|  | **Labelize** | Labelary (web) | Zebra Printer |
|---|---|---|---|
| Offline / self-hosted | ✅ | ❌ | ✅ |
| No hardware needed | ✅ | ✅ | ❌ |
| Open source | ✅ | ❌ | ❌ |
| EPL + TSPL + CPCL + DPL support | ✅ | ❌ | ✅ (EPL) |
| PDF output | ✅ | ❌ | ❌ |
| Embeddable library | ✅ | ❌ | ❌ |
| REST API | ✅ | ✅ | ❌ |
| Cost | Free | Free / paid tiers | Hardware cost |

**Features at a glance**

- 🖨️ **38+ ZPL commands** — text & fonts, 12 barcode symbologies (Code 128, EAN-13/8, UPC-A/E, Code 39, Interleaved 2-of-5, PDF417, Aztec, DataMatrix, QR, MaxiCode), boxes/circles/diagonals/ellipses, graphic fields, stored formats (`^DF`/`^XF`), label rotation & inversion
- 🏷️ **EPL2 support** — text, the full 1D/2D barcode command set (`B`/`b`), lines, diagonals, boxes, binary graphics (`GW`)
- 📱 **CPCL support** — Zebra mobile-printer sessions (`! 0 203 203 …`): resident fonts 0-7, `SETMAG`, justification, Code 128/39/EAN/UPC/I2of5, QR/Data Matrix/PDF-417/MaxiCode/Aztec, `BOX`/`LINE`/`INVERSE-LINE`, counted `EG`/`CG` graphics
- 🏭 **DPL support** — Datamax-O'Neil formats (`<STX>L … E`): bitmap fonts 0-8 + smooth font 9, bottom-left home coordinates, Code 128/39/UCC/EAN/UPC/I2of5, QR/PDF-417/DataMatrix/MaxiCode/Aztec, `X` line/box records and `Y` image recalls
- 🖼️ **PNG & PDF output** — PNG previews smooth text and curves by default. Barcodes stay black and white. Use `--no-antialias` for monochrome PNG. Opt-in [vector PDF and scalable PNG](docs/VECTOR_OUTPUT.md) share one layout and preserve searchable text
- **Dynamic printer templates** — fill Studio exports for ZPL, EPL2, TSPL/TSC, CPCL and DPL with per-label data. Download a native printer job and render the same bytes to PNG or PDF. [Template guide](docs/PRINT_TEMPLATES.md)
- 🔄 **Reverse rendering (image → code)** — turn any raster (PNG/JPEG/GIF/BMP) into ZPL `^GFA` or TSPL `BITMAP` printer code; pixel-faithful, round-trip tested
- **[ZPL font 0](docs/LANGUAGES.md#zpl-font-0)** uses calibrated Roboto Flex for ASCII letters and digits. If you have a suitable commercial license, you can supply Helvetica Neue Condensed Bold for the closest match in our Labelary text comparison.
- 🔤 **Embedded fonts** — no runtime font dependencies. [Unicode mode](docs/LANGUAGES.md#unicode-text) adds multilingual fallback, [custom fonts](docs/USAGE.md#custom-fonts) and strict glyph checks across all five languages.
- **International ZPL fonts** — [Try a Chinese ZPL label](https://labelize.764629910.workers.dev/playground/#f=zpl&w=4&h=2&u=in&m=raster&s=1&p=first&d=8&a=1&c=bXlhBCl5DSTI4Cl5GTzIwLDIwXkFKTiwzNiwzNgpeRkTllYblk4HvvJrkv53muKnmna9eRlMKXlha) with UTF-8 and font J, or [load the optional Noto pack](docs/LANGUAGES.md#labelary-international-fonts) for regional CJK glyphs and the `N`, `J` and `L` font families.
- ⚡ **In-process rendering** — [measure PNG previews in five printer languages and compare raster and vector PDF exports](docs/TESTING.md#engine-benchmarks) on your hardware
- 🧪 **Golden-file E2E tests** against reference renders on every push, including eight image-to-code cases

## 🚀 Quick Start

Pick the surface that fits your stack — every path below produces the same pixels.

### Command line (macOS · Linux · Windows)

```bash
# Homebrew (macOS / Linux)
brew install goodboy008/labelize/labelize

# Or from source / crates.io (requires a Rust toolchain)
cargo install labelize --features cli

# Windows: download labelize-x86_64-pc-windows-msvc.zip from Releases
```

```bash
labelize convert label.zpl                    # → label.png (format auto-detected)
labelize convert label.epl -t pdf             # EPL in, PDF out
labelize convert label.cpcl                    # CPCL in (Zebra mobile)
labelize convert label.dpl                     # DPL in (Datamax)
labelize convert label.zpl --width 100 --height 62 --dpmm 12
labelize convert label.zpl --text-mode unicode --locale ja --strict-glyphs

# Reverse rendering: image → printer code (one pixel = one dot)
labelize encode logo.png                       # → logo.zpl (ZPL ^GFA graphic field)
labelize encode logo.png -l tspl               # TSPL SIZE + BITMAP output
labelize encode logo.png --dpmm 12 --threshold 160
```

The Linux Homebrew formula installs the official x86-64 archive. The v1.12.1
and v1.13.0 archives require glibc 2.43. On Debian 12 or 13, use the official
container to render a local label.

```bash
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" -w /work \
  ghcr.io/goodboy008/labelize:1.13.0 convert label.zpl --mode vector -t pdf -o label.pdf
```

### Docker

Pre-built multi-arch images (`linux/amd64` + `linux/arm64`) on every release:

```bash
docker run -p 8080:8080 goodboy008/labelize:latest   # or ghcr.io/goodboy008/labelize

curl -X POST http://localhost:8080/convert \
  -H "Content-Type: application/zpl" \
  -d '^XA^FO50,50^A0N,40,40^FDHello Docker^FS^XZ' \
  -o label.png

# Reverse rendering: image in, ZPL out (add ?language=tspl for binary TSPL)
curl -X POST "http://localhost:8080/encode?dpmm=8" \
  -H "Content-Type: application/octet-stream" \
  --data-binary @logo.png -o logo.zpl
```

Open `http://localhost:8080/` for the interactive playground. Tags: `latest`, `1.6.0` / `1.6` / `1`, `edge` (current `main`).

#### Network printer

Send raw print jobs to `127.0.0.1:9100` and inspect recent labels at
<http://127.0.0.1:8080/printer>. The service has no authentication. Keep
both published ports on the Docker host's loopback interface.

```bash
docker run -p 127.0.0.1:8080:8080 -p 127.0.0.1:9100:9100 goodboy008/labelize \
  serve --host 0.0.0.0 --port 8080 --printer-port 9100
```

[Options, limits and API](docs/USAGE.md#network-printer)

#### Environment variables

`serve` mode reads two optional flags; both default to `true`:

| Variable | Effect when `false` |
|----------|---------------------|
| `LABELIZE_PLAYGROUND_ENABLED` | API-only container — `/` returns an endpoint listing instead of the web UI |
| `LABELIZE_PLAYGROUND_LABELARY_COMPARE` | Hides the playground's "Compare with Labelary" button, which POSTs the current ZPL to the external `api.labelary.com` service |

```bash
# Privacy-sensitive deployment: keep label data in-house
docker run -p 8080:8080 \
  -e LABELIZE_PLAYGROUND_LABELARY_COMPARE=false \
  goodboy008/labelize:latest
```

Rendering itself (`/convert`, the CLI, the library) never makes outbound requests.

### JavaScript / TypeScript

The engine compiled to WebAssembly — renders in browsers, Node.js, and bundlers with **no server**:

```bash
npm install @goodboy008/labelize-wasm
```

```js
import { lz_render } from "@goodboy008/labelize-wasm/init";   // Node ≥ 20

const zpl = Buffer.from("^XA^FO50,50^A0N,40,40^FDHello World^FS^XZ", "ascii");
const png = lz_render(zpl, 102.0, 152.0, 8, false, false, false); // Uint8Array
```

Bundlers (webpack 5, Vite + `vite-plugin-wasm`) import from the package root instead. For TSPL/TSC input, use the language-explicit variant:

```js
import { lz_render_lang } from "@goodboy008/labelize-wasm/init";

const tspl = Buffer.from('SIZE 101.6 mm,152.4 mm\nCLS\nTEXT 40,40,"4",0,1,1,"Hello World"\nPRINT 1', "ascii");
const png = lz_render_lang(tspl, 101.6, 152.4, 8, false, false, "tspl");
```

Full API in the [JavaScript tutorial](docs/tutorials/javascript-wasm.md).

### Android

Self-contained AAR (`com.goodboy008.labelize`) with native libraries for `arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86` (minSdk 24) — bit-identical output to the desktop builds. Download `labelize-android-aar.zip` from [Releases](https://github.com/GOODBOY008/labelize/releases):

```kotlin
// app/build.gradle.kts
repositories {
    flatDir { dirs("libs") }
}
dependencies {
    implementation(name = "labelize-android-release", ext = "aar")
}

// then, from Kotlin or Java:
val png = Labelize.renderZplToPng(zpl.toByteArray(), widthMm = 102.0, heightMm = 152.0)
```

More in the [Android tutorial](docs/tutorials/android.md) and [`android/README.md`](android/README.md).

### Rust

```bash
cargo add labelize
```

```rust
use std::io::Cursor;
use labelize::{ZplParser, Renderer, DrawerOptions};

let mut parser = ZplParser::new();
let labels = parser.parse(b"^XA^FO50,50^A0N,40,40^FDHello^FS^XZ")?;

let mut buf = Cursor::new(Vec::new());
Renderer::new().draw_label_as_png(&labels[0], &mut buf, DrawerOptions::default())?;
std::fs::write("label.png", buf.into_inner())?;
```

Reverse rendering runs the other way — raster in, printer code out:

```rust
use labelize::{zpl_from_image_bytes, ReverseOptions};

let options = ReverseOptions::default(); // dpmm: 8, threshold: 128
let zpl = zpl_from_image_bytes(&png_bytes, &options)?; // or tspl_from_image_bytes
std::fs::write("label.zpl", zpl)?;
```

Image encoding applies EXIF orientation and accepts up to 16 Mi pixels, 32000 dots per dimension and 128 MiB of decoded data. Large ZPL images are split into graphic fields within Zebra’s 99999-byte limit. Generated ZPL leaves the canvas size to the printer or render options; use image dimensions divided by `dpmm` in millimetres for an exact preview. TSPL declares its own size.

The [reverse golden fixtures](testdata/reverse/README.md) include committed ZPL/TSPL snapshots, independently checked Labelary PNGs, and [visual comparisons](testdata/diffs/reverse/README.md). Both languages must reproduce the expected raster with zero pixel differences.

A complete runnable example lives at [`examples/render_label.rs`](examples/render_label.rs)
(`cargo run --example render_label -- label.zpl`), with a walkthrough in the
[Rust tutorial](docs/tutorials/rust-library.md).

## Fill and preview a printer template

Use Labelize 1.13.0 or later with a Studio printer template and one JSON
record. Try the [ZPL shipping template](testdata/templates/printers/shipping.tpl.zpl)
and [sample order](testdata/templates/first.json) from this repository. The
examples use 100 × 50 mm stock at 8 dots/mm and print order number `000123`.

### CLI

Run from the repository root. Use `-o order.pdf` in the render command for a PDF.

```sh
labelize template fill testdata/templates/printers/shipping.tpl.zpl \
  --data testdata/templates/first.json -o order.zpl
labelize template render testdata/templates/printers/shipping.tpl.zpl \
  --data testdata/templates/first.json --width 100 --height 50 --dpmm 8 -o order.png
```

### HTTP

Start `labelize serve --port 8080` using a build with the `serve` feature,
or set `base_url` to the public Worker for the sample data. Send the first
response unchanged to `/convert`. [Public API](docs/API.md)

```sh
base_url=http://127.0.0.1:8080
python3 - <<'PY' > request.json
import base64
import json
from pathlib import Path

sample = Path("testdata/templates")
print(json.dumps({
    "language": "zpl",
    "template_base64": base64.b64encode((sample / "printers/shipping.tpl.zpl").read_bytes()).decode("ascii"),
    "values": json.loads((sample / "first.json").read_text(encoding="utf-8")),
}))
PY
curl -fsS "$base_url/template/fill" -H 'Content-Type: application/json' \
  --data-binary @request.json -o order.zpl
curl -fsS "$base_url/convert?output=png&width=100&height=50&dpmm=8" \
  -H 'Content-Type: application/zpl' --data-binary @order.zpl -o order.png
```

### Rust SDK

Load the export once and call `fill` for each order. Run this example with
the repository root as the working directory.

```rust
use labelize::{render_png, Language, PrintTemplate, RenderOptions, TemplateValues};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = std::fs::read("testdata/templates/printers/shipping.tpl.zpl")?;
    let template = PrintTemplate::load(Language::Zpl, &bytes)?;
    let values = TemplateValues::from([
        ("order_no".into(), "000123".into()),
        ("product".into(), "Thermal labels".into()),
    ]);
    let job = template.fill(&values)?;
    std::fs::write("order.zpl", &job)?;
    let options = RenderOptions {
        language: Some(Language::Zpl),
        width_mm: Some(100.0),
        height_mm: Some(50.0),
        dpmm: 8,
        ..Default::default()
    };
    std::fs::write("order.png", render_png(&job, options)?.bytes)?;
    Ok(())
}
```

To try it in a browser, open the API console, select **POST /template/fill**,
and send the preloaded request. Choose **Preview in /convert**, set the label
size and output, then send the render request. [API console](https://labelize.764629910.workers.dev/playground/#api) · [Template integration guide](docs/PRINT_TEMPLATES.md)

## 🎨 Web Playground

<img src="docs/playground.png" alt="The Labelize web playground rendering a shipping label" width="860"/>

Open the [hosted Playground](https://labelize.764629910.workers.dev/playground/) or visit `/` on a self-hosted Labelize server. The hosted viewer uses a browser worker for PNG previews when available. Fallback rendering and PDF exports send the job to the server. For sensitive labels, use the local CLI or a private server.

- Paste ZPL/EPL/TSPL/CPCL/DPL or open a `.zpl` / `.epl` / `.tspl` / `.cpcl` / `.dpl` file, pick a label size (4×6, 4×4, …)
- **Image → Code** — turn a PNG/JPEG into ZPL printer code (loaded into the editor with a matching canvas) or download it as TSPL
- **Live preview** with debounced auto-render, zoom fit / percent, dark & light themes, English and Simplified Chinese
- One-click **PNG / PDF download**, copy-PNG to clipboard, `Ctrl+S`
- **Compare with Labelary** (ZPL) — fetches the reference render and scores the diff on the same scale as CI
- Shareable permalinks that encode the label + settings in the URL hash

```bash
labelize serve --port 8080     # or: docker run -p 8080:8080 goodboy008/labelize
```

## 🖼️ Render Quality

The [rendering reports](testdata/diffs/README.md) group comparisons by
suite and printer language. Each row links to the fixture, reference PNG,
side-by-side preview and difference mask. The reports show the measured
difference alongside the limit enforced by the golden test. Cases marked
**REPORT ONLY** have no per-case limit.

These ZPL previews show Labelary on the left and Labelize on the right.
Open a mask to see the differing pixels in red.

| Label | Comparison | Pixel mask |
| --- | --- | --- |
| [Amazon](testdata/labels/amazon.zpl) | <img src="testdata/diffs/labels/zpl/amazon.png" height="140" alt="Amazon comparison"> | [Mask](testdata/diffs/labels/zpl/amazon_diff.png) |
| [DHL Paket](testdata/labels/dhlpaket.zpl) | <img src="testdata/diffs/labels/zpl/dhlpaket.png" height="140" alt="DHL Paket comparison"> | [Mask](testdata/diffs/labels/zpl/dhlpaket_diff.png) |
| [UPS](testdata/labels/ups.zpl) | <img src="testdata/diffs/labels/zpl/ups.png" height="140" alt="UPS comparison"> | [Mask](testdata/diffs/labels/zpl/ups_diff.png) |
| [FedEx](testdata/labels/fedex.zpl) | <img src="testdata/diffs/labels/zpl/fedex.png" height="140" alt="FedEx comparison"> | [Mask](testdata/diffs/labels/zpl/fedex_diff.png) |

[Carrier labels](testdata/diffs/labels/README.md) ·
[Unit fixtures](testdata/diffs/unit/README.md) ·
[Labelary international text](testdata/diffs/labelary_i18n/README.md) ·
[Reverse encoding](testdata/diffs/reverse/README.md)

See [reference sources](docs/TEST_CORPUS.md) and
[comparison rules](docs/DIFF_THRESHOLDS.md) for differences between external
captures, independently constructed masks and local renderer snapshots.

## 📚 Documentation

The [documentation index](docs/README.md) organizes platform tutorials, output
options, architecture, testing and renderer references. Start with a tutorial:

| Guide | For |
|-------|-----|
| [Command Line](docs/tutorials/cli.md) | Converting files from a shell |
| [Docker](docs/tutorials/docker.md) | Running the service in a container |
| [HTTP Service](docs/tutorials/http-service.md) | REST API & playground integration |
| [JavaScript / WebAssembly](docs/tutorials/javascript-wasm.md) | Client-side rendering |
| [Android](docs/tutorials/android.md) | Rendering inside an app |
| [Rust Library](docs/tutorials/rust-library.md) | Embedding the engine in Rust |
| [Printer templates](docs/PRINT_TEMPLATES.md) | Fill Studio exports with order data and render previews from the same printer bytes |

References: [Usage](docs/USAGE.md) · [Vector output](docs/VECTOR_OUTPUT.md) · [ZPL commands](docs/ZPL_COMMANDS_REFERENCE.md) · [Testing](docs/TESTING.md) · [Architecture](docs/ARCHITECTURE.md)

## 📖 Reference

<details>
<summary><b>CLI reference</b></summary>

```
Usage: labelize <COMMAND>

Commands:
  convert  Convert a ZPL/EPL/TSPL/CPCL/DPL file to PNG or PDF
  template Fill a printer template or render it with JSON field values
  serve    Start HTTP server for label conversion

Convert Options:
  <INPUT>               Input file path (.zpl, .epl, .tspl, .cpcl, or .dpl)
  -o, --output <PATH>   Output file path (default: input stem + .png/.pdf)
  -f, --format <FMT>    Input format override: zpl | epl | tspl | cpcl | dpl
  -t, --type <TYPE>     Output type: png | pdf [default: png]
  --width <MM>          Label width in mm [default: 102; TSPL: from SIZE, CPCL: from PAGE-WIDTH]
  --height <MM>         Label height in mm [default: 152; TSPL: from SIZE, CPCL: from header]
  --dpmm <N>            Dots per mm: 6, 8, 12, or 24 [default: 8]
  --antialias           Smooth text and shapes (default for PNG)
  --no-antialias        Use only black and white pixels
  --text-mode <MODE>    printer (default) or unicode
  --locale <TAG>        Prefer fonts for a BCP 47 tag in Unicode mode
  --strict-glyphs       Fail on missing glyphs in Unicode mode
  --font-config <PATH>  Local font families and Unicode fallbacks

Serve Options:
  --host <HOST>         Bind address [default: 127.0.0.1 with --printer-port, otherwise 0.0.0.0]
  -p, --port <PORT>     Listen port [default: 8080]
  --font-config <PATH>  Load local font families and fallbacks at startup
  --printer-port <PORT> Accept raw printer jobs and show them at /printer [default: off]
  --printer-dpmm <N>    Network printer dots per mm: 6, 8, 12, or 24 [default: 8]
  --printer-width <MM>  Media width for jobs that declare none [default: 102]
  --printer-height <MM> Media height for jobs that declare none [default: 152]
  --printer-declared-copies  Expand EPL, TSPL, CPCL and DPL copies [default: off]
  --printer-history <N> Maximum recent labels within a 128 MiB history budget [default: 50]
```

</details>

<details>
<summary><b>HTTP API</b></summary>

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/`       | GET  | Interactive web playground |
| `/health` | GET  | Health check → `{"status":"ok"}` |
| `/template/fill` | POST | Fill a Studio printer template with JSON field values → native printer bytes |
| `/convert` | POST | Convert label data → PNG or PDF |

**POST /convert** — the parser is selected by `Content-Type` (`application/zpl` / `application/epl` / `application/tspl` / `application/cpcl` / `application/dpl`); without one, the body is sniffed:

| Parameter | Default | Description |
|-----------|---------|-------------|
| `width`   | 102     | Label width in mm |
| `height`  | 152     | Label height in mm |
| `dpmm`    | 8       | Dots per mm |
| `output`  | png     | Output format: png/pdf |
| `antialias` | true for PNG | Set `false` for pure black and white |
| `text_mode` | printer | Select `unicode` for multilingual font fallback |
| `locale` | omitted | BCP 47 tag for Unicode font selection, e.g. `ja` |
| `strict_glyphs` | false | In Unicode mode, `true` returns HTTP 400 for missing glyphs |

Status codes: `200` success (body is PNG/PDF bytes) · `400` parse error (bad label data) · `500` render error. The first label is rendered by default; `mode=vector&output=pdf&pages=all` combines all labels in one PDF.

</details>

<details>
<summary><b>Supported commands</b></summary>

### ZPL

DataMatrix ECC 200 field-data escapes and firmware defaults are described in
[DataMatrix field data](docs/DATAMATRIX.md#ecc-200-field-data).

| Category | Commands |
|----------|----------|
| **Text & Font** | `^FO` `^FT` `^FD` `^FS` `^A` `^A@` (named font) `^CF` `^CW` (font identifier) `^FB` `^TB` `^FE` `^FC` `^FL` `^PA` `^FR` `^FH` `^FN` `^FW` `^FV` |
| **Barcodes** | `^BC` (Code 128) `^BE` (EAN-13) `^B8` (EAN-8) `^B9` (UPC-E) `^BU` (UPC-A) `^B2` (Interleaved 2-of-5) `^B3` (Code 39) `^B7` (PDF417) `^BO` (Aztec) `^BX` (DataMatrix) `^BQ` (QR Code) `^BD` (MaxiCode) `^BY` (defaults). Code 93, Codabar, MicroPDF417, GS1 DataBar/Composite and postal symbols are in the [full command list](docs/ZPL_COMMANDS_REFERENCE.md#barcodes). |
| **Graphics** | `^GB` (box) `^GC` (circle) `^GD` (diagonal) `^GE` (ellipse) `^GF` (graphic field) `^GS` (symbol) `~DG` (download graphic) `^IL` `^XG` `^ID` `^IM` `^IS` `~EG` `~DY` `^MC` |
| **Label Control** | `^XA` `^XZ` `^PW` `^PO` `^PM` (persistent mirror image) `^LH` `^LR` `^LT` (label top) `^LS` (label shift) `^LL` (label length) `^CI` `^MU` (units) `^PQ` (print quantity) `^FX` (comment) `^SN`/`^SF` (serialized fields) |
| **Stored Formats** | `^DF` `^XF` |

DataMatrix rendering supports **ECC 000, 050, 080, 100, 140 and 200**. Omitted or empty ZPL
`^BX` quality defaults to ECC 000, as specified by Zebra; use `^BXN,4,200`
for modern ECC 200. The Legacy path supports six encodation formats,
CRC, convolutional protection, randomization and square symbols up to 49 modules.
Legacy ZPL preserves raw field bytes and `^FH` bytes, including stored-format
recalls. Backslashes and pipes remain literal, matching the recorded CI13/CI27
printer probes; control bytes can be supplied through `^FH`.
Numeric records above 511 remain explicitly unsupported.
They never silently become ECC 200. The raw Legacy encoder API accepts bytes.
EPL DataMatrix continues to use ECC 200. See [Legacy scope and evidence](docs/DATAMATRIX.md#legacy-ecc-000-140)
for the norm-based implementation, printer observations, limitations and source
attribution. No independent overall validation is claimed.

### EPL

`N` (new label) · `A` (text) · `B` (1D barcodes — Code 128, Code 39, EAN-13/8, UPC-A/E, 2-of-5, Codabar, …) · `b` (2D: QR, DataMatrix, Aztec, PDF417, MaxiCode) · `LO`/`LE`/`LW` (black, exclusive-OR and white lines) · `LS` (diagonal) · `X` (box) · `GW` (counted bitmap, zero bits print black) · `GM`/`GG`/`GK` (store, recall and delete PCX images within a job) · `R` (reference point) · `P` (print)

### TSPL / TSC

| Category | Commands |
|----------|----------|
| **Setup** | `SIZE` (mm/dot/inch — sets the label canvas) · `DIRECTION` · `REFERENCE` · `SHIFT` · `CLS` · `CODEPAGE 936` (GBK) / `CODEPAGE UTF-8` for text · `GAP`/`DENSITY`/`SPEED`/`OFFSET` (accepted, no render effect) |
| **Text** | `TEXT` (resident fonts 1–5, xmul/ymul magnification) |
| **Barcodes** | `BARCODE` (Code 128/128M/EAN128/EAN128M, Code 39/39C, EAN-13/8, UPC-A, Interleaved 2 of 5 (`25`), ITF14) · `QRCODE` (ECC defaults to M) · `PDF417` (raw `L<len>`, incl. compound option tokens) · `DMATRIX` · `AZTEC` (quoted or byte-counted data) |
| **Graphics** | `BAR` · `BOX` · `CIRCLE` · `ELLIPSE` · `ERASE` · `REVERSE` (print-time region inversion) · `DIAGONAL` · `BITMAP` (0 overwrite, 1 OR, 2 XOR) · `DOWNLOAD`, `KILL`, `PUTBMP`, `PUTPCX` and `PUTPNG` |
| **Output** | `PRINT` |

Supply the original bytes for bitmap and file downloads. `PUTBMP` supports monochrome output. `MPDF417` remains unsupported. See [TSPL baselines](docs/TSPL_BASELINES.md) and the [graphics comparison](testdata/graphic-display/README.md).

### CPCL (Zebra mobile)

`! {offset} {hdpi} {vdpi} {height} {qty}` sessions with `PRINT`/`END`/`ABORT`
terminators. Resident fonts 0-7 (manual Appendix-D cell metrics) and 16/24-dot Chinese font previews with `SETMAG`
magnification, `SCALE-TEXT` point sizing with `ROTATE`, `ML` multiline blocks,
`LEFT`/`CENTER`/`RIGHT` justification, Code 128 / UCCEAN128 / 39 (+C, full
ASCII) / UPC-A / UPC-E / EAN-13 / EAN-8 / I2of5 (+C) with `BARCODE-TEXT` HRI,
QR / PDF-417 / ECC 200 Data Matrix / MaxiCode (mode 2 tags) / Aztec, `BOX`, `LINE`,
`INVERSE-LINE`, `PATTERN`, `IMAGE`, inline PCX and counted `EG`/`CG` or
`VEG`/`VCG` graphics. Canvas comes from the header
height and `PAGE-WIDTH`. Real-provenance corpus and reference-renderer
details: [CPCL/DPL corpus](docs/TEST_CORPUS.md#cpcl-and-dpl).

### DPL (Datamax-O'Neil)

`<STX>L` … `E` label formats with 15-byte record headers (`{rotation}{type}
{c}{d}{eee}{row}{col}…`). Bitmap fonts 0-8 (Table C-2 cells) with base-25
multipliers, the smooth font 9 point table, scalable `S`/`U` IDs, Code 128 /
39 (+HIBC) / UCC-EAN 128 / UPC-A/E / EAN-13/8 / I2of5 (+mod-10) with the
uppercase-HRI convention, QR (auto + manual payload forms), PDF-417,
DataMatrix, MaxiCode (fixed-field form), Aztec, `X` lines, boxes, polygons
and circles, and `Y` image recalls from RAM (native F/AF, BMP and PCX).
Positions use the bottom-left home in hundredths of an inch (`m` = metric);
DPL declares no in-band label size, so the canvas comes from the caller.
Real-provenance corpus (manual Appendix B samples) and reference-renderer
details: [CPCL/DPL corpus](docs/TEST_CORPUS.md#cpcl-and-dpl).

</details>

<details>
<summary><b>Architecture</b></summary>

```
  ZPL / EPL / TSPL / CPCL / DPL input
       │
       ▼
  ┌─────────┐     ┌──────────┐     ┌─────────┐
  │  Parser  │ ──▶ │ Renderer │ ──▶ │ Encoder │
  └─────────┘     └──────────┘     └─────────┘
       │                │                │
   LabelInfo        RgbaImage       PNG / PDF
```

- **Parser** (`src/parsers/`) — tokenizes input, maintains `VirtualPrinter` state, produces typed `LabelElement`s
- **Renderer** (`src/drawers/`) — rasterizes elements onto an `RgbaImage` canvas (text, graphics, barcodes, reverse print, label inversion)
- **Encoder** (`src/images/`) — emits eight-bit grayscale PNG (optional black and white) or a raster PDF; the optional scene backend emits searchable vector/hybrid PDF and scaled PNG

</details>

## 🛠️ Development

```bash
cargo build --release                 # binary: target/release/labelize
cargo test                            # default-feature tests
cargo test --test 'e2e_*'             # end-to-end suites
cargo test --test e2e_golden          # per-fixture regression checks
cargo test --test 'unit_*'            # unit tests
cargo bench --locked --bench engine --features vector  # local performance measurements
PATH="$PATH:target/debug" bash e2e/http/test_http.sh   # HTTP integration
PATH="$PATH:target/debug" bash e2e/cli/test_cli.sh     # CLI integration
```

After rendering changes, run `cargo test --test e2e_diff_report -- --nocapture`
and `cargo test --test e2e_golden`. Open the local viewers in `output/diffs/`
and commit the changed Markdown and PNGs in `testdata/diffs/`. CI checks for
stale artifacts. See the [testing guide](docs/TESTING.md#raster-goldens).

Building a Windows binary without a Windows toolchain:

```bash
tools/build/build-windows.sh   # → target/windows-release/labelize.exe (via Docker + mingw-w64)
```

## 💡 Use Cases

- **Shipping label preview** — see exactly what prints before it hits the printer
- **Warehouse management** — batch-convert label templates to PDF for archival
- **E-commerce integrations** — generate label PNGs on the fly from a microservice
- **Automated QA** — validate label content in CI/CD with golden-file tests
- **Label design tools** — add real-time ZPL/TSPL/CPCL/DPL preview with the library or wasm API

## 🤝 Contributing

Join [GitHub Discussions](https://github.com/GOODBOY008/labelize/discussions) to
ask questions, suggest features, or share what you've built with Labelize. We use
English so contributors from different countries can follow along. If you share
a label sample, replace real names, addresses, and tracking numbers with test data.

Contributions are welcome! Bug reports, new ZPL/EPL/TSPL/CPCL/DPL commands, rendering
improvements, and docs fixes all count — see [AGENTS.md](AGENTS.md) for the
development workflow, then [open an issue](https://github.com/GOODBOY008/labelize/issues/new/choose)
or submit a pull request.

## 📄 License

[MIT AND BSD-3-Clause](LICENSE) — see [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for embedded assets.

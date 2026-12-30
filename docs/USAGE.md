# Usage Guide

[Documentation index](README.md)

> Looking for a step-by-step intro for one specific platform (CLI, Docker,
> HTTP, JavaScript/WASM, Android, Rust)? See the
> [platform tutorials](tutorials/README.md). This page is the compact
> reference they build on. [Vector output](VECTOR_OUTPUT.md) covers searchable
> PDF, multipage PDF and scaled PNG options.

## Installation

### From Source

```bash
cd labelize
cargo install --path . --features serve,vector
```

### From Homebrew (macOS/Linux)

```bash
brew install goodboy008/labelize/labelize
```

### From GitHub Releases

Download the pre-built binary for your platform from [Releases](https://github.com/GOODBOY008/labelize/releases), extract, and place in your PATH.

---

## CLI Tool

### Convert a ZPL file to PNG

```bash
labelize convert label.zpl
# → label.png (same directory)
```

PNG previews smooth text, circles, ellipses, rounded boxes and diagonal lines
by default. Barcode and QR modules stay black and white. For a printable
dot mask, use `labelize convert label.zpl --no-antialias`. The same flags
work with `template render`. The PNG remains an 8-bit grayscale file with
only 0 and 255 as sample values in monochrome mode.

### Compare numbered fields with Labelary

```sh
labelize convert job.zpl -o printer.png
labelize convert job.zpl --zpl-fields labelary -o preview.png
```

The default `printer` mode uses the last supplied value throughout the
format. Dates and serials in `^FE` references follow each copy. The optional
`labelary` mode binds fields in command order for local comparison. Both
modes run offline. The option only affects ZPL conversions.

For example, after recalling one empty `^FN2` field, sending
`^FN2^FDEAST-21^FS` followed by `^FN2^FDWEST-09^FS` puts `WEST-09`
in the template by default. In the preview, `EAST-21` fills the template
and `WEST-09` prints at the origin. To display only `WEST-09` in both,
send that value once after the recall.

**Check the barcode data before printing.** If `^FN` supplies data before
`^XF` recalls a barcode, the preview can show the data at the origin and
leave the barcode empty. Place the assignment after all intended recalls
to print it in both modes. A clock value referenced by `^FE` may contain
literal date markers. The [comparison report](../testdata/syntax-display/fields/)
includes the original jobs and portable examples.

| Interface | Select the local preview |
| --- | --- |
| CLI | `labelize convert job.zpl --zpl-fields labelary -o preview.png` |
| Playground | Under **ZPL numbered fields**, select **Labelary preview** |
| HTTP and Worker | `POST /convert?zpl_fields=labelary` |
| Rust | `InputOptions::new(EplOrigin::Legacy, ZplFieldMode::Labelary)` with `parse_labels`, `render_png` or `render_pdf` |
| Rust ZPL parser | `ZplParser::new().with_field_mode(ZplFieldMode::Labelary)` |
| WASM | Pass `{ zplFields: "labelary" }` to `lz_render_output_with_text_options` |
| Android | Pass `zplFields = "labelary"` after `textOptions` to `renderOutputWithTextOptions` |

The selection applies to one conversion, including all selected PDF pages.
It does not change TCP capture or send the job to Labelary.

### Convert a TSPL file to PNG

```bash
labelize convert label.tspl          # .tspl → PNG; SIZE sets the canvas
```

### Convert an EPL file to PNG

```bash
labelize convert label.epl
# → label.png (auto-detected from extension)
```

### Specify output path

```bash
labelize convert label.zpl -o output/my_label.png
```

### Generate PDF instead of PNG

```bash
labelize convert label.zpl -t pdf
# → label.pdf
```

### Override input format detection

```bash
labelize convert data.txt --format zpl
```

### Custom label dimensions

```bash
labelize convert label.zpl --width 100 --height 150 --dpmm 12
```

| Option       | Default | Description                              |
|-------------|---------|------------------------------------------|
| `--width` | declared, then 102 | Label width in mm; explicit values override the label |
| `--height` | declared, then 152 | Label height in mm; explicit values override the label |
| `--dpmm`    | 8       | Dots per mm (6, 8, 12, or 24)           |
| `-f, --format`  | auto    | Input format: `zpl`, `epl`, `tspl`, `cpcl` or `dpl` |
| `-t, --type`    | png     | Output type: `png` or `pdf`          |
| `-o, --output`  | auto    | Output file path                     |
| `--antialias` / `--no-antialias` | on for PNG | Smooth text and shapes or use pure black and white |
| `--text-mode` | `printer` | Select `unicode` for [multilingual font fallback](LANGUAGES.md#unicode-text) |
| `--locale` | automatic | Prefer fonts for a BCP 47 tag such as `zh-Hans`, `zh-Hant` or `ja` |
| `--strict-glyphs` | off | Fail if a required glyph is unavailable |
| `--font-config` | none | Load local fonts from a [JSON manifest](#custom-fonts) |

The default Printer mode accepts `--font-config` for explicit font families
such as [ZPL font J](LANGUAGES.md#labelary-international-fonts). Supply at
least one untagged family entry. General fallback, `--locale` and
`--strict-glyphs` require `--text-mode unicode` on `convert` and `template render`.
Text mode works independently of `--mode raster` or `--mode vector`.

### Multi-label files

When a ZPL file contains multiple `^XA…^XZ` blocks, each label is output as a separate file with a numeric suffix:

```bash
labelize convert multi.zpl
# → multi_1.png, multi_2.png, multi_3.png, …
```

With `--strict-glyphs`, the CLI checks all numbered labels before replacing
any output. A missing glyph on the second label reports label 2 and leaves
previous files intact.

### Custom fonts

ZPL font 0 uses Roboto Flex for Latin letters and digits by default.
With a suitable commercial license, add the optional
`helvetica_neue_condensed_bold` path to the manifest to use the
[highest-scoring face in the Labelary comparison](LANGUAGES.md#zpl-font-0).

For additional glyphs or regional forms, create `fonts.json` and put your
own font files at the indicated paths, relative to that manifest.

```json
{
  "fonts": [
    {"id": "japanese", "path": "fonts/ja.ttf", "locales": ["ja"]},
    {"id": "symbols", "path": "fonts/symbols.otf"}
  ]
}
```

Use unique nonempty IDs and single-face TTF or OpenType outline fonts with
a Unicode character map, up to 16 MiB each. Omit `family` for a general
fallback. Set `family` to `sans`, `cjk` or `arabic` to target a
[Labelary international font](LANGUAGES.md#labelary-international-fonts).
For example, `{"id":"sc","family":"cjk","path":"sc.otf","locales":["zh-Hans","zh-CN"]}`
overrides the untagged `cjk` face for the specified locales. Omit `locales`
for the family default. The array order sets priority within each
[matching locale](LANGUAGES.md#how-fonts-are-chosen).

```sh
labelize convert product.zpl --text-mode unicode --locale ja-JP --strict-glyphs --font-config fonts.json
labelize serve --font-config fonts.json
```

The native server loads and validates the manifest once at startup. An
ordinary `POST /convert` can select a configured family directly through ZPL.
Unicode requests can also select regional variants and general fallbacks.
Restart the server after changing the fonts.
HTTP clients cannot supply local font paths or upload additional fonts.

---

## HTTP Server

### Start the server

```bash
labelize serve
# Listening on 0.0.0.0:8080
```

### Custom host and port

```bash
labelize serve --host 127.0.0.1 --port 3000
```

### Health check

```bash
curl http://localhost:8080/health
# {"status":"ok"}
```

### Convert ZPL to PNG via HTTP

```bash
curl -X POST http://localhost:8080/convert \
  -H "Content-Type: application/zpl" \
  -d '^XA^FO50,50^A0N,40,40^FDHello World^FS^XZ' \
  -o label.png
```

### Convert EPL to PNG via HTTP

```bash
curl -X POST http://localhost:8080/convert \
  -H "Content-Type: application/epl" \
  --data-binary @label.epl \
  -o label.png
```

### Convert to PDF via HTTP

Add `?output=pdf` to the URL:

```bash
curl -X POST "http://localhost:8080/convert?output=pdf" \
  -H "Content-Type: application/zpl" \
  -d '^XA^FO50,50^A0N,40,40^FDHello World^FS^XZ' \
  -o label.pdf
```

### Custom dimensions via query parameters

```bash
curl -X POST "http://localhost:8080/convert?width=100&height=62&dpmm=12" \
  -H "Content-Type: application/zpl" \
  -d '^XA^FO50,50^A0N,40,40^FDHello World^FS^XZ' \
  -o label.png
```

| Parameter | Default | Description             |
|-----------|---------|-------------------------|
| `width` | declared, then 102 | Label width in mm |
| `height` | declared, then 152 | Label height in mm |
| `dpmm`    | 8       | Dots per mm             |
| `output`  | png     | Output format: png/pdf  |
| `antialias` | `true` for PNG | Set `false` for a monochrome PNG |
| `text_mode` | `printer` | Set to `unicode` for [multilingual font fallback](LANGUAGES.md#unicode-text) |
| `locale` | omitted | Optional BCP 47 tag in Unicode mode |
| `strict_glyphs` | `false` | `true` in Unicode mode returns HTTP 400 for missing glyphs |

### Network printer

Let an application print to Labelize as it would to a label printer on port
9100. Useful in development and tests, without a physical printer:

```bash
labelize serve --printer-port 9100
```

Send raw ZPL, EPL, TSPL, CPCL or DPL to `127.0.0.1:9100` and open
<http://127.0.0.1:8080/printer>. The page shows recent labels in black and
white, with the job that produced each one.

With `--printer-port`, both listeners default to `127.0.0.1`. An explicit
`--host` applies to both. Neither port requires authentication. Anyone who
can reach the HTTP service can read job contents and clear the history.
Use a trusted network and restrict access to both ports. Without
`--printer-port`, HTTP still defaults to `0.0.0.0` and the printer routes
are absent.

```bash
printf '^XA^PW400^LL240^FO20,20^A0N,40,40^FDHello^FS^PQ2^XZ' | nc -w 1 127.0.0.1 9100
```

| Option | Default | Description |
|--------|---------|-------------|
| `--printer-port` | off | TCP port for raw printer jobs, on the same `--host` as the HTTP server |
| `--printer-dpmm` | 8 | Resolution of the printer: 6, 8, 12 or 24 dots per mm |
| `--printer-width` | 102 | Media width in mm for jobs that do not declare one |
| `--printer-height` | 152 | Media height in mm for jobs that do not declare one |
| `--printer-declared-copies` | off | Expand declared EPL, TSPL, CPCL and DPL quantities at capture |
| `--printer-history` | 50 | Maximum recent entries (1–500), subject to the byte limit below |

- The printer detects each job's language. It honors ZPL `^PW` and `^LL`
  and EPL `q` and `Q`. These commands leave the canvas size unchanged in
  `/convert`.
- A normal connection close or 3 seconds of silence ends a job. Send one
  complete job per connection for predictable boundaries. On a persistent
  connection, a pause can split a job and consecutive writes can form one job.
- An interrupted read or an unfinished label fails the whole job, even if
  earlier labels were complete. Finish ZPL formats with `^XZ`, EPL with a
  print command such as `P1`, TSPL with `PRINT`, CPCL with `PRINT` or `END`,
  and DPL with `E` or `X`.
- The receiver handles up to 8 connections and renders one job at a time.
  Each job is limited to 8 MiB and 500 labels. Jobs over 8 MiB are listed
  without retaining their input.
- History evicts the oldest entries when it reaches the entry limit or
  128 MiB of source, PNG data and serialized metadata, including diagnostics. A job's source counts once across its
  labels. Only the most recent labels of a large job may remain visible.
- ZPL `^PQ` expands once in both modes. Other languages show one image per
  printable format by default. Add `--printer-declared-copies` to expand EPL
  `P2,3` or TSPL `PRINT 2,3` to six pages, a CPCL label header ending in
  `2` to two pages, or DPL `Q0002` to two pages. An EPL stored form
  with `PA3,2` prints three sets of two. A declared form counter advances
  between sets and stays the same on both copies. In this mode DPL `X`
  discards the format. Invalid counts, unsupported counter-driven repeats
  and totals over 500 pages reject the entire capture before rendering.
  The flag leaves file conversion and `/convert` unchanged.
- A parse error rejects the whole job. The page shows the error and the
  received source. Use the source endpoint for binary input.
- Jobs are independent: downloaded fonts, graphics and stored formats last
  until the end of the job. The printer does not answer status queries.

| Endpoint | Description |
|----------|-------------|
| `GET /printer/labels` | JSON list of the labels in memory, newest first |
| `GET /printer/labels/{id}/image` | PNG of a label |
| `GET /printer/labels/{id}/source` | Received bytes of the job, empty for input over 8 MiB |
| `DELETE /printer/labels` | Clear the list |

For successful captures, each entry includes `geometry` with the effective
dimensions and per-axis source (`declared`, `inherited` or `fallback`).
`copy` and `copies` identify expanded copies within a format. With
`--printer-declared-copies`, `batch` also reports `sets` and
`copies_per_set` on successful captures. A failure
includes an `error_code` and, when available, a one-based `error_page`.
Approximate previews include structured `diagnostics` alongside the readable
`warnings`. For example, ZPL variable-length stock (`^MNV`) uses the
declared canvas without automatically extending it to fit overflowing fields.

Each successfully rendered label also has an optional `analysis` object.
Version 2 contains the corresponding Rust [page report](tutorials/rust-library.md#inspect-content-before-export).
It includes the page number, format, copy, geometry, output pixels, findings
and counts. A whole barcode outside the printable area increments
`analysis.summary.outside_barcodes`, even when other ink is visible.
Read the counts as well as the examples. Each page has at most 64 examples
and `omitted` counts findings beyond the detail budget. Capture rejects
a job with `limit.exceeded` if a warning cannot be retained. The older `warnings`
list excludes informational messages. When available, `error_bytes` gives the
zero-based, end-exclusive source range of a rejected job.

The printer analyzes **all** pages before retaining only the newest ones.
A failed job produces one error entry without a preview. The printer publishes
the retained images together after encoding succeeds. Pending images and
history share the 128 MiB limit. Captures live only in memory. The server
never submits a job for delivery.

Inspect the optional `integrity` object alongside `analysis`. It includes
version 3 job totals and the current `page`, even when history has evicted
other pages. `missing_barcodes` counts fully off-sheet symbols and PDF417
instances that could not fit their requested capacity. `capacity_fields`
counts distinct source fields, while `capacity_barcodes` counts all affected
instances including copies. If visible content remains on each affected
page, the printer shows an approximate preview and adds a warning. A preview
is not evidence that all requested barcodes were printed.

Inspect `quality` for the same [barcode checks](tutorials/rust-library.md#check-printed-barcode-dots)
as the Rust SDK. Version 1 includes the current `page` and totals for
`warnings`, `damaged_barcodes`, `missing_barcodes` and `uncertain_barcodes`.
A job total can include earlier pages no longer in history. For example,
`barcode.occluded` identifies actual changed dots in a symbol.
`barcode.quiet_zone_intrusion` identifies ink in its scanning margin.
`barcode.caption_occluded` concerns human-readable text, and
`barcode.uncertain` calls for a closer look at a grayscale conflict.
`command.approximate` gives the affected command and original byte range.
Check `analysis` for clipping, including a partially cut barcode.
The capture service only provides previews and diagnostics.

When capacity loss leaves a page blank, the printer rejects the whole job.
The entry keeps `error_code: "job.invalid"` for existing readers and adds
`integrity.code: "job.page_loss"`. Check `error_page` and `error_bytes`
for the first affected copy and field. For example, if the second of three
labels requests two copies and both are lost, `expected_pages` is 4 and
`missing_pages` is `[2, 3]`. Try automatic sizing or adjust rows, columns,
data or error correction before resending. For a truncated job, check
`integrity.expected_terminator` and `integrity.format_start` when present.
An empty source range at the input length means the stream ended there.
Direct `POST /convert` requests keep the configured canvas. EPL file
conversion uses the original coordinates by default (`epl_origin=legacy`).
To center the `q` buffer as in 1.16.4, specify `epl_origin=centered`
or pass `--epl-origin centered` to `labelize convert`. In Rust, use
`render_png_with_origin` or `render_pdf_with_origin` with
`EplOrigin::Centered`. In WASM, pass `eplOrigin: "centered"` to
`lz_render_output_with_text_options`. These settings do not change TCP capture.

#### EPL paper size

Send a label with a 24-dot gap between labels.

```bash
printf 'N\nq384\nQ256,24\nLO16,16,80,24\nP1\n' | nc -w 1 127.0.0.1 9100
```

At 8 dots/mm, `q384` sets the width to 48 mm and `Q256,24` sets the length
to 32 mm. The PNG is 384 × 256 pixels. The gap adds no pixels. Each axis
keeps its setting across `N` and `P` in the same job. An unset axis uses
`--printer-width` or `--printer-height`. Each new job starts with both unset.

The page and the optional `warnings` array on each JSON entry flag approximate
previews. A later `R` overrides `q` and uses the configured width for the print
head. On continuous stock (`Q400,0`), the length controls feed distance, so
the preview uses the configured height. For black marks (`Q609,B25+5`), it
uses the declared length. The preview does not simulate mark sensing or
media offsets. Put size commands before drawing, since a printer can clear
the image buffer when resizing it. The preview retains earlier fields.

Malformed size commands such as `Qabc,24` reject the entire captured job.
See Zebra's [EPL paper size examples](https://cpws.zebra.com/cpws/docs/eltron/epl_cust_lbl_sz.htm)
and [black mark example](https://cpws.zebra.com/cpws/docs/eltron/epl_mark.htm).

### Validate label source via HTTP

Syntax-check without rendering: auto-detects the language (or takes an
explicit `?language=zpl|epl|tspl|cpcl|dpl`) and reports what failed.

```bash
curl -X POST http://localhost:8080/validate \
  -d '^XA^FO50,50^A0N,40,40^FDHello World^FS^XZ'
# {"language":"zpl","ok":true,"labels":1}

curl -X POST http://localhost:8080/validate -d 'N
B10,10,0,J,2,4,80,B,"oops"
P1'
# {"language":"epl","ok":false,"labels":0,"error":"Parse error: EPL B command: unsupported bar code type \"J\" (Japanese Postnet)"}
```

| Parameter  | Default | Description                            |
|------------|---------|----------------------------------------|
| `language` | auto    | Force `zpl`/`epl`/`tspl`/`cpcl`/`dpl` (else detect) |
| `dpmm`     | 8       | Dots per mm (feeds ZPL `^MU` units)    |

### Format label source via HTTP

Pretty-print the source: one command per line, `^XA` blocks indented, CRLF
normalized, blank runs collapsed. Binary payloads (`^FD` data, `GW`/`BITMAP`
graphics) pass through byte-for-byte, so formatted source renders
pixel-identically (verified by sha256 on real corpus labels).

```bash
curl -X POST http://localhost:8080/format \
  -d '^XA^CF0,60^FO50,50^FDHello^FS^XZ'
# ^XA
#   ^CF0,60
#   ^FO50,50
#   ^FDHello
# ^FS
# ^XZ
```

| Parameter  | Default | Description                            |
|------------|---------|----------------------------------------|
| `language` | auto    | Force `zpl`/`epl`/`tspl`/`cpcl`/`dpl` (else detect) |

---

## Library Usage

Use the following dependency in `Cargo.toml` for the current library,
including the [job integrity API](tutorials/rust-library.md#check-the-entire-print-job).

```toml
[dependencies]
labelize = "1.16.3"
```

### Parse and render a label

One call detects the language, parses, resolves the canvas and encodes —
see the [Rust tutorial](tutorials/rust-library.md) for the full guide
(composable parse/render path, canvas control, PDF, `validate()` /
`format_source()` and error handling):

```rust
fn main() {
    let input = b"^XA^FO50,50^A0N,40,40^FDHello^FS^XZ";
    let out = labelize::render_png(input, labelize::RenderOptions::default()).unwrap();
    std::fs::write("output.png", out.bytes).unwrap();
}
```

Use [`TextOptions` with PNG or PDF](tutorials/rust-library.md#unicode-text)
to enable Unicode mode for a single job.

### Render to PDF

```rust
use std::io::Cursor;
use labelize::{detect_language, parse_labels, Renderer, DrawerOptions, encode_pdf};

fn main() {
    let input = b"^XA^FO50,50^A0N,40,40^FDHello^FS^XZ";
    let labels = parse_labels(detect_language(input), input, 8).unwrap();

    let opts = DrawerOptions::default();
    let renderer = Renderer::new();

    // Render to image
    let mut png_buf = Cursor::new(Vec::new());
    renderer.draw_label_as_png(&labels[0], &mut png_buf, opts.clone()).unwrap();

    let img = image::load_from_memory(&png_buf.into_inner()).unwrap().to_rgba8();

    // Encode as PDF
    let mut pdf_buf = Cursor::new(Vec::new());
    encode_pdf(&img, &opts, &mut pdf_buf).unwrap();
    std::fs::write("output.pdf", pdf_buf.into_inner()).unwrap();
}
```

---

## Language reference

The [ZPL command matrix](ZPL_COMMANDS_REFERENCE.md) is the canonical command
reference. The [repository README](../README.md) summarizes the other supported
languages. For detailed rendering behavior and reference evidence, use the
[documentation index](README.md#develop-and-verify).

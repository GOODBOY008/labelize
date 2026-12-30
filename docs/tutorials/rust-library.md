# Tutorial: Rust Library

[All tutorials](README.md) · [Documentation index](../README.md)

Use Labelize as a crate when the caller is already Rust — a batch converter,
a print spooler, an HTTP endpoint of your own, or a test harness that must
assert on rendered labels.

## 1. Add the dependency

Use a current stable Rust toolchain. Cargo selects the edition for each crate
independently, so a Rust 2021 application can depend on this Rust 2024 library.
[Rust Edition Guide](https://doc.rust-lang.org/edition-guide/editions/index.html)

```sh
cargo add labelize
```

The default library renders all five printer languages to PNG or raster PDF.
Enable `vector` for searchable PDF or scaled PNG output. The
[Rust API reference](https://docs.rs/labelize) lists the optional features.

## 2. One call: `render_png` / `render_pdf`

`render_png` and `render_pdf` detect the language, choose the canvas size and
encode the first label. The result also tells you how many labels the input contains.

```rust
use labelize::{render_png, RenderOptions};

let input = b"^XA^FO50,50^A0N,40,40^FDHello^FS^XZ";

let out = render_png(input, RenderOptions::default())?;
// out.language == Language::Zpl (auto-detected)
// out.labels  == 1             (total labels in the input)
// out.bytes   — PNG file bytes
std::fs::write("output.png", out.bytes)?;
```

`render_pdf` takes the same arguments and returns PDF bytes. Use
`RenderOptions` for language, canvas size, resolution and antialiasing.
PNG previews smooth text and graphics by default. Set `antialias: false` for
monochrome PNG. Barcodes and QR codes stay binary in both modes.

```rust
use labelize::{render_pdf, Language, RenderOptions};

let opts = RenderOptions {
    language: Some(Language::Epl), // None = auto-detect
    width_mm: Some(100.0),         // None = label-declared, else 102×152
    height_mm: Some(62.0),
    dpmm: 12,
    antialias: false,
};
let out = render_pdf(epl_bytes, opts)?;
```

Errors are a single `LabelizeError`: `Parse` variants are user-input
problems, everything else is engine-side — the same split the built-in HTTP
service maps to 400 vs 500.

### Unicode text

Use `TextOptions::unicode()` for [multilingual font fallback](../LANGUAGES.md#unicode-text)
on one job. The default is printer mode. For UTF-8 ZPL, include `^CI28`.

```rust
use labelize::{render_png_with_text_options, TextOptions};

let job = "^XA^CI28^FO20,20^A0N,32,32^FD商品：保温杯 A123^FS^XZ";
let text = TextOptions::unicode().with_locale("zh-Hans")?;
let png = render_png_with_text_options(
    job.as_bytes(), Default::default(), Default::default(), text.clone(),
)?;
std::fs::write("product.png", png.bytes)?;
```

`render_pdf_with_text_options` takes the same arguments. To process labels
individually, use `parse_labels_with_text_options(language, bytes, dpmm, text.clone())`
and `render_label_with_text_options(label, drawer, output, pdf, text.clone())`.
Clones share the immutable font data.

To add a local Japanese font and reject missing glyphs, supply your own
`fonts/ja.ttf` and use the following settings. A registry can serve many jobs.

```rust
use labelize::{FontRegistry, MissingGlyphPolicy, TextOptions};

let fonts = FontRegistry::builder()
    .with_embedded_fonts()
    .register_bytes("japanese", std::fs::read("fonts/ja.ttf")?, &["ja"])?
    .build()?;
let text = TextOptions::unicode()
    .with_locale("ja")?
    .with_font_registry(fonts)
    .with_missing_glyph_policy(MissingGlyphPolicy::Error);
```

For a [family-specific override](../LANGUAGES.md#labelary-international-fonts),
register the default and regional variants in the same registry.

```rust
use labelize::{FontFamily, FontRegistry, TextOptions};

let fonts = FontRegistry::builder()
    .with_embedded_fonts()
    .register_family_bytes(FontFamily::Cjk, "jp",
        std::fs::read("output/noto/NotoSansCJKjp-Regular.otf")?, &[])?
    .register_family_bytes(FontFamily::Cjk, "sc",
        std::fs::read("output/noto/NotoSansCJKsc-Regular.otf")?, &["zh-CN", "zh-Hans"])?
    .build()?;
let text = TextOptions::unicode().with_font_registry(fonts).with_locale("zh-CN")?;
```

### Render a filled printer template

Load a Studio export with `PrintTemplate::load`, then call `fill` with
`TemplateValues` for each label. Pass the returned printer bytes directly to
`render_png` or `render_pdf`. [Complete Rust example](../PRINT_TEMPLATES.md#rust-sdk)

## 3. The composable path: detect → parse → render

Use `parse_labels` to inspect elements, iterate through a batch or render into
your own writer. It accepts ZPL, EPL, TSPL/TSC, CPCL and DPL.

```rust
use std::io::Cursor;
use labelize::{detect_language, parse_labels, DrawerOptions, Renderer};

let input = b"^XA^FO50,50^A0N,40,40^FDHello^FS^XZ";

let language = detect_language(input);

// Parse — one input can contain several labels (^XA…^XZ repeated, ^PQ
// quantities), so you always get a Vec.
let labels = parse_labels(language, input, 8)?;

// Render + encode — pixels go straight into any `impl Write`.
let renderer = Renderer::new();
let mut buf = Cursor::new(Vec::new());
renderer
    .draw_label_as_png(&labels[0], &mut buf, DrawerOptions::default())?;
std::fs::write("output.png", buf.into_inner())?;
```

When you already know the language, skip the sniff:

```rust
use labelize::{parse_labels, Language};

let labels = parse_labels(Language::Tspl, tspl_bytes, 8)?;
```

For language-specific settings, use the corresponding parser directly. For
example, `ZplParser::parse_with_options` accepts `ZplParseOptions`.

### Prepare a complete print job

Call `labelize::job::prepare` for job boundaries, media and copy handling.
The [standalone client](../../e2e/job/src/main.rs) uses the library with default
features disabled. No HTTP server is required.

```rust
use labelize::job::{prepare, JobOptions, Source};

let bytes = b"N\nq384\nQ256,24\nLO16,16,80,24\nP1\n";
let job = prepare(bytes, &JobOptions::default())?;
let page = &job.pages()[0];
assert_eq!(page.geometry().size(), (384, 256));
assert_eq!(page.geometry().width_source, Source::Declared);
```

Pages are ordered and numbered from one. Quantity expansion, where supported,
has already happened. Use `geometry().drawer_options(false)` for a monochrome
canvas, and validate a scaled PNG with `output_size(scale)` before allocating it.
Select `Framing::Complete` for delivery, `Preview` for permissive editing and
`Compatible` to preserve the older desktop framing behavior.

The two configured axes are independent fallbacks in `MediaPolicy::Follow`.
In `Fixed` they override both axes without scaling content. An isolated malformed
EPL media declaration can be ignored only in this mode. Check `job.diagnostics()`
and obtain confirmation for warnings before delivering a file. Diagnostic byte
ranges start at zero and exclude the end offset. For reproducible previews
and retries, set `clock_unix_ms` to the same UTC timestamp on each call.
The virtual clock remains live when this field is omitted. `MediaPolicy::Compatible` keeps
the previous desktop behavior for EPL. Existing file APIs retain their defaults.

Both `prepare` and `prepare_with_report` reject the whole job if a ZPL PDF417
field would be omitted for lack of capacity. This includes fields resolved
on recall and fields on an otherwise empty label. Handle `job.invalid` using
the first affected page and the original byte range when available. This
rule also applies in preview and compatible job modes. Direct rendering
functions such as `render_png` keep their existing behavior. For a barcode
that encodes successfully but lies outside the paper, `prepare_with_report`
still returns layout findings.

### Expand declared quantities

When you need one page per physical copy, opt in when preparing the job.
The usual functions preserve the existing one-page-per-format behavior
outside ZPL. Both policies expand ZPL `^PQ` exactly once.

```rust
use labelize::job::{prepare_with_integrity_and_copies, AnalysisTarget, CopyPolicy, JobOptions};

let verified = prepare_with_integrity_and_copies(
    b"N\nq384\nQ256,24\nLO16,16,80,24\nP2,3\n",
    &JobOptions::default(), &AnalysisTarget::default(), CopyPolicy::Declared,
)?;
let pages = verified.prepared().pages();
assert_eq!(pages.len(), 6);
assert_eq!((pages[3].format, pages[3].copy, pages[3].copies), (1, 4, 6));
assert_eq!((pages[3].batch().sets, pages[3].batch().copies_per_set), (2, 3));
# Ok::<(), labelize::job::IntegrityError>(())
```

The parser reads quantities at print boundaries, including TSPL `PRINT`,
CPCL header quantity and DPL `Q`. Identical copies share the source range
and label data. Limits apply to the total page count. A rejected job returns
no prefix. Check the integrity and layout reports before delivering any page.

For [EPL stored forms](../LANGUAGES.md#epl), `P3,2` or `PA3,2` with
`C0,4,N,+1,"Lot"` and an answer of `0099` gives `0099` twice, `0100`
twice and `0101` twice. Copies within one set share the label. A counter
outside its declared width rejects the job. Supply resolved labels for
other unsupported counter-driven repeats. Set `JobOptions::clock_unix_ms`
to freeze the starting UTC time for repeatable previews in all five languages.

### Inspect content before export

Use `prepare_with_report` to check the actual content on both fixed and
automatic paper. Choose the target of the final export, including
antialiasing, output mode and scale. Preview zoom can be different.

```rust
use labelize::job::{prepare_with_report, AnalysisTarget, JobOptions, MediaPolicy};

let options = JobOptions {
    media: MediaPolicy::Fixed,
    width_mm: 60.,
    height_mm: 40.,
    ..Default::default()
};
let input = b"N\nq640\nQ320,24\nLO10,10,80,24\nP1\n";
let checked = prepare_with_report(input, &options, &AnalysisTarget::default())?;
let report = checked.report();
assert_eq!(report.version, 2);
assert_eq!(report.summary.warnings, 0);
assert_eq!(report.pages[0].findings[0].code, "media.size_difference");
assert_eq!(checked.prepared().pages()[0].geometry().size(), (480, 320));
```

At 8 dots/mm the rectangle fits. Adding
`B520,30,0,1,2,2,50,N,"A123"` before `P1` moves an entire barcode
outside the page. The two images look identical. Only the second report
has `content.outside` and `summary.outside_barcodes == 1`.

| Finding | Meaning |
| --- | --- |
| `media.size_difference` | The fixed sheet is smaller than declared and the content fits. This is informational. |
| `media.clipped` | Some ink lies on each side of the printable boundary. |
| `content.outside` | No ink from this object lies inside the printable area. |
| `media.clip_risk` | The layout crosses a boundary but the extent of the loss is uncertain. |
| `media.invalid_ignored` | A specific invalid declaration was ignored. Inspect its source range and excerpt. |

Page and element numbers start at one. The bounds and clip window use
signed dot coordinates with exclusive right and bottom edges, even for
scaled output. Captions are separate from barcode symbols. These checks
describe paper clipping. They cannot verify scanner readability or detect
all cases where another field overprints a symbol.

Use `checked.report()` for all findings, including independent media warnings.
The prepared pages retain their parser diagnostics for existing consumers.
Counts cover every finding, including any omitted examples. The default
limits are 64 details per page and 1 MiB of diagnostic details per job.
When required declarations cannot fit, `limit.exceeded` asks the caller to
split the job. Editing with `Framing::Preview` leaves `complete` false.
Run strict preparation before delivery and handle `JobError` separately.
The application decides how to show warnings and obtain confirmation.

### Check the entire print job

Use `prepare_with_integrity` to match requested copies to the pages produced
and inspect PDF417 capacity losses before committing output. This opt-in
API requires complete framing for previews too. It keeps the layout report
at version 2. The separate version 3 integrity report describes fields that
never reached layout as well as symbols outside the paper.

```rust
use labelize::job::{prepare_with_integrity, AnalysisTarget, JobOptions};

let data = b"^XA^FO1,1^GB40,40,5^FS^B7N,5,2,3,3,Y^FD123456789012345^FS^PQ2^XZ";
let checked = prepare_with_integrity(data, &JobOptions::default(), &AnalysisTarget::default())?;
let facts = checked.report();
assert_eq!((facts.expected_pages, facts.actual_pages), (2, 2));
assert_eq!((facts.capacity_fields, facts.missing_barcodes), (1, 2));
assert_eq!(facts.pages[1].omissions[0].reason, "barcode.capacity");
assert_eq!(checked.layout().summary.outside_barcodes, 0);
# Ok::<(), labelize::job::IntegrityError>(())
```

A barcode that the printer would skip can disappear before layout. For
example, a CPCL Code 128 command with ratio 5 produces no bars. The job
APIs reject that print buffer with `job.invalid`, including the page and
original command range. No earlier page is returned, even when the damaged
label also contains text. Discarded buffers do not count. Ordinary file
conversion keeps its existing behavior.

Only offer an approximate preview if you can explain the missing barcodes.
Use both reports before deciding whether to proceed. `details_complete`
can be false when ordinary layout examples were summarized. The limits
are shared between both reports. Missing mandatory evidence fails the
job with `limit.exceeded`. The existing `prepare` and `prepare_with_report`
interfaces reject capacity loss even when the label has other visible ink.

If capacity loss leaves a blank page, `IntegrityError.error.code` is
`job.page_loss`. Check `context.missing_pages` and `context.affected_copies`
for the loss and `error.bytes` for the first source field. A complete
input can still lose a page. The error returns no partial job. Formats,
pages and copies start at one. Ranges use zero-based original bytes with
an exclusive end. At a missing terminator the range is `len..len`, with
`context.format_start` and `context.expected_terminator` when known.

### Check printed barcode dots

Call `prepare_with_quality` with the same paper, clock, copies and rendering
settings as the final output. It parses once and retains both reports above.
Compare actual printer dots after composition to distinguish an overlap
from an overwritten module. A white background or another mark over an
already black bar can leave the entire symbol intact.

```rust
use labelize::job::{prepare_with_quality, AnalysisTarget, CopyPolicy, JobOptions, QualityFinding};

let data = b"N\nq384\nQ256,24\nB60,60,0,1,2,4,40,N,\"ABC123\"\nLO80,60,20,20\nP1\n";
let checked = prepare_with_quality(
    data, &JobOptions::default(), &AnalysisTarget::default(), CopyPolicy::Declared,
)?;
let report = checked.quality();
assert_eq!(report.damaged_barcodes, 1);
assert_eq!(report.missing_barcodes, 0);
let page = &report.pages[0];
assert!(matches!(&page.findings[0], QualityFinding::BarcodeOccluded(b)
    if b.changed_dots > 0 && b.intersection_dots == Some([80, 60, 100, 80])));
# Ok::<(), labelize::job::IntegrityError>(())
```

Quality counts include every physical copy. `damaged_barcodes` counts
each affected symbol once per page, including partially clipped symbols.
Whole missing symbols remain in `missing_barcodes`. For a paper cut, use
the layout report. For a composition problem, `bounds_dots` describes the
symbol and `affected_dots` encloses changed dots. `changed_dots` counts
the individual dots, which can have gaps. `intersection_dots` and
`other_element` are optional if a single overlapping object cannot be
identified. Element numbers start at one and refer to the prepared page.
A field's optional `bytes` range is half-open in the original input.
The analysis never needs to echo barcode data.

`checked_barcodes` counts placed symbols. `quiet_zones_checked` counts
visible symbols with known scanning margins. The check covers artwork
on this sheet, at printer resolution. It cannot certify a physical scan
or inspect a code already flattened into a bitmap. A caption loss,
intrusion into a quiet zone or uncertain grayscale conflict can merit a
review even when all data modules are intact. A returned report can have
warnings. The caller decides whether to proceed.

Layout, integrity and quality share the limits of 64 details per page
and 1 MiB of detail storage per job. An incomplete warning record fails
the check. Work across pages is capped at 256 × 1024 × 1024 dot visits,
1,000,000 candidate comparisons and 100,000 recorded objects. For
`limit.exceeded`, split the job or simplify the artwork. These extra
checks are opt-in for Rust callers.

If you maintain a client limited to page diagnostics or the layout v2
report, `prepare_with_layout_guard` keeps the selected framing and rejects
new composition or presentation findings with `job.invalid`. It can still
show incomplete editing previews. Always recheck with complete framing
before delivery.

## 4. Validate without rendering

Before you spend a render — or before you show a user an error — check the
source and get the exact parser failure. `validate` never fails; the outcome
travels in the report:

```rust
use labelize::{validate, Language};

let report = validate(b"N\nq812\nB10,10,0,J,2,4,80,B,\"oops\"\nP1\n", 8, None);

assert_eq!(report.language, Language::Epl); // auto-detected
assert!(!report.ok);
assert!(report.error.as_deref().unwrap().contains("unsupported bar code type"));

let ok = validate(b"^XA^FDHi^FS^XZ", 8, Some(Language::Zpl));
assert!(ok.ok && ok.labels == 1);
```

`ValidationReport` fields: `language`, `ok`, `labels` (label count), `error`
(`Some(msg)` when parsing failed). Passing `Some(language)` forces a parser
and skips detection; empty input reports `ok: true` with `labels: 0` —
"parses to nothing", not "invalid".

## 5. Format (pretty-print) label source

`format_source` reflows source one command per line — `^XA` blocks indented,
CRLF normalized, blank runs collapsed — without changing what renders:

```rust
use labelize::{format_source, Language};

let (language, formatted) = format_source(b"^XA^CF0,60^FO50,50^FDHello^FS^XZ", None);

assert_eq!(language, Language::Zpl);
assert_eq!(formatted, b"^XA\n  ^CF0,60\n  ^FO50,50\n  ^FDHello\n^FS\n^XZ\n");
```

The return is raw `Vec<u8>`, not `String`: binary payloads (`^FD` field
data, `GW`/`BITMAP` graphics) pass through byte-for-byte, and those are not
valid UTF-8. On real corpus labels the formatted source renders
pixel-identically (sha256-verified), so it is safe to expose as a
"beautify" feature. Formatting never fails and never rejects input.

## 6. Control the canvas with `DrawerOptions`

```rust
let options = DrawerOptions {
    label_width_mm: 101.6,     // default 101.6 (4")
    label_height_mm: 152.0,    // default 203.2 (8") — set to your stock size
    dpmm: 8,                   // 6 / 8 / 12 / 24
    enable_inverted_labels: true, // honor ^PO I (default true)
    antialias: true,           // PNG default. Use false for pure black and white
};
```

`DrawerOptions::with_defaults()` fills any zero field with the defaults —
handy when dimensions come from user input that may be unset
(`draw_label_as_png` applies it for you).

TSPL labels carry their own physical size (`SIZE 60 mm,30 mm`) in
[`LabelInfo`](../../src/elements/label_info.rs). The built-in CLI and HTTP
service prefer an explicit user size, then the label's declared one, then
the fallback — copy the pattern when dimensions are optional for you:

```rust
use labelize::{DEFAULT_LABEL_HEIGHT_MM, DEFAULT_LABEL_WIDTH_MM};

let label = &labels[0];
let options = DrawerOptions {
    label_width_mm: user_width.or(label.label_width_mm).unwrap_or(DEFAULT_LABEL_WIDTH_MM),
    label_height_mm: user_height.or(label.label_height_mm).unwrap_or(DEFAULT_LABEL_HEIGHT_MM),
    dpmm: 8,
    ..DrawerOptions::default()
};
```

## 7. PDF output

Use `render_pdf(input, RenderOptions::default())?` for a single raster page.
To preserve searchable text and combine labels into one PDF, enable `vector`.

```sh
cargo add labelize --features vector
```

```rust
use labelize::{render_pdf_with_output, OutputMode, OutputOptions, RenderOptions};

let job = concat!(
    "^XA^FO20,20^A0N,32,32^FDParcel A^FS^XZ",
    "^XA^FO20,20^A0N,32,32^FDParcel B^FS^XZ",
);
let output = OutputOptions {
    mode: OutputMode::Vector,
    all_pages: true,
    ..OutputOptions::default()
};
let pdf = render_pdf_with_output(job.as_bytes(), RenderOptions::default(), output)?;
std::fs::write("parcels.pdf", pdf.bytes)?;
```

Each label gets its own page. Ordinary text stays searchable, while embedded
images retain their source resolution. See [Vector output](../VECTOR_OUTPUT.md)
for scaling and raster fallback details.

## 8. Multiple labels per input

`^XA…^XZ` blocks repeat, and `^PQ` multiplies a single block into a print
quantity — both arrive as extra entries in the `Vec`:

```rust
let labels = parse_labels(language, input, 8)?;
for (i, label) in labels.iter().enumerate() {
    let mut buf = Cursor::new(Vec::new());
    renderer.draw_label_as_png(label, &mut buf, options.clone())?;
    std::fs::write(format!("label-{i}.png"), buf.into_inner())?;
}
```

## 9. Error handling

Two stages fail differently — keep them distinct in your messages, they map
to HTTP 400 vs 500 in the built-in service:

| Stage | Call | Error type |
|---|---|---|
| Any | `render_png` / `render_pdf` | `LabelizeError` — `Parse` variants are user-input, the rest engine-side |
| Parse | `parse_labels` | `LabelizeError::Parse(String)` — bad input, user's fault |
| Render | `draw_label_as_png` | `String` — low-level; the one-call API wraps this into `LabelizeError::Render` |
| Encode | `encode_pdf` / `encode_png` | `LabelizeError` |

`validate` sits outside the table: it converts parse failures into data, so
"what is wrong with this snippet" is a question you ask *before* rendering
instead of an `Err` you unpack after.

## 10. A complete, runnable example

From a checkout of the project, run the ZPL/EPL converter example to write a
PNG or PDF.

```bash
cargo run --example render_label -- testdata/labels/amazon.zpl out.png
```

Source: [`examples/render_label.rs`](../../examples/render_label.rs).

## 11. What's next

- Explore the modules — `parsers/` (ZPL/EPL/TSPL/CPCL/DPL), `elements/` (typed label
  elements), `drawers/renderer.rs` (rasterizer), `images/` (PNG/PDF encoders)
- [`docs/ZPL_COMMANDS_REFERENCE.md`](../ZPL_COMMANDS_REFERENCE.md) — the
  supported command matrix
- [HTTP service tutorial](http-service.md) — wrap this API in axum yourself,
  or reuse the built-in server (`/convert`, `/validate`, `/format`)

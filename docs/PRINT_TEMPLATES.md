# Fill an exported printer template

Labelize 1.13.0 and later fill Studio printer templates for **ZPL, EPL2,
TSPL/TSC, CPCL and DPL**. Export a printer template from Studio and supply
one JSON record of string values per label. Labelize returns a native
printer job that you can render to PNG or PDF. Keep the job as bytes through
printing and previewing so binary artwork survives.

| Where your application runs | Integration |
| --- | --- |
| Browser | Send the built-in example in the API console, then preview the filled label. |
| Shell script or batch job | Use the CLI to write a printer file, PNG or PDF. |
| Backend in any language | Call the HTTP service to fill the template, then post the returned bytes for a preview. |
| Rust application | Load the template once with the Rust SDK and reuse it across orders. |

The examples below use the [shipping template](../testdata/templates/printers/shipping.tpl.zpl)
and [sample order](../testdata/templates/first.json). Save them as
`shipping.tpl.zpl` and `order.json`. The sample label stock is 100 × 50 mm.

## Try in the API console

1. Open the **API** tab and choose **POST /template/fill**. The
   built-in request fills a small ZPL label with the order number `000123`.
   [Public API console](https://labelize.764629910.workers.dev/playground/#api)
2. Choose **Send request**. **Download printer job** saves `job.zpl` for this
   example. Other languages use their own extensions. These native
   printer files can include binary graphics.
3. Choose **Preview in /convert** to load the filled job and its printer
   language into the conversion request. Set the width, height and dpmm to
   match the stock and printer, select PNG or PDF, and send the request.
   For the built-in example, try 60 × 30 mm at 8 dpmm.

To use your own export, replace the sample JSON with the request described
below. You can paste it as text or upload the completed `request.json` file.
[Build the request](#http)

## CLI

`order.json` contains one object of string values. For example:

```json
{"order_no":"000123","product":"Thermal labels"}
```

```sh
labelize template fill shipping.tpl.zpl --data order.json -o order.zpl
labelize template render shipping.tpl.zpl --data order.json --dpmm 8 --width 100 --height 50 -o order.png
labelize template render shipping.tpl.zpl --data order.json --dpmm 8 --width 100 --height 50 -o order.pdf
```

Choose the export that matches the printer language, device fonts and printhead
resolution. Supply the physical dimensions of the stock when the native job
does not declare them. The preview uses the first label by default. Builds with
the `vector` feature also support `--mode vector`, including `--all-pages` for
a multipage PDF. The CLI replaces the destination only after the entire record
has been validated, rendered if requested, and written successfully.

For [multilingual previews](LANGUAGES.md#unicode-text), add
`--text-mode unicode` to `template render` or send the filled bytes to
`POST /convert?text_mode=unicode`. The CLI also accepts `--locale ja`,
`--strict-glyphs` and [`--font-config`](USAGE.md#custom-fonts). Preview
settings leave template validation and the printer job unchanged.
For Chinese or Japanese values in ZPL, export a named font
(`^A@`) with `^CI28`. Resident-font template fields reject characters above
U+00FF during fill, before the preview runs.

## HTTP

Start a build with the `serve` feature using `labelize serve`, or use the URL
of your Labelize deployment. Send one JSON object to `POST /template/fill`.
For `template_base64`, encode the original file bytes in standard Base64.
Each value is a string, including identifiers with leading zeros.

```sh
python3 - <<'PY' > request.json
import base64, json
from pathlib import Path
print(json.dumps({
    "language": "zpl",
    "template_base64": base64.b64encode(Path("shipping.tpl.zpl").read_bytes()).decode("ascii"),
    "values": json.loads(Path("order.json").read_text(encoding="utf-8")),
}))
PY

base_url=http://127.0.0.1:8080
curl --fail --show-error --silent "$base_url/template/fill" \
  -H 'Content-Type: application/json' --data-binary @request.json -o order.zpl
curl --fail --show-error --silent "$base_url/convert?output=png&width=100&height=50&dpmm=8" \
  -H 'Content-Type: application/zpl' --data-binary @order.zpl -o order.png
```

The first response is `application/octet-stream`, ready to send to the
printer. Its `Content-Disposition` header suggests a language-specific
filename such as `job.zpl` or `job.dpl`. To use that filename with curl,
replace `-o order.zpl` with `-OJ` and pass the downloaded file to `/convert`.
The second call previews that exact job as an 800 × 400 PNG.
For PDF, set `output=pdf` and save the result as `order.pdf`.
For other printers, set both the request's
`language` and the conversion media type, for example `dpl` and
`application/dpl`. The request JSON and the filled job each have a 2 MiB
limit. Invalid template or order data returns HTTP 400 with a
diagnostic. [HTTP API and status codes](API.md)

## Rust SDK

Use the SDK to fill orders in process. The [Node.js/WebAssembly example](../wasm/npm/README.md)
shows the equivalent call for JavaScript applications.

```rust
use labelize::{render_png, Language, PrintTemplate, RenderOptions, TemplateValues};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = std::fs::read("shipping.tpl.zpl")?;
    let template = PrintTemplate::load(Language::Zpl, &bytes)?;
    let order = TemplateValues::from([
        ("order_no".into(), "000123".into()),
        ("product".into(), "Thermal labels".into()),
    ]);
    let job = template.fill(&order)?;
    std::fs::write("order.zpl", &job)?;
    let options = RenderOptions {
        language: Some(Language::Zpl),
        dpmm: 8,
        width_mm: Some(100.0),
        height_mm: Some(50.0),
        ..Default::default()
    };
    std::fs::write("order.png", render_png(&job, options)?.bytes)?;
    Ok(())
}
```

1. **Load once.** `PrintTemplate` owns the native bytes, the ordered ranges
   that may be replaced, and the parsed literal/variable expressions. It
   checks directory boundaries and compiles the printer-specific options.
   `fields()` lists names in first-use order with their object numbers and uses.
2. **Fill each record.** Every occurrence of a name uses the same value.
   Expressions expand once, so braces in a business value stay literal.
   Each command encodes its field before fixed bytes and encoded ranges are
   joined in printer order. The immutable template can be shared across threads.
3. **Preview the filled job.** Pass the returned bytes to `render_png` or
   `render_pdf` with the export language and render options. The CLI follows
   this same path for raster and vector output.

`validate(&order)` returns every invalid occurrence, including its field
names, native kind, object number and reason. `fill` also validates. Errors
include missing keys, invalid retail check digits, unsupported characters and
barcode capacity limits. Extra order keys are ignored. Pass identifiers as
strings so that leading zeros survive.

## Plan native fields in Rust

Use `labelize::native` when writing a template from a design. Use
`PrintTemplate` to fill the resulting slots. The planner takes whole dots
and leaves field alignment, caption placement and choice of stock to the
caller. It never rewrites an existing job.

```rust
use labelize::{Language, PrintTemplate, TemplateValues, elements::field_orientation::FieldOrientation};
use labelize::native::{Barcode, InkBox, Media, Target};

let target = Target::new(Language::Cpcl, 8, 320)?;
let symbol = Barcode::Ean13.encode("5901234123457")?;
let kind = symbol.for_target(target);
let pitch = target.module(kind, 3, false)?;
let ink = InkBox {
    x: 97, y: 80, width: symbol.modules.width() * pitch, height: 80,
    orientation: FieldOrientation::Normal,
};
let plan = target.place(kind, ink, pitch)?;
assert_eq!((plan.ink.left, plan.ink.right), (97, 382));
assert_eq!((plan.with_quiet.left, plan.with_quiet.right), (64, 403));
let field = target.barcode(kind, ink, pitch, false)?;
let mut template = target.template(false)?;
template.push(1, kind.name(), field, Some("{{code}}"), "5901234123457")?;
// This example uses image 0.25 for the fixed background.
let canvas = image::GrayImage::from_pixel(480, 320, image::Luma([255]));
let bytes = template.finish(Media::Printer, &canvas)?;
let values = TemplateValues::from([("code".into(), "5901234123457".into())]);
let job = PrintTemplate::load(Language::Cpcl, &bytes)?.fill(&values)?;
assert!(job.ends_with(b"PRINT\r\n"));
let stock = Target::new(Language::Epl, 8, 256)?.page(384, Media::EplGap(24))?;
assert!(stock.start.contains("q384\r\nQ256,24"));
# Ok::<(), labelize::LabelizeError>(())
```

The top-left position is measured after rotation. Supply the unrotated ink
size including retail guards. Check both half-open rectangles returned by
`place`, especially near paper edges or on DPL's metric grid. A fixed
module width must be representable. Automatic sizing can choose a smaller
pitch. For TSPL, EPL, CPCL and DPL, `Target::template` chooses the device
charset. `TemplateWriter::push` validates the sample with the same field
encoder as `fill`. Pass `None` for a literal field. The writer accounts for
binary graphics before computing offsets. ZPL uses inline markers instead.
Use `Target::font` and `ResidentFont::measure` for resident text.

EPL gap stock requires a measured gap of 16–240 dots at 8 dots/mm or
18–240 at 12 dots/mm. The gap adds no pixels to the image. Choose
`Media::EplContinuous` for continuous stock. Its preview uses the
configured height and reports that approximation.

When binding PDF417, the encoder checks the actual data, columns and error
correction. Two strings of the same length can use different numbers of
codewords. A capacity error identifies the affected field before a job is
written. Validate each record even when the design sample fits.

### Measure and write the same encoded sample

Use `Symbol::measure_symbol` for a document image and
`Target::measure_symbol` for a printer command. Both take an unrotated
object size and the top left of the displayed object. Choose alignment
and measure the document font before calling the SDK. The native plan
adds guard bars, printer pitch constraints and device quantization.

```rust
use labelize::elements::field_orientation::FieldOrientation::Normal;
use labelize::{Language, native::{Align, Barcode, InkBox, ModuleSize, SymbolOptions, Target}};
let printer = Target::new_checked(Language::Dpl, 12, 1200)?;
let symbol = Barcode::Code128.encode_checked("ABC123")?;
let area = InkBox { x: 48, y: 80, width: 480, height: 180, orientation: Normal };
let options = SymbolOptions {
    module: ModuleSize::Dots(3),
    horizontal: Align::Center,
    caption: symbol.caption_space(24, 12),
    ..Default::default()
};
let measured = printer.measure_symbol(&symbol, area, options)?;
let plan = printer.plan_native_field(&symbol, area, options)?;
assert_eq!(measured, plan.measured);
assert_eq!(measured.layout.available_height, 150);
assert_eq!(measured.layout.caption.unwrap().y, 156);
# Ok::<(), labelize::native::DeviceIssue>(())
```

`ModuleSize::Automatic` selects the largest device pitch that fits.
`Dots` is exact. `Millimeters` rounds once to physical dots and then
requires that exact pitch. The command never substitutes a smaller manual
pitch. Inspect `layout.body`, `reserved` and `caption` in local dots,
`layout.ink` and `layout.with_quiet` on paper, and `placement.ink` after
the device has rounded its origin and bar height. A larger design reserve
does not enlarge the native quiet-zone probe.

Pass `plan.command` to `push_field_checked`. Emit a requested caption as a
separate line, using `ResidentFont::plan_line` or `Target::zpl_caption_checked`.
Always check the resulting template after binding the real values. An
unsupported native pitch can still work for verified fixed artwork. A
variable field must remain editable and retain its expression.

## Query the native writer

Use `Target::capabilities()` to populate a design inspector for a specific
language, resolution and page height. The result describes the installed
SDK. It does not probe the physical printer. Requery after a change of
engine or target. `Target::symbol_capabilities` returns the corresponding
entry for a single barcode family.

- Module widths are inclusive intervals in printer dots. Keep gaps between
  intervals, especially for DPL at 12 dots/mm. Check a fixed pitch with
  `Target::module`. An automatic pitch can round down.
- Quiet margins are in modules, ordered left, top, right and bottom before
  rotation. `Barcode::resolve_quiet(0)` selects the symmetric minimum.
- Angles are clockwise degrees. A supported rotation can still move a
  command origin or a required margin outside the available paper.
- Directory encodings and resident font support are separate. A UTF-8
  text field can require a specific device font. A valid ZPL font path
  describes a resource that the printer must already have.
- Page widths, continuous stock and measured gaps describe accepted
  commands. They do not guarantee paper sensing, usable height or
  successful layout. Keep the document editable when a target is unavailable.

Always bind the actual record. The binding error category distinguishes
missing data, empty barcode content, expansion limits and other rejected
values. Size and capacity depend on the encoded data. To localize a
`media.approximate` diagnostic, use `PreparedPage::media_reason` with the
zero-based diagnostic index. It identifies continuous feed, black marks,
signed offsets, automatic length extension or calibration. Keep the
original severity and use the diagnostic message as a fallback.

### Report a constraint without parsing its message

The checked writer methods return a `DeviceIssue`. Use its stable `code`,
`language`, `symbology`, `actual`, inclusive `minimum` and `maximum`, and
`unit` when available. Add the object and field identities at the call
site. The diagnostic `detail` is only for display.

```rust
use labelize::{Language, native::{Barcode, Target, Unit}};
let target = Target::new_checked(Language::Epl, 8, 320)?;
let issue = Barcode::Code128.resolve_quiet_checked(9).unwrap_err().at(target);
assert_eq!(issue.code, "barcode.quiet_too_small");
assert_eq!((issue.actual, issue.minimum, issue.unit),
           (Some(9), Some(10), Some(Unit::Modules)));
assert!(!issue.permits_fixed_artwork());
# Ok::<(), labelize::native::DeviceIssue>(())
```

Only `Disposition::FixedArtwork` permits trying the same fixed content as
artwork. Verify the result and preserve the symbol inventory. Reject invalid
inputs, writer failures and unknown dispositions. Never freeze a variable.

`Barcode::margin_policy()` separates the design reserve, original encoder
border and native inspection in modules. QR includes four modules in the
encoder image, which `Symbol::modules` trims. Code 128 checks both ends
along the scanning axis. Aztec reserves two modules in a design and has
no separate native quiet-zone check. The version 1 capabilities JSON is
unchanged. Serialize `SymbolCapabilities::margins` separately if needed.

After `prepare_with_intents`, read `NativePlacement::inspection` or
`SymbolEvidence::inspection` for the actual left, top, right and bottom
widths in physical dots. Artwork uses the supplied mask. Distinguish
`NotRequired`, `Unsupported`, `Checked`, `Intruded`, `Clipped` and `Failed`.
Clipping may accompany an intrusion. A missing check never proves clearance.
The original body and caption findings are independent.

## Keep field origins when exporting a design

For ZPL, start with `Target::zpl_template()`. Use `InkBox::locate` for a
local position, `Target::zpl_text` for an aligned line or block and
`Target::zpl_caption` for a separate readable line. Pass literal and
variable tokens to `template::encode_expression`. The writer checks the
sample and emits the expression. It writes the page setup, fixed bitmap,
character set, markers and terminator in printer order.

For any of the five languages, `TemplateWriter::push_field` accepts a
`FieldOrigin` with an object number and an expected rectangle. Call
`finish_with_origins` to keep both in memory. Send or save the bytes from
`as_bytes()`. A barcode and its caption can both belong to object 2 while
having separate field numbers 1 and 2. Reopening the ZPL file recovers the
field numbers only. A byte directory retains its object numbers. Neither
format persists the optional expected rectangle.

`PrintTemplate::bind` returns either the complete printer job and its
fields or located record problems. Each field has two half-open byte
ranges. `source.template_bytes` indexes the exact template file and
`bytes` indexes the filled job after escaping. A directory entry selects
the data alone. A ZPL entry spans the marker and command in the template,
and the replacement command in the job. Existing `validate` and `fill`
calls keep their original behavior.

To compare the actual ink with the design, convert the ordered bound fields
with `FieldConstraint::from` and pass them to
`job::prepare_with_field_layout` alongside the same bytes and output options.
Keep that map with the exact template, record, resolution and job. The
engine associates fields using parser command spans. An empty field or
ambiguous command can have no measured placement. A symbol outside its
design rectangle can still print intact. Check the returned job's layout
and quality evidence for clipping, quiet zones and damaged symbols.

## Check barcodes after composition

A fixed barcode may become part of a background image. If another layer
covers it, the final printer bytes can match those of a document in which
the barcode was hidden deliberately. Keep the original list of visible
symbols alongside the exact template, settings and bound record.

1. Assign a distinct `job::coverage::SymbolId` to each expected occurrence.
   Include physical page, format, copy and source identity. Equal values in
   different objects count separately. A caption belongs to its barcode.
2. Save the unobscured module mask of each flattened barcode in physical
   printer dots. Supply the actual rotation, inversion, required quiet
   rectangle and optional caption through `SymbolIntent`. Call
   `inspect_composition` on the completed grayscale surface. Use
   `reconcile` to check that every required occurrence has a result.
3. For a printer template, use `finish_with_origins`, bind the actual
   values, then call `PrintTemplate::bound_barcodes` with those fields.
   Supply the returned ranges, artwork masks and full inventory in
   `IntentMap` to `job::coverage::prepare_with_intents`. An object emitted
   as a native command needs only its command range. Render the prepared
   job returned by the check.
4. To inspect a fixed layer before binding, use a separate writer with
   only fixed records and the same background. `finish_fixed` returns a
   printable program and its native barcode ranges. Variable fields are
   rejected here. Repeat the complete check for each order.

`SymbolEvidence` reports changes to the body, caption and quiet zone
separately. The caption check compares the glyphs and the spaces inside
their ink bounds so that both erasure and solid overprinting are visible.
Object padding does not count as caption text.
`quiet_clipping` counts margin dots outside the page, while
`quiet_change` describes ink inside the available margin. These checks
compare specified dots and cannot certify a physical scan. With only a
printer file, `prepare_with_quality` can inspect recognized native
elements. It cannot recover design objects from an image.

## ZPL field markers

A Studio ZPL export places a marker on its own line, immediately before a
single native field. For example:

```text
^FXLabelize field text^FS
^FO20,20^A0N,30,30^FH^FD_49_44_3A_20{{order_no}}^FS
```

The marker supplies the field kind. After `^FH^FD`, `_HH` encodes one
literal UTF-8 byte in uppercase hex. `{{name}}` denotes a variable matching
`[A-Za-z_][A-Za-z_0-9]*`. The example prints `ID: 000123`. QR fields also
carry their native correction/input-mode prefix, such as `MA,`. Text blocks,
linear barcodes, captions and matrix symbols each apply the corresponding
printer rules. For example, a literal `^` in a value becomes `_5E` under
`^FH`. Use a Studio named-font export for text outside the resident font's
character range. [Example Studio ZPL export](../testdata/templates/printers/shipping.tpl.zpl)

## TSPL/TSC, EPL2, CPCL and DPL byte directories

The first line is `LABELIZE-TPL/1 <language> <charset>`. Directory lines
are ASCII with LF separators. Each subsequent row has six space-separated
fields: `offset length object kind codec parameters`. A blank line ends the
directory and the native job starts immediately afterward. For example:

```text
LABELIZE-TPL/1 tspl US-ASCII
20 12 1 text tspl -

TEXT 0,0,"3",0,1,1,"{{order_no}}"
PRINT 1
```

Offsets start at zero in the native body. Lengths are in bytes. Ranges must
be in order, nonempty, nonoverlapping and inside the body. Object numbers start
at one. Each range contains the same expression grammar as ZPL. Bytes outside
the ranges are copied verbatim, including graphics, line endings and fixed
text containing braces. The directory itself is removed from the printer job.

| Directory language | Charset | Codec names and native output |
| --- | --- | --- |
| `tspl` | `US-ASCII`, `UTF-8` | `tspl` escapes quotes in a quoted field. PDF417 uses `tspl-length` to write `L<count>,<data>`. Aztec uses `aztec-count` to write `<count>,<data>`. Both count encoded bytes. |
| `epl` | `US-ASCII` | `epl` escapes quotes and backslashes in quoted fields. |
| `cpcl` | `US-ASCII`, `UTF-8` | `line` is a single data line. Data Matrix uses `dm-line` to escape controls, literal underscores and terminator-like data. `pdf-line` and `aztec-line` reject the respective end markers. |
| `dpl` | `US-ASCII` | `line` writes a single data line. For Data Matrix and PDF417, `count4:<options>` writes four decimal digits counting both options and data, followed by those bytes. `dpl-aztec` prefixes four default option digits; earlier Aztec entries using `line` receive the same prefix. |

Linear kinds are `code128`, `code39`, `ean13`, `ean8`, `upca`, and `itf`;
their `-caption` variants print human-readable values. Retail symbols accept
the body or the complete value with a valid check digit. The symbol receives
the body and a caption receives the complete number. Matrix kinds are `qr`
(correction L/M/Q/H), `datamatrix` (square or rectangle), `pdf417` (columns
and correction joined by a comma, e.g. `3,2`) and `aztec`. For DPL counted
Data Matrix the options are `200` plus seven digits; for PDF417 they are `F`,
the correction digit (0–8) and six further digits. Ordinary text and the other kinds use `-` for
directory parameters. A UTF-8 profile can carry Chinese text such as
`保温杯` when the device has the selected font.

Supply literal text for a DPL `code128` slot. For example, the value `ABC`
produces the field bytes `BABC` so the printer preserves the leading `A`.
The filler also protects literal `&A` through `&G` from being read as
control sequences. Captions keep the original value. These rules apply
only to template fields. [Native DPL jobs](LANGUAGES.md#dpl) retain their
subset selectors and function codes.

The fixtures include two records per language and their expected native bytes.
The tests compare the Rust output with the expected jobs, render both forms at
8 and 12 dots/mm, and read the order number from the rendered labels.
[Shared templates and verification instructions](../testdata/templates/)

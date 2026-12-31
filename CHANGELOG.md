# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.16.8] - 2026-12-31

**Existing rendering calls need no changes.** Keep the same Rust, CLI,
`POST /convert`, Worker, WASM and Android calls and existing printer
templates. This release adds optional Rust SDK tools for planning labels
and explaining printer constraints.

### Plan a field before printing

- [Measure an encoded barcode](docs/PRINT_TEMPLATES.md#measure-and-write-the-same-encoded-sample)
  with `Target::measure_symbol` and write it with `Target::plan_native_field`.
  Compare the design with the printer's actual pitch, position, bar height
  and caption space. Automatic sizing can choose a smaller supported pitch.
  A manual width that the printer cannot represent returns an error.
- [Use structured errors](docs/PRINT_TEMPLATES.md#report-a-constraint-without-parsing-its-message)
  to display the value and its limits. For example, requesting nine quiet
  modules for Code 128 returns `barcode.quiet_too_small` with a minimum of
  ten. Zero still selects automatic spacing.

### Understand the finished label

- Read the design reserve, the encoder border and the sides examined in
  the finished job separately. Aztec reserves two modules in a design
  and needs no additional native quiet-zone check. Code 128 is checked
  along the scanning axis. QR includes its own four-module border.
- Inspect clipping and ink in the margin separately from damage to the
  barcode itself. The existing capabilities JSON and reports retain their
  format. Request the new details explicitly in Rust.

### Compatibility checks

Across 48 CLI and HTTP comparisons with v1.16.7, page sizes, pixels and
scans matched. The same Rust client produced identical PNG and PDF files,
both scanning as `A123`. Two sets of shipping templates produced the same
20 filled jobs and 40 PNGs in WASM.

[GitHub release](https://github.com/GOODBOY008/labelize/releases/tag/v1.16.8)

## [1.16.7] - 2026-12-31

**Existing rendering calls need no changes.** Keep the same Rust, CLI,
`POST /convert`, Worker, WASM and Android calls. Check printed values
and page counts if you previously expanded stored forms by hand or
compensated for missing fields. Existing printer templates keep their
file format.

### Stored forms, serial numbers and dates

- ZPL `^FN` assignments can precede `^XF` and populate multiple text or
  barcode positions. Updating a value removes the previous one. Stored
  settings such as `^CI` and `^PQ` apply on recall. A date and serial
  joined by `^FE` in the [sample](https://github.com/GOODBOY008/labelize/blob/v1.16.7/testdata/unit/zpl_syntax_clock.zpl)
  now scan as `20240229-007` instead of `@Y@m@d-007`.
- For a local comparison with Labelary, use `convert --zpl-fields labelary`
  or `POST /convert?zpl_fields=labelary`. The default stays `printer`.
  In the [four examples](https://github.com/GOODBOY008/labelize/tree/v1.16.7/testdata/syntax-display/fields), command order
  can leave a barcode empty or put literal date markers in its data.
  The examples also include ZPL that keeps the intended scans in both modes.
- Font A places ink in the first five dots of the six-dot cell. The
  correction follows the field rotation and keeps the same character pitch.
- EPL `FS` stores a form, `FR` retrieves it and `?` supplies its variables
  and counters. In the [picking label](https://github.com/GOODBOY008/labelize/blob/v1.16.7/testdata/unit/epl_syntax_codes.epl)
  the QR code changes from `ID:` to `ID:A21584` and Code 128 reads `A21584`.
  `P2,3` now ends its own preview page. With declared copies, `P` and
  `PA` advance a form counter between sets and keep all copies in a set
  identical. Invalid or incomplete forms can now return a parsing error.
- Date and time fields work in EPL, TSPL, CPCL and DPL text and barcodes.
  The [before and after examples](https://github.com/GOODBOY008/labelize/blob/v1.16.7/testdata/syntax-display/README.md)
  include leap days, midnight, month-end adjustments and scan results.

### Check barcodes in composed artwork with the Rust SDK

- Supply the original barcode masks to [inspect the completed page](docs/PRINT_TEMPLATES.md#check-barcodes-after-composition).
  The optional report separates changed bars or modules, missing symbols,
  clipped margins and damage to readable captions. Two copies of the same
  value can be checked independently.
- Use `TemplateWriter::finish_fixed` to check a fixed layer before
  binding. For each actual record, combine `PrintTemplate::bound_barcodes`
  and `job::coverage::prepare_with_intents` to check native barcodes and
  artwork together. The prepared job is available for rendering.
- A standalone printer file can still be rendered directly. Checking a
  barcode already flattened into an image requires its original mask.

### Compatibility checks

Across 48 CLI and HTTP cases outside the form and date corrections,
v1.16.6 and v1.16.7 produced the same page sizes, pixels and scans.
An unchanged Rust client rendered PNG and PDF with `A123` in both.
Two sets of shipping templates produced the same 20 filled jobs and
40 PNGs in WASM.

[GitHub release](https://github.com/GOODBOY008/labelize/releases/tag/v1.16.7)

## [1.16.6] - 2026-12-30

**Existing rendering calls need no changes.** Keep using the same Rust,
CLI, `POST /convert`, Worker, WASM and Android interfaces. Existing
templates still work without a companion file. The additions below are
optional Rust APIs.

### Write and inspect printer templates

- [Write a ZPL template](docs/PRINT_TEMPLATES.md#keep-field-origins-when-exporting-a-design)
  with inline fields, aligned text blocks, rotated content and separate
  barcode captions. The writer preserves the existing marker format.
- Use `PrintTemplate::bind` to locate each replacement in the original
  template and in the filled job. A barcode and its caption can share a
  design object while keeping separate field numbers. A standalone ZPL
  file retains field order only.
- Use `prepare_with_field_layout` to compare the printed area with a
  design rectangle. A longer value can extend beyond its box and still
  print intact. The existing quality report checks actual damage.
- [Query the writer](docs/PRINT_TEMPLATES.md#query-the-native-writer)
  for supported fonts, encodings, rotation, quiet zones, module widths
  and media gaps. Structured media reasons let applications localize
  warnings without interpreting the fallback text.

### Compatibility checks

The same 48 CLI and HTTP conversion cases produced matching page sizes,
rendered pixels and decoded values on 1.16.5 and 1.16.6. The same Rust
client rendered PNG and PDF on both versions, with both scans returning
`A123`. Across two sets of shipping templates, WASM produced the same
20 filled jobs and 40 PNGs.

[GitHub release](https://github.com/GOODBOY008/labelize/releases/tag/v1.16.6)

## [1.16.5] - 2026-12-30

**Existing rendering calls need no changes.** Keep using the same CLI,
`POST /convert`, Rust, Worker, WASM and Android calls. Check the position
of EPL labels if you adjusted them for 1.16.4. The new barcode checks
are opt-in for Rust callers and included in TCP capture.

### EPL output

- File conversion again uses the original horizontal coordinates by
  default, as in 1.16.3. With `q384` and `LO10,10,80,24` on a 60 mm
  canvas at 8 dots/mm, the left edge moves from x=58 to x=10. Android
  uses the file origin too. Low-level parsing, TCP capture and paper
  size selection retain their previous behavior.
- To keep the 1.16.4 centering, use `--epl-origin centered` on the CLI,
  `epl_origin=centered` on HTTP or the Worker, or `eplOrigin: "centered"`
  in WASM text options. In Rust, pass `EplOrigin::Centered` to the new
  `render_png_with_origin` or `render_pdf_with_origin` function.
- `b32,32,A,r,"A1234567"` now prints light Aztec modules on a dark
  background. In 1.16.4 the `r` option produced the same image as normal
  printing. Both versions scanned as `A1234567` in the test label.

### Inspect a print job before delivery

- Use [prepare_with_quality](docs/tutorials/rust-library.md#check-printed-barcode-dots)
  to check each printed copy for changed barcode dots, ink in the clear
  margin, obscured captions and approximate rendering of supported EPL
  options. The result includes the page, symbol, affected area and source
  byte range when available. Existing Rust report types are unchanged.
- In a CPCL sample, a graphic covered the last 46 dots of a 303-dot-wide
  Code 128 symbol. The new report identifies the damage. The printed
  layout is unchanged. With the graphic removed the symbol scans as
  `ABC123`. A clean report cannot guarantee that a scanner will read a
  physical label.
- The TCP printer now includes `quality` alongside the existing `analysis`
  in its preview history. A damaged symbol can still be previewed. If a
  required check exceeds its limit or a later page is invalid, capture
  rejects the entire job without exposing partial output.

[GitHub release](https://github.com/GOODBOY008/labelize/releases/tag/v1.16.5)

## [1.16.4] - 2026-12-29

**Existing rendering calls need no changes.** Keep the same `labelize convert`
command, `POST /convert` request, Rust rendering code, Worker, WASM or
Android call. Check saved layouts and scan retail labels again, especially
if you adjusted positions or digits to compensate for earlier output.
Applications that construct low-level Rust elements directly should check
the compatibility note below.

### Print jobs, copies and templates

- When a malformed barcode would disappear, the [job API](docs/tutorials/rust-library.md#check-the-entire-print-job)
  and the TCP printer can reject the whole job with `job.invalid`. In a
  three-label CPCL test, 1.16.3 accepted `BARCODE 128 2 5 60 30 80 ABC123`.
  Now the receiver identifies page 2 and the field's original byte range
  without delivering any pages. Changing the ratio code from 5 to 3
  delivers all three labels. The middle label scans as `ABC123`.
- To capture declared copies, add `--printer-declared-copies` to
  `labelize serve --printer-port 9100` or select `CopyPolicy::Declared`
  in the [Rust job API](docs/tutorials/rust-library.md#expand-declared-quantities).
  EPL `P2,3` and TSPL `PRINT 2,3` then produce six pages. CPCL header
  quantities and DPL `Q` are also honored. Excessive batches fail as a
  unit. Existing defaults stay the same. Both modes expand ZPL `^PQ` once.
- When binding a PDF417 template, Labelize checks the actual encoded
  record using the selected columns and error correction. For example,
  70 repetitions of `aA` exceed the one-column sample's capacity even
  though 140 uppercase `A` characters fit. The error identifies the field
  before writing a job. Use automatic columns or allocate more space.
- The new [Rust template planner](docs/PRINT_TEMPLATES.md#plan-native-fields-in-rust)
  exposes printer coordinates, quiet zones, resident font measurements and
  field commands. Re-export designs to use the updated placement. Existing
  printer files keep their original commands. A measured EPL gap stays
  outside the image. At 8 dots/mm, `q384` and `Q256,24` produce a
  384 × 256 job preview. Direct conversion keeps its configured canvas.

### Label layout, rotation and mirroring

Recheck print margins, stored templates and rotated stock. See the [before and after comparison](https://github.com/GOODBOY008/labelize/blob/v1.16.4/testdata/layout-display/README.md)
for page images, decoded values and reference sources.

- ZPL applies label home and shifts in order. `^FT` continues each missing
  axis from the actual field endpoint. Chained bitmap fields and `^GS`
  symbols use the last dot of each cell. `^PO` persists across formats.
  Saved formats reuse caller defaults at recall and apply `^PA` text
  settings in order, including Arabic shaping. `^FM` honors the first
  PDF417 or MicroPDF417 location, including exclusion.
- EPL `ZB` now turns the printed sheet 180°. Use `ZT` for an upright job.
  `N` retains the reference point and `R` resets the previous print width.
- The DPD UK sample prints the full `FR-EXP-0100-TST0` and `75T00` codes
  clear of the Service heading. Its Code 128 data matches the archived
  capture. EPL fonts 1–4 use a heavier face in tall cells without changing
  their pitch. The default plain zero keeps its outer stroke at narrow
  sizes and its white ink on black PDF backgrounds.
- TSPL applies `SHIFT` at print time. QR alignment keeps all nine `A12`
  symbols visible in the grid example, up from four. Centered PDF417 fields
  rotate counterclockwise and `U` can print a separate caption.
- CPCL accepts implicit axes in fields and binary headers, retains
  unshifted content on request and rotates scalable text between quarter turns.
- DPL reads adjacent system commands, retains physical offsets across unit
  changes and reflects selected records about their column. Rotated barcodes
  use their bottom-left pivot.
- Fixed-width text in EPL, TSPL, CPCL and DPL keeps the requested cell
  pitch across a line. This also removes a stray ink sliver at the edge
  of a rotated EPL parcel label.

### Graphics and images

Recheck labels with overlaid logos, negative space or tight borders.
Send binary downloads as bytes. The [comparison](https://github.com/GOODBOY008/labelize/blob/v1.16.4/testdata/graphic-display/README.md)
shows what changed on identical jobs.

- ZPL preserves the requested footprint of rounded boxes, circles and
  ellipses. Shape flags accept lowercase and surrounding spaces. A trailing
  `^FR` or `^LR` can affect a shape or recalled image before `^FS`.
  `^GF` and `~DG` read `:B64:` as well as `:Z64:`. `^ID` supports grouped deletes.
- TSPL `BITMAP` mode 0 now paints paper as well as ink. Use mode 1 to keep
  existing ink visible through white dots. The mirror flag on `DIRECTION`
  applies to the finished page. `BOX` uses an absolute radius. `DIAGONAL`
  and EPL `LS` accept reversed endpoints and axis-aligned strokes.
- EPL `GM`/`GG`/`GK` store, print and delete PCX files in a job. TSPL
  `DOWNLOAD`, `KILL`, `PUTPCX`, `PUTPNG` and monochrome `PUTBMP` use
  job-local images. Missing images now produce an error on recall.
- CPCL supports vertical bitmaps, inline PCX, graphic justification,
  `PATTERN` on boxes and straight lines, and `IMAGE XOR` on lines and
  prescaled text. `BOX` thickness 2 now draws three dots at native density.
- DPL `X` handles polygons and circles. `Y` recalls PCX and BMP graphics.
  `A1` toggles overlapping ink and `A2` restores transparent drawing.
- `GraphicFieldMode::Overwrite` now clears white dots.
  `GraphicBox::corner_rounding` values below zero encode an absolute outer
  radius. Values 0 through 8 keep the existing proportional scale.

### Text and font rendering

Preview tight labels again, especially text near a paper edge. The same
input can wrap, rotate or clip differently. A CPCL job with
`SCALE-TO-FIT`, `FG` or `CONCAT` that previously failed to parse can now render a label.

- ZPL `^A` inherits missing dimensions independently. `^A@` scales a
  named face proportionally when one dimension is supplied. OCR aliases,
  bitmap baselines and proportional P–V advances follow the selected cell.
- `^FB` accounts for indentation, repeated spaces and reverse paragraph
  order. `^TB` uses its own direction, line pitch and clipping. Automatic
  justification considers the resolved script. PDF search keeps the
  retained text across font changes, fitting and repeated impressions.
- EPL `A` includes the inter-character gap and supports reverse backgrounds
  and rotated Asian columns. At 203 dpi, 13 characters of font 3 need
  182 dots. A field starting at x = 640 on an 813-dot page clips its end.
- TSPL `BLOCK` supports explicit breaks, alignment and optional shrinking.
  `TEXT` and `BLOCK` share resident, emulation and point-size rules.
  CPCL honors bitmap sizes, magnification, spacing, bold, rotated alignment
  and fitted text. Font groups select a size that fits. `CONCAT` aligns
  mixed sizes as one line. DPL uses printhead-specific cells and a bottom-left pivot.
- Display text uses the selected printer code page. Send source bytes in
  that encoding. Barcode data, binary graphics and template escaping keep
  their existing handling. See [language examples](docs/LANGUAGES.md).

### ZPL Data Matrix

- Automatically sized ECC 200 fields with trailing spaces can now place the
  final space in ASCII. Both `^BXN,4,200` symbols on the GLS Denmark return
  label match the reference at 36×36 modules. They still scan as the same
  123 and 113 bytes, including every trailing space.
- Fixed-size ECC 200 fields with mixed-case text can now use different
  ASCII, C40 and Text segments. The Poste Italiane `^BXN,3,200,64,64`
  symbol matches the reference at the same size and position. It scans
  as the same 191 bytes before and after this change.

### Retail barcodes

Check any labels
that compensated for UPC-E compression or adjusted text around retail symbols.

- ZPL `^B9` now accepts the ten-digit manufacturer and product pair. Both
  `2300000451` and `02300000451` scan as `02345109`. Previously the first
  failed to render and the second scanned as `02304519`. The short input
  `234574` now prints check digit 9 and scans as `02345749`. Its previous
  parity failed decoding. Existing six-, seven-, eleven- and twelve-digit
  calls still work. Validate the product range before printing. With no
  trailing manufacturer zero, only products 00005 through 00009 fit.
  Labelize follows Labelary for out-of-range values in this case and
  raises a final product digit below 5 to 5. Use `^BU` to preserve a
  product that cannot be represented in UPC-E.
- ZPL `^BE`, `^B8` and `^BU` now print full-width digits below one- and
  two-dot modules. The compact twelve-dot guard layout in other languages
  keeps its existing digit widths. Above-bar EAN/UPC supplements, including
  `^BS`, place their digits closer to the bars and use OCR-B at larger
  module widths. The OCR-B transition now follows the print density.
- ZPL `^BU` and `^B9` honor the final check display flag on either side
  of the bars. `^BUN,80,Y,N,N^FD01234567890^FS` no longer prints the final
  5 and still scans as `012345678905`. Short numeric EAN, UPC and add-on
  data receive leading zeros. A complete eight-digit `^B9` is accepted
  with a recomputed check. Review [input lengths](docs/ZPL_COMMANDS_REFERENCE.md#barcodes)
  before sending longer identifiers.
- `^BR` types 7–10 use the retail bar height and origin with or without
  a secondary component. Type 8 accepts UPC-A input for compression.
  `^BRN,8,2^FD2300000451^FS` now renders and scans as `02345109`.
- EPL, TSPL and DPL accept complete, valid eight-digit UPC-E data.
  EPL `UE0` with `01234565` previously failed and now scans as `01234565`.
  The lower ends of add-on bars align with the primary guards in every
  orientation.

### Linear and postal barcodes

The same printer data and rendering calls work across the CLI, HTTP and
SDKs. These changes also apply to other printer languages that select the
same symbols in the shared barcode renderer.

- Code 11 captions include the check characters and triangular guards.
  Code 93 shows both guard boxes and honors the check display option.
  Codabar shows the selected start and stop letters. These changes affect
  the printed text only. The Code 93 and Codabar examples still scan as
  `12345ABC` and `123456`.
- ZPL `^BY3` now gives the five-digit POSTNET and eleven-digit PLANET examples
  widths of 219 and 429 dots, down from 251 and 491. Intelligent Mail uses
  small grouped tracking and routing digits aligned with the first bar.
- Plessey honors the requested wide-to-narrow ratio and prints a full
  transition bar before the reverse stop. With data `12345`, `^BY2,2` and
  `^BY2,3` now produce widths of 222 and 296 dots. Both previously used 294.
- Six-module captions preserve character spacing on wide bars and after
  rotation. ZPL `^BL` and `^BP` accept lowercase data. `^BK` uses the
  command's start and stop letters once even when the data includes them.
  MSI Mod 11 then Mod 10 (ZPL `^BM` mode D, CPCL `MSI1110`) now encodes
  `6` as `6106` instead of rejecting an intermediate check of 10.

### Barcode positioning in other languages

Preview existing jobs with hand-adjusted
positions or widths. [Language examples](docs/LANGUAGES.md)

- TSPL `BARCODE` honors the optional field alignment separately from the
  human-readable line. Both anchors account for rotation.
- CPCL linear widths include the final dot. At 8 dpmm with a 200 dpi
  header, width 1 now produces two-dot modules. Leave room for EAN/UPC
  quiet zones. `VBARCODE` reads up from the specified y coordinate.
  `CENTER`, `RIGHT` and `BARCODE-TEXT` now place the group and its label
  using the measured bar width. In direct rendering, a zero height or
  invalid ratio code suppresses the field. The job checks above reject
  the affected print buffer.
- DPL uses the rotated height to position linear barcodes from the bottom.
  The previously clipped rotation-2 EAN-13 sample now scans as `4006381333931`.

### ZPL fields and fonts

Rendering calls, paper dimensions and options stay the same. Labels that
compensate for clipping or adjust centred text by hand may need a fresh preview.

- `^XZ` completes a pending field even when the last `^FS` is missing.
  Jobs consisting only of that field now produce a label. The same rule
  applies before saving a format and before expanding serial numbers.
- Centred `^FB` lines count a trailing word space when it fits. An explicit
  `\&` ends the line without adding a space. The 60-dot `Centred` sample
  starts at x = 201 instead of 210. Its explicit-break version stays at 210.
- When a right or bottom anchor puts the start of a graphic or barcode
  outside the media, the field moves to the edge. The previously clipped
  `^BCN` and `^BXN` examples both scan as `1234`. Reverse advances can
  still extend off the label.
- `^ABN,33,21` gives font B a 27-dot advance. Font D uses the same regular
  outlines as C. Built-in bitmap magnification stops at 10× on each axis.
  In `^CF`, only the first character selects the face. `^CFB0,30` uses a
  height of 30, while `^CFB,0,30` specifies a width of 30.

### Rust code that builds or matches elements directly

This patch includes a source compatibility exception for exhaustive
literals and patterns of three public Rust structs. Code that sends
printer bytes to a renderer can keep its existing calls.

- For [LabelPosition](docs/RENDERING_NOTES.md#low-level-rust-positions)
  and [TextFlow](docs/ARCHITECTURE.md#constructing-text-elements-in-rust),
  add `..Default::default()` to an exhaustive literal to keep the defaults.
- For [BarcodeUca](docs/ARCHITECTURE.md#constructing-barcode-elements-in-rust),
  add `check_digit: true` to keep showing the check digit.
- In exhaustive patterns for these structs, bind the new fields or add
  `..`. Code inspecting parsed elements can also see multiple text runs
  for mixed-width Asian fields and a separate text element for explicit
  CPCL captions. Postal `BarcodeSymbol::ratio` describes pitch in modules.

[GitHub release](https://github.com/GOODBOY008/labelize/releases/tag/v1.16.4)

## [1.16.3] - 2026-12-28

**Existing label rendering calls need no changes.** Keep using
`labelize convert`, `POST /convert`, the Worker, or the Rust, WASM and Android
rendering APIs with the same options and paper defaults. Check labels that
compensate for the ZPL positioning and barcode issues below. The Rust
compatibility note at the end applies only to code that constructs or
destructures rendering elements directly.

### Print job checks and network previews

- The optional [Rust job API](docs/tutorials/rust-library.md#check-the-entire-print-job)
  adds `job::prepare_with_integrity`. It returns the prepared job, the existing
  layout report and a separate integrity report. Check input completeness,
  expected and actual page order, copies and missing symbols before delivery.
  The existing `job::prepare` and `job::prepare_with_report` still reject a
  PDF417 capacity loss, even when other content remains.
- The [network printer](docs/USAGE.md#network-printer) can now preview a
  label with a capacity-limited PDF417 if each affected page still has
  visible content. Check `warnings` and `integrity` on the capture. One source
  field printed twice counts as two missing symbols. The totals distinguish
  barcodes outside the paper from barcodes the encoder could not fit.
- If capacity loss leaves a blank page, the entire job fails. A four-page
  example with two copies of the middle label reports pages 2 and 3 missing.
  The new API returns `job.page_loss`. The server preserves `job.invalid` for
  earlier clients and exposes the specific code in `integrity.code`. For
  automatic sizing, try `^B7N,5,2,,,Y` in place of `^B7N,5,2,3,3,Y`.
  In the test job this restores all four pages and the PDF417 payloads.
- Incomplete ZPL, EPL, TSPL, CPCL and DPL jobs now identify the original
  byte range and the affected page when known. Missing terminators point
  to the end of the input. The new API also identifies the open format
  and the expected terminator. Split large jobs if required evidence
  cannot fit the diagnostic limits.

These checks apply to print jobs. Direct conversion still follows the
supplied instructions and can omit an oversized barcode. Earlier Studio
hosts using the updated engine reject PDF417 capacity loss. Reviewing a
missing barcode requires both a v3-capable Studio host and a compatible
engine. This release does not update the Studio application.

### ZPL rendering fixes

All seven reported 4 × 2 inch jobs still produce one 813 × 407 PNG at
8 dpmm. The content within the page changes.

- Right justification from `^FO`, `^FT` or `^FW` now positions text, barcodes
  and graphics. `^FO` uses the displayed width and `^FT` follows the rotated
  baseline. Right-justified `^FPR` uses the measured character advances and
  spacing. The sample Code 128 and Data Matrix fields retain `1234` and
  `DATA` when scanned in isolation.
  [#210](https://github.com/GOODBOY008/labelize/issues/210),
  [#216](https://github.com/GOODBOY008/labelize/issues/216)
- Stacked GS1 DataBar data rows have their full height. With a two-dot
  module, the reported `^BR` kinds 3, 4 and 6 grow from 6, 10 and 10 dots
  to 26, 138 and 142 dots. Isolated scans before and after return
  `01234567890128` for kinds 3 and 4 and `0123456789012` for kind 6.
  [#211](https://github.com/GOODBOY008/labelize/issues/211)
- Font 0 no longer draws stripes through the first letter at certain sizes,
  including the H in `^A0N,96,75^FDHello`.
  [#212](https://github.com/GOODBOY008/labelize/issues/212)
- `^FT` aligns the short bars of `^BE`, `^B8`, `^BU` and `^B9` with the
  baseline. Guards extend 13 dots past it. UPC-A also extends the bars
  for the number system and check digit. Allow one more dot of clearance
  for ZPL EAN-13, EAN-8 and UPC-A, including fields placed with `^FO`.
  The sample EAN-13 and UPC-A still scan as `1234567890128` and
  `123456789012`. Other languages keep their previous bar geometry.
  [#213](https://github.com/GOODBOY008/labelize/issues/213)
- `^GS` aligns the ink to the symbol cell and uses a 26-dot advance per
  24-dot matrix. Inverted `^FB` blocks reserve all requested lines,
  including unused ones.
  [#214](https://github.com/GOODBOY008/labelize/issues/214),
  [#215](https://github.com/GOODBOY008/labelize/issues/215)

### Rust code that builds rendering elements

This note concerns four low-level Rust types. Code passing ZPL or other
printer data to `render_png` or `render_pdf` needs no edits.

Exhaustive
[`LabelPosition`](https://github.com/GOODBOY008/labelize/blob/v1.16.3/src/elements/label_position.rs) literals need
`right_anchored: false` to keep the previous left anchor. Destructuring
patterns can add `..`. Construction with `..Default::default()` still works.
When building [`BarcodeEan13WithData`](https://github.com/GOODBOY008/labelize/blob/v1.16.3/src/elements/barcode_ean13.rs),
[`BarcodeEan8WithData`](https://github.com/GOODBOY008/labelize/blob/v1.16.3/src/elements/barcode_ean8.rs) or
[`BarcodeUcaWithData`](https://github.com/GOODBOY008/labelize/blob/v1.16.3/src/elements/barcode_upca.rs) directly, add
`guards: Default::default()` to retain the previous 12-dot guards.
For ZPL geometry use [`RetailGuards`](https://github.com/GOODBOY008/labelize/blob/v1.16.3/src/elements/barcode_info.rs)
with `height: 13` and `extend_upca_digits: true`. The standalone
`encode` functions keep their existing signatures and defaults.

[GitHub release](https://github.com/GOODBOY008/labelize/releases/tag/v1.16.3)

## [1.16.2] - 2026-12-27

**If you capture network print jobs or use the Rust job API, upgrade to
prevent silent omissions of ZPL PDF417 barcodes.** Direct PNG and PDF
rendering keeps the same behavior. Existing `labelize convert`,
`POST /convert` and SDK rendering calls need no changes.

### What happens when a PDF417 barcode does not fit

A ZPL `^B7` field can exceed its configured rows and columns. In 1.16.1,
a captured label could keep its text but lose the barcode. A label containing
only that barcode could disappear along with all its copies.

For example, a three-label job with two copies of the middle label should
produce four pages. If the middle label contains only a PDF417 that cannot
fit, 1.16.1 could report success with two pages. In 1.16.2, the network
printer records one error and publishes no preview for that job. It also
withholds partial previews if PNG encoding fails.

The Rust functions `job::prepare` and `job::prepare_with_report` now reject
the entire job with `job.invalid` when the barcode would be omitted. This
includes preview and compatible job modes. Use the first affected page and
the original field's byte range to locate the problem.

### How to correct the label

For automatic sizing, change `^B7N,5,2,3,3,Y` to `^B7N,5,2,,,Y` or choose
dimensions that fit the payload. In the four-page example, automatic sizing
restores all four pages. Verify the page count and scan the output before
resending. Direct rendering still follows the supplied printer commands
and can omit an oversized symbol.

[Network printer](docs/USAGE.md#network-printer) ·
[Rust job preparation](docs/tutorials/rust-library.md#prepare-a-complete-print-job) ·
[GitHub release](https://github.com/GOODBOY008/labelize/releases/tag/v1.16.2)

## [1.16.1] - 2026-12-27

Labelize 1.16.1 improves barcode accuracy across ZPL, EPL, TSPL, CPCL and DPL.
**If you render labels to PNG or PDF, you can upgrade without changing
your `labelize convert` commands, `POST /convert` requests or SDK calls.**

### What can change when you scan a label

Check a sample if your labels use GS1 check digits or Code 128 controls. The same
input can now produce different scan results.

| Input | 1.16.0 | 1.16.1 |
| --- | --- | --- |
| ZPL `^BC` mode D with `(00)123456789012345670` | `00123456789012345670` | `00123456789012345675` |
| TSPL `128M` with `!1051234!100AB` | `!1051234!100AB` | `1234AB` |
| Raw DPL Code 128 with `ABC` | `ABC` | `BC` |

ZPL corrects the GS1 check digit. TSPL interprets `!105` and `!100` as code set
switches.

**Raw DPL Code 128** treats a leading `A`, `B` or `C` as a code set selector. Use
`BABC` to encode the literal text `ABC`. For
[DPL templates](docs/PRINT_TEMPLATES.md), keep passing `ABC`. Labelize handles
the selector.

### What changes in the preview

- **ZPL PDF417 (`^B7`)** can disappear if the data exceeds the specified rows and
  columns, even when the rest of the label renders. Use automatic sizing or allow
  more rows or columns.
- **EAN and UPC** labels have improved digit spacing, rotated captions and
  two- or five-digit supplements. **MSI** respects the configured bar width ratio.
- **QR codes** preserve manual segments, binary data and structured append
  information. **Aztec Runes** now render as 11 × 11 symbols.
- **EPL Code 93** and **CPCL `CODABAR16`** now render.
- Scaled PNG previews use less temporary memory when drawing groups of barcodes.

On [seven ZPL test labels](https://github.com/GOODBOY008/labelize/pull/205),
**94 of 94** barcodes matched the reference scan data, up from **66 of 94**. We
checked raster PNGs, vector-mode PNGs and PDFs rendered with PDFium.

### Installation and links

For Homebrew on macOS or x86_64 Linux, use
`brew install goodboy008/labelize/labelize`. See the
[installation guide](docs/USAGE.md#from-homebrew-macoslinux).

For Rust code that constructs or destructures barcode structs directly, or relies
on `skill::ElementType` variants or their numeric values, see the
[low-level type changes](https://github.com/GOODBOY008/labelize/blob/v1.16.1/CHANGELOG.md#rust-sdk-migration).

[Language guide](docs/LANGUAGES.md) ·
[GitHub release](https://github.com/GOODBOY008/labelize/releases/tag/v1.16.1) ·
[Compare with v1.16.0](https://github.com/GOODBOY008/labelize/compare/v1.16.0...v1.16.1) ·
[Checksums](https://github.com/GOODBOY008/labelize/releases/download/v1.16.1/checksums.txt)

<details>
<summary>Build provenance</summary>

The [tag workflow](https://github.com/GOODBOY008/labelize/actions/runs/52047457643)
produced the Linux, Windows, Apple Silicon, Android and WebAssembly archives. The
Intel Mac binary was cross-compiled on Apple Silicon from
[the same tagged source](https://github.com/GOODBOY008/labelize/commit/ba30725ec90566bc2f75fea1bc6613e5b55d5f06)
with locked dependencies and tested under Rosetta. It passed the same 94 barcode
checks for each output mode. All six archives are covered by `checksums.txt`.

</details>

## [1.16.0] - 2026-12-25

### Added

- Inspect physical clipping before export with
  [`job::prepare_with_report`](docs/tutorials/rust-library.md#inspect-content-before-export).
  Distinguish smaller paper with intact content from clipped, missing or
  uncertain objects. Review barcode symbols separately from their captions.
- View per-page findings in the optional [network printer](docs/USAGE.md#network-printer)
  and its JSON history. Counts include omitted examples. History now charges
  diagnostic metadata against its byte limit.

### Fixed

- Report every ignored EPL media declaration on the affected page, even
  after a later correction. Locate incomplete pages and truncated graphic
  data in the original job. Existing file and HTTP conversion defaults
  remain unchanged.

## [1.15.0] - 2026-12-24

### Added

- Prepare complete printer jobs in an embedded Rust application with
  [`labelize::job::prepare`](docs/tutorials/rust-library.md#prepare-a-complete-print-job).
  Inspect ordered pages, copies, media sources and warnings. Choose fixed paper
  or follow the job, apply resource limits and pin the virtual clock for retries.


- Receive raw printer jobs over TCP with `labelize serve --printer-port 9100`
  and preview recent labels and ZPL `^PQ` copies at `/printer`. The optional
  [network printer](docs/USAGE.md#network-printer) accepts all five languages,
  binds both ports to loopback by default and keeps a bounded history in memory.

### Fixed

- Network previews honor EPL `q` and `Q` without including the gap in the image.
  Approximate media handling is visible in the page and JSON. File conversion
  and `/convert` retain their previous sizing behavior.
- Interrupted connections and unfinished labels fail the capture as a whole.

### Changed

- Organize visual comparison reports by suite and language, preserve exact
  limits and invalidate interrupted reports.

## [1.14.0] - 2026-12-13

### Added

- Opt in to Unicode text rendering across ZPL, EPL, TSPL, CPCL and DPL.
  Select a locale, register fonts per job and report missing glyphs with
  strict validation. Printer mode remains the default.
- Support Labelary's ZPL font aliases `N`, `J` and `L`. The
  [optional Noto pack](docs/LANGUAGES.md#labelary-international-fonts)
  supplies sans, CJK and Arabic outlines. ZPL selects the family directly
  in the default Printer mode. Unicode mode selects regional
  glyphs for Simplified Chinese, Traditional Chinese, Hong Kong, Japanese
  and Korean text without changing ordinary font 0 fields.
- Render and validate labels in the hosted Playground with a browser
  Web Worker. During startup or if the worker is unavailable, the editor
  uses the existing HTTP endpoints. Live preview waits for IME composition
  to finish and skips superseded edits.

### Changed

- PNG previews now smooth text, circles, ellipses, rounded corners and
  diagonal lines by default. Barcodes and QR codes keep black and white
  modules. Use `--no-antialias` in the CLI or `antialias=false` over HTTP
  for monochrome printing. PDF defaults are unchanged.
- ZPL font 0 now draws Latin letters and digits with calibrated Roboto
  Flex 3.200. Roboto Condensed Bold 3.008 preserves spacing and other
  glyphs. Release packages include both font licenses. Users with a suitable
  commercial license can [supply Helvetica Neue Condensed Bold](docs/LANGUAGES.md#zpl-font-0)
  for the closest match in our Labelary comparison.
- Rust callers using a `FontResources` struct literal can add
  `..Default::default()` to initialize the new `family` and
  `calibrated_latin` fields.

### Fixed

- Improve ZPL QR segmentation, error correction and placement at `^FT`
  anchors. Match Labelary's C40 encoding for eligible uppercase Data
  Matrix identifiers without increasing the selected symbol size.
- Correct UPC-E parity for number system 1, guard height and rotated
  digit placement. Apply ZPL `^LT` and `^LS` to UPC-E fields.
- Clip DPL fields that extend above the page while keeping their bottom
  edges at the specified coordinates.

## [1.13.1] - 2026-12-11

### Fixed

- Build the Linux x86-64 GNU archive and the official container from the same
  Debian Bookworm binary. The release workflow runs the uploaded archive on
  Debian 12 and 13 and checks its PNG and searchable vector PDF before
  publishing the GitHub release and updating Homebrew.
- Preserve single-byte ZPL MaxiCode field data and handle UTF-8 according
  to the active character set. Raster and vector output share the staggered
  hexagonal grid, finder rings and physical dimensions across print densities.
- Decode literal backslash separators and black row fills in inline `^GFA`
  and downloaded `~DG` graphics.
- Correct CPCL line endpoints, thickness and inverse drawing order, and honor
  zero and signed QR and PDF417 module sizes. Correct EPL line compositing
  and the polarity and byte boundaries of `GW` graphics.
- Give filled printer-job downloads a filename matching the printer language
  in the native HTTP service and Worker.

### Added

- Preview filled printer templates in the playground and browse the project
  website and documentation center.

### Changed

- Rust callers constructing `MaxicodeWithData` with a struct literal must
  supply the new `appearance` field. Use `appearance: Default::default()`
  for the previous circular rendering. The ZPL parser selects hexagonal
  modules automatically.

## [1.13.0] - 2026-11-26

### Added

- **Printer template filling**: compile templates exported by Labelize Studio
  and fill named fields from string records in ZPL, EPL, TSPL, CPCL and DPL.
  The Rust API, `labelize template` CLI, native HTTP service, WASM/Worker and
  playground share the same implementation. Download native printer jobs or
  preview the exact filled bytes, with field validation and atomic CLI output.
- **Additional barcode support**: render TSPL EAN-8, UPC-A, interleaved 2 of 5
  and quoted or counted Aztec symbols, plus CPCL ECC 200 Data Matrix blocks.
- **DPL image recall**: render volatile downloaded images referenced by `Y`
  records.
- **Chinese text support**: render named Chinese bitmap fonts in device cells
  and decode declared GBK, CP936 and GB18030 text fields. Distribute the
  embedded font's copyright and OFL license with platform packages.

### Fixed

- Honor QR field orientation consistently in raster and vector output.
- Decode literal escapes in quoted EPL fields and preserve literal
  backslashes and multiline quote boundaries in TSPL text.
- Preserve counted PDF417 and Aztec payload boundaries, embedded line endings
  and incomplete data when formatting TSPL source.
- Preserve CPCL Data Matrix escape bytes and option precedence, and keep
  populated CPCL Aztec printer bytes intact during previews.
- Separate DPL Aztec record options from payload bytes and honor the
  declared on-wire byte count.
- Preserve CP936 and legacy named-font glyph coverage and keep mixed Chinese
  and mathematical glyphs on one searchable PDF line.

### Changed

- Update `clap`, `qrcode`, `write-fonts` and the Cargo dependency lockfile while
  retaining the compatible `bwipp-rs` pin.
- Expand the language reference and embedded playground guides, including
  template workflows for the CLI, HTTP API and Rust SDK.
- Exercise Windows release binaries in pull requests and run the complete
  vector PDF corpus on branch pushes.

## [1.12.1] - 2026-11-23

### Added

- Render 16 additional ZPL barcode commands, including Code 93, Codablock,
  MicroPDF417, GS1 DataBar and USPS postal symbols.
- ZPL formats can use downloaded bitmap and TrueType fonts, linked fallback
  fonts, bounded text blocks (`^TB`), field references (`^FE`), printer clocks
  (`^FC`) and serial fields (`^SN` and `^SF`).
- ZPL jobs can change command prefixes and parameter delimiters with `^CC`,
  `^CT` and `^CD`. `^MCN` retains the printed background for later formats.

### Changed

- **Rust SDK compatibility.** Code that constructs `FieldBlock`, `FontInfo`,
  `FieldInfo` or `RecalledFieldData` with explicit field lists needs the new
  fields. For example, use `max_height: None` for an unconstrained
  `FieldBlock`. Construct `VirtualPrinter` through `new()` or `default()`.
  Exhaustive matches on `LabelElement` must handle `RasterLabel`,
  `BarcodeSymbol` and `BarcodeSymbolConfig`.
- `^PQq,p,r` now produces `q` labels in total. The third parameter groups
  consecutive copies of each serial value. For example, `^PQ3,0,2` produces
  three labels, down from six in 1.12.0.
- The crate builds with the Rust 2024 edition. The crates.io README and
  Rust SDK guide now include examples for parsing and rendering labels.

### Fixed

- Decode ASCII-hex ZPL graphics containing spaces, tabs and line breaks,
  including compressed runs and repeated rows.
- Preserve the logical reading order of reverse field-block text in searchable
  vector PDFs and exclude truncated text from search results.
- Recognize ZPL `^B0` as the Aztec alias of `^BO`.
- Correct `^IM` to draw stored graphics, and `^IS` to save the completed
  label bitmap with its print flag, for recall using `^IL`, `^IM` or `^XG`.
- Parse `^A@` as orientation, height, width and font filename; retain omitted
  filenames and use the configured fallback for unavailable fonts.
- Preserve all counted `^GFB` bytes, including command prefixes and transport
  whitespace, during parsing and formatting. Reject truncated payloads and
  unsupported `^GFC` compression instead of silently producing broken images.

## [1.12.0] - 2026-11-12

### Added

- **Complete ZPL print jobs**. Rust callers can use
  `ZplParser::parse_with_options` to read per-label `^PW` and `^LL` dimensions,
  require matching `^XA` and `^XZ` commands, and limit the number of labels
  before expanding copies. The existing `parse` method retains its canvas
  and format framing defaults.

### Fixed

- Reject `^PQ` quantities whose expanded count overflows the parser's supported range.

## [1.11.0] - 2026-11-11

### Added

- **ZPL `^FP` field parameters**: horizontal character spacing, upright
  right-to-left text and upright vertical text share the raster/vector layout.
  Matches the measured Labelary field reset and spacing behavior, including
  signed horizontal gaps and ignored vertical gaps. See
  [reference measurements and limits](docs/RENDERING_NOTES.md#field-parameters).

- **Vector PDF and scalable PNG** (opt-in `vector` feature): shared text and
  barcode layout, subset fonts with Unicode mapping, searchable text and
  multipage PDFs via krilla. PNG scaling changes output resolution without
  reinterpreting printer coordinates. Original bitmap data, inversions/XOR,
  and text/barcode overlap use explicit local image regions. Available through
  Rust, CLI, HTTP, WASM/Worker, playground and Android; raster output remains
  the default. See [output options and limits](docs/VECTOR_OUTPUT.md).

- **Playground documentation and API console** (#123, #124) add searchable
  guides with runnable label examples, an interactive HTTP request console,
  an OpenAPI specification, and inline PNG and PDF previews.

### Changed

- **Playground workspace** (#125) uses Tabler and keeps editor and request
  drafts as users move between the Playground, API, and Documentation views.
- **Desktop app links** point to Labelize Studio, including its installers
  and upgrade guide. The system print queue is still named Labelize Printer.
- **Rust text fields** carry direction and spacing through `TextFlow`. Code
  that constructs `TextField` or `FieldInfo` with struct literals must supply
  `flow` or `text_flow`, respectively. Use `TextFlow::default()` for ordinary
  horizontal text with zero extra spacing.
- **Dependencies** update `lopdf` to 0.47 and refresh `flate2` in the lockfile.

### Fixed

- **ZPL Font A character spacing** (#133) uses the five-dot glyph body to
  choose horizontal magnification and includes the natural gap in the final
  advance. `^AAN,36,20` now advances 24 dots per character instead of 18.
- **CPCL and DPL parser/formatter correctness**: preserve counted binary
  graphics and barcode fields, payload whitespace, and subsequent commands.
  CPCL now accepts full graphics command names, inline/scalable `MULTILINE`
  text and blank rows; physical coordinate units no longer resize resident
  fonts. DPL now handles hexadecimal one-field `Tnn` terminators, counted
  `W1C`/`Z`/`U` fields, scalable-font data, rotation and multipliers, and
  independent horizontal/vertical box border thicknesses.
  Short records and malformed graphics return errors instead of panicking.
  QR binary segments honor byte counts even when the payload contains commas.
  Literal ECC 200 rendering preserves raw bytes; unsupported DPL DataMatrix
  qualities, unequal module dimensions, QR hex input and structured append
  now report errors instead of silently producing a different symbol.
- **TSPL `BITMAP` hex-text input** (#108): decode a complete line containing
  exactly two hex digits per declared byte (spaces/tabs optional), and
  preserve it when formatting. Short, odd, overlong and mixed payloads
  retain the raw binary byte cursor, including ASCII-looking binary and
  embedded line endings. Polarity remains 0 = black, verified against
  TSC's published cell grid; no missing bytes are invented.

## [1.10.0] - 2026-10-28

### Added

- **Reverse rendering (image → ZPL/TSPL)** — the inverse of the render
  pipeline: binarize a raster (composited over white, Rec.601 luminance
  below a configurable threshold = ink) and emit it 1:1, one dot per pixel.
  Library: `image_to_zpl` (a `^FO0,0^GFA` hex graphic field, one line per
  bitmap row, split at Zebra’s 99999-byte field limit), `image_to_tspl`
  (`SIZE` + raw `BITMAP` in TSC polarity,
  declaring its own canvas), `zpl_from_image_bytes`/`tspl_from_image_bytes`
  for encoded input, and a `labelize encode` CLI subcommand. The TSPL
  result is raw bytes because the BITMAP payload is binary. Also exposed
  end to end: `POST /encode` on the HTTP server and the Cloudflare Worker
  (`?dpmm&threshold&language=zpl|tspl`, mirrored by the wasm export
  `lz_encode`), plus a playground **Image → Code** button (ZPL loads into
  the editor with the canvas sized to the image; TSPL downloads as a
  file). The generated code round-trips pixel-identically through the
  forward pipeline — pinned by `tests/e2e_reverse.rs` (library), a
  real-server `tests/e2e_http_encode.rs` (axum, `--features serve`) and
  the HTTP e2e script's encode→convert byte-identity checks. Input dimensions
  are checked before pixel decoding (16 Mi pixels / 32000 dots per side).
  Native and worker endpoints reject invalid options consistently, and the
  playground preserves the image’s exact dimensions and resolution.

- **DPL support (fifth language)** — Datamax-O'Neil (Honeywell) label
  formats. `<STX>L` … `E`/`X` formats with 15-byte record headers and the
  bottom-left home position (a new language-neutral
  `LabelPosition.from_bottom` anchor the renderer resolves against the
  canvas): bitmap fonts 0-8 with base-25 multipliers, the smooth font 9
  point table, scalable `S`/`U` size fields, Code 128 / 39 (+HIBC) /
  UCC-EAN 128 / UPC-A/E / EAN-13/8 / I2of5 (+mod-10) with the
  uppercase-HRI convention, QR auto/manual payloads, PDF-417, DataMatrix,
  MaxiCode (fixed-field form), Aztec, and `X` line/box records. Metric
  mode, `C`/`R` offsets and the `T` terminator command included. Wired
  through every surface like CPCL. Golden tests use the renderer baseline
  for the synthetic fixtures plus a real-provenance corpus: the CPCL side
  adds the three MIT-licensed labels from Labelixa's example collection
  (referenced against labelixa's CPCL renderer), the DPL side adds the
  manual's Appendix B samples (referenced against the hosted Evolabel
  layout view, the only server-side DPL renderer found). Provenance and
  honest cross-engine distances: docs/TEST_CORPUS.md#cpcl-and-dpl.

- **CPCL support (fourth language)** — Zebra's mobile-printer language
  (QL/MZ series). `! {offset} {hdpi} {vdpi} {height} {qty}` sessions with
  `PRINT`/`END`/`ABORT` terminators; resident fonts 0-7 with `SETMAG`,
  `SCALE-TEXT` + `ROTATE`, `ML` blocks, `LEFT`/`CENTER`/`RIGHT`
  justification, 1-D barcodes (128, UCCEAN128, 39 family, UPC-A/E,
  EAN-13/8, I2of5) with `BARCODE-TEXT` HRI, QR / PDF-417 / MaxiCode /
  Aztec, `BOX` / `LINE` / `INVERSE-LINE`, and counted `EG`/`CG` graphics.
  Wired through every surface: `Language::Cpcl` + content sniffing,
  CLI `-f cpcl` / `.cpcl` files, HTTP `application/cpcl`, the wasm
  bindings, the Worker, and the playground (selector, CPCL showcase
  sample, validate/format badges). Golden tests reference labelixa's CPCL
  renderer where it covers the commands and the renderer baseline
  otherwise (EPL/TSPL convention; see docs/DIFF_THRESHOLDS.md).

- **Playground SEO landing page** — the hosted playground ships real search
  metadata: keyword-rich `<title>`/`description`, canonical URL, Open Graph /
  Twitter cards, `WebApplication` + `FAQPage` JSON-LD, a `<noscript>` pitch
  for non-JS visitors and a new collapsible **About · FAQ** panel (EN/中文)
  with the feature list, API endpoints and repository links. All wording
  covers the full five-language engine (ZPL, EPL, TSPL, CPCL, DPL). The
  server and worker now also serve `/robots.txt` and `/sitemap.xml`.
- **`LABELIZE_PUBLIC_BASE_URL`** — canonical origin of the hosted playground
  (baked into canonical/OG/JSON-LD URLs and echoed by robots/sitemap). After
  attaching a custom domain, set it (worker: `PUBLIC_BASE_URL` var, also
  uncommented in `wrangler.toml`) so search engines consolidate on the domain
  and the workers.dev HTML page 301-redirects there.

### Changed

- **Playground layout and physical sizes** — refreshed the responsive
  light/dark layout, added editor line numbers and full-label preview fitting,
  and moved Labelary comparison into the top toolbar. Width, height, and
  millimetre/inch controls stay visible alongside presets; existing share
  links retain their physical dimensions.
- **Dependency maintenance** — upgraded `lopdf` from 0.45 to 0.46 and
  refreshed the Cargo dependency lockfile.
- **Worker deployment** — engine changes now trigger playground worker
  redeployment automatically.

### Fixed

- **ZPL field-block overflow** — oversized words wrap at character boundaries
  and excess lines overprint the final line slot, matching Labelary. Rotated
  fields retain all overflow ink, and compositing preserves overlapping text.
- **Crate publishing metadata** — keep the five supported language keywords
  within crates.io's five-keyword limit.

## [1.9.0] - 2026-10-21

### Added

- **`POST /validate` + `POST /format` APIs** — the HTTP server (and the
  Cloudflare Worker mirror) gain two language-aware endpoints:
  `/validate` syntax-checks label source without rendering (JSON report:
  detected `language`, `ok`, `labels`, and the exact parse `error`),
  `/format` pretty-prints it one command per line with `^XA` blocks
  indented. Both take an optional `?language=zpl|epl|tspl` and auto-detect
  otherwise; unknown values are a 400.
- **Source formatters (core + SDK)** — `labelize::format_source()` and the
  wasm exports `lz_validate()` / `lz_format()` bring the same capabilities
  to library and `@goodboy008/labelize-wasm` users, so SDK callers can
  surface the real parser error (JSON report) instead of guessing from a
  thrown string. Formatters never fail and never touch binary payloads
  (`^FD` data, `GW`/`BITMAP` graphics): formatting real corpus labels
  (dpduk.epl, dpdpl.zpl, dhl_express.zpl, tspl_graphics.tspl) renders
  pixel-identically (sha256-verified).
- **Playground: syntax badge + Format button** — the editor header shows a
  live `ZPL · syntax OK · 1 label` (or the parser error) badge driven by
  `POST /validate`, and a Format button reflows the editor via
  `POST /format`. While the user owns the content and has not pinned the
  format selector by hand, the detected language keeps the selector in
  sync so pasted EPL/TSPL renders with the right engine.
- **Playground: per-format demos** — switching the Format selector
  (ZPL/EPL/TSPL) now auto-loads a demo label for the newly selected language
  while the editor still holds content the user never typed; any manual edit
  is never replaced. The Samples menu gains an "EPL showcase" label
  demonstrating text fonts, `X` boxes, `LO` lines and Code 39 / Code 128
  barcodes with human-readable lines.
- **One-call render API** — `labelize::render_png` / `render_pdf` with
  `RenderOptions` and a `Rendered { language, labels, bytes }` result:
  language detection, first-label selection, dimension fallback
  (user size > label-declared size > 102×152 mm) and PNG/PDF encoding in a
  single call returning one `LabelizeError` (parse = user input, rest =
  engine-side). The HTTP `/convert` handler and the wasm render path now go
  through it instead of re-implementing the glue; outputs verified
  byte-identical (sha256) across ZPL/EPL/TSPL, PDF, custom sizes and
  antialias before/after.
- **`serde` feature** — opt-in `Serialize` for `Language` and
  `ValidationReport` (lowercase wire names, `error` omitted when `None`),
  so HTTP layers and SDK consumers share one wire shape; the server drops
  its mirror response struct.

### Changed

- **Dependency maintenance** — Docker base image `rust` 1.99.0-bookworm →
  1.99.1-bookworm; `tokio` 1.53.2 → 1.53.3 and `sha2` minor/patch bump
  (dependabot group).

### Docs

- **README: icon-only logo** — the wordmark above the `# Labelize` heading
  duplicated the brand name; README (and the npm package README) now show
  the new icon-only `docs/logo-icon.svg` crop instead.
- **Rust tutorial rewritten** (`docs/tutorials/rust-library.md`) — front-door
  API (`detect_language`/`parse_labels`), new sections for `validate()` and
  `format_source()`, canvas fallback pattern, multi-label loops, and a
  stage/error-type table; every snippet compile- and run-verified. The
  `docs/USAGE.md` library quickstart now uses the same front door and links
  to the tutorial.

### Fixed

- **TSPL: `DMATRIX` rendered a giant black slab** — the `x#` module-size
  option was parsed but discarded, and the symbol-area `height` argument
  (e.g. the `180` in `DMATRIX 560,540,180,180,x5,"…"`) leaked into the
  module scale, drawing 180-px modules that covered the label as a solid
  black block. `x#` now sets the module size in dots per the TSC TSPL
  manual (omitted → 4, calibrated from the manual's result figure), the
  advisory area no longer feeds geometry, and the previously unused `c#`
  escape char, `a#` rectangle shape, and manual `row,col` ordering are
  wired through. Verified round-trip: the rendered symbols decode back to
  the exact content with rxing (22×22 and 32×32 ECC200 cases from the
  TE210 capture). `labelixa` returns blank for every `DMATRIX`, so the
  calibration rests on the manual + its figure alone (documented in
  `docs/TSPL_BASELINES.md`).
- **ZPL: lowercase single-letter parameters (issue #104)** — real-world
  labels using lowercase orientation values (`^FWr`, `^BCr`, `^A0r`) were
  silently rendered as normal orientation. Single-letter parameter parsing
  (orientation letters in `^FW`/`^BC`/`^A`/etc., Y/N booleans, `^FB`
  justification, `^BC` mode) is now case-insensitive, matching Zebra
  printers and Labelary (verified pixel-identical against Labelary
  references).
- **wasm crate test module** — `wasm/src/lib.rs` tests had not compiled
  since the crate moved into `wasm/` (stale `include_str!` path) and an
  earlier refactor removed the `render_payload` helper the tests called;
  both restored, 12 tests green again.
- **EPL `GW` boundary logic deduplicated** — the graphic-data span scan
  lives in one place (`gw_span`) shared by the parser and the new
  formatter, so the two can never disagree about where binary data ends.

## [1.8.1] - 2026-10-16

### Changed

- **CI maintenance** — bumped GitHub Actions workflows (actions/checkout 5→7,
  docker/build-push-action 6→7, docker/metadata-action 5→6,
  peter-evans/repository-dispatch 3→4, softprops/action-gh-release 2→3) and
  the `proptest` dev-dependency.

### Fixed

- **Font-0 symbol ink calibration (issue #78)** — since the Roboto Condensed
  substitution (v1.7.0), font-0 punctuation and operators (`-` `–` `—` `+` `=`
  `<` `>` `%` `{` `|` `}` `~` `±` `×` `÷` `…` `‰` `°` `_` …) rendered visibly
  narrower than Labelary while keeping the calibrated advance, leaving a gap
  after every symbol (`EMB- 812`). The renderer now stretches (or shrinks)
  each calibrated glyph horizontally and shifts it — including a vertical
  correction for glyphs like `_` and the dashes that sat too high — so the
  pen-relative ink matches probe-measured Labelary extents
  (`tuning::FONT0_INK_TARGETS`; the embedded font files are untouched).
  `©` now renders as the same small superscript Labelary draws for `®`, and
  ASCII quotes `'` `` ` `` `"` draw as the curly `’` `‘` `“` shapes Labelary
  substitutes (`tuning::font0_shape_glyph`). The en/em dash advances were
  re-probed directly (Labelary advances the whole dash family uniformly at
  0.9 × cell height) — the old model-derived deltas were off by +0.28/−0.08 em,
  shifting every character after an en dash. Corpus effect vs Labelary:
  34 labels improved (best: correiosbr 3.67% → 3.47%, dpdpl 3.83% → 3.76%),
  none regressed beyond quantisation noise.

## [1.8.0] - 2026-10-13

### Changed

- **Per-language parser architecture (TSPL-ready)** — `src/parsers/` is now
  organized as self-contained per-language module trees (`parsers/zpl/`,
  `parsers/epl/`) instead of flat `*_parser.rs` files. ZPL-only knowledge
  moved out of the shared pipeline: ^CI charset tables
  (`parsers/zpl/charsets.rs`; `labelize::encodings` remains as a compat
  alias), ^MU measurement units, Zebra font matrices and designator
  resolution (`parsers/zpl/zebra_fonts.rs`), ^BQ ^FD payload conventions
  (`parsers/zpl/qr_payload.rs`), and ^FN/^XF stored-format resolution
  (`parsers/zpl/stored_formats.rs`; `elements/stored_format.rs` keeps the IR
  structs only). Old import paths (`parsers::zpl_parser`,
  `parsers::epl_parser`, `parsers::virtual_printer`,
  `parsers::command_utils`, `parsers::fs`) remain available as compat
  re-export shims.
- **`FontInfo` resolves rendering class at parse time** — new fields `face`
  (`FontFace`: which embedded TTF plus the substitute's calibration),
  `advance_mult`, `dedot_zero`, all set by the producing parser. The
  renderer no longer matches on ZPL font designator strings; Zebra font
  metrics live exclusively in `parsers/zpl/zebra_fonts.rs`. `FontInfo`
  itself no longer carries the Zebra size-derivation methods
  (`with_adjusted_sizes` etc. moved parser-side — the v1.7.x inherent-method
  forms are kept as compat delegates on `FontInfo`, so existing calls
  compile unchanged). *(semver-strict: breaking
  for consumers constructing `FontInfo` directly; shipping in the next
  minor per project convention.)*
- **QR elements carry raw payloads** — `BarcodeQrWithData.data` is now the
  raw QR content and a new `error_correction` field carries the resolved
  ECC level; `get_input_data()` (which parsed ZPL ^FD format prefixes like
  `QA,`/`QM,B<len>` at render time) was removed from the shared element and
  the ZPL ^FD parsing moved to `parsers/zpl/qr_payload.rs`. EPL no longer
  synthesizes ZPL-style QR payloads. `get_input_data()` remains as a
  `#[deprecated]` shim reporting the parser-resolved fields. *(semver-strict:
  breaking for consumers reading `data` as a ^FD-formatted string; shipping
  in the next minor.)*
- **Neutral DataMatrix entry-point names** —
  `barcodes::datamatrix::render_zpl_field` → `render_field`,
  `barcodes::datamatrix_legacy::zpl_symbol_size` → `legacy_symbol_size`.
- **Architecture guards in CI** — `tests/unit_architecture.rs` enforces that
  shared modules (`drawers`/`elements`/`barcodes`/`images`) never depend on
  `parsers::` and that the renderer carries no language tokens in code.
- Architecture documentation: `docs/ARCHITECTURE.md` (pipeline, invariants,
  new-language checklist); `AGENTS.md` architecture section updated.

### Added

- **TSPL/TSC support (#13)** — `parsers/tspl/` frontend: `SIZE` (mm/dot/inch,
  drives the canvas per label via `LabelInfo::label_*_mm`), `DIRECTION`,
  `REFERENCE`, `SHIFT`, `CLS`, `TEXT` (resident font cells 1-8 and `.BF2`
  bitmaps, magnification, alignment incl. new Center), `BAR`/`BOX`/`CIRCLE`/
  `ELLIPSE`/`ERASE`/`REVERSE`, `BARCODE` (128/128M/EAN128/EAN128M/39/39C/
  EAN13), `QRCODE` (raw payload + explicit ECC), `PDF417` (incl. raw
  `L<len>` byte-cursor form), `BITMAP` (binary cursor), `PRINT`; device
  setup commands (`GAP`, `DENSITY`, `SPEED`, …) are accepted no-ops;
  unsupported commands error explicitly. CLI (`-f tspl`, `.tspl`),
  HTTP (`text/tspl`) and wasm (`lz_render_lang`) entry points; content
  sniffing for extension-less input. By littlecxm, rewritten onto the
  per-language architecture. *(New `Language::Tspl` variant.)*
- **Unified language front door** — `labelize::Language` (Zpl, Epl),
  `labelize::parse_labels(lang, bytes, dpmm)` and
  `labelize::detect_language(bytes)` content sniffing. CLI, HTTP `/convert`
  and wasm entry points delegate to it; the CLI additionally sniffs
  extension-less/unknown-extension files instead of always assuming ZPL.

### Fixed

- **TSPL BITMAP polarity** — TSC `BITMAP` prints *cleared* bits black (the
  inverse of ZPL ^GF/EPL GW); fields rendered with inverted ink before.
  Confirmed against the labelixa.com TSPL renderer (BITMAP regions now
  pixel-match within 1.6%).
- **TSPL BITMAP OR/XOR modes** — modes 1 (OR) and 2 (XOR) are now applied at
  render time via the new neutral `GraphicField::mode` field instead of
  erroring (XOR inverts overlapped ink; OR equals overwrite on a 1-bit
  canvas).
- **TSPL PDF417 compound option tokens** — TSC's documented sample packs
  options into one token (`PDF417 …,E30R4C4L26`); the parser now splits
  letter-runs (with the ECC level's single-digit 0-8 domain respected: that
  sample reads as E3 + stray 0 + R4 + C4 + L26), recognizes a trailing
  `L<len>` raw-data marker inside a compound token, and fixes an off-by-one
  that dropped the last option token for comma-separated options.
- **TSPL QRCODE ECC default** — an omitted error-correction level now falls
  back to `M` per the TSC manual (was `H` from #13; the invalid-character
  path already used `M`).

### Fixed

- **TSPL `REVERSE` prints a region inversion** (manual semantics:
  white-on-black text in the area) instead of a filled black box that hid
  the text. New neutral `InvertRegion` IR element applied by the renderer
  as a post-pass in label coordinate space; ZPL/EPL output unchanged.

### Added

- **TSPL calibration infrastructure**: `docs/TSPL_BASELINES.md` (two-baseline
  strategy — labelixa.com API primary, portakal secondary — with a
  triangulation policy and a measured engine-disagreement ledger incl. a
  font-cell probe battery), `docs/TEST_CORPUS.md#tspl` (real-capture provenance),
  a cached/rate-limited labelixa reference client, and five real-world
  corpus goldens (TSC TE210 hardware capture, filament-db probes/drybox, RU
  warehouse template) with labelixa references and honest tolerances
  (0.54%–10.88%).

### Added

- **v1.7.x public-API compatibility shims** — every removed public item from
  the reorganization is importable again: `elements::measurement_unit`
  (canonical neutral definition; `parsers::zpl::measurement_unit` re-exports
  it), `elements::font::is_pv_font`, the `FontInfo` inherent methods
  (`is_standard_font` / `is_bitmap_font` / `with_adjusted_sizes`, thin
  delegates written in `parsers/zpl/zebra_fonts.rs` so `elements` stays
  parser-free), `RecalledFormat::resolve_elements`, and a deprecated
  `BarcodeQrWithData::get_input_data` reporting the parser-resolved fields.
  `cargo semver-checks` against v1.7.1: all removal-type lints cleared.
- **TSPL on every user-facing surface** — playground language selector with
  a built-in TSPL showcase sample (en/zh i18n, `.tspl` file input, TSPL
  Content-Type), npm `lz_render_lang` documented in `init.d.ts`/READMEs,
  Android `renderLang` JNI entry plus `renderTsplToPng`/`renderTsplToPdf`
  Kotlin wrappers (with a TSPL render test), README/Cargo.toml
  description+keywords/tutorials/USAGE TSPL coverage, Cloudflare Worker
  `application/tspl` dispatch.

### Migration notes (1.7.x → next)

All removals/renames are covered by the compatibility shims above; the
remaining upgrade frictions are additive one-liners:

- Exhaustive `match` on `FieldAlignment` gains a `Center` arm; on
  `LabelElement` an `InvertRegion` arm (TSPL features).
- Struct literals gain fields: `BarcodeQr { orientation }`,
  `BarcodeQrWithData { error_correction }`, `GraphicField { mode,
  zero_bits_black }`, `Barcode{128,39,2of5}WithData { line_alignment }`,
  `FontInfo { face, advance_mult, dedot_zero }`, `LabelInfo {
  label_width_mm, label_height_mm }`.
- JS/wasm consumers are unaffected (`lz_render` signature unchanged;
  `lz_render_lang` is a pure addition).

## [1.7.1] - 2026-10-11

### Added

- **Playground opt-out env vars for self-hosted deployments** —
  `LABELIZE_PLAYGROUND_LABELARY_COMPARE=false` removes the "Compare with
  Labelary" button (the only feature that sends ZPL to the external
  api.labelary.com service), and `LABELIZE_PLAYGROUND_ENABLED=false` turns
  `serve`/Docker into an API-only container whose `/` answers with an
  endpoint listing. Both default to `true`; unparseable values warn on
  stderr and fall back to the default (#72).
- **Windows cross-compilation build script (#15)** — `tools/build/build-windows.sh`
  cross-compiles a Windows `labelize.exe` (x86_64-pc-windows-gnu) inside Docker
  with mingw-w64, runnable from any machine with Docker; the binary lands in
  `target/windows-release/`. Complements the official MSVC binaries attached to
  each GitHub release.
- **Unmapped ZPL font warning (#20)** — font names with no built-in mapping
  (e.g. user-installed numeric fonts or `^CW`-mapped names) now log a one-time
  notice on stderr instead of silently substituting DejaVu Sans Mono;
  rendering output is unchanged.
- **Real-provenance carrier label corpus (#68)** — golden-test labels now come
  only from official carrier demos or real-world captures, each documented in
  `docs/TEST_CORPUS.md#zpl-and-epl`; 80 synthetic fixtures were retired.
- **Comprehensive character-display test suite** —
  `tests/unit_text_character_display.rs` sweeps ~960 characters (ASCII,
  Latin-1/Extended-A/B/Additional, Greek, Cyrillic, punctuation, CJK) across
  all 14 substitute-font calibration classes and all four field orientations,
  asserting that covered characters produce ink, that rotation preserves ink
  pixel-exactly, and that uncovered characters render blank (Labelary parity),
  plus the same invariants for multiline ^FB blocks.

### Fixed

- **Resident bitmap fonts (A-H) advance by their real Labelary cell step** —
  the DejaVu substitute advanced by the coded cell width (C 10, E 15, F 13,
  G 40, H 13 dots), while Labelary measures C 12, E 20, F 16, G 48 and
  H 19 dots per character at 1x. The shortfall accumulated leftward drift
  inside every bitmap-font field and made word gaps inconsistent between
  fonts (e.g. `C2 01` vs `F0 01` vs `E2 01`). A per-font advance multiplier
  now rescales the pen walk only — glyph rasterization is unchanged
  (`bitmap_font_advance` golden + unit test pin each font's step).
- **Bitmap-font `0` dot policy now matches Labelary per font** — the DejaVu
  substitute ships a dotted zero, but Labelary's reference zeros are not
  uniform: measured over probe rows at 1x and 2x, fonts E and H have empty
  zero interiors at every size (a magnified font-E `E2 01` showed stray dots
  Labelary never drew), while A/B/C/D/F/G reference zeros carry a dot. The
  rasterizer now drops border-unconnected ink islands from `0` glyphs for E
  and H only, keeping the dot where Labelary has one (`bitmap_font_advance`
  golden + a two-way unit test pin E clean and C dotted).
- **`^FB` blocks in bitmap fonts advance by the font cell height** — fonts
  A-H and P-V scale their em by a cap-height correction so glyphs match
  Labelary, but that enlarged em was also used as the ^FB line pitch. An
  18-dot font C block advanced 21 dots per line instead of 18, so long
  blocks (e.g. delivery-note item tables) overflowed into the fields below.
  The pitch is now cell height + ^FB line spacing, matching Labelary and
  Zebra printers (new unit test + `fb_bitmap_line_pitch` golden).
- **DataMatrix honors `^BX` column/row constraints and aspect ratio** — the
  encoder no longer falls back to an unrestricted square symbol when a
  requested ECC200 size cannot fit: both dimensions pin the symbol shape, a
  fixed-row rectangular request selects the smallest matching standard symbol
  without widening, and an over-capacity field is skipped in exactly that
  row-only rectangular mode (ZD421- and Labelary-verified at r8/r12/r16,
  golden at 0.0% tolerance, #48).
- **QR mask selection follows the standard's five-percentage-point steps** —
  the QR dependency's linear N4 balance approximation could pick a
  non-minimal mask; Labelize now evaluates all eight candidate matrices with
  the exact ISO/IEC 18004 penalties and ties to the lowest mask index. Five
  verified ECC-H cases now render pixel-identical to Labelary (#53).
- **Rotated text fields no longer clip characters to the advance box** —
  rotated fields (^A…R/I/B, ^FW) are rasterised into a buffer whose width now
  covers the laid-out ink, with a left margin for marks that overhang the pen
  origin and a descent pad for glyphs extending below the buffer. Previously
  178 (font, character) combinations lost ink when rotated — catastrophically
  for font-0 characters whose calibrated advance deltas undercut their glyph
  (Ā, Ŝ, ƀ, ℀ rendered as a few-px sliver), by 5–12 % for the DejaVu Greek
  tonos capitals and Vietnamese horn glyphs, and 1–3 px on the DejaVu mono
  trailing edge. Per-orientation anchor rebasing keeps every previously
  rendered pixel in place: golden output is byte-identical (128/128 pass,
  zero testdata changes) — only previously clipped ink appears.
- **Rotated ^FB blocks anchor like Labelary** — Labelary reserves the full
  block box (max_lines × line pitch) for rotated blocks and stacks lines from
  its top edge; for 90° fields that places line k at the plain-rotated
  position plus (max_lines − k)·pitch regardless of how many lines render
  (probed across FB,1/FB,2/FB,4 with 1- and 2-line content). The renderer now
  matches, fixing a 40–56 px column offset on 90° font-0 blocks (e.g. the
  bottom-right rotated block of the `rotated_char_display` fixture) and
  improving `dpdpl` 4.07 % → 3.91 %.
- **Negative `^FB` line spacing and padded-pen snapping in rotated blocks** —
  `^FB`'s add-spacing parameter may be negative (later lines then sit above
  the first, and the deepest line need not be the last): the rotated buffer
  now grows a top margin for raised lines and sizes its bottom margin from
  the deepest line, instead of clipping raised lines whole
  (`^A1R ^FB20,2,-80 "j j"` lost one of two lines). The buffer's left margin
  is applied after the per-line pen snap, so padding is always a pure
  translation. The 90° block anchor generalises to the sign-aware rule
  `line k = field_x + (max_lines − k + 1) × pitch`, verified against
  Labelary to ≤1 px at +40/−80 dot spacing with single- and two-line content.
- **Characters outside a substitute font's coverage render blank everywhere**
  — the DejaVu faces (fonts 1, A–Z) used to draw .notdef boxes for uncovered
  characters (CJK, Latin Ext-B digraphs, parts of Latin Extended Additional);
  Labelary renders these blank while the pen still advances one cell, and the
  renderer now matches (font 0 already did).

## [1.7.0] - 2026-10-04

### Added

- **`^PM` persistent label mirroring (#49)** — the mirror-image print mode now
  persists across `^XA…^XZ` boundaries like Zebra firmware, with
  `print_mirror` / `print_mirror_inverted` / `print_mirror_width` golden
  fixtures rendering at 0.00 % diff.
- **DataMatrix ECC 000-140 (Legacy) encoding (#57)** — all five Legacy
  qualities, six formats, CRC, convolutional protection, randomization and
  generated/cached placement for the 21 supported sizes; an omitted quality
  remains ECC 000, explicit ECC 200 and EPL keep their own encoder paths.
  Original and `^FH` field bytes are preserved through parsing, resets and
  stored-format recalls; Legacy backslashes and pipes stay literal. Ported
  from QR Atelier (MIT, attribution in `licenses/`), with fixed norm examples
  and printer-grid test evidence.

### Fixed

- **Unlicensed font-0 substitute replaced with open-source Roboto Condensed (#65)** —
  the embedded Helvetica Bold Condensed traced back to Adobe's proprietary face
  (ADBE vendor ID, byte-identical glyph metrics after a FontForge rename), so
  every distributed package carried an unlicensed font. Font 0 is now a 40 KB
  Apache-2.0 Roboto Condensed Bold subset, re-calibrated to Labelary
  (`FONT0_CAP_SCALE` 1.3913, advance table refit) and extended with the six
  Latin Extended-A glyphs Labelary renders (`Ă ă Đ đ Ţ ţ`) — fixing the blank
  gaps in Croatian/Serbian/Romanian surnames (#65).
- **PDF417 compaction now matches the reference renderer** — the high-level
  encoder is rewritten (`src/barcodes/pdf417_encoding.rs`) from the ZXing
  heuristic to an ISO/IEC 15438 pipeline that reproduces the reference
  segment-for-segment: block-smoothing Text/Byte/Numeric segmentation (numeric
  compaction for medium digit runs, byte absorption of short blocks, leading
  text blocks never demoted), text sub-mode latching, 901/913/924 byte rules,
  base-900 numeric groups, and the descriptor/padding/row-indicator/cluster
  assembly. `^B7` security level 0 is used verbatim; EPL `b … P` without `s`
  auto-selects the EC level per the EPL2 manual. The isolated fedex
  secondary-message symbol went from 36,500 diff px to 0 and `pdf417_basic`
  is byte-identical to Labelary; fedex_express 6.24 → 3.31 %,
  fedex_ground 5.45 → 2.53 %, fedex 4.85 → 2.06 %, dpdpl 5.60 → 4.07 % and
  nine further labels improve with no tolerance regressions.
- **Diacritics no longer clipped in rotated text fields (#63)** — marks that rise
  above the font ascent (the dots on `Ä`/`Ö`/`Ü`) now render in `^A0R`/`^A0I`/
  `^A0B` fields just as they do in `^A0N`. The off-screen buffer used for
  rotated text gains one em of headroom above the ascent (with the overlay
  shifted back for 270° fields), so `HÄM+ÖÜ` no longer renders as `HAM+OU` in
  rotated orientations. Uncovering the previously clipped cap tops also reveals
  a pre-existing 1–2 px vertical offset of rotated fields vs Labelary; golden
  diffs worsen by at most 0.14 pp per label and stay within tolerance.
- **Rotated font-0 glyphs re-anchored to Labelary** — probe renders at 12–90 pt
  measured rotated font-0 plain text sitting 1–4 px toward its cap side
  (`^A0R` +3..4 px along +x, `^A0I` 3 px along +y, `^A0B` 1..2 px along −x);
  the debt predates the headroom fix but its cost was masked by the clipping.
  A per-orientation overlay correction on plain text removes it: usps_apo
  4.37 → 2.85 %, dhlparcelit 3.18 → 1.93 %, dhlecommercetr 2.91 → 1.91 %,
  swisspost 1.21 → 0.71 %, and nine further labels improve with no label
  regressing beyond 0.05 pp.
- **Font-0 advance deltas now scale with the cell width ratio** — the additive
  per-character deltas (and the missing-glyph advance) were calibrated in
  y-scaled em at cells where `^A0` height equals width, but were applied
  unscaled on the horizontal axis while the glyph's own hmtx advance scales
  with `scale.x ∝ w/h`. On cells whose width differs from height
  (`^A0,60,35` …) every character then drifted against Labelary by a
  fraction of the delta, accumulating over long lines. Scaling the deltas by
  `w/h` (a no-op when width == height) fixes the drift: dpdpl 4.99 → 4.07 %,
  kmart 3.82 → 3.40 %, ups_import_control 3.89 → 3.44 %, ups_surepost
  4.00 → 3.60 %, jcpenney −0.27 pp and 20 further labels improve; no label
  regresses beyond +0.05 pp.
- **Cloudflare Worker after wasm-bindgen 0.2.129** — the glue rename
  (`__wbindgen_cast_*` → `__wbindgen_generic_*`) is tracked in the worker's
  hand-written shim list so deployments stay green across the dependency bump.

### Changed

- **Dependencies bumped (#62)** — imageproc 0.26 → 0.27, lopdf 0.40 → 0.45,
  base64 0.23, rxing 0.9 (barcode decoders are now a feature-gated dev
  dependency; adding new symbologies requires explicit features), sha2 0.11.
  Rendered testdata is byte-identical.
- **Font license attribution completed** — `THIRD_PARTY_LICENSES.md` now covers
  DejaVu Sans Mono (full Bitstream Vera permission text reproduced in
  `licenses/DejaVu-BitstreamVera.txt` from the embedded name table) and the
  provenance of the FontForge-generated ZPL GS font; all four embedded fonts
  are fsType-0 installable-embedding faces with redistributable licenses.

## [1.6.0] - 2026-09-21

### Added

- **Android support** — new `android/` module: a JNI binding crate
  (`labelize-android`, mirroring the wasm API) plus a Gradle library module
  that packages the Kotlin API (`com.goodboy008.labelize.Labelize`,
  `renderZplToPng` / `renderZplToPdf` / `renderEplToPng` / `renderEplToPdf`)
  and native libraries for `arm64-v8a`, `armeabi-v7a`, `x86_64` and `x86`
  (minSdk 24) into a single AAR. Output is byte-for-byte identical to the
  desktop builds — verified on an API 36 arm64 emulator where the demo app's
  PNG and PDF matched a desktop render exactly. A prebuilt
  `labelize-android-aar.zip` is attached to every GitHub Release; CI builds
  the AAR on every push.

### Fixed

- **Empty 2D barcode fields no longer fail the whole label** — an empty `^FD` on
  `^BQ` (QR), `^BX` (DataMatrix) or `^BD` (MaxiCode) now draws nothing (matching
  Labelary) while the rest of the label renders; previously any of them aborted
  rendering with an error like `invalid qr barcode data`. A prefix-only QR field
  (`^FDQA,`) that parses to an empty payload is skipped the same way. An empty
  `^BO` (Aztec) draws the fixed 11×11 bullseye core Labelary renders (2-module
  margin, 69 dark modules), verified pixel-identical in the new
  `empty_barcodes` golden fixture (0.00 % diff).
- **Rotated text: pen-origin anchoring and stroke weight** — rotated `I`/`B`
  font 0 text anchors at the pen origin like Labelary (#45), and rotated
  overlays composite through alpha blending instead of a raw copy, so rotated
  text no longer renders with double-weight strokes under the default 1-bit
  output.
- **Scalable font 1 (`^A1`) and `^FB` justification (#46)** — font 1 is modeled
  on Labelary's monospaced substitute (including its empty-height → doubled-em
  width quirk, 0.73·h caps and 1.17·w advance), and `^FB` with `J`
  justification spreads words across the full block width.
- **Malformed QR data fails cleanly (#47)** — non-UTF-8 bytes in a `^BQ` field
  now surface a parse error instead of panicking.
- **`^CI28` font 0 missing glyphs (#56)** — characters missing from font 0
  render as blank space using Labelary's 0.2976 em advance instead of
  missing-glyph boxes.

### Changed

- **Barcode encoder empty-input contract** — `datamatrix::encode(b"")` now encodes
  naturally to the minimal 10×10 ECC 200 symbol instead of erroring, and
  `aztec::encode(b"")` returns the Labelary minimal symbol instead of erroring
  (both `Ok`). `qrcode::encode` and `maxicode::encode` still reject empty input;
  the skip-or-draw decision lives in the renderer, where Labelary's behavior
  diverges per symbology.

## [1.5.0] - 2026-09-08

### Added

- **`^LT` (Label Top) / `^LS` (Label Shift)** — Global content offsets applied at label
  emission (retroactive within a format, persisting across formats; `^LT` caps at ±120
  dots per Zebra, `^LS` clamps element x at 0). Pixel-identical to Labelary.
- **`^B9` (UPC-E)** — Full encoder: parity table verified against Labelary for all 20
  (number system, check digit) pairs, standard zero-suppression for 11/12-digit input,
  guard extension and interpretation line (NS digit, module-centered digits, check
  digit toggle via parameter e) calibrated against Labelary (bars pixel-perfect).
- **`^A@` (named font) / `^CW` (font identifier)** — Built-in font names resolve;
  downloadable names fall back to the default font (Labelary's `^A@` is nonstandard,
  so we follow the Zebra spec).
- **Stored-object management** — `^ID` (delete graphic or format), `^IM` (move),
  `^IS` (copy), `~EG` (erase graphics; blank name erases all).
- **`^PQ` (print quantity)** — Emits quantity × copies labels (`^PQa,b,c,d`; scoped
  to the format). `^SN`/`^SF` record serial state; `#` serial markers in `^FD` render
  literally, matching Labelary.
- **`^FX` (comment)** — Explicitly parsed and ignored.
- **`^GE` (Graphic Ellipse)** — Ring or filled ellipse (`^GEw,h,t,c`), per-pixel
  elliptical distance; thickness >= minor axis fills. Fixture diff 0.22%.
- **`^B8` (EAN-8)** — 67-module encoder with computed check digit and
  interpretation line; bars pixel-perfect, fixture diff 0.89% total.
- **`^BU` (UPC-A)** — 95-module EAN-13-style symbol with Labelary's 6/5 digit
  split (first six digits L-parity, remaining five + check R-parity), check
  digit from the 11-digit string (verified: 01234567890 -> 5).
- **`^LL` (Label Length)** — Parsed and recorded; no rendering effect (canvas
  size comes from draw options), matching Labelary.
- **EPL2 `B` bar code types** — The bar code selection parameter now follows Table 1 of the EPL Programming Guide (14245L-003 Rev A) instead of silently defaulting unknown types to Code 128: `3`/`3C` (Code 39, optional check digit), `0`/`1`/`1A`/`1B`/`1C`/`1E` (Code 128 UCC/auto/subsets/UCC-EAN), `2`/`2C`/`2D` (Interleaved 2 of 5, optional mod-10 check digit), `E30` (EAN-13), `E80` (EAN-8), `UA0` (UPC-A), and `UE0` (UPC-E). Previously valid files could render the wrong symbology (e.g. type `0` rendered Code 39 instead of Code 128 UCC, `E30` fell through to Code 128). Symbologies without an encoder (Code 93, Codabar, Postnet/Planet, Plessey/MSI, German Post, add-on variants) now fail with an explicit error naming the symbology.
- **EPL2 2-D bar codes (`b`)** — New command with per-symbology options per the EPL Programming Guide: Aztec (`A`; `d` scaling, `e` EC%/layers), Data Matrix (`D`; `c` columns, `r` rows, `h` module size), MaxiCode (`M`; `m` mode with the documented numeric-postal auto-selection between Modes 2/3, otherwise Mode 4), PDF417 (`P`; `s` EC level, `x` module width, `y` per-row bar height, `r`/`l` row/column limits, `t` truncated, `o` rotation), and QR Code (`Q`; `s` scale, `e` EC level). Unsupported options (`f`/`m`/`r` inverse/format flags, structured append, code model 1) are ignored; unknown symbology letters fail with an explicit error.
- **EPL2 graphics & line commands** — `GW` (Direct Graphic Write) now decodes raw binary bitmap data (width in bytes, height in lines) directly from the byte stream — binary payloads containing newline bytes are consumed correctly; `LW` (Line Draw White) draws erasing white rectangles; `LS` (Line Draw Diagonal, `LS,x1,y1,thickness,x2,y2`) draws diagonal lines between two points; `X` (Box Draw, `X,x1,y1,thickness,x2,y2`) draws bordered boxes from two corners. `LE` (exclusive-OR line) remains unsupported. Note `LO`/`LW`/`LE` are four-parameter solid rectangles per the manual — the parser previously handled `LO` correctly.
- **Playground Redesign (v2.0)** — The playground page at `GET /` is restyled with a light/dark theme system and internationalization, plus several new tools. Still a single self-contained HTML page with no external dependencies; served unchanged by both the local HTTP service and the Cloudflare Worker
- **Light/Dark Theme** — Follows `prefers-color-scheme` by default with a header toggle and `localStorage` persistence; applied before first paint to avoid a flash of the wrong theme
- **i18n (English / 简体中文)** — Auto-detects the browser language, with a header selector and persistence; every string including dynamic errors, statuses, and Labelary-compare verdict notes is localized
- **Live Auto-Render** — Optionally re-renders the label automatically ~600 ms after typing stops (toggleable, on by default); keeps the last successful preview and reports background failures only in the status line
- **Share Permalink** — Encodes the label code and render settings into the URL hash and copies the link to the clipboard; opening the link restores everything and renders immediately. Ideal for bug reports
- **Sample Labels** — Built-in shipping, barcodes & 2D, and shapes & graphics examples reachable from the header
- **Preview Zoom** — Zoom in/out (25–400 %), fit-to-panel, and double-click toggle on the preview image
- **Copy PNG to Clipboard** — One-click copy of the current render, alongside the existing PNG/PDF downloads
- **Editor & A11y Polish** — Caret Ln/Col indicator, `Ctrl/Cmd+S` to download the PNG, toast notifications, inline SVG favicon, focus-visible outlines, `prefers-reduced-motion` support, and a stacked responsive layout for narrow screens
- **CLI `--antialias` and playground toggle** — `labelize convert --antialias` emits 8-bit grayscale PNG output preserving the renderer's antialiased greys (default remains 1-bit, the faithful thermal-printer output); the playground gains an Antialias checkbox, persisted locally and carried in share permalinks

### Fixed
- **Resident bitmap fonts P–V calibration** — Font cell metrics now follow the Zebra Font Matrices (P 20×18 through V 80×71) with independent height/width stepping, fixing scaled `^A` output for fonts P/Q/R/T/U/V against Labelary.
- **`^PO I` inverted label compositing** — Inverted labels are now composited via alpha-aware src-over rotation instead of a raw pixel copy, which turned semi-transparent pixels black and doubled text-stroke weight on 1-bit output.

## [1.4.1] - 2026-08-23

### Changed
- **Docker publish tag scheme** — dropped per-commit `sha-<commit>` and bare-major tags; `main`/`edge` for branch pushes, `X.Y.Z`/`X.Y`/`latest` for releases.

## [1.4.0] - 2026-08-20

### Added

- **Antialiased PNG Output (opt-in)** — `POST /convert?antialias=true` (and `DrawerOptions::antialias`) preserves the renderer's coverage-blended greys instead of thresholding to pure black and white, matching what Labelary's PNG preview produces. The default stays 1-bit, which is what a thermal printer actually prints
- **Docker Publishing CI** — New `Docker` workflow builds `linux/amd64` and `linux/arm64` images on native runners and publishes multi-arch manifests to Docker Hub and GHCR on pushes to `main` and on semver `v[0-9]*` tags; pull requests build and smoke-test the image without publishing
- **Image Build Provenance** — Published GHCR manifests carry a signed build provenance attestation, verifiable with `gh attestation verify`
- **`^MU` Units of Measurement** — Support the `^MU` command to set the unit of measurement used by subsequent positioning commands (#26)

### Fixed

- **Font 0 Metrics** — Recalibrated the scalable font 0 against Labelary: a 107-character per-glyph advance table, a width ratio re-fitted to 0.95 now that it only has to describe glyph shape rather than absorb spacing error, and a vertical text origin corrected by -0.02 em -0.8 px. Mean pixel difference across the 50 carrier labels in the golden suite drops from 4.47% to 3.24%, with 49 of 50 improving and none regressing
- **`^FT` Baseline** — Lowered the proportional font ascent used for `^FT` baseline positioning from 0.78 to 0.76 of the cell height, which places `^FT` text closer to where Zebra puts it
- **MaxiCode Encoding** — Replaced the encoder with a standards-oriented implementation for modes 2–4 with data sets A–E, shortest-path text compaction and numeric shift (#32)
- **Code 128 Text Rendering** — Use the condensed bold font for the mode D interpretation line and stop rendering explicit FNC1 invocations in the human-readable text to match Labelary
- **Docker Build** — Dropped the unsupported `--features` flag from `cargo chef prepare`, which caused `docker build` to fail with `error: unexpected argument '--features' found`

## [1.3.0] - 2026-07-20

### Added

- **Docker Support** — Dockerfile and docker-compose for containerized builds and HTTP serving (#14)
- **Golden Tests** — New golden tests for font and coordinate edge cases

### Fixed

- **`^FO`/`^FT` Coordinate Parsing** — Tolerate leading garbage characters in coordinate values (#19)
- **Resident Font B Metrics** — Match Zebra/Labelary width and height metrics for built-in font B (#21)
- **`^CF` Font Designator Parsing** — Parse font designator as a single character, tolerating glued height digits (#18)

## [1.2.0] - 2026-06-29

### Added

- **Windows E2E Test Job** — CLI and HTTP shell tests now run via Git Bash on Windows

### Changed

- **CI Release Workflow** — Improved packaging and checksum generation; added Windows build and packaging support
- **CI Workflows** — All features enabled in cargo commands, serve feature added to build steps

## [1.1.0] - 2026-06-05

### Added

- **Optional Features** — CLI (`cli`) and HTTP server (`serve`) are now optional Cargo features, enabling lightweight library builds without clap/axum/tokio/serde dependencies
- **ZPL Diff Auto-Fix Skill** — New `.claude/skills/zpl-diff-auto-fix/SKILL.md` for automated rendering diff reduction
- **Font Q and Font S Support** — Added ZPL test fixtures for Font Q and Font S with normal and rotated styles

### Fixed

- **CP850 Encoding** — Corrected byte 0xA9 mapping to ® and added mappings for 0xA6–0xAF range

### Changed

- **Dependency Reduction** — clap, axum, tokio, and serde are now optional, feature-gated behind `cli`/`serve` features
- **Conditional Compilation** — `src/main.rs` and `src/lib.rs` refactored with `#[cfg(feature = "...")]` attributes

## [1.0.0] - 2026-05-21

### Added

- **Web Playground** — Built-in browser UI served at `GET /` with ZPL/EPL editor, Labelary-style inch-based label size presets (4×6, 4×4, 4×3, 2×4, 2×2, 3.5×1.5, Custom), inline PNG preview, and one-click PNG/PDF download buttons
- **Open File Support** — Folder icon button in the playground opens a native file picker for `.zpl`/`.epl` files; format selector auto-detects from file extension
- **`labels_dir()` / `unit_dir()` Test Helpers** — Added render helper functions for consistent test data directory resolution across all test suites
- **Release Version Skill** — Reusable `.github/skills/release-version/SKILL.md` skill for cutting reproducible releases

### Fixed

- **`debug_usps_text` Path** — Updated hardcoded test path after testdata reorganization

### Changed

- **Test Data Reorganization** — Split ZPL test fixtures into `testdata/labels/` (carrier/real-world) and `testdata/unit/` (synthetic) subdirectories; flattened snippets into `unit/`; renamed `_ref.png` files to golden PNG convention
- **Dual Diff Reports** — Split the single diff report into two: `testdata/diffs/diff_report_labels.txt` and `testdata/diffs/diff_report_unit.txt` with separate canvas dimensions
- **README Render Comparison** — Updated section with current diff statistics and Labelary comparison gallery
- **Documentation** — Improved clarity of rendering instructions, test assertions, and AGENTS.md workflow documentation

## [0.5.0] - 2026-05-01

### Added

- **Commit Message Guidance** — Added commit message guidelines for the ZPL diff auto-fix workflow

### Fixed

- **MaxiCode ECC Pipeline** — Rewrote MaxiCode encoding with proper GF(64) Reed-Solomon ECC handling
- **MaxiCode Encode Call Site** — Updated encoder call signatures to pass the required mode parameter
- **QR Payload Parsing (`^BQ`)** — Strips `|` separators in QR payloads to match Zebra and Labelary behavior
- **Code 128 Mode N (`^BC`)** — Corrected mode-N data handling and display text behavior to better align with ZPL expectations
- **Text Glyph Rendering** — Render `®` (U+00AE) as superscript in text fields for closer visual parity

### Changed

- **Renderer Cleanup** — Improved readability in renderer formatting paths
- **Golden Calibration** — Tuned bitmap font sizes and golden-test tolerance values to improve comparison accuracy

## [0.4.0] - 2026-04-21

### Added

- **ZPL Diff Auto-Fix Skill** — New `src/skill/` module with data models, diff classification, diff scanning, and element-level contribution analysis for automated ZPL rendering improvement
- **UCC/GS1 Mode for `^BC`** — Code 128 barcode mode `D` now correctly prepends FNC1, strips parentheses and spaces, and converts `>8` escape sequences to embedded FNC1 separators per ZPL spec
- **QR Code UCC Mode** — Implemented UCC mode data preparation and improved error correction level handling for `^BQ`
- **USPS Priority Mail ZPL labels** — Added USPS test labels (Priority Mail and Test Merchant) to the golden test suite

### Fixed

- **Rotated Text Positioning** — Corrected `get_text_top_left_pos` for 90° and 270° rotations in the renderer
- **`^BC` GS1 Barcode Encoding** — Fixed GS1-128 (mode `D`) to handle embedded AI separators (`>8`) and strip grouping characters from the encoding string
- **QR Code Quiet Zone** — Fixed quiet zone handling for QR codes to match Labelary reference output
- **CI: Clippy warnings** — Resolved `empty-line-after-doc-comments`, `dead-code`, `ptr-arg`, and `needless-range-loop` warnings in `src/skill/`

### Changed

- **Code Refactor** — Improved readability and maintainability across renderer and parser modules
- **Diff Thresholds** — Updated per-label tolerance thresholds for DHL Parcel IT, BRT IT, and USPS labels



### Added

- **E2E Test Artifacts** — CI workflow now captures and uploads convert outputs (PNG/PDF) from CLI, HTTP, and SDK tests as GitHub Artifacts with 1-day retention
- **Consolidated E2E Workflow** — Merged CLI, HTTP, and SDK E2E jobs into single macOS job for efficiency
- **Rendering Change Workflow** — Added documentation requiring `e2e_diff_report` test runs and `testdata/diffs/` commits for rendering-related PRs
- **Performance Benchmarks** — Added performance comparison section (~5ms vs Labelary ~388ms) to README
- **Render Comparison Gallery** — Added side-by-side comparison images for 6 major carriers (Amazon, FedEx, UPS, DHL, USPS, Swiss Post) in README
- **MIT License File** — Added LICENSE file with full MIT license text

### Fixed

- **Bash 3 Compatibility** — Fixed case-insensitive comparison in CLI E2E test for macOS default Bash 3
- **License Link** — Fixed broken `../LICENSE` reference in README to point to `LICENSE`
- **Test Command Documentation** — Corrected AGENTS.md to use `cargo test --test e2e_diff_report` for diff regeneration

### Changed

- **Output Directory Naming** — Standardized E2E test output directories to `cli-output`, `http-output`, `sdk-output`
- **README Structure** — Added motivation paragraph, cost comparison row, and reorganized sections
- **Documentation** — Enhanced AGENTS.md with clear rendering change workflow and test commands

## [0.1.0] - 2026-03-24

### Added

- **ZPL Parser** with support for 30+ commands including text, barcodes, graphics, stored formats, graphic fields, and field blocks
- **EPL Parser** with support for text, barcodes, line draw, and reference points
- **10 Barcode Symbologies**: Code 128, Code 39, EAN-13, Interleaved 2-of-5, PDF417, Aztec, DataMatrix, QR Code, MaxiCode
- **PNG Output** — Monochrome 1-bit PNG encoding
- **PDF Output** — Single-page embedded PDF generation
- **CLI Tool** — Convert ZPL/EPL files with format auto-detection, multi-label support, and custom dimensions
- **HTTP Microservice** — RESTful API for label conversion with format detection via Content-Type
- **Embedded Fonts** — Zero runtime font dependencies (Helvetica Bold Condensed, DejaVu Sans Mono, ZPL GS)
- **Unit Tests** — Comprehensive test coverage for EPL, ZPL, PNG, PDF encoders, and hex encoding
- **Regression Tests** — ZPL rendering issue detection with test data files
- **Golden Tests** — 57 E2E tests comparing rendered output against Labelary reference PNGs
- **Documentation** — ZPL Commands Reference, rendering diff report, and enhanced README

### Fixed

- Guard bar extension calculation for EAN-13 barcode
- QR code rendering with proper quiet zone
- CI failures (clippy warnings, rustfmt, test target naming)
- Hex escape handling in parser

### Changed

- Default value of `enable_inverted_labels` set to `true` in `DrawerOptions`
- Enhanced `^GD` command implementation
- Improved code structure for readability and maintainability
- Upgraded GitHub Actions (checkout and upload-artifact to v5)
- Updated macOS runner to latest version in CI

### Security

- Added timeout configuration in CI workflows

## [0.2.1] - 2026-03-25

### Changed

- Excluded `testdata/`, `docs/`, `examples/`, and CI/IDE config from published crate — reduced crate size from ~18MB to ~508KB

## [0.2.0] - 2026-03-25

### Added

- Enhanced Aztec barcode error correction handling and documentation
- 16 carrier ZPL labels with side-by-side diff comparison tool

### Fixed

- Direction-specific baseline offsets for `^FT` rotated text positioning
- CI test commands updated to use wildcard patterns for better matching

### Changed

- Test directory structure flattened with removed rendered output

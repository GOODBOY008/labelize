# Labelize agent guide

Labelize renders ZPL, EPL, TSPL/TSC, CPCL and DPL jobs to PNG or PDF. The Rust
engine also converts images to ZPL or TSPL. Start with the [architecture](docs/ARCHITECTURE.md),
[testing guide](docs/TESTING.md) and [documentation index](docs/README.md).

## Start in the right checkout

- Run `git rev-parse --show-toplevel` and `git status --short --branch`.
  Preserve unrelated edits. Review the staged diff before committing.
- Use the checkout's CodeGraph index for symbols, callers and impact. Start
  with `codegraph_context` when available, then `codegraph_explore` for related
  source. The CLI equivalents are `codegraph context` and `codegraph explore`.
  Use text search for literals, comments and configuration. If the index is
  missing, ask before running `codegraph init -i` unless already authorized.
- Run commands below from the repository root. [Cargo.toml](Cargo.toml)
  uses Rust 2024 and builds the library by default. Enable `cli` for the
  binary, `serve` for HTTP and Playground, `vector` for searchable PDF and
  scaled PNG, and `skill` for the diff scanner.

```sh
cargo build --locked
mkdir -p output
cargo run --locked --features cli -- convert testdata/labels/amazon.zpl \
  --width 101.625 --height 203.25 --dpmm 8 -o output/amazon.png
cargo run --locked --features serve,vector -- serve --host 127.0.0.1 --port 8080
```

The explicit dimensions reproduce the 813 × 1626 golden canvas. Write trial
renders under `output/` to avoid overwriting a same-stem reference in `testdata/`.

## Engine boundaries

1. Keep input as bytes. [src/lang.rs](src/lang.rs) owns language detection,
   dispatch, validation and formatting. Shared entry points use `parse_labels`
   or `parse_labels_with_text_options`. Return `LabelizeError` at library boundaries.
2. Resolve printer commands, units, metrics, font IDs, character sets and
   barcode payload conventions in the language parser. Extend [the intermediate
   representation](src/elements/) with neutral fields when necessary.
3. Keep `elements`, `drawers`, `text`, `images` and `barcodes` independent of
   `parsers::`. Keep printer-language tokens out of executable code in
   `drawers` and `text`. [Architecture tests](tests/unit_architecture.rs)
   enforce these boundaries. Encoders produce modules. Layout owns placement,
   rotation and captions.
4. Keep [rendering](src/render.rs) and [output options](src/output.rs)
   consistent across entry points. Share text and barcode layout between
   raster rendering and [LabelScene](src/drawers/renderer/scene.rs).
   Follow the [new-language checklist](docs/ARCHITECTURE.md#adding-a-new-language-checklist)
   when adding a frontend.

### Printer commands

| Parser | Behavior to preserve |
| --- | --- |
| [ZPL](src/parsers/zpl/) | `VirtualPrinter` state, `^FS` field completion, `^FO` origins, `^FT` baselines, `^MU` units, `^FN`/`^XF` resolution and counted `^GFB` data. |
| [EPL](src/parsers/epl/) | Line commands, resident font cells and counted `GW` bytes, including embedded delimiters and line endings. |
| [TSPL/TSC](src/parsers/tspl/) | Per-label `SIZE`, `DIRECTION`, quoted text, counted `BITMAP` and `PDF417` payloads. Apply `REVERSE` to the finished region. |
| [CPCL](src/parsers/cpcl/) | `!` sessions, header dpi and height, `PAGE-WIDTH`, counted `EG`/`CG` data and barcode blocks. `PRINT` and `END` render, `ABORT` discards. |
| [DPL](src/parsers/dpl/) | STX bytes, record lengths, terminators, units, volatile downloads and `Y` recalls. Use `LabelPosition.from_bottom` for bottom-left coordinates. Clip without moving fields. |

Consult the [Zebra Programming Guide](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands.html)
for new or changed ZPL commands, mismatches, defaults, ranges and interactions.
Check the [local command matrix](docs/ZPL_COMMANDS_REFERENCE.md#commands-supported-by-labelize).
Distinguish vendor specifications, external renderers and physical printer evidence.

- `^PW` and `^LL` are parsed. The caller's canvas stays in effect by default,
  with `^PW` still constraining print width. `ZplParseOptions::use_declared_dimensions`
  exposes declared media dimensions. Test timing and inheritance in
  [unit_zpl_job_options](tests/unit_zpl_job_options.rs).
- `^IS` saves the completed label. Stored formats execute saves on recall.
  Test `^IL`, `^IM` and `^XG` with offsets, fonts and orientation. Preserve
  saved-image limits of 16 Mi pixels, 32,000 dots per dimension, 16 nesting
  levels and 64 MiB of packed bitmap cache per render.
- [Studio templates](docs/PRINT_TEMPLATES.md) use ZPL field markers or
  `LABELIZE-TPL/1` byte directories. Keep escaping and validation in
  [src/template/](src/template/). Preview the exact bytes sent to the printer.

## Rendering Change Workflow

After changing parsers, elements, fonts, layout, drawing, barcode encoding or
image-to-code, run both suites. Only run one report generator per checkout.
The full `e2e_*` group already runs both suites.

```sh
cargo test --locked --test e2e_diff_report -- --nocapture
cargo test --locked --test e2e_golden
git status --short -- testdata/
```

Review [all four reports](testdata/diffs/README.md) and changed PNGs. **Commit
the changed reports and PNGs with the rendering change.** CI regenerates
artifacts and fails if any tracked or untracked changes remain under `testdata/`.

| Suite | Source of truth | Comparison |
| --- | --- | --- |
| [labels](testdata/diffs/labels/README.md) | [Carrier cases](tests/golden/labels.rs) | Complete jobs, including ZPL Labelary captures and EPL references |
| [unit](testdata/diffs/unit/README.md) | [Unit cases](tests/golden/unit.rs) and [fixed limits](tests/common/language_goldens.rs) | Five languages, including independent dot masks and 300 dpi DPL previews |
| [labelary_i18n](testdata/diffs/labelary_i18n/README.md) | [FAQ manifest](testdata/labelary_i18n/cases.json) | Verify hashes, canvas size, maximum page difference and minimum ink IoU |
| [reverse](testdata/diffs/reverse/README.md) | [Round-trip cases](tests/common/reverse_golden.rs) | Match printer bytes, dimensions and every pixel exactly |

- Under `testdata/diffs/<suite>/<language>/`, `<name>.png` shows the reference
  on the left and Labelize on the right. `<name>_diff.png` marks changes in
  red. The ignored `output/diffs/<suite>.html` viewer uses those PNGs for
  filtering, sorting, zoom and overlays. Keep the viewer in the checkout.
- Ordinary comparisons count pixels with any channel difference above 32.
  Fixed unit cases with a zero limit compare every channel. Read the
  [comparison rules](docs/DIFF_THRESHOLDS.md) before interpreting a result.
  Check barcode payloads, module geometry and orientation separately.
- Standard ZPL in both forward suites uses `default_options()` at 8 dpmm.
  Use `LABELARY_LABEL_SIZE_IN` (4.005 × 8.01 inches) for Labelary requests.
  Deriving inches from millimetres shifts inverted labels. `unit_options()`
  uses a monochrome 812 × 1624 canvas. See [render helpers](tests/common/render_helpers.rs)
  for jobs with their own dimensions.

### Add or debug a fixture

1. Put sanitized source and its same-stem PNG together under `testdata/labels/`
   or `testdata/unit/`. Preserve byte counts and line endings per
   [.gitattributes](.gitattributes). Record reference origin in the
   [test corpus](docs/TEST_CORPUS.md). Identify local renderer baselines explicitly.
2. Add one row to the matching language group in the suite registry.
   `golden_foo: "foo" => 1.5,` supplies a named test and its maximum percentage.
   Use `=> Fixed` for cases in `FIXED_REFERENCES`. Use `_: "foo" => ReportOnly,`
   for a deliberately ungated comparison. The report rejects unregistered
   sources, orphaned references and duplicate paths.
3. Missing ordinary references can trigger external requests or local
   bootstrapping. Check the logs. The following optional network command
   sends **all missing ordinary ZPL jobs** in both suites to Labelary.
   Keep private jobs out of these directories.

```sh
cargo test --locked --test e2e_labelary bootstrap_golden_pngs -- --ignored --nocapture
```

Keep independent references immutable. Do not relax limits or replace
references just to pass a test. Follow the [FAQ](testdata/labelary_i18n/README.md)
and [reverse](testdata/reverse/README.md) procedures for intentional updates.

For a focused iteration, run `cargo test --locked --test e2e_golden golden_upce -- --exact`
and `cargo test --locked --test e2e_diff_report diff_report_unit -- --nocapture`.
If the [report writer](tests/diff_report/mod.rs) or [viewer](tests/diff_report/viewer.html)
changes, check the [Markdown scanner](src/skill/diff_scanner.rs) with
`cargo test --locked --features skill --test unit_skill`. Verify all four
viewers and rerun generation to check for unexpected changes.

## Text, images and PDF

- Printer mode honors explicit encoding and font selection. UTF-8 ZPL with
  `^CI28` and `^AJN,36,36` or `^CFJ,36` can render Chinese in Printer mode.
  Resolve `N` (sans), `J` (CJK) and `L` (Arabic) after explicit remapping,
  then pass a neutral `FamilyRequest` to the resolver. Keep `^CW`, `^A@`, `^FL`
  and downloaded font priority intact. Test Arabic shaping with `^PA,1,1`
  and `^ALN`. Keep `^A0` independent of family registrations.
- [Unicode mode](docs/LANGUAGES.md#unicode-text) enables grapheme fallback,
  regional selection and strict glyph checks. Infer UTF-8 only for a fully
  valid ZPL text field without an explicit `^CI`. Honor `^CI0`, TSPL `CODEPAGE`
  and CPCL `COUNTRY`/`ENCODING`. Preserve barcode and image bytes. Strict
  failures must precede any partial CLI output.
- Keep [font lookup](src/text/) local to the job. Try selected and linked
  fonts first. Auto uses registration order. A locale prefers exact BCP 47
  matches, parents, then untagged faces. Keep the embedded Unifont fallback.
  Use the [regional Noto guide](docs/LANGUAGES.md#labelary-international-fonts)
  for optional packs. Keep downloads out of the runtime and `output/noto/`
  out of Git. Run `python3 -B -m unittest discover -s tools/fonts -p 'test_*.py'`
  offline. For regional checks, `python3 tools/fonts/prepare_noto.py --regions all`
  downloads the pinned pack. Compare Auto, `ja-JP`, `zh-CN`, `zh-TW`, `zh-HK`
  and `ko-KR` with `--text-mode unicode --font-config output/noto/fonts.json`.
  Run `cargo test --locked --features cli --test e2e_text_interfaces noto_pack_selects_regional_han_forms -- --ignored`
  after installing the pack.
- [ZPL font 0](docs/LANGUAGES.md#zpl-font-0) uses calibrated Roboto Flex
  outlines for ASCII letters and digits. Roboto Condensed Bold supplies
  advances and remaining glyphs. Ship only calibration data for Helvetica
  Neue Condensed Bold. Users supply a licensed font via `helvetica_neue_condensed_bold`.
  Update licenses and package notices with embedded assets.
- PNG defaults to grayscale antialiasing for text and shapes. Keep barcode
  and QR modules binary through overlaps and scaling. Apply coverage per field.
  Preserve `--no-antialias`, HTTP `antialias=false` and Rust `antialias: false`
  for black and white. Keep PDF defaults independent of this switch.
  Check [unit_png_preview](tests/unit_png_preview.rs) and
  [e2e_png_quality](tests/e2e_png_quality.rs) for both rendering modes.
- [Image-to-code](src/reverse.rs) shares `encode_image_bytes` across CLI,
  HTTP and WASM. Limit input to 16 Mi pixels, 32,000 dots per dimension
  and 128 MiB decoded. Honor EXIF, composite over white and use Rec. 601
  luminance strictly below the threshold (default 128). One pixel is one dot.
  ZPL `^GFA` uses uppercase hex, set bits for ink and whole rows within
  99,999 packed bytes per field. TSPL `BITMAP` inverts polarity and starts
  raw bytes immediately after the fifth comma. Preserve `POST /encode`
  response types (`text/plain` for ZPL, `application/octet-stream` for TSPL).
  Run `cargo test --locked --test e2e_reverse` for round trips.

## Release notes and API compatibility

Keep [CHANGELOG.md](CHANGELOG.md) and GitHub Release notes aligned. Lead with
what changes for people rendering existing labels and what they need to do.
Compare the previous release and the candidate on each affected interface.

- **Direct rendering API.** Try the same `labelize convert` command, `POST /convert`
  request or Rust, WASM or Android call. Check flags, request and response
  formats, status and exit codes, defaults and signatures. Say which calls
  still work unchanged. For a breaking change, show the old and new calls.
  List new commands and opt-in options as additions when existing calls work.
- **Rendered output.** Render the same input with the same options. Report
  changes to page count, dimensions, layout, missing fields or decoded data
  even when the call stays the same. For barcode fixes, scan the output and
  show the affected command and before/after values. Explain any change to
  the printer data separately from changes to the API. Distinguish raw
  jobs from template values when their encoding rules differ.
- **Low-level Rust API.** Check public types separately for SemVer impact.
  Compile downstream examples that construct or destructure changed structs
  or match enums exhaustively. Check numeric values if callers persist them.
  Scope migration steps to the affected callers and link the field-level
  details. An internal refactor alone needs no API notice.

## Checks by change

Use [CI](.github/workflows/ci.yml) for the current feature combinations.
Keep focused tests in `tests/unit_*.rs` and complete jobs in `tests/e2e_*.rs`.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-features -- -D warnings
cargo test --locked --lib --test 'unit_*' --features skill,vector,playground -- --test-threads=4
cargo test --locked --test 'e2e_*' --features vector -- --test-threads=4
cargo test --locked --features serve,vector --bin labelize --test e2e_cli_encode --test e2e_http_encode \
  --test e2e_vector_output --test e2e_templates --test e2e_text_interfaces \
  --test e2e_png_quality --test e2e_printer -- --test-threads=4
```

### Vector output

For PDF or shared layout changes, follow the [fixture guide](testdata/vector/README.md)
and [independent checks](e2e/vector/README.md). Install Poppler and
`e2e/vector/requirements.txt`. Verify visible native text, embedded fonts,
search order and rendered pixels in PDFium and Poppler. PNG snapshots alone
cannot detect raster PDFs with hidden text.

```sh
cargo test --locked --features vector --test e2e_vector_visual \
  --test e2e_field_parameter_pdf --test e2e_chinese_fonts
python -m unittest discover -s e2e/vector -p 'test_*.py' -v
python e2e/vector/verify_pdf.py --check structure
python e2e/vector/verify_pdf.py --check visual
```

For the full five-language audit, run `cargo run --locked --features vector,serde --example vector_audit -- output/pdf/vector-audit`
then `python e2e/vector/verify_corpus.py output/pdf/vector-audit`.

### Bindings, Playground and documentation

- Keep options, raw bytes and response types aligned across the [HTTP API](docs/API.md),
  [OpenAPI schema](src/playground/openapi.json), [WASM](wasm/npm/README.md)
  and [Android](android/README.md). For Android, run
  `cargo test --locked --manifest-path android/Cargo.toml` and the
  [JNI host checks](e2e/android/README.md). Report device tests separately.
- The hosted [Playground](docs/PLAYGROUND.md) uses [browser WASM](workers/preview-worker.js)
  for PNG previews and validation once ready. Test [the client](src/playground/preview.js)
  during startup and HTTP fallback too. PDF, formatting and image-to-code
  still use the server. The native server handles its own previews.
  Check English and Chinese in both themes at desktop and narrow widths,
  including downloads, share links, drafts and navigation.
- For Worker or WASM changes, match `wasm-bindgen-cli` to `wasm/Cargo.lock`.
  Run `cargo test --locked --manifest-path wasm/Cargo.toml`, `./wasm/build.sh`
  and `node --experimental-vm-modules --test workers/*.test.mjs`. Build the
  [hosted site](workers/README.md) with `python workers/site/build.py --with-preview`
  to include the browser engine. Only refresh intentional demo changes with
  `node workers/demo.test.mjs --update-previews`, inspect `workers/site/assets/demo/`
  and rerun tests.
- Keep references in `docs/` and walkthroughs in `docs/tutorials/`. Link new
  pages from [docs/README.md](docs/README.md). Register bundled pages in
  [tools/docs/build.py](tools/docs/build.py). For bundled Markdown changes,
  use Python 3.11 with `tools/docs/requirements.txt`, run `python tools/docs/build.py`
  and commit `src/playground/docs.html` with its sources. Check the bundle
  and public pages as in [documentation CI](.github/workflows/playground-docs.yml).

```sh
python tools/docs/build.py --check
python workers/site/build.py
python -m unittest discover -s workers/site -p 'test_*.py'
```

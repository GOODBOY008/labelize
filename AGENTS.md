# Labelize agent guide

Labelize renders ZPL, EPL, TSPL/TSC, CPCL and DPL printer jobs to PNG or PDF.
The Rust library powers the CLI, HTTP service, playground, WASM package,
Cloudflare Worker and Android bindings. Image-to-code supports ZPL and TSPL.

## Start here

- Run `git status --short --branch` from the checkout you intend to edit.
  Preserve unrelated changes and review the staged diff before committing.
- Use the current checkout's CodeGraph index for definitions, callers and
  impact. Start with `codegraph_context` when available, then use
  `codegraph_explore` for related source. The CLI equivalents are
  `codegraph context` and `codegraph explore`. Use text search for literals,
  comments and configuration. If the index is missing, ask before running
  `codegraph init -i` unless already authorized.
- Follow [Cargo.toml](Cargo.toml) for feature flags and the Rust edition
  (2024). The default build is the library. Enable `cli` for the binary,
  `serve` for the native HTTP service and playground, and `vector` for
  searchable PDF and scaled PNG.

```sh
cargo build --locked
mkdir -p output
cargo run --locked --features cli -- convert testdata/labels/amazon.zpl -o output/amazon.png
cargo run --locked --features serve,vector -- serve --host 127.0.0.1 --port 8080
```

## Architecture

See [Architecture](docs/ARCHITECTURE.md) for the new-language checklist.
Keep the five printer languages on the same rendering pipeline.

1. Keep input as bytes. [src/lang.rs](src/lang.rs) owns language detection,
   parser dispatch, validation and formatting. Use `parse_labels` or
   `parse_labels_with_text_options` from shared entry points.
2. Resolve syntax, units, font identifiers, metrics, character sets and
   barcode payload conventions in `src/parsers/<language>/`. Pass resolved
   values through the language-neutral intermediate representation in
   `src/elements/`. Add neutral fields when the renderer needs more data.
3. Keep `elements`, `drawers`, `barcodes`, `images` and `text` independent of
   `parsers::`. Keep printer-language tokens out of executable code in
   `drawers` and `text`. [Architecture tests](tests/unit_architecture.rs)
   enforce these boundaries.
4. Keep barcode encoding in `src/barcodes/`. Handle placement, rotation
   and captions in the shared layout. Test decoded payloads, orientation
   and module geometry alongside visual comparisons.
5. Share text and barcode layout between the raster renderer and
   [LabelScene](src/drawers/renderer/scene.rs). Validate output options in
   [src/output.rs](src/output.rs). Use `LabelizeError` at library boundaries.

### Printer commands

| Parser | What to preserve |
| --- | --- |
| [ZPL](src/parsers/zpl/) | `VirtualPrinter` state, `^FS` field completion, `^FO` origins, `^FT` text baselines, `^MU` units, `^FN`/`^XF` stored fields and counted binary `^GFB` data. |
| [EPL](src/parsers/epl/) | Line commands, resident font metrics and the exact binary extent of `GW` graphics, including embedded delimiters and line endings. |
| [TSPL/TSC](src/parsers/tspl/) | Per-label `SIZE`, `DIRECTION`, quoted text and counted `BITMAP` and `PDF417` payloads. Apply `REVERSE` to the finished region. |
| [CPCL](src/parsers/cpcl/) | `!` sessions, header resolution and height, `PAGE-WIDTH`, counted `EG`/`CG` graphics and barcode blocks. `PRINT` and `END` render, `ABORT` discards. |
| [DPL](src/parsers/dpl/) | Actual STX bytes, record lengths, terminators, metric and imperial units, volatile image downloads and `Y` recalls. Respect bottom-left coordinates via `LabelPosition.from_bottom`. Clip fields at the page edge without moving them. |

Use [Languages and examples](docs/LANGUAGES.md) and the
[ZPL command matrix](docs/ZPL_COMMANDS_REFERENCE.md#commands-supported-by-labelize)
for coverage. Consult the [Zebra Programming Guide](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands.html)
when adding or fixing ZPL commands, investigating rendering mismatches
or checking defaults, ranges and interactions. Distinguish printer
specifications, external preview behavior and physical device evidence.

- ZPL parses `^PW` and `^LL`. Preserve the caller's canvas by default.
  `^PW` still constrains print width. Set
  `ZplParseOptions::use_declared_dimensions` to expose declared media sizes.
  Test command timing and inheritance with [job options](tests/unit_zpl_job_options.rs).
- `^IS` saves the completed label. A stored format executes its saves on
  recall. Test `^IL`, `^IM` and `^XG` with saved fonts, offsets and orientation.
  Preserve the limits of 16 Mi pixels, 32,000 dots per dimension, 16 nesting
  levels and 64 MiB of packed bitmap cache per render.
- [Studio templates](docs/PRINT_TEMPLATES.md) use ZPL field markers or
  `LABELIZE-TPL/1` byte directories. Keep validation and escaping in
  `src/template/`. Preview the exact filled bytes sent to the printer.

## Text and fonts

- `TextOptions` defaults to Printer mode. Opt into Unicode with
  `--text-mode unicode`, `text_mode=unicode` or `TextOptions::unicode()`.
  Only infer UTF-8 for a whole valid ZPL text field in Unicode mode.
  Explicit `^CI` settings, including `^CI0`, take precedence. Honor TSPL
  `CODEPAGE` and CPCL `COUNTRY`/`ENCODING`. Preserve barcode and image bytes.
- Resolve printer font selection and links in the parser. For ZPL, preserve
  `^CW` mappings, named and downloaded `^A@` fonts, `^CF` fallback, `^FL`
  links and `^PA` shaping settings. For Unicode fallback, keep graphemes
  together and try selected and linked fonts first.
  In `src/text/`, Auto considers registered faces in order. A BCP 47 locale
  ranks exact matches, parents, then untagged faces, preserving order within
  each rank. The default registry includes a GNU Unifont subset. See
  [Unicode text](docs/LANGUAGES.md#unicode-text) and [custom fonts](docs/USAGE.md#custom-fonts).
- Keep font lookup local and scoped to the job. Test wrapping, shaping,
  bidirectional layout, missing glyphs and PDF search order together.
  Strict glyph checks must fail before writing partial CLI output.
- [ZPL font 0](docs/LANGUAGES.md#zpl-font-0) uses calibrated Roboto Flex
  3.200 outlines for ASCII letters and digits. Roboto Condensed Bold 3.008
  supplies advances and other glyphs. Preserve spacing when changing outlines.
  Ship only calibration data for Helvetica Neue Condensed Bold. Users with
  suitable commercial rights can supply the font through
  `helvetica_neue_condensed_bold`. Keep font licenses and package notices
  in sync when changing embedded assets.

### Labelary international fonts

Resolve `N` (sans), `J` (CJK) and `L` (Arabic) in the ZPL parser after
explicit font remapping. Pass a neutral `FamilyRequest` to the resolver.
Honor explicit selections such as `^CI28` with `^AJN` or `^CFJ` in Printer
mode. Check untagged family defaults before resident substitutes. Regional
variants and general fallback require Unicode mode. Preserve priority for
downloaded fonts and explicit links. Keep ordinary
fields such as `^A0` independent of family registrations.

- Run `python3 -B -m unittest discover -s tools/fonts -p 'test_*.py'` for
  offline pack checks. Keep the default test suite independent of Noto files.
- For [regional glyph checks](docs/LANGUAGES.md#labelary-international-fonts),
  run `python3 tools/fonts/prepare_noto.py --regions all` to fetch the pinned
  fonts and licenses under `output/noto/`. Render the same `^AJN` field with
  `--text-mode unicode --font-config output/noto/fonts.json` and compare
  Auto, `ja-JP`, `zh-CN`, `zh-TW`, `zh-HK` and `ko-KR`. Check Arabic shaping
  and PDF search order with `^PA,1,1` and `^ALN`. Keep font downloads out
  of the runtime and the generated pack out of Git.
- With the full pack installed, verify each region against its own font
  with `cargo test --locked --features cli --test e2e_text_interfaces noto_pack_selects_regional_han_forms -- --ignored`.

## PNG and PDF

Raster output is the default. PNG previews use grayscale antialiasing for
text, circles, ellipses, rounded boxes and diagonals. Preserve binary barcode
and QR modules, including overlaps and fractional scales. Apply edge coverage
to individual fields. Avoid filtering the finished label.

Use `--no-antialias`, HTTP `antialias=false` or Rust `antialias: false`
for a pure black and white PNG. Both PNG modes use 8-bit grayscale samples.
Keep PDF defaults independent of the PNG preview switch. Test the ordinary
and scaled paths with [unit_png_preview](tests/unit_png_preview.rs) and
[e2e_png_quality](tests/e2e_png_quality.rs). For barcode changes, check
both the pixel values and the decoded content.

## Image to code

[src/reverse.rs](src/reverse.rs) emits printer bytes directly. Share
`encode_image_bytes` and `ReverseLanguage` across CLI, HTTP and WASM.
Preserve the input limits of 16 Mi pixels, 32,000 dots per dimension and
128 MiB decoded. Honor EXIF orientation, composite transparency over white
and mark ink where Rec. 601 luminance is strictly below the threshold
(default 128). One pixel represents one dot.

- ZPL `^GFA` uses uppercase hex and set bits for ink. Split on whole rows
  at 99,999 packed bytes per field. The caller supplies the canvas size.
- TSPL `BITMAP` uses inverted bits. Start raw bytes immediately after the
  fifth comma. Keep `POST /encode` response types aligned across native and
  Worker deployments, `text/plain` for ZPL and `application/octet-stream` for TSPL.
- Run `cargo test --locked --test e2e_reverse` for round trips. Compare the
  result to the thresholded input. Follow the [reverse fixture guide](testdata/reverse/README.md)
  for intentional snapshot updates.

## Rendering Change Workflow

For every rendering change, including parsers, elements, fonts, layout,
barcodes and encoders, run both suites and review the generated files.

```sh
cargo test --test e2e_diff_report -- --nocapture
cargo test --test e2e_golden
git status --short -- testdata/
```

Review [all four reports](testdata/diffs/README.md) and the changed comparisons.
Each suite groups rows by printer language. Under
`testdata/diffs/<suite>/<language>/`, `<name>.png` shows the reference on
the left and Labelize on the right. In `<name>_diff.png`, red marks differences.
Use the reported limits to assess regressions. `REPORT ONLY` means the case
has no golden threshold. Open `output/diffs/<suite>.html` locally for search,
filtering, sorting, zoom and mask inspection.

| Report | Inputs and comparison policy |
| --- | --- |
| [Carrier labels](testdata/diffs/labels/README.md) | Carrier examples from `testdata/labels/`. Compare ZPL previews against Labelary. |
| [Unit fixtures](testdata/diffs/unit/README.md) | Focused fixtures from `testdata/unit/`. Check the canvas and reference for each language. |
| [International text](testdata/diffs/labelary_i18n/README.md) | [Labelary FAQ](testdata/labelary_i18n/README.md) captures with original canvas sizes, page differences and foreground overlap. |
| [Reverse encoding](testdata/diffs/reverse/README.md) | Fixed output bytes and exact round-trip pixels from `testdata/reverse/`. |

- For ordinary ZPL comparisons in **both** directories, use
  `default_options()` at 8 dpmm (813 × 1626 dots). The Labelary request
  uses `LABELARY_LABEL_SIZE_IN` (4.005 × 8.01 inches). Converting the
  millimetre dimensions back to inches can shift inverted labels.
- `unit_options()` selects a monochrome 812 × 1624 canvas for specific
  printer-dot tests. Language-declared sizes and independent fixtures can
  differ. The DPL manual preview cases use exactly 300 dpi. See
  [render helpers](tests/common/render_helpers.rs) and
  [language goldens](tests/common/language_goldens.rs).
- The ordinary forward diff counts pixels with a channel difference above
  32. Exact comparisons have separate rules. Check the enforced tolerances
  in the [label](tests/golden/labels.rs) and [unit](tests/golden/unit.rs)
  registries and [fixed reference list](tests/common/language_goldens.rs).
  Document the [comparison policy](docs/DIFF_THRESHOLDS.md). Do not relax
  tolerances or replace a reference just to pass a test.
- **Commit changed comparison PNGs and reports with the rendering change.**
  CI regenerates them and rejects a dirty `testdata/`.

For new ZPL fixtures, use sanitized, shareable jobs. The following network
test scans both directories and requests missing ordinary ZPL references
from Labelary. Existing PNGs and fixed independent references are preserved.

```sh
cargo test --test e2e_labelary bootstrap_golden_pngs -- --ignored --nocapture
```

Register the case and its tolerance in the appropriate suite. Document its
[provenance](docs/TEST_CORPUS.md), then run the workflow above. Include the
source and reference PNG. Check bootstrap logs because missing references
can trigger network requests or local renderer baselines during regular
tests. Identify those baselines explicitly. See
[TSPL baselines](docs/TSPL_BASELINES.md) and
[CPCL and DPL references](docs/TEST_CORPUS.md#cpcl-and-dpl).

## Checks by change

Follow [Testing](docs/TESTING.md) and the [CI workflow](.github/workflows/ci.yml).
Put focused cases in `tests/unit_*.rs`, whole jobs in `tests/e2e_*.rs` and
helpers in `tests/common/`. Run the applicable groups from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --all-features -- -D warnings
cargo test --locked --lib --test 'unit_*' --features skill,vector,playground -- --test-threads=4
cargo test --locked --test 'e2e_*' --features vector -- --test-threads=4
cargo test --locked --features serve,vector --test e2e_cli_encode --test e2e_http_encode \
  --test e2e_vector_output --test e2e_templates --test e2e_text_interfaces \
  --test e2e_png_quality -- --test-threads=4
```

### Vector output and text

For PDF or shared layout changes, follow the [vector fixture guide](testdata/vector/README.md)
and [independent checks](e2e/vector/README.md). Install Poppler and the
Python dependencies in `e2e/vector/requirements.txt` first.

```sh
cargo test --locked --features vector --test e2e_vector_visual \
  --test e2e_field_parameter_pdf --test e2e_chinese_fonts
python -m unittest discover -s e2e/vector -p 'test_*.py' -v
python e2e/vector/verify_pdf.py --check structure
python e2e/vector/verify_pdf.py --check visual
```

Verify visible native text, embedded fonts, logical search order in PDFium
and Poppler, and the rendered page. PNG snapshots alone cannot detect a
raster PDF with hidden text. Keep reference updates explicit and reviewed.

### Bindings, services and documentation

- Keep byte handling, options, errors and output types consistent across
  affected entry points. Check the [HTTP API](docs/API.md),
  [OpenAPI schema](src/playground/openapi.json) and package declarations.
- For [WASM](wasm/npm/README.md) and Worker changes, run
  `cargo test --manifest-path wasm/Cargo.toml`, then `./wasm/build.sh`
  with the matching wasm-bindgen CLI before running
  `node --experimental-vm-modules --test workers/*.test.mjs`. If a rendering
  change intentionally affects demo PNGs, regenerate them with the rebuilt
  WASM using `node workers/demo.test.mjs --update-previews`. Review the
  images under `workers/site/assets/demo/` and rerun the tests.
- For [Android](android/README.md), run `cargo test --manifest-path android/Cargo.toml`
  and the [host JNI smoke check](e2e/android/README.md) as applicable.
  Report host checks and physical device tests separately.
- Keep maintained references in `docs/` and walkthroughs in its only
  subdirectory, `docs/tutorials/`. Link new pages from the
  [documentation index](docs/README.md). Keep fixtures in `testdata/`,
  runnable checks in `e2e/` and temporary reports in ignored `output/`.
- Register bundled pages in `tools/docs/build.py`. For bundled Markdown
  changes, install `tools/docs/requirements.txt`, run `python tools/docs/build.py`
  and `python tools/docs/build.py --check`, and commit the generated
  `src/playground/docs.html` with its sources. Check the static site with
  `python workers/site/build.py` and
  `python -m unittest discover -s workers/site -p test_docs.py` as in
  [documentation CI](.github/workflows/playground-docs.yml).
- For playground changes, check English and Chinese at narrow and desktop
  widths in both themes. Exercise previews, downloads, draft preservation,
  share links and navigation between Playground, API and Documentation.

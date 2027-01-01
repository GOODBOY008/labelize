# Testing and golden references

[Documentation index](README.md)

Run commands from the repository root. Use the checks relevant to the change;
the complete CI configuration is in [ci.yml](../.github/workflows/ci.yml).

## Rust and process tests

```sh
cargo test --locked --lib --test 'unit_*' --features skill,vector
cargo test --locked --test 'e2e_*' --features vector
cargo test --locked --features serve,vector \
  --test e2e_cli_encode --test e2e_http_encode --test e2e_vector_output
cargo fmt --all -- --check
cargo clippy --all-features -- -D warnings
```

Unit tests cover parsers, neutral IR, layout, encoders and architecture
invariants. E2E tests exercise complete conversion and image-to-code round
trips. The `serve` feature enables tests that launch the real HTTP server;
`vector` enables scene/PDF coverage. Ignored bootstrap and diagnostic tests
are explicit operations, not part of the ordinary passing-test count.

## Engine benchmarks

Use the [Criterion suite](../benches/engine.rs) to measure a single label in
an already running Rust process. For the time an SDK caller waits for a PNG,
start with `png/order/zpl`. The input bytes are in memory. Timings exclude file
I/O, startup, network requests and checks of the finished output.

```sh
# Run each case once with correctness checks, as in CI.
cargo test --locked --bench engine --features vector

# Measure all 30 cases in an optimized build. Omit --features vector for 26.
cargo bench --locked --bench engine --features vector

# Measure just the five order previews.
cargo bench --locked --bench engine --features vector -- '^png/order/'

# Compare complete vector PDF export with encoding the same prebuilt scene.
cargo bench --locked --bench engine --features vector -- '^pdf_vector'
```

| Group | Timed work | Inputs |
| --- | --- | --- |
| `parse` | Parse bytes in a known language into labels | All eight jobs |
| `png_preparsed` | Draw an already parsed label and encode PNG | All eight jobs |
| `png` | Detect the language, parse, draw and encode PNG | All eight jobs |
| `pdf_raster` | Convert printer bytes to an image-backed PDF | ZPL order and Amazon |
| `pdf_vector` | Convert printer bytes to a searchable PDF with the `vector` feature | ZPL order and Amazon |
| `pdf_vector_encode` | Encode a prebuilt `LabelScene` as a searchable PDF with the `vector` feature | ZPL order and Amazon |

The [first order](../testdata/templates/README.md) prints text, Code 128
and QR at 800 × 400 dots in ZPL, EPL, TSPL, CPCL and DPL. The DPL job also
downloads a bitmap. Three larger ZPL jobs use 813 × 1626 dots for the
[Amazon label](../testdata/labels/amazon.zpl), [DHL Paket graphics](../testdata/labels/dhlpaket.zpl)
and [Arabic text shaping](../testdata/unit/text_auto_script.zpl). All cases
use 8 dots/mm and PNG previews use the default antialiasing.

The suite checks the language, single-label count, dimensions and visible
ink. Both PNG paths must produce identical decoded pixels. Each PDF must
open with one page of the expected size and contain the raster image or
searchable fixture text. The prebuilt scenes must produce the same PDF bytes
as the direct conversion before timing starts. The [golden tests](#raster-goldens)
check fidelity against the reference images separately.

### Compare revisions

Run the first command on the reference revision, then the second on the
candidate. Use the same checkout and target directory, an idle machine,
the same Rust toolchain, features, fixtures and benchmark code. Record both
commit IDs, CPU model and `rustc -Vv` with results you share.

For tags that predate this suite, use a disposable checkout of each tag.
Copy the same benchmark, its `Cargo.toml` entries and the eight input files
into both. Keep the tag's locked dependency versions and adapt the parser call
to match that tag's file conversion behavior. Give each checkout its own
Cargo target directory and set `CRITERION_HOME` to one shared absolute path
for reports. This avoids reusing a different checkout's compiled engine when
two commits share a package version.

Check that the revisions do comparable work. For example, Labelize 1.14.0
enabled PNG antialiasing by default. When testing an upgrade across that
boundary, measure the defaults users will see and repeat with the same
explicit `antialias` setting in `RenderOptions` and `DrawerOptions` on both
revisions. Check for changed pixels and barcode payloads before attributing
a timing difference to the implementation.

```sh
cargo bench --locked --bench engine --features vector -- --save-baseline main
cargo bench --locked --bench engine --features vector -- --baseline main
```

The first command replaces the local `main` baseline. The second preserves it.
Criterion writes reports under `target/criterion/` by default. Each case
warms up for one second and collects 30 samples with a three-second target.
Read the time estimate and its 95% confidence interval per case. One element
is one label, so `elem/s` is labels per second. Parsing also reports bytes
per second.

Investigate a slowdown when the time change exceeds 5% in two independent
comparisons and Criterion reports a regression both times. Rerun any noisy
comparison on a quiet machine. CI fails on incorrect output and leaves timing
decisions to the reviewer.

## Studio compatibility

For changes to printer semantics, run the Studio checks in the
[required Test job](../.github/workflows/ci.yml) against the exact Studio revision
pinned there. With both checkouts side by
side, Python 3.11+ and the workflow's Pillow, pypdfium2 and zxing-cpp
versions from [the pinned requirements](../e2e/vector/requirements.txt)
installed, run the following from the Labelize root.

```bash
python3 .github/scripts/studio_contract.py ../labelize-studio
```

The script copies the Studio adapter to a temporary directory. It replaces
the copy's exact SDK pin, verifies Cargo selected this checkout, and checks
that the host still uses the separate engine. It exercises the CLI, real
daemon, engine, native template offsets and scans, PNG and PDF delivery,
declared copies, loopback capture and whole-job rejection. It never registers
a system printer. Both repositories keep their own manifests and lockfiles.
The adapter tests cover the native symbol positions at 8 and 12 dots/mm,
field origins, missing inputs, cache invalidation and media reasons. The
[archived job checks](../.github/scripts/studio_history.py) also compare two
sets of shipping templates, verify the filled bytes and read each order
number from both the Code 128 and the QR code. The risk cases bind longer
records into the original template. Submit those same bytes to the daemon
for raster and vector PNG and PDF. All 40 intact controls must save directly
and scan correctly. The 20 damaged jobs must publish nothing until explicit
confirmation, reject replay and deliver exactly once after approval.

The same isolated build runs six pairs of visible and deliberately hidden
barcodes, checks the standalone templates and reopens their original bytes.
It submits 112 design jobs, eight short and long records and five bitmap ZPL
exports through the real daemon. Of those 125 jobs, 62 require explicit
approval for barcode damage. The other 63 must save directly. Replay,
a generic warning decision or a decision for another destination cannot
authorize an export. Keep the tests for missing artwork, damaged modules
after filling, old clients and receipt recovery in the pinned adapter.

The same Linux job checks the candidate with the checksum-pinned Studio
0.6.1 daemon. This older host cannot approve damaged barcodes. It must refuse
those jobs, save the following intact labels and restore its bundled engine.
The separate Studio release gate also checks the pinned v3 host.

The [device contract](../.github/scripts/studio_device.py) builds an isolated
copy of the SDK with one additional quiet module for Code 128. With the same
Studio source and daemon it checks capabilities, measured margins, rejection
before submission, template coordinates, decoded output and a return to the
original engine. The modified engine and spool are temporary. Neither is
installed. The normal dependency trees of the desktop, daemon, core and
updater must remain free of the rendering SDK.

Update the workflow's immutable Studio revision when the adapter changes.
Use a reviewed commit containing the matching adapter, including when
testing a new SDK before its registry release.

## Raster goldens

| Fixture directory | Canvas | Purpose |
| --- | --- | --- |
| `testdata/labels/` | 813 × 1626 px (101.625 × 203.25 mm) | Carrier captures, templates and synthetic carrier demos |
| `testdata/unit/` | 813 × 1626 px for standard ZPL, 812 × 1624 px for printer-dot tests | Focused fixtures, including language-declared sizes and 300 dpi DPL captures |
| [`testdata/labelary_i18n/`](../testdata/labelary_i18n/README.md) | Original Labelary viewer sizes | International text examples with pinned inputs, PNGs and offline font subsets |
| `testdata/reverse/` | Fixture-specific | Frozen generated ZPL/TSPL bytes and exact decoded pixels |

[Test corpus](TEST_CORPUS.md) records input and reference provenance.
References include Labelary captures, other external renderers, analytically
constructed masks and local renderer baselines. A local baseline
detects regressions but cannot independently prove printer accuracy.
[Diff thresholds](DIFF_THRESHOLDS.md) explains the per-fixture tolerances.

After changing rendering logic:

```sh
cargo test --test e2e_diff_report -- --nocapture
cargo test --test e2e_golden
```

Open the [report index](../testdata/diffs/README.md) and choose
[carrier labels](../testdata/diffs/labels/README.md),
[unit fixtures](../testdata/diffs/unit/README.md),
[international text](../testdata/diffs/labelary_i18n/README.md) or
[reverse encoding](../testdata/diffs/reverse/README.md).
Each report groups cases by printer language and shows measured differences
beside their limits. `REPORT ONLY` marks cases without a golden threshold.
For example, run `cargo test --test e2e_golden golden_upce` to check UPC-E,
then `cargo test --test e2e_diff_report diff_report_unit` to refresh the
[unit report](../testdata/diffs/unit/README.md#zpl).

Under `testdata/diffs/<suite>/<language>/`, `<name>.png` shows the reference
on the left and Labelize on the right. The corresponding `<name>_diff.png`
marks differing pixels in red. Keep source and reference files in their
original fixture directory. Commit changed comparisons, masks and reports
with the rendering change. CI regenerates them and rejects uncommitted
differences under `testdata/`.

For offline review, open `output/diffs/<suite>.html` in a browser, for example
`output/diffs/unit.html`. You can search, filter and sort cases, zoom in and
inspect masks. The viewer uses relative links to PNGs in `testdata/` so keep
it in the checkout. Git ignores these local HTML files.

For a new ZPL fixture, add its source to the appropriate directory, then fetch
the missing reference:

```sh
cargo test --test e2e_labelary bootstrap_golden_pngs -- --ignored --nocapture
```

This requires network access and does not overwrite existing references.
After reviewing the PNG for a sanitized ZPL input, record the
[Labelary request and response hashes](../testdata/labelary/README.md)
with `python3 testdata/labelary/audit.py --live --record unit/foo.zpl`
(replace the example path). A failed request leaves the hashes unchanged.
ZPL cases reject local snapshot updates.
Register the case in the [label](../tests/golden/labels.rs) or
[unit](../tests/golden/unit.rs) registry in the appropriate language group.
For example, `golden_foo: "foo" => 1.5,` gives `foo` a maximum difference
of 1.5%. Use `=> Fixed` for an independent unit case whose limit comes from
the [fixed reference list](../tests/common/language_goldens.rs).
`_: "foo" => ReportOnly,` explicitly includes a comparison without a golden
test. Some of these cases have separate checks, such as the isolated InPost
QR test in `tests/unit_zpl_qr.rs`. Record provenance and run both suites.
Do not replace a reference or relax a tolerance only to make a failing
test pass. Reverse snapshots have their own
[explicit update procedure](../testdata/reverse/README.md).

Run `cargo test --test e2e_golden golden_labelary_i18n` to check the
[Labelary FAQ samples](../testdata/labelary_i18n/README.md) offline. Run
`cargo test --test e2e_diff_report diff_report_labelary_i18n` to regenerate
just their comparisons. The fixed samples bypass all reference bootstrapping.

## Vector PDF and PNG

Vector output needs several independent checks:

| Check | What it establishes |
| --- | --- |
| PDF structural goldens | Executed painting text, paths, curves, images, used embedded fonts and physical page sizes |
| Search and extraction | Expected logical strings found through PDFium search and recovered by PDFium/Poppler |
| Negative controls | Raster PDFs, including raster pages with hidden searchable text, cannot satisfy the native-content probe |
| PNG visual goldens | Stable layout, glyph shapes and clipping in scene PNGs and independently rendered PDFs |
| CLI/HTTP E2E | Options, errors, PNG resolution, page order, quantities and mixed-size multipage output |
| Complete corpus audit | Barcode payload preservation and spatial agreement with both PDFium and Poppler |

PNG snapshots are the appearance check. They do not prove that a PDF contains
native vector content, and searchability alone does not prove visible native
text. Normal tests never create or overwrite vector references.

`e2e_field_parameter_pdf` exports isolated horizontal, reverse and vertical
text PDFs through the public API. `e2e/vector/test_field_parameters.py` checks
painting text and embedded Unicode fonts, rejects raster images, searches
the logical strings and compares both independent PDF readers against the
shared-layout PNGs at 3x. The CI vector job runs this alongside the fixed
goldens; these checks never update a reference.

Run the fixed goldens and process checks using
[the vector fixture guide](../testdata/vector/README.md#run-the-checks).
Run the full corpus and diagnostic controls using
[the independent verification guide](../e2e/vector/README.md).
That verifier preserves the baseline whole-page barcode payload set at each
tested resolution and requires zero ink outside one source dot at 3x;
failed pages are not skipped. Generated reports and images belong under
`output/` and CI artifacts, not `docs/`.

For intentional renderer changes, inspect structural contracts, visual diffs
and decoded payloads before following the fixture guide's
[baseline update procedure](../testdata/vector/README.md#explicitly-update-a-reviewed-baseline).
Keep source bitmap, font coverage and PDF-reader limitations from
[Vector output](VECTOR_OUTPUT.md#hybrid-output-and-fidelity-boundaries) in view.
Software comparisons do not establish physical printer or device behavior.

## Platform checks

- The [WASM and Worker CI job](../.github/workflows/ci.yml) builds the
  [WASM package](../wasm/npm/README.md), runs binding unit tests and executes
  the Worker/playground JavaScript tests.
- [Android build and tests](../android/README.md) and the
  [Kotlin/JNI host smoke check](../e2e/android/README.md) cover the mobile wrapper.
  Host JNI checks are separate from tests on an Android device.
- [HTTP E2E script](../e2e/http/test_http.sh) exercises a running service.
  [Docker publishing](DOCKER_PUBLISHING.md) describes container smoke checks.

## Playground documentation

The Markdown guides are compiled into the self-contained playground. After
editing docs, [regenerate the bundle](README.md#update-the-built-in-docs), then run:

```sh
python tools/docs/build.py --check
node --test workers/playground.test.mjs workers/api.test.mjs
cargo test --lib --features playground playground::
```

The compiler verifies internal page and section links and detects stale
bundles. JavaScript checks cover the embedded scripts and example metadata;
the Rust suite renders every runnable documentation example and checks its
pixel dimensions and nonempty output. CI enables `playground` alongside `vector` for these tests. The command
above also checks a raster-only build locally.

For navigation changes, serve locally and check docs search, empty results,
deep-link reloads, browser back, copying code and loading examples. Confirm
that switching views preserves the editor draft and that share-link reloads
restore source and settings. Check both themes, English/Chinese navigation,
PDF downloads and widths from 320 to 1440 pixels. Documentation content is
English; the surrounding controls follow the playground's language setting.

Also check `#api` deep links, draft preservation across all three views,
request cancellation, image previews, binary file downloads and copied
examples. The API tests exercise the shipped request/response code and run
the generated cURL, Node.js and Python examples against an HTTP byte echo.
Worker tests use the actual WASM for conversions and separately inject an
initialization failure to prove preflights/schema work without the engine.

# Vector PDF structure and visual regression fixtures

[Compare all scene PNGs and PDFium renders with Labelary](../labelary/vector/).
The external report uses original ZPL or labeled indirect equivalents and
lists exact and thresholded differences separately.

These are fixed regression baselines for the opt-in vector backend, separate
from the existing Labelary/reference-renderer raster goldens. The original ten
visual cases were captured from `d136aa222bc7afab503f98da4e1db753306bf070`, after
the 173-page independent PDFium/Poppler corpus check passed. The native-content
probe and PDF structural baselines extend that coverage without changing the
original images. They preserve the reviewed implementation; they are not new
printer-vendor reference images.

The layout change based on `16abfeb` refreshes 20 local images at 1×
and 3×. In the FedEx scene PNGs 94 and 26,586 pixel values change,
respectively. Each is now the exact 180° rotation of the same scene
with `^PON`. PDF output for this case is unchanged. The two EPL showcase
PNGs now match the half-turn of `ZT` exactly. Their PDFium baselines
also change with `ZB`. In the DPL 2D case translating only the two QR
regions down by 64 source dots reproduces all four new PNG and PDFium
baselines exactly. Fixed-width text changes the EPL showcase, TSPL real
probe and CPCL manual examples. The latter two account for eight of the
updated images. Two pixel-defined regions change their rectangle counts.
The TSPL reverse block uses 102 rectangles instead of 104. The CPCL text
overlapping UPC-A uses 50 instead of 49. Both keep
the same fonts, painted text counts, page sizes and decoded payload sets.

In the EPL showcase, the PDF draws ten plain zeros as outlines. Of the
325 text runs, ten supply search text for those zeros and 315 paint ink.
Viewer tests search for `2026-0906-0417` and `010-0100` across the
corrected digits. All seven barcode payloads still decode at both scales.

The pitch check places each character of `SCAN QR FOR PROOF OF DELIVERY`
at its explicit 10-dot column. For the TSPL probe it places the two font 3
lines at 16- and 32-dot intervals. After removing the fractional advance
error, those controls match the entire lines exactly. This accounts for
three changed 3× scene pixels in EPL and two in TSPL, plus the 1× PDFium
snapshots of those lines and the 3× PDFium snapshot in TSPL.

The remaining two PDFium images cover `100200` in `unicode-text`. Its
`1` and `2` now use native painted text beside the four corrected zeros.
The field keeps all six searchable characters and both scene PNGs.
The [field probes](../../e2e/vector/test_field_parameters.py) also
compare a tall EPL code and white digits on black in PDFium and Poppler.
See [independent layout checks](../../docs/TEST_CORPUS.md#layout-and-transform-fixtures).

The graphics update based on `1a074db` replaces polygon approximations
with shared cubic paths for circles, ellipses and rounded boxes. The
`native-content` and `unit-tspl_graphics-001` cases cover the changes.
The latter also paints paper in the overwrite bitmap. Its opaque black
and white runs are PDF paths. The two scene snapshots and the PDFium
snapshots for each affected case are local regression baselines.
[Independent masks and Labelary captures](../../docs/TEST_CORPUS.md#graphics-and-image-fixtures)
cover the printer jobs separately.

The same update aligns solid PDF rectangle edges and their opaque
masks. This prevents a one-device-pixel line in an erased region, as
exercised by `dpl_graphic_xor`. The edge correction affects nine PDFium
snapshots across seven cases (`labels-fedex-001`, `labels-bpost-001`,
`labels-canadapost-001`, `labels-epl2_showcase-001`, `unit-tspl_real_probe_full-001`,
`unit-tspl_graphics-001` and `unit-cpcl_manual_examples-001`).
Compared with the same-scale scene, 3,022 of the 3,026 changed pixels
moved closer in gray value. The remaining four are light edge samples
on `bpost`. None switched to the wrong side of the ink threshold, and
no existing decoded barcode was lost.

The barcode caption update based on `15f15a8` refreshes the 1× and 3×
PNG and PDFium snapshots for `labels-bpost-001` and `labels-canadapost-001`.
Pixel changes are confined to the human-readable line under each barcode.
The decoded payloads, PDF structure expectations and external printer
references are unchanged.

The bitmap font correction for [#231](https://github.com/GOODBOY008/labelize/issues/231)
refreshes the 1× and 3× scene and PDFium snapshots for `labels-fedex-001`.
Font D now accounts for 167 painted runs in regular DejaVu Sans Mono.
The 56 font B runs keep the bold face with corrected bearings. Rendering
the same job without its B and D fields produced identical old and new
images at both scales. PDF text, Code 128 and PDF417 payloads, and the
independent Labelary capture are unchanged.

The retail barcode audit against `427023d` refreshed the 1× and 3× scene
and PDFium images for three cases. In `labels-bpost-001` and
`labels-canadapost-001` the changes stay inside the caption rows. In
`unit-cpcl_manual_examples-001` the inclusive CPCL width and retail quiet
zones move the bars. The PDF now paints 163 closed paths instead of 167.
The existing payload contract still requires `HORIZ.`, `ACME-991` and
`401234567848` at both scales. The scanner and search expectations and
external captures are unchanged.

The text and font changes based on `9a8eaab` refresh five cases at
1× and 3× in both the PNG scene and the PDFium render. The changed
areas in `labels-fedex-001` and `unicode-text` are the bottom bitmap
rows and the OCR digits respectively. `unit-tspl_real_probe_full-001`
moves the 90° text about its first cell. `labels-epl2_showcase-001`
now uses fixed-pitch outlines for all 325 native runs. The QR under
the scan instruction overlaps text, so its local background and ink
bring the painted path count to 24. In `unit-cpcl_manual_examples-001`,
12 regular monospace runs and three proportional runs replace the old
bold face. The local text and barcode overlap now produces a page
with 158 closed subpaths. The 14
distinct barcode payloads across the five scenes agree before and after
at both scales. Search expectations and all external images stay fixed.
The reference printer jobs still use their original coordinates. In
particular the EPL carrier line reaches past the right edge.

`cases.json` selects twelve cases spanning all five languages: native glyph
placement, source bitmap QR/barcodes, shipping labels, crossing EPL lines,
TSPL physical dimensions and compositing, CPCL barcodes, DPL bottom-origin
graphics, one-dot and shallow multi-dot diagonals, Unicode/rotated text, and native
text/curves/QR. The multi-dot fixture covers widths 2, 3 and 8 in both
directions; unit tests independently require exact raster pixels at 1x/3x
and preserve later overpainting in the affected regions.

The migrated source fixtures live in `fixtures/`: `text.zpl` covers Unicode
and rotated text, while `regression/` holds the additional samples included in
the complete 174-page corpus. Corpus verification commands are maintained in
[`e2e/vector/README.md`](../../e2e/vector/README.md).

## What each check proves

- **PDF structure:** `pdf-structure.json` records executed text, paths, curves
  and image draws, page dimensions, and the embedded fonts actually used.
  The inspector follows invoked Form XObjects with inherited graphics state;
  unused resources do not count. Invisible/clip-only text and zero-opacity or
  collapsed text are recorded separately from painting text. Both image
  XObjects and inline images count as raster content. Object numbers, font
  subset prefixes, compression and metadata are excluded from the baseline.
- **Native-content requirement:** `native_content.zpl` must produce a PDF with
  painting text, native curves and **zero raster image draws**. This handwritten
  requirement is enforced even during baseline updates. A raster PDF, including
  one with searchable hidden text, must fail. Other cases can intentionally
  contain source bitmaps or hybrid output; they have their own fixed contracts.
- **Searchable text:** expected phrases in `cases.json` must be found using
  PDFium's actual text-search API and recovered by both PDFium and Poppler text
  extraction. This covers Unicode accents, rotated and wrapped text, and the
  searchable layer accompanying corrected resident-font glyph outlines.
  Searchability alone does not prove native painting text. Source bitmap text
  is not OCR'd and has no searchability guarantee.
- **Visual appearance:** every case has monochrome 1x and antialiased 3x scene
  PNGs, plus independent PDFium renderings at 1x and 3x. The native probe also
  has an 8x PDF rendering: **49 committed PNG files**. Comparison is pixel-exact.
  These images catch layout, clipping and glyph-shape regressions; they do not
  establish vector structure. `golden/pdf-barcodes.json` separately freezes the
  decoded payloads so a shared raster/vector regression cannot redefine them.

The structural inspector is a regression check for Labelize's output, not a
complete PDF renderer: clipping, occlusion, colour and actual glyph appearance
remain the responsibility of the visual checks. Raw PDF bytes are not golden
snapshots because serialization changes need not affect document semantics.

`mixed_sizes.tspl` is a process-test fixture: a 40 x 30 mm page followed by a
50 x 20 mm page. `quantity.zpl` uses `^PQ` to produce two copies of the first
format and one of the second. CLI and HTTP tests check page selection, order,
quantity, physical dimensions, overrides, and separate numbered CLI files.

## Run the checks

```sh
cargo test --locked --features serve,vector --test e2e_vector_visual --test e2e_vector_output --test e2e_field_parameter_pdf
python -m pip install -r e2e/vector/requirements.txt
# Install Poppler's pdftotext/pdftoppm with the platform package manager.
python -m unittest discover -s e2e/vector -p 'test_*.py' -v
python e2e/vector/verify_pdf.py --check structure
python e2e/vector/verify_pdf.py --check visual
# Omitting --check runs both layers.
```

The Python PDFium package/bundled engine is pinned in `requirements.txt`.
The field-parameter export target additionally writes isolated horizontal,
reverse and vertical text cases. Python tests check their visible native text,
searchability and geometry in PDFium and Poppler without replacing references.
Reference capture used macOS arm64, PDFium via pypdfium2 5.14.0, Poppler 26.10.0,
and the embedded repository fonts. Generated PNGs/PDFs and failure diagnostics
are written under ignored `output/vector-golden/`, with separate structure and
visual JSON reports. Missing references fail; normal tests never bootstrap or
replace them.

On every PR and push to `main` or `master`, Linux runs the Rust visual goldens
and CLI/HTTP tests. The Windows build runs the CLI and HTTP scripts against
the release executable it uploads. A separate Linux job checks PDF structure,
searchability, negative controls and fixed visual snapshots.

The full Windows Rust suite runs on pushes to `main` or `master` and on PRs
that change [the CI workflow](../../.github/workflows/ci.yml). Branch pushes
also check the complete PDF corpus in **both PDFium and Poppler**. The audit
checks barcode payloads and spatial agreement at 1x and 3x. CI uploads the
verification reports and includes viewer images when the corpus audit fails.

## Explicitly update a reviewed baseline

```sh
cargo test --locked --features vector --test e2e_vector_visual export_vector_golden_candidates -- --ignored
cargo test --locked --features vector --test e2e_field_parameter_pdf
python -m unittest discover -s e2e/vector -p 'test_*.py' -v
python e2e/vector/verify_pdf.py --update
cargo test --locked --features serve,vector --test e2e_vector_visual --test e2e_vector_output --test e2e_field_parameter_pdf
python e2e/vector/verify_pdf.py
```

Inspect changed structural contracts, images and payloads, rerun the complete
independent corpus check after renderer changes, and commit the references with
the intentional change. Updates are forbidden when `CI` is set. Do not update
snapshots merely to make a failing test pass; establish the intended change first.

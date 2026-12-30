# Test corpus and reference provenance

[Documentation index](README.md)

Use this ledger to distinguish captured inputs, adapted templates, synthetic
fixtures, external reference images and renderer baselines. Test execution and
reference-update rules live in [Testing](TESTING.md).

- [Independent page and drawing references](#independent-page-and-drawing-references) cover all five languages.
- [Forms and clock fields](#forms-and-clock-fields) compare 19 pages with Labelary and check fixed data separately.
- [Layout and transform fixtures](#layout-and-transform-fixtures) cover origins, coordinate reuse, rotation and reflection.
- [Graphics and image fixtures](#graphics-and-image-fixtures) cover drawing commands, binary framing, composition and repeated artwork.
- [Text and font fixtures](#text-and-font-fixtures) cover field geometry, text bytes and search order.
- [ZPL and EPL](#zpl-and-epl): carrier captures, production templates and demos.
- [TSPL](#tspl): real input sources and reference capture provenance.
- [CPCL and DPL](#cpcl-and-dpl): vendor examples, manual samples and payload tests.

The [Labelary audit](../testdata/labelary/README.md) covers the original
requests for both forward ZPL suites. SHA-256 checks bind each input to its PNG.
The [cross-language report](../testdata/labelary/comparisons/README.md)
compares every golden page with Labelary. For other printer languages
it identifies the equivalent ZPL and preserves the native regression test.
Specialized fixtures keep their provenance beside the data.
[Labelary international text](../testdata/labelary_i18n/README.md),
[reverse encoding](../testdata/reverse/README.md),
[vector output](../testdata/vector/README.md), and
[Legacy DataMatrix](DATAMATRIX.md#legacy-ecc-000-140).

## Independent page and drawing references

The five jobs in [testdata/page-order](../testdata/page-order/) print the same
two 64×40-dot pages at 8 dpmm. The first has an upper-left corner mark and a
detached bar. The second moves the marks across the label. Labelary rendered
[the two ZPL pages](../testdata/page-order/two_pages.zpl) at 8 dpmm and
0.317 × 0.2 inches, using page indices 0 and 1. The other four languages
share these marks as an indirect ZPL comparison. The `e2e_page_order` test
checks detection, page count, order, and every pixel in the original and
formatted jobs. Independently verify both captures against the exact
rectangle coordinates with `python3 testdata/page-order/generate_references.py`
(Pillow).

The six single-label references below run through both `e2e_golden` and
`e2e_diff_report`. Tests require the committed inputs and PNGs, compare exact
dimensions and pixel values, and run offline. Run the drawing cases with
`cargo test --test e2e_golden spec_` and the two-page jobs with
`cargo test --test e2e_page_order`.

| Fixtures | What the images verify | Source |
|---|---|---|
| `epl_spec_line_order`, `epl_spec_gw` | Black, white and overlapping XOR regions in draw order. Cleared-bit ink, byte order and the next command after a counted binary graphic. | [Zebra EPL2 Programming Guide, pp. 110, 117–120](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf#page=110) and [Zebra's GW byte example](https://cpws.zebra.com/cpws/docs/eltron/gw_command.htm) ([archived copy](https://web.archive.org/web/20220927071426id_/https://support.zebra.com/cpws/docs/eltron/gw_command.htm)) |
| `dpl_spec_offsets`, `dpl_spec_recall` | Bottom-left placement across metric and imperial offsets. Repeat rows in a native image download, two independent magnifications, and clipping at the right paper edge. | [Honeywell DPL Command Reference, label-formatting commands](https://prod-edam.honeywell.com/content/dam/honeywell-edam/sps/ppr/en-us/public/products/printers/common/documents/sps-ppr-dpl-88-2360-01-b.pdf) and [Datamax I & W Class manual, Appendix O](https://www.waigha.com/files/datamax/I/i__w_programmers_manual_c.pdf#page=161) |
| `zpl_spec_field_reverse`, `zpl_spec_by_defaults` | Reversal of overlapping fields at a shifted label home and reset after `^FS`. Code 39 module/ratio/height inheritance and a single-field height override. | [Zebra field reverse](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-fr.html) and [barcode field defaults](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-by.html) |

The EPL `GW` input carries 24 raw bytes, including embedded line endings.
The parser and formatter tests exercise both the comma and line-feed
delimiters after the height and verify that the next command starts after
exactly the declared byte count. In vector PDF this fixture embeds a 24×8
image with an alpha mask. At one pixel per printer dot, Cairo reproduced the
reference exactly. Poppler Splash and PDFium sampled some bitmap edges
differently. At five pixels per dot, all three viewers matched the reference
at every source-dot center.

The EPL and DPL reference images use an 812×1624 canvas. Their independent
generators are `testdata/unit/generate_epl_spec_references.py` and
`testdata/unit/generate_dpl_spec_references.py` (Python and Pillow).
The ZPL PNGs are unmodified Labelary captures from 2026-12-01 at 813×1626.
The [capture manifest](../testdata/unit/zpl-spec-provenance.json) records the SHA-256 digests of the posted jobs and returned PNGs.
To repeat a capture for inspection, run the following from the repository root
with either ZPL fixture name. The command writes a separate file.

```sh
name=zpl_spec_field_reverse
curl --fail --silent --show-error -H 'Accept: image/png' \
  -H 'Content-Type: application/x-www-form-urlencoded' \
  --data-binary "@testdata/unit/${name}.zpl" \
  https://api.labelary.com/v1/printers/8dpmm/labels/4.005x8.01/0/ \
  -o "/tmp/${name}.png"
```

## Forms and clock fields

The [unit report](../testdata/diffs/unit/README.md#zpl) compares all seven
`zpl_syntax_*` jobs directly with Labelary. Each PNG in [unit](../testdata/unit/)
is the response to the original ZPL beside it. The [capture manifest](../testdata/syntax-display/labelary/manifest.json)
pins the original and expanded inputs and both sets of responses. All seven
original jobs have visible differences. Four also differ from their own
expanded versions in Labelary. See the [masks and interpretation notes](../testdata/syntax-display/README.md#labelary-comparison).

The [numbered-field goldens](../tests/common/zpl_field_goldens.rs) check the
optional Labelary preview against those **same four original PNGs**. Four
explicit-field probes reproduce the captured pixels. Four portable rewrites
have separate Labelary responses and must preserve the native print output
in both modes. A reversed pair of `^FN2` assignments tests which value
appears in the template and which one prints at the origin.
Eight more captures test font A with `^FO` and `^FT` at nine
magnifications and four orientations. The [field manifest](../testdata/syntax-display/fields/manifest.json)
pins these inputs, responses and the JSON field traces.

The 11 EPL, TSPL, CPCL and DPL jobs have [hand-written ZPL equivalents](../testdata/syntax-display/zpl-controls/).
The [Labelary API](https://labelary.com/service.html) renders those ZPL jobs
for **indirect** visual comparisons. Each preserves the field values,
barcode content and page size. Resident font shapes and character advances
vary. Both pages of `epl_syntax_batch` have their own capture.

All 18 jobs also have [native literal controls](../testdata/syntax-display/controls/).
Labelize `35c0a48` rendered the explicit values, positions and page breaks
at 8 dpmm. These [local PNGs](../testdata/syntax-display/local/) require
exact dimensions and pixels across 19 pages. Tests check declared sets,
byte preservation, scans and searchable PDF text. No physical printer was
used. The [Labelary field matrix](../testdata/syntax-display/README.md#field-matrix)
compares 840 original ZPL and 276 EPL combinations with 1,049 captures,
including 140 extra literal ZPL jobs. The offline [native checks](../testdata/syntax-display/check_matrix.py)
compare the same 1,116 jobs with their fixed values.

| Language | Reference for the expected field data |
| --- | --- |
| ZPL | Seven jobs exercise [field numbers](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-fn.html), [stored formats](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-df.html), [recall](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-xf.html), clocks and [print quantity](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-pq.html). |
| EPL | Eight jobs cover forms, prompts, counters, layouts, literal fragments and print batches. [Zebra EPL guide, pp. 46–49, 85, 100–104, 135–136, 145–147, 164 and 172](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf#page=46) |
| TSPL | The clock register job combines assigned dates, quoted text and weekday numbers. [TSC manual, pp. 349–352](https://fs.tscprinters.com/system/files/31-0000001-00_tspl_tspl2_programming_3_0.pdf#page=349) |
| CPCL | A utility command sets the clock for text, multiline blocks and barcodes. [Zebra CPCL guide, pp. 250, 281–282](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=250) |
| DPL | The job uses raw STX markers and a one-month adjustment across February. [Class Series 2 manual, pp. 17, 137–138 and 143–145](https://www.id-integration.net/docs/Datamax/Datamax_Programming_CL2_88-2341-01_L.pdf#page=137) |

## Layout and transform fixtures

All 38 [layout cases](../testdata/layout-display/README.md) are synthetic
jobs with a zero limit on the entire grayscale page. They use 8 dpmm.
The source and reference are committed together in `testdata/unit/`.

| Jobs | Reference and coverage |
| --- | --- |
| 22 `layout_*.zpl` | [Pinned Labelary captures](../testdata/unit/zpl-layout-provenance.json) at 4.005 × 8.01 inches (813 × 1626). Includes continued axes, rotated origins and baselines, unit rounding, page shifts, inversion, mirror and stored formats. |
| 3 `epl_layout_*` | 812 × 1624 masks of the finished page, including `ZB`, `R` and `q` ordering. |
| 5 `tspl_layout_*` | `SIZE`-driven masks with print-time displacement, reflection, nine QR anchors, constrained size and a centered PDF417 at four angles. |
| 4 `cpcl_layout_*` | Header-sized masks including omitted axes, counted bitmap bytes, printer motion and retained content. |
| 4 `dpl_layout_*` | 812 × 1624 masks of physical offsets, page orientation, symbol pivots and reflection about the record column. |

Two ZPL jobs isolate the continuation point from differences in glyph
outlines. `layout_cell_chain` uses one, six and twelve separate fields per
row, with spaces in fonts A–H and a graphic symbol above the top edge.
`layout_cell_turns` uses fixed markers to check both ends of a rotated
baseline. The spaces between `^FD` and `^FS` are significant.

[The generator](../testdata/unit/generate_layout_references.py) writes the
16 non-ZPL jobs and their expected masks. Run it in a scratch directory
with Pillow, Segno 1.6.6 and pdf417gen 0.8.1. The coordinates are specified
in finished-page dots. Code 39 uses explicit run patterns. Neighboring QR and
PDF417 symbols use independent encoders. Compare decoded samples if the PNG
compressor differs. No Labelize output is used to generate these references.

Thirteen local renderer snapshots changed. The corrected pitch affects
eleven `*_text_*` examples and `tspl_shipping`. Two of these, `epl_text_cells`
and `epl_text_pages`, also use plain zeros in the resident Latin faces.
In `tspl_text_styles`,
`SHIFT` first moves the page down 10 dots. Correcting the pitch changes
912 pixels relative to that translation. Moving only the two QR rectangles
in `dpl_2d_graphics` down 64 dots reproduces the new image exactly.
The EPL carrier comparisons retain their original upright buffers.
[Separate tests](../tests/unit_layout_display.rs) verify the default `ZB`
output as an exact half-turn of each buffer and check the last cell of
long rows. Existing independent references and limits are unchanged.

## Graphics and image fixtures

The [comparison](../testdata/graphic-display/README.md) includes before
and after crops and links to full-size pairs for the 22 synthetic cases.
All jobs use 8 dots/mm. No production images or fonts are required.

- The eight `graphic_*.zpl` pages are independent
  [Labelary captures](https://labelary.com/service.html) at 4.005 × 8.01
  inches, or 813 × 1626 dots. The [manifest](../testdata/unit/zpl-graphic-provenance.json)
  pins both the input and the returned PNG by SHA-256. The test in
  [unit_graphic_display](../tests/unit_graphic_display.rs) checks both files.
  Keep the originals when tuning the renderer.
- The other 14 jobs use independent monochrome masks from
  [generate_graphic_references.py](../testdata/unit/generate_graphic_references.py).
  The script builds a price tag from literal rows, uses Pillow for packing
  image files and lays out the expected ink from dot coordinates. It calls
  neither a label renderer nor a network service. For an intentional fixture
  change run `python testdata/unit/generate_graphic_references.py` and review
  both the printer bytes and masks. All 14 compare every pixel. Their geometry
  is a test of the stated interpretation of the manuals. It has not been
  measured on physical printers.

| Family | Sources and scope |
| --- | --- |
| EPL | `epl_graphic_axes` and `epl_graphic_files` run on 812 × 1624. `GM` carries two PCX files, one with reversed palette entries and one without a palette. `GG` reuses them with the same reference point and clips both margins. [Zebra EPL guide, pp. 105–109](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf#page=105) |
| TSPL | `tspl_graphic_modes`, `tspl_graphic_mirror` and `tspl_graphic_files` use their own `SIZE`, an opaque, transparent or XOR bitmap, a mirrored page and three file formats. [TSC manual, pp. 67–72 and 90–93](https://fs.tscprinters.com/system/files/31-0000001-00_tspl_tspl2_programming_3_0.pdf#page=67) |
| CPCL | Five `cpcl_graphic_*` jobs use a 240 × 128 canvas. They exercise both justification axes, inverse strokes, fill tiles, upright and vertical binary or hexadecimal data and PCX rotations. [Zebra CPCL guide, pp. 89, 110, 114–119, 130–136](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=89) |
| DPL | `dpl_graphic_paths`, `dpl_graphic_circles`, `dpl_graphic_files` and `dpl_graphic_xor` use 812 × 1624 and metric records. Fill masks use the documented densities and hatch directions, with a deterministic local phase. [Class Series 2 manual, tables 6-1 and 8-13–8-15](https://www.id-integration.net/docs/Datamax/Datamax_Programming_CL2_88-2341-01_L.pdf#page=126) |

The two existing TSPL shape snapshots are local baselines. Their
[change log](TSPL_BASELINES.md) distinguishes them from the new masks.
For `cpcl_real_route_label` and `cpcl_shipping` the extra `BOX` border
dot increases the difference from Labelixa. The guide specifies both
the extra thickness dot and the excluded final Y. The existing references
and tolerances are unchanged.

## Text and font fixtures

The [before and after comparison](../testdata/text-display/README.md)
shows the same regions of six jobs across all five languages and lists
the pixel and ink measurements for the new ZPL samples.

The [text capture manifest](../testdata/unit/zpl-text-provenance.json)
identifies the 12 synthetic ZPL jobs and their original Labelary PNGs.
Each capture uses the adjacent file, 8 dots/mm and 4.005 × 8.01 inches.
The [display tests](../tests/unit_zpl_text_display.rs) verify both SHA-256
digests and check individual fields independently of a page's blank area.
The probes use retail descriptions, weights, prices, multilingual
strings and explicit breaks. External previews do not establish
hardware font identity.

The other ten fixtures below are **local renderer snapshots** at
8 dots/mm with antialiasing disabled. They pin every pixel after
review of the new behavior. [Cell and pivot checks](../tests/unit_text_cell_geometry.rs)
assert advances, origins, alignment and bounds using printer units.
[Encoding tests](../tests/unit_printer_text_encoding.rs) check actual bytes,
including multibyte characters whose last byte can look like a separator.

| Sample names in [unit](../testdata/unit/) | Canvas in dots | Primary coverage |
| --- | --- | --- |
| `epl_text_cells`, `epl_text_columns`, `epl_text_pages` | 812 × 1624 | Fixed pitch, reverse plates, rotated Asian columns, national characters |
| `tspl_text_blocks`, `tspl_text_pages` | 800 × 1040 | Named files, line gaps, shrink to fit, code pages |
| `cpcl_text_cells`, `cpcl_text_fit`, `cpcl_text_pages` | 800 × 1030, 800 × 990, 800 × 780 | Resident sizes, magnification, multiline, scalable and fitted text |
| `cpcl_text_groups` | 800 × 1190 | Group selection, common multiline size and mixed-size pricing runs |
| `dpl_text_cells` | 812 × 1624 | Bitmap bodies, pitch, bottom-origin turns, scalable text |

Three existing implementation snapshots were refreshed after comparing
their old and new images. `cpcl_2d_graphics` changes the
multiline text, price and rotated fields. The upward `VTEXT` at
y = 20 extends above the page and the wider price crosses the end of
its inverse line. In the two other stress samples,
`dpl_text_styles` covers the native separator and rotation, and
`tspl_text_styles` uses the corrected pivot. These layouts deliberately exercise clipping and overlap. Their input, canvas and
limits stay fixed. The external EPL, Labelixa, Evolabel and existing
Labelary images stay fixed as well. See [vector fixture provenance](../testdata/vector/README.md)
for the separate PDF and scene snapshots.

## ZPL and EPL

[`msi_ratio.zpl`](../testdata/unit/msi_ratio.zpl) reproduces
[#202](https://github.com/GOODBOY008/labelize/issues/202) with two MSI ratios.
[`ean_wide.zpl`](../testdata/unit/ean_wide.zpl) starts with the EAN-13 example
from [#203](https://github.com/GOODBOY008/labelize/issues/203) and adds rotations,
an above-bar caption, EAN-8 and UPC-A. Both PNGs are unmodified Labelary
responses to the adjacent ZPL at 8 dots/mm and 4.005 × 8.01 inches (813 × 1626 dots).

[`ean_upc_guards.zpl`](../testdata/unit/ean_upc_guards.zpl) reproduces
[#213](https://github.com/GOODBOY008/labelize/issues/213) in the first
4 × 2 inches. The remaining rows cover EAN-8, UPC-E, different UPC-A
number systems and checks, right justification and rotated baselines.
The [reference PNG](../testdata/unit/ean_upc_guards.png) is the unmodified
Labelary response to this job at the same 8 dots/mm and 4.005 × 8.01 inches.
The comparison allows zero differing pixels.

The next two ZPL jobs use unmodified Labelary PNGs captured from the adjacent
sources at 8 dots/mm and 4.005 × 8.01 inches.

- [upce_compression.zpl](../testdata/unit/upce_compression.zpl) pairs the
  ten-digit and short UPC-E inputs from [#232](https://github.com/GOODBOY008/labelize/issues/232)
  and [#236](https://github.com/GOODBOY008/labelize/issues/236). It covers
  all four suppression rules, including manufacturer suffixes 000, 100 and
  200. Disabling captions allows exact module and guard comparisons.
- [retail_captions.zpl](../testdata/unit/retail_captions.zpl) combines
  [#225](https://github.com/GOODBOY008/labelize/issues/225) and
  [#226](https://github.com/GOODBOY008/labelize/issues/226) with additional
  one-dot fields, larger supplements and rotated interpretation lines.

Three more jobs use direct Labelary captures at the same size and density.

- [linear_captions.zpl](../testdata/unit/linear_captions.zpl) exercises Code 11,
  Code 93 and Codabar guards from [#224](https://github.com/GOODBOY008/labelize/issues/224)
  with checks on and off, above-bar text, rotations and the Plessey examples
  from [#228](https://github.com/GOODBOY008/labelize/issues/228).
- [postal_captions.zpl](../testdata/unit/postal_captions.zpl) extends
  [#227](https://github.com/GOODBOY008/labelize/issues/227) to both mailer ID
  lengths, all four routing lengths and rotated captions.
- [postal_plessey_widths.zpl](../testdata/unit/postal_plessey_widths.zpl)
  omits captions to compare every POSTNET, PLANET and Plessey bar and space
  at odd and even widths, including a fractional ratio and rotations.

The following synthetic retail jobs also use unmodified Labelary responses
at 8 dots/mm and 4.005 × 8.01 inches.

- [retail_short_fields.zpl](../testdata/unit/retail_short_fields.zpl) pairs
  short EAN, UPC and two- or five-digit add-on fields with full inputs.
- [retail_databar.zpl](../testdata/unit/retail_databar.zpl) compares UPC-A,
  UPC-E, EAN-13 and EAN-8 in `^BR` variants 7–10, including the raw secondary
  field `101234567`, four orientations and right-anchored fields.
- [linear_field_data.zpl](../testdata/unit/linear_field_data.zpl) compares
  MSI Mod 11/10 with precomputed decimal digits, lowercase Plessey with
  uppercase input and Codabar data with and without explicit guard letters.
  These first three jobs require every pixel to match.
- [retail_check_digits.zpl](../testdata/unit/retail_check_digits.zpl)
  pairs visible and hidden UPC checks below the bars. The same page tests
  lower supplement captions at widths 3, 5 and 10 and rotated fields.
- [linear_caption_cells.zpl](../testdata/unit/linear_caption_cells.zpl)
  checks spacing, guard size and the gap to the bars for Industrial and
  Standard 2 of 5, LOGMARS, Code 39, MSI, Plessey, Codabar and Code 128.

The four field-layout jobs use unmodified Labelary responses to their
adjacent ZPL sources at 8 dots/mm and 4.005 × 8.01 inches.

- [block_centering.zpl](../testdata/unit/block_centering.zpl) extends
  [#229](https://github.com/GOODBOY008/labelize/issues/229) with wrapped
  lines, hard breaks, explicit spaces, a narrow block and extra spacing.
- [field_edges.zpl](../testdata/unit/field_edges.zpl) reproduces
  [#230](https://github.com/GOODBOY008/labelize/issues/230) and adds
  rotated and typeset barcodes and edge-anchored bitmaps. Every pixel
  must match the reference in both output modes.
- [bitmap_font_cells.zpl](../testdata/unit/bitmap_font_cells.zpl) expands
  [#231](https://github.com/GOODBOY008/labelize/issues/231) with independent
  axis scaling, a width-only default, paired C and D rows and 10× controls.
- [implicit_field_end.zpl](../testdata/unit/implicit_field_end.zpl) keeps
  the line ending between the final `^FD` and `^XZ` in
  [#233](https://github.com/GOODBOY008/labelize/issues/233).

Seven more synthetic jobs in `testdata/unit/` use the same Labelary settings.
The PNGs were captured on 2026-12-26 by posting each adjacent ZPL file
unchanged. The jobs contain synthetic data only.

| Source | What the reference exercises |
| --- | --- |
| [fractional_widths.zpl](../testdata/unit/fractional_widths.zpl) | 16 combinations of module width and ratio for Interleaved 2 of 5, Code 39 and MSI |
| [linear_checks.zpl](../testdata/unit/linear_checks.zpl) | Optional Mod 10 and Mod 43, odd counts, case, captions and rotation |
| [code128_invocations.zpl](../testdata/unit/code128_invocations.zpl) | Subsets, shifts, FNCs, malformed digit pairs and escaped punctuation |
| [gs1_modes.zpl](../testdata/unit/gs1_modes.zpl) | SSCC, GTIN, leading check placeholders, spacing, rotation and caption suppression |
| [matrix_modes.zpl](../testdata/unit/matrix_modes.zpl) | QR and Aztec defaults, compact/full layers and Runes 0, 50 and 255 |
| [pdf417_modes.zpl](../testdata/unit/pdf417_modes.zpl) | Truncation, quoting, control characters, binary data and row height |
| [pdf417_shapes.zpl](../testdata/unit/pdf417_shapes.zpl) | Padding, minimum capacity, fixed rows/columns and impossible shapes |

Independent tests read the resulting symbols as well as comparing images.
They inspect Code 128 data and control words, extract MSI bar/space pairs,
and verify QR mode bits, mask, correction level, sequence and parity.
The retail tests check the main EAN/UPC result and the extension metadata
separately so a missing supplement cannot pass as a successful scan.

Seven synthetic `testdata/unit/zpl_*.zpl` fixtures cover the `^B0` Aztec alias,
`^IM` recall, `^IS` bitmap saving, `^A@` orientation/filename parameters and
counted `^GFB` payloads. The Labelary captures from November 17–18, 2026 use
8 dpmm and an 813 × 1626 pixel canvas. The source and reference hashes appear in [capture provenance](../testdata/unit/zpl-render-commands-provenance.json).
The binary fixture includes literal command prefixes and trailing CR/LF/TAB
bytes and must not undergo line-ending conversion. The named-font capture uses
an equivalent `^A0` control for Zebra's documented `^CF0` fallback because
Labelary applies different sizing to `^A@` with an unavailable font. Its request
source is retained beside the fixture. The saved-image edge fixture places a
mirrored image on paper wider than the print area by an odd number of dots.
It checks page loads, field placements and clipping at both paper edges.
These captures verify software rendering, not physical printer output.

The original USPS APO capture contains six truncated/lossy `^GFB` fields. It
and its historical reference are preserved under `testdata/invalid/`, where a
regression requires an explicit truncation error. The adapted rendering fixture
uses valid `^GFA` fields containing only the complete bitmap rows available to
the old text parser; missing original image pixels are not reconstructed.
[Normalization details](../testdata/invalid/usps_apo_normalization.json) record
original and adapted hashes and each field's byte counts. Its new independent
reference is recorded in [capture provenance](../testdata/labels/usps_apo.provenance.json).


`testdata/unit/field_parameters.zpl` is a synthetic, independent Labelary
reference for text direction and additional character spacing, captured on
November 6, 2026 at 8 dots/mm and 813 x 1626 pixels. Its adjacent provenance
JSON records the original source and PNG hashes. This covers fonts 0/A,
positive and negative gaps, upright reverse/vertical text and field reset;
it does not establish physical Zebra printer behavior. Detailed measurements
are in [Rendering behavior](RENDERING_NOTES.md#field-parameters).

Six additional frozen captures under `testdata/field-parameters/` cover
rotated `^FO`/`^FT` origins, explicit origin alignment, field-block alignment,
vertical wrapping and reverse-before-wrap ordering. Their portable
[`provenance.json`](../testdata/field-parameters/provenance.json) records
the exact inputs, independent PNG hashes and actual canvas dimensions.
The interaction tests measure individual fields in raster and vector output;
they do not fit or realign an erroneous rendered field to the reference.


`testdata/labels/` contains captured labels, adapted production templates and
synthetic carrier demos. The tables below distinguish those origins. The
[carrier report](../testdata/diffs/labels/README.md) shows current differences
and enforced limits. See [comparison rules](DIFF_THRESHOLDS.md) for details.

### Provenance kinds

| Kind | Meaning |
|------|---------|
| real (capture) | Real ZPL captured from a production print stream. Personal names, phone numbers, street addresses and tracking numbers are anonymized while preserving field formats, layout and graphics |
| real (template, adapted) | A real production label template; carrier-specific printer fonts (`^SEE`/`^CW` dot fonts) were normalized to scalable font 0 while keeping the authentic geometry, barcodes and graphics |

### Real corpus

#### Captured production labels

| Label | Carrier / system | Source |
|-------|------------------|--------|
| `usps`, `usps_apo`, `usps_intl` | USPS eVS production stream | captured (anonymized); APO graphic payloads normalized as documented above |
| `ups`, `ups_surepost`, `ups_import_control` | UPS production waybills | captured (anonymized) |
| `fedex`, `fedex_express`, `fedex_ground` | FedEx production waybills | captured (anonymized) |
| `dhlpaket` | DHL Paket (DE) production | captured (anonymized) |
| `dhl_home_delivery` | DHL home delivery production | captured (anonymized) |
| `dhlparceluk` | DHL Parcel UK production | captured (anonymized) |
| `dhlparcelit` | DHL Parcel Italy production | captured (anonymized) |
| `dhlecommercetr` | DHL eCommerce Türkiye production | captured (anonymized) |
| `dpduk.epl` | DPD UK production (EPL) | Anonymized. The EPL, CLP and HTML samples use the Code 128 data and grouped caption from the original upright [Go capture](../testdata/labels/dpduk.png). The [EPL routing fields](../testdata/layout-display/README.md#dpd-uk-routing-fields) use smaller fixed-width cells to keep both codes on the label. The capture is unchanged. |
| `pnldpd` | DPD pipeline production | captured (anonymized) |
| `dpdpl` | DPD Poland production | captured (anonymized) |
| `glscz`, `glsdk_return` | GLS CZ/DK production | captured (anonymized) |
| `swisspost` | Swiss Post production | captured (anonymized) |
| `posten` | Posten Norway production | captured (anonymized) |
| `porterbuddy` | Porterbuddy (NO) production | captured (anonymized) |
| `icapaket` | ICA Paket (SE) production | captured (anonymized) |
| `dbs` | DB Schenker (SE) production | captured (anonymized) |
| `brtit` | BRT Bartolini (IT) production | captured (anonymized) |
| `posteit` | Poste Italiane production | captured (anonymized) |
| `pocztex` | Pocztex (PL) production | captured (anonymized) |
| `bstc` | BSTC production | captured (anonymized) |
| `amazon`, `amazonshipping` | Amazon FBA / MXP5 production | captured (anonymized) |
| `jcpenney`, `kmart` | US retail routing production | captured (anonymized) |
| `kuehnenagel_intl`, `kuehnenagel_eselect` | Kuehne+Nagel (Centiro platform) | [sahild-cen/Label_EDI_Validator_V3](https://github.com/sahild-cen/Label_EDI_Validator_V3) real uploads (anonymized) |
| `bring` | Bring (SE), Centiro platform | same source as above (anonymized) |
| `labelary` | [Labelary sample label](http://labelary.com/service.html) | official demo |

#### Real production templates (adapted)

| Label | Carrier | Source |
|-------|---------|--------|
| `cjlogistics` | CJ대한통운 (KR) warehouse template | [sLogis-SLK/CS.WCS.PAS `대한통운_템플릿`](https://github.com/sLogis-SLK/CS.WCS.PAS/blob/main/pas.smp/Services/%EC%B6%9C%ED%95%98/%EC%B6%9C%EB%A0%A5%ED%85%9C%ED%94%8C%EB%A6%BF.cs) — Korean dot-font setup normalized to font 0 |
| `correiosbr` | Correios Brasil SEDEX postagem | [marcelofecchio/correios-api `postagem.zpl`](https://github.com/marcelofecchio/correios-api/blob/master/resources/templates/postagem.zpl) — includes the genuine SEDEX service logo as `^GFA` Z64 |
| `tnt_express` | TNT Express 12:00 (Centiro) | real capture from the Kuehne+Nagel/Centiro upload corpus (anonymized); replaces an earlier stylized demo |
| `dhl_express` | DHL Express Worldwide (Centiro) | same source (anonymized); replaces an earlier stylized demo |

### Synthetic fixtures

`shipping_sheet_demo.zpl` uses fictional sender, recipient, routing and tracking
data, synthetic barcode payloads and a generated DEMO bitmap. Its Labelary
capture at 8 dots/mm covers an entire sheet with backslashes in compressed
graphic rows and high bytes in a mode 3 MaxiCode secondary message.

A number of older golden fixtures in `testdata/labels/` (e.g. `auspost`,
`bpost`, `royalmail`, `canadapost`, `colissimo`, `correos`, `dpdde`, `evri`,
`inpost`, `ontrac`, `postnl`, `seur`, `yodel`, `dbschenker`, `purolator`) are **stylized demos authored from public label designs**, kept
because they exercise rendering paths (QR/DataMatrix/PDF417 placement, rotated
text, `^GFA` logos) against Labelary with tight tolerances. They are *not*
real captures and are listed here so nobody mistakes them for carrier
artifacts.

## TSPL

Real-world TSPL/TSC label data used by the golden tests (`tspl_real_*` in
`testdata/unit/`). Provenance follows the repo convention: every file has a
real source; nothing here is synthesized. Reference PNGs were rendered by
[labelixa.com](https://labelixa.com/tools/tspl-viewer) (see
[TSPL_BASELINES.md](TSPL_BASELINES.md) for the baseline strategy).

| Fixture | Source | Notes |
|---|---|---|
| `tspl_real_probe_text.tspl` | [hyiger/filament-db](https://github.com/hyiger/filament-db) `tests/fixtures/tspl/02_probe_text.prn` | Text-only capability probe from a Rust 3D-filament inventory project |
| `tspl_real_probe_full.tspl` | [hyiger/filament-db](https://github.com/hyiger/filament-db) `tests/fixtures/tspl/03_probe_full.prn` | Full element-kind probe (incl. `REVERSE`, magnified text) |
| `tspl_real_drybox.tspl` | [hyiger/filament-db](https://github.com/hyiger/filament-db) `tests/fixtures/tspl/04_drybox_label.prn` | 3D-printing drybox label |
| `tspl_real_te210.tspl` | [nasnek/FlowStock](https://github.com/nasnek/FlowStock) `flowstock_scanner_diagnostics_v1_TSC_TE210_100x72_working.prn` | **TSC TE210 hardware capture** (repo marks it "working") — 3 labels per stream |
| `tspl_real_sklad.tspl` | [AndreySavastyuk/AndroidSklad01](https://github.com/AndreySavastyuk/AndroidSklad01) `app/src/main/assets/tspl_label.prn` | Russian warehouse app template; `${placeholder}` tokens render as literal text (documented behavior) |

### Reference provenance

`tspl_spec_*` are original synthetic labels with independently calculated
reference pixels. For the masks, regeneration command, and related geometry
and barcode checks, see [offline checks against the TSC programming manual](TSPL_BASELINES.md#offline-checks-against-the-tsc-programming-manual).

`tspl_real_*.png` references were fetched from the Labelixa API on
2026-10-12. The golden suite and diff report require those committed
captures and apply the limits shown in the
[TSPL report](../testdata/diffs/unit/README.md#tspl).

## CPCL and DPL


Each `cpcl_real_*` / `dpl_real_*` fixture comes from a renderer vendor's example
corpus or a printer manual. The source tables record adaptations explicitly.

### Reference renderers

| Language | Reference | Notes |
|---|---|---|
| CPCL | `api.labelixa.com/v1/cpcl/render` | Recorded external comparison; an interpretation of the CPCL guide at 203 dpi covering a subset (text, BOX/LINE, 128/39/EAN-13/UPC-A). Same pipeline as the TSPL corpus. |
| DPL | `layoutview.evolabel.com` (Layout view) | Recorded server-side DPL comparison (Evolabel print-applicator preview, ~11.8 px/mm ≈ 300 dpi). Not printer-verified; used as the external comparison like portakal was for TSPL triangulation. |

Both clients cache previews under `testdata/labelixa_cache/`. For CPCL, the
golden suite and diff report require the five committed Labelixa captures and
the four analytical references below. Missing files fail by name, including
when `LABELIZE_UPDATE_GOLDEN` is set. The existing `cpcl_2d_graphics` renderer
snapshot tracks the combined layout.

### CPCL checks against the Zebra programming guide

These original jobs follow Zebra's CPCL Programming Guide for Link-OS Enabled
Printers (P1073699-001 Rev. A) and use one pixel per dot at 8 dpmm. Their expected masks
are written as coordinates and rows of ink in
[generate_cpcl_spec_references.py](../testdata/unit/generate_cpcl_spec_references.py).
Run `python3 testdata/unit/generate_cpcl_spec_references.py` with Pillow to
regenerate the four reference PNGs offline.

| Case | Independent check | Zebra reference |
|---|---|---|
| `cpcl_spec_inverse_order` | A line overlaps existing black and white areas. Later ink crosses the inverted band. A diagonal exercises the stroke path. Line endpoints and stroke thickness are checked in printer dots. | [INVERSE-LINE, pp. 114–115](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=114), [LINE and measured output, pp. 118–119](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=118) |
| `cpcl_spec_diagonals` | Ascending and descending 45° lines include their endpoints and extend to the right. A thickness argument of 3 produces a four-dot horizontal span. | [LINE output, p. 119](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=119) |
| `cpcl_spec_eg`, `cpcl_spec_cg` | Hexadecimal and binary encodings print the same asymmetric artwork and a separate marker. The CG data contains CR, LF, NUL and non-UTF-8 bytes. The header offset moves both marks eight dots to the right. | [Header offset, p. 38](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=38), [CG, pp. 94–95](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=94), [EG, pp. 104–105](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=104) |
| QR and PDF417 | RXing decodes the final PNGs at two module pitches per symbol. Pixel checks measure the QR finder and the PDF417 start pattern and row pitch. Pitch values use their absolute magnitude. A zero QR unit width, PDF417 module width or PDF417 row height suppresses the symbol and preserves the following graphic. | [PDF417, pp. 73–76](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=73), [QR, pp. 78–82](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=78) |

The original single-bit output image on guide p. 119 shows that an axis-aligned
line from device coordinate 30 to 200 spans 171 dots and thickness 25 spans
26 dots. Applying this rule changes some Labelixa comparisons: shipping
16.12% to 16.46%, route label 12.24% to 12.45%, and receipt 9.54% to 9.68%.
All three use their existing thresholds. The refreshed `cpcl_2d_graphics`
renderer snapshot changes only in its inverse-line region.

The metric offset test also renders the same 10 × 6 mm label at 8 and 12
dpmm. A 2 mm header offset and a graphic at (1 mm, 2 mm) put the first dot
at (24, 16) and (36, 24), respectively.

Zebra notes that a thick diagonal inverse line can invert some dots twice.
The exact inverse-line case covers a one-dot diagonal. Printer-specific
overlap on wider inverse diagonals remains unverified. [INVERSE-LINE example, p. 115](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=115)

### Parser and payload regression coverage

The language review also checks behavior that a visual corpus cannot reliably
detect. `tests/unit_cpcl_parser.rs`, `tests/unit_dpl_parser.rs` and
`tests/unit_cpcl_dpl_robustness.rs` cover counted payload boundaries, all byte
values, malformed records, formatter round trips and arbitrary input. The
forward-render tests in `tests/e2e_cpcl_dpl_payloads.rs` compare every CPCL
bitmap pixel with its input bit and independently decode DPL DataMatrix output
at 8 and 12 dpmm, before and after source formatting.

The command semantics come from Zebra's
[CPCL Programming Guide](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf)
(sections 3.3.2, 6.7, 6.11, 6.19 and 6.34) and Honeywell's
[DPL Command Reference](https://applog.se/storage/B31B01F8DF5B7C3BA38F0A91D9493A5D9D2EE0047E4127279FEC9D22BBD08659/eafb4bac400147bc8931418ea6f25c88/pdf/media/b092b1e119d540c49e214c88e4649039/DPL%20Command%20Reference%20Guide.pdf)
(`T`, `W1C`, `W1f`/`W1F`, `Z`, `U` and scalable font records). DPL byte counts include
the barcode option fields after the count; they override record terminators.
`Tnn` takes two hexadecimal digits and changes only the next format record.

The existing `dpl_2d_graphics` fixture now specifies `200` explicitly for its
ECC 200 symbol, correcting the previous `000` command without replacing its
reference PNG. Its `W1f` Aztec record includes the four default option digits
before `AZTEC DATA`. Legacy DPL DataMatrix qualities and unequal horizontal/vertical
modules remain unsupported and fail explicitly. CPCL and DPL QR tests
cover structured append and embedded delimiters. DPL also covers the
hexadecimal `a` and `m` examples in the I & W Class Programmer's Manual,
Appendix G, pp. 122–126. The Code 128 cases use its subset table G-1 and
the Q and S examples on pp. 113–114. The printed examples independently
decode to GS1-128 with 20 and 44 digits respectively. Byte-oriented
PDF417 tests verify binary input after formatting and rendering.

The `dpl_text_styles` renderer baseline was regenerated after removing the
erroneously printed scalable-size fields (`P015P015`). Its 0.01% tolerance is
unchanged. External reference PNGs are unchanged; the scalable-text assertions
and independent box-edge pixel check cover the intended semantic corrections.

### CPCL fixtures — Labelixa/thermal-printer-examples

Source: <https://github.com/Labelixa/thermal-printer-examples> (MIT,
© 2026 Newempo LLC), fetched 2026-10-25.

| Fixture | Source file | Content |
|---|---|---|
| `cpcl_real_asset_tag` | `cpcl/asset-tag-2x1.cpcl` | Asset tag 2×1": fonts 4/7, Code 39 (ratio 2, no HRI) |
| `cpcl_real_route_label` | `cpcl/route-label-2x2.cpcl` | Delivery route 2×2": BOX border, LINE rule, `TEXT270`, Code 128 |
| `cpcl_real_receipt` | `cpcl/receipt-label-2x3.cpcl` | Delivery note 2×3": text block, LINE, Code 128 |

Unmodified byte-for-byte from the corpus.

### DPL fixtures — M-Class DPL Programmer's Manual (Appendix B)

Source: *M-Class DPL Programmer's Manual*, Rev B (Datamax-O'Neil,
P/N 88-2302-01), Appendix B "Sample Programs".

| Fixture | Source | Content | Adaptation |
|---|---|---|---|
| `dpl_real_manual_component` | Figure B-1 sample (Basic/C/ASCII programs) | Electronic component label: smooth font 9 (`008` = A30), Code 39 `a` with 6:2 modules, `H07`/`D11` | none — verbatim sample |
| `dpl_real_manual_order` | "VB Application Generating DPL" sample | Order-picking label: font 9 headings/values, two Code 39 fields, box record | field values filled in with plausible data (`SO-44715`, `NORTHWIND SUPPLY`, …); the `1Y…SLANT1` stored-image record is dropped (the sample omits the SLANT1 image download); the `~`-alternative STX is written as the standard 0x02 byte |

These two previews use three dots per hundredth of an inch. Both tests
parse the original bytes with `DplParser::with_dpi(300)`. The captured
pixel dimensions define the canvas. Its integer 12 dots/mm setting only
converts those dimensions to the renderer's page size. For ordinary jobs
`with_dpmm(12)` still means 304.8 dpi.

- On the 1181 × 590 component label, `1a6210000000050590PCS` starts at
  column 50 (150 dots) and row 0. Height `100` spans 300 dots, from y=290
  through y=589.
- On the 944 × 1358 order label, the first barcode's row 420 puts its
  bottom edge 1260 dots above the page bottom. Clipping its 150-dot height
  leaves 98 rows visible. The second barcode spans y=377 through y=496.

The [DPL manual, section 8.4](http://scaleservice.net/manuals/datamax/MDPL.pdf#page=83)
defines Code 39 widths in dots. Both inputs request wide and narrow
elements of 6 and 2 dots. The Evolabel captures show 6 and 3 dots.
Labelize keeps the requested widths. The previews are useful for checking
position and height, but their widths are not a printer measurement.

The unit report shows measurements and limits for
[CPCL](../testdata/diffs/unit/README.md#cpcl) and
[DPL](../testdata/diffs/unit/README.md#dpl). External font substitutions
and barcode geometry can differ substantially. A renderer
baseline protects regressions but does not independently establish printer
accuracy.

# Label layout, positioning, rotation and mirror

On 38 synthetic jobs, both raster PNG and vector PNG at 1× now match every
sample of the independent reference pages. For the 35 jobs that already
rendered, the combined discrepancy falls from **1,677,019 pixels to zero**
per mode. This includes one unchanged control. Three more jobs now produce
an image. Their original parse failures have no pixel score.

The left column uses [16abfeb](https://github.com/GOODBOY008/labelize/commit/16abfebd27733116e85c05e05a146c06613643de).
The right column uses the same bytes, density, antialias setting and paper.
Each pair shows the same crop. Open the sheet at full size to inspect the dots.

The DPD UK sample has two separate checks using the original Go capture.
See the [routing fields](#dpd-uk-routing-fields) and [Code 128](#dpd-uk-code-128)
for the sample edits and individual measurements.

![Seven examples of origin, margin, rotation and reflection fixes](before-after.png)

## Reading the tables

Each score counts unequal grayscale samples across the full page, including
margins. Ink IoU measures overlap between the original output and the
reference at a threshold of 128. It reaches 100% for every new output.
The final links show the full reference and the current rendering side by side.
The [fixture ledger](../../docs/TEST_CORPUS.md#layout-and-transform-fixtures)
describes how to recreate the masks. All inputs use 8 dots/mm.

## Command coverage

The [placement tests](../../tests/unit_layout_display.rs) check state,
coordinates, clipping and transformed bounds in addition to the whole-page
comparisons below. The following groups also link to earlier checks run with
this change. Mechanical feed, sensing and calibration are outside the rendered page.

| Group | Commands and settings checked | Additional checks |
| --- | --- | --- |
| ZPL page | `^PW`, `^LL`, `^LH`, `^LS`, `^LT`, `^MU`, `^PO`, `^PM`, `^PQ` | [Declared sizes and state](../../tests/unit_zpl_job_options.rs), [mirror and clipping](../../tests/unit_print_mirror.rs) |
| ZPL field | `^FO` and `^FT` with omitted axes and justification, `^FM`, `^FW`, `^A`, `^FP`, `^FB`, `^TB`, `^GS`, `^BY` and explicit turns | [Field anchors](../../tests/unit_zpl_field_layout.rs), [prior text cases](../text-display/README.md) |
| ZPL content | `^FR`, `^LR`, `^GF`, `^IL`, `^IM`, `^XG`, `^BD`, `^GB`, `^GC`, `^GD`, `^GE`, `^DF`, `^XF` and `^FN` | [Graphics, reverse and recall](../../tests/unit_graphic_display.rs) |
| EPL | `q`, `Q`, `R`, `N`, `ZB`, `ZT`, `P`, rotation and reverse on fields | [Parser](../../tests/unit_epl_parser.rs), [rotated cells](../../tests/unit_text_cell_geometry.rs) |
| TSPL | `SIZE`, `CLS`, `REFERENCE`, `SHIFT`, `DIRECTION`, `REVERSE`, `PRINT`, `TEXT`, `BLOCK`, `BARCODE`, `QRCODE` and `PDF417` | [Parser](../../tests/unit_tspl_parser.rs), [barcode alignment](../../tests/unit_tspl_linear_modes.rs) |
| CPCL | `PAGE-WIDTH`, `X`, `Y`, `XY`, `MOVE`, `TEMP-MOVE`, `PERSIST`, `ABORT`, `LEFT`, `RIGHT`, `CENTER`, `ROTATE`, vertical fields, font groups, `ML`, `CONCAT`, `EG`, `CG` and `PCX` | [Sessions](../../tests/unit_cpcl_parser.rs), [text](../../tests/unit_text_cell_geometry.rs), [images](../../tests/unit_graphic_display.rs) |
| DPL | `STX m`, `STX n`, `STX c`, `STX KW`, `STX Kc`, `C`, `R`, `M`, bottom-left anchoring and rotations 1–4 | [Bars, captions and guards](../../tests/unit_linear_printer_modes.rs), [graphics](../../tests/unit_graphic_display.rs) |

## ZPL

The [22 Labelary captures](../unit/zpl-layout-provenance.json) use
4.005 × 8.01 inches, with antialiasing. Short markers make each endpoint
visible, including when just one coordinate is omitted. The unchanged
`layout_recall_page` case checks that explicit page settings still win.

The `layout_cell_chain` and `layout_cell_turns` sheets measure the endpoint
of a fixed-cell field with solid markers. They isolate the advance from the
substitute font shapes. A 52-dot symbol advances 51 dots in the positive
direction. Six separate fields move 306 dots. A single field containing six
cells moves 311. The [test](../../tests/unit_layout_display.rs) checks both.

`^FM` selects the first origin for one PDF417 or MicroPDF417 and recognizes
`e` exclusions. There is no structured append across several positions.
Other fields ignore `^FM` as specified by the
[Zebra programming guide, p. 197](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/zpl-zbi2-pg-en.pdf#page=197).

| Source | Behavior | Before (px) | After (px) | Prior ink IoU | Full pair |
| --- | --- | ---: | ---: | ---: | --- |
| [`layout_home.zpl`](../unit/layout_home.zpl) | Label home without an explicit origin | 26,999 | 0 | 49.68% | [813 × 1626](../diffs/unit/zpl/layout_home.png) |
| [`layout_shift.zpl`](../unit/layout_shift.zpl) | Horizontal shifts and label top | 21,456 | 0 | 70.27% | [813 × 1626](../diffs/unit/zpl/layout_shift.png) |
| [`layout_fractional.zpl`](../unit/layout_fractional.zpl) | Fractional offsets | 136,561 | 0 | 1.62% | [813 × 1626](../diffs/unit/zpl/layout_fractional.png) |
| [`layout_half_dots.zpl`](../unit/layout_half_dots.zpl) | Negative half dots | 90,950 | 0 | 12.31% | [813 × 1626](../diffs/unit/zpl/layout_half_dots.png) |
| [`layout_metric.zpl`](../unit/layout_metric.zpl) | Metric and dot units | 8,688 | 0 | 89.70% | [813 × 1626](../diffs/unit/zpl/layout_metric.png) |
| [`layout_axes.zpl`](../unit/layout_axes.zpl) | Independent X and Y continuation | 71,232 | 0 | 12.00% | [813 × 1626](../diffs/unit/zpl/layout_axes.png) |
| [`layout_field_turns.zpl`](../unit/layout_field_turns.zpl) | Four field-origin turns | 12,608 | 0 | 71.65% | [813 × 1626](../diffs/unit/zpl/layout_field_turns.png) |
| [`layout_baseline_turns.zpl`](../unit/layout_baseline_turns.zpl) | Four typeset turns | 12,480 | 0 | 71.90% | [813 × 1626](../diffs/unit/zpl/layout_baseline_turns.png) |
| [`layout_defaults.zpl`](../unit/layout_defaults.zpl) | Default field orientation | 76,144 | 0 | 19.30% | [813 × 1626](../diffs/unit/zpl/layout_defaults.png) |
| [`layout_images.zpl`](../unit/layout_images.zpl) | Recalled and inline images | 20,468 | 0 | 50.81% | [813 × 1626](../diffs/unit/zpl/layout_images.png) |
| [`layout_symbol_edges.zpl`](../unit/layout_symbol_edges.zpl) | Symbol edges and QR quiet zones | 48,182 | 0 | 54.98% | [813 × 1626](../diffs/unit/zpl/layout_symbol_edges.png) |
| [`layout_multi_origin.zpl`](../unit/layout_multi_origin.zpl) | PDF417 origins and exclusions | 47,136 | 0 | 32.32% | [813 × 1626](../diffs/unit/zpl/layout_multi_origin.png) |
| [`layout_media.zpl`](../unit/layout_media.zpl) | Late print width | 44,515 | 0 | 23.78% | [813 × 1626](../diffs/unit/zpl/layout_media.png) |
| [`layout_invert.zpl`](../unit/layout_invert.zpl) | Inversion after clipping | 103,992 | 0 | 0.00% | [813 × 1626](../diffs/unit/zpl/layout_invert.png) |
| [`layout_mirror.zpl`](../unit/layout_mirror.zpl) | Mirror plus inversion | 147,708 | 0 | 0.00% | [813 × 1626](../diffs/unit/zpl/layout_mirror.png) |
| [`layout_recall.zpl`](../unit/layout_recall.zpl) | Offsets at recall | 73,984 | 0 | 6.98% | [813 × 1626](../diffs/unit/zpl/layout_recall.png) |
| [`layout_recall_turn.zpl`](../unit/layout_recall_turn.zpl) | Bound and fixed orientations | 70,914 | 0 | 2.02% | [813 × 1626](../diffs/unit/zpl/layout_recall_turn.png) |
| [`layout_recall_scale.zpl`](../unit/layout_recall_scale.zpl) | Inherited units and module width | 83,648 | 0 | 1.77% | [813 × 1626](../diffs/unit/zpl/layout_recall_scale.png) |
| [`layout_recall_nested.zpl`](../unit/layout_recall_nested.zpl) | Nested slots | 41,112 | 0 | 43.26% | [813 × 1626](../diffs/unit/zpl/layout_recall_nested.png) |
| [`layout_recall_page.zpl`](../unit/layout_recall_page.zpl) | Stored page settings | 0 | 0 | 100.00% | [813 × 1626](../diffs/unit/zpl/layout_recall_page.png) |
| [`layout_cell_chain.zpl`](../unit/layout_cell_chain.zpl) | One, six and twelve fixed-cell fields | 46,980 | 0 | 57.30% | [813 × 1626](../diffs/unit/zpl/layout_cell_chain.png) |
| [`layout_cell_turns.zpl`](../unit/layout_cell_turns.zpl) | Fixed cells in four directions | 29,376 | 0 | 24.52% | [813 × 1626](../diffs/unit/zpl/layout_cell_turns.png) |

## EPL

`ZB` now prints from the opposite edge. `R` clears an earlier `q`
setting and survives `N`. The three independent monochrome masks test the
printed sheets. [EPL2 guide, pp. 122, 137, 143 and 170](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf#page=170)

| Source | Behavior | Before (px) | After (px) | Prior ink IoU | Full pair |
| --- | --- | ---: | ---: | ---: | --- |
| [`epl_layout_bottom.epl`](../unit/epl_layout_bottom.epl) | Bottom-first feed | 90,126 | 0 | 0.00% | [812 × 1624](../diffs/unit/epl/epl_layout_bottom.png) |
| [`epl_layout_reference.epl`](../unit/epl_layout_reference.epl) | Margin after width | 114,934 | 0 | 5.35% | [812 × 1624](../diffs/unit/epl/epl_layout_reference.png) |
| [`epl_layout_width.epl`](../unit/epl_layout_width.epl) | Centered strip | 26,660 | 0 | 45.67% | [812 × 1624](../diffs/unit/epl/epl_layout_width.png) |

## TSPL

`REFERENCE` addresses subsequent fields. `SHIFT` moves the whole buffer,
including a `REVERSE` region. The QR and PDF417 masks use independent
encoders. The optional `U` caption uses an approximate 14 × 25 dot font 8
cell and is checked separately. [TSC manual, pp. 17–20, 83–86, 96 and 101–102](https://fs.tscprinters.com/system/files/31-0000001-00_tspl_tspl2_programming_3_0.pdf#page=119)

| Source | Behavior | Before (px) | After (px) | Prior ink IoU | Full pair |
| --- | --- | ---: | ---: | ---: | --- |
| [`tspl_layout_shift.tspl`](../unit/tspl_layout_shift.tspl) | Reference and final shift | 13,036 | 0 | 43.74% | [360 × 240](../diffs/unit/tspl/tspl_layout_shift.png) |
| [`tspl_layout_mirror.tspl`](../unit/tspl_layout_mirror.tspl) | Odd-page reflection | 18,259 | 0 | 36.19% | [361 × 239](../diffs/unit/tspl/tspl_layout_mirror.png) |
| [`tspl_layout_qr_grid.tspl`](../unit/tspl_layout_qr_grid.tspl) | Nine QR anchor points | 28,011 | 0 | 10.97% | [480 × 480](../diffs/unit/tspl/tspl_layout_qr_grid.png) |
| [`tspl_layout_qr_area.tspl`](../unit/tspl_layout_qr_area.tspl) | QR area and whole cells | 23,390 | 0 | 21.17% | [416 × 234](../diffs/unit/tspl/tspl_layout_qr_area.png) |
| [`tspl_layout_pdf_area.tspl`](../unit/tspl_layout_pdf_area.tspl) | Centered PDF417 turns | 29,824 | 0 | 0.00% | [560 × 560](../diffs/unit/tspl/tspl_layout_pdf_area.png) |

## CPCL

The first two cases previously rejected omitted coordinates, including
a counted image header with binary data. The other two exercise motion
and an unshifted retained buffer. Additional tests exercise non-cardinal
scalable text and heading-dependent alignment. [CPCL for Link-OS, pp. 120–143, 156 and 289](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=142)

| Source | Behavior | Before (px) | After (px) | Prior ink IoU | Full pair |
| --- | --- | ---: | ---: | ---: | --- |
| [`cpcl_layout_axes.cpcl`](../unit/cpcl_layout_axes.cpcl) | Omitted CPCL coordinates | No image | 0 | — | [360 × 240](../diffs/unit/cpcl/cpcl_layout_axes.png) |
| [`cpcl_layout_bytes.cpcl`](../unit/cpcl_layout_bytes.cpcl) | Counted graphic data | No image | 0 | — | [208 × 112](../diffs/unit/cpcl/cpcl_layout_bytes.png) |
| [`cpcl_layout_move.cpcl`](../unit/cpcl_layout_move.cpcl) | Print-time movement | 20,940 | 0 | 34.51% | [360 × 240](../diffs/unit/cpcl/cpcl_layout_move.png) |
| [`cpcl_layout_persist.cpcl`](../unit/cpcl_layout_persist.cpcl) | Retained buffer | 18,892 | 0 | 19.51% | [360 × 240](../diffs/unit/cpcl/cpcl_layout_persist.png) |

## DPL

The system command sequence in `dpl_layout_page` previously produced no
label. Reflection about a record column and whole-page rotation are separate
operations. The two barcode cases use hand-specified Code 39 runs.
[DPL Class Series 2 programming manual](https://www.id-integration.net/docs/Datamax/Datamax_Programming_CL2_88-2341-01_L.pdf#page=166)

| Source | Behavior | Before (px) | After (px) | Prior ink IoU | Full pair |
| --- | --- | ---: | ---: | ---: | --- |
| [`dpl_layout_units.dpl`](../unit/dpl_layout_units.dpl) | Physical offsets | 43,150 | 0 | 12.12% | [812 × 1624](../diffs/unit/dpl/dpl_layout_units.png) |
| [`dpl_layout_page.dpl`](../unit/dpl_layout_page.dpl) | System-level rotation | No image | 0 | — | [812 × 1624](../diffs/unit/dpl/dpl_layout_page.png) |
| [`dpl_layout_turns.dpl`](../unit/dpl_layout_turns.dpl) | Bottom-left pivot | 16,128 | 0 | 14.29% | [812 × 1624](../diffs/unit/dpl/dpl_layout_turns.png) |
| [`dpl_layout_mirror.dpl`](../unit/dpl_layout_mirror.dpl) | Per-record reflection | 18,536 | 0 | 34.92% | [812 × 1624](../diffs/unit/dpl/dpl_layout_mirror.png) |

## Decoded data

ZXing-C++ 2.3.0 found 43 symbols before and 57 after in whole-page scans
with rotation enabled and downscaling disabled. For every page, new
formats, raw bytes, orientations and corners match the detections on the
reference. A decoder can merge duplicates or miss reflected symbols.
The totals count detections and do not estimate field scan rates.

| Example | Before | After |
| --- | --- | --- |
| ZPL `^BC` with implicit home | None | `12345678` |
| ZPL `^FW` with six Code 128 fields | 3 detected | 6 detected |
| ZPL `^FM` with `^B7` | None | `HELLO123` |
| ZPL `^BE` and `^BU` | `4006381333931` and `123456789012` | Same values |
| TSPL `QRCODE` with nine anchor positions | 4 × `A12` | 9 × `A12` |
| TSPL `QRCODE` with size constraints | 1 × `A12` | 3 × `A12` |
| DPL rotation 1–4 | 4 × `A1` | 4 × `A1` |

Each quadrant of the TSPL PDF417 example decodes to `LAYOUT` separately.
In reading order the angles reported by ZXing change from 0°, 90°, 180°,
−90° to 0°, −90°, 180°, 90°. Each symbol is centered in its area.

## Broader checks and limits

In a separate sweep of 406 unique synthetic ZPL jobs, 241 had fewer
pixels differing from Labelary by more than 32 levels and 159 had the
same count. Six had no comparable image. No comparable job increased.
Among the 400 comparable outputs, exact matches rose from 131 to 295.
Residuals include glyph outlines and advances, curve edges, units and
state across formats. Labelary also moves non-PDF fields with `^FM`,
unlike the documented scope. Physical printer output was not measured.

## Equivalent coordinates and transforms

The following cross-checks compare pairs of inputs within the same version.
They are separate from the 38 independent golden cases above. All use the
same 541 × 371 dot canvas. Count each PNG mode separately.

| Comparison | Old match | Old difference | Old missing image | New match |
| --- | ---: | ---: | ---: | ---: |
| 57 jobs with 206 translations, rotations and reflections | 210 | 186 | 16 | 412 |
| 55 CPCL headers with X, Y or both coordinates preset | 0 | 60 | 270 | 330 |

For the first set, undo the specified flip and translation. Compare only
the common window when a shift moves part of the paper out of view.
For the second, compare every pixel of the page against a job that writes
both coordinates directly. The [placement test](../../tests/unit_layout_display.rs)
also checks this with QR, PDF417, Data Matrix, Code 128, multiline and
concatenated text.

In this example, `XY 220 180` followed by `B QR U 4` must have the same
effect as `B QR 220 180 U 4`. The old parser consumed the module option as
coordinates. Both symbols decode to `HELLO`.

| Before · (0, 4) · 126 × 126 | After · (220, 180) · 84 × 84 |
| --- | --- |
| ![QR in the upper-left corner](cpcl-xy-before.png) | ![QR at the intended origin](cpcl-xy-after.png) |

```text
! 0 203 203 371 1
PW 541
XY 220 180
B QR U 4
MA,HELLO
ENDQR
PRINT
```

### Continuation after MaxiCode and images in stored formats

The short black marker below the symbol follows `^FT,294`. At 8 dots/mm
the MaxiCode symbol is 200 dots wide. Its left edge is at 38, so the
marker's X coordinate must be 238. Both images show a 480 × 320 dot
vector PNG without antialiasing.

| Before · X = 0 | After · X = 238 |
| --- | --- |
| ![Marker at the paper edge](maxicode-before.png) | ![Marker at the symbol edge](maxicode-after.png) |

```zpl
^XA^FO55,8^GB34,6,6^FS^FO38,29^BD4^FDHELLO WORLD^FS
^FT,294^GB20,9,9^FS^XZ
```

Twelve jobs compare missing coordinates against explicit ones after
`^BD`. Another twelve compare inline execution with stored formats.
Loading a `~DG` bitmap with `^IL` keeps its page origin through `^XF`.
With `^LH18,25^LS3^FO40,50`, both `^IM` and `^XG` use (55, 75).
The [tests](../../tests/unit_layout_display.rs) also cover page shifts,
mirror and inversion. Across both PNG modes, the matching pairs went
from 8/48 to 48/48. At 1× and 3× in PDFium and Poppler, the matching
PDF pairs went from 16/96 to 96/96. These are equivalence checks.

### Text properties in stored formats

The [Arabic text test](../../tests/unit_layout_display.rs) compares a
recalled `^ALN` field containing `سلام 123` to the same field printed
inline. `^PA0,1,1,1` in the format must enable shaping after the caller
selects `^PA0,0,0,0`. It also checks explicit resets, inherited settings,
multiple fields and nested formats. Before the fix, the first comparison
differed at 1,947 raster pixels and 1,992 vector PNG pixels. Both now
match exactly at 8 dots/mm.

## Existing jobs and interfaces

### Fixed-width text

These [tests](../../tests/unit_layout_display.rs) put `H` after 0, 10, 20,
30 and 40 instances of `I`. The entire final cell must match an isolated
`H` placed directly at the expected column. The table gives the horizontal
error of the rightmost ink at column 41. A negative value means left of target.

| Language | Pitch in dots | Old raster | Old vector PNG | Both now |
| --- | ---: | ---: | ---: | ---: |
| EPL | 28 | −1 | −1 | 0 |
| TSPL | 32 | −1 | −2 | 0 |
| CPCL | 24 | −1 | −1 | 0 |
| DPL | 24 | −1 | −1 | 0 |

Thirteen local renderer snapshots changed. Twelve include fixed-width text.
Of those, `epl_text_cells` and `epl_text_pages` also use plain zeros.
In the [TSPL text snapshot](../unit/tspl_text_styles.tspl) the page also moves
down 10 dots. Correcting the pitch changes 912 pixels relative to that
translation. In [DPL artwork](../unit/dpl_2d_graphics.dpl), moving only the
two QR regions down 64 dots reproduces the new snapshot exactly. The DPL
homepage example moves its QR down 32 dots. In the EPL homepage
preview only the centers of the three zeros in `000123` changed.
All five homepage previews
still decode to `000123` for both Code 128 and QR. The [vector snapshots](../vector/README.md)
cover device pixels and PDFium output, including the reviewed paths in the
TSPL reverse region and CPCL barcode overlap.

### CPCL angle and translation

Moving an angled line by whole dots used to change the coverage of
individual glyph edges. For example, `ROTATE 225` with `MOVE 16 -8`
changed a black pixel to white in both PNG modes. The [placement test](../../tests/unit_layout_display.rs)
compares the whole common area, including clipped text and a right angle.

Three grids of 24 angles were translated by 2 mm horizontally and 1 mm
vertically. At 6, 8, 12 and 24 dots/mm all 48 grid comparisons match in
raster and vector PNG with antialiasing on and off. Repeating the 742
transform and coordinate checks with antialiasing at those densities
also eliminates the 26 previous mismatches out of 2,968 checks. The
comparison build for this sweep was `0613087`, which already understood
sloped text.

### DPD UK Code 128

The [original upright capture](../labels/dpduk.png) decodes to
`%007500122001234567890101901`. The older [EPL](../labels/dpduk.epl)
sample encoded different digits, even though its postcode, depot and parcel
fields already used the anonymized values. Both barcodes start at (50, 550)
and span 211 modules at three dots per module. The EPL, CLP and HTML samples
now agree with the capture, including the grouped text below the bars.
The HTML image uses bwip-js 4.11.4 with `bcid=code128`, `scale=2`,
`height=0.1` and no text.

![DPD UK reference, previous output and corrected Code 128](dpduk-code128.png)

Against [0613087](https://github.com/GOODBOY008/labelize/commit/06130876bf34f8335db2cc58b26a4105adff678b),
this input correction removes all 25,200 differing bar pixels in both PNG
modes. At `d4a5ee5` the whole-page raster score fell from 5.287691%
to 3.384803%. The [golden test](../../tests/e2e_golden.rs) undoes
the printed page's `ZB` rotation and checks all 200 rows, both quiet zones
and the adjacent blank rows exactly. The encoder, reference and page
limit are unchanged.

### DPD UK routing fields

The two fields in the [EPL sample](../labels/dpduk.epl) exceeded the
available width at the original 203 dpi pitch. The 16 cells of
`FR-EXP-0100-TST0` used 768 dots, with only 673 left on the sheet.
They covered `Service` and ran off the right edge. `75T00` needed 160
dots in a 128-dot space. Its final zero disappeared.

![DPD UK routing fields in the reference, before and after](dpduk-routing.png)

The template now uses `A105,390,0,2,2,6,N` and `A645,472,0,3,1,4,N`.
These select 24- and 14-dot advances, so the fields occupy 384 and
70 dots. Both strings, the page origin and normal fixed-pitch clipping
are unchanged. The [EPL guide](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf#page=44)
gives the resident font sizes. EPL fonts 1–4 default to plain zeros.
The renderer removes the substitute's center dot from the outline before
scaling. This keeps the outer stroke intact even in a tall, narrow cell.

| Upright region, left and top inclusive | Raster at `d4a5ee5` | Raster now | Vector PNG at `d4a5ee5` | Vector PNG now |
| --- | ---: | ---: | ---: | ---: |
| Route and Service (130, 386) to (813, 471) | 17,648 | 8,373 | 17,878 | 8,366 |
| `75T00` (669, 471) to (813, 539) | 2,713 | 551 | 2,726 | 537 |
| Code 128 and quiet zones | 0 | 0 | 0 | 0 |
| Whole page | 3.384803% | 2.512977% | 3.452961% | 2.560408% |

Counts use the carrier report's grayscale threshold of 32. The new
[test](../../tests/e2e_golden.rs) also counts all 16 characters to the
left of `Service` and all five in the shorter line. Each ink edge must
be within eight and four dots of the reference respectively. Both strings
remain searchable in vector PDF. The [current page](../diffs/labels/epl/dpduk.png)
and [difference mask](../diffs/labels/epl/dpduk_diff.png) still show
differences in outlines and character spacing outside the bars.

### DPD UK stroke weight

The first layout correction fit both strings using the regular face.
They had only 58% of the reference ink. The preview now uses a bold
monospace face for resident fonts 1–4 when the vertical multiplier is
at least three times the horizontal multiplier. This is a substitute-font
calibration. The advance stays fixed, including the gap. Other sizes
keep their previous weight.

![DPD UK reference, regular and bold at twice the original size](dpduk-weight.png)

| Black pixels at 8 dots/mm | Go capture | Regular raster | Final raster | Final vector PNG |
| --- | ---: | ---: | ---: | ---: |
| `FR-EXP-0100-TST0` | 10,826 | 6,276 | 10,614 (98.0%) | 10,870 (100.4%) |
| `75T00` | 1,856 | 1,073 | 1,839 (99.1%) | 1,919 (103.4%) |

The [golden check](../../tests/e2e_golden.rs) measures the two codes
separately, excluding the Service heading. It allows 10% variation from
the reference ink count in each field. This catches thin text even when
all the characters fit. [Rotation tests](../../tests/unit_text_cell_geometry.rs)
also verify the pitch and mixed case at all four turns. The pen uses the
printer's nominal pitch so three spaces match an explicit three-cell shift
even at antialiased edges.

### Previous comparisons

Of 285 existing report rows, 268 keep their scores, ten improve and seven
show a small increase. DPD UK includes the sample edits above. Correcting
the pitch changes the placement of some substitute glyphs. The shared
plain-zero correction reduces differences in four ZPL jobs. All 16
affected rows with a limit still pass. `bitmap_font_advance` remains
report-only. Changes are in percentage points.

| Job | Before | After | Change | Limit |
| --- | ---: | ---: | ---: | ---: |
| [`dpduk`](../diffs/labels/epl/dpduk.png) | 5.290944% | 2.512977% | -2.777967 | 6.50% |
| [`epl2_showcase`](../diffs/labels/epl/epl2_showcase.png) | 1.329185% | 1.344087% | +0.014902 | 2.00% |
| [`bitmap_font_advance`](../diffs/unit/zpl/bitmap_font_advance.png) | 1.043468% | 1.036584% | -0.006884 | — |
| [`fb_bitmap_line_pitch`](../diffs/unit/zpl/fb_bitmap_line_pitch.png) | 1.870663% | 1.870057% | -0.000606 | 3.00% |
| [`text_box_pitch`](../diffs/unit/zpl/text_box_pitch.png) | 2.846805% | 2.845519% | -0.001286 | 3.00% |
| [`text_ft_auto_pos`](../diffs/unit/zpl/text_ft_auto_pos.png) | 0.433606% | 0.335038% | -0.098568 | 2.50% |
| [`text_named_ocr`](../diffs/unit/zpl/text_named_ocr.png) | 2.685376% | 2.679324% | -0.006052 | 2.80% |
| [`tspl_real_drybox`](../diffs/unit/tspl/tspl_real_drybox.png) | 6.755000% | 6.732813% | -0.022187 | 8.50% |
| [`tspl_real_probe_full`](../diffs/unit/tspl/tspl_real_probe_full.png) | 10.908854% | 10.897812% | -0.011042 | 12.50% |
| [`tspl_real_probe_text`](../diffs/unit/tspl/tspl_real_probe_text.png) | 0.535625% | 0.535000% | -0.000625 | 2.00% |
| [`tspl_real_sklad`](../diffs/unit/tspl/tspl_real_sklad.png) | 7.291667% | 7.317023% | +0.025356 | 9.00% |
| [`tspl_real_te210`](../diffs/unit/tspl/tspl_real_te210.png) | 7.147135% | 7.126519% | -0.020616 | 9.00% |
| [`cpcl_manual_examples`](../diffs/unit/cpcl/cpcl_manual_examples.png) | 13.535880% | 13.540943% | +0.005063 | 15.00% |
| [`cpcl_real_asset_tag`](../diffs/unit/cpcl/cpcl_real_asset_tag.png) | 18.278750% | 18.295000% | +0.016250 | 18.50% |
| [`cpcl_real_receipt`](../diffs/unit/cpcl/cpcl_real_receipt.png) | 6.292917% | 6.302083% | +0.009166 | 10.50% |
| [`cpcl_real_route_label`](../diffs/unit/cpcl/cpcl_real_route_label.png) | 5.788125% | 5.793125% | +0.005000 | 13.00% |
| [`cpcl_shipping`](../diffs/unit/cpcl/cpcl_shipping.png) | 13.441530% | 13.445561% | +0.004031 | 17.50% |



The historical `dpduk` and `epl2_showcase` carrier references are upright.
These two comparisons explicitly disable feed inversion. Separate tests
verify that each default printed image is the buffer rotated by 180°.
No existing independent reference or tolerance has changed.

### API compatibility

The CLI, `POST /convert`, Rust, WASM and host JNI tests exercised the same
raw input files and options as release 1.16.3. The two CPCL errors and
DPL empty job mentioned above are now accepted. Rust users who create
or destructure `LabelPosition` exhaustively need the
[new fields or default tail](../../docs/RENDERING_NOTES.md#low-level-rust-positions).

## Reproduce the checks

```sh
cargo test --locked --features vector --test unit_layout_display
cargo test --locked --features vector --test e2e_golden layout_
cargo test --locked --features vector --test e2e_golden dpduk
cargo test --locked --test e2e_diff_report -- --nocapture
cargo test --locked --test e2e_golden
```

[Unit report](../diffs/unit/README.md) · [Reference generator](../unit/generate_layout_references.py) · [Layout notes](../../docs/RENDERING_NOTES.md#page-layout-and-continuation)

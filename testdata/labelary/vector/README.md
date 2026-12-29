# Vector exports compared with Labelary

Each image shows **Labelary, Labelize and the red mask** at 1×. The top row uses the vector scene PNG. The bottom row uses PDFium to render the PDF. A red dot indicates an absolute difference above 32 in any RGBA channel. The table shows **any change / above 32**. If only smaller deltas occur, the counts link to a mask showing every change.

The [counts](counts.tsv) include every 1×, 3× and 8× export in the [vector suite](../../vector/cases.json). At larger scales each sample is tested against its original Labelary dot without filtering. A printer dot counts once if any sample differs. These extra measurements stay outside the [main raster totals](../comparisons/README.md).

The [five additional captures](extras.tsv) cover two original ZPL jobs, two CPCL line drawings and the rotated EPL page. The vector API applies `ZB`, so this EPL equivalent adds `^POI` to the [upright carrier job](../indirect/epl2_showcase.zpl). The CPCL equivalents use `^GD`. Its shallow strokes can be much lighter than native `LINE`. Seven jobs reuse the original Labelary requests from the raster report.

[Reproduction](../README.md#vector-exports) · [Native vector regressions](../../vector/)

| Job | Method | Labelary | Scene dots | PDF dots | 1× |
| --- | --- | --- | ---: | ---: | --- |
| [labels-fedex-001](../../labels/fedex.zpl) | Direct | [ZPL](../../labels/fedex.zpl) · [PNG](../../labels/fedex.png) | 27,358 / 19,992 | 42,518 / 23,062 | [Compare](labels-fedex-001-comparison.png) |
| [labels-bpost-001](../../labels/bpost.zpl) | Direct | [ZPL](../../labels/bpost.zpl) · [PNG](../../labels/bpost.png) | 28,205 / 20,116 | 48,687 / 23,449 | [Compare](labels-bpost-001-comparison.png) |
| [labels-canadapost-001](../../labels/canadapost.zpl) | Direct | [ZPL](../../labels/canadapost.zpl) · [PNG](../../labels/canadapost.png) | 29,180 / 21,197 | 50,413 / 24,889 | [Compare](labels-canadapost-001-comparison.png) |
| [labels-epl2_showcase-001](../../labels/epl2_showcase.epl) | Indirect | [ZPL](../../labelary/vector/epl2_showcase_zb.zpl) · [PNG](../../labelary/vector/epl2_showcase_zb.png) | 50,315 / 43,951 | 82,027 / 51,015 | [Compare](labels-epl2_showcase-001-comparison.png) |
| [unit-tspl_real_probe_full-001](../../unit/tspl_real_probe_full.tspl) | Indirect | [ZPL](../../labelary/indirect/tspl_real_probe_full.zpl) · [PNG](../../labelary/indirect/tspl_real_probe_full.png) | 29,900 / 26,341 | 39,165 / 31,758 | [Compare](unit-tspl_real_probe_full-001-comparison.png) |
| [unit-tspl_graphics-001](../../unit/tspl_graphics.tspl) | Indirect | [ZPL](../../labelary/indirect/tspl_graphics.zpl) · [PNG](../../labelary/indirect/tspl_graphics.png) | 1,876 / 1,190 | 1,968 / 328 | [Compare](unit-tspl_graphics-001-comparison.png) |
| [unit-cpcl_manual_examples-001](../../unit/cpcl_manual_examples.cpcl) | Indirect | [ZPL](../../labelary/indirect/cpcl_manual_examples.zpl) · [PNG](../../labelary/indirect/cpcl_manual_examples.png) | 20,352 / 20,153 | 21,154 / 20,534 | [Compare](unit-cpcl_manual_examples-001-comparison.png) |
| [unit-dpl_2d_graphics-001](../../unit/dpl_2d_graphics.dpl) | Indirect | [ZPL](../../labelary/indirect/dpl_2d_graphics.zpl) · [PNG](../../labelary/indirect/dpl_2d_graphics.png) | 23,653 / 22,622 | 28,059 / 25,429 | [Compare](unit-dpl_2d_graphics-001-comparison.png) |
| [regression-one_dot_diagonals-001](../../vector/fixtures/regression/one_dot_diagonals.cpcl) | Indirect | [ZPL](../../labelary/vector/one_dot_diagonals.zpl) · [PNG](../../labelary/vector/one_dot_diagonals.png) | 3,705 / 2,677 | [2,682 / 0](regression-one_dot_diagonals-001-pdfium-1x-any.png) (max 19) | [Compare](regression-one_dot_diagonals-001-comparison.png) |
| [unicode-text](../../vector/fixtures/text.zpl) | Direct | [ZPL](../../vector/fixtures/text.zpl) · [PNG](../../labelary/vector/text.png) | 8,224 / 6,803 | 13,232 / 8,705 | [Compare](unicode-text-comparison.png) |
| [native-content](../../vector/native_content.zpl) | Direct | [ZPL](../../vector/native_content.zpl) · [PNG](../../labelary/vector/native_content.png) | 4,068 / 3,374 | 4,687 / 2,786 | [Compare](native-content-comparison.png) |
| [regression-multi_dot_diagonals-001](../../vector/fixtures/regression/multi_dot_diagonals.cpcl) | Indirect | [ZPL](../../labelary/vector/multi_dot_diagonals.zpl) · [PNG](../../labelary/vector/multi_dot_diagonals.png) | 2,612 / 2,364 | 2,612 / 2,364 | [Compare](regression-multi_dot_diagonals-001-comparison.png) |

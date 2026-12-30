# ZPL numbered fields compared with Labelary

The four increases in the [original audit](../README.md#zpl-submitted-unchanged)
come from which values get printed, where they appear and when the clock is
expanded. The default **Printer** mode keeps the intended SKU, route, bin
number and date. Select **Labelary preview** to reproduce the command order
seen in the [Labelary API](https://labelary.com/service.html). Both modes
run locally. **Check the barcode before using a preview for fulfillment.**
The preview leaves the SKU barcode blank in 02 and encodes literal date
markers in 05.

[Before and after masks](comparisons/masks.png) · [Raw pixel counts](comparisons/results.csv) · [Capture hashes](manifest.json) · [Golden tests](../../../tests/common/zpl_field_goldens.rs)

## Same source, same reference

The input for each row is the original ZPL. All four columns use its
unchanged Labelary PNG. Counts include every pixel of the 813 × 1626 page
where any RGBA channel differs by more than 32. The table also shows why a
lower count alone can be misleading. The pre-PR engine could leave fields
empty, which happens to resemble the reference for 02.

| Original input | Before PR [35c0a48](https://github.com/GOODBOY008/labelize/commit/35c0a481a58b92b59643492e79acfa6e0c9ca10f) | Before this fix [fb692a2](https://github.com/GOODBOY008/labelize/commit/fb692a21b4c4d9f8065658b94167a6b14fffc67e) | Printer | Labelary preview | Preview vs reference |
| --- | ---: | ---: | ---: | ---: | --- |
| [02 Two recalls](../../unit/zpl_syntax_recall.zpl) | 6,389 | 23,933 | 23,933 | 1,302 | [Reference](../../unit/zpl_syntax_recall.png) · [Preview](comparisons/recall.png) · [Mask](comparisons/recall_diff.png) |
| [03 Repeated value](../../unit/zpl_syntax_replace.zpl) | 2,751 | 8,758 | 8,758 | 2,667 | [Reference](../../unit/zpl_syntax_replace.png) · [Preview](comparisons/replace.png) · [Mask](comparisons/replace_diff.png) |
| [04 Inline value](../../unit/zpl_syntax_inline.zpl) | 4,328 | 5,077 | 5,077 | 2,063 | [Reference](../../unit/zpl_syntax_inline.png) · [Preview](comparisons/inline.png) · [Mask](comparisons/inline_diff.png) |
| [05 Date and sequence](../../unit/zpl_syntax_clock.zpl) | 4,037 | 23,594 | 23,594 | 3,853 | [Reference](../../unit/zpl_syntax_clock.png) · [Preview](comparisons/clock.png) · [Mask](comparisons/clock_diff.png) |
| **Total** | **17,505** | **61,362** | **61,362** | **9,885** | **83.89% fewer than fb692a2** |

The middle column in the image also shows the output before this fix.
Those four PNGs still match the default mode pixel for pixel. Only the
illustrations trim blank space. No alignment, rescaling or masking is
applied to the measurements.

![Original Labelary response, printer default and optional Labelary preview](comparisons/overview.png)

![Pixels above threshold in printer mode and the optional preview](comparisons/masks.png)

At a threshold of zero the total changes from 67,503 to 16,312. The
remaining differences are in text, including the small marks at the
origin. The full-width barcode bands in 02 and 05 match the corresponding
Labelary pixels exactly in preview mode. The [barcode tests](../../../tests/e2e_syntax_display.rs)
also check the decoded data in raster and vector output.

## Why EAST and WEST both appear

The [original job](../../unit/zpl_syntax_replace.zpl) recalls a template
with one empty `^FN2` field, then supplies two values.

```zpl
^XFR:ROUTE^FS
^FN2^FDEAST-21^FS
^FN2^FDWEST-09^FS
```

Printer mode uses the last assignment for that slot. In Labelary the
first value fills the slot. The second has no open slot and prints as a
separate field at the default origin. Its letters are only seven dots
high. Swapping only those two lines swaps both visible values. The JSON
coordinates below are text baselines.

![Route and top-left corner at eight times the original size, in both assignment orders and with one value](comparisons/order.png)

| Supplied values in order | Printer, template | Labelary and preview, template (32, 160) | Labelary and preview, corner (0, 7) | Labelary evidence |
| --- | --- | --- | --- | --- |
| `EAST-21` → `WEST-09` | `WEST-09` | `EAST-21` | `WEST-09` | [PNG](../../unit/zpl_syntax_replace.png) · [JSON](json/replace.json) |
| [`WEST-09` → `EAST-21`](order/replace_reversed.zpl) | `EAST-21` | `WEST-09` | `EAST-21` | [PNG](order/replace_reversed.png) · [JSON](json/replace_reversed.json) |
| [`WEST-09` only](portable/replace.zpl) | `WEST-09` | `WEST-09` | Empty | [PNG](portable/replace.png) · [JSON](json/replace_portable.json) |

The tests check the first 18 rows separately from the rest of each page.
The preview differs from Labelary there by 43, 58 and 0 pixels respectively.
An empty margin would differ by 149 and 123 pixels in the two multi-value
jobs. A better match on the larger letters cannot hide missing corner text.

## How to keep the intended fields in both renderers

Each [rewritten job](portable/) has a **separate** Labelary capture.
Neither the new source nor its PNG enters the original comparison above.
On all four rewrites both local modes match the original printer-mode
output exactly. The last column measures the residual text differences
against the rewrite's own Labelary PNG.

| Job | What the original does in Labelary | Portable input | Pixels above 32 |
| --- | --- | --- | ---: |
| [02 trace](json/recall.json) | `^FN6` precedes both `^XF` commands. `SKU-5842` prints in the corner and both recalled fields remain empty. | [Recall both templates first](portable/recall.zpl), then supply the value once. The barcode reads `SKU-5842`. | [2,221](portable/recall.png) |
| [03 trace](json/replace.json) | The first assignment fills the template. | [Send only the final route](portable/replace.zpl) after the recall. | [3,004](portable/replace.png) |
| [04 trace](json/inline.json) | The positioned value fills the earlier field. `#7,b,1,3#` starts at the last character and reads forward, returning `6`. | [Declare both slots](portable/inline.zpl) before supplying `BAY-126`. For this fixed-length ID use `#7,f,5,3#` to extract `126`. | [3,162](portable/inline.png) |
| [05 trace](json/clock.json) | The source fields overlap at the origin. `^FE` sees the date markers before `^FC` expands them. The barcode reads `@Y@m@d-007`. | [Apply the clock and sequence on each output field](portable/clock.zpl). The barcode reads `20240229-007`. | [2,888](portable/clock.png) |

These observations apply to the tested jobs. No hardware printer was used.
The preview implements numbered-field behavior only. It does not switch
the font engine, paper size or barcode encoder.

## Additional checks

- Each [explicit layout](visible/) spells out the fields that Labelary drew.
  Its API response matches the original capture in every channel. This
  checks field placement independently from glyph rasterization.
- Eight [font A jobs](font-a/) exercise `^FO` and `^FT` at four orientations
  and nine sizes each. Correcting the gap and baseline in the six-dot
  cell reduces their combined difference from 200,013 to 123,580 pixels.
- The [larger matrix](../README.md#field-matrix) measures both modes on
  840 direct ZPL comparisons and retains 276 indirect EPL comparisons.
  The [parser tests](../../../tests/unit_zpl_labelary_fields.rs) also
  cover repeated recalls, empty values, copy sequencing, excluded PDF417
  fields and Unicode slices.

## Reproduce

Run these commands at the repository root with Python 3.11 and Pillow.
Use a CLI built from `fb692a2` as `output/before-labelize`. The script
reads the pinned responses offline and writes under `output/zpl-field-preview/`.
Pass `--output testdata/syntax-display/fields/comparisons` to refresh the
comparison figures.

```sh
cargo build --locked --release --features cli
target/release/labelize convert testdata/unit/zpl_syntax_replace.zpl \
  --dpmm 8 --width 101.625 --height 203.25 --antialias \
  --zpl-fields labelary -o output/route.png
python3 testdata/syntax-display/fields/compare.py --before-cli output/before-labelize
cargo test --locked --features vector --test e2e_golden zpl_field_goldens
cargo test --locked --features vector --test e2e_syntax_display
cargo test --locked --test unit_zpl_labelary_fields
python3 testdata/labelary/audit.py
```

For a live check, the following Bash command submits only the four
synthetic originals and 17 additional jobs to Labelary. It compares the
decoded pixels without replacing any capture.

```sh
python3 testdata/labelary/audit.py --live \
  unit/zpl_syntax_{recall,replace,inline,clock}.zpl \
  $(cd testdata && find syntax-display/fields -name '*.zpl' | sort)
```

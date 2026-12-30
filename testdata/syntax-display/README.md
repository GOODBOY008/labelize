# Forms, counters and clock fields

The [numbered-field report](fields/) compares the four increases with
the same Labelary originals in both modes. It includes [the EAST/WEST
order check](fields/#why-east-and-west-both-appear), barcode data and
[portable inputs](fields/portable/) for both renderers. The original
**After** column below remains the printer default.

## Labelary comparison

Every **Before** and **After** count below compares a Labelize rendering
to the same Labelary PNG. The [manifest](labelary/manifest.json) records
the request, endpoint, page index, dimensions and file hashes. **Pair**
places Labelary on the left. **Mask** marks full-page pixels where any
RGBA channel differs by more than 32. The four-column previews crop only
common whitespace.

| Source sent to Labelary | Jobs | Pages | Pages in both builds | Before, comparable | After, comparable | Printer, all pages | Labelary preview, all pages |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Original ZPL | 7 | 7 | 6 | 27,977 | 67,764 | 70,962 | 19,485 |
| Hand-written ZPL equivalents, indirect | 11 | 12 | 10 | 127,810 | 55,404 | 66,731 | N/A |

Each of the 19 current pages differs from its Labelary capture. The
[previous build](https://github.com/GOODBOY008/labelize/commit/35c0a481a58b92b59643492e79acfa6e0c9ca10f)
rejected jobs 07 and 12. Its only page for job 15 was `PARCEL 002`.
The table compares pages by output index and excludes missing pages from
both comparable totals. See also the [full reference audit](../labelary/README.md).

## ZPL submitted unchanged

| Job | Before (px) | Printer (px) | Printer (%) | Labelary preview (px) | Labelary evidence |
| --- | ---: | ---: | ---: | ---: | --- |
| [01 Prompted and default field numbers](../unit/zpl_syntax_fields.zpl) | 7,732 | 3,758 | 0.284280% | 3,758 | [ZPL](../unit/zpl_syntax_fields.zpl) · [PNG](../unit/zpl_syntax_fields.png) · [Pair](../diffs/unit/zpl/zpl_syntax_fields.png) · [Mask](../diffs/unit/zpl/zpl_syntax_fields_diff.png) |
| [02 One assignment before two recalls](../unit/zpl_syntax_recall.zpl) | 6,389 | 23,933 | 1.810448% | [1,302](fields/comparisons/recall.png) | [ZPL](../unit/zpl_syntax_recall.zpl) · [PNG](../unit/zpl_syntax_recall.png) · [Pair](../diffs/unit/zpl/zpl_syntax_recall.png) · [Mask](../diffs/unit/zpl/zpl_syntax_recall_diff.png) |
| [03 Two values for the same field](../unit/zpl_syntax_replace.zpl) | 2,751 | 8,758 | 0.662512% | [2,667](fields/comparisons/replace.png) | [ZPL](../unit/zpl_syntax_replace.zpl) · [PNG](../unit/zpl_syntax_replace.png) · [Pair](../diffs/unit/zpl/zpl_syntax_replace.png) · [Mask](../diffs/unit/zpl/zpl_syntax_replace_diff.png) |
| [04 Inline placements and substring](../unit/zpl_syntax_inline.zpl) | 4,328 | 5,077 | 0.384057% | [2,063](fields/comparisons/inline.png) | [ZPL](../unit/zpl_syntax_inline.zpl) · [PNG](../unit/zpl_syntax_inline.png) · [Pair](../diffs/unit/zpl/zpl_syntax_inline.png) · [Mask](../diffs/unit/zpl/zpl_syntax_inline_diff.png) |
| [05 Clock and serial references](../unit/zpl_syntax_clock.zpl) | 4,037 | 23,594 | 1.784804% | [3,853](fields/comparisons/clock.png) | [ZPL](../unit/zpl_syntax_clock.zpl) · [PNG](../unit/zpl_syntax_clock.png) · [Pair](../diffs/unit/zpl/zpl_syntax_clock.png) · [Mask](../diffs/unit/zpl/zpl_syntax_clock_diff.png) |
| [06 Charset isolation and recall](../unit/zpl_syntax_charset.zpl) | 2,740 | 2,644 | 0.200009% | 2,644 | [ZPL](../unit/zpl_syntax_charset.zpl) · [PNG](../unit/zpl_syntax_charset.png) · [Pair](../diffs/unit/zpl/zpl_syntax_charset.png) · [Mask](../diffs/unit/zpl/zpl_syntax_charset_diff.png) |
| [07 Default storage and lookup](../unit/zpl_syntax_lookup.zpl) | No page | 3,198 | 0.241918% | 3,198 | [ZPL](../unit/zpl_syntax_lookup.zpl) · [PNG](../unit/zpl_syntax_lookup.png) · [Pair](../diffs/unit/zpl/zpl_syntax_lookup.png) · [Mask](../diffs/unit/zpl/zpl_syntax_lookup_diff.png) |

![Original ZPL, before and after with Labelary and the mask](zpl.png)

### Interpreting the four increases

In a second experiment, Labelary rendered [literal ZPL fields](controls/)
without form references. For the six comparable jobs the difference from
these expanded captures fell from 70,078 to 17,677 pixels. Labelary drew
the original and expanded fields identically for jobs 01, 06 and 07.
The remaining jobs show differences in how the renderers interpret data.

| Job | Labelary result | Behavior tested here |
| --- | --- | --- |
| 02 | An assignment before retrieval appears at the origin. There is no readable barcode. | Both templates use the same `SKU-5842` value. |
| 03 | The template takes `EAST-21`. [`WEST-09` appears at the origin](fields/#why-east-and-west-both-appear). | The last explicit assignment replaces the first with `WEST-09`. |
| 04 | One position shows `BAY-126`. The substring gives `6`. | Both positions print. The backward substring returns `126` as in [Zebra’s third `^FE` example](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-fe.html). |
| 05 | The barcode contains the date indicators as literal text, `@Y@m@d-007`. | The date and serial number resolve before concatenation. The barcode contains `20240229-007`. |

Assignment precedence and the order of clock expansion are Labelize
policies. The captures document renderer differences. No physical printer
was used to settle the four cases.

## EPL compared indirectly

The [Labelary API](https://labelary.com/service.html) accepts ZPL input.
Each [hand-written equivalent](zpl-controls/) supplies the intended field
values and layout, including separate jobs for both logical pages in the
same EPL batch request. These comparisons can reveal missing content and
placement differences. They cannot establish how an EPL printer executes a form.

| Job | Before (px) | Printer (px) | Printer (%) | Labelary preview (px) | Labelary evidence |
| --- | ---: | ---: | ---: | --- |
| [08 Shelf form and three prompts](../unit/epl_syntax_items.epl) | 6,758 | 6,857 | 0.519987% | [ZPL](zpl-controls/epl_syntax_items.zpl) · [PNG](../unit/epl_syntax_items.png) · [Pair](../diffs/unit/epl/epl_syntax_items.png) · [Mask](../diffs/unit/epl/epl_syntax_items_diff.png) |
| [09 One SKU in Code 128 and QR](../unit/epl_syntax_codes.epl) | 21,940 | 4,468 | 0.338822% | [ZPL](zpl-controls/epl_syntax_codes.zpl) · [PNG](../unit/epl_syntax_codes.png) · [Pair](../diffs/unit/epl/epl_syntax_codes.png) · [Mask](../diffs/unit/epl/epl_syntax_codes_diff.png) |
| [10 Quantity arithmetic and counter padding](../unit/epl_syntax_numbers.epl) | 7,247 | 7,325 | 0.555476% | [ZPL](zpl-controls/epl_syntax_numbers.zpl) · [PNG](../unit/epl_syntax_numbers.png) · [Pair](../diffs/unit/epl/epl_syntax_numbers.png) · [Mask](../diffs/unit/epl/epl_syntax_numbers_diff.png) |
| [11 Day and minute offsets](../unit/epl_syntax_clock.epl) | 8,847 | 8,346 | 0.632902% | [ZPL](zpl-controls/epl_syntax_clock.zpl) · [PNG](../unit/epl_syntax_clock.png) · [Pair](../diffs/unit/epl/epl_syntax_clock.png) · [Mask](../diffs/unit/epl/epl_syntax_clock_diff.png) |
| [12 Command-like answer lines](../unit/epl_syntax_answers.epl) | No page | 4,702 | 0.356567% | [ZPL](zpl-controls/epl_syntax_answers.zpl) · [PNG](../unit/epl_syntax_answers.png) · [Pair](../diffs/unit/epl/epl_syntax_answers.png) · [Mask](../diffs/unit/epl/epl_syntax_answers_diff.png) |
| [13 Adjacent strings and escaped quotes](../unit/epl_syntax_literals.epl) | 11,172 | 4,297 | 0.325854% | [ZPL](zpl-controls/epl_syntax_literals.zpl) · [PNG](../unit/epl_syntax_literals.png) · [Pair](../diffs/unit/epl/epl_syntax_literals.png) · [Mask](../diffs/unit/epl/epl_syntax_literals_diff.png) |
| [14 Stored artwork at the caller origin](../unit/epl_syntax_recall.epl) | 7,043 | 4,816 | 0.365211% | [ZPL](zpl-controls/epl_syntax_recall.zpl) · [PNG](../unit/epl_syntax_recall.png) · [Pair](../diffs/unit/epl/epl_syntax_recall.png) · [Mask](../diffs/unit/epl/epl_syntax_recall_diff.png) |
| [15 P with two numeric arguments](../unit/epl_syntax_batch.epl) | 6,757 | 6,654 | 0.504592% | [ZPL](zpl-controls/epl_syntax_batch.zpl) · [PNG](../unit/epl_syntax_batch.png) · [Pair](../diffs/unit/epl/epl_syntax_batch.png) · [Mask](../diffs/unit/epl/epl_syntax_batch_diff.png) |
| [15.2 P with two numeric arguments (p. 2)](../unit/epl_syntax_batch.epl) | No page | 6,625 | 0.502393% | [ZPL](zpl-controls/epl_syntax_batch.zpl) · [PNG](labelary/epl_syntax_batch-2.png) · [Mask](epl_syntax_batch-2_diff.png) |

![EPL compared with equivalent ZPL, before and after](epl.png)

The controls use ZPL fonts D and F to approximate fixed-pitch cells.
They account for the ten-dot QR offset at `^FO`. Both Code 128 and QR
decode to the same values in the equivalent ZPL and native EPL.
A `P2,3` batch followed by `P1` produces two logical pages, or seven
physical copies when declared copies are enabled.

## TSPL, CPCL and DPL compared indirectly

| Job | Before (px) | Printer (px) | Printer (%) | Labelary preview (px) | Labelary evidence |
| --- | ---: | ---: | ---: | --- |
| [16 RTC registers and literals](../unit/tspl_syntax_clock.tspl) | 26,058 | 3,649 | 1.719928% | [ZPL](zpl-controls/tspl_syntax_clock.zpl) · [PNG](../unit/tspl_syntax_clock.png) · [Pair](../diffs/unit/tspl/tspl_syntax_clock.png) · [Mask](../diffs/unit/tspl/tspl_syntax_clock_diff.png) |
| [17 Utility clock and insert commands](../unit/cpcl_syntax_clock.cpcl) | 14,722 | 3,058 | 1.469627% | [ZPL](zpl-controls/cpcl_syntax_clock.zpl) · [PNG](../unit/cpcl_syntax_clock.png) · [Pair](../diffs/unit/cpcl/cpcl_syntax_clock.png) · [Mask](../diffs/unit/cpcl/cpcl_syntax_clock_diff.png) |
| [18 Current and adjusted date markers](../unit/dpl_syntax_clock.dpl) | 17,266 | 5,934 | 0.449993% | [ZPL](zpl-controls/dpl_syntax_clock.zpl) · [PNG](../unit/dpl_syntax_clock.png) · [Pair](../diffs/unit/dpl/dpl_syntax_clock.png) · [Mask](../diffs/unit/dpl/dpl_syntax_clock_diff.png) |

![Clock fields with indirect Labelary comparisons](clocks.png)

The controls retain the quoted TSPL register, the CPCL utility time
and the DPL month-end adjustment. The DPL conversion expresses bottom-up
coordinates in dots from the top. The Code 128 symbols in the three
Labelary captures decode to the same values as their native outputs.

## Decoded values

The PNG checks read the original image. A separate pass rendered each
vector PDF using PDFium at 8 dots/mm. ZXing-C++ returned these eight values
from both outputs. A blank scan means no decodable symbol.

| Job | Previous Labelize PNG | Current Labelize PNG and PDF |
| --- | --- | --- |
| 02 One assignment before two recalls | No symbol | `SKU-5842` |
| 05 Clock and serial references | `@Y@m@d-007` | `20240229-007` |
| 09 One SKU in Code 128 and QR | `ID:` | `A21584` and `ID:A21584` |
| 13 Adjacent strings and escaped quotes | `PACK-""24B` | `PACK-24B` |
| 16 RTC registers and literals | No symbol | `LOT-240229` |
| 17 Utility clock and insert commands | `!<TIME` | `16:30:05` |
| 18 Current and adjusted date markers | `<STX>DRSTUEFPQ` | `20240229` |

Two additional series exercise copy-dependent data.

- With `^PQ6,0,2` in a ZPL template, the original build printed only
  `LOT-0099` once. It now prints `LOT-0099`, `LOT-0100` and `LOT-0101`,
  twice each. EPL `C0` with `PA3,2` and `CopyPolicy::Declared` gives the
  same six scans. See [the serial test](../../tests/e2e_syntax_display.rs).
- The Data Matrix payload contains a group separator (GS, byte 1D).
  With `^SF` the original series decoded as `09<GS>9`, `00<GS>0`,
  `00<GS>1`. The corrected series reads `09<GS>9`, `10<GS>0`,
  `10<GS>1`. The separator consumes no digit in the mask.

Labelary produced the same six Code 128 values for the original ZPL.
Its three Data Matrix pages all decoded to `09<GS>9`. The serial
field in the native regression advances on the last two pages. This
is an unresolved difference between the renderers.

## Independent native regression checks

The [native controls](controls/) contain the resolved values, positions
and print boundaries. Build `35c0a48` rendered the [local snapshots](local/)
at 8 dpmm. Each native rendering must still match its snapshot in every
channel and dimension, including page 2 of job 15. Before the change,
16 first pages had 148,932 differing pixels and two jobs failed. Now
all 19 pages match. The standard unit report always uses the Labelary
captures for these examples.

## Field matrix

The [Labelary matrix](check_labelary.py) sends the 840 original ZPL
variants and 140 corresponding literal controls to Labelary. Each set of
four EPL variants uses one of [69 equivalent ZPL jobs](labelary/epl-equivalents.tsv).
All 1,049 requests returned 800 × 440 PNGs at 8 dpmm. The CLI uses the
same black-and-white settings as the native matrix. The references retain
Labelary's antialiasing. Percentages include the complete canvas.
The [1,116 rows](labelary/matrix.csv) include a SHA-256 digest of
the decoded RGBA bytes, the exact count and the count above the threshold.
The table uses the printer default. The CSV also records the optional ZPL
mode and the build before the mode was added (`fb692a2`).

| Language | Variant | Cases | Any-channel exact | Zero above 32 | Median difference | Maximum difference |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| ZPL | `pre` | 140 | 0 | 0 | 0.242756% | 3.526989% |
| ZPL | `post` | 140 | 16 | 16 | 0.147301% | 2.246591% |
| ZPL | `inline` | 140 | 16 | 16 | 0.147301% | 2.246591% |
| ZPL | `reference` | 140 | 0 | 0 | 0.180966% | 2.328125% |
| ZPL | `nested` | 140 | 16 | 16 | 0.147301% | 2.246591% |
| ZPL | `hex` | 140 | 16 | 16 | 0.147301% | 2.246591% |
| EPL | `print` | 69 | 4 | 4 | 0.132386% | 2.190057% |
| EPL | `auto` | 69 | 4 | 4 | 0.132386% | 2.190057% |
| EPL | `crlf` | 69 | 4 | 4 | 0.132386% | 2.190057% |
| EPL | `cr` | 69 | 4 | 4 | 0.132386% | 2.190057% |

Across **all 840** direct ZPL variants, the total above 32 drops from
757,284 at `fb692a2` to 748,000 with the updated font A placement and
510,972 in the optional preview. Compared with `fb692a2`, the preview
improves 311 cases and ties 529. None gets worse. All 276 indirect EPL
comparisons stay unchanged.

Among the 815 ZPL variants rendered by both `35c0a48` and this PR, the total difference
above 32 fell from 1,027,688 to 713,059 pixels in printer mode and
501,012 in the Labelary preview. The old CLI had no output
for the other 25 ZPL or the 276 EPL forms. In Labelary, 280 original ZPL
jobs differ from their literal controls, covering all 140 `pre` and 140
`reference` variants. For the EPL translations, approximate ZPL
font cells preserve each orientation. EPL `2C` and `2D` both request a
check digit. The interpretation line can differ.

The [barcode scans](labelary/matrix-scans.csv) record each symbology
and payload in hex. ZXing-C++ scans the entire grayscale page first,
then retries at 2× nearest-neighbor size if it finds no symbols. Each
comparison below uses the same full-page Labelary image for that row.

| Full-page comparison | Same bytes and format | Only Labelize decoded | Neither decoded |
| --- | ---: | ---: | ---: |
| ZPL printer, 174 direct | 84 | 30 | 60 |
| ZPL preview, same 174 | 84 | 10 | 80 |
| EPL, 132 indirect | 120 | 0 | 12 |

Printer mode matches 204 of 306 scans. No pair of successful scans
disagrees. A failed scan alone cannot tell whether a symbol is missing.
For example, in `013-reference` the small field at the origin interferes
with full-page MaxiCode detection. All three images decode as `TEST 123`
when scanning below that field.

The `Region` columns make this check reproducible for all 174 ZPL rows.
The symbols start at y = 38. Only this diagnostic excludes rows 0–17.
The ink counts measure non-white pixels. All 29 `pre` cases have blank
barcode regions in Labelary and the preview. Printer mode keeps ink in
all 29 regions and 19 decode. In the other 145 cases the two local
regions match pixel for pixel. All pixel metrics in [the main table](labelary/matrix.csv)
still cover the full canvas. For the `^BB` and `^BT` examples, removing
the barcode command left Labelary's pixels unchanged.

The first PDF417 probe used `c2` outside the [EPL parameter range](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf#page=78).
It differed by 44,352 pixels from automatic ZPL sizing, although both
symbols read `ITEM42`. Row 171 sets `c0` and explicitly requests two
columns and five rows on both sides. Its four variants match exactly.

To reproduce, run the following once with `--fetch` to send the synthetic
inputs to Labelary. Omit that flag to reuse the captures offline. The
script checks the exact input next to each image. It fails on a missing
response or mismatched dimensions. Use the CLI from `fb692a2` as
`output/before-labelize`, or omit `--before-cli` to leave the prior counts empty.

```sh
cargo build --release --locked --features cli
python3 testdata/syntax-display/check_labelary.py --fetch --before-cli output/before-labelize
```

To reproduce the optional barcode table, install `zxing-cpp==2.3.0` and
add `--scans output/matrix-scans.csv`. The pixel checks only require Pillow.

### Native controls

[check_matrix.py](check_matrix.py) compares each dynamic rendering to a
nonempty control at 8 dots/mm without antialiasing. The 800 × 440 page must
match exactly. The script verifies the hashes in the capture manifest
offline. It takes a second CLI for independent control rendering.

| Jobs | Fields per variant | Variants | Exact |
| --- | --- | --- | ---: |
| ZPL | 25 font identifiers at four rotations, 29 barcode commands and 11 other fields | Assignment before and after recall, inline assignment, `^FE`, nested forms and `^FH` | 840 / 840 |
| EPL | Nine font identifiers at four rotations and 33 barcode combinations | `P`, `PA` and the CRLF and CR line endings | 276 / 276 |

Use Python 3.11 and Pillow. Run both inputs through the current CLI to
isolate variable expansion. For a historical font comparison, pass
`--control-cli output/baseline` with a CLI built from `35c0a48`. The 48
variants using font A or the K fallback change in that check. Each moves
closer to its independent Labelary response.

```sh
cargo build --release --locked --features cli
python3 testdata/syntax-display/check_matrix.py
```

## Reproduce

Run the focused tests from the repository root.

```sh
cargo test --locked --test e2e_golden syntax_
cargo test --locked --test e2e_golden zpl_field_goldens
cargo test --locked --features vector --test e2e_syntax_display \
  --test unit_epl_forms --test unit_zpl_form_fields --test unit_printer_clocks
```

Use `labelize convert` with `--dpmm 8` and the settings below. Write the
result under `output/`. For a before image use the original binary on the
job in `testdata/unit/`. Use that same binary on the file in `controls/`
for the independent native check. Render the original job with the current binary
for the after image. For the primary reference send the linked ZPL
to the [recorded endpoint](labelary/manifest.json).

| Inputs | CLI canvas settings |
| --- | --- |
| ZPL | `--width 101.625 --height 203.25 --antialias` |
| EPL and DPL | `--width 101.5 --height 203 --no-antialias` |
| TSPL and CPCL | `--no-antialias` with the dimensions supplied by the job |

See the [source ledger](../../docs/TEST_CORPUS.md#forms-and-clock-fields)
for the programming guides. The tests use fixed clocks and single-stream
storage. Mechanical actions, network commands and persistence across jobs
are outside this comparison.

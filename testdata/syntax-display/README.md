# Forms, counters and clock fields

Only the printer instructions change between a job and its literal control.
For each of 18 examples the control spells out the expected values, positions
and page breaks. A build of [35c0a48](https://github.com/GOODBOY008/labelize/commit/35c0a481a58b92b59643492e79acfa6e0c9ca10f)
rendered those controls to make the fixed PNGs in [unit](../unit/). A change
to the parser cannot update them during a test. These are local references
for instruction semantics. They do not measure hardware or Labelary fidelity.

The original build returned 16 first pages with a total of 148,932 differing
pixels and rejected two jobs. All 18 first pages now match their controls
at every pixel. The two-batch example also matches on page 2. Each image
pair crops both versions to the same coordinates. The counts cover the
entire first page before cropping. The last link in each row opens the
full comparison of the fixed control and the current renderer.

## ZPL field assignments and recall

A value can arrive before the layout or be corrected later. One number
can appear in multiple positions, including a barcode. The price label
keeps the caller's character mapping until recall. The freezer template
omits its drive and uses the next available copy after deletion.

![ZPL field assignments and recall before and after](zpl.png)

| Job | Commands | Before (px) | After (px) | Evidence |
| --- | --- | ---: | ---: | --- |
| [01 Prompted and default field numbers](../unit/zpl_syntax_fields.zpl) | `^DF ^FN ^XF ^FS` | 6,397 | 0 | [Control](controls/zpl_syntax_fields.zpl) · [Full PNG](../diffs/unit/zpl/zpl_syntax_fields.png) |
| [02 One assignment before two recalls](../unit/zpl_syntax_recall.zpl) | `^FN ^XF ^BC ^BY` | 20,040 | 0 | [Control](controls/zpl_syntax_recall.zpl) · [Full PNG](../diffs/unit/zpl/zpl_syntax_recall.png) |
| [03 Replaced value without stray ink](../unit/zpl_syntax_replace.zpl) | `^FN ^FD ^XF` | 7,998 | 0 | [Control](controls/zpl_syntax_replace.zpl) · [Full PNG](../diffs/unit/zpl/zpl_syntax_replace.png) |
| [04 Inline placements and substring](../unit/zpl_syntax_inline.zpl) | `^FO ^FT ^FN ^FE` | 5,266 | 0 | [Control](controls/zpl_syntax_inline.zpl) · [Full PNG](../diffs/unit/zpl/zpl_syntax_inline.png) |
| [05 Clock and serial references](../unit/zpl_syntax_clock.zpl) | `^ST ^SO ^FC ^FE ^SN` | 22,817 | 0 | [Control](controls/zpl_syntax_clock.zpl) · [Full PNG](../diffs/unit/zpl/zpl_syntax_clock.png) |
| [06 Charset isolation and recall](../unit/zpl_syntax_charset.zpl) | `^CI ^DF ^FH ^XF` | 267 | 0 | [Control](controls/zpl_syntax_charset.zpl) · [Full PNG](../diffs/unit/zpl/zpl_syntax_charset.png) |
| [07 Default storage and lookup](../unit/zpl_syntax_lookup.zpl) | `^DF ^XF ^ID` | Missing device | 0 | [Control](controls/zpl_syntax_lookup.zpl) · [Full PNG](../diffs/unit/zpl/zpl_syntax_lookup.png) |

## EPL forms, prompted data and print batches

The stored form does not draw until retrieval. Blank answers and values
like `N` and `P1` are data. `P2,3` followed by a second format and `P1`
produces two preview pages. Declared copies produce six pages for the first
batch and one for the second.

![EPL forms, prompted data and print batches before and after](epl.png)

| Job | Commands | Before (px) | After (px) | Evidence |
| --- | --- | ---: | ---: | --- |
| [08 Shelf form and three prompts](../unit/epl_syntax_items.epl) | `FS V00 FR ? P1` | 2,491 | 0 | [Control](controls/epl_syntax_items.epl) · [Full PNG](../diffs/unit/epl/epl_syntax_items.png) |
| [09 One SKU in Code 128 and QR](../unit/epl_syntax_codes.epl) | `V00 A B b PA` | 18,897 | 0 | [Control](controls/epl_syntax_codes.epl) · [Full PNG](../diffs/unit/epl/epl_syntax_codes.png) |
| [10 Quantity arithmetic and counter padding](../unit/epl_syntax_numbers.epl) | `V00 V01 C0 PA` | 1,382 | 0 | [Control](controls/epl_syntax_numbers.epl) · [Full PNG](../diffs/unit/epl/epl_syntax_numbers.png) |
| [11 Day and minute offsets](../unit/epl_syntax_clock.epl) | `TS TT TD TD+1 TT+5` | 3,515 | 0 | [Control](controls/epl_syntax_clock.epl) · [Full PNG](../diffs/unit/epl/epl_syntax_clock.png) |
| [12 Command-like answer lines](../unit/epl_syntax_answers.epl) | `? V00 V01 V02 PA` | No label | 0 | [Control](controls/epl_syntax_answers.epl) · [Full PNG](../diffs/unit/epl/epl_syntax_answers.png) |
| [13 Adjacent strings and escaped quotes](../unit/epl_syntax_literals.epl) | `A b` | 7,432 | 0 | [Control](controls/epl_syntax_literals.epl) · [Full PNG](../diffs/unit/epl/epl_syntax_literals.png) |
| [14 Stored artwork at the caller origin](../unit/epl_syntax_recall.epl) | `FS FE FR R N` | 3,784 | 0 | [Control](controls/epl_syntax_recall.epl) · [Full PNG](../diffs/unit/epl/epl_syntax_recall.png) |
| [15 P with two numeric arguments](../unit/epl_syntax_batch.epl) | `P2,3 N P1` | 322 | 0 | [Control](controls/epl_syntax_batch.epl) · [Full PNG](../diffs/unit/epl/epl_syntax_batch.png) |

## TSPL, CPCL and DPL clock fields

The TSPL job distinguishes a quoted register name from its value. The
CPCL utility clock feeds text and a barcode. The DPL job keeps its packing
date while the adjusted expiry moves from January 31 to February 29.

![TSPL, CPCL and DPL clock fields before and after](clocks.png)

| Job | Commands | Before (px) | After (px) | Evidence |
| --- | --- | ---: | ---: | --- |
| [16 RTC registers and literals](../unit/tspl_syntax_clock.tspl) | `@YEAR @MONTH @DATE @DAY @HOUR @MINUTE` | 23,242 | 0 | [Control](controls/tspl_syntax_clock.tspl) · [Full PNG](../diffs/unit/tspl/tspl_syntax_clock.png) |
| [17 Utility clock and insert commands](../unit/cpcl_syntax_clock.cpcl) | `SET-DATE SET-TIME !<DATE !<TIME` | 12,909 | 0 | [Control](controls/cpcl_syntax_clock.cpcl) · [Full PNG](../diffs/unit/cpcl/cpcl_syntax_clock.png) |
| [18 Current and adjusted date markers](../unit/dpl_syntax_clock.dpl) | `STX A tM STX T STX D` | 12,173 | 0 | [Control](controls/dpl_syntax_clock.dpl) · [Full PNG](../diffs/unit/dpl/dpl_syntax_clock.png) |

## Decoded values

The PNG checks read the original image. A separate pass rendered each
vector PDF using PDFium at 8 dots/mm. ZXing-C++ returned these eight values
from both outputs. A blank scan means no decodable symbol.

| Job | Original PNG | Corrected PNG and PDF |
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

## Labelary comparison

The [capture manifest](labelary/manifest.json) records the endpoint, input
hashes and image hashes for two separate requests per ZPL job. Both use
8 dots/mm and 4.005 × 8.01 inches. The numbers below count pixels whose
grayscale values differ by more than 32 on the full 813 × 1626 canvas.
Both columns compare the original and corrected Labelize builds rendering
the **job**. Only the input sent to Labelary changes between columns.

| Job | Labelary images | Against the job, before → after | Against the literal control, before → after |
| --- | --- | ---: | ---: |
| 01 | [Job](labelary/zpl_syntax_fields.png) · [Control](labelary/zpl_syntax_fields-control.png) | 7,732 → 3,758 | 7,732 → 3,758 |
| 02 | [Job](labelary/zpl_syntax_recall.png) · [Control](labelary/zpl_syntax_recall-control.png) | 6,389 → 23,933 | 21,000 → 2,221 |
| 03 | [Job](labelary/zpl_syntax_replace.png) · [Control](labelary/zpl_syntax_replace-control.png) | 2,751 → 8,758 | 8,741 → 3,004 |
| 04 | [Job](labelary/zpl_syntax_inline.png) · [Control](labelary/zpl_syntax_inline-control.png) | 4,328 → 5,077 | 6,491 → 3,162 |
| 05 | [Job](labelary/zpl_syntax_clock.png) · [Control](labelary/zpl_syntax_clock-control.png) | 4,037 → 23,594 | 23,374 → 2,888 |
| 06 | [Job](labelary/zpl_syntax_charset.png) · [Control](labelary/zpl_syntax_charset-control.png) | 2,740 → 2,644 | 2,740 → 2,644 |
| 07 | [Job](labelary/zpl_syntax_lookup.png) · [Control](labelary/zpl_syntax_lookup-control.png) | No image → 3,198 | No image → 3,198 |

Across the six jobs that produced an image in both builds, the difference
from the Labelary jobs **rose from 27,977 to 67,764 pixels**. Against the
Labelary literal controls it fell from 70,078 to 17,677. Jobs 01, 06 and
07 match their controls in Labelary. The other four differ as follows.

| Job | Labelary result | Behavior tested here |
| --- | --- | --- |
| 02 | An assignment before retrieval appears at the origin. There is no readable barcode. | Both templates use the same `SKU-5842` value. |
| 03 | The field keeps `EAST-21`. A second value appears separately. | The last explicit assignment replaces the first with `WEST-09`. |
| 04 | One position shows `BAY-126`. The substring gives `6`. | Both positions print. The backward substring returns `126` as in [Zebra’s third `^FE` example](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-fe.html). |
| 05 | The barcode contains the date indicators as literal text, `@Y@m@d-007`. | The date and serial number resolve before concatenation. The barcode contains `20240229-007`. |

Assignment precedence and the order of clock expansion are Labelize
policies. The captures document renderer differences. No physical printer
was used to settle the four cases.

## Field matrix

[check_matrix.py](check_matrix.py) compares each dynamic rendering to a
nonempty control at 8 dots/mm without antialiasing. The 800 × 440 page must
match exactly. The script verifies the hashes in the capture manifest
offline. It takes a second CLI for independent control rendering.

| Jobs | Fields per variant | Variants | Exact |
| --- | --- | --- | ---: |
| ZPL | 25 font identifiers at four rotations, 29 barcode commands and 11 other fields | Assignment before and after recall, inline assignment, `^FE`, nested forms and `^FH` | 840 / 840 |
| EPL | Nine font identifiers at four rotations and 33 barcode combinations | `P`, `PA` and the CRLF and CR line endings | 276 / 276 |

With Python 3.11 and Pillow installed, use the CLI from `35c0a48` as
`output/baseline` to reproduce the comparison. Omit `--control-cli` to
run both inputs through the current CLI.

```sh
cargo build --release --locked --features cli
python3 testdata/syntax-display/check_matrix.py --control-cli output/baseline
```

## Reproduce

Run the focused tests from the repository root.

```sh
cargo test --locked --test e2e_golden syntax_
cargo test --locked --features vector --test e2e_syntax_display \
  --test unit_epl_forms --test unit_zpl_form_fields --test unit_printer_clocks
```

Use `labelize convert` with `--dpmm 8` and the settings below. Write the
result under `output/`. For a before image use the original binary on the
job in `testdata/unit/`. Use that same binary on the file in `controls/`
for the expected image. Render the original job with the current binary
for the after image.

| Inputs | CLI canvas settings |
| --- | --- |
| ZPL | `--width 101.625 --height 203.25 --antialias` |
| EPL and DPL | `--width 101.5 --height 203 --no-antialias` |
| TSPL and CPCL | `--no-antialias` with the dimensions supplied by the job |

See the [source ledger](../../docs/TEST_CORPUS.md#forms-and-clock-fields)
for the programming guides. The tests use fixed clocks and single-stream
storage. Mechanical actions, network commands and persistence across jobs
are outside this comparison.

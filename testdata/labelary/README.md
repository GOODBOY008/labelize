# Labelary reference audit

[Open all page comparisons](comparisons/README.md) · [See the 19 new pages before and after](../syntax-display/) · [Review the native regression tests](../diffs/)

## What a zero means

The main table includes the 341 cases in the four golden reports,
six field-parameter probes and the second page of the EPL batch.
Every row compares Labelize with a Labelary capture. Of the 119 pages
with a zero at the usual threshold, 111 match in every RGBA channel.
The other eight have small differences. A pixel counts once if any
channel differs by more than 32. No image is shifted or resized.

| Input | Method | Pages | Identical | Only deltas of 1 to 32 | Above 32 |
| --- | --- | ---: | ---: | ---: | ---: |
| ZPL | Original bytes | 257 | 67 | 8 | 182 |
| EPL | Indirect | 21 | 7 | 0 | 14 |
| TSPL | Indirect | 29 | 14 | 0 | 15 |
| CPCL | Indirect | 24 | 13 | 0 | 11 |
| DPL | Indirect | 17 | 10 | 0 | 7 |
| Total | | 348 | 111 | 8 | 229 |

The [additional controls](comparisons/README.md#additional-controls-19)
stay outside those totals. They cover seven literal ZPL expansions,
the named-font fallback, a MaxiCode crop and both pages in five languages.
Those ten page-order comparisons share two captures.

## Original ZPL

The two forward reports use **the original ZPL** at 8 dpmm and
[4.005 × 8.01 inches](https://api.labelary.com/v1/printers/8dpmm/labels/4.005x8.01/0/).
[forward.tsv](forward.tsv) pins the bytes of each request and its same-stem
PNG. The [offline test](../../tests/e2e_labelary.rs) covers all 175 unit
cases and 55 carrier labels. A missing ZPL response fails bootstrapping.
`LABELIZE_UPDATE_GOLDEN` cannot overwrite any ZPL capture with local output.

On 2026-12-29 we sent the 230 forward jobs, the 17 [international samples](../labelary_i18n/),
4 [reverse jobs](../reverse/) and 6 [field probes](../field-parameters/)
to Labelary. The latter three groups retain their own request sizes.
252 of these 257 references matched the fresh responses in every decoded
RGBA channel. We repeated the other five requests. Both responses for each
job had identical pixels. The reports now use these updated captures.

Comparing **Labelize output to the 257 Labelary captures** gives 67 exact
matches. Eight more have only small color differences (every channel
delta at most 32). The remaining 182 have pixels above that threshold.
These counts measure renderer differences. The 252 matches above measure
the stability of the stored reference images.

| Original job | Previous PNG vs fresh response, any change | Previous PNG vs fresh response, channel delta > 32 | Current Labelize vs fresh response, channel delta > 32 |
| --- | ---: | ---: | ---: |
| [ean8_upca](../unit/ean8_upca.zpl) | 246 | 246 | [2,542](../diffs/unit/zpl/ean8_upca_diff.png) |
| [qr_code_ft_manual](../unit/qr_code_ft_manual.zpl) | 3,832 | 3,832 | [0](../diffs/unit/zpl/qr_code_ft_manual_diff.png) |
| [text_fallback_default](../unit/text_fallback_default.zpl) | 77 | 70 | [25,261](../diffs/unit/zpl/text_fallback_default_diff.png) |
| [zpl_named_font](../unit/zpl_named_font.zpl) | 16,214 | 15,151 | [15,596](../diffs/unit/zpl/zpl_named_font_diff.png) |
| [dhl_home_delivery](../labels/dhl_home_delivery.zpl) | 2,131 | 1,435 | [23,060](../diffs/labels/zpl/dhl_home_delivery_diff.png) |

The former [named-font control](../unit/zpl_named_font.reference.txt)
specifies `^A0` for an unavailable font. The [corresponding capture](zpl_named_font-fallback.png)
still has its own 0.5% check. The primary job uses `^A@` verbatim.
The two request results measure different behaviors.

## Other printer languages

Labelary receives only ZPL. The [19-page report](../syntax-display/)
includes 12 indirect pages from 11 jobs. The [indirect manifest](indirect.tsv)
covers the remaining 79 cases. It records each original file, equivalent
ZPL, API endpoint, PNG, SHA-256 hashes and the choices made in translation.
Four TSPL reverse cases use the ZPL encoding of the same source artwork.
The 75 other cases use [hand-written equivalents](indirect/).

The equivalents use field values, barcode data, geometry and bitmap bytes
from the input. They never embed a Labelize rendering. The comparison
checks visible output. The native tests still cover parsing, stored state,
byte counts, independent dot masks and exact round trips.

- Both EPL carrier samples use the upright buffer in the existing reports.
  In [DPD UK](comparisons/labels-epl-dpduk.png), the Code 128 area matches
  pixel for pixel. The two sort codes use ZPL font 0 at the EPL character
  advances. The [printer width case](indirect/epl_layout_width.zpl) uses
  centered placement, equivalent to `--epl-origin centered`.
- The TSPL [QR grid](indirect/tspl_layout_qr_grid.zpl) requests four
  rotations. The Labelary response displays upright symbols. Matching
  decoded values alone would miss the orientation difference.
- The two TSPL graphics jobs request four rows by four columns for PDF417.
  Security level 3 requires 16 parity codewords. The equivalents allow
  six rows at the same overall height to leave room for the data.
- DPL manual labels retain their native pixel dimensions at the 12 dpmm
  endpoint. Other samples use 8 dpmm. Fonts, hatches, clipping and barcode
  encodings can differ between printer languages.

The [syntax report](../syntax-display/) labels comparisons to hand-written
ZPL as **indirect**. Its 7 literal ZPL controls and 12 indirect pages are
additional Labelary requests. The [two page-order images](../page-order/)
use indices 0 and 1 of the same two-label job. The [MaxiCode crop](../maxicode/)
uses 12 dpmm and the rectangle specified in the [rendering notes](../../docs/RENDERING_NOTES.md).
Including the `^A0` control and 75 additional captures gives 355 distinct
response checks. Reusing the four reverse and two page-order references
accounts for all 367 comparisons. We repeated all 355 requests on
2026-12-29 and verified the decoded pixels against the committed captures.

## Reproduce

Install Pillow and run `python3 testdata/labelary/audit.py` to read the
images offline and verify the forward and indirect hashes. Use `--live` for a new
pixel comparison with the [public API](https://labelary.com/service.html).
Paths are relative to `testdata/`. Without a path, the command sends the
whole listed corpus. Only use sanitized data. The script requests PNG
responses with the original bytes and checks every pixel, without aligning,
padding or resizing. PNG compression and metadata can vary.

```sh
python3 testdata/labelary/audit.py --live unit/zpl_syntax_recall.zpl
python3 testdata/labelary/audit.py --live syntax-display/zpl-controls/epl_syntax_batch.zpl
python3 testdata/labelary/audit.py --live labelary/indirect/dpduk.zpl
```

After reviewing a new or changed forward capture, use `--live --record`
with its path. This updates the two hashes together only if the local
PNG matches the service response. The script never writes a reference PNG.

To recompute the counts offline, regenerate the golden pairs first. The
comparison script reads their right panels and uses the CLI for pages
outside the reports. Results go to `output/labelary/comparisons.csv`.
Pass `--images` to save individual Labelize pages and masks. Pass
`--snapshot` to refresh the tracked [comparison table](comparisons/)
and extra three-panel PNGs.

```sh
cargo test --locked --test e2e_diff_report
cargo build --locked --features cli
python3 testdata/labelary/compare.py target/debug/labelize --images
```

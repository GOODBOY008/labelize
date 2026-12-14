# Labelary international text goldens

These are the 17 viewer examples from [Labelary's international text FAQ](https://labelary.com/faq.html#i18n),
captured on 2026-12-13. The ZPL and PNGs are external reference material.
[Comparison results](../diffs/labelary_i18n/README.md) use the default
grayscale PNG preview. Open a comparison below to see Labelary on the left
and Labelize on the right.

| ZPL | Font | Viewer size (inches) | Comparison |
| --- | --- | --- | --- |
| [German](german.zpl) | 0 | 4 × 2 | [PNG](../diffs/labelary_i18n/zpl/german.png) |
| [French](french.zpl) | 0 | 5 × 2 | [PNG](../diffs/labelary_i18n/zpl/french.png) |
| [Italian](italian.zpl) | 0 | 6 × 2 | [PNG](../diffs/labelary_i18n/zpl/italian.png) |
| [Spanish](spanish.zpl) | 0 | 4 × 2 | [PNG](../diffs/labelary_i18n/zpl/spanish.png) |
| [Portuguese](portuguese.zpl) | 0 | 5 × 2 | [PNG](../diffs/labelary_i18n/zpl/portuguese.png) |
| [Swedish](swedish.zpl) | 0 | 5 × 2 | [PNG](../diffs/labelary_i18n/zpl/swedish.png) |
| [Danish](danish.zpl) | 0 | 5 × 2 | [PNG](../diffs/labelary_i18n/zpl/danish.png) |
| [Polish](polish.zpl) | 0 | 6 × 2 | [PNG](../diffs/labelary_i18n/zpl/polish.png) |
| [Hebrew](hebrew.zpl) | 0 | 3 × 2 | [PNG](../diffs/labelary_i18n/zpl/hebrew.png) |
| [Turkish](turkish.zpl) | 0 | 3 × 1 | [PNG](../diffs/labelary_i18n/zpl/turkish.png) |
| [Cyrillic](cyrillic.zpl) | N | 4 × 2 | [PNG](../diffs/labelary_i18n/zpl/cyrillic.png) |
| [Greek](greek.zpl) | N | 7 × 2 | [PNG](../diffs/labelary_i18n/zpl/greek.png) |
| [Vietnamese](vietnamese.zpl) | N | 6 × 2 | [PNG](../diffs/labelary_i18n/zpl/vietnamese.png) |
| [Chinese](chinese.zpl) | J | 4 × 2 | [PNG](../diffs/labelary_i18n/zpl/chinese.png) |
| [Japanese](japanese.zpl) | J | 4 × 2 | [PNG](../diffs/labelary_i18n/zpl/japanese.png) |
| [Korean](korean.zpl) | J | 3 × 2 | [PNG](../diffs/labelary_i18n/zpl/korean.png) |
| [Arabic](arabic.zpl) | L | 4 × 2 | [PNG](../diffs/labelary_i18n/zpl/arabic.png) |

## Run offline

```sh
cargo test --locked --test e2e_golden golden_labelary_i18n
cargo test --locked --test e2e_diff_report diff_report_labelary_i18n -- --nocapture
```

Both targets render the same raw job bytes. The nine Latin-script samples
use the built-in font 0. The seven N/J/L jobs select their registered
families in Printer mode. J uses the JP default with no region override.
The Hebrew sample retains its original `^CF0` and `^PA,1`. Its font 0
substitute lacks Hebrew, so this case explicitly uses Unicode mode with
a strict Noto Sans Hebrew ExtraCondensed Bold fallback. This test setup
does not add Hebrew to the built-in fonts.

The [four subset fonts](fonts/README.md) are for these tests only.
Ordinary runs need no external font pack or internet access. Each test
checks source and reference hashes, page dimensions, the percentage of
pixels differing by more than 32 levels and the [ink overlap](../../docs/DIFF_THRESHOLDS.md#labelary-faq-international-text).
The `<name>_diff.png` masks in `../diffs/labelary_i18n/zpl/` mark differing
pixels in red. The Hebrew fallback currently renders about 11 dots lower
than the reference. Its low ink overlap is a known limitation.

## Capture provenance

[cases.json](cases.json) records the capture endpoint, density, index,
viewer dimensions, SHA-256 digests and acceptance limits. Each ZPL file
is the URL-decoded UTF-8 `zpl` value of the corresponding FAQ viewer link.
Keep LF line breaks, combining marks and punctuation intact. There is no
trailing newline. Every reference is the original API PNG for index 0 and
8 dpmm, without cropping, padding or re-encoding. These captures have
203 pixels per inch. For instance, the Chinese 4 × 2 inch page is 812 × 406.

To refresh a reference intentionally, check the corresponding viewer link
and save its decoded job bytes. Request the page at that link's dimensions.
For example, from the repository root this writes a candidate to `output/`.

```sh
mkdir -p output
curl --fail --silent --show-error \
  --data-binary @testdata/labelary_i18n/chinese.zpl \
  https://api.labelary.com/v1/printers/8dpmm/labels/4x2/0/ \
  -o output/labelary-chinese.png
```

Check the candidate visually and verify its dimensions. Review the ZPL
and PNG hashes together before updating the manifest. Rebuild the test
faces if the covered characters change. Keep all references independent
of Labelize and review the regenerated comparisons before committing.

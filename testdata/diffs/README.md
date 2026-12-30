# Rendering comparisons

For a single reference provider, open the [Labelary comparisons](../labelary/comparisons/).
They cover every case below and identify indirect comparisons to equivalent ZPL.
The [vector comparisons](../labelary/vector/) also cover all scene PNGs and PDFium renders.
The four regression reports retain their own native references and limits.
For the optional ZPL preview, see [numbered fields in both modes](../syntax-display/fields/).
The unit report continues to use the printer default.

Start with a suite, then select a printer language. Each row links to the
source, expected PNG, side-by-side comparison and pixel mask.

| Report | Languages | What the tests check |
| --- | --- | --- |
| [Carrier labels](labels/README.md) | [ZPL](labels/README.md#zpl) · [EPL](labels/README.md#epl) | Complete jobs at the default label size |
| [Unit fixtures](unit/README.md) | [ZPL](unit/README.md#zpl) · [EPL](unit/README.md#epl) · [TSPL](unit/README.md#tspl) · [CPCL](unit/README.md#cpcl) · [DPL](unit/README.md#dpl) | Individual printer commands, barcodes, graphics and manual examples |
| [International text](labelary_i18n/README.md) | ZPL | Labelary FAQ captures at their original sizes, with page difference and ink overlap limits |
| [Reverse encoding](reverse/README.md) | [ZPL](reverse/README.md#zpl) · [TSPL](reverse/README.md#tspl) | Generated printer bytes and pixel-identical round trips |

**Pair** shows the reference on the left and Labelize on the right. **Mask**
marks differences in red. Matching pixels are transparent. A red mark is
a review aid and never appears in the rendered label.

**PASS** and **FAIL** use the same limits as the named golden tests.
**REPORT ONLY** identifies a comparison without a golden limit. Check
[reference provenance](../../docs/TEST_CORPUS.md) and
[comparison rules](../../docs/DIFF_THRESHOLDS.md) before interpreting a percentage.

## Review locally

Run both commands from the repository root.

```sh
cargo test --locked --test e2e_diff_report -- --nocapture
cargo test --locked --test e2e_golden
```

Open `output/diffs/labels.html`, `unit.html`, `labelary_i18n.html` or
`reverse.html` in a browser. Filter by language or result, use the arrow
keys to switch fixtures, then zoom in and toggle the mask over the render.
The viewer loads the PNGs from this checkout and works offline.

To refresh one suite, run `cargo test --locked --test e2e_diff_report diff_report_unit`
with the appropriate suite name. Follow the [testing guide](../../docs/TESTING.md)
when adding or updating fixtures.

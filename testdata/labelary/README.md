# Labelary reference audit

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

The [syntax report](../syntax-display/) labels comparisons to hand-written
ZPL as **indirect**. Its 7 literal ZPL controls and 12 indirect pages are
additional Labelary requests. The [two page-order images](../page-order/)
use indices 0 and 1 of the same two-label job. The [MaxiCode crop](../maxicode/)
uses 12 dpmm and the rectangle specified in the [rendering notes](../../docs/RENDERING_NOTES.md).
Including the `^A0` control, this gives 280 response checks.

## Reproduce

Install Pillow and run `python3 testdata/labelary/audit.py` to read the
images offline and verify the forward hashes. Use `--live` for a new
pixel comparison with the [public API](https://labelary.com/service.html).
Paths are relative to `testdata/`. Without a path, the command sends the
whole listed corpus. Only use sanitized data. The script requests PNG
responses with the original bytes and checks every pixel, without aligning,
padding or resizing. PNG compression and metadata can vary.

```sh
python3 testdata/labelary/audit.py --live unit/zpl_syntax_recall.zpl
python3 testdata/labelary/audit.py --live syntax-display/zpl-controls/epl_syntax_batch.zpl
```

After reviewing a new or changed forward capture, use `--live --record`
with its path. This updates the two hashes together only if the local
PNG matches the service response. The script never writes a reference PNG.

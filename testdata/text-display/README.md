# Text and font display comparisons

These six examples use the same commands, dimensions and rendering
options on both sides. The left column uses [9a8eaab](https://github.com/GOODBOY008/labelize/commit/9a8eaab0d8af297701e3e89584c4bd05d6b53c2f).
The right column uses the corrected renderer. Each crop
starts at x = 0 and covers 800 source dots with no resampling. Open
the image at its natural size to examine the individual pixels.

![Before and after on six retail fields](before-after.png)

| Input | Visible change |
| --- | --- |
| [`text_box_direction.zpl`](../unit/text_box_direction.zpl) | The box sets the writing direction. Both columns retain all three lines. |
| [`text_proportional_cells.zpl`](../unit/text_proportional_cells.zpl) | Letters, digits and spaces use different advances. The lower line retains its baseline. |
| [`epl_text_cells.epl`](../unit/epl_text_cells.epl) | The member discount is white on a black background with a narrow margin. |
| [`tspl_text_blocks.tspl`](../unit/tspl_text_blocks.tspl) | The TrueType size is in points. The paragraph below uses the requested line breaks. |
| [`cpcl_text_cells.cpcl`](../unit/cpcl_text_cells.cpcl) | The second line uses the requested 2× magnification without doubling it again. |
| [`dpl_text_cells.dpl`](../unit/dpl_text_cells.dpl) | The resident cell includes the intercharacter gap. The left anchor stays fixed. |

## Independent ZPL comparisons

The [capture manifest](../unit/zpl-text-provenance.json) identifies
the source jobs and independent Labelary images. Each page is 813 × 1626
dots at 8 dots/mm with antialiasing. A pixel differs when its gray value
differs by more than 32. Ink means gray below 128. Ink IoU is the number
of shared ink pixels divided by the number marked by either image.

| Job | Before | After | Limit | Ink IoU before → after | Reference vs. output |
| --- | ---: | ---: | ---: | ---: | --- |
| [`text_box_direction.zpl`](../unit/text_box_direction.zpl) | 6.926% | 2.873% | 3.00% | 7.8% → 76.0% | [Compare](../diffs/unit/zpl/text_box_direction.png) |
| [`text_reverse_breaks.zpl`](../unit/text_reverse_breaks.zpl) | 4.304% | 1.183% | 1.25% | 1.9% → 74.6% | [Compare](../diffs/unit/zpl/text_reverse_breaks.png) |
| [`text_indented_wrap.zpl`](../unit/text_indented_wrap.zpl) | 5.865% | 2.288% | 2.40% | 31.6% → 78.1% | [Compare](../diffs/unit/zpl/text_indented_wrap.png) |
| [`text_proportional_cells.zpl`](../unit/text_proportional_cells.zpl) | 3.667% | 1.506% | 1.60% | 16.7% → 71.2% | [Compare](../diffs/unit/zpl/text_proportional_cells.png) |
| [`text_default_axes.zpl`](../unit/text_default_axes.zpl) | 5.042% | 1.758% | 1.85% | 32.4% → 81.4% | [Compare](../diffs/unit/zpl/text_default_axes.png) |
| [`text_named_ocr.zpl`](../unit/text_named_ocr.zpl) | 4.497% | 2.685% | 2.80% | 27.9% → 61.7% | [Compare](../diffs/unit/zpl/text_named_ocr.png) |
| [`text_rotation_blocks.zpl`](../unit/text_rotation_blocks.zpl) | 2.719% | 0.845% | 0.90% | 40.3% → 87.3% | [Compare](../diffs/unit/zpl/text_rotation_blocks.png) |
| [`text_bitmap_pivots.zpl`](../unit/text_bitmap_pivots.zpl) | 2.466% | 1.119% | 1.20% | 21.5% → 66.4% | [Compare](../diffs/unit/zpl/text_bitmap_pivots.png) |
| [`text_box_pitch.zpl`](../unit/text_box_pitch.zpl) | 7.151% | 2.847% | 3.00% | 14.7% → 67.5% | [Compare](../diffs/unit/zpl/text_box_pitch.png) |
| [`text_controls.zpl`](../unit/text_controls.zpl) | 3.450% | 1.521% | 1.60% | 32.0% → 69.9% | [Compare](../diffs/unit/zpl/text_controls.png) |
| [`text_legacy_bytes.zpl`](../unit/text_legacy_bytes.zpl) | 2.286% | 2.060% | 2.15% | 72.1% → 76.8% | [Compare](../diffs/unit/zpl/text_legacy_bytes.png) |
| [`text_auto_script.zpl`](../unit/text_auto_script.zpl) | 2.083% | 1.279% | 1.35% | 6.8% → 24.4% | [Compare](../diffs/unit/zpl/text_auto_script.png) |

Across these twelve pages, differing pixels fell from **4.205% to
1.830%**. Pooled ink IoU rose from **26.26% to 72.25%**. Every old
render exceeded its new limit. The RTL sample still has substantial
glyph differences despite the improved origin.

## Other languages and existing jobs

The [ten additional cases](../../docs/TEST_CORPUS.md#text-and-font-fixtures)
use local monochrome snapshots. [Layout assertions](../../tests/unit_text_cell_geometry.rs)
check cell sizes, pivots, reading direction and bounds. The previous
parser rejected both [CPCL font groups](../unit/cpcl_text_groups.cpcl)
and [scale-to-fit](../unit/cpcl_text_fit.cpcl). Both now produce a page.
Three historical CPCL, DPL and TSPL layout snapshots have also been
refreshed. No external image or existing limit was changed.

Across 241 existing comparisons, 27 differences decreased and 10
increased. The 204 unchanged percentages include the three refreshed
snapshots. The largest increases concern fixed-pitch text on EPL shipping
labels. Check the right margin and QR quiet zone on each target device.
For example, the [Studio EPL sample](../templates/README.md) needs a
different QR position at 12 dots/mm. This is a change to the scan test
layout only. The renderer preserves the coordinates in a printer job.
Physical output and device fonts were not verified.

To reproduce either side, build the corresponding revision with
`cargo build --locked --release --features cli,vector` and render the
same current inputs. The [fixture guide](../../docs/TEST_CORPUS.md)
lists canvas sizes. For local snapshots add `--no-antialias`. For example,

```sh
labelize convert testdata/unit/text_box_direction.zpl \
  --width 101.625 --height 203.25 --dpmm 8 -o box.png
labelize convert testdata/unit/epl_text_cells.epl \
  --width 101.5 --height 203 --dpmm 8 --no-antialias -o cells.png
```

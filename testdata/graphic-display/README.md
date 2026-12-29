# Graphics and image comparisons

Each pair uses identical source bytes, paper size and 8 dots/mm.
The left column shows [151cbbc](https://github.com/GOODBOY008/labelize/commit/151cbbc6d5e0231e70782223b010297a6754602d).
The right column shows the corrected output. The examples below crop the
same region on both sides and enlarge small fields by integer factors.
Open the sheet at full size to see the individual dots.

![Before and after for seven graphics jobs in five printer languages](before-after.png)

## What the measurements mean

All 22 new jobs pass their limits. On the 13 jobs that previously rendered,
the total number of differing pixels falls from 229,499 to 52. The other
nine jobs failed to parse. They have no before image or score. The tables
link to full-page reference/output pairs and the original sources.

The eight ZPL jobs use [Labelary captures](../unit/zpl-graphic-provenance.json)
on an 813 × 1626 canvas with antialiasing. Three binary cases require
every channel to match. The remaining five count differences greater
than 32 gray levels. `graphic_curves` allows 0.01% and measures
0.003934%. All other new limits are zero. Ink IoU divides the intersection
of pixels darker than 128 by their union.

The other 14 jobs use [independent dot masks](../unit/generate_graphic_references.py)
at the indicated paper sizes. All compare every pixel without antialiasing.
These tests pin the documented layout and the stated preview conventions.
The [reference ledger](../../docs/TEST_CORPUS.md#graphics-and-image-fixtures)
describes the sources and the limits of comparisons without a printer.

## ZPL

| Source | Before (px) | After (px) | Ink IoU before → after | Full comparison |
| --- | ---: | ---: | ---: | --- |
| [`graphic_flags.zpl`](../unit/graphic_flags.zpl) | 18,409 | 0 | 93.09% → 99.93% | [813 × 1626](../diffs/unit/zpl/graphic_flags.png) |
| [`graphic_reverse.zpl`](../unit/graphic_reverse.zpl) | 71,040 | 0 | 69.16% → 100.00% | [813 × 1626](../diffs/unit/zpl/graphic_reverse.png) |
| [`graphic_white_mask.zpl`](../unit/graphic_white_mask.zpl) | 24,444 | 0 | 86.92% → 99.98% | [813 × 1626](../diffs/unit/zpl/graphic_white_mask.png) |
| [`graphic_recall_reverse.zpl`](../unit/graphic_recall_reverse.zpl) | 57,584 | 0 | 75.09% → 100.00% | [813 × 1626](../diffs/unit/zpl/graphic_recall_reverse.png) |
| [`graphic_anchors.zpl`](../unit/graphic_anchors.zpl) | 28,164 | 0 | 88.57% → 99.88% | [813 × 1626](../diffs/unit/zpl/graphic_anchors.png) |
| [`graphic_base64.zpl`](../unit/graphic_base64.zpl) | Error | 0 | — → 100.00% | [813 × 1626](../diffs/unit/zpl/graphic_base64.png) |
| [`graphic_curves.zpl`](../unit/graphic_curves.zpl) | 7,515 | 52 | 94.53% → 99.05% | [813 × 1626](../diffs/unit/zpl/graphic_curves.png) |
| [`graphic_rounding.zpl`](../unit/graphic_rounding.zpl) | 2,849 | 0 | 98.75% → 99.85% | [813 × 1626](../diffs/unit/zpl/graphic_rounding.png) |

- White strokes and diagonal flags accept lowercase and surrounding spaces. (`graphic_flags`)
- A trailing reverse flag changes an open field. The hollow center stays clear. (`graphic_reverse`)
- White strokes leave an inversion mask empty and erase ink in an ordinary field. (`graphic_white_mask`)
- Recalled images honor later inversion in the same field. Inline data uses its own current state. (`graphic_recall_reverse`)
- Shapes and scaled logos keep their anchors across origin and typeset fields. (`graphic_anchors`)
- Hex, Base64 and compressed Base64 produce the same printed artwork. (`graphic_base64`)
- Odd and even diameters share the same inward stroke geometry. Thin edges retain a small gray residual. (`graphic_curves`)
- Rounding levels 1 through 8 apply independently to both edges of the stroke. (`graphic_rounding`)

## EPL

| Source | Before (px) | After (px) | Ink IoU before → after | Full comparison |
| --- | ---: | ---: | ---: | --- |
| [`epl_graphic_files.epl`](../unit/epl_graphic_files.epl) | 1,773 | 0 | 15.29% → 100.00% | [812 × 1624](../diffs/unit/epl/epl_graphic_files.png) |
| [`epl_graphic_axes.epl`](../unit/epl_graphic_axes.epl) | 288 | 0 | 91.26% → 100.00% | [812 × 1624](../diffs/unit/epl/epl_graphic_axes.png) |

- Counted PCX files survive a reset and clip at either edge without shifting. (`epl_graphic_files`)
- Axis-aligned strokes include both endpoints. A point paints a thickness-sized square. (`epl_graphic_axes`)

## TSPL

| Source | Before (px) | After (px) | Ink IoU before → after | Full comparison |
| --- | ---: | ---: | ---: | --- |
| [`tspl_graphic_modes.tspl`](../unit/tspl_graphic_modes.tspl) | 256 | 0 | 90.91% → 100.00% | [152 × 64](../diffs/unit/tspl/tspl_graphic_modes.png) |
| [`tspl_graphic_mirror.tspl`](../unit/tspl_graphic_mirror.tspl) | 5,561 | 0 | 3.67% → 100.00% | [160 × 96](../diffs/unit/tspl/tspl_graphic_mirror.png) |
| [`tspl_graphic_files.tspl`](../unit/tspl_graphic_files.tspl) | Error | 0 | — → 100.00% | [194 × 76](../diffs/unit/tspl/tspl_graphic_files.png) |

- Mode 0 clears paper dots. Modes 1 and 2 add or toggle only ink. (`tspl_graphic_modes`)
- Mirroring follows composition. Reversed box and diagonal endpoints retain the intended extent. (`tspl_graphic_mirror`)
- BMP, transparent PNG and PCX files draw from the same job without leaking row padding. (`tspl_graphic_files`)

## CPCL

| Source | Before (px) | After (px) | Ink IoU before → after | Full comparison |
| --- | ---: | ---: | ---: | --- |
| [`cpcl_graphic_axes.cpcl`](../unit/cpcl_graphic_axes.cpcl) | 3,024 | 0 | 59.81% → 100.00% | [240 × 128](../diffs/unit/cpcl/cpcl_graphic_axes.png) |
| [`cpcl_graphic_layout.cpcl`](../unit/cpcl_graphic_layout.cpcl) | Error | 0 | — → 100.00% | [240 × 128](../diffs/unit/cpcl/cpcl_graphic_layout.png) |
| [`cpcl_graphic_patterns.cpcl`](../unit/cpcl_graphic_patterns.cpcl) | Error | 0 | — → 100.00% | [240 × 128](../diffs/unit/cpcl/cpcl_graphic_patterns.png) |
| [`cpcl_graphic_vertical.cpcl`](../unit/cpcl_graphic_vertical.cpcl) | Error | 0 | — → 100.00% | [240 × 128](../diffs/unit/cpcl/cpcl_graphic_vertical.png) |
| [`cpcl_graphic_pcx.cpcl`](../unit/cpcl_graphic_pcx.cpcl) | Error | 0 | — → 100.00% | [240 × 128](../diffs/unit/cpcl/cpcl_graphic_pcx.png) |

- Horizontal and vertical lines justify along their own axes. XOR and inverse aliases clear equal spans. (`cpcl_graphic_axes`)
- Boxes use an inclusive X and exclusive Y end. Inverse lines ignore the active pattern. (`cpcl_graphic_layout`)
- Five tiles check pattern phase and the one-dot vertical adjustment. (`cpcl_graphic_patterns`)
- Hex and binary forms agree. Vertical fields read upward and preserve control bytes. (`cpcl_graphic_vertical`)
- PCX rotation excludes padding. Horizontal and vertical magnifications can differ. (`cpcl_graphic_pcx`)

## DPL

| Source | Before (px) | After (px) | Ink IoU before → after | Full comparison |
| --- | ---: | ---: | ---: | --- |
| [`dpl_graphic_xor.dpl`](../unit/dpl_graphic_xor.dpl) | 8,592 | 0 | 60.04% → 100.00% | [812 × 1624](../diffs/unit/dpl/dpl_graphic_xor.png) |
| [`dpl_graphic_paths.dpl`](../unit/dpl_graphic_paths.dpl) | Error | 0 | — → 100.00% | [812 × 1624](../diffs/unit/dpl/dpl_graphic_paths.png) |
| [`dpl_graphic_circles.dpl`](../unit/dpl_graphic_circles.dpl) | Error | 0 | — → 100.00% | [812 × 1624](../diffs/unit/dpl/dpl_graphic_circles.png) |
| [`dpl_graphic_files.dpl`](../unit/dpl_graphic_files.dpl) | Error | 0 | — → 100.00% | [812 × 1624](../diffs/unit/dpl/dpl_graphic_files.png) |

- Asymmetric borders toggle each corner once. Later transparent ink survives. (`dpl_graphic_xor`)
- Row and column offsets apply to every vertex, including the closing edge of a concave polygon. (`dpl_graphic_paths`)
- Circle records use the center and radius. A clipped circle keeps its original center. (`dpl_graphic_circles`)
- PCX and BMP recalls use independent magnifications and the lower-left origin. (`dpl_graphic_files`)

## Vector PNG previews

At 1× with antialiasing, use the field edge for a thick diagonal.
Adding an inclusive row here stretched the slope. Printer-dot output
retains its inclusive last row. The clipping report uses the same rule.
Running the same eight ZPL sources with `--mode vector --scale 1`
reduces the differing-pixel count on the seven renderable jobs from
232,026 to 44, all on `graphic_curves`. The Base64 job now matches
exactly. These are separate measurements of the same inputs.

## Monochrome edge cases

- Drawing the same diagonal normally and in reverse clears every ink
  dot in ZPL and CPCL. The dot tests include both slopes and a shallow
  stroke. Paper-edge diagnostics follow the same endpoint rule.
- A five-by-three PCX image with both palette entries white stays blank.
  Giving both entries a dark value prints all 15 dots, without row padding.
  These checks run through all five parsers and both PNG modes.

## Extra combinations

A separate sweep covered 24 combinations of flags, defaults, sizes,
compression and offsets. Eighteen have no differences above 32 gray
levels. Four retain edge differences on very thin or inverted shapes.
In the other two, Labelary renders the backslash direction of `^GD`
like `R`. The [Zebra command reference](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-gd.html)
specifies `L`. Use explicit `L` or `R` for consistent previews.

## Existing labels

The four reports retain their previous tolerances. Four existing scores
improve and two increase. The two increases are [route](../diffs/unit/cpcl/cpcl_real_route_label.png)
(5.321875% → 5.788125%) and [shipping](../diffs/unit/cpcl/cpcl_shipping.png)
(13.262959% → 13.441530%). Both remain within their limits of 13% and
17.5%. The [Zebra CPCL guide, p. 89](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=89)
specifies an extra thickness dot and an excluded final Y. The two
Labelixa comparisons retain their original masks.

The [two local TSPL snapshots](../../docs/TSPL_BASELINES.md) each change
by 707 dots in three shape outlines. The [vector regression notes](../vector/README.md)
cover the PDF pixel comparisons and structure changes. No independent
reference was replaced.

## Reproduce the checks

Run these from the repository root, one at a time.

```sh
cargo test --locked --features vector --test unit_graphic_display --test unit_job_report
cargo test --locked --features vector --test e2e_golden graphic_
cargo test --locked --test e2e_diff_report -- --nocapture
cargo test --locked --test e2e_golden
```

The [full report](../diffs/unit/README.md) includes a red difference mask
next to each reference/output pair.

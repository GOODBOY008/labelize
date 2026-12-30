# Rendering behavior and evidence

[Documentation index](README.md)

Focused semantics and reference measurements that complement the
[ZPL command matrix](ZPL_COMMANDS_REFERENCE.md) and
[diff thresholds](DIFF_THRESHOLDS.md). Dated measurements describe the named
renderer or device; they are not universal printer conformance claims.

- [Graphics and image composition](#graphics-and-image-composition) covers
  shape bounds, inversion and repeated artwork.
- [Print mirror](#print-mirror): persistent state, transforms and geometry.
- [Field anchors](#field-anchors) explains right justification, rotation,
  inverted blocks and graphic symbol cells.
- [Field parameters](#field-parameters): text direction, character spacing and
  measured Labelary compatibility.
- [Linear barcode measurements](#linear-barcode-measurements) covers wide bars,
  check digits and interpretation lines.
- [Stacked GS1 DataBar](#stacked-gs1-databar) gives data and separator row heights.
- [QR segmentation](#qr-segmentation) covers mixed digit and alphanumeric runs.
- [QR error correction and typeset position](#qr-error-correction-and-typeset-position) covers InPost and the `^FT` fixtures.
- [QR mask selection](#qr-mask-selection): scoring, independent matrices and
  observed firmware differences.
- [MaxiCode](#maxicode) covers field compaction, module geometry and the
  symbol-only regression.

DataMatrix has a separate [reference](DATAMATRIX.md); TSPL calibration and
open questions are in [TSPL baselines](TSPL_BASELINES.md).

## MaxiCode

A ZPL `^BD` field has a staggered grid of hexagons around a three-ring
finder. Hexagon vertices are snapped to printer dots before scaling. The
finder keeps its fractional centre and radii. PNG and native PDF use the
same contours. The printed field has a fixed physical size across the
6, 8, 12 and 24 dots/mm settings. [Zebra programming guide](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-bd.html)

The same payload can produce different valid MaxiCode symbols. A group
separator or a record separator belongs to several alphabets. ZPL fields
select an alphabet from adjacent characters and use shifts for short runs.
Each change in the secondary data also affects its interleaved Reed–Solomon
checkwords. Fields that need more space use shortest-path compaction to
retain the symbol's full capacity.

To reproduce the 12 dots/mm reference, POST the synthetic
`testdata/unit/maxicode_mode3_bytes.zpl` to
`https://api.labelary.com/v1/printers/12dpmm/labels/2x2/0/` and crop the
300 × 289 pixels starting at (24, 24). The committed crop preserves the
original grayscale values. The PNG symbol stays binary in both output modes.
Against the reference thresholded at 128, the raster preview differs at
66 dots and the vector preview at 235 dots. Monochrome output differs
at 66 dots in both backends, within the 260-dot ceiling.
The renderer test compares the symbol area and independently scans the
carrier fields and secondary bytes. [Reference crop](../testdata/maxicode/mode3-12dpmm.png)

## Page layout and continuation

Media dimensions, field origins and finished-page transforms apply at different times.
With default ZPL parsing the caller supplies the canvas. A smaller `^PW` clips and
centers the print buffer within it. With declared media enabled the effective `^PW`
and `^LL` set the page dimensions. A change after the first printed field (width)
or first field separator (length) carries forward without resizing that page.
Stored formats replay geometry in order when recalled, using the caller's current
defaults for omitted settings. A stored `^FN` still accepts the caller's data.

For example, at 8 dpmm the first box below starts at (60, 30) and ends
at (160, 90) in half-open coordinates. The second starts at (160, 130).
Its horizontal position already includes the home offset and shift.

```zpl
^XA^LH40,20^LS10^FO30,10^GB100,60,60^FS
^FT,130^GB35,20,20^FS^XZ
```

`^FT` uses the previous endpoint independently on each omitted axis. A printed
box or recalled graphic advances by its displayed extent. Text advances on its
baseline and a barcode uses its symbol geometry, excluding the caption.
Changing field direction changes the endpoint. The origin of an inline `^GF`
does not establish the same continuation as a recalled `^XG`. `^LT` changes
the final vertical offset. Page inversion and then horizontal reflection act
on the complete canvas. See the [measured cases](../testdata/layout-display/README.md).

### Fixed-width text placement

For ordinary ZPL bitmap fonts A–H and `^GS`, the last dot of a field
determines where the next `^FT` continues. A 52-dot symbol beginning at
X = 100 occupies columns 100 through 151. The next normal field starts at
151. With right justification the same cell ends at 48 in the opposite
direction. Each new field updates the endpoint. Six such fields in a row
advance 306 dots, while one field with six cells advances 311. See the
[rotation markers](../testdata/unit/layout_cell_turns.zpl) and
[chained fields](../testdata/unit/layout_cell_chain.zpl).

In EPL, TSPL, CPCL and DPL the resident bitmap fonts are approximated with
a monospaced outline. Its advance is scaled to the requested body width.
Any separator remains part of the pitch. A rounded width ratio used to put
the last ink of a long row one or two dots too far left, sometimes leaving
a narrow stroke on a clipped page. The [placement tests](../tests/unit_layout_display.rs)
compare the last character of a row with the same character placed directly
at the expected cell. The check covers both PNG modes. ZPL retains its
own font calibration.

### Low-level Rust positions

`LabelPosition` has two additional public fields. Callers using the render
functions or `..Default::default()` need no changes. Exhaustive literals and
patterns from 1.16.3 require a source change. For example, replace a literal
that lists all four flags as `false` and an exhaustive pattern with the following.

```rust
use labelize::elements::label_position::LabelPosition;

let position = LabelPosition { x: 20, y: 40, ..Default::default() };
let LabelPosition { x, y, .. } = position;
```

To keep existing flags explicitly, add `reference: PositionReference::Field`
and `transform: FieldTransform::None` from the same module. With
`automatic_position` set, `Field` follows both prior coordinates. `PreviousX`
and `PreviousY` select just one. `Page` uses absolute print-buffer coordinates.
`MirrorX` reflects a field about its anchor. `Rotate(degrees)` turns scalable
text clockwise about its anchor. Cardinal field directions retain their values.

## Field anchors

The third parameter `1` selects right justification for `^FO` and `^FT`.
`^FWN,1` sets that default for subsequent fields. An explicit `0` on a
field restores left justification for that field.

Rotation makes the choice of anchor visible. In an 8 dots/mm Labelary
capture, `^BY2^BCR,60,N^FD1234` occupies 60 dots across the page and 158
dots down it. With the same coordinates, the two commands place the
upper-left corner of the bars at different points.

| Command | Upper-left corner | How to locate it |
| --- | --- | --- |
| `^FO220,220,1` | (160, 220) | Move left by the displayed width of 60 dots. |
| `^FT220,220,1` | (220, 62) | Follow the rotated baseline back by 158 dots. |

A calculated starting edge can fall outside the page. In the
[edge cases](../testdata/unit/field_edges.zpl), `^FO50,140,1` moves the
158-dot `^BCN` to x = 0, preserving its entire width. A 60-dot box at
`^FT300,30` starts at y = 0. The direction matters for barcodes.
Right-anchored `^FO` fields in orientations `N` and `B` move to the
left edge. In `R` and `I`, the part extending beyond the edge is clipped.

For `^BE`, `^B8`, `^BU` and `^B9`, the short bars end on the `^FT`
baseline. The guards extend 13 dots beyond it in the
[8 dots/mm reference](../testdata/unit/ean_upc_guards.png).
UPC-A also extends the bars encoding the number system and check digit,
even with the caption turned off. Leave room for these bars and any caption.
For a Data Matrix or other barcode, allow a clear quiet zone even when
aligning several fields to a common edge.

Text placement also depends on what the field reserves.

- Inverted `^FB` text starts in the bottom line slot. Changing
  `^A0I,40^FB150,1` to `^A0I,40^FB150,4` moves a single line down by
  120 dots. Each additional slot includes the specified line spacing.
- A `^GS` symbol has a 24-dot matrix and a 26-dot advance. At
  `^FT300,300,1^GSN,60,60^FDB`, the 3× cell starts at (222, 228).
  The copyright mark fills only 45 × 45 dots of that cell.
- Right-justified `^FPR` text can cross its anchor. In
  `^FO400,60,1^A0N,40^FPR^FDWord` the left edge is near x = 371.
  Increasing the character gap extends the run to the right.

The [field layout tests](../tests/unit_zpl_field_layout.rs) check raster
and vector output against measurements from synthetic Labelary jobs.
These measurements have not been verified on a physical printer.

## Text blocks and font selection

For `^CF0,56,28^FO30,40^A0N,38` the resolved size is 38 dots high
and 28 wide. With `^A@N,38,,Z:0.FNT` it is 38 by 38. Setting only
the width on `^CF` derives a fresh height. With both dimensions
omitted, the previous dimensions remain available. A downloaded file
or explicit font link takes priority over a built-in alias.
[Zebra `^A`](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-a.html)
[Zebra `^CF`](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-cf.html)

The [sample blocks](../testdata/unit/text_indented_wrap.zpl) show all
four paragraph alignments. For `^FB660,5,10,L,145`, the first line
can use 660 dots. Subsequent lines have 515 dots and start 145 dots
in. Center and right still align to the whole field. Clockwise and
inverted blocks reserve the declared line slots even if only one line
is used. `^FPR` reverses characters within paragraphs and preserves
the order of hard breaks. Plain `^FD` leaves `\&` literal.

| Control | [`^FB`](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-fb.html) | [`^TB`](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-tb.html) |
| --- | --- | --- |
| Line boundary | `\&`. Physical CR and LF are ignored. | CR, LF or CRLF. `\&` stays literal. |
| Literal escape | `\\` gives one backslash. | `<< >` gives a less-than sign. |
| Overflow | Excess lines overprint the last slot. | The box clips the text at its physical edges. |
| `^FP` | The pen follows the selected direction. | The box determines orientation. The gap still affects horizontal advance. |
| Automatic justification | The block sets its own line alignment. | An all-RTL value can anchor on the right. Mixed text or prices containing digits anchor on the left. |

These are preview semantics. [Text box captures](../testdata/unit/text_box_direction.png)
and the [automatic-origin example](../testdata/unit/text_auto_script.zpl)
use Labelary as a comparison. Verify script handling, device-resident
fonts and tight tolerances on the intended printer. The preview retains
fractional baseline pitch until placement. It treats a tab in `^TB` as
six spaces. Searchable PDF uses the retained source when a bounded
paragraph wraps across lines.

## Field parameters

`^FPd,g` configures the current text field. `H` places upright characters
left to right, `R` places them right to left, and `V` stacks them vertically
without rotating the individual characters. The field's font orientation
still rotates the resulting arrangement. This is distinct from `^FR`, which
reverses field colors.

The gap `g` is an additional character spacing in printer dots; `^MU` does
not rescale it. Each `^FP` replaces both parameters: omitted or invalid
direction selects `H`, and an omitted gap selects zero. `^FS` restores the
default horizontal direction and zero gap for the next field.

### Independent Labelary measurements (November 6, 2026)

Synthetic `ABCDE` fields were rendered through the public Labelary API at
8 dots/mm, using scalable font 0 (`^A0N,40,32`) and bitmap font A
(`^AAN,36,20`). Visible ink widths were:

| Gap command | Font 0 | Font A | Change from zero gap |
| --- | ---: | ---: | ---: |
| `^FPH,0` | 86 | 115 | 0 |
| `^FPH,5` | 106 | 135 | +20 |
| `^FPH,15` | 146 | 175 | +60 |
| `^FPH,30` | 206 | 235 | +120 |
| `^FPH,-5` | 66 | 95 | -20 |

Five characters have four between-character spaces: the measured width
change is exactly `4 * g`, without stretching the glyphs. `^FPR,10` likewise
adds ten dots between upright characters in reverse order.

Font A's standard matrix is 9 dots high by 5 body dots wide, with a separate
one-dot natural gap. Width selects magnification from the five-dot body;
the resolved advance includes the gap. For example, `^AAN,36,20` uses a
fourfold horizontal magnification and a 24-dot advance, before adding `g`.
Using the six-dot advance as the width divisor incorrectly selects threefold
magnification and compresses the line. A Labelary width sweep at 5, 7, 8,
10, 15 and 20 dots confirmed advances of 6, 6, 12, 12, 18 and 24 dots.

Font B has an 11 × 7 body and a two-dot natural gap. At `^ABN,33,21`,
the 3× body plus spacing advances 27 dots per character. Labelary
measures `Font B 123` at 265 ink dots. Fonts C and D use the same
regular-weight 18 × 10 matrix with a 12-dot advance. Bitmap magnification
stops at 10× independently on each axis, so `^ACN,300,20` resolves to
a 180-dot cell height with a 24-dot advance.

For **both tested fonts**, `^FPV,0`, `^FPV,5`, `^FPV,10` and `^FPV,30`
produced pixel-identical PNGs. Labelize deliberately reproduces this
Labelary behavior: the gap is ignored for vertical glyph placement. Vertical
placement uses the font's cell height as the character pitch. With `^FB`,
the gap still affects wrapping, so different gaps can produce different
blocks even though the pitch within each vertical run is unchanged.

Labelary accepts negative gaps down to -10 (more-negative values clamp to
-10); the Zebra guide documents a nonnegative range instead. Very large
positive gaps can also be discarded by Labelary based on the selected font
width. These are compatibility observations, **not verified Zebra printer
behavior**. Physical-printer tests remain outstanding.

The independent full-page reference is
[`testdata/unit/field_parameters.zpl`](../testdata/unit/field_parameters.zpl)
and its PNG; the adjacent provenance JSON records the endpoint, source hash
and original reference hash. Tests additionally check individual field
geometry and spacing so sparse whole-page tolerances cannot hide an ignored
command. Existing substitute-font shape differences remain visible in the
comparison artifacts.

The full-page golden has a 3.0% ceiling: correcting Font A's width
magnification reduced the comparison from 2.7771% to 2.4873%, including
1.1299% in the unchanged annotation fields alone. The
unmodified `db25929` renderer, which ignores `^FP`, measured 3.8829% against
the same source and reference and fails this ceiling. Isolated geometry
checks separately require the exact requested per-character displacement;
font-outline tolerance cannot excuse an ignored or incorrectly scaled gap.
Every horizontal and reverse glyph origin must also stay within three dots
of the independent capture, allowing substitute bearings without accepting
an incorrect natural advance. Both raster and vector output run these checks.

The [additional frozen captures](../testdata/field-parameters/provenance.json)
pin rotated origins, explicit alignment and field-block interactions. For
centered blocks, Labelary includes a trailing word separator in alignment
measurement when it fits the block width. A hard line break `\&` ends
the line without adding a separator. In [the centred-line example](../testdata/unit/block_centering.zpl),
the two lines start at x = 201 and x = 210. The extra advance changes
alignment only. It adds no spaces to the printed data or extracted PDF text.
Tests check the absolute positions and the change from the zero-gap control.

Sources: [Zebra Programming Guide](https://cpws.zebra.com/cpws/docs/zpl/zpl-zbi2-pm-en.pdf),
[Zebra font matrices](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-font-barcodes-fonts-andbar-codes/r-zpl-font-barcodes-font-matrices.html),
[Labelary command reference](https://labelary.com/reference.html), and the
captured independent images. Unicode combining sequences and complex field
interactions must not be inferred to match physical printer firmware from
these synthetic measurements.

## Graphics and image composition

A box, circle or ellipse fills a path bounded by the field edges. The stroke
extends inward. For `^GB` the corner diameter is the shorter side multiplied
by the rounding level and divided by eight, rounded down. Apply that rule
to the outer and inner paths separately. A zero-size inner path gives a
solid shape. TSPL `BOX` uses a dot radius and reduces it by the stroke width
on the inner path. These paths are shared by PNG and vector output.

The [eight ZPL captures](../testdata/unit/zpl-graphic-provenance.json)
exercise `^FO`, `^FT`, right justification, both diagonal slopes, stroke
colors and inversion. `^FR` toggles ink in a black shape. It leaves the
interior of a hollow box and the area of a white stroke alone. A white
shape without inversion erases ink. Inline `^GF` uses the active state
at the data command. A recalled graphic or shape still responds to a
following inversion command in the same field. The comparison uses
[Labelary](https://labelary.com/service.html) at 8 dpmm. Thin curves
can differ by a few gray levels and reversed curves can choose different
edge dots in binary masks.

Use `L` or `R` for the `^GD` direction when comparing printers and
previews. The [Zebra command reference](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-gd.html)
also accepts a backslash for `L`. In two extra probes, Labelary rendered
that character like `R`. Labelize follows the documented direction.

Graphic fields use set bits for ink in ZPL and CPCL. Raw EPL `GW` and
TSPL `BITMAP` use the opposite polarity. Paper dots are transparent
except in overwrite mode. TSPL `REVERSE` is processed after the other
fields. A background-dependent operation in a vector PDF captures the
affected region at print resolution. A small inward bias on solid PDF
rectangles and opaque image backgrounds keeps a rounded PDF transform
from adding a hairline outside a cleared border.

An image name denotes an in-memory object. The parsers never open a
filename from printer data on the host. Counted data can contain NUL,
commands and line endings. PCX has per-plane padding and starts with
the byte `0A`. The decoder honors a supplied palette and treats a
one-plane monochrome file without a palette as black at index 0.
Rotation precedes repacking to avoid rotating padding into visible ink.
See the [dot masks and sources](TEST_CORPUS.md#graphics-and-image-fixtures).

## Print mirror

`^PMY` mirrors the whole label horizontally. The setting persists across
`^XA`/`^XZ` and subsequent calls to the same `ZplParser`. `^PMN` disables it;
constructing a new parser starts with mirroring disabled. Missing or invalid
parameters leave the current state unchanged. The last valid setting in a
format applies to every field and every `^PQ` copy of that label.

The completed image is mirrored after print-width clipping/centering and `^PO`
rotation. `DrawerOptions::enable_inverted_labels` controls `^PO` only; disabling
that option does not disable `^PM`.

Downloaded formats store an optional explicit mirror instruction. Defining a
format does not change the printer's mirror setting. Recalling a format replays
its instruction, if present; a format without `^PM` inherits the printer's state
at recall time. A later `^PMN` in the calling format takes precedence.

### Sources and comparison (September 10, 2026)

- The authoritative [Zebra Programming Guide, ^PM section](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/zpl-zbi2-pg-en.pdf)
  specifies horizontal reflection, persistence until explicit disable/power-off,
  and ignoring missing/invalid parameters.
- [Labelary lists ^PM as supported](https://labelary.com/docs.html). Live requests
  confirmed persistence, reset, ignored invalid/missing parameters, whole-label
  application, print-width/rotation composition, and stored-format behavior.
- The inspected [ZPLR interpreter at 590f03c](https://github.com/le2ni/zplr/blob/590f03c58c79663be37708cd97f8cff5eb0d797e/src/core/interpreter.ts)
  initializes mirror state per label and uses `yesNo(args[0], true)` for `^PM`.
  Its [raster transform](https://github.com/le2ni/zplr/blob/590f03c58c79663be37708cd97f8cff5eb0d797e/src/core/raster.ts)
  implements horizontal reflection composed with 180-degree rotation. Its
  parameter/state handling is not used as the authority for this implementation.

The Labelary HTTP endpoint also ignored a `^PMY` placed before the first `^XA`.
That observation does not establish physical-printer behavior outside formats.
Like other existing printer settings in Labelize, `^PM` is interpreted wherever
the command parser receives it; the conformance cases below use complete formats.

### Independent geometry measurements

Requests used `POST https://api.labelary.com/v1/printers/8dpmm/labels/1x0.5/0/`
with `Accept: image/png` and the synthetic field
`^FO10,20^GB20,10,10^FS` inside `^XA`/`^XZ`. The returned canvas was 203 x 101
dots. Coordinates below are inclusive black-pixel bounds.

| Settings | Left, top, right, bottom |
|---|---|
| Default | 10, 20, 29, 29 |
| `^PMY` | 173, 20, 192, 29 |
| `^PW100` | 61, 20, 80, 29 |
| `^PW100^PMY` | 122, 20, 141, 29 |
| `^PW100^POI` | 122, 71, 141, 80 |
| `^PW100^PMY^POI` | 61, 71, 80, 80 |
| `^PW300^PMY` | 173, 20, 192, 29 |

The odd 103-dot margin for `^PW100` distinguishes mirroring the completed canvas
from mirroring the narrower printable region before centering.

### Regression fixtures

`testdata/unit/print_mirror{,_width,_inverted}.zpl` have independent PNG references
downloaded from Labelary at `8dpmm/labels/4.005x8.01/0/` (813 x 1626 pixels).
These contain only asymmetric filled graphics, including print-width clipping,
so font rasterization does not require a tolerance. `unit_print_mirror` compares
all three decoded images pixel-for-pixel; the normal golden suite also runs them.
Reference generation has no local-renderer fallback in this investigation.

Other tests cover persistent state, separate parser instances, invalid inputs,
stored formats containing only settings, rotated text, QR codes, clipping,
antialiasing, and the inversion option. No physical printer was used.

### Library data model

`LabelInfo::mirrored` is the resolved per-label snapshot. Code constructing
`LabelInfo` with a struct literal must supply `mirrored: false` for normal output.
`StoredFormat::mirrored` and `RecalledFormat::mirrored` are `Option<bool>`:
`None` inherits the current setting, while `Some(false)` explicitly disables it.
EPL labels initialize the flag to false.

## Linear barcode measurements

The [Zebra field defaults](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-by.html)
are stateful. In 48 Labelary probes for `^B2`, `^B3` and `^BM` each wide
run occupied the whole-dot part of the requested width times the ratio.
For `^BY3,2.5` rounding 7.5 up to 8 added a dot for each wide run.
Resolving the width at field creation lets a later `^BY4` use 10 dots.
The [fractional-width fixture](../testdata/unit/fractional_widths.zpl)
matches the reference exactly.

Code 128 always carries a Mod 103 symbol check. The GS1 Mod 10 digit is
part of the data. A leading `(01)` consumes the check position of its own
GTIN, then leaves the following application identifiers intact. Mode U
pads short fields on the right per the
[Code 128 guide](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-bc.html).
Labelary padded short fields on the left in the probes.

The interpretation line uses a separate display string. It excludes control
words and retains the grouping in mode D. The condensed D caption fits the
symbol width. Ordinary ZPL Code 128, Code 39 and Interleaved 2 of 5 use a
six-module character advance. In 1–6 dot probes the digit tops fell six
dots below the bars or `9 × module + 8` dots above them. Raster and vector
layout rotate this same line with its symbol. Other printing languages keep
their own caption metrics. Font outlines can still differ from a printer.

## Stacked GS1 DataBar

The encoder supplies one distinct pattern per row. The renderer repeats
each pattern for its full height before rotating the symbol. With the
payload `0123456789012` and a two-dot module, the following heights match
the Labelary captures.

| Command | Data rows in modules | Separator rows in modules | Total height |
| --- | --- | --- | ---: |
| `^BRN,3,2` | 5 and 7 | 1 | 26 dots |
| `^BRN,4,2` | 33 each | 1, 1, 1 | 138 dots |
| `^BRN,6,2,1,1,4` | 34 each | 1, 1, 1 | 142 dots |

For kinds 3 and 4 the fourth parameter can double each separator's height.
Expanded Stacked uses three one-module separators between each pair of
data rows. Changing the segment count can change the number of data rows.
Software scans of these three examples returned `01234567890128` for the
first two and `0123456789012` for the third.

## QR segmentation

Manual QR fields preserve the requested segment boundaries and correction
level. Binary lengths count bytes after escape expansion. Kanji mode consumes
Shift JIS pairs, with conversion from Unicode in a UTF-8 field. Structured
append encodes a 20-bit header before the segments. It counts toward version
selection and padding. Each printer field represents one symbol in the series.

Two preview conventions preserve existing carrier output. An isolated
all-digit `B` segment with no command-level correction, mask or append
header compacts as Numeric. Use `^BQN,2,4,H^FDHM,B000812345678^FS` to force
Byte mode. Legacy pipe-separated alphanumeric input uses automatic selection
after removing the separators. Counted binary segments preserve literal pipes.

Both `porterbuddy` fields use [automatic input](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-bq.html)
with `^FDLA,`. Before and after the fix, both symbols decoded to the same
100 ASCII bytes as the Labelary reference. Within the parcel ID, the greedy
encoder put `4769-94` in Alphanumeric mode. Matching Labelary's `865-4769`
segment changed the data codewords and the winning mask (6 → 4) at version 5-L.

For versions 1–9 the encoder now examines mixed Numeric and Alphanumeric runs
between Byte runs from both ends before merging. The short-run thresholds
follow the [Okapi QR run-length heuristic](https://github.com/woo-j/OkapiBarcode/blob/master/src/main/java/uk/org/okapibarcode/backend/QrCode.java).
The original encoding is retained if the alternative needs a larger symbol.
Non-ASCII data and larger version groups keep the original segmentation.

On 2026-12-12 we compared isolated fields at 8 dpmm against Labelary.
Mismatches fell from 552 modules to zero in each symbol (5 and 8 dots per module).
The full-label difference fell from 5.65% to 1.93%. All 16 additional
`^FDHA,` probes matched, including `abc123/4567/89xyz` and `a12-3456-78b`.
`tests/unit_qr_segmentation.rs` compares both complete symbols to the stored
reference and checks decoded payloads and segment boundaries.

## QR error correction and typeset position

On 2026-12-12 we isolated all 12 QR fields in the 11 carrier ZPL fixtures
and compared them with Labelary at 8 dpmm. After the segmentation fix, only
InPost differed. Both InPost symbols encoded 26 digits, 19 alphanumeric characters and
11 digits. Those segments need 270 bits, leaving two bits for the terminator
in version 3-Q. Choosing Q instead of M changes the winning mask from 5 to 7.
The isolated field now matches all 29 × 29 modules. Text printed over the
symbol in the full label accounts for the remaining differences in that area.

The [Zebra QR guide](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-bq.html)
defines the requested correction level. For automatic numeric and alphanumeric payloads
the ZPL parser follows Labelary's observed preference for the strongest level
that fits the same version. Byte and Kanji payloads retain the requested level,
as do direct encoder calls. This is a preview compatibility rule.

The [typeset origin](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-ft.html)
anchors the barcode at its base. In Labelary probes across versions 1–11,
the vertical span from the first module to the baseline was the side length
rounded up to a multiple of eight modules, then scaled. A 21-module symbol
at five dots per module starts 120 dots above the baseline. A 25-module
symbol starts 160 dots above it. Changing `^BY` height had no effect.

`tests/unit_zpl_qr.rs` checks the complete `qr_ft_*` images and the new
`inpost_qr` fixture. Its PNG came from the [Labelary 8 dpmm endpoint](https://api.labelary.com/v1/printers/8dpmm/labels/4.005x8.01/0/)
using the isolated ZPL with the original position and barcode defaults.
The separate `qr_code_ft_manual` job now matches the
[Labelary capture](../testdata/unit/qr_code_ft_manual.png) exactly,
including both graphic boxes. The [audit](../testdata/labelary/README.md)
documents the one-dot shift in the older reference.

## QR mask selection

`qrcode 0.14.1` evaluates N4 (dark/light balance) with an approximately linear
score. ISO/IEC 18004:2015 section 7.8.3.1, Table 11 requires ten points for each
complete five-percentage-point deviation from 50%. The approximation can change
the winning mask, even when segmentation, version, correction level and
codewords are identical.

### Reproduced counterexamples

The following inputs use one Byte segment and no ECI. The H case requires
version 2; the other four fit version 1. The automatic Labelize API is tested;
these lowercase payloads are encoded as Byte by the existing optimizer.
Mask numbers are zero-based. Automatic segmentation is unchanged.

| Payload | EC | Previous mask | Corrected mask | Standard score, previous -> corrected |
|---|---|---|---|---|
| `mask-24` | L | 7 | 1 | 1041 -> 1037 |
| `mask-37` | M | 0 | 7 | 1035 -> 1034 |
| `mask-46` | Q | 2 | 3 | 1041 -> 1039 |
| `mask-64` | L | 1 | 0 | 1019 -> 1017 |
| `mask-907` | H | 7 | 2 | 1190 -> 1184 |

A ZPL equivalent of the first case is
`^XA^FO20,20^BQN,2,4^FDLM,B0007mask-24^FS^XZ`.

The first regression failed against the unmodified renderer: `mask-24 L
Automatic: must select standard mask 1`. A valid, decodable QR symbol alone
does not establish correct mask selection.

### Implementation and scope

Labelize continues using the dependency's public `Bits`, Reed-Solomon codeword
construction and `Canvas` mask application. It evaluates the eight completed
candidate matrices itself, including format information. Lowest score wins;
ties choose the lowest mask number. This avoids vendoring the dependency or
modifying the local Cargo registry.

N4 uses integer arithmetic: `abs(2 * dark - total) * 10 / total * 10`.
N1-N3 retain the existing evaluation: runs, overlapping 2x2 blocks, and one
penalty per finder-like core with a light area before or after (including the
quiet zone). The dependency subtracts a mask-independent 720 points from N3;
our totals retain those points, which cannot change candidate order. Scores use
`u32` so even an artificial all-dark version-40 matrix cannot overflow.

For Model 2 the fifth `^BQ` parameter can force a mask from 0 through 7.
Tests verify the format bits for every mask and decode the rendered data.
TSPL accepts `S0` through `S7`. CPCL and DPL keep automatic selection by
default for existing preview references. Use `with_explicit_qr_masks()`
on either Rust parser to honor mask numbers. Model 1 and Micro QR remain
outside this encoder's scope.

### Independent references and verification

The five text fixtures in `testdata/qr-mask/` were generated on September 10,
2026 from the existing JavaScript toolkit at `096b5d42fc6ed50ba49b8e3a2fb6ab98171b1d7a`.
Its `QrCore` generated all eight forced-mask matrices using Byte mode, no ECI,
and the specified EC level. `calculateQrMaskPenalty` evaluated each candidate.
Each fixture stores payload, EC, winning mask, all eight standard scores, and
the winning matrix. No Rust renderer output was used to generate these references.
The toolkit itself is unchanged.

Tests compare all 40 Rust candidate scores to the recorded independent scores,
then compare complete output matrices for automatic input.
The independent rxing decoder checks Byte mode and payload bytes. Additional
tests cover N4 boundaries, symmetry and large scores. Existing automatic-mode
regressions preserve decoded data codewords, correction level, dimensions,
quiet zones and magnification while allowing the intended mask changes.

Existing Labelary PNGs remain unchanged. Pixel agreement with Labelary is a
separate measurement: a changed mask can increase or decrease image differences.
Different error correction levels or character modes must not be mistaken for
a mask-scoring defect. N3 deliberately retains the dependency's interpretation;
this change does not claim to resolve every ambiguity in ISO mask evaluation.

Sources:
- [ISO/IEC 18004:2015, section 7.8.3.1, Table 11](https://nuintun.github.io/qrcode/spec/ISO-IEC-18004-2015.pdf)
- [qrcode-rust canvas implementation](https://docs.rs/qrcode/0.14.1/src/qrcode/canvas.rs.html)
- Toolkit: `src/barcodes/qr-core.js`, `src/barcodes/qr-mask-penalty.js`
### Labelary and printer study, 2026-10-06

Five new lowercase, seven-byte EC-H inputs isolate mask selection: their version,
Byte segment, error correction, and unmasked data codewords are identical across
the before/after encoders and independently decoded Labelary references.

| Payload | Previous mask | Corrected / Labelary mask | Matrix difference before -> after |
| --- | ---: | ---: | --- |
| `abcabaa` | 5 | 1 | 20.4082% -> 0% |
| `abcucaa` | 3 | 5 | 30.8390% -> 0% |
| `abccdaa` | 3 | 2 | 24.0363% -> 0% |
| `abcndaa` | 6 | 4 | 26.3039% -> 0% |
| `abcaeaa` | 5 | 6 | 13.1519% -> 0% |

These are barcode-module differences, not percentages diluted by white label
space. `testdata/unit/qr_mask_selection.zpl` includes all five fields and uses
an independently fetched Labelary PNG with a strict 0.0% golden tolerance.
Reference endpoint: `https://api.labelary.com/v1/printers/8dpmm/labels/4.005x8.01/0/`.
Original PNG SHA-256:
`865fff0a526ead419ef512e7b8afeea69699a1441c87003795011a81717169ab`.

A physical native `^BQ` print of `abcabaa` on a ZD421 (300 dpi, V93.21.17Z)
uses mask 2, whereas Labelary and this correction use mask 1. The native photo
was independently decoded with the same payload and data codewords. This is
evidence of a separate firmware-mask-selection difference; the correction
improves Labelary compatibility on the five verified cases and does not claim
universal Zebra matrix identity.

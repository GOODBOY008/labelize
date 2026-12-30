# Languages and examples

Labelize parses five printer languages into the same renderer. Support means
a documented subset of each language, not complete printer firmware emulation.
Hardware commands such as feed, cut, heat and communications may have no
visible effect. A successful preview does not certify a printer's output.

## ZPL

Zebra labels usually start with `^XA` and end with `^XZ`. Most positions use
printer dots. Start with the annotated [first label](GETTING_STARTED.md),
then use the [ZPL command reference](ZPL_COMMANDS_REFERENCE.md) for support
and parameter details. Set the canvas explicitly unless your caller opts
into declared dimensions. The [barcode reference](ZPL_COMMANDS_REFERENCE.md#barcodes)
includes Code 128 and GS1 examples, QR segments and PDF417 escapes.

### ZPL font 0

For `^A0` and `^CF0`, Labelize draws the 52 ASCII letters and ten digits
with **Roboto Flex 3.200**. The built-in subset uses weight 675, width 60
and optical size 34. Each glyph has its own horizontal and vertical scale
and position. Roboto Condensed Bold 3.008 supplies the existing advances,
punctuation and remaining characters, including `ˈ`, `⅓` and `⅔`. This
keeps line breaks and Unicode fallback independent of the Latin outlines.
Printer and Unicode modes both use the embedded fonts out of the box.

[Zebra's specification](https://cpws.zebra.com/cpws/docs/2824plus/2824plus_specs.htm)
identifies the resident typeface as CG Triumvirate Bold Condensed.
[Labelary](https://labelary.com/zpl.html) describes the design as similar to
Helvetica. The figures below compare with Labelary previews at 8 dots/mm.
Actual printer output and other versions of the same typeface can differ.

| Latin outlines | Mean ink overlap on 50 text lines |
| --- | ---: |
| Earlier Roboto Condensed Bold 3.008 rendering | 77.59% |
| Roboto Flex, built in | 84.22% |
| Helvetica Neue Condensed Bold, supplied separately | 86.58% |

**Helvetica Neue Condensed Bold gave the highest similarity among the
tested configurations.** It improved overlap by 2.36 percentage points
over the default. Use it only after obtaining a commercial license covering
your intended use. Check server use and PDF subsetting and embedding if
applicable. Labelize includes the calibration data only. It never downloads
this font or searches system font directories.

To opt in, put your licensed single-face TTF or OTF next to a local
`fonts.json` file. The file name can vary. The internal PostScript name
must be `HelveticaNeue-CondensedBold`, and all 62 letters and digits must
have outlines. The size limit is 16 MiB. Font collections such as TTC
are unsupported. A similar family name or different cut can have different
metrics. The comparison used version 22.0d2e1.

```json
{
  "helvetica_neue_condensed_bold": "HelveticaNeue-CondensedBold.ttf",
  "fonts": []
}
```

Keep any existing fallback entries in `fonts`. A general fallback by itself
does not select this calibration. For a local preview, save the following
as `order.zpl`.

```zpl
^XA^CI28^FO32,30^A0N,36,32^FDOrder AB-12345^FS^XZ
```

```sh
labelize convert order.zpl -o default.png
labelize convert order.zpl --text-mode unicode --font-config fonts.json -o licensed.png
```

The native server accepts `labelize serve --font-config fonts.json` at
startup. Send `text_mode=unicode` for requests that should use the supplied
face. The CLI and server reject an invalid file when loading the manifest.
Printer mode keeps the embedded default. Explicit printer font downloads
take priority.

Rust applications can supply the bytes directly to the same per-job registry.

```rust
use labelize::{FontRegistry, TextOptions};

fn text_options(bytes: Vec<u8>) -> Result<TextOptions, labelize::LabelizeError> {
    let fonts = FontRegistry::builder()
        .with_embedded_fonts()
        .with_helvetica_neue_condensed_bold(bytes)?
        .build()?;
    Ok(TextOptions::unicode().with_font_registry(fonts))
}
```

The [calibration tables](../src/tuning/condensed.rs) store two scale
factors and two offsets per character. They were fitted to isolated
120 × 120 dot characters. The comparison used ten lines of ASCII letters,
digits and spaces at five sizes each, with heights from 20 to 72 dots.
For each line, the score divides the number of black pixels shared with
the reference by the number black in either rendering. The table averages
those scores without resizing or realigning the lines. It measures Latin
text, not barcode readability or whole-label accuracy.

## EPL

`Rhorizontal,vertical` sets the reference point and clears the previous
`q` print width in device mode. A later `q` restores width-based centering.
File conversions keep the caller's canvas and coordinates by default.
To center the EPL print buffer as in 1.16.4, use `--epl-origin centered`
or `POST /convert?epl_origin=centered`. At 8 dots/mm on 60 mm stock,
`q384` then moves a field at x=10 to x=58. The origin does not choose
the paper size. The low-level parser still exposes the print width.
`N` clears
the image while retaining the reference setting. `ZB` prints the completed
page rotated 180°. Use `ZT` for normal orientation.

EPL uses line-oriented commands: `N` clears the image buffer and `P1` prints.
This example places text at (40, 40) dots and a box around it.
Use a **100 × 60 mm** canvas at **8 dpmm**.

```epl playground width=100 height=60 dpmm=8
N
A40,40,0,4,1,1,N,"Hello, EPL"
X30,30,2,420,100
P1
```

Store a form between `FS` and `FE`, then retrieve it with `FR` in the same
input. Declare variables `V00`–`V99` in sequence before counters `C0`–`C9`.
After `?`, provide one line per declaration. A blank answer, leading spaces
or a value such as `P1` belongs to the field. This example prints the same
item number in text and Code 128.

```epl
FS"Item"
V00,16,N,"Item"
A24,16,0,3,1,1,N,"SKU "V00
B24,54,0,1,2,3,64,N,V00
PA1
FE
FR"Item"
?
A21584
```

Use adjacent quotes to join literals. The data argument of `A`, `B` or `b`
can combine literals, variables, numeric additions and subtractions, and
clock fields. A form can also select a downloaded PCX by name with
`GG24,16,V00`. `TS02,28,24,23,58,09` sets the virtual clock. `TDdd-me-y4`
and `TTh:m:s+` select date and time formats. With those settings `TD+1`
prints `29-FEB-2024` and `TT+5` prints `12:03:09AM`. Offsets are in days
and minutes respectively. Without an explicit setting, the initial clock
uses UTC.

`PA` ends a stored form and prints it automatically on retrieval. Otherwise
use `P` after the answers. Both `P2,3` and `PA2,3` end a preview page.
[Declared copies](tutorials/rust-library.md#expand-declared-quantities)
produce two sets with three identical copies in each. Form counters advance
between sets. Names are case sensitive and limited to eight bytes. Delete a
name by sending its `FK` command twice before reusing it. Nested form
retrievals and persistent device storage are unavailable. Form replay is
limited to 128 MiB per input.

For `A`, leave room for the full pitch, including blank columns
between characters. At 203 dpi, font 3 has a 12 × 20 dot body and
advances 14 dots. A 13-character string needs 182 dots at 1×. Mode
`R` paints white lettering on an opaque black background. The preview
reserves one scaled matrix row above and below the lettering, or a
column on both sides of upright vertical text. Accents and descenders
share the available space. Vector PDF keeps the lettering searchable.
A rotation leaves the first cell's
top left at the specified origin. Font 5 uses capitals. Use fonts 6
and 7 for digits.

Fonts 1–4 use a plain zero by default. `oR0` toggles the marked form
for subsequent fields, including after `P1` and `N`. `oR` or `o` resets
the choice. The preview uses the embedded font's center dot for the
printer's slash and keeps this setting within one job.
[Zebra EPL guide, p. 129](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf#page=129)

Allow for the gap after each character when sizing a field. At 203 dpi,
font 4 with 3× horizontal magnification advances 48 dots per character.
A 16-character code needs 768 dots. The [DPD UK sample](../testdata/layout-display/README.md#dpd-uk-routing-fields)
uses font 2 at 2× horizontally to fit the same text in 384 dots.
For fonts 1–4, the preview uses a bold monospace substitute when the
vertical multiplier is at least three times the horizontal multiplier.
The side bearings fit inside the existing pitch. This is a rendering
approximation for tall text, with no change to the printer commands.

Use `I7` for national substitutions and `I8` for a DOS or Windows
page. With Asian fonts 8 and 9, rotations 4–7 stack upright characters
first and then turn the column by 0°, 90°, 180° or 270°. `i3` adds
three dots between cells, scaled along the reading direction. At
300 dpi a single-byte Latin cell is 24 × 26 and a double-byte cell
is 36 × 36. The preview uses ASCII to select the smaller matrix.
[Zebra EPL guide, pp. 28–31 and 43–45](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf#page=28)

Inside quoted text (`A`) and barcode data (`B` or `b`), use `\"` for a
literal double quote and `\\` for a literal backslash. For example,
`"A\"B\\C"` prints `A"B\C`. Upload binary `GW` graphics as bytes.

`LO`, `LW` and `LE` paint black, erase and toggle in command order.
`LS` accepts either endpoint first. Horizontal and vertical strokes
include both endpoints. `X` normalizes the two corners of a box.

For repeated art, send `GM"TAG"134`, a line ending and exactly 134 PCX
bytes. Use the real byte count of your file. `GG20,30,"TAG"` draws the
image relative to `R`. The name is case-sensitive and stays available
across `N` and `P` in the same job. Repeat `GK"TAG"` to delete a named
file or send `GK"*"` to clear the graphics. No host files are opened.
[Zebra EPL guide, pp. 105–109](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf#page=105)

For EPL2 `B`, type `1` chooses Code 128 subsets automatically. `1A`, `1B` and
`1C` select the starting subset. Write `FCN1` through `FCN4` between quoted
strings. Inside quotes those letters are ordinary data. For example,
`B40,20,0,1E,2,4,80,N,"10LOT"FCN1"211234"` inserts a GS1 separator before
`21`. Type `1E` also accepts byte 06 for the separator. In `1C` only FCN1 is
valid. For PDF417 the lowercase `b` command supports `c1` byte compaction.

Other types include `9` (Code 93), `K` (Codabar), `L` (MSI-1 with Mod 10),
`P` (Postnet) and `PL` (PLANET). Interleaved 2 of 5 types `2C` and `2D` both encode a Mod 10 check
digit. Only `2D` shows it in the caption. For EAN-13, EAN-8, UPC-A and UPC-E,
replace the final zero of `E30`, `E80`, `UA0` or `UE0` with `2` or `5` to
attach a supplement. Supply 12, 7, 11 or 6 data digits respectively,
then the supplement. The renderer calculates the main check digit separately.
For a standalone `UE0`, a complete eight-digit UPC-E such as `01234565` is
also accepted. The number system (0 or 1) and supplied check are validated.
Supplement bars end level with the main guard bars in every orientation.

Use `b32,32,A,r,"A1234567"` for a white-on-black Aztec symbol. Reverse
video paints the complete symbol including its white modules. It leaves
the rest of the page unchanged. The `r` flag can precede or follow `d4`.
See the [EPL guide, example 9 on page 65](https://cpws.zebra.com/cpws/docs/eltron/epl2/EPL2_Prog.pdf#page=65).

For delivery checks, `job::prepare_with_quality` records `command.approximate`
with the original command range when Data Matrix inverse video, QR Model 1
or a PDF417 presentation option cannot be reproduced exactly. This includes
the PDF417 default center origin, print box, maximum rows or columns and
human-readable caption. Use `f0` for an explicit top-left PDF417 origin.
The checked path rejects unsupported payload modes such as Aztec menu or
FLG encoding and QR manual data or structured append. Ordinary conversion
keeps its existing best-effort behavior for these unsupported options.

## TSPL / TSC

`REFERENCE x,y` moves subsequent fields. `SHIFT x,y` translates the entire
buffer at print time, including earlier artwork and `REVERSE` regions.
With one value `SHIFT y` updates just the vertical displacement.
`DIRECTION 0` rotates the page 180° and `DIRECTION 1` keeps it upright.
A second parameter of 1 mirrors the result horizontally.

For QR codes `J1` through `J9` select a point on the symbol and `X` limits
its size before positioning. PDF417 angles run counterclockwise. `M1`
centers the rotated symbol in the requested area. `U` places a separate
human-readable caption, previewed with resident font 8 metrics.

TSPL mixes physical dimensions (`SIZE`) and dot coordinates (`TEXT`, `BAR`).
This example declares 100 × 60 mm. Native APIs can use that declared size;
the playground's dimensions override it.

```tspl playground width=100 height=60 dpmm=8
SIZE 100 mm,60 mm
CLS
TEXT 40,40,"3",0,1,1,"Hello, TSPL"
BAR 40,90,400,3
PRINT 1,1
```

In a data argument, join quoted text and clock registers with `+`.
For example, `"LOT-" + @YEAR + @MONTH + @DATE` reads the date, while
`"@YEAR"` prints the literal name. The time registers are `@HOUR`,
`@MINUTE` and `@SECOND`. Assign two digits to each writable register.
`@DAY` reads the weekday, starting at 1 on Sunday. The preview supports
these expressions in text and barcode fields without running BASIC programs.

`TEXT` and `BLOCK` share font selection. For fonts 1–8, the two scale
values are bitmap multipliers. Font `0` takes width and height in
points. `ROMAN.TTF` uses the height for both axes. Named outline fonts
use an embedded substitute. The preview also recognizes the resident
EPL and ZPL emulation names listed in the manual.

In `BLOCK`, put line spacing, alignment and fit after the multipliers.
The alignment values 1, 2 and 3 mean left, center and right.
`BLOCK 20,20,300,75,"3",0,2,2,4,2,1,"COFFEE\[R]\[L]250 g"`
centers two lines, leaves a four-dot gap and shrinks the text to fit
if needed. `\[R]`, `\[L]` and the pair each start a new line in a
block. The same sequences in ordinary `TEXT` remain literal.

`CODEPAGE` changes the decoding of text. Accepted values include
the listed DOS pages, Windows 1250–1258, 8859-1 through 8859-10,
8859-15, 932, 936, 949, 950 and UTF-8. Barcode data and counted
image bytes keep their original encoding.
For Simplified Chinese text, select `CODEPAGE 936` for GBK input or
`CODEPAGE UTF-8` for UTF-8. For example, `TEXT 20,20,"TSS24.BF2",0,1,1,"保温杯"`
uses 24-dot cells. The setting applies to subsequent text fields across
`CLS` and `PRINT` in the same job. A malformed sequence in the selected
encoding produces a parse error. Send the original file bytes when a job
also contains binary graphics. [TSC programming manual](https://fs.tscprinters.com/system/files/31-0000001-00_tspl_tspl2_programming_3_0.pdf)

In `BARCODE x,y,"type",height,readable,rotation,narrow,wide,[alignment,]"data"`
the two alignment controls have different jobs. Set `readable` to 0 to
hide the text or 1, 2 or 3 to align a regular caption left, center or
right within the bars. EAN and UPC digits keep their fixed cells. The
optional `alignment` controls the whole symbol, including any supplement.
Use 0 or 1 for the start, 2 for the center and 3 for the end of its
displayed width. At 90° and 270° the anchor is on the y axis.
For example, `BARCODE 300,40,"128",80,1,0,2,4,2,"11223344"` centers the
bars at x = 300 and keeps the caption on the left.
[TSC BARCODE reference](https://fs.tscprinters.com/system/files/31-0000001-00_tspl_tspl2_programming_3_0.pdf#page=74)

`BARCODE` accepts these common forms.

| Type | Input |
| --- | --- |
| `128`, `128M` | Automatic Code 128 or manual control words `!096` through `!105`. `!1051234!100AB` starts in C and switches to B. |
| `EAN128`, `EAN128M` | GS1-128 with an initial FNC1. Use `~1` for a field separator in automatic mode and `!102` in manual mode. |
| `EAN14` | 13 data digits. Adds application identifier 01 and the GTIN check digit. |
| `EAN13`, `EAN8`, `UPCA`, `UPCE` | Use 12, 7, 11 or 6 digits respectively. For `+2` or `+5` append the supplement directly, e.g. `"EAN13+2"` with `"40063813339303"` prints `4006381333931` and `03`. |
| `25`, `25C`, `ITF14` | Even digit count, odd count with Mod 10, or a 13-digit body / verified 14-digit GTIN. Bearer bars are omitted. |
| `39`, `39C`, `39S` | Code 39, Code 39 with Mod 43, or the standard alphabet. |
| `11`, `93`, `25I`, `25S`, `CODA` | Code 11, Code 93, Industrial or Standard 2 of 5, and Codabar. |
| `MSI`, `MSIC`, `PLESSEY`, `POST`, `PLANET` | MSI with optional Mod 10, Plessey and postal codes. |

The 2D commands are `QRCODE`, `DMATRIX`, `PDF417` and `AZTEC`. For example,
`AZTEC 10,10,0,3,0,0,0,0,0,"ABC123"` prints a single symbol at (10, 10)
with three-dot modules. Aztec supports quoted and byte-counted data, quarter
turns, reversed output, fixed compact/full layers and Runes. Menu symbols,
FLG(n) controls and multi-symbol output return explicit errors.

Use TSC's `\["]` for a double quote in a quoted field. A backslash
immediately before that escape remains literal, so `"A\\["]B"`
encodes the four bytes `41 5c 22 42`. At the end of a command, `"A\"`
encodes `A` and one backslash. Labelize also accepts the older `\"`
quote escape within data. At a physical line ending, `\"` can also mean
a data quote followed by a newline. Labelize keeps the multiline value
when its next unescaped quote closes the final field. Lookahead stops
before a `REM` comment or a `BITMAP`, `DOWNLOAD`, `AZTEC`, `PDF417` or `MPDF417`
command header. Use `\["]` for a data quote in multiline text. To mark
a trailing backslash explicitly before ambiguous input, put `REM` on a
line of its own after the field. [TSC Programming Manual](https://fs.tscprinters.com/system/files/31-0000001-00_tspl_tspl2_programming_3_0.pdf)

For `PDF417`, commas inside quoted data are literal. In the counted form,
the comma after `L<n>` separates the length from the payload. For example,
`L5,,ABCD` encodes the five bytes `,ABCD`. Use `P1` for PDF417 byte
compaction, including non-UTF-8 payloads. The rotation parameter of
`QRCODE` accepts 0, 90, 180 or 270 degrees clockwise. In manual QR input
use `!` between segments. In `B0005A!N,B!N0123` the first five bytes
are `A!N,B`, followed by four digits. `S0` through `S7` select a mask.

`BAR`, `BOX`, `CIRCLE`, `ELLIPSE` and `DIAGONAL` use dots. The optional
sixth `BOX` argument is the corner radius. `ERASE` clears earlier ink.
`REVERSE` inverts the region at print time. `DIRECTION 1,1` mirrors
the completed page horizontally. Omitting the mirror argument resets it.

Send `BITMAP x,y,width_bytes,height,mode,` immediately followed by
`width_bytes × height` bytes. Zero bits are ink. Mode 0 replaces both
ink and paper, mode 1 adds ink, and mode 2 toggles ink. If existing
artwork relies on transparent paper, use mode 1.

`DOWNLOAD F,"mark.png",123,` takes exactly 123 bytes after the comma.
Substitute the actual file size. Draw the stored image with
`PUTPNG 24,16,"mark.png"` or use `PUTPCX` for PCX and `PUTBMP` for BMP.
The preview is monochrome. Grayscale `PUTBMP` mode 8 and `MPDF417`
return errors. A case-sensitive lookup searches job-local D, F and E
in that order. `KILL F,"*.png"` clears matching files. No downloads
survive a separate render request. [TSC manual](https://fs.tscprinters.com/system/files/31-0000001-00_tspl_tspl2_programming_3_0.pdf#page=67)
and [TSPL baselines](TSPL_BASELINES.md) cover the reference cases.

## CPCL

`X`, `Y` and `XY` supply fixed coordinates. Omit the corresponding parameters
on subsequent fields, including binary graphic headers. Set an axis to `-1`
to resume explicit coordinates. `MOVE` applies to the page and `TEMP-MOVE`
to the next print. Positive vertical motion is up. Horizontal motion uses
whole bytes of native dots. The utility form `! U1` accepts these settings
and `PAGE-WIDTH`. `PERSIST ON` retains the unshifted buffer across sessions.
`PERSIST OFF` discards it.

`ROTATE` (short form `R`) turns scalable text counterclockwise about its
origin, including angles between quarter turns. It applies to scaled and
scale-to-fit commands. Ordinary `TEXT` and `VTEXT` retain their own directions.
Justification bounds select the available width independently of the field's
rotation.

CPCL sessions begin with a `!` header and finish with `PRINT` or `END`.
The header below declares a 480-dot height at the 203-dpi class; `PAGE-WIDTH`
sets 800 dots. At 8 dpmm the canvas is **100 × 60 mm**.

```cpcl playground width=100 height=60 dpmm=8
! 0 203 203 480 1
PAGE-WIDTH 800
TEXT 4 0 40 40 Hello, CPCL
LINE 40 110 440 110 3
FORM
PRINT
```

Use `! U1 SET-DATE 02-29-2024` and `! U1 SET-TIME 16:30:05` to set
the virtual clock before a label session. End a text or barcode field
with `!<DATE` or `!<TIME` to insert the current date or time.

`TEXT` (`T`), `VT`, `T90`, `T180` and `T270` rotate around the
specified point. For resident bitmaps `SETMAG` replaces the
magnification of the chosen size on each nonzero axis. `SETMAG 0 0`
restores the size defaults. `SETSP` adds a gap and `SETBOLD` adds
impressions to the right without moving the next character.
`LEFT`, `CENTER` and `RIGHT` follow the reading axis.

A `.TTF` or `.FNT` argument to `TEXT` takes width and height in dots.
`SCALE-TEXT` (`ST`, `VST`) takes point sizes. `SCALE-TO-FIT` (`STF`,
`VSTF`) stretches one line to the requested rectangle in the current
units. `ML` applies the selection to each line. The preview substitutes
local outlines for files installed on a device.
[Link-OS guide, pp. 142–161 and 190](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=142)

Use `FONT-GROUP 0 0 0 0 3 0 6` to offer three bitmap sizes. In
`TEXT FG 0 20 40 Organic green tea`, the group selects a size that
fits from x = 20 to the right boundary. `MULTILINE` uses a common
size for all rows. Definitions 0–9 persist within a job.

`CONCAT` and `VCONCAT` join up to 40 runs and 2024 bytes of data,
ending at `ENDCONCAT`. Offsets move each run across the reading
axis. The whole line is aligned together or omitted if it cannot
fit. The preview tries larger cells first and reduces additional
spacing down to the native pitch. For competing groups it reduces
the one that frees the most space. A printer can choose different
sizes or spacing. See [Link-OS sections 6.8 and 6.12](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=96).

```cpcl playground width=100 height=30 dpmm=8
! 0 203 203 240 1
PAGE-WIDTH 800
FONT-GROUP 0 0 0 0 3 0 6
TEXT FG 0 32 30 Organic green tea
CONCAT 32 120
7 1 12 MEMBER
ST Shop.CSF 30 30 0  12
ST Shop.CSF 16 16 4 .95
ENDCONCAT
PRINT
```

`CHAR-SET`, `COUNTRY` and `ENCODING` select display text decoding.
National substitutions apply after commands are parsed. `CHINA`,
`JAPAN` and `KOREA` use the GBK family. `JAPAN-S` uses Shift-JIS,
including single-byte kana, following section 8.3.4.3 of the
[Link-OS guide](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=204).
`BIG5`, `CP850`, `CP874`, `LATIN9` and UTF-8 Vietnamese text are
also supported. Proprietary `.DAT` mappings require printer resources.

Use `COUNTRY GB18030` or `ENCODING GB18030` for GB18030 text, including
four-byte characters. Use `UTF-8` with either command for UTF-8 input. For
example, `TEXT GBUNSG24.CPF 0 20 20 保温杯` selects 24-dot cells.
`GBUNSG16.CPF` selects 16-dot cells. Each new `!` session starts with the
default encoding. [Zebra mobile printer guide](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/product/zq310plus-zq320plus-ug-en.pdf)

Labelize previews these CPCL fonts and the TSPL `TSS`, `TST` and `TTT`
16/24-dot fonts with an embedded GNU Unifont subset. Han characters use a
full cell and ASCII uses half a cell. The 24-dot preview scales the 16-dot
outlines. Glyph shapes can differ from the fonts installed on the printer.

Code 128 accepts `128`, `128A`, `128B`, `128C` and `128E`. Use `UCCEAN128`
or `UCCEAN128E` for GS1. Printer bytes 128–134 select codewords 96–102,
and bytes 135–137 stand for NUL, LF and CR. Additional linear types include
`F39`, `F39C`, `93`, `CODABAR`, `NW7`, `NW7HEX`, `INDUST2OF5`,
`INDUST2OF5C`, `MSI`, `MSI10`, `MSI1010`, `MSI1110`, `PLESSEY`,
`POSTNET`, `PLUS2` and `PLUS5`.

`CODABAR16` adds a Mod 16 check before the stop letter. Both guard letters
count toward the sum. For example, `B CODABAR16 2 1 80 40 20 A123B` produces
the same bars as `B CODABAR 2 1 80 40 20 A1239B`.

For linear `BARCODE` (`B`) and `VBARCODE` (`VB`) commands the narrow width
is inclusive. With a 200 or 203 dpi header and 8 dpmm output, widths 0,
1 and 2 produce one-, two- and three-dot modules. At 24 dpmm the same
job uses three, six and nine output dots. With POSTNET the ratio code
gives the gap minus one printer dot, regardless of the current units.
A zero height or an unsupported ratio code suppresses the field.
`VB` reads upward from y. `CENTER` and `RIGHT` use the specified range
when the full symbol fits. Retail alignment includes the outer quiet zones.
[Zebra CPCL for Link-OS](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=41)
[GS1 General Specifications](https://ref.gs1.org/standards/genspecs/)

`BARCODE-TEXT 7 0 5` or `BT 7 0 5` adds one centered line in resident
font 7, size 0, five units beyond the bars. For scalable font commands
Labelize uses a local substitute at the requested x and y scales. The
setting carries across labels in a job until changed or disabled with
`BT OFF`. A bare `BT` keeps the built-in caption.

For retail symbols, use `EAN13`, `EAN8`, `UPCA` or `UPCE`. Append `2` or
`5` to the type and separate the supplement from the primary digits with
a space. For example, `B EAN132 2 1 120 40 40 4006381333931 03` prints
an EAN-13 with its supplied check digit and a two-digit supplement.
Keep leading zeros in the supplement. CPCL also accepts six digits for
EAN-8 and pads them on the left with a zero before computing the check.
Use six or seven digits for CPCL UPC-E.

Text, resident fonts, scalable text, multiline fields, several 1D/2D barcodes
and counted `EG`/`CG` graphics are supported. `VBARCODE QR` rotates the
symbol 90 degrees counterclockwise from `BARCODE QR`. A manual QR data line
such as `QM,N123,B0003a,b,AEND` keeps the comma in the three-byte segment.
Structured append uses a `D` header with two-digit position, total and
hexadecimal parity. The Rust parser's `with_explicit_qr_masks()` option
applies masks 0–7. The default preview chooses a mask automatically.

For Data Matrix, use
`B DATAMATRIX x y H scale S 200`, followed by the data and a separate
`ENDDATAMATRIX` line. Data lines are joined without line breaks. The default
module is six printer dots. `C` or `R` can select a fixed square size.
Use `G` to change the escape byte (default `_`). Supported escapes encode
literal bytes and ASCII controls. Legacy ECC, FNC1, structured append and
other function escapes return an error.

For `BOX` the last X dot is included and the last Y dot is excluded.
For `LINE` (`L`) both endpoints are included. In dot units thickness 0
prints one dot, 1 prints two and so on. `CENTER` and `RIGHT` apply to
the axis of a straight line. `INVERSE-LINE`, `IL`, `REVERSE-LINE` and
`RL` invert earlier ink. `IMAGE XOR` affects lines and prescaled text
until `IMAGE OR`, including across label sessions. `PATTERN` resets
to 100 per label. Values 0–106 affect boxes and ordinary axis-aligned
lines. Values other than 100 raise the pattern by one device dot.
CSF text hatching and printer-specific spill between patterns are not simulated.

`EG` and `CG` accept a width in bytes and a height in rows. Use hex
for `EG` and raw bytes for `CG`. `VEG` and `VCG` draw upwards from
the lower left. The long command names work too. `PCX`, `PCX90`,
`PCX180`, `PCX270` and `PCXMAG` accept inline one-plane, one-bit RLE
files. Rotation uses the top-left of the rotated image in the preview.
Stored format execution and printer-resident PCX files remain unsupported.
[Zebra CPCL guide](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf#page=89)
and [test corpus](TEST_CORPUS.md#cpcl-and-dpl).

## DPL

DPL formats start with the byte `0x02` (STX) followed by `L` and finish with
`E`. Coordinates normally use hundredths of an inch from a **bottom-left**
origin; `m` switches to tenths of a millimetre. Text records encode rotation,
font, scaling and row/column fields before their data.

Use the playground's **DPL showcase** sample for a complete runnable format.
For integrations, read a `.dpl` file as bytes and send it with
`Content-Type: application/dpl`. The visible characters `<STX>` are explanatory
notation, not a substitute for the actual control byte.

`<STX>A` sets the clock. Inside a record, `<STX>T` selects current-time
markers and `<STX>D` selects the adjusted date. Set the adjustment with
`tD`, `tW`, `tM` or `tY` for days, weeks, months or years. For example,
`tM0001` shifts January 31, 2024 to February 29 and leaves the original
date available for a packed-on field.

`C` and `R` set column and row offsets in the active units. Their physical
distance survives later `m` / `n` unit changes. A standalone `M` in the
format toggles reflection of subsequent records around each record's column.
Linear and matrix barcodes use the same bottom-left pivot for rotations 1–4.

System commands can precede the format. `<STX>KW` sets width (whole millimetres
in metric mode), `<STX>c` sets continuous length and `<STX>Kc` accepts
`LW`, `CL`, `STC` / `STE` / `STR`, `CO`, `RO` and `LRY` / `LRN`.
The numeric dimensions and offsets in `Kc` are hundredths of an inch.
`LRY` turns the finished page 180°. `<STX>M` specifies a sensing limit.

Each text record keeps its bottom-left origin when rotated. The body
and separator of resident fonts 0–8 depend on the printhead density.
The multipliers `A`–`Z` and `a`–`z` select 10–35 and 36–61 respectively.
Fonts 3–6 use capitals. `z` selects a plain zero for the remaining
bitmap fields in the format. Font 9 distinguishes the smooth font table
from scalable sizes specified directly in dots.
[DPL Programming Manual, Tables 8-8, 8-9 and Appendix C](https://www.id-integration.net/docs/Datamax/Datamax_Programming_CL2_88-2341-01_L.pdf#page=177)

Aztec records use `W1f` for delimiter-terminated data and `W1F` for
byte-counted data. Both put one ECI digit and three error-correction or size
digits before the payload. For example, after the position fields,
`00120000SO-00123` in a `W1F` record encodes `SO-00123`. The decimal
count `0012` covers the four option digits and the eight payload bytes.
Use the counted form when the payload contains the record terminator.
Set ECI to `0` for ordinary data. ECI mode `1` returns an explicit error.

For Code 128 (`E` or `e`), a leading `A`, `B` or `C` selects the subset.
Use `BABC` to encode the literal string `ABC`. The pairs `&A` through `&G`
select codewords 96–102. Without a selector or controls the preview keeps
automatic compaction. Type `Q` prints a 19-digit shipping case with a check
digit. Type `S` keeps the full random-weight record of 34 or more digits.
Other types include `I` (Codabar), `K` (MSI Plessey), `M`/`N` (two/five
supplement digits), `O` (Code 93), `p` (Postnet) and `W1G`/`W1g` (Code 11).
Type `K` accepts 1–14 digits and appends a Mod 10 check. A trailing `+`
requests a second check using Mod 11 over the digits and the first check.
For example, `246810+` encodes `24681068`. CPCL `MSI1110` applies the checks
in reverse order and encodes `246810` as `24681074`.

`W1d` takes raw QR data. In `W1D`, use uppercase `A` for automatic input
or `M` for comma-separated manual segments. Lowercase `a` decodes all the
data as hexadecimal byte pairs. Lowercase `m` decodes only binary and
Kanji data, keeping counts and other segments in ASCII. For example,
`Mm,N123,B00032CFF00` encodes the digits `123` followed by the three bytes
`2C FF 00`. Structured append and the Rust parser's
`with_explicit_qr_masks()` option work as in CPCL.

For linear barcodes the row is measured up from the bottom of the page.
The end of the bars includes any guard extension. Check offsets on records
that previously compensated for clipped bars at 90° or 270°. A complete eight-digit UPC-E in a `c` record must have a valid
number system and check, as in EPL `UE0` and TSPL `UPCE`.

Use `X` for lines, boxes, closed polygons (`P0010001` followed by
row/column pairs) and circles (`C0010001` followed by a four-digit
radius). The starting point of a circle is its center. Use rotation and
multipliers of 1 for polygons and circles. The fill field selects an
outline (000), solid ink (001) or a pattern (002–011). The preview
approximates the dot phase of each hatch.

To reuse artwork in RAM, send `<STX>IDFname` (native hexadecimal rows,
also `IDAF`), `<STX>IDbname` (BMP) or `<STX>IDpname` (PCX). Terminate
the header with CR and supply the file bytes. Recall its case-sensitive
name with a rotation-1 `Y` record, including across formats in that job.
The preview interprets uppercase `B` and `P` as 180° turns. `A1` toggles
overlapping ink. `A2` restores transparent drawing, the default on a
new label. Special opaque and inverse character modes are outside
this graphics preview. See [corpus provenance](TEST_CORPUS.md#cpcl-and-dpl).

## Unicode text

**Printer** is the default. It honors the job's encoding, font selections
and explicit links, including [international font aliases](#labelary-international-fonts).
Select **Unicode** under **Text mode** in the playground, use
`labelize convert product.zpl --text-mode unicode` or send a request to
`POST /convert?text_mode=unicode` to enable multilingual font fallback
for PNG and PDF. This leaves printer bytes, barcode data and graphics intact.

- Include `^CI28` for UTF-8 ZPL. In Unicode mode only, an ordinary text field
  without an explicit `^CI` can also use UTF-8 if the entire field decodes
  cleanly. Any explicit `^CI`, including `^CI0`, takes precedence.
- Use UTF-8 for EPL and DPL text. For TSPL, `CODEPAGE 936` still expects GBK.
  CPCL still accepts GB18030 through `COUNTRY` or `ENCODING`. Send original
  bytes for these encodings.

### How fonts are chosen

Labelize tries the selected and linked printer fonts first. When a glyph
is missing, **Auto** tries general [custom fonts](USAGE.md#custom-fonts) in registration
order. A locale such as `ja-JP` prioritizes the exact normalized BCP 47 tag,
then its parent `ja`, then untagged fonts. Registration order breaks ties.
Fonts tagged only for other locales are skipped. The final fallback is an
embedded GNU Unifont subset. A locale guides font choice and leaves the input
encoding unchanged.

Coverage depends on the available fonts. By default, a missing glyph keeps
the printer's blank space or replacement mark. Enable **Require all glyphs**
(`--strict-glyphs` or `strict_glyphs=true`) to fail the render with the
label number instead. Locale and strict checks require Unicode mode.

### Labelary international fonts

Use `^CI28` for UTF-8 and select a font with `^A` for one field or `^CF` for the
default. These are [Labelary extensions](https://labelary.com/faq.html#i18n).
On a physical printer, install and assign suitable fonts separately.

| Designator | Manifest family | Optional Noto pack | Example |
| --- | --- | --- | --- |
| `N` | `sans` | Noto Sans Regular | Cyrillic, Greek, Vietnamese |
| `J` | `cjk` | Noto Sans CJK JP Regular by default | Chinese, Japanese, Korean |
| `L` | `arabic` | Noto Sans Arabic Regular | Use `^PA,1,1` for bidirectional layout and shaping |

For Chinese, paste this ZPL into Labelary or Labelize, or save it as
`product.zpl` in UTF-8. `^CI28` specifies UTF-8. `^AJN,36,36` selects font J
in normal orientation with a height and width of 36 dots.

```zpl playground width=60 height=25 dpmm=8
^XA
^CI28
^FO20,20^AJN,36,36
^FD商品：保温杯^FS
^XZ
```

Use `labelize convert product.zpl`, send the bytes to `POST /convert` or keep
the playground in **Printer** mode. The ZPL selects the font directly.
With the optional pack configured, J uses Noto Sans CJK JP. Otherwise
the embedded bitmap font covers this example. To select J for subsequent
fields, use `^CFJ,36,36` before the first `^FO` and omit the per-field `^AJN`.

For a multilingual label, save this UTF-8 example as `international.zpl`.

```zpl
^XA^CI28
^FO24,24^ANN,36,36^FDМосква · Αθήνα · Việt Nam^FS
^FO24,90^AJN,36,36^FD商品番号 · 東京 · 서울^FS
^PA,1,1^FO24,156^ALN,40,40^FDمرحبا بالعالم^FS
^XZ
```

From a source checkout, prepare the pack once with Python 3. The script
downloads pinned upstream files and license notices, checks SHA-256 and
reuses verified files. Rendering only reads local files.

```sh
python3 tools/fonts/prepare_noto.py --regions all
labelize convert international.zpl --font-config output/noto/fonts.json
labelize serve --font-config output/noto/fonts.json
```

Omit `--regions` for the three base fonts (about 16.5 MiB). Add selected
variants with `--regions sc hk`, or all four with `--regions all` (about
79 MiB total). The JP face is the default because it most closely matched
Labelary in our shared Han glyph comparisons.

| Locale examples | Preferred `J` face in the full pack |
| --- | --- |
| Auto, `ja-JP`, unmatched tags | JP |
| `zh-Hans`, `zh-CN`, `zh-SG` | SC |
| `zh-Hant`, `zh-TW` | TC |
| `zh-HK`, `zh-MO`, `zh-Hant-HK`, `zh-Hant-MO` | HK |
| `ko`, `ko-KR` | KR |

To try the Simplified Chinese face in a running native service, start it
with the manifest above. In the playground choose **Unicode** and
**Simplified Chinese**, or use `POST /convert?text_mode=unicode&locale=zh-CN`.
The locale selects glyph variants for the same input characters. It leaves
the text and its encoding intact. Each server needs its own local fonts.

Explicit downloads, `^CW` remaps and font links take precedence in both modes.
Printer mode uses the untagged default of the requested family and its
built-in substitute. Unicode mode additionally supports regional variants
before the default and general fallbacks before the substitute. Selection
works per grapheme. Auto skips region-tagged family variants. Only fields
selecting that family use its fonts, so adding this pack leaves `^A0`
unchanged. Without a pack, `J` uses the embedded
East Asian bitmap subset and `N` and `L` use DejaVu Sans Mono. These
substitutes have different metrics and limited coverage, including no
Hangul syllables in the bitmap subset.

### Chinese and Japanese examples

Try each example at **60 × 25 mm, 8 dpmm**. Save the first four as UTF-8
files with the matching extension, or paste one into the playground and
select its language. For a Japanese version, replace `商品：保温杯 A123`
with `商品：マグカップ A123` and select **Japanese** (`ja`).

**ZPL**

```zpl
^XA^CI28^FO20,20^A0N,32,32^FD商品：保温杯 A123^FS^XZ
```

**EPL**

```epl
N
A20,20,0,4,1,1,N,"商品：保温杯 A123"
P1
```

**TSPL**

```tspl
SIZE 60 mm,25 mm
CODEPAGE UTF-8
CLS
TEXT 20,20,"3",0,1,1,"商品：保温杯 A123"
PRINT 1,1
```

**CPCL**

```cpcl
! 0 203 203 200 1
PAGE-WIDTH 480
ENCODING UTF-8
TEXT 4 0 20 20 商品：保温杯 A123
PRINT
```

**DPL** requires an STX byte and carriage returns. In a UTF-8 shell, create
`product.dpl` with this command.

```sh
printf '\002L\r141100000200010商品：保温杯 A123\rE\r' > product.dpl
```

## Choose the parser explicitly

| Surface | Selection |
| --- | --- |
| Playground | Format selector |
| CLI | File extension, or `--format zpl` (also `epl`, `tspl`, `cpcl`, `dpl`) |
| HTTP conversion | `Content-Type: application/zpl` and the equivalent for each language |
| HTTP validation/formatting | `?language=zpl` or another supported language |
| Rust / WASM | Explicit language option; see the platform tutorial |

Prefer explicit selection for files with unusual prefixes and binary payloads.
Do not switch languages to hide a parse error; consult the support reference
and reduce the failing label to the command that triggers it.

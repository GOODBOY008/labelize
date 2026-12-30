# Rendering Diff Thresholds

[Documentation index](README.md)

Use the [rendering reports](../testdata/diffs/README.md) for current
measurements, limits and images. This guide explains how each comparison
works and what can cause a difference. For input sources and capture
methods, see [test corpus](TEST_CORPUS.md).

## Reference Setup

### Carrier Labels (`testdata/labels/`) and Unit Tests (`testdata/unit/`)

| Parameter | Value |
|-----------|-------|
| Resolution | 8 dpmm (≈ 203 dpi) |
| Labelary request | 4.005 × 8.01 inches |
| Labelize canvas | 101.625 × 203.25 mm |
| Pixel dims | 813 × 1626 |
| Source | Labelary API `https://api.labelary.com/v1/printers/8dpmm/labels/4.005x8.01/0/` |

For ordinary ZPL in both directories, `default_options()` renders at
813 × 1626 and `LABELARY_LABEL_SIZE_IN` requests the same pixel dimensions
from Labelary. Other languages can use printer-dot canvases, sizes declared
in the job or the dimensions of the external reference. Check the
[unit report](../testdata/diffs/unit/README.md) for each case's canvas.

**Do not derive the request size from the mm values** (`101.625 / 25.4` in): Labelary
floor-rounds that 4.00197 × 8.00197 in request to a 812 × 1624 px canvas server-side.
Padding such a response up to 813 × 1626 shifts all content by (−1, −2) px relative to
a native render, which misaligned every `^POI` (inverted) label — e.g. the fedex family
frame lines and barcodes sat 2 px off, inflating `fedex_express` from 6.2 % to 11.3 %.
References fetched before this convention were re-fetched at the native size (all
`^POI` labels: bpost, brtit, canadapost, colissimo, fedex, fedex_express, fedex_ground,
mu_millimeters, purolator, ups, ups_import_control, ups_maxicode, ups_surepost,
usps_apo, usps_intl).

The [reference audit](../testdata/labelary/README.md) verified all
230 forward ZPL captures at the native size. New captures keep the
original dimensions and request bytes.

The [indirect Labelary comparisons](../testdata/labelary/comparisons/README.md)
use ZPL equivalents for both EPL carrier labels. Their percentages are
reported separately from the native limits below.

The EPL label `dpduk.epl` uses a reference rendered by the Go-based labelize
predecessor because Labelary does not support EPL. The `epl2_showcase.epl`
snippet (Table 1 bar code types, `b` 2-D bar codes, `GW`/`X`/`LS`/`LW`)
uses a renderer snapshot as its reference, so its tolerance only guards
against regressions in the covered EPL paths. Both captures are upright
image buffers. Only these comparisons disable page inversion. Tests render
the default printed pages separately and verify a 180° rotation.
For `dpduk`, the [Code 128 test](../tests/e2e_golden.rs) also decodes the
original capture and compares the printed bars and quiet zones dot for dot
after undoing the feed direction. The page tolerance only applies to the
page score. It cannot hide a mismatch in the barcode strip.
The [routing test](../testdata/layout-display/README.md#dpd-uk-routing-fields)
requires 16 separate characters before `Service` and five in `75T00`.
Each edge of the ink bounds must be within eight and four dots of the
Go capture respectively. The [ink count](../testdata/layout-display/README.md#dpd-uk-stroke-weight)
must stay within 10% of the original in each field. The regular face
had only 58% of the original ink. These checks run on both PNG modes
with the vector feature enabled.

### Forms and clock fields

The [unit report](../testdata/diffs/unit/README.md#zpl) compares every
`*_syntax_*` job with a Labelary response. ZPL jobs use their original
input. The other 11 jobs use [hand-written ZPL equivalents](../testdata/syntax-display/zpl-controls/)
and are indirect comparisons. A separate test measures the second EPL page.
The channel threshold is 32. Limits round up to five decimal places.
On these canvases one additional changed pixel exceeds the limit.
See the [measurements and interpretation notes](../testdata/syntax-display/README.md#labelary-comparison).

The [optional ZPL preview](../testdata/syntax-display/fields/) has separate
pixel limits against the same original Labelary PNGs. The four limits are
1,302, 2,667, 2,063 and 3,853 pixels for jobs 02 through 05. Each preview
must match an explicit layout exactly. Both modes must preserve the default
printer output on the four portable rewrites. These checks leave the
printer-mode limits unchanged.

Each page must also match a [native literal control](../testdata/syntax-display/local/)
from the previous build exactly, including antialiasing and dimensions.
The native check isolates variable substitution, print boundaries and
clock handling from differences in printer fonts.

### Layout and transforms

The [38 layout jobs](TEST_CORPUS.md#layout-and-transform-fixtures) have a
zero tolerance. Compare every dot, including whitespace, at native size.
The ZPL jobs use the 813 × 1626 Labelary canvas with antialiasing. The
other languages use binary masks. Each reference has a corresponding
[before and after measurement](../testdata/layout-display/README.md).
A render error has no pixel count. Decoder detections are reported separately.

### Labelary FAQ international text

The [17 FAQ fixtures](../testdata/labelary_i18n/README.md) retain the viewer
canvas for each job. Both dimensions must match. Each entry in
[cases.json](../testdata/labelary_i18n/cases.json) sets a maximum whole-page
difference and a minimum ink intersection over union (IoU). Compute IoU at
the original coordinates using pixels below 128 as ink. No alignment or
rescaling is applied. Both gates must pass. The [FAQ report](../testdata/diffs/labelary_i18n/README.md)
lists both measurements and their limits.

The Hebrew case needs a registered fallback for font 0. Its different
ascender places the text lower than Labelary's reference. A blank page
would differ by only 2.27% on this sample, so the ink check is essential.
The limits track the current substitutes and do not establish printer fidelity.

## Comparison rules

### Reverse encoding (`testdata/reverse/`)

All eight `golden_reverse_*` tests require **0% difference and identical dimensions**,
and also compare generated ZPL/TSPL bytes to committed snapshots. References are
Labelary captures of the generated ZPL, independently checked against the intended
thresholded raster. The TSPL test checks the same raster and verifies
its printer bytes separately. This comparison provides no evidence from
a physical TSPL printer.

The [reverse report](../testdata/diffs/reverse/README.md) links to each
comparison and pixel mask by target language. The [fixture guide](../testdata/reverse/README.md)
records source images, resolution and binarization thresholds.

### Forward rendering

ZPL comparisons use the default grayscale PNG preview. Monochrome printer
baselines use binary output. Ordinary comparisons count a pixel once if
any channel differs by more than 32 on a 0–255 scale. A zero limit under
this rule means no pixel exceeds that channel threshold. Fixed unit
references with a zero limit check every channel and the full canvas.
For preview quality, the mean absolute difference also reflects smaller
changes near antialiased edges.

## Per-Label Thresholds

The [carrier](../tests/golden/labels.rs) and [unit](../tests/golden/unit.rs)
registries supply the golden tests and reports. Cases marked `Fixed` use
the limits in [language_goldens.rs](../tests/common/language_goldens.rs).
Read the generated reports for each measurement and its effective limit.

| Result | Interpretation |
| --- | --- |
| PASS | The comparison met every applicable limit. |
| FAIL | At least one limit failed. Inspect the comparison and its mask. |
| REPORT ONLY | No golden threshold is configured. Review the measurement and image separately. Other tests can still check the same input. |

A whole-page percentage can hide a small but important error on a sparse
label. Use the mask to locate changes and check barcode payloads or text
placement directly. The notes below record fixture coverage and known
sources of differences. Reference provenance is in the [test corpus](TEST_CORPUS.md).

### Carrier labels · ZPL

[Measurements and limits](../testdata/diffs/labels/README.md#zpl)

| Fixture | Coverage and known differences |
| --- | --- |
| `amazon` | Font metrics |
| `amazonshipping` | DataMatrix in 4 orientations + ^FR + font metrics |
| `auspost` | QR code + font metrics |
| `bpost` | QR code + font metrics |
| `bring` | Bring capture with a `~DG` graphic and text |
| `brtit` | ^POI orientation + ~DG logo + font metrics |
| `bstc` | Carrier label |
| `canadapost` | QR code + font (PDF417 now matches reference) |
| `cjlogistics` | Adapted CJ Logistics template with rotated PDF417, Code 128 and missing CJK glyphs |
| `colissimo` | DataMatrix + font metrics |
| `correiosbr` | Adapted Correios template with Data Matrix, Z64 SEDEX logo and font metrics. Issue #78 covers the underscore in the `Recebedor:______` signature lines. |
| `correos` | QR code + font metrics |
| `dbs` | Font metrics |
| `dbschenker` | Font metrics (PDF417 now matches reference) |
| `dhl_express` | Centiro capture with mid-format `^LH`, a `^GFA` logo and text |
| `dhl_home_delivery` | ^GFA logo + font metrics |
| `dhlecommercetr` | The inverted 18×18 Data Matrix matches exactly. Remaining differences are outside the symbol. |
| `dhlpaket` | Font metrics |
| `dhlparcelit` | ~DG/^XG stored graphics + font metrics |
| `dhlparceluk` | Font metrics (rotated I/B pen-anchor offset fixed) |
| `dpdde` | Font metrics (PDF417 now matches reference) |
| `dpdpl` | Font metrics (R-block ^FB anchor now reserves the max_lines box like Labelary) |
| `evri` | QR code + font metrics |
| `fedex` | PDF417 compaction matches the reference. Font metrics still differ. |
| `fedex_express` | PDF417 compaction matches the reference. Font metrics still differ. |
| `fedex_ground` | PDF417 compaction matches the reference. Font metrics still differ. |
| `glscz` | Font metrics |
| `glsdk_return` | Both [36×36 Data Matrix symbols](DATAMATRIX.md#ecc-200-field-data) match Labelary pixel for pixel. Remaining differences are in text. |
| `icapaket` | Font metrics |
| `inpost` | Font metrics, including text overlapping the [pickup QR](RENDERING_NOTES.md#qr-error-correction-and-typeset-position). The full-label target is 2.3%. The isolated QR also has a separate pixel check. |
| `jcpenney` | Font metrics |
| `kmart` | Font metrics |
| `kuehnenagel_eselect` | Kuehne+Nagel capture with mid-format `^LH` and a 2.7 wide-to-narrow ratio in `^BY` for 2 of 5. Font metrics and `^GFA` graphics still differ. |
| `kuehnenagel_intl` | Kuehne+Nagel capture with `^GFA` logos and text |
| `labelary` | Font metrics + Code128 |
| `ontrac` | QR code + font metrics |
| `pnldpd` | Aztec + font metrics |
| `pocztex` | Font metrics |
| `porterbuddy` | Font metrics. Both [QR symbols](RENDERING_NOTES.md#qr-segmentation) match Labelary pixel for pixel. |
| `posteit` | Font metrics. Both [Data Matrix symbols](DATAMATRIX.md#ecc-200-field-data) match Labelary pixel for pixel. |
| `posten` | Font metrics |
| `postnl` | QR code + font metrics |
| `purolator` | DataMatrix + font metrics |
| `royalmail` | QR code + font metrics |
| `seur` | Font metrics (PDF417 now matches reference) |
| `shipping_sheet_demo` | Synthetic shipping sheet with an ASCII graphic, mode 3 MaxiCode, two Code 128 fields and four rotated Data Matrix fields |
| `swisspost` | Font metrics |
| `tnt_express` | Centiro capture with mid-format `^LH`, a `^GFA` logo and text |
| `ups` | MaxiCode + font metrics |
| `ups_import_control` | MaxiCode + font metrics |
| `ups_surepost` | MaxiCode + font metrics |
| `usps` | Font metrics + ® superscript glyph |
| `usps_apo` | Glyph weight and edge coverage after the rotated I/B pen anchor and glyph top adjustments in issue #64 |
| `usps_intl` | Font metrics (^POI rotated text) |
| `yodel` | QR code + font metrics |

### Carrier labels · EPL

[Measurements and limits](../testdata/diffs/labels/README.md#epl)

| Fixture | Coverage and known differences |
| --- | --- |
| `dpduk` | EPL reference from Go renderer |
| `epl2_showcase` | Renderer baseline with the ECC auto table from the EPL2 manual |

### Unit fixtures · ZPL

[Measurements and limits](../testdata/diffs/unit/README.md#zpl)

| Fixture | Coverage and known differences |
| --- | --- |
| `graphic_base64`, `graphic_reverse`, `graphic_recall_reverse` | Exact Labelary dots for raw, B64 and Z64 fields, inverted shapes and image recall. |
| `graphic_anchors`, `graphic_flags`, `graphic_rounding`, `graphic_white_mask` | Zero pixels above the ordinary 32-level channel threshold. Fine edge shading can differ. |
| `graphic_curves` | Thin oval edges at odd and even diameters. 52 of 1,321,938 pixels exceeded the channel threshold on the audited render. |
| `aztec_ec` | Aztec barcode encoding (correct symbol size, different internal patterns from rxing) |
| `aztec_ec_1_ec23` | Aztec encoder pattern differences (rxing vs Labelary), EC 23% |
| `aztec_ec_2_ec45` | Aztec encoder pattern differences, EC 45% |
| `aztec_ec_3_ec70` | Aztec encoder pattern differences, EC 70% |
| `aztec_ec_4_ec95` | Aztec encoder pattern differences, EC 95% |
| `barcode128_default_width` | Sub-pixel barcode bars |
| `barcode128_line` | Six-module interpretation line below the bars |
| `barcode128_line_above` | Six-module interpretation line above the bars |
| `barcode128_mode_a` | Sub-pixel positioning |
| `barcode128_mode_d` | Sub-pixel barcode bars |
| `barcode128_mode_n` | Sub-pixel positioning |
| `barcode128_mode_n_cba_sets` | Barcode set switching |
| `barcode128_mode_u` | Font metrics |
| `barcode128_rotated` | Sub-pixel positioning |
| `bitmap_font_advance` | The A–H rows `HHHHHHHHHH 0000000000` check cell advances at 1× (C=12, E=20, F=16, G=48, H=19 dots). E and H use plain zeros. Other fonts use dotted zeros. Substitute glyph shapes differ. |
| `bitmap_font_cells` | Width and height selection, fixed-cell advances and the magnification ceiling. The regular C and D substitutes have different outlines from Labelary. |
| `block_centering` | Automatic and explicit line endings, wraps, multiple spaces, spacing and a right-aligned control. Local tests pin the half-space shift independently of glyph shapes. |
| `cf_font_designator` | The first character selects font B. The first comma introduces the height. |
| `cf_font_no_orientation` | ^CF default font metrics |
| `cjk_font0_ci28` | With `^CI28`, font 0 advances through blank CJK glyphs like Labelary. See `tuning::FONT0_MISSING_GLYPH_ADVANCE_EM`. The Latin prefix has different font metrics. |
| `code128_invocations` | Literal escapes, functions, subset switches and shifts. Differences remain in the captions. |
| `code128_mode_d_fnc1` | Mode D hides FNC1 in the fitted interpretation line. |
| `cp850_hex_chars` | Code page 850 hex escapes |
| `datamatrix_dimensions` | [ECC 200 dimensions](DATAMATRIX.md#ecc-200-dimensions) and row-only capacity boundary |
| `dein_ticket_packliste` | Real German packing list with font-1 ^FB L/J text and font 0. Glyph shapes and edge coverage differ. |
| `dhlparceluk_dhl_text` | Font metrics |
| `dhlparceluk_ver` | Font metrics |
| `ean13` | Two-dot modules use compact mono digits below the bars and one evenly spaced row above them. |
| `ean8_upca` | EAN-8/UPC-A ^B8/^BU (bars pixel-perfect, module-centered interpretation font) |
| `ean_wide` | EAN-13, EAN-8 and UPC-A use OCR-B below bars with modules at least three dots wide. Differences remain at digit edges and guard tips. |
| `edi_triangle` | Sub-pixel positioning |
| `empty_barcodes` | Empty 2D barcode fields (QR/DM/MaxiCode skip, Aztec core) |
| `encodings_013` | Character encoding |
| `fb_bitmap_line_pitch` | Multiline `^FB` in A/C/D/E/F. A unit test checks the line pitch. Cell advances and zero dots match Labelary, with remaining differences in glyph shapes and ink widths. |
| `fb_single_line_overflow` | A long identifier wraps at character boundaries and overprints the last `^FB` line. Font metrics still differ. |
| `field_edges` | Exact masks for graphics and barcodes whose origins reach the left or top edge, including rotated clipping controls. |
| `field_parameters` | Independent Labelary capture for fonts 0/A, H/R/V and signed spacing. Font A magnifies its five-dot body before adding its natural gap. Geometry tests check glyph origins and displacements separately from substitute shapes and bearings. |
| `fo_lenient_coord` | ^FO coordinate parsing leniency |
| `font0_latin_ext_a` | Issue #65 covers Ă ă Đ đ Ţ ţ in the Roboto Condensed subset. Ș ș Ț ț Ħ ħ stay blank with calibrated advances on both sides. |
| `font0_symbols` | Issue #78 covers dashes, operators, `%`, braces, equal-size superscript `©` and `®`, and curly ASCII quotes. See `tuning::FONT0_INK_TARGETS`. Labelary advances all dashes by 0.9 × cell height. Roboto letter shapes still differ. |
| `font_p` | Bitmap font P (20x18 base, DejaVu Mono Bold substitute) |
| `font_q` | Bitmap font Q (28x24 base, DejaVu Mono Bold substitute) |
| `font_r` | Bitmap font R (35x31 base, DejaVu Mono Bold substitute) |
| `font_s` | Bitmap font S (40x35 base, DejaVu Mono Bold substitute) |
| `font_t` | Bitmap font T (48x42 base, DejaVu Mono Bold substitute) |
| `font_u` | Bitmap font U (59x53 base, DejaVu Mono Bold substitute) |
| `font_v` | Bitmap font V (80x71 base, DejaVu Mono Bold substitute) |
| `fractional_widths` | Exact wide and narrow runs for 48 ZPL fields at fractional `^BY` ratios |
| `gb_0_height` | Horizontal graphic box with zero height |
| `gb_0_width` | Vertical graphic box with zero width |
| `gb_normal` | Graphic box with nonzero width and height |
| `gb_rounded` | Rounding artefacts |
| `gd_default_params` | Sub-pixel diagonal |
| `gd_thick` | Diagonal rendering |
| `gd_thin_l` | Sub-pixel positioning |
| `gd_thin_r` | Sub-pixel positioning |
| `ge_ellipse` | The `^GE` ring matches. The Labelary rasterizer cap differs slightly. |
| `gs` | Graphic symbol font |
| `gs1_modes` | Shipping case, GTIN and SSCC checks with grouped and rotated captions |
| `implicit_field_end` | Both lines must print when only the first has `^FS`. The remaining differences come from font 0 outlines. |
| `inpost_qr` | Isolated InPost pickup code, version 3-Q |
| `linear_caption_cells` | Six-module cells, dashes and Code 39 asterisks, with separate above, below and rotated lines. Glyph edge pixels can differ. |
| `linear_captions` | Code 11 and Code 93 guards, checks, Codabar start/stop letters and Plessey ratios. Residual differences are in the digit and symbol outlines. |
| `linear_checks` | Interleaved 2 of 5 Mod 10 and Code 39 Mod 43 with captions and rotations |
| `linear_field_data` | Exact MSI check sequences, lowercase Plessey, explicit Codabar guards and Code 39 and 93 checks. |
| `lowercase_orientation` | Lowercase single-letter params (^FWr, ^BCr, ^A0r, ^FB c, y/n) — issue #104 |
| `lt_ls` | `^LT` and `^LS` also shift UPC-E. Residual differences are in text and caption edges. |
| `matrix_modes` | Exact QR and Aztec defaults, Runes and compact/full layers |
| `maxicode_default_mode2` | MaxiCode mode 2 module placement |
| `maxicode_mode3_bytes` | Labelary mode 3 reference with a space-padded postcode and three high bytes in the secondary message |
| `maxicode_mode4` | MaxiCode mode 4 module placement |
| `msi_ratio` | The 3:1 and 2:1 MSI bar patterns match Labelary. Differences remain in the captions. |
| `mu_dpi_conversion` | ^MU dpi conversion + font metrics |
| `mu_millimeters` | ^MU millimeter units + font metrics |
| `pdf417_basic` | PDF417 compaction matches the Labelary reference |
| `pdf417_modes` | Exact full and truncated symbols, explicit control bytes, quoted backslashes and binary data |
| `pdf417_shapes` | Exact row and column constraints, padding and omission of impossible symbols |
| `postal_captions` | POSTNET, PLANET and grouped Intelligent Mail text. Font edges and rounding at a boundary between four-state bar heights can differ. |
| `postal_plessey_widths` | Exact postal pitch and Plessey widths including the transition bar. |
| `postnl_qr` | Isolated PostNL QR |
| `print_mirror` | [Print mirror](RENDERING_NOTES.md#print-mirror) on the full label |
| `print_mirror_inverted` | [Print mirror](RENDERING_NOTES.md#print-mirror) with inverted orientation |
| `print_mirror_width` | [Print mirror](RENDERING_NOTES.md#print-mirror) with a declared print width |
| `qr_code_ft_manual` | Original typeset QR and graphic boxes match Labelary exactly |
| `qr_code_offset` | QR field offsets |
| `qr_ft_600` | Exact QR matrix and typeset position |
| `qr_ft_by100` | Typeset position independent of ^BY height |
| `qr_ft_test` | Exact QR matrix and typeset position |
| `qr_mask_selection` | [QR mask selection](RENDERING_NOTES.md#qr-mask-selection) for five isolated symbols |
| `retail_captions` | One- and two-dot EAN and UPC-A digits and above-bar supplements. Digit edges differ from the smoothed reference. |
| `retail_check_digits` | UPC-A and UPC-E printed check flags and below-bar extension digits. Small differences remain in glyph shapes and spacing. |
| `retail_databar` | Exact module placement for `^BR` variants 7–10 with and without linked components. |
| `retail_short_fields` | Exact EAN, UPC and supplement modules for short inputs and their full forms. |
| `return_qrcode` | Text rendering. QR symbol matches exactly. |
| `reverse` | Sub-pixel positioning |
| `reverse_qr` | Text rendering. Reversed QR symbol matches exactly. |
| `rotated_char_display` | Rotated fields and `^FB` blocks. Missing glyphs advance without ink for font 1 CJK and font 0 ĀŜƀ℀⁄. R-block anchors reserve the `max_lines` box. |
| `templating` | Font metrics |
| `text_auto_script` | Automatic origin, Arabic and mixed prices. Fallback outlines and shaping differ. |
| `text_bitmap_pivots` | Bitmap ascenders, bearings and the four rotated baselines |
| `text_box_direction` | Text box orientation and letter spacing with all three pen directions |
| `text_box_pitch` | Fractional text box pitch and partial last rows |
| `text_controls` | Hex escapes, literal backslashes and hard line boundaries |
| `text_default_axes` | Independent dimensions, bitmap rounding and named fonts |
| `text_fallback_default` | Metrics of the monospaced font 1 substitute for `^A1` |
| `text_fo_b` | Sub-pixel positioning |
| `text_fo_i` | Sub-pixel positioning |
| `text_fo_n` | Sub-pixel positioning |
| `text_fo_r` | Sub-pixel positioning |
| `text_ft_auto_pos` | Auto-position cursor |
| `text_ft_b` | Sub-pixel positioning |
| `text_ft_i` | Sub-pixel positioning |
| `text_ft_n` | Sub-pixel positioning |
| `text_ft_r` | Sub-pixel positioning |
| `text_indented_wrap` | Continuation width, repeated spaces and four alignments |
| `text_legacy_bytes` | National mappings, alternate code pages and substituted glyphs |
| `text_multiline` | Word-wrap boundaries |
| `text_named_ocr` | OCR aliases and missing lowercase cells |
| `text_proportional_cells` | Proportional P–V advance tables with substitute outlines |
| `text_reverse_breaks` | Reverse wrapping and explicit paragraph breaks |
| `text_rotation_blocks` | Rotated line slots, origin and typeset baseline |
| `thick_rotated_fb_text` | Alpha blending on rotated `^FB` font 0 glyph edges |
| `upce` | UPC-E `^B9` uses 13-dot guards, both number systems and binary mono or OCR-B digits. Labelary smooths digit edges. |
| `upce_compression` | Each short and long UPC-E pair has identical modules. All pixels must match the reference. |
| `ups_maxicode` | MaxiCode + font metrics |
| `usps_priority_mail` | Font metrics (^FB centered) |
| `usps_test_merchant` | Font metrics |
| `zpl_b0_alias` | ^B0 Aztec alias, two orientations |
| `zpl_binary_graphics` | Counted raw bytes, including command prefixes and whitespace |
| `zpl_extended_barcodes` | Code 93, Industrial and Standard 2 of 5, Codabar, MicroPDF417 and POSTNET against Labelary |
| `zpl_image_recall` | Repeated ^IM recalls and ^XG magnification |
| `zpl_image_save` | Completed-label ^IS snapshot and ^IL overlay |
| `zpl_named_font` | Direct ^A@ at the requested size. The separate ^A0 fallback capture retains its 0.5% limit. |
| `zpl_saved_image_edges` | Mirrored page edges in saved bitmaps loaded and placed on odd-width paper |
| `zpl_saved_image_move` | ^IM recall of a saved bitmap at a field origin |
| `zpl_spec_by_defaults` | Labelary capture for Code 39 module width, ratio and height defaults |
| `zpl_spec_field_reverse` | Labelary capture for field XOR and reset under a shifted label home |

### Unit fixtures · EPL

[Measurements and limits](../testdata/diffs/unit/README.md#epl)

| Fixture | Coverage and known differences |
| --- | --- |
| `epl_graphic_axes`, `epl_graphic_files` | Exact dot masks for axis endpoints, overlap, PCX downloads, padding, clipping and recall. |
| `epl_spec_gw` | Independent dot rows for a counted raw graphic and following marker |
| `epl_spec_line_order` | Analytical mask of overlapping black, white and XOR rectangles |
| `epl_text_cells` | Local monochrome snapshot of pitch, turns and reverse text |
| `epl_text_columns` | Local monochrome snapshot of Asian columns, spacing, rotation and reverse |
| `epl_text_pages` | Local monochrome snapshot of national rows and Asian matrices |

### Unit fixtures · TSPL

[Measurements and limits](../testdata/diffs/unit/README.md#tspl)

| Fixture | Coverage and known differences |
| --- | --- |
| `tspl_graphic_modes`, `tspl_graphic_mirror`, `tspl_graphic_files` | Exact masks on the declared media for bitmap composition, page reflection and three download formats. |
| `tspl_bitmap_hex` | Independent 32×8 stripe grid reproducing issue #108. See [TSPL baselines](TSPL_BASELINES.md). |
| `tspl_bitmap_manual` | Independent 16×16 transcription of the TSC manual cell grid. See [TSPL baselines](TSPL_BASELINES.md). |
| `tspl_graphics` | Renderer snapshot on a 608×400 canvas |
| `tspl_graphics_doc_style` | Renderer snapshot for compound PDF417 options on a 608×400 canvas |
| `tspl_real_drybox` | Labelixa capture with open questions about `REVERSE` and magnified text |
| `tspl_real_probe_full` | Labelixa skips the `REVERSE` band (about 2.4 percentage points). See [TSPL baselines](TSPL_BASELINES.md) for the vertical multiplier issue. |
| `tspl_real_probe_text` | labelixa reference (filament-db probe) |
| `tspl_real_sklad` | Labelixa capture with literal `${placeholder}` text |
| `tspl_real_te210` | Labelixa skips ITF14. Labelize prints the symbol and the complete 14-digit caption including the calculated check digit. |
| `tspl_shipping` | Renderer snapshot on an 812×480 canvas |
| `tspl_spec_direction_0` | Analytical 41×27 dot mask for the offset mark rotated 180° |
| `tspl_spec_direction_1` | Analytical 41×27 dot mask for the upright offset mark |
| `tspl_spec_regions` | Analytical 36×24 dot mask for a bar, erased hole and overlapping reverse region |
| `tspl_text_blocks` | Local monochrome snapshot of emulated fonts, bounded lines and shrink |
| `tspl_text_pages` | Local monochrome snapshot of national pages and CJK matrices |
| `tspl_text_styles` | Renderer snapshot on an 813×407 canvas |

### Unit fixtures · CPCL

[Measurements and limits](../testdata/diffs/unit/README.md#cpcl)

| Fixture | Coverage and known differences |
| --- | --- |
| `cpcl_graphic_axes`, `cpcl_graphic_layout`, `cpcl_graphic_patterns` | Exact masks for endpoint order, vertical and horizontal justification, overlay order and patterned strokes. |
| `cpcl_graphic_vertical`, `cpcl_graphic_pcx` | Exact masks for vertical data, counted separators, rotation and magnification. |
| `cpcl_2d_graphics` | Renderer baseline on a 576×480 header-defined canvas. Labelixa skips QR/PDF-417/Aztec/EG/ML. |
| `cpcl_manual_examples` | Labelixa capture with differences in substitute glyph shapes and barcode geometry |
| `cpcl_real_asset_tag` | labelixa reference (Labelixa/thermal-printer-examples corpus, MIT) |
| `cpcl_real_receipt` | Labelixa capture with a text block and Code 128 |
| `cpcl_real_route_label` | Labelixa capture with `TEXT270`, `BOX` and Code 128 |
| `cpcl_shipping` | Labelixa capture with magnified font 5 and barcode caption spacing |
| `cpcl_spec_cg` | Independent 56×32 dot mask for counted raw graphics and the following marker |
| `cpcl_spec_diagonals` | Independent row spans for ascending and descending 45° strokes, including their endpoints |
| `cpcl_spec_eg` | Same 56×32 dot mask with hexadecimal graphics |
| `cpcl_spec_inverse_order` | Independent dot mask for line geometry and inversion in command order |
| `cpcl_text_cells` | Local monochrome snapshot of bitmap, multiline and vertical text |
| `cpcl_text_fit` | Local monochrome snapshot of fitted, rotated and multiline outlines |
| `cpcl_text_groups` | Local monochrome snapshot of automatic size selection and mixed-font lines |
| `cpcl_text_pages` | Local monochrome snapshot of country selection, substitutions and UTF-8 |

### Unit fixtures · DPL

[Measurements and limits](../testdata/diffs/unit/README.md#dpl)

| Fixture | Coverage and known differences |
| --- | --- |
| `dpl_graphic_circles`, `dpl_graphic_paths`, `dpl_graphic_xor`, `dpl_graphic_files` | Exact masks for bottom-up coordinates, fills, exclusive OR and recalled files. See [the construction notes](TEST_CORPUS.md#graphics-and-image-fixtures). |
| `dpl_2d_graphics` | Renderer baseline for QR, Data Matrix, PDF-417, MaxiCode and Aztec |
| `dpl_real_manual_component` | Appendix B component at 300 dpi. Code 39 is 300 dots high in both renders. The preview uses 3-dot narrow bars for a 2-dot request. |
| `dpl_real_manual_order` | Appendix B order at 300 dpi. The top barcode has 98 visible rows. Residual differences include bar widths, smooth font metrics and overlapping fields. |
| `dpl_shipping` | Renderer baseline on the 812×1624 unit canvas |
| `dpl_spec_offsets` | Analytical coordinates for lower-left metric and imperial placements |
| `dpl_spec_recall` | Original artwork with repeated rows, magnification and right-edge clipping |
| `dpl_text_cells` | Local monochrome snapshot of cell size, separator and rotation |
| `dpl_text_styles` | Renderer baseline for fonts 0–9, rotations, scalable sizes and C/R offsets |

## Known Limitations

### MaxiCode (ups, ups_surepost, ups_import_control)

MaxiCode has a fixed physical footprint. The symbol occupies 200 × 193 dots
at 8 dots/mm and 300 × 289 dots at 12 dots/mm. ZPL fields use staggered
hexagons and three concentric rings. Keeping the symbol binary in PNG previews
introduces edge differences against Labelary's grayscale preview. The isolated
symbol also has a 0.30% regression ceiling for equivalent output settings.
[MaxiCode fixture and measurements](RENDERING_NOTES.md#maxicode)

In ZPL character sets 0–13 and 27, MaxiCode uses the original field bytes
after `^FH` expansion. In UTF-8 (`^CI28`), Labelary encodes Latin-1 message
characters and skips unrepresentable ones. For example, `A_EF_BF_BDB` decodes
to five bytes under `^CI0` and to `AB` under `^CI28`. Structured fields still
require a valid service class, country and postal code.

### PDF417 (fedex, fedex_express, fedex_ground, dbschenker, dpdde, seur, tnt_express)
The PDF417 pipeline (`src/barcodes/pdf417_encoding.rs`) reproduces the reference
renderer's compaction segment-for-segment: ISO/IEC 15438 text sub-mode switching,
numeric compaction for medium digit runs, byte-run absorption of short blocks, and
the exact descriptor/padding/RS-ECC assembly (verified codeword-identical on the
fedex secondary-message symbol and byte-identical on `pdf417_basic`). Residual
diff on these labels is the font-metrics floor, not the barcode. The automatic
column count for `^B7` without a `columns` parameter is the classic near-cubic
sqrt rule and can still differ from the reference on auto-sized symbols.

### Aztec (aztec_ec, pnldpd)
The `rxing` crate's Aztec writer produces proper Aztec codes. Minor differences
stem from error correction level defaults and symbol sizing when the ZPL
parameters leave the size open.

### DataMatrix (purolator)
The `datamatrix` crate produces a spec-correct ECC 200 symbol (no quiet zone,
matching Labelary) at the same size and position as the reference. Pixel
comparison shows the interior module pattern is still largely mismatched —
confirmed by inspection to be a genuine bit-level difference, not a rendering
bug (no rotation, mirroring, or size mismatch). ECC 200 leaves the encodation
mode (ASCII/C40/text/base256) selection open when multiple paths are equally
efficient for a given input; the `datamatrix` crate and Labelary's encoder
resolve that ambiguity differently, producing different but equally valid
codeword sequences for the same data.

### Font Rendering
Labelize renders [ZPL font 0](LANGUAGES.md#zpl-font-0) with per-character
Roboto Flex outlines for ASCII letters and digits. Roboto Condensed Bold
supplies the original 279-codepoint map, remaining glyphs, and 2701-unit
vertical span used by the calibrated advances. Below 20 dots, Flex capitals and digits align to whole dot
rows. Lowercase retains its calibrated position. The small-type probe used
65 text lines from 10 to 20 dots. Two carrier samples have footer text
overlapping a QR code, so the fixed barcode checks also cover this adjustment. Compare whole lines at the original dot positions. Resizing or
aligning glyphs independently hides spacing and baseline differences.

The optional, separately licensed Helvetica Neue Condensed Bold face is
excluded from the default golden tests. The [font notices](../THIRD_PARTY_LICENSES.md)
document how to reproduce both embedded subsets.

### GFA Graphics
Embedded `^GFA` hex graphics are decoded and rasterised accurately. Remaining
differences (< 2 %) are primarily from anti-aliasing at logo edges and slight
coordinate rounding.

### Stored Graphics (dhlparcelit, brtit)
`~DG` downloads and `^XG` recalls render correctly. The remaining difference on
`dhlparcelit` comes from font metrics. The rotated I/B pen-anchor offset that used to
dominate its ^A0I text was fixed (see `tuning::ROTATED_ADVANCE_OFFSET`). The
`^XG.GRF` (unnamed recall) does not match the stored `CMR.GRF` key — both our
implementation and Labelary skip it.

### Single-line field-block overflow

`fb_single_line_overflow` isolates the `C2PQQ…` shipping-label header with
`^A0,60,0^FB400,1,0,L,0`. Its independent Labelary reference was fetched on
2026-10-28 using the standard 8 dpmm, 4.005 × 8.01 inch endpoint. Labelary
breaks the oversized identifier at character boundaries and overlays the
wrapped lines in the final line slot, as required for overflow by the
[Zebra ^FB reference](https://docs.zebra.com/us/en/printers/software/zpl-pg/c-zpl-zpl-commands/r-zpl-fb.html).
The full-canvas diff fell from 1.36% to 0.12%. The renderer regression also
checks the header's 420 × 80 pixel region directly (29.04% → 4.88%, ceiling
8%) so blank surrounding pixels cannot hide a broken header.

## Updating References

`datamatrix_dimensions` uses a **0.0%** tolerance against its independent
Labelary reference. It covers ECC200 rectangular size constraints and the
row-only capacity boundary; see [DataMatrix dimensions](DATAMATRIX.md#ecc-200-dimensions).

`qr_mask_selection` has a **0.0%** tolerance against an independent Labelary
reference for five isolated EC-H Byte cases. See [QR mask selection](RENDERING_NOTES.md#qr-mask-selection).

The `print_mirror`, `print_mirror_width`, and `print_mirror_inverted` fixtures
have a strict pixel-for-pixel check in `tests/unit_print_mirror.rs` in addition
to the golden suite. Their independent Labelary references and measured
coordinate expectations are documented in [Print mirror](RENDERING_NOTES.md#print-mirror).

Use the [ZPL bootstrap procedure](TESTING.md#raster-goldens) for missing
ordinary captures. Keep existing reference images and independent captures
intact during report generation. Review intentional changes using the
fixture-specific instructions in [test corpus](TEST_CORPUS.md).

## Running the Diff Report

```sh
cargo test --test e2e_diff_report -- --nocapture
cargo test --test e2e_golden
```

Inspect the [reports](../testdata/diffs/README.md) or open the local
`output/diffs/<suite>.html` viewer. See [testing](TESTING.md#raster-goldens)
for single-suite commands and the artifact review workflow.

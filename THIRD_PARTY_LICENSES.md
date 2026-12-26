# Third-party licenses

## libzint MaxiCode implementation

Parts of `src/barcodes/maxicode.rs`, including character tables, Reed-Solomon
encoding and text-compaction logic, are adapted from libzint.

Copyright (C) 2010-2026 Robin Stuart <rstuart114@gmail.com>

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice,
   this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.
3. Neither the name of the project nor the names of its contributors may be
   used to endorse or promote products derived from this software without
   specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.

SPDX-License-Identifier: BSD-3-Clause

## OCR-B digits for EAN and UPC

Large EAN and UPC captions use the ten digits from Matthew Skala’s
[OCR-B 0.3.1](https://tsukurimashou.org/ocr.php.en), based on Norbert
Schwarz’s Metafont definitions. The [original README](https://ctan.org/tex-archive/fonts/ocr-b)
allows use, modification and distribution. Skala describes the conversion and
his contributions in the [OCR-B section of the documentation](https://tsukurimashou.org/ocr.pdf#page=4).

Labelize removes hinting and layout features, keeps the original attribution
and renames the subset for PDF embedding. The following commands reproduce
`src/assets/fonts/OcrBDigits.ttf` using fontTools 4.60.2. The script verifies
the SHA-256 digest of the source TrueType file.

```sh
curl -fL https://tsukurimashou.org/files/ocr-0.3.1.zip -o ocr-0.3.1.zip
python3 tools/fonts/subset_ocrb.py ocr-0.3.1.zip
```

## Roboto Flex (font 0 letters and digits)

Copyright 2017 The Roboto Flex Project Authors (https://github.com/TypeNetwork/Roboto-Flex).
[Roboto Flex 3.200](https://github.com/google/fonts/tree/8426394c2031cb9b07b7e4ffe6fd3953fcf9db08/ofl/robotoflex)
is distributed under the [SIL Open Font License 1.1](licenses/Roboto-Flex-OFL.txt).

`src/assets/fonts/RobotoFlexFont0.ttf` is a static subset for ASCII letters
and digits. Labelize sets `wght=675`, `wdth=60` and `opsz=34`, leaves the other
axes at their defaults and applies per-character calibration to the outlines.
The subset also includes the full OFL notice and adjusts nominal advances
for word spacing in PDF viewers. The optional Helvetica Neue Condensed
Bold calibration ships without a commercial font file or license.
To reproduce the subset from the repository root, run

```sh
base=https://raw.githubusercontent.com/google/fonts/8426394c2031cb9b07b7e4ffe6fd3953fcf9db08/ofl/robotoflex
curl -fgL "$base/RobotoFlex[GRAD,XOPQ,XTRA,YOPQ,YTAS,YTDE,YTFI,YTLC,YTUC,opsz,slnt,wdth,wght].ttf" -o RobotoFlex.ttf
uv run --with fonttools==4.68.0 python tools/fonts/subset_roboto_flex.py RobotoFlex.ttf
```

Release archives and the npm package include `Roboto-Flex-OFL.txt`.
The Android AAR includes `assets/labelize/licenses/Roboto-Flex-OFL.txt`,
the container includes `/usr/share/doc/labelize/Roboto-Flex-OFL.txt` and
the playground embeds the notice under About Labelize (`/#roboto-flex-license`).

## Roboto Condensed (font 0 spacing and fallback)

`src/assets/fonts/RobotoCondensedBoldFont0.ttf` derives from the hinted
static Roboto Condensed Bold face in [Roboto 3.008](https://github.com/googlefonts/roboto-3-classic/releases/tag/v3.008).
Copyright 2011 Google Inc. All Rights Reserved.
The release archive and font metadata specify [Apache License 2.0](licenses/Roboto-Condensed-Apache2.txt).
The distribution archives, npm package, Android AAR and container include
this notice. The playground embeds it under About Labelize.

Labelize subsets the face to the previous 279 Unicode mappings, including
the Latin Extended-A characters from issue #65. It keeps the calibrated
`hhea` ascent and descent (2146 and −555) so the renderer's scale, baseline
and per-character spacing corrections remain valid. The font's description
records these changes. To reproduce the asset from the repository root, run

```sh
curl -fLO https://github.com/googlefonts/roboto-3-classic/releases/download/v3.008/Roboto_v3.008.zip
uv run --with fonttools==4.68.0 python tools/fonts/subset_roboto.py Roboto_v3.008.zip
```

The script verifies the source face's SHA-256 and checks the archive's
license against the included copy before generating the embedded font.

It replaces the previous `HelveticaBoldCondensedCustom.ttf`, which traced back
to Adobe's proprietary Helvetica Condensed Bold (vendor `ADBE` copyright
string preserved in its name table) and had no redistributable license.

## DejaVu Sans Mono / DejaVu Sans Mono Bold (barcode interpretation lines, bitmap font substitutes)

`src/assets/fonts/DejaVuSansMono.ttf` and `src/assets/fonts/DejaVuSansMonoBold.ttf`
are unmodified DejaVu fonts v2.37. The DejaVu changes are in public domain; the
underlying Bitstream Vera portions are (c) 2003 Bitstream, Inc. and may be
bundled with software free of charge provided the copyright, trademark and
permission notices accompany the copies — see the full license text embedded
in the font files, reproduced in `licenses/DejaVu-BitstreamVera.txt`. The fonts
are shipped unmodified and are not sold standalone, satisfying the license's
renaming and bundling conditions.

## ZPL GS font (`^GS` graphic symbol)

`src/assets/fonts/ZplGSCustom.ttf` is a 9-glyph FontForge-generated TrueType
font (only space and `E` are cmap-mapped) received from the ingridhq/zebrash
project (MIT) and carried over when this engine was extracted. Its name table
carries no copyright string and its exact upstream origin is not documented by
zebrash; the FontForge `FFTM` table and empty metadata indicate a generated
font rather than an extraction from a commercial typeface (extraction keeps
vendor metadata, as the removed Adobe Helvetica file demonstrated). Treated as
distributable via zebrash's MIT license; if provenance concerns arise, the
glyphs can be redrawn from scratch against the Labelary reference without
affecting the renderer.

## East Asian bitmap font substitute

`src/assets/fonts/EastAsianBitmap.otf.zlib` contains a renamed subset of GNU
Unifont 16.0.04. Labelize distributes it under the SIL Open Font License 1.1.
The subset includes the upstream copyright and the full OFL in its OpenType
metadata. The release archives and npm package contain `Unifont-OFL.txt`.
In the Android AAR the notice is at `assets/labelize/licenses/Unifont-OFL.txt`,
and in the Docker image at `/usr/share/doc/labelize/Unifont-OFL.txt`.
The playground serves the same notice under About Labelize → GNU Unifont
(`/#unifont-license`). All copies come from
[licenses/Unifont-OFL.txt](licenses/Unifont-OFL.txt).

The same outlines are embedded on all targets. Named Chinese bitmap fonts
use a full cell for Han and a half cell for ASCII. The subset covers the BMP
unified ideographs, Extension A, compatibility ideographs, Latin-1, common
punctuation, kana, Bopomofo, and half/full-width forms. It also includes
CP936 symbols and the previous DejaVu Sans Mono repertoire. The supplementary
mathematical letters and digits come from Unifont Upper. The private-use
Cyrillic Be variant at U+F6C5 uses the standard Be outline. Glyph shapes follow Unifont's 16-dot design, scaled
for 24-dot cells. Individual device fonts can have different outlines,
regional glyph forms, and character coverage. See Zebra's
[ZQ310 Plus / ZQ320 Plus User Guide, “Printing in Chinese Fonts”](https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/product/zq310plus-zq320plus-ug-en.pdf).

To reproduce the subset, run the following from the repository root. The
script verifies each upstream SHA-256 before subsetting.

```sh
curl -fLO https://unifoundry.com/pub/unifont/unifont-16.0.04/font-builds/unifont-16.0.04.otf
curl -fLO https://unifoundry.com/pub/unifont/unifont-16.0.04/font-builds/unifont_upper-16.0.04.otf
uv run --with fonttools==4.68.0 python tools/fonts/subset_east_asian.py unifont-16.0.04.otf unifont_upper-16.0.04.otf
```

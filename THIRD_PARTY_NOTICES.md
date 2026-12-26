# Source attribution

## Labelize Studio printer templates

The expression syntax, field encodings and validation rules in `src/template/`
follow Labelize Studio's template format, copyright © 2025 gongzhongqiang,
distributed under the [MIT license](LICENSE). The shared fixtures include
Studio exports and the independently captured native printer jobs.
[Studio source](https://github.com/GOODBOY008/labelize-studio) · [Fixture provenance](testdata/templates/README.md)

## Font 0

Labelize uses Roboto Flex 3.200 for ASCII letters and digits and Roboto
Condensed Bold 3.008 for spacing and the other supported characters.
See [font sources and modifications](THIRD_PARTY_LICENSES.md#roboto-flex-font-0-letters-and-digits),
[Roboto Flex OFL](licenses/Roboto-Flex-OFL.txt) and
[Roboto Condensed Apache License](licenses/Roboto-Condensed-Apache2.txt).

## EAN and UPC digits

The embedded [OCR-B digit subset](THIRD_PARTY_LICENSES.md#ocr-b-digits-for-ean-and-upc)
comes from Matthew Skala’s OCR 0.3.1 package and Norbert Schwarz’s Metafont
definitions. It supplies the large digits printed below EAN and UPC symbols.

## Legacy Data Matrix ECC 000-140

`src/barcodes/datamatrix_legacy.rs` is adapted from David Block's QR Atelier
Legacy encoder and placement generator, commit
`432aa76de2116adc055062f91ef622f4dc9568cb`:
https://github.com/Streetblock/QR-Atelier/tree/432aa76de2116adc055062f91ef622f4dc9568cb

Copyright 2026 David Block. The original implementation offers MIT OR
Apache-2.0; this Rust adaptation uses the MIT option. The full MIT notice is
retained in `licenses/QR-Atelier-MIT.txt`, and the source file identifies its
origin and adaptation. This attribution applies to the listed implementation,
not ownership of the underlying standard, mathematical rules or reference data.

See [Legacy DataMatrix](docs/DATAMATRIX.md#legacy-ecc-000-140) for the historical norm sources and the distinction
between norm-derived tests, recorded printer examples and same-author port tests.
The implementation has not received independent overall verification.

## Additional barcode encoders

The MaxiCode lattice, hexagon proportions and finder dimensions in
`src/barcodes/maxicode/geometry.rs` were checked against OkapiBarcode's
MaxiCode and Hexagon classes, copyright 2014–2015 Robin Stuart and Daniel
Gredler, published under Apache License 2.0.
[MaxiCode](https://github.com/woo-j/OkapiBarcode/blob/master/src/main/java/uk/org/okapibarcode/backend/MaxiCode.java) · [Hexagon](https://github.com/woo-j/OkapiBarcode/blob/master/src/main/java/uk/org/okapibarcode/graphics/Hexagon.java) · [License text](licenses/Roboto-Condensed-Apache2.txt)

Labelize uses the MIT-licensed [anyd encoders](https://github.com/KarpelesLab/anydcode) and [BWIPP's Rust port](https://github.com/erdzan12/bwipp-rs) for linear, stacked and composite barcodes. The Code 49 numeric compaction and symbol checks follow the [Zint reference implementation](https://github.com/zint/zint/blob/master/backend/code49.c). The framing for TCIF Linked Code 39 follows the [published symbology](https://patents.google.com/patent/US20010045461A1/en). The existing Zint BSD notice is in [Third-party licenses](THIRD_PARTY_LICENSES.md).

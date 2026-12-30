# Studio printer template interoperability fixtures

Each `printers/shipping.tpl.*` file is a Studio export for 100 × 50 mm media
at 8 dots/mm. The DPL resource is Studio’s `shipping-logo.tpl.dpl`, which
downloads a binary, one-bit BMP before printing the variable fields.
The two JSON records supply the same order number to visible text, Code 128
and QR. They exercise leading zeros, quotes, a backslash, printer command
delimiters, and literal double braces in the product description.

The templates come from Labelize Studio’s [MIT-licensed examples](LICENSE-Studio).
The ZPL file matches the published shipping template at Studio commit
`15afc493`. The other four exports came from its `codex/multilanguage-templates`
development checkout based on that revision. The ten expected printer jobs
were captured from the Studio Java filler during initial compatibility testing.
[Studio source revision](https://github.com/GOODBOY008/labelize-studio/tree/15afc4930cca83145a8a9cca88aa1746c74f7869)

`utf8.tpl.tspl` and `utf8.tpl.cpcl` were exported at 8 dots/mm with Studio’s
`labelize-printer-daemon export-template`. They use the same shipping design
with `version` set to 4 and `samples` set to [the Chinese order](utf8.json).
The `printer_profiles` entries select `encoding: "utf-8"` and fonts
`TSS24.BF2` for TSPL and `GBUNSG24.CPF` for CPCL. Their acceptance test checks
the native UTF-8 bytes, the three distinct printed glyphs for 保温杯, and the
searchable product name in a vector PDF.

## Verify the fixtures

`printers/first.*` and `printers/second.*` are the expected native printer jobs.
Rust tests fill one loaded template with both records and compare every byte
against those files. The CLI tests render each job at 8 and
12 dots/mm, compare PNG and vector PDF output with ordinary conversion, extract
the visible text, and independently scan Code 128 and QR from the PNGs.

The original EPL export uses a 203 dpi layout. At 300 dpi the font 1 cell
advances 12 dots instead of 8. With 3× magnification, the second product
runs from x=32 to x=644, across the QR at x=584. The test still compares
each original job and preview at both resolutions, including Code 128.
For the overlapping QR it also renders a copy with the symbol at x=680,
checks that the product accounts for every changed module pixel, and
scans both codes on that copy. This preserves the byte offsets, data,
scale and 800-dot width. Neither captured job is edited.

```sh
cargo test --locked --features cli,vector --test e2e_templates
```

For downstream integration examples, see the [printer template guide](../../docs/PRINT_TEMPLATES.md).

## Archived shipping templates

[The history manifest](history/manifest.json) records the ten exact exports
and the two orders from Studio [v0.6.1](https://github.com/GOODBOY008/labelize-studio/tree/4d65e7cd52288647b01661c19b80e6714b51c17d/examples/print-templates)
and [7738648](https://github.com/GOODBOY008/labelize-studio/tree/773864807553f70583c799c880f69248692c42fe/examples/print-templates).
Both revisions have identical ZPL bytes. They share one file in `history/`.
The template license above also applies to these exports. The expected
filled-job hashes were captured before adding field origins. Avoid converting
line endings or regenerating the archives with a new template writer.

For each template, the required Studio check binds both records using the old
and new operations, verifies the hashes, renders in raster and vector mode
and checks both symbols. The second CPCL order has six dots of ink in the
QR margin at x [568,570), y [126,129). Both symbols still decode. Historical
EPL media warnings also remain visible. Changing a threshold or accepting an
additional warning requires a review of the original bytes and printed ink.

# Tutorial: Command Line (macOS · Linux · Windows)

[All tutorials](README.md) · [Documentation index](../README.md)

Convert `.zpl` / `.epl` / `.tspl` / `.cpcl` / `.dpl` files to PNG or PDF from a shell. Format is
auto-detected from the file extension.

## 1. Install

**macOS / Linux (Homebrew)**

```bash
brew tap GOODBOY008/homebrew-labelize
brew install labelize
```

**Any OS with a Rust toolchain** (builds from source, ~1 min)

```bash
cargo install labelize --features cli
# or, from a checkout of this repo:
cargo install --path . --features cli
```

**Windows (pre-built binary)**

1. Go to <https://github.com/GOODBOY008/labelize/releases>
2. Download `labelize-x86_64-pc-windows-msvc.zip`
3. Extract `labelize.exe` and put its folder on your `PATH`

(Windows with a Rust toolchain: `cargo install labelize --features cli` works too.)

Verify:

```bash
labelize --help
```

## 2. Your first conversion

```bash
labelize convert label.zpl          # → label.png, next to the input
```

EPL works the same way — `labelize convert label.epl`. If the file has a
different extension, force the format:

```bash
labelize convert data.txt --format zpl
labelize convert data.txt --format tspl   # TSPL/TSC input
```

A file containing several labels (`^XA…^XZ` repeated, or several `P` commands
in EPL) produces one output per label: `label_1.png`, `label_2.png`, …

For [multilingual text](../LANGUAGES.md#unicode-text), select Unicode mode.
Try a Japanese label with strict checking using a UTF-8 shell.

```sh
printf '%s\n' '^XA^CI28^FO20,20^A0N,32,32^FD商品：マグカップ A123^FS^XZ' > product.zpl
labelize convert product.zpl --text-mode unicode --locale ja --strict-glyphs
```

The text settings apply to every label in the file. To supply additional
fonts, add [`--font-config fonts.json`](../USAGE.md#custom-fonts).

### Fill a printer template

Use `labelize template fill` to apply a JSON record to a Studio printer
template and save the printer job. Use `labelize template render` with the
same inputs to create a PNG or PDF. [Sample files and commands](../PRINT_TEMPLATES.md#cli)

## 3. Choose the output type and path

```bash
labelize convert label.zpl -t pdf            # → label.pdf (single-page PDF)
labelize convert label.zpl -o out/label.png  # explicit output path
```

For searchable vector PDF, multipage PDF or larger PNG exports, see
[Vector output](../VECTOR_OUTPUT.md).

## 4. Get the size right

The canvas uses explicit dimensions, then supported label-declared dimensions,
then 102 × 152 mm at 8 dpmm. If your label looks
cropped or has excess whitespace, override:

```bash
labelize convert label.zpl --width 100 --height 62   # 100 × 62 mm
labelize convert label.zpl --dpmm 12                 # 300 dpi → bigger pixels
labelize convert label.zpl --dpmm 6                  # 152 dpi
```

Tip: many carrier labels declare their width with `^PW` (in dots). Divide by
the dpmm to get millimetres — e.g. `^PW812` at 8 dpmm ≈ 101.5 mm.

## 5. Monochrome output

PNG previews use grayscale to smooth text, curves and diagonal lines.
Barcodes and QR codes stay black and white. Use the following command
for a monochrome PNG with only black and white dots.

```bash
labelize convert label.zpl --no-antialias
```

The existing `--antialias` flag selects the default PNG preview explicitly.

## 6. Batch conversion

The CLI converts one file per invocation; loop in your shell:

```bash
for f in labels/*.zpl; do labelize convert "$f"; done
```

For recurring service-style workloads, consider the
[HTTP service](http-service.md) instead.

## 7. What's next

- [HTTP service tutorial](http-service.md) — same engine as a REST API with a
  built-in web playground
- [Docker tutorial](docker.md) — run the service in a container
- `labelize convert --help` — the authoritative flag list

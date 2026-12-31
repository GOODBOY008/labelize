# From an order to a label

Generate two 100 × 50 mm labels at 8 dots/mm. The first order number, `"000123"`, appears in the text, the Code 128 barcode and the QR code. The second order, `"000124"`, includes a literal caret in `Blue ^ ribbon`. Leave both order numbers as strings.

The examples use Labelize 1.16.8. Each route works on its own. To compare them, run all four from this directory.

Download the video captions in [English](Labelize.en.srt) or [Simplified Chinese](Labelize.zh-Hans.srt).

## Prepare the inputs

In a checkout of [Labelize](https://github.com/GOODBOY008/labelize), run `cd examples/developer-guide`. Start here if you already have the example directory.

```sh
sh prepare.sh
```

The script copies the [sample templates and input files](https://github.com/GOODBOY008/labelize/tree/main/testdata/templates) into this directory. It preserves local edits. The templates include printer commands and field markers such as `{{order_no}}`. The same field feeds all three places on the label.

## CLI

Use the [1.16.8 release](https://github.com/GOODBOY008/labelize/releases/tag/v1.16.8) or build with `cargo install labelize --locked --version 1.16.8 --features serve,vector`. Check that `labelize --version` prints `labelize 1.16.8`. The HTTP server needs `serve`. The two-page vector PDF needs `vector`.

```sh
labelize convert input.zpl --width 100 --height 50 --dpmm 8 -o label.png

labelize template fill shipping.tpl.zpl --data order.json -o order.zpl
labelize template fill shipping.tpl.zpl --data next.json -o next.zpl
labelize template render shipping.tpl.zpl --data next.json \
  --width 100 --height 50 --dpmm 8 -o next.png

cat order.zpl next.zpl > batch.zpl
labelize convert batch.zpl --width 100 --height 50 --dpmm 8 \
  --mode vector --all-pages -t pdf -o batch.pdf
```

Open `label.png` and `next.png`. Both previews are 800 × 400 pixels. The caret appears as `_5E` in the ZPL field using `^FH` and prints as `^`. Check both pages in `batch.pdf`. The concatenation step here is specific to the two complete ZPL jobs.

Run `sh cli.sh zpl` to save the comparison files in `out/cli/zpl/`.

## HTTP API

In a separate terminal, run `labelize serve --host 127.0.0.1 --port 8080`. Open the [local API console](http://127.0.0.1:8080/#api) or use Python 3 and curl from the example directory.

```sh
base=http://127.0.0.1:8080
python3 request.py order.json > request.json
curl -fsS "$base/template/fill" -H 'Content-Type: application/json' \
  --data-binary @request.json -o order.zpl

curl -fsS "$base/validate?language=zpl" --data-binary @order.zpl
```

For this single-label example, check that `ok` is `true` **and** `labels` is `1` before continuing. The [HTTP script](http.sh) checks both fields.

```sh
dims='width=100&height=50&dpmm=8'
curl -fsS "$base/convert?$dims" -H 'Content-Type: application/zpl' \
  --data-binary @order.zpl -o order.png
```

[request.py](request.py) encodes the template bytes as Base64 and sends the order in `values`. Save the response from `/template/fill` as raw bytes. You can also paste `request.json` into the console, choose `POST /template/fill`, send the request and select **Preview in /convert**. Set the paper size to 100 × 50 mm and the resolution to 8 dots/mm before sending it again.

To reproduce the two checks in the video, run these commands with the original sample files.

```sh
python3 -c 'import json
q = json.load(open("request.json"))
q["values"]["order_no"] = 123
print(json.dumps(q))' | curl -sS -i "$base/template/fill" \
  -H 'Content-Type: application/json' --data-binary @-

sed '$d' order.zpl > truncated.zpl
curl -fsS "$base/validate?language=zpl" --data-binary @truncated.zpl
```

The numeric ID returns HTTP 400. Removing the final `^XZ` from this file returns HTTP 200 with `ok: true` and `labels: 0` on 1.16.8. Compare the count with the number of labels your application expects.

Run `sh http.sh zpl` to save the comparison files in `out/http/zpl/`. Keep the server running for the five-language check below.

## Rust SDK

With a current stable Rust toolchain, run the [Rust example](rust/src/main.rs) from this directory.

```sh
cargo run --locked --manifest-path rust/Cargo.toml -- zpl
```

`PrintTemplate::load` runs once. Each record goes through `template.fill`, then `render_png` and `render_pdf`. The program saves the printer job, PNG and single-page raster PDF under `out/rust/zpl/`.

## JavaScript and WebAssembly

Use Node.js 22 and npm. The [Node.js example](render.mjs) sends the same JSON shape to `lz_template_fill` and passes the returned bytes to `lz_render_lang`. Both calls run locally.

```sh
npm install --no-save --no-package-lock @goodboy008/labelize-wasm@1.16.8
node render.mjs zpl
```

The printer files and previews are under `out/wasm/zpl/`.

## Compare the results

Run `python3 verify.py zpl` after all four examples. For the first record, the printer file is 230 bytes and the PNG is 6,577 bytes on the tested build. [verify.py](verify.py) compares the actual bytes for each order across the four routes. Different printer languages use different commands and may produce different images.

To run both records through all five printer languages, keep the local HTTP server running and use a POSIX shell.

```sh
(
  set -eu
  for lang in zpl epl tspl cpcl dpl; do
    sh cli.sh "$lang"
    sh http.sh "$lang"
    cargo run --quiet --locked --manifest-path rust/Cargo.toml -- "$lang"
    node render.mjs "$lang"
  done
  python3 verify.py all
)
```

For an optional check of both barcodes in every matching PNG, install `Pillow` and `zxing-cpp` in a Python virtual environment and run `python3 verify.py all --scan`. Expect `000123` and `000124`. Test a physical sample with your own media, printer and scanner before printing a batch.

Stop the local server with Ctrl+C when finished. The [template license](https://github.com/GOODBOY008/labelize/blob/main/testdata/templates/LICENSE-Studio) covers the exported templates.

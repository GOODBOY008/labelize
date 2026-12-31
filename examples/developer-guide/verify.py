"""Compare the printer bytes and PNGs from the four examples for each record."""
import argparse
import hashlib
import json
from pathlib import Path

LANGUAGES = ("zpl", "epl", "tspl", "cpcl", "dpl")
ROUTES = ("cli", "http", "rust", "wasm")


def compare(language, file):
    outputs = [(Path("out") / route / language / file).read_bytes() for route in ROUTES]
    if not outputs[0] or any(data != outputs[0] for data in outputs[1:]):
        raise SystemExit(f"Missing or different output for {language}/{file}")
    return outputs[0]


def scan(png, expected):
    import io
    import zxingcpp
    from PIL import Image

    codes = zxingcpp.read_barcodes(Image.open(io.BytesIO(png)))
    wanted = {zxingcpp.BarcodeFormat.Code128, zxingcpp.BarcodeFormat.QRCode}
    if len(codes) != 2 or {c.format for c in codes} != wanted or any(c.text != expected for c in codes):
        raise SystemExit(f"Expected both Code 128 and QR to read {expected}")


def verify(language, record, with_scan):
    order = json.loads(Path(record + ".json").read_text(encoding="utf-8"))["order_no"]
    job = compare(language, f"{record}.{language}")
    png = compare(language, f"{record}.png")
    if not png.startswith(b"\x89PNG\r\n\x1a\n"):
        raise SystemExit("Invalid PNG signature")
    if with_scan:
        scan(png, order)
    print(language, order, "four matching outputs", len(job), "job bytes,",
          len(png), "PNG bytes, PNG SHA-256", hashlib.sha256(png).hexdigest())
    if with_scan:
        print("  Code 128 and QR both read", order)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("language", choices=(*LANGUAGES, "all"), nargs="?", default="zpl")
    parser.add_argument("--scan", action="store_true", help="Decode the PNG with Pillow and zxing-cpp")
    args = parser.parse_args()
    for language in LANGUAGES if args.language == "all" else [args.language]:
        for record in ("order", "next"):
            verify(language, record, args.scan)

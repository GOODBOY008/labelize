"""Compare printable ZPL and EPL fields with their fixed-data equivalents.

Use a release CLI for speed. A second binary can supply the literal controls.
Only synthetic jobs are generated. No network access or fixture writes.
"""
import argparse
import csv
import hashlib
import json
import subprocess
import tempfile
from itertools import product
from pathlib import Path

from PIL import Image, ImageChops


ZPL_BARCODES = {
    "^B0N,3,N,23": "AZTEC23", "^B1N,Y,50,N": "123-45",
    "^B2N,52,Y,N,Y": "12345678", "^B3N,Y,52,Y": "TEST-09",
    "^B4N,3,N,A": "AB123", "^B5N,50,N": "12345678901",
    "^B7N,3,2": "B7-WH-031", "^B8N,52,Y": "1234567",
    "^B9N,52,Y": "2300000451", "^BAN,50,N": "ABC123",
    "^BBN,8,Y,8,2,F": "BLOCK42", "^BCN,52,Y,N,N,A": "A21584",
    "^BD4": "TEST 123", "^BEN,52,Y": "590123412345",
    "^BFN,3,0": "ABC", "^BIN,50,N": "12345", "^BJN,50,N": "12345",
    "^BKN,N,50,N,N,A,B": "12345", "^BLN,50,N": "ITEM123",
    "^BMN,B,50,N": "12345", "^BON,3,N,23": "AZTEC23",
    "^BPN,N,50,N": "01AC", "^BQN,2,5": "QA,SKU-5842",
    "^BRN,1,2": "0001234567890", "^BSN,40,N": "12",
    "^BTN": "123456,SERIAL12", "^BUN,52,Y": "03600029145",
    "^BXN,5,200": "BX-241", "^BZN,50,N,N,0": "12345",
}

EPL_BARCODES = {
    "0": "00123456789012345678", "1": "A1234", "1A": "HELLO",
    "1B": "ITEM1", "1C": "013579", "1E": "(01)00012345678905",
    "2": "123456", "2C": "12345", "2D": "12345", "3": "APP-42",
    "3C": "ABC1", "K": "A1234B", "9": "F42", "L": "123456",
    "P": "12345", "PL": "12345678901",
}


def zpl_fields():
    for command, data in ZPL_BARCODES.items():
        yield "barcode", "^FO62,38^BY2,2.5,44" + command, data
    origins = {"N": "54,55", "R": "85,50", "I": "590,380", "B": "590,318"}
    for font, rotation in product("01ABCDEFGHJKLNPQRSTUVWXYZ", origins):
        yield "font", f"^FO{origins[rotation]}^A{font}{rotation},28,22", "LOT 42"
    for command, data in [
        ("^FO62,38^A0,23,20^FB300,3,3,C", "TEST CENTER"),
        ("^FO62,38^A0,23,20^TBN,200,74", "BAY 2"),
        ("^FO62,38^GSN,45,45", "A"),
        ("^FO62,38^A0,33,27^FPV,3", "P-163"),
        ("^FO62,38^A0,23,20^FR", "RETURN"),
        ("^FM100,40,100,120^A0,26,23", "AREA"),
        ("^FO62,38^A0,24,20^CI28", "café"),
        ("^FO62,38^A0,28,23^FH", "VALUE"),
        ("^FO62,38^A0,28,23^PA1,1,1,1", "LEFT 44"),
        ("^FT440,140,1^A0,30,28", "RACK 8"),
        ("^FWI^FT380,160^A0,30,28", "TOP"),
    ]:
        yield "layout", command, data


def epl_fields():
    retail = {"E3": "400638133393", "E8": "1234567", "UA": "03600029145", "UE": "123456"}
    kinds = dict(EPL_BARCODES)
    for (prefix, digits), supplement in product(retail.items(), ["", "45", "54321"]):
        kinds[prefix + str(len(supplement))] = digits + supplement
    for kind, data in kinds.items():
        yield "barcode", f"B65,36,0,{kind},2,4,54,B,", data
    for params in ["A,d3,e208", "D,h4", "P,s1,c0,x6,y24,r5,l2", "M,m4", "Q,s4,eH"]:
        yield "barcode", f"b65,36,{params},", "ITEM42"
    for font, rotation in product("123456789", range(4)):
        origin = ["55,25", "410,25", "540,360", "48,360"][rotation]
        yield "font", f"A{origin},{rotation},{font},1,1,N,", "01234" if font in "67" else "AB-34"


def jobs():
    for group, command, data in zpl_fields():
        placeholder = command + '^FN12"item"^FS'
        store = "^XA^DFR:A^FS" + placeholder + "^XZ"
        assign = f"^FN12^FD{data}^FS"
        recall = "^XFR:A^FS"
        escaped = "".join(f"_{b:02X}" for b in data.encode())
        control = f"^XA{command}^FD{data}^FS^XZ"
        yield "zpl", group, command, control, {
            "pre": f"{store}^XA{assign}{recall}^XZ",
            "post": f"{store}^XA{recall}{assign}^XZ",
            "inline": f"^XA{placeholder}{assign}^XZ",
            "reference": f"^XA{assign}{command}^FE^FD#12#^FS^XZ",
            "nested": f"{store}^XA^DFR:B^FS{recall}^XZ^XA^XFR:B^FS{assign}^XZ",
            "hex": f"{store}^XA{recall}^FN12^FH^FD{escaped}^XZ",
        }
    for group, command, data in epl_fields():
        store = f'FS"Test"\nV00,60,N,"input"\n{command}V00\n'
        recall = f'FE\nFR"Test"\n?\n{data}\n'
        job = store + recall + "P1\n"
        yield "epl", group, command, f'N\n{command}"{data}"\nP1\n', {
            "print": job,
            "auto": store + "PA1\n" + recall,
            "crlf": job.replace("\n", "\r\n"),
            "cr": job.replace("\n", "\r"),
        }


def render(binary, folder, lang, job, mode="L", zpl_fields=None):
    src = folder / f"source.{lang}"
    png = folder / "label.png"
    src.write_bytes(job.encode())
    png.unlink(missing_ok=True)
    extra = ["--zpl-fields", zpl_fields] if lang == "zpl" and zpl_fields else []
    subprocess.run(
        [binary, "convert", src, "--width", "100", "--height", "55",
         "--dpmm", "8", "--no-antialias", *extra, "-o", png],
        check=True, stdout=subprocess.DEVNULL, timeout=30,
    )
    with Image.open(png) as image:
        if image.size != (800, 440):
            raise ValueError(f"Unexpected dimensions {image.size} for {job!r}")
        return image.convert(mode)


def verify_captures():
    here = Path(__file__).resolve().parent
    manifest = json.loads((here / "labelary/manifest.json").read_text(encoding="utf8"))
    for relative, expected in manifest["sha256"].items():
        path = here.parents[1] / relative
        if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
            raise ValueError(f"Capture or input changed: {relative}")
    for row in manifest["captures"]:
        with Image.open(here.parents[1] / row["response"]) as img:
            if list(img.size) != row["size_px"]:
                raise ValueError(f"Unexpected dimensions for {row['response']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default="target/release/labelize")
    parser.add_argument("--control-cli", help="Defaults to --cli")
    parser.add_argument("--csv", type=Path, default=Path("output/syntax-matrix.csv"))
    args = parser.parse_args()
    verify_captures()
    args.csv.parent.mkdir(parents=True, exist_ok=True)
    total = failed = 0
    with tempfile.TemporaryDirectory() as tmp, args.csv.open("w", newline="", encoding="utf8") as file:
        writer = csv.writer(file)
        writer.writerow(["Language", "Group", "Command", "Variant", "Differing pixels"])
        for lang, group, cmd, control, variants in jobs():
            expected = render(args.control_cli or args.cli, Path(tmp), lang, control)
            if expected.getextrema()[0] == 255:
                raise ValueError(f"Empty control for {cmd}")
            for name, job in variants.items():
                result = render(args.cli, Path(tmp), lang, job)
                pixels = sum(ImageChops.difference(expected, result).histogram()[1:])
                writer.writerow([lang, group, cmd, name, pixels])
                total += 1
                if pixels:
                    print(lang, cmd, name, pixels, "differing pixels")
                    failed += 1
    print(f"{total - failed}/{total} exact matches with native literal controls")
    return int(failed > 0)


if __name__ == "__main__":
    raise SystemExit(main())

"""Compare the synthetic matrix with Labelary. No network unless --fetch is supplied."""
import argparse
import csv
import hashlib
import io
import tempfile
import time
import urllib.request
from collections import Counter
from pathlib import Path

from PIL import Image, ImageChops

from check_matrix import jobs, render


# The API uses inches. This produces exactly 800 x 440 dots without resampling.
ENDPOINT = "https://api.labelary.com/v1/printers/8dpmm/labels/3.942x2.169/0/"


def capture(directory, key, source, fetch):
    job = directory / f"{key}.zpl"
    image = job.with_suffix(".png")
    raw = source.encode("utf8")
    if fetch and not image.exists():
        time.sleep(0.5)
        request = urllib.request.Request(ENDPOINT, data=raw, headers={"Accept": "image/png"})
        with urllib.request.urlopen(request, timeout=45) as reply:
            png = reply.read()
        with Image.open(io.BytesIO(png), formats=["PNG"]) as result:
            result.verify()
        job.write_bytes(raw)
        image.write_bytes(png)
    if not image.exists() or not job.exists() or job.read_bytes() != raw:
        raise ValueError(f"Missing or stale Labelary response for {key}. Use --fetch with a fresh directory.")
    png = image.read_bytes()
    with Image.open(io.BytesIO(png), formats=["PNG"]) as result:
        if result.size != (800, 440):
            raise ValueError(f"Unexpected dimensions for {key}: {result.size}")
        pixels = result.convert("RGBA")
        return pixels, hashlib.sha256(pixels.tobytes()).hexdigest()


def pixels(reference, actual):
    r, g, b, alpha = ImageChops.difference(reference, actual).split()
    hist = ImageChops.lighter(ImageChops.lighter(r, g), ImageChops.lighter(b, alpha)).histogram()
    return sum(hist[1:]), sum(hist[33:])


def decode(image):
    import zxingcpp  # Optional for the pixel-only audit.

    gray = image.convert("L")
    codes = zxingcpp.read_barcodes(gray)
    if not codes:
        enlarged = gray.resize((gray.width * 2, gray.height * 2), Image.Resampling.NEAREST)
        codes = zxingcpp.read_barcodes(enlarged)
    return "|".join(f"{code.format.name} {code.bytes.hex()}" for code in codes if code.valid)


def scan_status(reference, actual):
    if not reference:
        return "only Labelize decoded" if actual else "neither decoded"
    if not actual:
        return "only reference decoded"
    return "match" if reference == actual else "different"


def scan_results(reference, control, actual, preview):
    ref, printer = decode(reference), decode(actual)
    results = [scan_status(ref, printer), ref, decode(control), printer]
    if preview is None:
        return results + [None] * 9
    local = decode(preview)
    # These synthetic ZPL symbols start below the top margin. A standalone
    # ^FN value at (0,0) can prevent whole-page MaxiCode detection. Record
    # this diagnostic separately, keeping the full-page scans and metrics.
    area = (0, 18, reference.width, reference.height)
    regions = [img.crop(area) for img in (reference, actual, preview)]
    ink = [sum(img.convert("L").histogram()[:255]) for img in regions]
    return [*results, scan_status(ref, local), local, *ink,
            pixels(regions[1], regions[2])[0], *map(decode, regions)]


def comparisons(cli, work, folder, fetch, before_cli=None, scans=None):
    table = Path(__file__).with_name("labelary") / "epl-equivalents.tsv"
    with table.open(encoding="utf8") as file:
        epl = {r["EPL field"]: r for r in csv.DictReader(file, delimiter="\t")}
    for index, (lang, group, command, literal, variants) in enumerate(jobs(), 1):
        if lang == "epl":
            row = epl.pop(command)
            if f'{command}"{row["Value"]}"' not in literal:
                raise ValueError(f"Outdated EPL control for {command}")
            key = f"{index:03}-indirect"
            reference, digest = capture(folder, key, row["ZPL"], fetch)
            control = reference
        else:
            control, _ = capture(folder, f"{index:03}-literal", literal, fetch)
        for variant, job in variants.items():
            name = f"{index:03}-{variant}"
            literal_delta = None
            if lang == "zpl":
                key = name
                reference, digest = capture(folder, key, job, fetch)
                literal_delta, _ = pixels(reference, control)
            actual = render(cli, work, lang, job, mode="RGBA")
            exact, changed = pixels(reference, actual)
            preview = (None, None)
            local = None
            if lang == "zpl":
                local = render(cli, work, lang, job, mode="RGBA", zpl_fields="labelary")
                preview = pixels(reference, local)
            if scans is not None and group == "barcode":
                scans.append([name, command, lang, key, *scan_results(reference, control, actual, local)])
            prior = (None, None)
            if before_cli:
                prior = pixels(reference, render(before_cli, work, lang, job, mode="RGBA"))
            yield [name, lang, group, command, variant, "direct" if lang == "zpl" else "indirect",
                   key, digest, exact, changed, f"{100 * changed / (800 * 440):.6f}", literal_delta,
                   *preview, *prior]
    if epl:
        raise ValueError(f"Unused EPL controls: {list(epl)}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default="target/release/labelize")
    parser.add_argument("--before-cli", help="Also measure the previous build (fb692a2)")
    parser.add_argument("--captures", type=Path, default=Path("output/labelary-matrix"))
    parser.add_argument("--csv", type=Path, default=Path("output/syntax-labelary.csv"))
    parser.add_argument("--scans", type=Path, help="Also save barcode diagnostics (requires zxing-cpp)")
    parser.add_argument("--fetch", action="store_true", help="request missing synthetic ZPL captures")
    args = parser.parse_args()
    args.captures.mkdir(exist_ok=True, parents=True)
    args.csv.parent.mkdir(exist_ok=True, parents=True)
    counts = Counter()
    scans = [] if args.scans else None
    with tempfile.TemporaryDirectory() as tmp, args.csv.open("w", newline="", encoding="utf8") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["ID", "Language", "Group", "Command", "Variant", "Reference", "Capture",
                         "RGBA SHA256", "Any change", "Delta >32", "Percent >32",
                         "Labelary original vs literal (any change)", "Labelary mode >0",
                         "Labelary mode >32", "Before >0", "Before >32"])
        for row in comparisons(args.cli, Path(tmp), args.captures, args.fetch, args.before_cli, scans):
            writer.writerow(row)
            counts[row[5]] += 1
    if scans is not None:
        args.scans.parent.mkdir(exist_ok=True, parents=True)
        with args.scans.open("w", newline="", encoding="utf8") as file:
            writer = csv.writer(file, lineterminator="\n")
            writer.writerow(["ID", "Field", "Language", "Capture", "Status", "Labelary format and hex",
                             "Labelary fixed format and hex", "Labelize format and hex", "Preview status",
                             "Preview format and hex", "Region Labelary ink", "Region printer ink",
                             "Region preview ink", "Region printer vs preview >0", "Region Labelary scan",
                             "Region printer scan", "Region preview scan"])
            writer.writerows(scans)
    for kind, total in counts.items():
        print(f"{total} {kind} comparisons with Labelary")


if __name__ == "__main__":
    main()

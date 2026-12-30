"""Recheck Labelary capture provenance without rendering the expected image locally.

Run without arguments for an offline audit. --live sends the selected ZPL
files to the public API. --record also updates matching forward.tsv entries.
"""
import argparse
import csv
import hashlib
import io
import itertools
import json
import time
import urllib.request
from pathlib import Path

from PIL import Image


HERE = Path(__file__).resolve().parent
DATA = HERE.parent
BASE = "https://api.labelary.com/v1/printers/"
STANDARD = BASE + "8dpmm/labels/4.005x8.01/0/"
FORWARD = HERE / "forward.tsv"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def read(path):
    return json.loads((DATA / path).read_text(encoding="utf8"))


def records(manifest):
    """Check the native input, Labelary request and response of each recorded case."""
    with (HERE / manifest).open(encoding="utf8", newline="") as stream:
        for row in csv.DictReader(stream, delimiter="\t"):
            for path, digest in (("source", "source_sha256"), ("request", "request_sha256"),
                                 ("reference", "png_sha256")):
                file = DATA / row[path]
                if sha(file.read_bytes()) != row[digest]:
                    raise ValueError(f"Unpinned input or capture: {file}")
            yield row


def captures():
    for folder in ("labels", "unit"):
        for source in sorted((DATA / folder).glob("*.zpl")):
            yield source, source.with_suffix(".png"), STANDARD, None
    faq = read("labelary_i18n/cases.json")
    for name, item in faq["fixtures"].items():
        src = DATA / "labelary_i18n" / (name + ".zpl")
        yield src, src.with_suffix(".png"), faq["endpoint"].format(**item), None
    for item in read("reverse/references.json"):
        src = DATA / "reverse" / (item["name"] + ".zpl")
        yield src, src.with_suffix(".png"), item["url"], None
    for item in read("field-parameters/provenance.json")["captures"]:
        folder = DATA / "field-parameters"
        yield folder / item["source"], folder / item["reference"], item["endpoint"], None
    # The direct syntax cases are already covered by the unit directory.
    for item in read("syntax-display/labelary/manifest.json")["captures"]:
        if item["kind"] != "direct":
            yield DATA.parent / item["request"], DATA.parent / item["response"], item["endpoint"], None
    for item in records("indirect.tsv"):
        if not item["source"].startswith("reverse/"):
            yield DATA / item["request"], DATA / item["reference"], item["endpoint"], None
    for index, page in enumerate(("first", "second")):
        folder = DATA / "page-order"
        url = BASE + f"8dpmm/labels/0.317x0.2/{index}/"
        yield folder / "two_pages.zpl", folder / f"{page}.png", url, None
    yield DATA / "unit/zpl_named_font.reference.txt", HERE / "zpl_named_font-fallback.png", STANDARD, None
    yield (DATA / "unit/maxicode_mode3_bytes.zpl", DATA / "maxicode/mode3-12dpmm.png",
           BASE + "12dpmm/labels/2x2/0/", (24, 24, 324, 313))


def field_probes():
    """Additional requests for the two field modes and the six-dot font.

    A visible-field probe deliberately expects the original unit PNG. Keep it
    separate from captures() so it cannot replace the source in the gallery.
    """
    manifest = read("syntax-display/fields/manifest.json")
    for path, expected in manifest["sha256"].items():
        if sha((DATA.parent / path).read_bytes()) != expected:
            raise ValueError(f"Field evidence changed: {path}")
    for row in manifest["captures"]:
        if row["endpoint"] != STANDARD:
            raise ValueError(f"Unexpected field endpoint: {row['endpoint']}")
        yield DATA.parent / row["request"], DATA.parent / row["response"], STANDARD, None


def vector_extras():
    # Seven other vector jobs share the exact requests and responses above.
    for item in records("vector/extras.tsv"):
        yield DATA / item["request"], DATA / item["reference"], item["endpoint"], None


def check_response(source, endpoint, crop, expected):
    if not endpoint.startswith(BASE):
        raise ValueError(f"Unexpected capture endpoint {endpoint}")
    request = urllib.request.Request(endpoint, data=source, headers={"Accept": "image/png"})
    with urllib.request.urlopen(request, timeout=45) as reply:
        response = reply.read()
    with Image.open(io.BytesIO(response), formats=["PNG"]) as image:
        actual = image.convert("RGBA")
    if crop:
        actual = actual.crop(crop)
    if expected.size != actual.size or expected.tobytes() != actual.tobytes():
        raise ValueError("Labelary returned different pixels")
    return sha(response)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true", help="send selected inputs to Labelary")
    parser.add_argument("--record", action="store_true", help="pin verified forward captures")
    parser.add_argument("sources", nargs="*", help="request paths relative to testdata, default all")
    args = parser.parse_args()
    if args.record and not args.live:
        parser.error("--record requires --live")
    with FORWARD.open(encoding="utf8", newline="") as stream:
        header, *rows = csv.reader(stream, delimiter="\t")
    pins = {name: (src_hash, png_hash) for name, src_hash, png_hash in rows}
    selected = set(args.sources)
    seen = set()
    count = 0
    for source, reference, endpoint, crop in itertools.chain(captures(), vector_extras(), field_probes()):
        name = source.relative_to(DATA).as_posix()
        if selected and name not in selected:
            continue
        seen.add(name)
        job = source.read_bytes()
        png = reference.read_bytes()
        with Image.open(io.BytesIO(png), formats=["PNG"]) as image:
            expected = image.convert("RGBA")
        hashes = sha(job), sha(png)
        if args.live:
            time.sleep(0.5)
            try:
                digest = check_response(job, endpoint, crop, expected)
            except Exception as exc:
                raise RuntimeError(f"{name} -> {reference.name}: {exc}") from exc
            print(name, endpoint, digest)
        if endpoint == STANDARD and source.parent.name in ("labels", "unit") and source.suffix == ".zpl":
            if args.record:
                pins[name] = hashes
            if pins.get(name) != hashes:
                raise ValueError(f"Unpinned request or capture: {name}")
        count += 1
    if selected - seen:
        parser.error(f"unknown source paths: {sorted(selected - seen)}")
    if args.record:
        with FORWARD.open("w", encoding="utf8", newline="") as stream:
            writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
            writer.writerow(header)
            for name, (src_hash, png_hash) in sorted(pins.items()):
                writer.writerow([name, src_hash, png_hash])
    print(count, "Labelary pixel comparisons" if args.live else "offline capture checks")


if __name__ == "__main__":
    main()

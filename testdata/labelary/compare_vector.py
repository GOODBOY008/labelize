"""Compare fresh vector exports with Labelary at the original printer-dot positions.

Run e2e_vector_visual and e2e/vector/verify_pdf.py first. The local regression
PNGs remain separate from these comparisons and are never used as inputs.
"""
import argparse
import csv
import sys

import numpy as np
from PIL import Image

sys.dont_write_bytecode = True
import audit
from compare import DATA, relative, rgba

GALLERY = audit.HERE / "vector"
EXPORTS = DATA.parent / "output" / "vector-golden"
OUTPUT = DATA.parent / "output" / "labelary" / "vector"


def jobs():
    # The rotated EPL page needs a different request from the upright buffer.
    extra = {row["source"]: row for row in audit.records("vector/extras.tsv")}
    indirect = {row["source"]: row for row in audit.records("indirect.tsv")}
    for case in audit.read("vector/cases.json"):
        source = DATA.parent / case["source"]
        name = relative(source)
        if name in extra:
            row = extra.pop(name)
        elif name == "labels/epl2_showcase.epl":
            raise ValueError("Missing rotated EPL comparison for ZB")
        elif source.suffix != ".zpl":
            row = indirect[name]
        else:
            row = {"request": name, "reference": relative(source.with_suffix(".png")),
                   "endpoint": audit.STANDARD}
        yield case, name, row
    if extra:
        raise ValueError(f"Unused vector requests: {list(extra)}")


def dot_deltas(reference, actual, scale):
    """Count a printer dot once, using the largest delta among its samples."""
    width, height = reference.size
    if actual.size != (width * scale, height * scale):
        raise ValueError(f"Unexpected {scale}x image size {actual.size} for {reference.size}")
    dots = np.asarray(reference, dtype=np.int16)
    samples = np.asarray(actual)
    maximum = np.zeros((height, width), dtype=np.uint8)
    for dy in range(scale):
        for dx in range(scale):
            values = samples[dy::scale, dx::scale]
            delta = np.abs(values - dots).max(axis=2).astype(np.uint8)
            np.maximum(maximum, delta, out=maximum)
    return maximum


def results(snapshot):
    for case, source, row in jobs():
        reference = rgba(DATA / row["reference"])
        width, height = reference.size
        if [width, height] != case["dimensions"]:
            raise ValueError(f"Wrong Labelary dimensions for {source}")
        if snapshot:
            board = Image.new("RGB", (3 * width + 8, 2 * height + 4), (0, 100, 200))
        for backend, scales in [("scene", (1, 3)), ("pdfium", case.get("pdf_visual_scales", (1, 3)))]:
            for scale in scales:
                stem = case["name"] + ("-pdfium" if backend == "pdfium" else "") + f"-{scale}x"
                image = rgba(EXPORTS / f"{stem}.png")
                delta = dot_deltas(reference, image, scale)
                mask = Image.new("RGBA", reference.size, (255, 0, 0, 0))
                mask.putalpha(Image.fromarray((delta > 32).astype(np.uint8) * 255))
                mask.save(OUTPUT / f"{stem}_diff.png")
                highest = int(delta.max())
                if snapshot and scale == 1 and 0 < highest <= 32:
                    every = Image.new("RGB", reference.size, "white")
                    every.paste("red", mask=Image.fromarray(delta > 0))
                    every.save(GALLERY / f"{stem}-any.png")
                if snapshot and scale == 1:
                    y = 0 if backend == "scene" else height + 4
                    board.paste(reference, (0, y))
                    board.paste(image, (width + 4, y))
                    board.paste("white", (2 * width + 8, y, 3 * width + 8, y + height))
                    board.paste(mask, (2 * width + 8, y), mask)
                yield {
                    "case": case["name"], "backend": backend, "scale": scale, "source": source,
                    "kind": "direct" if source == row["request"] else "indirect",
                    "request": row["request"], "reference": row["reference"], "endpoint": row["endpoint"],
                    "actual": stem + ".png", "width": width, "height": height,
                    "any_delta": int(np.count_nonzero(delta)), "over_32": int(np.count_nonzero(delta > 32)),
                    "max_delta": highest,
                }
        if snapshot:
            board.save(GALLERY / (case["name"] + "-comparison.png"))


def table(rows, path):
    with path.open("w", encoding="utf8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0], delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def counts(row):
    text = f"{row['any_delta']:,} / {row['over_32']:,}"
    if 0 < row["max_delta"] <= 32:
        stem = row["actual"].removesuffix(".png")
        return f"[{text}]({stem}-any.png) (max {row['max_delta']})"
    return text


def snapshot_results(rows):
    table(rows, GALLERY / "counts.tsv")
    lines = [
        "# Vector exports compared with Labelary", "",
        "Each image shows **Labelary, Labelize and the red mask** at 1×. "
        "The top row uses the vector scene PNG. The bottom row uses PDFium to render the PDF. "
        "A red dot indicates an absolute difference above 32 in any RGBA channel. "
        "The table shows **any change / above 32**. If only smaller deltas occur, "
        "the counts link to a mask showing every change.", "",
        "The [counts](counts.tsv) include every 1×, 3× and 8× export in the "
        "[vector suite](../../vector/cases.json). At larger scales each sample is tested "
        "against its original Labelary dot without filtering. A printer dot counts once if "
        "any sample differs. These extra measurements stay outside the "
        "[main raster totals](../comparisons/README.md).", "",
        "The [five additional captures](extras.tsv) cover two original ZPL jobs, two CPCL "
        "line drawings and the rotated EPL page. The vector API applies `ZB`, so this EPL "
        "equivalent adds `^POI` to the [upright carrier job](../indirect/epl2_showcase.zpl). "
        "The CPCL equivalents use `^GD`. Its shallow strokes can be much lighter than native "
        "`LINE`. Seven jobs reuse the original Labelary requests from the raster report.", "",
        "[Reproduction](../README.md#vector-exports) · [Native vector regressions](../../vector/)", "",
        "| Job | Method | Labelary | Scene dots | PDF dots | 1× |",
        "| --- | --- | --- | ---: | ---: | --- |",
    ]
    pdf = {r["case"]: r for r in rows if r["backend"] == "pdfium" and r["scale"] == 1}
    for r in rows:
        if r["backend"] != "scene" or r["scale"] != 1:
            continue
        name = r["case"]
        lines.append(
            f"| [{name}](../../{r['source']}) | {r['kind'].title()} | "
            f"[ZPL](../../{r['request']}) · [PNG](../../{r['reference']}) | "
            f"{counts(r)} | {counts(pdf[name])} | [Compare]({name}-comparison.png) |"
        )
    (GALLERY / "README.md").write_bytes(("\n".join(lines) + "\n").encode())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot", action="store_true", help="refresh the GitHub report and counts")
    args = parser.parse_args()
    OUTPUT.mkdir(parents=True, exist_ok=True)
    rows = list(results(args.snapshot))
    table(rows, OUTPUT / "counts.tsv")
    if args.snapshot:
        snapshot_results(rows)
    print(f"{len(rows)} exports compared to Labelary, {sum(r['any_delta'] == 0 for r in rows)} exact")


if __name__ == "__main__":
    main()

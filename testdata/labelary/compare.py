"""Compare each golden output with Labelary, keeping separate diagnostic controls.

Requires Pillow and a labelize CLI. Read the right side of each freshly
generated golden pair. Render additional probes with the supplied CLI.
Offline by default. --snapshot also writes the separate GitHub report.
"""
import argparse
import csv
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops

sys.dont_write_bytecode = True
import audit

DATA = audit.DATA
SYNTAX = DATA / "syntax-display" / "labelary"
GALLERY = audit.HERE / "comparisons"


def rgba(path):
    with Image.open(path, formats=["PNG"]) as image:
        return image.convert("RGBA")


def render(cli, source, width, height, dpmm=8, antialias=False, pages=1):
    with tempfile.TemporaryDirectory() as temp:
        dest = Path(temp) / "page.png"
        subprocess.run(
            [cli, "convert", source, "--width", str(width), "--height", str(height),
             "--dpmm", str(dpmm), "--antialias" if antialias else "--no-antialias",
             "-o", dest], check=True, stdout=subprocess.DEVNULL,
        )
        paths = sorted(dest.parent.glob("*.png"))
        if len(paths) != pages:
            raise ValueError(f"{source} produced {len(paths)} pages, expected {pages}")
        return [rgba(path) for path in paths]


def comparisons(cli):
    extra = {DATA / row["source"]: DATA / row["reference"] for row in audit.records("indirect.tsv")}
    for mask in sorted((DATA / "diffs").glob("*/*/*_diff.png")):
        pair = mask.with_name(mask.name.removesuffix("_diff.png") + ".png")
        language = pair.parent.name
        source = DATA / pair.parents[1].name / f"{pair.stem}.{language}"
        reference = extra.pop(source, source.with_suffix(".png"))
        image = rgba(pair)
        # Pair format is [native reference][4-dot separator][Labelize].
        width = (image.width - 4) // 2
        if image.width != 2 * width + 4:
            raise ValueError(f"Invalid pair width for {pair}")
        actual = image.crop((width + 4, 0, image.width, image.height))
        if reference == source.with_suffix(".png"):
            # The gallery links to these existing pairs. Check both the left
            # panel and the mask before reporting them as Labelary comparisons.
            expected = rgba(reference)
            left = image.crop((0, 0, width, image.height))
            if difference(left, expected).getbbox():
                raise ValueError(f"Stale comparison reference: {pair}")
            alpha = difference(expected, actual).point(lambda x: 255 if x > 32 else 0)
            stored = rgba(mask).getchannel("A")
            if stored.size != alpha.size or ImageChops.difference(stored, alpha).getbbox():
                raise ValueError(f"Stale comparison mask: {mask}")
        yield "main", source, reference, actual
        if language == "zpl" and pair.stem.startswith("zpl_syntax_"):
            yield "control", source, SYNTAX / f"{pair.stem}-control.png", actual
        if pair.stem == "zpl_named_font":
            yield "control", source, audit.HERE / "zpl_named_font-fallback.png", actual
    if extra:
        raise ValueError(f"Missing indirect cases in the golden reports: {list(extra)}")
    for source in sorted((DATA / "field-parameters").glob("*.zpl")):
        reference = source.with_suffix(".png")
        with Image.open(reference) as image:
            width, height = image.size
        actual, = render(cli, source, width / 8, height / 8, antialias=True)
        yield "main", source, reference, actual
    batch = DATA / "unit" / "epl_syntax_batch.epl"
    _, second = render(cli, batch, 101.5, 203, pages=2)
    yield "main", batch, SYNTAX / "epl_syntax_batch-2.png", second
    for language in ("zpl", "epl", "tspl", "cpcl", "dpl"):
        source = DATA / "page-order" / f"two_pages.{language}"
        for name, actual in zip(("first", "second"), render(cli, source, 8, 5, pages=2)):
            yield "control", source, source.with_name(name + ".png"), actual
    source = DATA / "unit" / "maxicode_mode3_bytes.zpl"
    actual, = render(cli, source, 32, 32, dpmm=12, antialias=True)
    yield "control", source, DATA / "maxicode" / "mode3-12dpmm.png", actual


def difference(expected, actual):
    if expected.size != actual.size:
        raise ValueError(f"Dimensions differ: {expected.size} and {actual.size}")
    r, g, b, alpha = ImageChops.difference(expected, actual).split()
    return ImageChops.lighter(ImageChops.lighter(r, g), ImageChops.lighter(b, alpha))


def relative(file):
    return file.relative_to(DATA).as_posix()


def report(cli, output, images, snapshot):
    index = {ref: (request, url, crop) for request, ref, url, crop in audit.captures()}
    seen = set()
    for group, source, reference, actual in comparisons(cli):
        request, url, crop = index[reference]
        seen.add(reference)
        if crop:
            actual = actual.crop(crop)
        expected = rgba(reference)
        delta = difference(expected, actual)
        hist = delta.histogram()
        changed, above = sum(hist[1:]), sum(hist[33:])
        kind = "direct" if source == request else "indirect" if source.suffix != ".zpl" else "alternate"
        slug = f"{source.parent.name}-{source.suffix[1:]}-{reference.stem}"
        if snapshot and not shared_pair(group, source, reference):
            width, height = delta.size
            panels = Image.new("RGB", (3 * width + 8, height), (0, 100, 200))
            panels.paste(expected, (0, 0))
            panels.paste(actual, (width + 4, 0))
            bounds = (2 * width + 8, 0, 3 * width + 8, height)
            panels.paste("white", bounds)
            panels.paste("red", bounds, delta.point(lambda x: 255 if x > 32 else 0))
            panels.save(GALLERY / f"{slug}.png")
        if images:
            actual.save(output / f"{slug}.png")
            mask = Image.new("RGBA", delta.size, (255, 0, 0, 0))
            mask.putalpha(delta.point(lambda value: 255 if value > 32 else 0))
            mask.save(output / f"{slug}_diff.png")
        yield {
            "id": slug, "group": group, "kind": kind, "source": relative(source),
            "request": relative(request), "reference": relative(reference), "endpoint": url,
            "crop": ",".join(map(str, crop)) if crop else "",
            "width": delta.width, "height": delta.height,
            "any_delta": changed, "over_32": above,
            "percent": f"{100 * above / (delta.width * delta.height):.6f}",
        }
    missing = index.keys() - seen
    if missing:
        raise ValueError(f"Unused Labelary responses: {sorted(missing)}")


def shared_pair(group, source, reference):
    return (group == "main" and source.parent.name != "field-parameters"
            and source.with_suffix(".png") == reference)


def write_gallery(rows):
    lines = [
        "# Labelary comparisons", "",
        "Every reference comes from Labelary. **Direct** requests use the original ZPL. "
        "**Indirect** requests use [ZPL equivalents](../indirect.tsv) for a different language. "
        "**Alternate** requests check literal values or a replacement font.", "",
        "**Pair** shows Labelary on the left and Labelize on the right. "
        "**Three panels** adds the red mask on the right. The mask marks pixels where any "
        "RGBA channel differs by more than 32. **Any change** includes smaller differences. "
        "Both counts use the full canvas except for the designated MaxiCode crop.", "",
        "[Method and reproduction](../README.md) · [New cases before and after](../../syntax-display/) "
        "· [Native regression limits](../../diffs/)", "",
    ]
    for group, heading in (("main", "Main comparisons"), ("control", "Additional controls")):
        items = sorted((r for r in rows if r["group"] == group),
                       key=lambda r: (r["kind"], r["source"], r["endpoint"]))
        lines += [f"## {heading} ({len(items)})", "",
                  "| Input | Comparison | Labelary | Any change | Over 32 | Over 32 (%) | Images |",
                  "| --- | --- | --- | ---: | ---: | ---: | --- |"]
        for row in items:
            source = DATA / row["source"]
            page = int(row["endpoint"].rstrip("/").split("/")[-1]) + 1
            if shared_pair(group, source, DATA / row["reference"]):
                stem = f"../../diffs/{source.parent.name}/{source.suffix[1:]}/{source.stem}"
                links = f"[Pair]({stem}.png) · [Mask]({stem}_diff.png)"
            else:
                links = f"[Three panels]({row['id']}.png)"
            lines.append(
                f"| [{source.name}](../../{row['source']}) | {row['kind'].title()} | "
                f"[ZPL](../../{row['request']}) · [PNG {page}](../../{row['reference']}) | "
                f"{row['any_delta']:,} | {row['over_32']:,} | {row['percent']} | {links} |"
            )
        lines.append("")
    (GALLERY / "README.md").write_bytes("\n".join(lines).encode())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path, help="Path to the built labelize executable")
    parser.add_argument("--output", type=Path, default=DATA.parent / "output" / "labelary")
    parser.add_argument("--images", action="store_true", help="write actual PNGs and red masks")
    parser.add_argument("--snapshot", action="store_true", help="update testdata/labelary/comparisons")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    if args.snapshot:
        GALLERY.mkdir(exist_ok=True)
    rows = list(report(args.cli.resolve(), args.output, args.images, args.snapshot))
    if len({row["id"] for row in rows}) != len(rows):
        raise ValueError("Duplicate comparison identifiers")
    if args.snapshot:
        write_gallery(rows)
    with (args.output / "comparisons.csv").open("w", encoding="utf8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0].keys())
        writer.writeheader()
        writer.writerows(rows)
    for group in ("main", "control"):
        items = [row for row in rows if row["group"] == group]
        exact = sum(row["any_delta"] == 0 for row in items)
        zeros = sum(row["over_32"] == 0 for row in items)
        print(f"{group}: {len(items)} comparisons, {exact} exact, {zeros} zero at threshold 32")


if __name__ == "__main__":
    main()

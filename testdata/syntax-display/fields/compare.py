"""Reproduce the four comparisons offline. Requires Pillow and two local CLIs.

Use the CLI from fb692a2 for --before-cli. Expected pages always come from
Labelary. Never generate an expected image with either CLI.
"""
import argparse
import csv
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
CASES = ("recall", "replace", "inline", "clock")
SIZE = (813, 1626)


def pixels(path):
    with Image.open(path, formats=["PNG"]) as img:
        if img.size != SIZE:
            raise ValueError(f"Unexpected dimensions {img.size} for {path}")
        return img.convert("RGBA")


def render(cli, source, dest, mode=None):
    args = ["--zpl-fields", mode] if mode else []
    subprocess.run([cli, "convert", source, "--dpmm", "8", "--width", "101.625",
                    "--height", "203.25", "--antialias", *args, "-o", dest],
                   check=True, stdout=subprocess.DEVNULL)
    return pixels(dest)


def difference(ref, actual):
    r, g, b, a = ImageChops.difference(ref, actual).split()
    return ImageChops.lighter(ImageChops.lighter(r, g), ImageChops.lighter(b, a))


def counts(delta):
    hist = delta.histogram()
    return sum(hist[1:]), sum(hist[33:])


def mask(delta):
    red = Image.new("RGBA", SIZE, (215, 44, 54, 255))
    red.putalpha(delta.point(lambda d: 255 if d > 32 else 0))
    return red


def proof(case, before, current, work):
    source = REPO / f"testdata/unit/zpl_syntax_{case}.zpl"
    reference = pixels(source.with_suffix(".png"))
    previous = render(before, source, work / "before.png")
    printer = render(current, source, work / "printer.png")
    preview = render(current, source, work / "preview.png", "labelary")
    visible = render(current, HERE / f"visible/{case}.zpl", work / "visible.png")
    if difference(printer, previous).getbbox() or difference(visible, preview).getbbox():
        raise ValueError(f"Changed printer output or unexpected visible fields: {case}")
    portable = HERE / f"portable/{case}.zpl"
    for mode in ("printer", "labelary"):
        alt = render(current, portable, work / f"portable-{mode}.png", mode)
        if difference(alt, printer).getbbox():
            raise ValueError(f"Portable input changed the printed fields: {case}, {mode}")

    old = difference(reference, previous)
    new = difference(reference, preview)
    rewritten = difference(pixels(portable.with_suffix(".png")), printer)
    if counts(new)[1] >= counts(old)[1]:
        raise ValueError(f"Preview failed to reduce the error for {case}")
    row = [case, hashlib.sha256(reference.tobytes()).hexdigest(),
           *counts(old), *counts(difference(reference, printer)), *counts(new), *counts(rewritten)]
    return row, [reference, printer, preview], [mask(old), mask(new)]


def board(rows, images, captions, target):
    # Keep the origin visible and retain every non-white pixel, including
    # all bars. Differences are measured before the common whitespace crop.
    width, height = 646, 284
    canvas = Image.new("RGB", (len(captions) * 670 + 24, 4 * 356 + 32), "#eef3f6")
    draw = ImageDraw.Draw(canvas)
    font = ImageFont.truetype(str(REPO / "src/assets/fonts/DejaVuSansMonoBold.ttf"), 23)
    for i, (row, group) in enumerate(zip(rows, images, strict=True)):
        for col, (title, src) in enumerate(zip(captions, group, strict=True)):
            x, y = 24 + col * 670, 20 + i * 356
            paper = Image.alpha_composite(Image.new("RGBA", SIZE, "white"), src).convert("RGB")
            bounds = ImageChops.difference(paper, Image.new("RGB", SIZE, "white")).getbbox()
            if bounds and (bounds[2] > width or bounds[3] > height):
                raise ValueError(f"Clipped comparison: {row[0]} {title} {bounds}")
            label = f"0{i + 2}  {row[0].upper()}   {title.format(*row)}"
            draw.text((x, y + 4), label, font=font, fill="#17384b")
            canvas.paste(paper.crop((0, 0, width, height)), (x, y + 45))
    canvas.save(target)


def assignment_order(cli, work, target):
    """Show the origin at integer zoom next to each full-size route."""
    canvas = Image.new("RGB", (1590, 1022), "#eef3f6")
    draw = ImageDraw.Draw(canvas)
    font = ImageFont.truetype(str(REPO / "src/assets/fonts/DejaVuSansMonoBold.ttf"), 24)
    for col, name in enumerate(("Labelary API", "Printer", "Labelary preview")):
        draw.text((24 + col * 520, 18), name, font=font, fill="#17384b")
    for i, source in enumerate((
        REPO / "testdata/unit/zpl_syntax_replace.zpl",
        HERE / "order/replace_reversed.zpl",
        HERE / "portable/replace.zpl",
    )):
        y = 65 + i * 319
        values = [s.split("^FS")[0] for s in source.read_text().split("^FN2^FD")[1:]]
        draw.text((24, y), "  →  ".join(values), font=font, fill="#00695c")
        images = [pixels(source.with_suffix(".png")),
                  render(cli, source, work / "printer.png"),
                  render(cli, source, work / "preview.png", "labelary")]
        for col, img in enumerate(images):
            x = 24 + col * 520
            canvas.paste(img.crop((0, 0, 500, 178)), (x, y + 40))
            corner = img.crop((0, 0, 44, 9)).resize((352, 72), Image.Resampling.NEAREST)
            canvas.paste(corner, (x, y + 227))
            draw.text((x + 372, y + 246), "(0,0) 8×", font=font, fill="#416573")
    canvas.save(target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before-cli", required=True)
    parser.add_argument("--cli", default="target/release/labelize")
    parser.add_argument("--output", type=Path, default=REPO / "output/zpl-field-preview")
    args = parser.parse_args()
    for name in (HERE / "manifest.json", HERE.parent / "labelary/manifest.json"):
        for path, digest in json.loads(name.read_text(encoding="utf8"))["sha256"].items():
            if hashlib.sha256((REPO / path).read_bytes()).hexdigest() != digest:
                raise ValueError(f"Changed input or capture: {path}")
    dest = args.output
    dest.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        rows, pages, masks = zip(*(proof(case, args.before_cli, args.cli, Path(tmp))
                                   for case in CASES))
        assignment_order(args.cli, Path(tmp), dest / "order.png")
    with (dest / "results.csv").open("w", newline="", encoding="utf8") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(["Case", "Original Labelary RGBA SHA256", "Before >0", "Before >32",
                         "Printer >0", "Printer >32", "Labelary mode >0", "Labelary mode >32",
                         "Portable vs portable capture >0", "Portable vs portable capture >32"])
        writer.writerows(rows)
    board(rows, pages, ["Labelary API", "Printer   {5:,} px", "Labelary mode   {7:,} px"],
          dest / "overview.png")
    board(rows, masks, ["Before / printer   {3:,} px", "Labelary mode   {7:,} px"],
          dest / "masks.png")
    for row, group, pair in zip(rows, pages, masks, strict=True):
        group[2].convert("L").save(dest / f"{row[0]}.png")
        pair[1].save(dest / f"{row[0]}_diff.png")
        print(f"{row[0]}  {row[3]} -> {row[7]} pixels above 32")


if __name__ == "__main__":
    main()

"""Regenerate the two original, analytical DPL reference PNGs (requires Pillow)."""

from pathlib import Path

from PIL import Image


HERE = Path(__file__).parent
CANVAS = (812, 1624)  # Unit-test stock at 8 dots/mm.


def offsets():
    # Honeywell DPL Command Reference: C/R move fields right/up; m and n
    # select tenths of a millimeter and hundredths of an inch respectively.
    image = Image.new("L", CANVAS, 255)
    # Metric: anchor (10,17.5) mm, 15 x 2.5 mm. A 2.5 x 10 mm upright
    # meets it at the left end. Imperial: offset reset, anchor (2.5,2) in,
    # width 0.5 in and height 0.25 in. All coordinates below are dots.
    for x, bottom, width, height in [
        (80, 140, 120, 20),
        (80, 160, 20, 80),
        (508, 406, 102, 51),
    ]:
        image.paste(0, (x, CANVAS[1] - bottom - height, x + width, CANVAS[1] - bottom))
    return image


def recall():
    # Original artwork, listed in reading order. The DPL F download sends
    # rows bottom first and encodes the three middle rows with 0000FF02.
    # Datamax I & W Class Programmer's Manual, Appendix O, Figs. O-1/O-2:
    # the supplied hex rows and its upright sample logo establish polarity
    # (cleared bits print ink) and row order.
    artwork = (
        "##.............#",
        "..#.........###.",
        "..#.........###.",
        "..#.........###.",
        ".#.....##.......",
        "#.......#.....##",
    )
    image = Image.new("L", CANVAS, 255)
    # Two independent width/height magnifications; the second stamp crosses
    # the right edge. Coordinates are measured from the bottom-left.
    for x, bottom, mag_x, mag_y in [(120, 200, 10, 3), (780, 600, 3, 8)]:
        top = CANVAS[1] - bottom - len(artwork) * mag_y
        for row_index, row in enumerate(artwork):
            for col_index, dot in enumerate(row):
                if dot == "#":
                    left = x + col_index * mag_x
                    y = top + row_index * mag_y
                    image.paste(0, (left, y, left + mag_x, y + mag_y))
    return image


if __name__ == "__main__":
    offsets().save(HERE / "dpl_spec_offsets.png")
    recall().save(HERE / "dpl_spec_recall.png")

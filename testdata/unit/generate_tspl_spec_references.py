"""Rebuild the three analytical TSPL reference PNGs with Python and Pillow.

Source: TSC TSPL/TSPL2 Programming Manual 3.0, printed pages 17–18
(DIRECTION, REFERENCE), 52 (BAR), 80 (ERASE), and 112 (REVERSE).
https://fs.tscprinters.com/system/files/31-0000001-00_tspl_tspl2_programming_3_0.pdf

The masks below specify expected dots on paper for our original labels.
They do not read the TSPL inputs or call a label renderer.
"""

from pathlib import Path

from PIL import Image


def regions(x, y):
    solid = 4 <= x < 26 and 3 <= y < 18
    hole = 9 <= x < 17 and 6 <= y < 12
    inverted = 13 <= x < 31 and 9 <= y < 15
    return (solid and not hole) ^ inverted


def upright_mark(x, y):
    # Absolute dots after applying the reference point (3, 5).
    stem = 5 <= x < 8 and 6 <= y < 16
    foot = 8 <= x < 17 and 13 <= y < 16
    island = 25 <= x < 27 and 9 <= y < 14
    return stem or foot or island


def save(name, width, height, ink):
    image = Image.new("L", (width, height))
    image.putdata([0 if ink(x, y) else 255 for y in range(height) for x in range(width)])
    image.save(Path(__file__).with_name(f"tspl_spec_{name}.png"))


if __name__ == "__main__":
    save("regions", 36, 24, regions)
    save("direction_1", 41, 27, upright_mark)
    # A half turn maps (0, 0) to the last dot (40, 26).
    save("direction_0", 41, 27, lambda x, y: upright_mark(40 - x, 26 - y))

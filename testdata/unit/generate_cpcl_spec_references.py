"""Generate analytical CPCL PNGs using Pillow, without invoking a CPCL renderer.

Zebra Mobile Printing Systems CPCL Programming Manual, Graphics, pp. 7-2–7-4:
https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-pm-en.pdf
Zebra CPCL for Link-OS Printers, p. 38 (offset), pp. 94–95 and 104–105
(CG/EG), sections 6.15 and 6.17 (diagonal lines):
https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/cpcl-link-os-pg-en.pdf
CG row-order and bit-polarity diagram: https://cpws.zebra.com/cpws/docs/comtec/cgcommand.pdf
"""

from pathlib import Path

from PIL import Image


def inverse_order(x, y):
    # Zebra's 1-bit LINE result (Link-OS guide p. 119) includes both ends:
    # (30,240) to (200,240), thickness 25, spans 171 by 26 dots.
    stem = 8 <= x <= 14 and 3 <= y <= 25
    band = 4 <= x <= 40 and 9 <= y <= 18
    stripe = 1 <= x <= 42 and 13 <= y <= 14
    diagonal = 23 <= x <= 29 and y == x - 3
    return (stem ^ band) or stripe or diagonal


def diagonals(x, y):
    # Both 45° strokes advance one column per row. On every row, including
    # both endpoints, ink extends to the right by the specified thickness.
    if not 4 <= y <= 24:
        return False
    row = y - 4
    descending = 3 + row <= x <= 6 + row
    ascending = 23 - row <= x <= 28 - row
    return descending or ascending


GRAPHIC = (
    "#..............#",
    ".#............##",
    "..#..........###",
    "...#........####",
    "....##.#....#.#.",
    "....#...#......#",
    "########........",
    ".......##.#.....",
)
MARKER = ("#.......", "###.....", "..#.....")


def graphics(x, y):
    # Header offset +8 places the image at x=13 and the later marker at x=39.
    if 13 <= x < 29 and 9 <= y < 17:
        return GRAPHIC[y - 9][x - 13] == "#"
    if 39 <= x < 47 and 23 <= y < 26:
        return MARKER[y - 23][x - 39] == "#"
    return False


def save(name, width, height, ink):
    image = Image.new("L", (width, height))
    image.putdata([0 if ink(x, y) else 255 for y in range(height) for x in range(width)])
    image.save(Path(__file__).with_name(f"cpcl_spec_{name}.png"))


if __name__ == "__main__":
    save("inverse_order", 44, 28, inverse_order)
    save("diagonals", 35, 29, diagonals)
    save("eg", 56, 32, graphics)
    save("cg", 56, 32, graphics)

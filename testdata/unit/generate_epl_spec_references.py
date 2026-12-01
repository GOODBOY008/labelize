"""Rebuild the independent EPL dot masks on the unit-test canvas with Pillow.

Zebra EPL Programming Guide 14245L-003 Rev. A, pp. 110, 117–118, 120:
https://www.zebra.com/content/dam/support-dam/en/documentation/unrestricted/guide/software/epl2-pm-en.pdf
Zebra GW worked bitmap and byte framing:
https://cpws.zebra.com/cpws/docs/eltron/gw_command.htm
"""

from pathlib import Path

from PIL import Image


def line_order(x, y):
    # Absolute dot coordinates on paper after the (7, 5) reference offset.
    black = 30 <= x < 280 and 50 <= y < 194
    white = 58 <= x < 120 and 80 <= y < 160
    horizontal = 90 <= x < 310 and 110 <= y < 164
    vertical = 160 <= x < 194 and 72 <= y < 220
    last = 102 <= x < 221 and 133 <= y < 139
    return ((black and not white) ^ horizontal ^ vertical) or last


# Each group of eight dots is one wire byte. In GW a cleared bit prints ink.
GW_ROWS = (
    "........" "#......." ".......#",
    ".#......" ".......#" "#.......",
    "####..#." "####.#.#" "........",
    "#.#.####" "##..###." "####.#.#",
    "#.##...#" "####.#.#" ".######.",
    "...#####" "########" "........",
    "........" "........" "........",
    "........" "#......#" ".......#",
)


def gw(x, y):
    if 26 <= x < 50 and 34 <= y < 42:
        return GW_ROWS[y - 34][x - 26] == "#"
    # A later LO begins immediately after the last counted data byte.
    return 57 <= x < 68 and 35 <= y < 39


def save(name, ink):
    width, height = 812, 1624
    image = Image.new("L", (width, height))
    image.putdata([0 if ink(x, y) else 255 for y in range(height) for x in range(width)])
    image.save(Path(__file__).with_name(f"epl_spec_{name}.png"))


if __name__ == "__main__":
    save("line_order", line_order)
    save("gw", gw)

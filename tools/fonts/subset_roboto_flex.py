"""Freeze the 62 calibrated outlines of Roboto Flex 3.200 for Labelize."""

import hashlib
import io
import string
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = Path(__file__).resolve().parents[2]
SHA256 = "9b523f7d82593df0107173849ebb8c817471a1df4b4fb2c3cbf40cfd810c8281"
AXES = {"wght": 675, "wdth": 60, "opsz": 34}
LETTERS = string.digits + string.ascii_uppercase + string.ascii_lowercase

# Nominal advances in the 2400-unit Flex cell. PDF readers use these widths
# to infer spaces even when glyphs are individually positioned. The Rust
# font test checks every value against the spacing model and outline scale.
ADVANCES = (
    1040, 1025, 1027, 1012, 1020, 994, 1042, 1015, 1045, 1031,
    1161, 1192, 1212, 1181, 1021, 955, 1205, 1264, 583, 992, 1161, 915, 1628,
    1250, 1242, 1089, 1189, 1117, 1131, 1054, 1196, 1122, 1651, 1103, 1161, 1059,
    1009, 1090, 1058, 1102, 1048, 687, 1137, 1110, 629, 727, 1024, 563, 1624,
    1105, 1106, 1110, 1110, 720, 902, 632, 1070, 925, 1440, 929, 911, 849,
)


def build(path):
    source = Path(path).read_bytes()
    if hashlib.sha256(source).hexdigest() != SHA256:
        sys.exit("Expected the pinned Roboto Flex 3.200 variable font")

    font = TTFont(io.BytesIO(source), recalcTimestamp=False)
    axes = {axis.axisTag: axis.defaultValue for axis in font["fvar"].axes}
    axes.update(AXES)
    options = subset.Options()
    options.layout_features = []  # Layout and advances come from the metric face.
    keep = subset.Subsetter(options)
    keep.populate(text=LETTERS)
    keep.subset(font)
    instantiateVariableFont(font, axes, inplace=True)
    if "fvar" in font or set(font.getBestCmap()) != set(map(ord, LETTERS)):
        sys.exit("Unexpected static font coverage")

    cmap = font.getBestCmap()
    metrics = font["hmtx"]
    for char, advance in zip(LETTERS, ADVANCES, strict=True):
        name = cmap[ord(char)]
        metrics[name] = (advance, metrics[name][1])

    # Give the subset a distinct identity in embedded PDF resources.
    names = font["name"]
    notice = (ROOT / "licenses/Roboto-Flex-OFL.txt").read_text(encoding="utf-8")
    for key, value in {
        1: "Labelize Flex",
        2: "Regular",
        3: "LabelizeFlex-675-60-34-3.200",
        4: "Labelize Flex 675 60 34",
        6: "LabelizeFlex-675-60-34",
        10: "Labelize static subset of Roboto Flex 3.200, wght 675, wdth 60, opsz 34.",
        13: notice,
    }.items():
        names.setName(value, key, 3, 1, 0x409)
    font.save(ROOT / "src/assets/fonts/RobotoFlexFont0.ttf")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: subset_roboto_flex.py RobotoFlex.ttf")
    build(sys.argv[1])

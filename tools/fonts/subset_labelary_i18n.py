"""Build offline test faces from verified local Noto sources."""

import hashlib
import io
import re
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

from prepare_noto import SHA256 as PACK_SHA256


ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "output/noto"
CASES = ROOT / "testdata/labelary_i18n"
OUTPUT = CASES / "fonts"
HEBREW = "NotoSansHebrew-ExtraCondensedBold.ttf"
SHA256 = {
    **PACK_SHA256,
    HEBREW: "dcd477a69d79941b92ba60ffd8e9c6f3f3bd6d984608f3f3daff56bf28db7960",
}
FACES = [
    ("N", "NotoSans-Regular.ttf", "sans.ttf", "Sans"),
    ("J", "NotoSansCJKjp-Regular.otf", "cjk.otf", "CJK"),
    ("L", "NotoSansArabic-Regular.ttf", "arabic.ttf", "Arabic"),
    # Only the Hebrew font 0 example uses this general Unicode fallback.
    ("0", HEBREW, "hebrew.ttf", "Hebrew ExtraCondensed", "hebrew.zpl"),
]


def verified(name):
    data = (SOURCE / name).read_bytes()
    if hashlib.sha256(data).hexdigest() != SHA256[name]:
        raise ValueError(f"Unexpected SHA-256 for {name}")
    return data


def field_characters(designator, pattern):
    # These UTF-8 examples each select one ^CF font for all literal ^FD fields.
    chars = set()
    for path in sorted(CASES.glob(pattern)):
        source = path.read_text(encoding="utf-8")
        if f"^CF{designator}," in source:
            for text in re.findall(r"\^FD(.*?)\^FS", source, re.DOTALL):
                chars.update(map(ord, text))
    if not chars:
        raise ValueError(f"No field data for ^CF{designator}")
    return chars


def build(designator, source, filename, family, pattern="*.zpl"):
    chars = field_characters(designator, pattern)
    font = TTFont(io.BytesIO(verified(source)), recalcTimestamp=False)
    options = subset.Options()
    options.layout_features = ["*"]  # Preserve marks, Arabic joining and contextual glyphs.
    options.name_IDs = [0, 2, 5, 7, 8, 9, 10, 13, 14]
    options.hinting = False
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=chars)
    subsetter.subset(font)
    if set(font.getBestCmap()) != chars:
        raise ValueError(f"Unexpected character coverage in {filename}")

    # Modified fonts have distinct family, unique, full and PostScript names.
    name = f"Labelize Test {family}"
    style = font["name"].getDebugName(2)
    ps = name.replace(" ", "") + "-" + style
    for key, value in {1: name, 3: ps, 4: name + " " + style, 6: ps}.items():
        font["name"].setName(value, key, 3, 1, 0x409)
    if "CFF " in font:
        cff = font["CFF "].cff
        cff.fontNames[0] = ps
        top = cff.topDictIndex[0]
        top.FamilyName = name
        top.FullName = name + " " + style
        for index, fd in enumerate(top.FDArray):
            fd.FontName = f"{ps}-{index}"
    font.save(OUTPUT / filename)


if __name__ == "__main__":
    OUTPUT.mkdir(parents=True, exist_ok=True)
    for license_file in ("Noto-OFL.txt", "NotoSansCJK-OFL.txt"):
        (OUTPUT / license_file).write_bytes(verified(license_file))
    for face in FACES:
        build(*face)

"""Build the calibrated font 0 subset from the Roboto 3.008 release archive."""

import hashlib
import io
import sys
from pathlib import Path
from zipfile import ZipFile

from fontTools import subset
from fontTools.ttLib import TTFont


ROOT = Path(__file__).resolve().parents[2]
SOURCE = "Roboto_v3.008/hinted/static/RobotoCondensed-Bold.ttf"
SHA256 = "dbdb744bb15be1c65a491d05753c8717dde034ae3c37c590a6b0c53ff3458a33"

# Preserve the original font 0 character map, including the characters
# deliberately blanked by the renderer. Adding more characters here would
# silently change printer-mode output and Unicode fallback selection.
CODEPOINTS = set(subset.parse_unicodes(
    "0020-007E,00A0-00AC,00AE-0100,0102-0107,010C-0111,0118-011D,"
    "0130-0131,0141-0144,0147-0148,0150-0153,0158-015C,015E-0165,"
    "016E-016F,0178-017E,0180,0192,02C6-02C8,02D8-02DD,2000,"
    "2013-2014,2018-201A,201C-201E,2020-2022,2026,2030,2039-203A,"
    "2044,20AC,2100,2122,2153-2154,2212,FB01-FB02"
))


def build(archive):
    with ZipFile(archive) as release:
        source = release.read(SOURCE)
        if hashlib.sha256(source).hexdigest() != SHA256:
            sys.exit(f"Unexpected SHA-256 for {SOURCE}")
        notice = (ROOT / "licenses/Roboto-Condensed-Apache2.txt").read_bytes()
        if release.read("Roboto_v3.008/LICENSE.txt") != notice:
            sys.exit("Unexpected upstream license")

    font = TTFont(io.BytesIO(source), recalcTimestamp=False)
    options = subset.Options()
    options.name_IDs = ["*"]
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=CODEPOINTS)
    subsetter.subset(font)
    if set(font.getBestCmap()) != CODEPOINTS:
        sys.exit("Unexpected font 0 coverage")

    # ab_glyph scales both axes by the hhea height. Keep the 2701-unit
    # reference cell and baseline used by the advance and ink tables.
    font["hhea"].ascent = 2146
    font["hhea"].descent = -555
    font["name"].setName(
        "Modified by Labelize for font 0: subset and adjusted hhea metrics.",
        10, 3, 1, 0x409,
    )
    font.save(ROOT / "src/assets/fonts/RobotoCondensedBoldFont0.ttf")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: subset_roboto.py Roboto_v3.008.zip")
    build(sys.argv[1])

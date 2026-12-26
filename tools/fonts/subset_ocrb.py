"""Build the ten EAN and UPC caption digits from the Tsukurimashou OCR 0.3.1 release."""

import hashlib
import io
import string
import sys
from pathlib import Path
from zipfile import ZipFile

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[2]
SHA256 = "67b11c470222c7bb4550e7d4c216fd06145a939208af77e5f946bcee53e70868"


def build(archive):
    with ZipFile(archive) as source:
        data = source.read("ocr-0.3.1/OCRB.ttf")
    if hashlib.sha256(data).hexdigest() != SHA256:
        sys.exit("Expected OCRB.ttf from OCR 0.3.1")

    font = TTFont(io.BytesIO(data), recalcTimestamp=False)
    options = subset.Options()
    options.drop_tables += ["FFTM"]
    options.hinting = False
    options.layout_features = []
    keep = subset.Subsetter(options)
    keep.populate(text=string.digits)
    keep.subset(font)
    if set(font.getBestCmap()) != set(map(ord, string.digits)):
        sys.exit("Unexpected OCR-B digit coverage")

    # Retain the original attribution and identify the subset in exported PDFs.
    for key, value in {
        1: "Labelize OCR B",
        3: "LabelizeOCRB-Digits-0.3.1",
        4: "Labelize OCR B Digits",
        6: "LabelizeOCRB-Digits",
    }.items():
        font["name"].setName(value, key, 3, 1, 0x409)
    font.save(ROOT / "src/assets/fonts/OcrBDigits.ttf")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: subset_ocrb.py ocr-0.3.1.zip")
    build(sys.argv[1])

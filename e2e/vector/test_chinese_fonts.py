"""Search a mixed-script field as one line, including supplementary glyphs."""
import subprocess
import unittest
from pathlib import Path

import numpy as np
import pypdfium2 as pdfium
from PIL import Image

from pdf_structure import inspect_pdf
from verify_corpus import measure
from verify_pdf import OUTPUT, check_searchable


class ChineseFontPdf(unittest.TestCase):
    def test_international_families(self):
        path = OUTPUT / "international-families.pdf"
        page = inspect_pdf(path)["pages"][0]
        self.assertEqual(page["image_draws"], 0)
        self.assertEqual(page["nonpainting_text_runs"], 0)
        self.assertGreater(page["painted_text_runs"], 0)
        # Poppler adds directional isolates around Arabic. Search the actual
        # logical words with both readers, ignoring the surrounding controls.
        check_searchable(path, ["Москва Αθήνα ABC", "東京 A123", "مرحبا بالعالم"])

    def test_mixed_script_line(self):
        directory = Path(__file__).resolve().parents[2] / "output/vector-golden"
        for font in ("GBUNSG16.CPF", "GBUNSG24.CPF", "TSS16.BF2", "TSS24.BF2"):
            for dpmm in (8, 12):
                for mode in ("-raw", "-layout"):
                    with self.subTest(font=font, dpmm=dpmm, mode=mode):
                        pdf = directory / f"{font}-{dpmm}.pdf"
                        text = subprocess.check_output(["pdftotext", mode, pdf, "-"], encoding="utf-8")
                        self.assertEqual(text.rstrip("\n\f"), "A保温杯B𝚉CΩβЖāǎě€")

    def test_fallback_multiline_reading_order(self):
        check_searchable(OUTPUT / "fallback-multiline.pdf",
                         ["商品名称：保温杯 A12", "繁體中文：臺北市", "東京倉庫 ステンレス A123"], exact=True)

    def test_fallback_fonts_are_visible_and_searchable(self):
        for lang in ("zpl", "epl", "tspl", "cpcl", "dpl"):
            for dpmm in (8, 12):
                for tag, text in (("zh", "A保温杯，臺灣B123"), ("ja", "A東京かなカナB12")):
                    with self.subTest(language=lang, dpmm=dpmm, locale=tag):
                        self.verify_field(f"fallback-{tag}-{lang}-{dpmm}", text, dpmm)

    def verify_field(self, stem, text, dpmm):
        path = OUTPUT / f"{stem}.pdf"
        page = inspect_pdf(path)["pages"][0]
        self.assertGreaterEqual(len(page["fonts"]), 2)
        self.assertGreater(page["painted_text_runs"], 0)
        self.assertEqual(page["nonpainting_text_runs"], 0)
        self.assertEqual(page["image_draws"], 0)
        check_searchable(path, [text], exact=True)
        with Image.open(OUTPUT / f"{stem}-3x.png") as scene:
            expected = np.asarray(scene.convert("L"))
            self.assertEqual(scene.size, (50 * 3 * dpmm, 30 * 3 * dpmm))
        with pdfium.PdfDocument(str(path)) as pdf:
            page = pdf[0]
            bitmap = page.render(scale=3 * dpmm * 25.4 / 72)
            try:
                viewer = bitmap.to_pil().convert("L").crop((0, 0, *scene.size))
                diff = measure(expected, np.asarray(viewer), 3)
                self.assertEqual(diff["outside_tolerance_pixels"], 0, diff)
            finally:
                bitmap.close()
                page.close()

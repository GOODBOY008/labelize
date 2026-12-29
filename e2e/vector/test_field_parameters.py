"""Native text and independent viewer geometry for each field direction.

The external Labelary tests establish the source semantics. These checks
additionally reject a PDF-only regression that PNG comparison cannot detect.
"""
import json
import subprocess
import unittest

import numpy as np
from PIL import Image
import pypdfium2 as pdfium

from pdf_structure import inspect_pdf
from verify_corpus import measure
from verify_pdf import OUTPUT, check_searchable


CASES = {
    "bold": "SAVE17", "fit": "PRICE49", "shrink": "ROAST", "mixed": "Māket", "column": "有机绿茶",
    "route": "FR-EXP-0100-TST0", "route-reverse": "75T00",
    "h": "FIELDGAP", "r": "REVERSE", "v": "VERTICAL",
    "shaped-r": "REVERSE", "shaped-v": "VERTICAL",
    "r-block": "REVERSE", "r-wrapped": "REVERSE",
    "r-words": "FIRST SECOND THIRD", "shaped-r-words": "FIRST SECOND THIRD",
    # A bounded box sets its own orientation. Search must expose the
    # visible prefix, including a word split at the right edge.
    "r-clipped": "HIDDEN", "shaped-r-clipped": "HIDDEN",
    "r-clipped-word": "HIDDEN ABCDEFGH", "shaped-r-clipped-word": "HIDDEN ABCDEFGH",
}


class FieldParameterPdf(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.results = {}
        for name in CASES:
            for suffix in (".pdf", "-3x.png"):
                path = OUTPUT / f"field-parameter-{name}{suffix}"
                if not path.is_file():
                    raise FileNotFoundError(
                        f"{path}: run cargo test --features vector "
                        "--test e2e_field_parameter_pdf first"
                    )

    @classmethod
    def tearDownClass(cls):
        report = {
            "passed": sum("failure" not in result for result in cls.results.values()),
            "total": len(CASES),
            "cases": cls.results,
        }
        (OUTPUT / "field-parameter-pdf-report.json").write_text(
            json.dumps(report, indent=2) + "\n", encoding="utf-8"
        )

    def verify_flow(self, name):
        text = CASES[name]
        stem = f"field-parameter-{name}"
        path = OUTPUT / f"{stem}.pdf"
        result = {"source_text": text}
        self.results[name] = result
        try:
            summary = inspect_pdf(path)
            self.assertEqual(len(summary["pages"]), 1)
            page = summary["pages"][0]
            self.assertGreater(page["painted_text_runs"], 0, "native painting text required")
            if name in ("route", "route-reverse"):
                # The resident zero needs a corrected outline and a searchable
                # character. Its neighbors must keep their native ink.
                self.assertEqual(page["nonpainting_text_runs"], text.count("0"))
                self.assertEqual(page["painted_text_runs"], len(text) - text.count("0"))
            else:
                self.assertEqual(page["nonpainting_text_runs"], 0, "hidden text is not a substitute")
            self.assertEqual(page["image_draws"], 0, "text-only probe must not rasterize")
            self.assertTrue(page["fonts"], "used native fonts required")
            # inspect_pdf validates embedding and ToUnicode for every USED font,
            # following Form XObjects and rejecting unused-resource shortcuts.
            for value in (page["size_pt"][2] - page["size_pt"][0],
                          page["size_pt"][3] - page["size_pt"][1]):
                self.assertAlmostEqual(value, 80 * 72 / 25.4, delta=0.001)
            check_searchable(path, [text], exact=True)
            result["structure"] = page
            result["searchable_in_pdfium_and_poppler"] = True
            with Image.open(OUTPUT / f"{stem}-3x.png") as scene:
                self.assertEqual(scene.size, (1920, 1920))
                expected = np.asarray(scene.convert("L"))
                if "clipped" in name:
                    ys, xs = np.nonzero(expected < 128)
                    self.assertGreater(xs.size, 100, "text box has no visible ink")
                    self.assertGreaterEqual(xs.min(), 3 * 250)
                    self.assertLess(xs.max(), 3 * 400)
                    self.assertLess(ys.max(), 3 * (255 if name.endswith("word") else 200))
                if name in ("fit", "shrink"):
                    ys, xs = np.nonzero(expected < 128)
                    self.assertGreater(xs.size, 100)
                    x, y, w, h = (60, 80, 200, 62) if name == "fit" else (50, 60, 180, 39)
                    self.assertGreaterEqual(xs.min(), 3 * x)
                    self.assertGreaterEqual(ys.min(), 3 * y)
                    self.assertLess(xs.max(), 3 * (x + w))
                    self.assertLess(ys.max(), 3 * (y + h))
                    if name == "fit":
                        self.assertAlmostEqual(np.ptp(xs), 3 * w, delta=3)
                        self.assertAlmostEqual(np.ptp(ys), 3 * h, delta=3)
                if name in ("shaped-v", "column"):
                    ys, xs = np.nonzero(expected < 128)
                    self.assertGreater(np.ptp(ys), 3 * np.ptp(xs), "expected upright vertical text")
            with pdfium.PdfDocument(str(path)) as document:
                pdf_page = document[0]
                bitmap = pdf_page.render(scale=3 * 8 * 25.4 / 72)
                try:
                    viewer = bitmap.to_pil().convert("L")
                    raw_dimensions = viewer.size
                    # Match the corpus verifier: PDF float points can create an
                    # extra edge pixel. Use the declared source-dot canvas only.
                    declared = Image.new("L", (1920, 1920), 255)
                    declared.paste(viewer, (0, 0))
                    declared.save(OUTPUT / f"{stem}-pdfium-3x.png")
                    spatial = {"pdfium": measure(expected, np.asarray(declared), 3)}
                    spatial["pdfium"]["raw_dimensions"] = raw_dimensions
                finally:
                    bitmap.close()
                    pdf_page.close()
            poppler_stem = OUTPUT / f"{stem}-poppler-3x"
            subprocess.run(
                ["pdftoppm", "-singlefile", "-png", "-scale-to-x", "1920",
                 "-scale-to-y", "1920", str(path), str(poppler_stem)],
                check=True, capture_output=True,
            )
            with Image.open(poppler_stem.with_suffix(".png")) as viewer:
                self.assertEqual(viewer.size, (1920, 1920))
                spatial["poppler"] = measure(expected, np.asarray(viewer.convert("L")), 3)
            result["spatial"] = spatial
            for engine, metrics in spatial.items():
                self.assertEqual(metrics["outside_tolerance_pixels"], 0,
                                 f"{name}: {engine} ink outside one source dot: {metrics}")
        except Exception as error:
            result["failure"] = str(error)
            raise

    def test_overprinted_text_is_searchable_once(self):
        self.verify_flow("bold")

    def test_fitted_text_keeps_search_and_bounds(self):
        self.verify_flow("fit")
        self.verify_flow("shrink")

    def test_proportional_line_includes_extended_fallback(self):
        self.verify_flow("mixed")

    def test_asian_column_keeps_its_reading_order(self):
        self.verify_flow("column")

    def test_plain_zeros_keep_search_and_reverse_ink(self):
        for name in ("route", "route-reverse"):
            with self.subTest(name=name):
                self.verify_flow(name)

    def test_rotated_epl_backings_do_not_bleed_one_device_pixel(self):
        path = OUTPUT / "field-parameter-reverse-column.pdf"
        check_searchable(path, ["产地杭州", "请勿挤压", "保质期限"])
        info = inspect_pdf(path)["pages"][0]
        self.assertGreater(info["painted_text_runs"], 0)
        self.assertEqual(info["nonpainting_text_runs"], 0)
        self.assertEqual(info["image_draws"], 0)
        with pdfium.PdfDocument(str(path)) as document:
            page = document[0]
            bitmap = page.render(scale=3 * 8 * 25.4 / 72)
            try:
                ink = np.asarray(bitmap.to_pil().convert("L")) < 128
                # The rotated fields abut x=690 and y=1500. Check both
                # sides so a missing background cannot pass this probe.
                right = ink[835 * 3:883 * 3, :]
                bottom = ink[:, 6 * 3:78 * 3]
                self.assertTrue(right[:, 690 * 3 - 1].any())
                self.assertFalse(right[:, 690 * 3].any())
                self.assertTrue(bottom[1500 * 3 - 1, :].any())
                self.assertFalse(bottom[1500 * 3, :].any())
            finally:
                bitmap.close()
                page.close()

    def test_horizontal_gap_has_native_searchable_text(self):
        self.verify_flow("h")

    def test_reverse_flow_retains_logical_search_text(self):
        self.verify_flow("r")

    def test_vertical_flow_retains_logical_search_text(self):
        self.verify_flow("v")

    def test_shaped_fields_preserve_direction_and_searchable_text(self):
        for direction in ("shaped-r", "shaped-v"):
            with self.subTest(direction=direction):
                self.verify_flow(direction)

    def test_reverse_block_retains_logical_search_text(self):
        self.verify_flow("r-block")

    def test_reverse_wrapped_word_remains_searchable_across_lines(self):
        self.verify_flow("r-wrapped")

    def test_reverse_wrapped_words_retain_logical_order(self):
        for name in ("r-words", "shaped-r-words"):
            with self.subTest(name=name):
                self.verify_flow(name)

    def test_reverse_clipped_block_exposes_only_the_retained_text(self):
        for name in ("r-clipped", "shaped-r-clipped", "r-clipped-word", "shaped-r-clipped-word"):
            with self.subTest(name=name):
                self.verify_flow(name)


if __name__ == "__main__":
    unittest.main()

"""Controls for the full-page comparisons used by the two PDF readers."""
import unittest

import numpy as np
from PIL import Image, ImageFilter

from verify_corpus import expand_ink, measure


class InkCoverageTests(unittest.TestCase):
    def test_separate_passes_match_square_filter_at_both_scales(self):
        rng = np.random.default_rng(247)
        for shape in [(1, 1), (2, 5), (17, 23)]:
            corner = np.zeros(shape, dtype=bool)
            corner[0, -1] = True
            for mask in (corner, ~corner, rng.random(shape) < 0.08):
                original = mask.copy()
                for radius in (1, 3):
                    with self.subTest(shape=shape, radius=radius):
                        reference = Image.fromarray(original.astype(np.uint8)).filter(
                            ImageFilter.MaxFilter(2 * radius + 1)
                        )
                        np.testing.assert_array_equal(expand_ink(mask, radius), np.asarray(reference))
                        np.testing.assert_array_equal(mask, original)

    def test_one_source_dot_includes_the_corner_but_not_the_next_pixel(self):
        for scale in (1, 3):
            a = np.full((13, 19), 255, dtype=np.uint8)
            a[0, 0] = 127
            b = np.full_like(a, 255)
            b[scale, scale] = 0
            covered = measure(a, b, scale)
            self.assertEqual(covered["outside_tolerance_pixels"], 0)
            self.assertEqual(covered["bbox_delta"], scale)
            self.assertEqual(covered["ink_iou"], 0.0)

            b[scale, scale] = 128
            b[scale, scale + 1] = 0
            missed = measure(a, b, scale)
            self.assertEqual(missed["outside_tolerance_pixels"], 2)
            self.assertEqual(missed["bbox_delta"], scale + 1)

    def test_blank_pages_and_one_sided_ink(self):
        blank = np.full((4, 7), 255, dtype=np.uint8)
        both = measure(blank, blank)
        self.assertEqual(both["ink_iou"], 1)
        self.assertEqual(both["bbox_delta"], 0)
        ink = blank.copy()
        ink[-1, -1] = 0
        for left, right in ((blank, ink), (ink, blank)):
            result = measure(left, right)
            self.assertIsNone(result["bbox_delta"])
            self.assertEqual(result["outside_tolerance_pixels"], 1)

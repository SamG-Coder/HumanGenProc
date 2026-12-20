"""Geometry and intensity checks independent of local model files."""
import unittest
import numpy as np

import compare


class TestMetrics(unittest.TestCase):
    def test_scan_conversion(self):
        xy = np.array([[2., 3.], [12., 3.], [12., 6.], [2., 6.]])
        faces = np.array([[0, 1, 2], [0, 3, 2]])
        mask = compare.silhouette(xy, faces)
        self.assertTrue(mask[3:6, 2:12].all())
        self.assertEqual(mask.sum(), 30)

    def test_edges_detect_offsets_without_alignment(self):
        mask = np.zeros((32, 100), dtype=bool)
        mask[:, 21:73] = True
        ref = np.repeat(mask[:, :, None].astype(float), 3, axis=2) * 100
        for delta in (0, 2, -4):
            candidate = np.roll(ref, delta, axis=1)
            result = compare.edges(ref, candidate, mask, np.zeros(32, dtype=bool))
            self.assertEqual(result["matched"], 64)
            self.assertEqual(result["mean_abs_px"], abs(delta))

    def test_channel_errors(self):
        a = np.zeros((1, 2, 3))
        b = np.array([[[0., 0., 6.], [0., 0., 0.]]])
        errors = compare.rgb_errors(a, b, np.ones((1, 2), dtype=bool))
        self.assertEqual(errors["mae"], 1)
        self.assertEqual(errors["exact_fraction"], .5)

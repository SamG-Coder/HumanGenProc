"""Portable ocular driver and snapshot regression tests."""

import json
import math
import unittest
from pathlib import Path

from verify import pivot, verify


class GazeTests(unittest.TestCase):
    def setUp(self):
        self.sample = json.loads(Path(__file__).with_name("summary.json").read_bytes())

    def test_observed_controls(self):
        verify(self.sample)

    def test_mirrored_eye_rejected(self):
        self.sample["audit"]["converge"]["angles"]["L"][2] = 5
        with self.assertRaises(ValueError):
            verify(self.sample)

    def test_stalled_lash_rejected(self):
        self.sample["audit"]["down"]["hair_mm"]["Upper lashes R"] = 0
        with self.assertRaises(ValueError):
            verify(self.sample)

    def test_combined_limit(self):
        pitch, _, yaw = pivot("L", [55, 48, 0])
        self.assertAlmostEqual(math.hypot(pitch / 47.3, yaw / 54.4), 1)
        self.assertLess(yaw, 54.4)
        self.assertAlmostEqual(pivot("R", [55, 0, 0])[2], 53.3)
        self.assertAlmostEqual(pivot("L", [0, -60, 0])[0], 59.5)

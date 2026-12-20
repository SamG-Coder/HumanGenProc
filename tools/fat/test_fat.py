"""Negative tests for snapshot bookkeeping and coverage checks."""
import json
import struct
import unittest
from pathlib import Path

from verify import heights, verify


class FatTests(unittest.TestCase):
    def setUp(self):
        self.index = json.loads(Path(__file__).with_name("baseline.json").read_bytes())

    def test_missing_snapshot(self):
        del self.index["states"]["25"]
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            verify(self.index)

    def test_repeated_capture(self):
        self.index["states"]["28"]["sha256"] = self.index["states"]["27"]["sha256"]
        with self.assertRaisesRegex(ValueError, "digest"):
            verify(self.index)

    def test_missing_lining(self):
        self.index["states"]["22"]["meshes"].remove(1001)
        with self.assertRaisesRegex(ValueError, "Layout"):
            verify(self.index)

    def test_detached_root(self):
        self.index["states"]["29"]["max_root_error_mm"] = 0.002
        with self.assertRaisesRegex(ValueError, "Root drift"):
            verify(self.index)

    def test_protected_band(self):
        data = struct.pack("<6f", 0, 0.75, 0, 0, 1.2, 0)
        self.assertEqual(heights(data, 0, [0]), (0.75, 0.75))
        with self.assertRaisesRegex(ValueError, "protected band"):
            heights(data, 0, [0, 1])

import json
import unittest
from pathlib import Path

from verify import verify


class QualityTests(unittest.TestCase):
    def setUp(self):
        self.summary = json.loads(Path(__file__).with_name("baseline.json").read_bytes())

    def test_missing_layer(self):
        self.summary["layers"].pop("Cranium")
        with self.assertRaises(ValueError):
            verify(self.summary)

    def test_false_subdivision(self):
        self.summary["layers"]["Cranium"]["subdivided"] = 1
        with self.assertRaises(ValueError):
            verify(self.summary)

    def test_vertex_loss(self):
        self.summary["layers"]["Cranium"]["base_vertices"] -= 1
        self.summary["total"]["base_vertices"] -= 1
        with self.assertRaises(ValueError):
            verify(self.summary)

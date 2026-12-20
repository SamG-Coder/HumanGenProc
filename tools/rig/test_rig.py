import json
import unittest
from verify import HERE, verify


class RigTests(unittest.TestCase):
    def setUp(self):
        self.report = json.loads((HERE / "baseline.json").read_bytes())

    def test_changed_links(self):
        for field in ("unweighted", "parent_differences", "no_driver_reference", "nonunit"):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, field):
                verify(dict(self.report, **{field: 1}))

    def test_missing_layer(self):
        del self.report["layers"]["Spine"]
        with self.assertRaisesRegex(ValueError, "Layer"):
            verify(self.report)

    def test_bad_endpoint(self):
        with self.assertRaisesRegex(ValueError, "tail"):
            verify(dict(self.report, largest_tail_delta_mm=0.01))

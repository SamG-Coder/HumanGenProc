import unittest
from verify import check


class MotionTests(unittest.TestCase):
    def setUp(self):
        self.state = {"meshes": list(range(2164)), "bytes": 97971984}
        self.audit = {"layers": {
            str(i): {"changed": n, "count": n, "max_mm": 20}
            for i, n in enumerate([80] * 24 + [244])
        }, "max_root_mm": 0, "retriangulated": []}

    def test_order(self):
        check(self.state, self.audit)
        self.state["meshes"].reverse()
        with self.assertRaises(ValueError):
            check(self.state, self.audit)

    def test_missing_movement(self):
        self.audit["layers"]["1"]["changed"] -= 1
        with self.assertRaises(ValueError):
            check(self.state, self.audit)

    def test_anchor_or_topology(self):
        for k, v in (("max_root_mm", 0.1), ("retriangulated", [1])):
            with self.assertRaises(ValueError):
                check(self.state, {**self.audit, k: v})

"""A synthetic bent fibre and a short neighbour, independent of Blender access."""
import unittest
from copy import deepcopy

from check import audit


def setup():
    points = [[0, 0, 0], [0, .002, 0], [.004, .002, 0], [.004, .003, 0]]
    source = {
        "vertices": [[0, 0, 0], [1, 0, 0], [0, 0, -1]],
        "triangles": [[0, 1, 2]],
        "strands": [
            {"id": 0, "triangle": 0, "weights": [1, 0, 0], "points": points},
            {"id": 1, "triangle": 0, "weights": [0, 1, 0], "points": [[1, 0, 0], [1, .001, 0]]},
        ],
    }
    oracle = {"cap_m": .003, "strands": [
        {"id": 0, "before_m": .007, "after_m": .003, "tip": [.001, .002, 0]},
        {"id": 1, "before_m": .001, "after_m": .001, "tip": [1, .001, 0]},
    ]}
    cut = deepcopy(source)
    cut["strands"][0]["points"][2:] = [[.001, .002, 0], [.001, .002, 0]]
    capture = {
        "before": deepcopy(source), "preview": cut, "applied": deepcopy(cut),
        "undone": deepcopy(source), "uploads": [[4, 9, 1], [4, 18, 2], [4, 18, 3], [4, 27, 4]],
    }
    return source, oracle, capture, deepcopy(capture)


class AuditTests(unittest.TestCase):
    def test_curved_and_short_guides(self):
        report = audit(*setup())
        self.assertEqual(report["expected_shortened"], 1)
        self.assertEqual(report["max_errors_m"]["web.preview"]["arc"], 0)

    def test_oracle_must_be_geometrically_correct(self):
        source, oracle, native, web = setup()
        oracle["strands"][0]["tip"] = [0, .003, 0]
        with self.assertRaisesRegex(ValueError, "oracle tip"):
            audit(source, oracle, native, web)

    def test_mutations(self):
        for key in ("stale", "detached", "missing", "nonfinite", "incorrect_prefix", "ids"):
            with self.subTest(key=key):
                source, oracle, native, web = setup()
                for state in ("preview", "applied"):
                    guides = web[state]["strands"]
                    if key == "stale":
                        web[state] = deepcopy(source)
                    elif key == "detached":
                        guides[0]["points"][0][1] += .00001
                    elif key == "missing":
                        guides.pop()
                    elif key == "nonfinite":
                        guides[1]["points"][-1][2] = float("nan")
                    elif key == "incorrect_prefix":
                        guides[0]["points"][1] = [.001, 0, 0]  # same length and final point
                    elif key == "ids":
                        guides[1]["id"] = 0
                with self.assertRaises(ValueError):
                    audit(source, oracle, native, web)

    def test_uploads(self):
        for row in ([8, 18, 2], [4, 9, 2], [4, 19, 2]):
            with self.subTest(row=row):
                source, oracle, native, web = setup()
                native["uploads"][1] = row
                with self.assertRaises(ValueError):
                    audit(source, oracle, native, web)

    def test_undo_is_exact(self):
        source, oracle, native, web = setup()
        native["undone"]["strands"][0]["points"][1][0] = 1e-8
        with self.assertRaisesRegex(ValueError, "undo mismatch"):
            audit(source, oracle, native, web)

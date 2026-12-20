import math
import unittest

from chin_oracle import trim


class ArcLengthTests(unittest.TestCase):
    GUIDE = {"id": 42, "points": [[0, 0, 0], [0, 2, 0], [0, 2, -4]]}

    def test_cut_around_corner(self):
        self.assertEqual(trim(self.GUIDE, 3),
                         {"id": 42, "before_m": 6, "after_m": 3, "tip": [0, 2, -1]})

    def test_exact_knot(self):
        self.assertEqual(trim(self.GUIDE, 2)["tip"], [0, 2, 0])

    def test_no_extension(self):
        self.assertEqual(trim(self.GUIDE, 7)["tip"], [0, 2, -4])
        self.assertEqual(trim(self.GUIDE, 7)["after_m"], 6)

    def test_invalid_cap(self):
        for value in (-1, 0, math.nan, math.inf):
            with self.subTest(value=value), self.assertRaises(ValueError):
                trim(self.GUIDE, value)

    def test_invalid_points(self):
        for tip in ([0, 0, 0], [0, 0], [0, math.nan, 4]):
            with self.subTest(tip=tip), self.assertRaises(ValueError):
                trim({"id": 0, "points": [[0, 0, 0], tip]}, 3)

import unittest

from check_pack import layout


class PackTests(unittest.TestCase):
    def setUp(self):
        self.data = {
            "meshes": [
                dict(name="Quad", vertices=4, triangles=2, polygons=1, materials=["Test"], offset=0),
            ],
            "hair": [
                dict(name="Off", points=2, strands=0, offset=84),
                dict(name="On", points=3, strands=2, offset=84),
            ],
        }

    def test_quad_and_inactive_region(self):
        self.assertEqual(layout(self.data), 228)

    def test_alignment(self):
        self.data["hair"][1]["offset"] += 4
        with self.assertRaises(ValueError):
            layout(self.data)

    def test_reject_duplicate(self):
        self.data["hair"][1]["name"] = "Off"
        with self.assertRaises(ValueError):
            layout(self.data)

    def test_reject_negative_count(self):
        self.data["hair"][1]["strands"] = -1
        with self.assertRaises(ValueError):
            layout(self.data)

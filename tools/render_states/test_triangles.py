import unittest

from triangles import patch
from verify import patch_count


class PatchTest(unittest.TestCase):
    def test_roundtrip(self):
        meshes = {7: {"vertices": 9, "triangles": 10}}
        data = patch(7, [(1, 0, 2, 1), (9, 5, 8, 3)])
        self.assertEqual(patch_count(data, meshes), 2)
        self.assertEqual(patch_count(b"", meshes), 0)
        for bad in (data + data, patch(8, [(1, 0, 2, 1)]),
                    patch(7, [(1, 9, 0, 2)]), patch(7, [(10, 1, 2, 3)])):
            with self.assertRaises(ValueError):
                patch_count(bad, meshes)

    def test_repeated_triangle(self):
        with self.assertRaises(ValueError):
            patch(1, [(2, 0, 1, 2), (2, 2, 0, 1)])

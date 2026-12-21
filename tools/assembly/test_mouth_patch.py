"""Topology and measurement checks for the T09 mouth extraction."""

from pathlib import Path
import unittest

try:
    import numpy as np
except ModuleNotFoundError:
    np = None
else:
    if __package__:
        from . import mouth_patch as mouth
        from .pack_detail import WEIGHT_MAX, quantize
    else:
        import mouth_patch as mouth
        from pack_detail import WEIGHT_MAX, quantize


def fixture():
    """A creased sheet with a finite central ridge and two synthetic arches."""
    x, y = np.meshgrid(np.arange(-40., 41.), np.arange(-20., 21.) + 0.25)
    ridge = np.clip((29 - np.abs(x)) / 6, 0, 1)
    relief = ridge * (np.exp(-((y - 6) / 3) ** 2) + np.exp(-((y + 5) / 3) ** 2))
    coords = np.column_stack([x.ravel(), y.ravel() + 1537, (110 + 4 * relief).ravel()])
    # Use the same index namespace as the private pack, with no body data.
    v = np.zeros((134709, 3))
    v[8:8 + len(coords)] = coords
    start = np.arange(8, 8 + len(coords)).reshape(x.shape)[:-1, :-1].ravel()
    f = np.vstack([np.column_stack((start, start + 1, start + 82)),
                   np.column_stack((start, start + 82, start + 81))]).astype("<u4")
    upper = np.array([[i, 1536, 97 - i * i / 100] for i in range(-33, 34)])
    lower = upper + [0, 1, -2]
    tongue = np.array([[0, 1530, 55], [0, 1530, 89]])
    return v, f, upper, lower, tongue


def check_bindings(test, v, f, patch, body):
    """Reconstruct the exact quantised binding used in the renderer."""
    ids = patch["anchors"]
    w = (quantize(patch["weights"]).astype("float32") / WEIGHT_MAX)[:, :, None]
    old = np.asarray(v / 1000, dtype="<f4")
    fresh = np.asarray(body / 1000, dtype="<f4")
    delta = patch["points"] - np.sum(old[ids] * w, axis=1)
    points = delta + np.sum(fresh[ids] * w, axis=1)
    k = patch["classes"]
    np.testing.assert_array_equal(points[k == 1], points[k == 2])
    np.testing.assert_allclose(points[k < 3], np.sum(fresh[ids] * w, axis=1)[k < 3], atol=5e-7)

    # Each terminal triangle is divided in two, each inner one in three.
    n = len(patch["remove"])
    triangle = np.repeat(patch["remove"], [2] + [3] * (n - 2) + [2])
    exterior = patch["triangles"][:len(triangle)]

    def normals(verts):
        a, b, c = verts.astype("float64").transpose(1, 0, 2)
        return np.cross(b - a, c - a)

    before = normals(fresh[f[triangle]])
    faces = np.vstack([fresh, points])[exterior]
    after = normals(faces)
    test.assertTrue((np.sum(before * after, axis=1) > 0).all(), "Inverted lip triangle")
    longest = np.linalg.norm(faces - np.roll(faces, 1, axis=1), axis=2).max(axis=1)
    altitude = np.linalg.norm(after, axis=1) / longest
    test.assertGreater(altitude.min(), 0.000005, "Sub-five-micrometre lip sliver")
    original_area = np.linalg.norm(normals(fresh[f[patch["remove"]]]), axis=1).sum()
    test.assertAlmostEqual(np.linalg.norm(after, axis=1).sum() / original_area, 1, delta=1e-4)


@unittest.skipIf(np is None, "Offline extraction requires NumPy")
class MouthPatchTests(unittest.TestCase):
    def test_closed_endpoints_and_unchanged_surface(self):
        v, f, upper, lower, tongue = fixture()
        patch = mouth.build(v, f, upper, lower, tongue)
        self.assertEqual(set(patch["classes"]), {0, 1, 2, 3, 4})
        self.assertEqual(np.count_nonzero(patch["classes"] == 0), 2)
        self.assertEqual(mouth.oriented_boundary(patch["triangles"]),
                         mouth.oriented_boundary(f[patch["remove"]]))
        check_bindings(self, v, f, patch, v)
        check_bindings(self, v, f, patch, v * [1.04, 1, 1.02] + [0, -0.8, 1])

    def test_incomplete_interior_is_rejected(self):
        v, f, upper, lower, tongue = fixture()
        with self.assertRaisesRegex(ValueError, "depth"):
            mouth.build(v, f, upper, lower, tongue + [0, 0, 33])

    def test_no_crease_is_rejected(self):
        v, f, upper, lower, tongue = fixture()
        v[:, 2] = 110
        with self.assertRaisesRegex(ValueError, "corners"):
            mouth.build(v, f, upper, lower, tongue)

    @unittest.skipUnless((Path(__file__).resolve().parents[2] / ".local/fat/32.bin").exists(),
                         "Private body states required")
    def test_all_approved_compositions(self):
        local = Path(__file__).resolve().parents[2] / ".local"
        v, f, upper, lower, tongue = mouth.sources(local / "assembly")
        patch = mouth.build(v, f, upper, lower, tongue)
        for percent in range(12, 33):
            with self.subTest(percent=percent):
                if percent == 12:
                    body = v
                else:
                    # The fat stream already stores engine-space metres.
                    body = np.fromfile(local / f"fat/{percent}.bin", "<f4", count=3 * len(v),
                                       offset=12 * (266198 + 6552)).reshape(-1, 3).astype(float) * 1000
                check_bindings(self, v, f, patch, body)

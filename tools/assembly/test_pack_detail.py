"""Synthetic HGD1 fixtures. No private geometry or Blender installation needed."""

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

try:
    import numpy as np
except ModuleNotFoundError:
    np = None
else:
    if __package__:
        from . import pack_detail as detail
    else:
        import pack_detail as detail


@unittest.skipIf(np is None, "The offline mesh packer requires NumPy")
class DetailTests(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.directory = Path(work.name)
        self.rest = self.directory / "rest.npy"
        self.skin = np.zeros((134709, 3), dtype="<f4")
        self.skin[8:11] = [[0, 0.10, 0], [0.01, 0.10, 0], [0, 0.11, 0]]
        np.save(self.rest, self.skin)
        self.arrays = {
            "remove": np.array([24], "<u4"),
            "points": np.array([[0.005, 0.105, 0.002]], "<f4"),
            "anchors": np.array([8], "<u4"),
            "triangles": np.array([[8, 9, 134709], [9, 10, 134709], [10, 8, 134709]], "<u4"),
        }

    def source(self, file="patch.npz", **overrides):
        path = self.directory / file
        np.savez_compressed(path, **(self.arrays | overrides))
        return path

    def test_single_anchor_and_merged_local_indices(self):
        a = self.source()
        b = self.source("second.npz", remove=np.array([13], ">u4"),
                        triangles=np.array([[10, 9, 134709]], ">u4"),
                        anchors=np.array([[8, 9, 10]], ">u4"),
                        weights=np.array([[0.2, 0.3, 0.5]], ">f4"), classes=np.array([7], "u1"))
        raw = detail.pack(self.rest, [a, b])
        self.assertEqual(detail.pack(self.rest, [a, b]), raw)
        self.assertEqual(len(raw), 16 + 8 + 2 * 28 + 4 * 12)
        self.assertEqual(struct.unpack_from("<4s5I", raw), (b"HGD1", 2, 2, 4, 13, 24))
        first = struct.unpack_from("<3f4I", raw, 24)
        np.testing.assert_array_equal(first[:3], self.arrays["points"][0] - self.skin[8])
        self.assertEqual(first[3:], (0, (16383 << 18) | 8, 8, 8))
        second = struct.unpack_from("<3f4I", raw, 52)
        self.assertEqual(second[3], 7)
        words = np.array(second[4:], "uint32")
        self.assertEqual((words & 0x3ffff).tolist(), [8, 9, 10])
        self.assertEqual(int((words >> 18).sum()), 16383)
        weights = (words >> 18).astype("float32") / 16383
        np.testing.assert_allclose(weights, [0.2, 0.3, 0.5], atol=1 / 16383)
        rebuilt = (self.skin[8:11] * weights[:, None]).sum(axis=0) + second[:3]
        np.testing.assert_allclose(rebuilt, self.arrays["points"][0], rtol=0, atol=1e-7)
        np.testing.assert_array_equal(np.frombuffer(raw, "<u4", offset=80).reshape(-1, 3),
                                      np.vstack([self.arrays["triangles"], [10, 9, 134710]]))

    def test_random_anchor_weights_preserve_sum(self):
        rng = np.random.default_rng(91)
        weights = rng.dirichlet([0.4, 0.4, 0.4], 5000).astype("float32")
        stored = detail.quantize(weights)
        self.assertTrue((stored.sum(axis=1) == 16383).all())
        self.assertLessEqual(np.max(np.abs(stored / 16383 - weights)), 1 / 16383)

    def test_measured_clearance_embeds_class_and_clamps_to_micrometres(self):
        for metres, microns in [(0., 0), (0.0000005, 1), (0.0034567, 3456), (0.08, 65535)]:
            source = self.source(clearance=np.array([metres], "<f4"), classes=np.array([8], "u1"))
            raw = detail.pack(self.rest, [source])
            self.assertEqual(struct.unpack_from("<I", raw, 32)[0], (microns << 16) | 8)

    def test_opposed_surfaces_bound_thickness_without_moving_skin(self):
        # Two opposite faces 6 mm apart across a spatial cell boundary.
        lower = np.array([[0., 0.104, 0.], [0.004, 0.104, 0.], [0., 0.104, 0.004]], "<f4")
        points = np.vstack((lower, lower + [0., 0.006, 0.])).astype("<f4")
        faces = np.array([[0, 1, 2], [3, 5, 4]], "<u4") + detail.VERTICES
        clearance = np.full(6, 0.0044, "<f4")
        clearance[0] = 0.0012
        measured = detail.thickness_limit(self.skin, points, faces, clearance)
        np.testing.assert_allclose(measured, [0.0012] + [0.0021] * 5, atol=1e-8)
        np.testing.assert_array_equal(points[:3], lower)
        np.testing.assert_array_equal(clearance[1:], np.full(5, 0.0044, "<f4"))
        np.testing.assert_array_equal(
            detail.thickness_limit(self.skin, points, faces[:, ::-1], clearance), clearance
        )

    def test_disallows_overlap_unknown_fields_and_bad_arrays(self):
        path = self.source()
        with self.assertRaisesRegex(ValueError, "Overlapping"):
            detail.pack(self.rest, [path, path])
        with self.assertRaisesRegex(ValueError, "No detail"):
            detail.pack(self.rest, [])
        for invalid in [
            {"remove": np.array([], "<u4")},
            {"remove": np.array([11], "<u4")},
            {"remove": np.array([268845], "<u4")},
            {"remove": np.array([23, 23], "<u4")},
            {"anchors": np.array([7], "<u4")},
            {"anchors": np.array([134709], "<u4")},
            {"anchors": np.array([-1], "<i4")},
            {"classes": np.array([5], "u1")},
            {"classes": np.array([9], "u1")},
            {"classes": np.array([1], "u1")},
            {"classes": np.array([1, 2], "u1")},
            {"clearance": np.array([-0.001], "<f4")},
            {"clearance": np.array([np.nan], "<f4")},
            {"clearance": np.array([0., 0.], "<f4")},
            {"points": np.array([[0, np.nan, 0]], "<f4")},
            {"points": np.array([[0, 1212, 0]], "<f4")},
            {"points": np.array([[0.15, 0.10, 0]], "<f4")},
            {"points": np.array(["item"], object)},
            {"points": np.zeros((1, 3), "float64")},
            {"triangles": np.array([[8, 9, 134710]], "<u4")},
            {"triangles": np.array([[7, 9, 134709]], "<u4")},
            {"triangles": np.array([[9, 9, 134709]], "<u4")},
            {"triangles": np.array([[9, 8, 134709], [8, 9, 134709]], "<u4")},
            {"triangles": np.array([[9, 8, 134709], [9, 10, 134709]], "<u4")},
            {"triangles": np.array([[8, 9, 10]], "<u4")},
            {"weights": np.array([[1, 0, 0]], "<f4")},
            {"metadata": np.array([1])},
        ]:
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                detail.pack(self.rest, [self.source(**invalid)])

    def test_bad_weights(self):
        for weights in ([0.4, 0.4, 0.4], [0, 0, 0], [-0.2, 0.6, 0.6], [1, np.inf, 0]):
            path = self.source(anchors=np.array([[8, 9, 10]], "<u4"),
                               weights=np.array([weights], "<f4"))
            with self.subTest(weights=weights), self.assertRaisesRegex(ValueError, "anchor weights"):
                detail.pack(self.rest, [path])

    def test_assembly_requires_a_watertight_join_to_retained_faces(self):
        original = np.array([[8, 9, 10], [9, 8, 11], [10, 9, 12], [8, 10, 13]], "<u4")
        replacement = self.arrays["triangles"]
        detail.check_triangles(replacement, original, [0])
        with self.assertRaisesRegex(ValueError, "open T09 seam"):
            detail.check_triangles(replacement[:-1], original, [0])
        with self.assertRaisesRegex(ValueError, "retained T09 edge"):
            detail.check_triangles(replacement[:, ::-1], original, [0])

    def test_limits_and_rest_inventory(self):
        path = self.source()
        with patch.object(detail, "MAX_BYTES", 83), self.assertRaisesRegex(ValueError, "8 MiB"):
            detail.pack(self.rest, [path])
        with patch.object(detail, "MAX_BYTES", 84):
            self.assertEqual(len(detail.pack(self.rest, [path])), 84)
        np.save(self.rest, self.skin[:-1])
        with self.assertRaisesRegex(ValueError, "rest shape"):
            detail.pack(self.rest, [path])

    def test_cli_rejects_overwrite(self):
        target = self.directory / "detail.bin"
        args = ["pack_detail", "--rest", str(self.rest), "--output", str(target), str(self.source())]
        with patch("sys.argv", args), redirect_stdout(StringIO()), redirect_stderr(StringIO()):
            detail.main()
            original = target.read_bytes()
            self.assertEqual(original[:4], b"HGD1")
            with self.assertRaises(SystemExit) as error:
                detail.main()
            self.assertEqual(error.exception.code, 2)
            self.assertEqual(target.read_bytes(), original)

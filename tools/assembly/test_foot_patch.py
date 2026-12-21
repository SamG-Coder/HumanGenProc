"""Synthetic and optional private regressions for the T09 toe reconstruction."""

from pathlib import Path
import unittest

try:
    import numpy as np
    import fast_simplification
    from scipy.sparse import csr_matrix, csgraph
    import skimage
    import trimesh
except ModuleNotFoundError:
    np = None
else:
    if __package__:
        from . import foot_patch as foot
    else:
        import foot_patch as foot


LOCAL = Path(__file__).resolve().parents[2] / ".local"


@unittest.skipIf(np is None, "Requires offline surface extraction dependencies")
class FootPatchTests(unittest.TestCase):
    def test_cleft_is_first_connection_between_plate_seeds(self):
        # Three adjacent strips first connect at two different depths.
        v = []
        f = []
        for digit in range(3):
            start = len(v)
            for depth in range(5):
                i = len(v)
                v.extend([[digit * 4 + x, -200 + depth, 0.] for x in range(2)])
                if depth:
                    f.extend([[i - 2, i - 1, i], [i, i - 1, i + 1]])
            if digit:
                i = start + digit * 2
                f.append([i, i - 9, i + 2])
        v = np.array(v)
        nails = [v[[i]] for i in (0, 10, 20)]
        clefts = list(foot._clefts(v, np.array(f), nails))
        self.assertEqual([c[0] for c in clefts], [-199, -198])
        with self.assertRaisesRegex(ValueError, "interdigital"):
            list(foot._clefts(v, np.array(f[:-1]), nails))

    def test_strip_winding_preserves_different_boundary_counts(self):
        def ring(count, y):
            theta = np.arange(count) * (2 * np.pi / count)
            return np.column_stack([np.cos(theta), np.full(count, y), np.sin(theta)])

        a = np.arange(5)
        b = np.arange(5, 14)
        points = np.vstack([ring(len(a), 0), ring(len(b), 1)])
        strip = foot._join(points, a, b)
        self.assertEqual(len(strip), len(points))
        edges = set(map(tuple, foot._boundary(strip)))
        self.assertEqual(edges, set(zip(a, np.roll(a, -1))) | set(zip(np.roll(b, -1), b)))

    def test_invalid_cut_boundaries_are_rejected(self):
        with self.assertRaisesRegex(ValueError, "Non-manifold"):
            foot._boundary(np.array([[0, 1, 2], [1, 0, 3], [0, 1, 4]]))
        with self.assertRaisesRegex(ValueError, "number"):
            foot._loop(np.array([[0, 1], [1, 0], [2, 3], [3, 2]]))
        with self.assertRaisesRegex(ValueError, "winding"):
            foot._loop(np.array([[0, 1], [0, 2]]))

    def test_nearest_triangle_and_exact_corner(self):
        # A distant centroid can still have the closest face.
        v = np.array([[0., 0., 0.], [100., 0., 0.], [0., 100., 0.],
                      [0., 0., 2.], [1., 0., 2.], [0., 1., 2.]])
        f = np.array([[0, 1, 2], [3, 4, 5]])
        points = np.array([[.2, .2, .5], [0., 0., 2.]])
        bindings, weights = foot._bind(v, f, points)
        np.testing.assert_equal(bindings, f)
        np.testing.assert_allclose(weights, [[.996, .002, .002], [1., 0., 0.]])
        np.testing.assert_allclose(weights.sum(1), 1.)

    def test_label_transfer_rejects_detached_and_underlying_toe(self):
        plate = np.array([[-2., 0., -2.], [2., 0., -2.], [0., 0., 2.]])
        fold = np.array([[-2., 0., -2.], [2., 0., -2.], [0., 0., -1.]])
        tri = np.array([[0, 1, 2]])
        points = np.array([[0., 0., 0.], [.1, 0., 0.], [0., 0., -1.5],
                           [.2, 0., 0.], [0., -5., 0.], [0., 0., 0.]])
        normals = np.tile([0., 1., 0.], (len(points), 1))
        normals[-1] *= -1
        graph = csr_matrix((np.ones(4), ([1, 2, 4, 5], [0, 0, 0, 0])), shape=(6, 6))
        label = foot._classes(points, normals, graph + graph.T, [(plate, tri)], [(fold, tri)])
        np.testing.assert_equal(label, [7, 7, 8, 0, 0, 0])

    @unittest.skipUnless((LOCAL / "feet-qa/registered.npz").is_file(), "Private patch required")
    def test_private_webs_plates_and_fit(self):
        with np.load(LOCAL / "feet-qa/registered.npz") as patch:
            points = patch["points"].astype(float) * 1000.
            faces = patch["triangles"].astype(int) - 134709
            faces = faces[(faces >= 0).all(1)]
            mesh = trimesh.Trimesh(points, faces, process=False)
            self.assertEqual(len(mesh.split(only_watertight=False)), 2)
            self.assertLess(mesh.face_adjacency_angles.max(), np.pi / 2)
            self.assertGreater(mesh.area_faces.min(), .05)
            self.assertGreater(patch["clearance"].min(), .001)
            self.assertTrue((patch["weights"] >= 0).all())
            np.testing.assert_allclose(patch["weights"].sum(1), 1., atol=1e-6)
            self.assertLess(patch["anchors"].max(), 134709)
            a, b = mesh.edges_unique.T
            graph = csr_matrix((np.ones(len(a)), (a, b)), shape=(len(points),) * 2)
            for side in (1, -1):
                region = points[:, 0] * side > 0
                self.assertTrue((patch["classes"][region] == 8).any())
                nails = region & (patch["classes"] == 7)
                count, _ = csgraph.connected_components(graph[nails][:, nails], directed=False)
                self.assertEqual(count, 5)
            # The fifth toe ends before the first and second have separated.
            # Several sections are necessary to check all four clefts.
            for depth, per_foot in [(142, 1), (154, 2), (163, 3), (178, 4), (190, 3),
                                    (199, 2), (206, 1)]:
                section = mesh.section([0, 0, 1], [0, 0, depth])
                for side in (1, -1):
                    loops = [p for p in section.discrete if p[0, 0] * side > 0]
                    self.assertEqual(len(loops), per_foot)
                    self.assertTrue(all(np.allclose(p[0], p[-1]) for p in loops))


if __name__ == "__main__":
    unittest.main()

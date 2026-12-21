"""Synthetic tests for the offline hand registration and local skin grid."""

from pathlib import Path
import unittest

try:
    import numpy as np
    import fast_simplification
    import scipy
    import skimage
    import trimesh
except ModuleNotFoundError:
    np = None
else:
    if __package__:
        from . import hand_patch as hand
        from . import digit_skin as digits
        from .voxel_skin import inside
    else:
        import hand_patch as hand
        import digit_skin as digits
        from voxel_skin import inside


@unittest.skipIf(np is None, "Requires offline surface extraction dependencies")
class HandPatchTests(unittest.TestCase):
    def test_three_axis_votes_keep_small_gaps(self):
        # One missing end face should only affect one projection.
        box = trimesh.creation.box([2.2, 3.3, 3.1])
        box.apply_translation([2.2, 3.1, 3.2])
        box.update_faces(box.face_normals[:, 2] != -1)
        shifted = box.copy().apply_translation([4, 0, 0])
        pair = trimesh.util.concatenate([box, shifted])
        mask = inside(pair.vertices, pair.faces, np.zeros(3), .5, (19, 15, 15))
        self.assertTrue(mask[4, 6, 6])
        self.assertFalse(mask[8, 6, 6])
        self.assertTrue(mask[12, 6, 6])

    def test_mixed_pose_triangle_projection(self):
        # The second channel encodes motion. An exact fit in rest space
        # alone does not imply that a moving surface follows the same joint.
        tri = np.array([[[0., 0., 0., 0., 0., 0.],
                         [1., 0., 0., 3., 0., 0.],
                         [0., 1., 0., 0., 3., 0.]]])
        x = np.array([[.4, .1, 0., 1.2, .3, 0.],
                      [.4, .1, 0., -3., -3., 0.]])
        distance, weights = hand._closest(x, np.repeat(tri, len(x), axis=0))
        self.assertAlmostEqual(distance[0], 0)
        np.testing.assert_allclose(weights, [[.5, .4, .1], [1, 0, 0]])
        np.testing.assert_allclose(weights.sum(axis=1), 1)

    def test_motion_keeps_millimetres_and_direction(self):
        q = np.array([[0., 0., 0., 1.], [.01, .02, .003, 0.]])
        np.testing.assert_allclose(digits.transform(np.array([2, 5, 8]), q), [22, 45, 14])

    def test_disjoint_and_reversed_seams_rejected(self):
        with self.assertRaisesRegex(ValueError, "Disconnected"):
            hand._boundary(np.array([[0, 1, 2], [3, 4, 5]]))
        with self.assertRaisesRegex(ValueError, "boundary"):
            hand._boundary(np.array([[0, 1, 2], [0, 1, 3]]))

    def test_reversed_wrist_seam_recovers_original_bindings(self):
        # Two synthetic points sit just inside a fixed edge. A smoothed
        # pose moving one through the edge must fall back locally.
        source = trimesh.Trimesh([[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]],
                                 [[0, 1, 2]], process=False)
        points = np.array([[1., 0., 0.], [0., 1., 0.], [0., 1.5, 0.]])
        faces = np.array([[0, 3, 4]])
        rig = np.ones((3, 1))
        pose = np.array([[[0., 0., 0., 1.], [0., 0., 0., 0.]]])
        dq = np.repeat(pose, 3, axis=0)
        dq[1, 1, 1] = -.001
        anchors = np.zeros((3, 3), dtype=int)
        weights = np.tile([1., 0., 0.], (3, 1))
        hand._repair_seam(source, [0], points, faces, rig, pose, anchors, weights, dq)
        np.testing.assert_allclose(dq, np.repeat(pose, 3, axis=0))
        fitted = np.sum(source.vertices[anchors] * weights[..., None], axis=1)
        np.testing.assert_allclose(fitted[:2], points[:2])
        np.testing.assert_equal(anchors[2], [0, 0, 0])

    def test_projected_plate_keeps_concavities(self):
        contour = np.array([[0., 0.], [2., 0.], [1., 1.], [0., 3.]])
        triangles = np.array([[0, 1, 2], [0, 2, 3], [0, 0, 1]])
        trials = np.array([[.5, .5], [1.4, .75], [.2, 1.8]])
        np.testing.assert_equal(digits.covers(trials, contour, triangles), [True, False, True])

    @unittest.skipUnless((Path(__file__).resolve().parents[2] /
                          ".local/hands-qa/registered.npz").exists(), "Private patch required")
    def test_private_digit_separation_and_clearance(self):
        with np.load(hand.LOCAL / "hands-qa/registered.npz") as patch:
            points = patch["points"].astype(float) * 1000
            faces = patch["triangles"].astype(int) - 134709
            faces = faces[(faces >= 0).all(1)]
            mesh = trimesh.Trimesh(points, faces, process=False)
            self.assertLess(mesh.face_adjacency_angles.max(), np.pi / 2)
            self.assertGreater(patch["clearance"].min(), .001)
            self.assertEqual(len(mesh.split(only_watertight=False)), 2)
            for side in (1, -1):
                region = points[:, 0] * side > 0
                self.assertTrue((patch["classes"][region] == 7).any())
                self.assertTrue((patch["classes"][region] == 8).any())
                nails = region & (patch["classes"] >= 7)
                edges = mesh.edges[nails[mesh.edges].all(1)]
                components = trimesh.graph.connected_components(edges, nodes=np.flatnonzero(nails))
                self.assertEqual(len(components), 5)
                for height in (695, 700, 705, 710, 715):
                    section = mesh.section([0, 1, 0], [0, height, 0])
                    loops = [p for p in section.discrete if p[0, 0] * side > 0]
                    self.assertEqual(len(loops), 4)
                    self.assertTrue(all(np.allclose(p[0], p[-1]) for p in loops))


if __name__ == "__main__":
    unittest.main()

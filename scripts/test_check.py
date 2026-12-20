"""Negative cases for the offline audit, using disposable in-memory records."""
import unittest

import check


class AuditTests(unittest.TestCase):
    def test_cycle(self):
        tables = check.check_snapshot()
        first = tables["nodes"][0]
        first["parent"] = first["name"]
        with self.assertRaisesRegex(ValueError, "parent chain"):
            check.check_rig(tables)

    def test_missing_contact(self):
        tables = check.check_snapshot()
        tables["pairs"].pop()
        with self.assertRaises(ValueError):
            check.check_geometry(tables)

    def test_frame_repeated(self):
        tables = check.check_snapshot()
        walk = tables["final_walk_18"]
        walk[1] = walk[0]
        with self.assertRaisesRegex(ValueError, "walk 18"):
            check.check_geometry(tables)

    def test_drifted_volume(self):
        tables = check.check_snapshot()
        tables["distribution"][0]["target_L"] = "80"
        with self.assertRaisesRegex(ValueError, "volume 12"):
            check.check_geometry(tables)

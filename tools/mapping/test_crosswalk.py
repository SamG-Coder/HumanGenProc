"""Offline mapping and negative tests, with no Blender dependency."""
import unittest
from collections import Counter

import crosswalk as cw


class SlotTests(unittest.TestCase):
    def setUp(self):
        self.inputs = cw.inputs()
        self.slots, _, self.nodes = self.inputs

    def test_public_snapshot_and_groups(self):
        rows = cw.crosswalk(*self.inputs)
        self.assertEqual(cw.serialise(rows), (cw.HERE / "slots.csv").read_bytes())
        self.assertEqual(Counter(row["node_kind"] for row in rows), {"region": 21, "mesh": 185})
        groups = Counter(row["nearest_joint"] for row in rows)
        self.assertEqual(len(groups), 175)
        self.assertEqual({k: v for k, v in groups.items() if v > 1}, {
            "M | Cranium over C1": 21, "M | Pelvis": 2,
            "M | Distal row.L": 6, "M | Distal row.R": 6,
        })

    def test_duplicate(self):
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            cw.unique([("C1", 1), ("C1", 2)])

    def test_side_drift(self):
        self.slots["Maxilla - left"]["side"] = "right"
        with self.assertRaisesRegex(ValueError, "Side mismatch"):
            cw.crosswalk(*self.inputs)

    def test_wrong_composite(self):
        self.nodes["Maxilla - left"]["parent"] = "Mandible"
        with self.assertRaisesRegex(ValueError, "Unresolved composite"):
            cw.crosswalk(*self.inputs)

    def test_parent_cycle(self):
        self.nodes["Capitate - left"]["parent"] = "Metacarpal 3 - left"
        with self.assertRaisesRegex(ValueError, "parent chain"):
            cw.crosswalk(*self.inputs)

    def test_missing_tooth(self):
        del self.nodes["Tooth 32"]
        with self.assertRaisesRegex(ValueError, "Rig mesh mismatch"):
            cw.crosswalk(*self.inputs)

    def test_collection_drift(self):
        rows = cw.crosswalk(*self.inputs)
        inventory = {row["mesh"]: [row["collection"], 1, 1] for row in rows}
        inventory.update({name: ["Dentition", 1, 1] for name in cw.TEETH})
        cw.compare(rows, inventory)
        inventory["Mandible"][0] = "Cranium"
        with self.assertRaisesRegex(ValueError, "collection mismatch"):
            cw.compare(rows, inventory)

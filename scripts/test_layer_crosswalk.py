"""Public checks and synthetic failure cases. No source geometry or GPU needed."""

import hashlib
import json
import unittest

import layer_crosswalk as crosswalk


def rows(section):
    doc = crosswalk.DOC.read_text(encoding="utf8")
    text = doc.split(f"<!-- begin {section} -->")[1].split(f"<!-- end {section} -->")[0]
    return [[c.strip() for c in line.strip("|").split("|")] for line in text.strip().splitlines()[2:]]


def count(cell):
    return int(cell.replace(",", ""))


class CrosswalkTests(unittest.TestCase):
    def test_public_layer_totals_and_files(self):
        quality = json.loads((crosswalk.ROOT / "tools/quality_mesh/baseline.json").read_bytes())
        layers = rows("layers")
        self.assertEqual(len(layers), 27)
        chunks = [[], []]
        for bit, (name, values) in enumerate(sorted(quality["layers"].items())):
            row = layers[bit]
            self.assertEqual(row[:2], [str(bit), " ".join(name.split())])
            n, t = values["base_vertices"], values["base_triangles"]
            self.assertEqual(list(map(count, row[3:9])),
                             [values["objects"], n, t, values.get("subdivided", 0),
                              n + values.get("added_vertices", 0), t + values.get("added_triangles", 0)])
            for column, files in zip(row[10:], chunks, strict=True):
                if name[:3] in crosswalk.EDIT_LAYERS:
                    self.assertEqual(column, "edit")
                else:
                    span = column.split("–")
                    files.extend(range(int(span[0]), int(span[-1]) + 1))
        self.assertEqual(chunks, [list(range(28)), list(range(40))])
        self.assertEqual(layers[25][:2], ["25", "Hair"])
        for column in range(3, 10):
            self.assertEqual(sum(count(r[column]) for r in layers[:25]), count(layers[-1][column]))

    def test_subgroup_totals(self):
        layers = {r[1][:3]: r for r in rows("layers")}
        tissues = rows("tissues")
        for tag in ("T04", "T05", "T07", "T08", "T10"):
            for column, layer_column in enumerate((3, 6, 4, 5, 7, 8), 2):
                self.assertEqual(sum(count(r[column]) for r in tissues if r[0] == tag),
                                 count(layers[tag][layer_column]))
        pairs = rows("eyes")
        self.assertEqual(len(pairs), 22)
        self.assertEqual(sum(r[2] == "all" for r in pairs), 18)

    def test_preset_masks_and_head_draw_counts(self):
        presets = rows("visibility")
        self.assertEqual([r[0] for r in presets], ["all", "skeleton", "muscles", "organs", "skin"])
        for preset, mask, view, view_triangles, full, full_triangles in presets:
            self.assertEqual(int(mask, 16), crosswalk.PRESETS[preset])
            for pages, triangles in ((view, view_triangles), (full, full_triangles)):
                retained, enabled = map(int, pages.split(" / "))
                self.assertLessEqual(retained, enabled)
                self.assertEqual(count(triangles) == 0, retained == 0)
        self.assertEqual(presets[0][2::2], ["79 / 119", "138 / 212"])
        surface = [r for r in rows("layers") if r[1][:3] in ("T09", "T11", "T12") or r[1] == "Hair"]
        self.assertEqual(len(surface), 4)
        self.assertEqual(crosswalk.PRESETS["skin"], sum(1 << int(r[0]) for r in surface))
        self.assertEqual(presets[-1][2:], ["2 / 2", "49,152", "2 / 2", "49,152"])
        for column in (1, 2):
            budget = rows("buffers")
            self.assertEqual(count(budget[-1][column]), sum(count(r[column]) for r in budget[2:-1]))

    def test_groom_controls_and_dormant_banks(self):
        hair = sorted([dict(name=r["region"], strands=int(r["active"]), points=int(r["points"]))
                       for r in crosswalk.read_csv("research/hair.csv")], key=lambda r: r["name"])
        generated = crosswalk.groom_table(hair)
        self.assertIn(generated, crosswalk.DOC.read_text(encoding="utf8"))
        self.assertEqual(generated.count("| beard |"), 3)
        for invalid in (hair[:-1], hair[::-1], [dict(hair[0], strands=0), *hair[1:]]):
            with self.assertRaises(ValueError):
                crosswalk.groom_table(invalid)

    def test_patch_identity_and_order(self):
        base = [dict(name=name, layer="T04", materials=["a", "b"]) for name in ("a", "b")]
        first, second = [dict(m, index=i, vertices=3) for i, m in enumerate(base)]
        self.assertEqual(crosswalk.upgraded(base, [second]), [base[0], second])
        for invalid in ([first, first], [second, first], [dict(first, name="b")],
                        [dict(first, layer="T08")], [dict(first, materials=["b", "a"])]):
            with self.assertRaises(ValueError):
                crosswalk.upgraded(base, invalid)

    def test_independent_page_reversal_and_corner_order(self):
        draws = [(2, False, hashlib.sha256(b"abcdef").digest(), 0),
                 (1, True, hashlib.sha256(b"ghi").digest(), 0)]
        a, b, c = (1, False, b"abc"), (1, False, b"def"), (1, True, b"ghi")
        crosswalk.compare_draws(draws, iter([b, a, c]))
        for invalid in ([a, b, c], [b, (1, False, b"acb"), c], [b, a], [b, a, c, a],
                        [b, a, (1, False, b"ghi")], [(3, False, b"abcdefghi")]):
            with self.assertRaises(ValueError):
                crosswalk.compare_draws(draws, iter(invalid))

    def test_write_preserves_prose_and_rejects_wrong_markers(self):
        doc = "intro\n<!-- begin example -->\nold\n<!-- end example -->\nend"
        updated = crosswalk.replace_table(doc, "example", "new")
        self.assertEqual(updated, doc.replace("old", "\nnew\n"))
        with self.assertRaises(ValueError):
            crosswalk.replace_table(doc + doc, "example", "new")


if __name__ == "__main__":
    unittest.main()

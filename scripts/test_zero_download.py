"""Public synthetic verifier tests. No installed model, browser, GPU or network required."""
import random
import unittest
from types import SimpleNamespace

import zero_download as audit


URL = "http://127.0.0.1:8348/"
HEADER = b"\0asm\1\0\0\0"


def section(kind, payload):
    size = len(payload)
    prefix = bytearray([kind])
    while size >= 128:
        prefix.append((size & 127) | 128)
        size >>= 7
    prefix.append(size)
    return prefix + payload


CODE = HEADER + section(10, b"\x01\x02\0\x0b")


def model_request(path, manifest):
    response = SimpleNamespace(status=200, headers={}, from_service_worker=False, json=lambda: manifest)
    return SimpleNamespace(url=URL[:-1] + path, method="GET", response=lambda: response,
                           sizes=lambda: {"responseBodySize": 10})


class ZeroDownloadTests(unittest.TestCase):
    def test_shell_only_before_gate_and_no_other_origins(self):
        for path in audit.SHELL:
            self.assertTrue(audit.allowed(URL, URL[:-1] + path, "GET", "shell", False))
            self.assertFalse(audit.allowed(URL, URL[:-1] + path, "GET", "startup", False))
        for address in ("https://example.org/assembly.css", URL + "assembly.css?model",
                        URL + "other.js", URL + "local/bake/full.json", "data:,bytes", "blob:opaque"):
            self.assertFalse(audit.allowed(URL, address, "GET", "shell", True), address)
        self.assertFalse(audit.allowed(URL, URL, "POST", "shell", False))

    def test_model_requests_require_explicit_measure_mode_and_consent(self):
        for path in (audit.EDIT, audit.BEARD, audit.MANIFEST, "/local/bake/full-003.bin", "/local/fat/31.bin"):
            url = URL[:-1] + path
            self.assertFalse(audit.allowed(URL, url, "GET", "shell", True))
            self.assertFalse(audit.allowed(URL, url, "GET", "gate", True))
            for phase in ("startup", "interaction"):
                self.assertFalse(audit.allowed(URL, url, "GET", phase, False))
                self.assertTrue(audit.allowed(URL, url, "GET", phase, True))
        for path in ("local/bake/viewport-123.bin", "local/fat/99.bin", "local/data.bin", "extra.css"):
            self.assertFalse(audit.allowed(URL, URL + path, "GET", "startup", True))

    def test_exterior_and_deferred_reads_still_require_online_measurement(self):
        eyes = URL[:-1] + audit.EYES
        for phase in ("shell", "gate", "startup", "assembly", "interaction"):
            self.assertFalse(audit.allowed(URL, eyes, "GET", phase, False))
            self.assertEqual(audit.allowed(URL, eyes, "GET", phase, True), phase == "startup")
        chunk = URL + "local/bake/full-001.bin"
        self.assertTrue(audit.allowed(URL, chunk, "GET", "assembly", True))
        self.assertFalse(audit.allowed(URL, chunk, "GET", "assembly", False))
        self.assertFalse(audit.allowed(URL, URL[:-1] + audit.EDIT, "GET", "assembly", True))

    def test_split_files_are_mode_and_phase_specific(self):
        for path, expected in ((audit.EXTERIOR, "startup"), (audit.EXTERIOR_14, "startup"),
                               (audit.ADIPOSE, "assembly"), (audit.ADIPOSE_14, "assembly"),
                               (audit.FAT_14, "interaction"), (audit.EDIT, None), (audit.BEARD, None),
                               ("/local/bake/adipose-31.bin", None), ("/local/bake/exterior-99.bin", None)):
            url = URL[:-1] + path
            for phase in ("shell", "gate", "startup", "assembly", "interaction"):
                self.assertFalse(audit.allowed(URL, url, "GET", phase, False, split=True))
                self.assertEqual(audit.allowed(URL, url, "GET", phase, True, split=True), phase == expected)
                if path.startswith(("/local/bake/exterior", "/local/bake/adipose")):
                    self.assertFalse(audit.allowed(URL, url, "GET", phase, True))

    def test_split_attribution_preserves_the_full_assembly_and_counts_t02_once(self):
        layers = [{"name": audit.GENERATED_BITS.get(n, str(n))} for n in range(25)]
        layers[12]["name"], layers[17]["name"] = "T02 Adipose", "T07 Neural and sensory"
        bits = [4, 5, 24] + [17] * 34 + [22]
        manifest = {"lod": "full", "inventory": {"layers": layers},
                    "chunks": [{"pages": [{"layer": bit}]} for bit in bits]}
        startup = [audit.MANIFEST, audit.EXTERIOR, audit.EYES, audit.EXTERIOR_14, "/local/bake/full-037.bin"]
        deferred = [audit.ADIPOSE, audit.ADIPOSE_14] + [f"/local/bake/full-{i:03}.bin" for i in range(3, 37)]
        edits = ["/local/fat/31.bin", audit.FAT_14]
        traffic = audit.Traffic(URL, True, generated=True, split=True)
        for phase, paths in (("startup", startup), ("assembly", deferred), ("interaction", edits)):
            traffic.phase = phase
            for path in paths:
                traffic.observe(model_request(path, manifest))
        self.assertFalse(traffic.errors)
        report = {"appBytes": 50}
        traffic.summarize(report)
        self.assertEqual(report["initialModelBytes"], 50)
        self.assertEqual(report["deferredModelBytes"], 360)
        self.assertEqual(report["fullModelBytes"], 410)
        self.assertEqual(report["editModelBytes"], 20)
        self.assertEqual(report["totalResponseBytes"], 480)
        self.assertEqual(report["layers"][12]["files"], [audit.ADIPOSE, audit.ADIPOSE_14])
        self.assertEqual(report["layers"][12]["bytes"], 20)
        self.assertEqual(report["layers"][19]["shared"], [audit.EXTERIOR, audit.EXTERIOR_14])
        self.assertEqual(sum(r["bytes"] for r in report["layers"]) + sum(report["sharedBytesByFile"].values()),
                         report["fullModelBytes"])
        for i in (1, 3, 5, 6, -1):
            requests = traffic.requests.copy()
            traffic.requests.pop(i)
            with self.assertRaises(ValueError):
                traffic.summarize({"appBytes": 50})
            traffic.requests = requests
        for phase, path in (("startup", audit.ADIPOSE), ("assembly", audit.ADIPOSE_14),
                            ("assembly", audit.EDIT), ("interaction", "/local/bake/exterior-31.bin")):
            traffic.requests.append((phase, model_request(path, manifest)))
            with self.assertRaises(ValueError):
                traffic.summarize({"appBytes": 50})
            traffic.requests.pop()

    def test_deferred_accounting_keeps_the_eye_subset_and_all_static_files(self):
        layers = [{"name": str(n)} for n in range(25)]
        layers[17]["name"] = "T07 Neural and sensory"
        chunks = [{"pages": [{"layer": 17}]} for _ in range(37)] + [{"pages": [{"layer": 22}]}]
        manifest = {"lod": "full", "inventory": {"layers": layers}, "chunks": chunks}

        def request(path):
            return model_request(path, manifest)

        traffic = audit.Traffic(URL, True)
        for path in (audit.MANIFEST, audit.EDIT, audit.BEARD, audit.EYES,
                     "/local/fat/14.bin", "/local/bake/full-037.bin"):
            traffic.requests.append(("startup", request(path)))
        for i in range(37):
            traffic.requests.append(("assembly", request(f"/local/bake/full-{i:03}.bin")))
        traffic.requests.append(("interaction", request("/local/fat/31.bin")))
        report = {"appBytes": 50}
        traffic.summarize(report)
        self.assertEqual(report["initialModelBytes"], 60)
        self.assertEqual(report["deferredModelBytes"], 370)
        self.assertEqual(report["fullModelBytes"], 430)
        self.assertEqual(report["editModelBytes"], 10)
        self.assertEqual(report["totalResponseBytes"], 490)
        self.assertIn(audit.EYES, report["layers"][17]["files"])
        self.assertEqual(report["layers"][17]["bytes"], 380)
        self.assertNotIn(audit.EYES, report["sharedBytesByFile"])
        for phase, path in (("assembly", "/local/bake/full-037.bin"), ("startup", "/local/bake/full-001.bin"),
                            ("assembly", "/local/bake/full-001.bin")):
            traffic.requests.append((phase, request(path)))
            with self.assertRaises(ValueError):
                traffic.summarize({"appBytes": 50})
            traffic.requests.pop()

    def test_blocked_attempt_is_a_failure_even_with_zero_bytes(self):
        traffic = audit.Traffic(URL, False)
        traffic.phase = "interaction"
        request = SimpleNamespace(url=URL + "local/fat/31.bin", method="GET")
        traffic.observe(request)
        report = {"appBytes": 64}
        traffic.summarize(report)
        self.assertTrue(traffic.errors)
        self.assertEqual(report["requestsAfterShell"], 1)
        self.assertEqual(report["attemptedAfterShell"], ["/local/fat/31.bin"])
        self.assertEqual(report["modelBytes"], 0)

    def test_incomplete_or_cached_response_cannot_pass_measurement(self):
        response = SimpleNamespace(status=200, headers={"content-length": "22"}, from_service_worker=False)
        request = SimpleNamespace(url=URL, response=lambda: response, sizes=lambda: {"responseBodySize": 22})
        self.assertEqual(audit.body_size(request), 22)
        response.from_service_worker = True
        with self.assertRaises(ValueError):
            audit.body_size(request)
        response.from_service_worker = False
        response.headers["content-length"] = "24"
        with self.assertRaises(ValueError):
            audit.body_size(request)

    def test_embedded_data_in_application_text(self):
        self.assertEqual(audit.inspect_file("/assembly.js", b"start_studio();"), {})
        for blob in (b"data:application/octet-stream;base64,ABCD1234", b"HGPCAP01",
                     b"export const a=[" + b"0x9a," * 256 + b"]", b"\\x7f" * 64,
                     b"A" * 2048, b"\x00", b" " * 8193, b"PK\x03\x04"):
            with self.assertRaises(ValueError):
                audit.inspect_file("/assembly.js", blob)

    def test_exact_embedded_source_table_including_alternate_line_endings(self):
        name = audit.TABLES[1]
        table = (audit.ROOT / name).read_bytes().replace(b"\r\n", b"\n")
        body = CODE + section(11, table + b"..." + table.replace(b"\n", b"\r\n"))
        self.assertEqual(audit.embedded_tables(body), {name: 2 * len(table) + table.count(b"\n")})
        self.assertEqual(audit.embedded_tables(CODE), {})

    def test_offline_rig_csv_still_counts_as_embedded_model_data(self):
        source = (audit.ROOT / audit.RIG).read_bytes()
        rows = [line.split(b",", 10) for line in source.splitlines()]
        export = b"".join(b",".join(row[:3] + row[4:10]) + b"\n" for row in rows)
        self.assertLess(len(export), len(source))
        for ending in (b"\n", b"\r\n"):
            subset = export.replace(b"\n", ending)
            body = CODE + section(11, subset)
            self.assertEqual(audit.embedded_tables(body), {audit.RIG: len(subset)})
            self.assertEqual(audit.embedded_tables(body + source),
                             {audit.RIG: len(subset) + len(source)})

    def test_shared_offline_rig_must_only_be_linked_once(self):
        size = len(audit.exported_axes((audit.ROOT / audit.RIG).read_bytes()))
        wasm = {"embeddedTables": {audit.RIG: size}}
        audit.check_generated_tables({audit.WASM: {}})
        audit.check_generated_tables({audit.WASM: wasm})
        for files in ({audit.WASM: wasm, "/assembly.js": wasm},
                      {audit.WASM: {"embeddedTables": {audit.RIG: 2 * size}}},
                      {audit.WASM: {"embeddedTables": {audit.TABLES[1]: 1}}}):
            with self.assertRaises(ValueError):
                audit.check_generated_tables(files)

    def test_wasm_limits_and_signatures(self):
        sample = CODE + section(0, b"\x04name") + section(11, b"\0" * 257)
        self.assertEqual(audit.inspect_file(audit.WASM, sample), {"code": 4, "data": 257, "custom": 5})
        for module in (b"wrong", HEADER, CODE + b"\x01\x81", CODE + b"\x01\x80\x80\x80\x80\x80",
                       CODE + b"\x01\x02\0", CODE + section(0, b"\x03raw"),
                       CODE + section(11, b"HGPMES02"), CODE + section(11, b"\0" * 330_000),
                       CODE + section(0, b"\x04name" + b"\0" * 400_000),
                       CODE + section(11, random.Random(42).randbytes(65536)),
                       CODE + section(10, b"\0" * (2 << 20))):
            with self.assertRaises(ValueError):
                audit.inspect_file(audit.WASM, module)

    def test_layer_bytes_are_not_duplicated_for_pages_or_shared_files(self):
        manifest = {"lod": "full", "inventory": {"layers": [{"name": "A"}, {"name": "T09   Skin"}]},
                    "chunks": [{"pages": [{"layer": 0}, {"layer": 0}]}, {"pages": [{"layer": 0}]}]}
        sizes = {audit.MANIFEST: 11, audit.EDIT: 500, audit.BEARD: 31, "/local/fat/14.bin": 26,
                 "/local/bake/full-000.bin": 42, "/local/bake/full-001.bin": 43}
        report = audit.dependencies(manifest, sizes)
        first, edit, hair = report["layers"]
        self.assertEqual(first["bytes"], 85)
        self.assertEqual(edit["shared"], [audit.EDIT, "/local/fat/14.bin"])
        self.assertEqual(hair["shared"], [audit.EDIT, audit.BEARD, "/local/fat/14.bin"])
        self.assertEqual(sum(sizes.values()), sum(row["bytes"] for row in report["layers"])
                         + sum(report["sharedBytesByFile"].values()))
        for invalid in ({}, dict(sizes, **{"/local/bake/full-002.bin": 1})):
            with self.assertRaises(ValueError):
                audit.dependencies(manifest, invalid)
        manifest["chunks"][0]["pages"][0]["layer"] = 1
        with self.assertRaises(ValueError):
            audit.dependencies(manifest, sizes)

    def test_generated_spine_must_omit_both_files_and_keep_the_skull(self):
        layers = [{"name": audit.SPINE_BITS.get(i, str(i))} for i in range(25)]
        bits = sorted([*audit.SPINE_BITS, 10, 1])
        manifest = {"lod": "full", "inventory": {"layers": layers},
                    "chunks": [{"pages": [{"layer": i}]} for i in bits]}
        skull = f"/local/bake/full-{bits.index(1):03d}.bin"
        sizes = {audit.MANIFEST: 11, audit.EDIT: 40, "/local/fat/14.bin": 12, skull: 20}
        report = audit.dependencies(manifest, sizes, generated="spine")
        self.assertEqual(report["layers"][1]["files"], [skull])
        files = report["layers"][10]["omittedFiles"]
        self.assertEqual(len(files), 2)
        for path in files:
            with self.assertRaises(ValueError):
                audit.dependencies(manifest, {**sizes, path: 10}, generated="spine")
        incomplete = list(manifest["chunks"])
        incomplete.pop(bits.index(10))
        with self.assertRaises(ValueError):
            audit.dependencies(dict(manifest, chunks=incomplete), sizes, generated="spine")
        del sizes[skull]
        with self.assertRaises(ValueError):
            audit.dependencies(manifest, sizes, generated="spine")

    def test_extended_bones_have_no_model_responses(self):
        layers = [{"name": audit.BONE_BITS.get(bit, str(bit))} for bit in range(25)]
        bits = sorted([*audit.BONE_BITS, 1])
        manifest = {"lod": "full", "inventory": {"layers": layers},
                    "chunks": [{"pages": [{"layer": bit}]} for bit in bits]}
        sizes = {audit.MANIFEST: 11, audit.EDIT: 40, "/local/fat/14.bin": 12,
                 f"/local/bake/full-{bits.index(1):03d}.bin": 20}
        report = audit.dependencies(manifest, sizes, generated="bones")
        self.assertEqual(report["layers"][1]["bytes"], 20)
        for bit in audit.BONE_BITS:
            self.assertEqual(report["layers"][bit]["bytes"], 0)
            path = f"/local/bake/full-{bits.index(bit):03d}.bin"
            with self.assertRaises(ValueError):
                audit.dependencies(manifest, {**sizes, path: 20}, generated="bones")
        with self.assertRaises(ValueError):
            audit.dependencies(manifest, sizes, generated=True)

    def test_generated_measurement_requires_only_the_expected_omissions(self):
        layers = [{"name": str(bit)} for bit in range(25)]
        for bit, label in ((4, "Foot"), (5, "Hand"), (24, "Thorax")):
            layers[bit]["name"] = label
        manifest = {"lod": "full", "inventory": {"layers": layers},
                    "chunks": [{"pages": [{"layer": bit}]} for bit in (0, 4, 4, 5, 6, 24)]}
        sizes = {audit.MANIFEST: 11, audit.EDIT: 40, "/local/fat/14.bin": 12,
                 "/local/bake/full-000.bin": 20, "/local/bake/full-004.bin": 30}
        report = audit.dependencies(manifest, sizes, generated=True)
        self.assertEqual(report["layers"][4]["omittedFiles"],
                         ["/local/bake/full-001.bin", "/local/bake/full-002.bin"])
        for bit in (4, 5, 24):
            self.assertEqual(report["layers"][bit]["bytes"], 0)
            self.assertNotIn("shared", report["layers"][bit])
        with self.assertRaises(ValueError):
            audit.dependencies(manifest, sizes)
        for unexpected in (audit.BEARD, "/local/bake/full-001.bin", "/local/bake/full-005.bin"):
            with self.assertRaises(ValueError):
                audit.dependencies(manifest, {**sizes, unexpected: 42}, generated=True)
        for missing in sizes:
            with self.assertRaises(ValueError):
                audit.dependencies(manifest, {p: n for p, n in sizes.items() if p != missing}, generated=True)

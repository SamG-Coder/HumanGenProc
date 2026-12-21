"""Public packaging checks using tiny artificial archives and simulated build tools."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import build_hybrid as hybrid


class HybridTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="test hybrid ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.source = self.root / "old studio"
        self.output = self.root / "new studio"
        bake = self.source / "bake"
        bake.mkdir(parents=True)
        (self.source / hybrid.SERVER).write_bytes(b"old server")
        (bake / "edit.bin").write_bytes(b"editable")
        (bake / "full-000.bin").write_bytes(b"body")
        (bake / "viewport-000.bin").write_bytes(b"full-000.bin")
        signature = hashlib.sha256()
        for path in sorted(bake.iterdir()):
            signature.update(path.name.encode() + b"\0" + hashlib.sha256(path.read_bytes()).digest())
        pins = {}
        for lod in ("full", "viewport"):
            path = bake / f"{lod}.json"
            path.write_text(json.dumps({"lod": lod, "chunks": [{}]}))
            pins[lod] = hybrid.digest(path)
        model = self.source / "model.hgp"
        with zipfile.ZipFile(model, "x") as pack:
            pack.comment = b"HumanGenProc/Generated1"
            for n in range(13, 33):
                pack.writestr(f"fat/{n}.bin", b"recipe")
        self.eyes = b"HGPMES02" + (242_496).to_bytes(4, "little") + b"compressed eye data"
        self.walk = self.root / "skeleton-original/walk-muscles.bin"
        self.walk.parent.mkdir()
        self.walk.write_bytes(b"private walk fixture")
        self.split = {}
        for part, rest, recipe in (("exterior", 8_533_749, 1_695_132), ("adipose", 3_206_624, 3_194_376)):
            for n in range(12, 33):
                name = f"{part}.bin" if n == 12 else f"{part}-{n}.bin"
                size = rest if n == 12 else recipe
                self.split[name] = b"HGPCAP01" + size.to_bytes(4, "little") + name.encode()
        split_signature = hashlib.sha256()
        for name, content in sorted(self.split.items()):
            split_signature.update(name.encode() + b"\0" + hashlib.sha256(content).digest())
        pins_patch = patch.multiple(hybrid, FITTED=pins, COMPRESSED={signature.hexdigest()},
                                    MODEL=hybrid.digest(model), LOCAL=self.root,
                                    SPLIT_STREAMS=split_signature.hexdigest(),
                                    WALK_BYTES=self.walk.stat().st_size, WALK_STREAM=hybrid.digest(self.walk),
                                    EYE_BYTES=len(self.eyes), EYE_STREAM=hashlib.sha256(self.eyes).hexdigest())
        pins_patch.start()
        self.addCleanup(pins_patch.stop)
        tools = patch.object(subprocess, "run", side_effect=self.run_tool)
        self.tools = tools.start()
        self.addCleanup(tools.stop)
        self.combined = False
        self.features = None
        self.version = "0.2.130"
        self.missing_js = None
        self.missing_wasm = None
        self.eye_hash = hybrid.EYE_GEOMETRY

    def run_tool(self, args, *, cwd, check, **kwargs):
        self.assertTrue(check)
        if args == ["wasm-bindgen", "--version"]:
            return subprocess.CompletedProcess(args, 0, "wasm-bindgen " + self.version)
        if args[0] == "cargo":
            self.assertIn("--locked", args)
            features = []
            if "--target" in args:
                self.assertEqual(args[args.index("--profile") + 1], "web-procedural")
                self.assertEqual(args[args.index("--features") + 1], "generated" if self.combined else "exterior")
                self.assertEqual(args[args.index("--target") + 1], "wasm32-unknown-unknown")
                features = ["generated"] if self.combined else ["exterior", "generated"]
                if self.features is not None:
                    features = self.features
                names = ["human_host.wasm"]
            else:
                self.assertIn("--release", args)
                names = [hybrid.SERVER, hybrid.BAKER]
            rows = []
            for name in names:
                path = self.root / name
                path.write_bytes(b"new build")
                path.chmod(0o700)
                rows.append(json.dumps({"reason": "compiler-artifact", "filenames": [str(path)],
                                        "features": features}))
            return subprocess.CompletedProcess(args, 0, "\n".join(rows).encode())
        if args[0] == "wasm-bindgen":
            pkg = args[args.index("--out-dir") + 1]
            self.assertTrue(pkg.is_relative_to(self.root))
            names = [b"start_studio", b"generated_studio"]
            if not self.combined:
                names.append(b"exterior_studio")
            js = b"".join(b"export function " + name + b"() {}\n" for name in names if name != self.missing_js)
            (pkg / "human_host.js").write_bytes(js)
            # Named exports of one no-op function plus a passive data segment with the fixture hashes.
            names = [name for name in names if name != self.missing_wasm]
            exports = bytes([len(names)]) + b"".join(bytes([len(name)]) + name + b"\0\0" for name in names)
            wasm = (b"\0asm\1\0\0\0\x01\x04\x01\x60\0\0\x03\x02\x01\0\x07"
                    + bytes([len(exports)]) + exports + b"\x0a\x04\x01\x02\0\x0b"
                    + b"\x0b\xc4\x01\x01\x01\xc0\x01"
                    + ("".join(hybrid.FITTED.values()) + self.eye_hash).encode())
            (pkg / "human_host_bg.wasm").write_bytes(wasm)
            return
        self.assertEqual(args[0], self.root / hybrid.BAKER)
        package = args[2]
        self.assertEqual(package.parent, cwd)
        if args[1] == "--web-only":
            self.assertEqual(args[3:], ["--generated"] if self.combined else ["--generated", "--split-adipose"])
            self.assertFalse(any(p.name.startswith(("exterior", "adipose")) for p in (package / "bake").iterdir()))
            if not self.combined:
                for name, body in self.split.items():
                    (package / "bake" / name).write_bytes(body)
            target = package / "bake/eyes.bin"
            self.assertFalse(target.exists())
            if self.eyes is not None:
                target.write_bytes(self.eyes)
            shutil.copytree(cwd / "apps", package / "apps")
            for name in ("LICENSE", "THIRD_PARTY_NOTICES.txt"):
                shutil.copyfile(cwd / name, package / name)
            shutil.copy(self.root / hybrid.SERVER, package / hybrid.SERVER)
        else:
            self.assertEqual(args[1], self.root / "material-controls.hgp")
            self.assertEqual(args[3:], ["--generated", "--calibrate-normals",
                                       self.root / "surf-calibrated.hgf", "--fit-head"])
            hybrid.copy_bake(self.source, package)

    def test_leg_overlay_requires_both_complete_fields(self):
        folder = self.root / "maps"
        fitted = self.root / "trialmaps"
        target = self.root / "installed"
        for d in (folder, fitted, target):
            d.mkdir()
        html = self.root / "viewer.html"
        flag = b'<button id="legOverlay" hidden>'
        html.write_bytes(flag)
        names = ["legs.bin"] + [f"legs-{a}-{p}.bin" for a in range(4) for p in range(12, 33)]
        for name in names:
            (folder / name).write_bytes(b"a")
            (fitted / name).write_bytes(b"b")
        with patch.object(hybrid, "LEG_STREAM", hashlib.sha256(b"a" * 85).hexdigest()), \
             patch.object(hybrid, "FITTED_LEG_STREAM", hashlib.sha256(b"b" * 85).hexdigest()):
            sample = fitted / "legs-3-32.bin"
            sample.write_bytes(b"a")
            with self.assertRaises(ValueError):
                hybrid.install_leg_depth(folder, target, html)
            self.assertEqual(html.read_bytes(), flag)
            sample.write_bytes(b"b")
            hybrid.install_leg_depth(folder, target, html)
            self.assertNotIn(b"hidden", html.read_bytes())
            self.assertEqual((target / "fit-legs-3-32.bin").read_bytes(), b"b")

    def test_copy_uses_only_the_generated_private_files_and_fresh_shell(self):
        (self.source / "bake/misc.txt").write_bytes(b"unrelated")
        (self.source / "old.html").write_bytes(b"unused")
        server = hybrid.build(self.output, from_bake=self.source)
        self.assertEqual(server.read_bytes(), b"new build")
        self.assertEqual((self.source / hybrid.SERVER).read_bytes(), b"old server")
        self.assertFalse((self.output / "old.html").exists())
        self.assertFalse((self.output / "bake/misc.txt").exists())
        self.assertEqual((self.output / "bake/walk.bin").read_bytes(), self.walk.read_bytes())
        self.assertEqual(len(hybrid.private_files(self.output, reused=True)), 6)
        self.assertEqual(len(self.split), 42)
        self.assertTrue(all((self.output / "bake" / name).is_file() for name in self.split))
        self.assertEqual(self.tools.call_count, 5)

    def test_combined_host_keeps_only_original_edit_data(self):
        hybrid.build(self.output, from_bake=self.source)
        self.walk.unlink()
        combined = self.root / "combined"
        self.combined = True
        hybrid.build(combined, from_bake=self.output, combined=True)
        self.assertEqual((combined / "bake/edit.bin").read_bytes(), b"editable")
        self.assertEqual(hybrid.digest(combined / "model.hgp"), hybrid.MODEL)
        self.assertFalse(any((combined / "bake" / name).exists() for name in self.split))
        self.assertFalse((combined / "bake/walk.bin").exists())
        self.assertTrue(all((self.output / "bake" / name).is_file() for name in self.split))

    def test_walk_override_is_separate_from_the_reused_geometry(self):
        other = self.root / "explicit.bin"
        self.walk.rename(other)
        (self.source / "bake/walk.bin").write_bytes(b"unverified")
        hybrid.build(self.output, from_bake=self.source, walk=other)
        self.assertEqual(hybrid.digest(self.output / "bake/walk.bin"), hybrid.WALK_STREAM)
        self.assertEqual((self.source / "bake/walk.bin").read_bytes(), b"unverified")

    def test_split_requires_exact_walk_before_build(self):
        for content in (b"x" * hybrid.WALK_BYTES, b"truncated", None):
            if content is None:
                self.walk.unlink()
            else:
                self.walk.write_bytes(content)
            with self.subTest(content=content), self.assertRaisesRegex(ValueError, "walk.bin"):
                hybrid.build(self.output, from_bake=self.source)
        with self.assertRaisesRegex(ValueError, "--walk"):
            hybrid.build(self.output, from_bake=self.source, walk=self.walk, combined=True)
        self.tools.assert_not_called()
        self.assertFalse(self.output.exists())

    def test_walk_changed_during_build_is_not_published(self):
        def tamper(*args, **kwargs):
            result = self.run_tool(*args, **kwargs)
            if "--web-only" in args[0]:
                self.walk.write_bytes(b"x" * hybrid.WALK_BYTES)
            return result

        self.tools.side_effect = tamper
        with self.assertRaisesRegex(ValueError, "walk.bin"):
            hybrid.build(self.output, from_bake=self.source)
        self.assertFalse(self.output.exists())

    def test_reject_missing_extra_or_malformed_split_files(self):
        for name, data in (("exterior.bin", None), ("adipose-32.bin", None), ("adipose-12.bin", b"extra"),
                           ("exterior-13.bin", b"invalid"), ("exterior-14.bin", self.split["adipose-14.bin"])):
            with self.subTest(name=name), patch.dict(self.split):
                if data is None:
                    del self.split[name]
                else:
                    self.split[name] = data
                with self.assertRaisesRegex(ValueError, name):
                    hybrid.build(self.output, from_bake=self.source)
            self.assertFalse(self.output.exists())

    def test_reject_wrong_composition_with_the_same_frame_header_and_length(self):
        self.split["adipose-31.bin"] = self.split["adipose-30.bin"]
        with self.assertRaisesRegex(ValueError, "split edit streams"):
            hybrid.build(self.output, from_bake=self.source)
        self.assertFalse(self.output.exists())

    def test_rebuild_eye_stream_when_reusing_a_new_release(self):
        hybrid.build(self.output, from_bake=self.source)
        eyes = self.output / "bake/eyes.bin"
        self.assertEqual(eyes.read_bytes(), self.eyes)
        eyes.write_bytes(b"stale")
        updated = self.root / "updated"
        hybrid.build(updated, from_bake=self.output)
        self.assertEqual((updated / "bake/eyes.bin").read_bytes(), self.eyes)
        self.assertEqual(eyes.read_bytes(), b"stale")

    def test_missing_or_changed_installed_eye_stream_is_not_published(self):
        for data in (None, b"", self.eyes[:-1] + b"x"):
            with self.subTest(data=data), patch.object(self, "eyes", data):
                with self.assertRaisesRegex(ValueError, "eyes.bin"):
                    hybrid.build(self.output, from_bake=self.source)
            self.assertFalse(self.output.exists())

    def test_fresh_bake_uses_calibration_and_installs_generated_host(self):
        with zipfile.ZipFile(self.root / "material-controls.hgp", "x") as controls:
            controls.comment = b"HumanGenProc/MaterialControls1"
        (self.root / "surf-calibrated.hgf").write_bytes(b"HGPCAP01" + (547_137).to_bytes(4, "little"))
        self.assertEqual(hybrid.build(self.output), self.output / hybrid.SERVER)
        self.assertEqual((self.output / "bake/eyes.bin").read_bytes(), self.eyes)
        self.assertEqual(self.tools.call_count, 6)

    def test_existing_or_nested_output_and_mixed_modes_fail_before_build(self):
        self.output.mkdir()
        for path in (self.output, self.source, self.source / "model.hgp", self.source / "subfolder"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                hybrid.build(path, from_bake=self.source)
        with self.assertRaisesRegex(ValueError, "cannot be combined"):
            hybrid.build(self.root / "another", from_bake=self.source, fields=self.output)
        self.tools.assert_not_called()

    def test_reject_wrong_bake_versions_and_damaged_geometry(self):
        for name in ("full.json", "viewport.json", "full-000.bin", "viewport-000.bin", "edit.bin"):
            path = self.source / "bake" / name
            original = path.read_bytes()
            path.write_bytes(b"changed")
            with self.subTest(name=name), self.assertRaises(ValueError):
                hybrid.build(self.output, from_bake=self.source)
            path.write_bytes(original)
        with zipfile.ZipFile(self.source / "model.hgp", "a") as model:
            model.comment = b"HumanGenProc/1"
        with self.assertRaisesRegex(ValueError, "generated model.hgp"):
            hybrid.build(self.output, from_bake=self.source)
        self.assertFalse(self.output.exists())
        self.tools.assert_not_called()

    def test_source_and_outputs_survive_install_conflicts(self):
        def conflict(*args, **kwargs):
            result = self.run_tool(*args, **kwargs)
            if "--web-only" in args[0]:
                self.output.mkdir()
                (self.output / "user.txt").write_bytes(b"keep")
            return result

        self.tools.side_effect = conflict
        with self.assertRaisesRegex(ValueError, "Already exists"):
            hybrid.build(self.output, from_bake=self.source)
        self.assertEqual((self.output / "user.txt").read_bytes(), b"keep")
        self.assertFalse((self.output / hybrid.SERVER).exists())
        self.assertEqual((self.source / hybrid.SERVER).read_bytes(), b"old server")
        self.assertFalse(list(self.root.glob(".hybrid-*")))

    def test_tool_mismatch_or_stale_shell_leaves_no_install(self):
        for key, value, error in (("version", "0.2.0", "wasm-bindgen"),
                                  ("features", ["generated", "generated-spine"], "features"),
                                  ("features", ["generated"], "features"),
                                  ("eye_hash", "0" * 64, "eye geometry hash"),
                                  ("missing_js", b"generated_studio", "generated_studio"),
                                  ("missing_js", b"exterior_studio", "exterior_studio"),
                                  ("missing_wasm", b"exterior_studio", "exterior_studio")):
            with self.subTest(key=key), patch.object(self, key, value), self.assertRaisesRegex(ValueError, error):
                hybrid.build(self.output, from_bake=self.source)
            self.assertFalse(self.output.exists())
            self.assertFalse(list(self.root.glob(".hybrid-*")))


if __name__ == "__main__":
    unittest.main()

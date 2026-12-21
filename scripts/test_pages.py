"""Source-only negative tests for the public packaging path."""
from hashlib import sha256
import json
from pathlib import Path
import stat
from tempfile import TemporaryDirectory
import unittest
import zipfile

import build_pages as build
import verify_pages as pages


class DistributionTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.temp = Path(tmp.name)

    def test_public_shell_keeps_rig_and_removes_private_commands(self):
        template = (build.ROOT / build.WEB / "index.html").read_text(encoding="utf8")
        html = build.public_html(template, "0"*64, portraits=True)
        self.assertIn('id="jawOpen"', html)
        self.assertIn('id="jawFocus"', html)
        self.assertIn('id="jawSide"', html)
        self.assertIn("./assets/rest.hgrz", html)
        self.assertIn("./assets/rig.glb", html)
        self.assertIn("./NOTICES.txt", html)
        self.assertIn('data-portraits', html)
        for marker in ("motionWalk", "motionScrub", "motionSpeed", "legDialog", "jawCycle"):
            self.assertIn(marker, template)
            self.assertNotIn(marker, html)
        self.assertIn('id="organs">Lymphatic', html)
        pages.inspect_file("/", html.encode())
        with self.assertRaises(ValueError):
            build.public_html(template.replace('id="viewport"', 'id="renamed"'), "0"*64, portraits=True)

    def test_require_exact_names_no_duplicates_or_unreviewed_content(self):
        names = sorted(pages.FILES)
        pages.check_names(names)
        self.assertEqual(len(names), 90)
        for bad in ("assets/bake/walk.bin", "assets/bake/fit-legs.bin", "local/model.hgp",
                    "assets/bake/full-030.bin", "assets/bake/full-032.bin", "assets/bake/full-035.bin",
                    "assets/bake/viewport-021.bin", "assets/bake/viewport-023.bin",
                    "assets/bake/edit.bin", "../index.html", "C:/test", "index.html"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                pages.check_names([*names, bad])
        with self.assertRaises(ValueError):
            pages.check_names(names[1:])

    def test_release_tag_is_a_version_and_archive_must_be_pinned(self):
        pin = self.temp / "pin.json"
        payload = dict(tag="v0.1.0-alpha.1", source="a"*40, sha256="b"*64, bytes=50)
        pin.write_text(json.dumps(payload))
        self.assertEqual(pages.read_pin(pin), payload)
        for key, value in (("tag", "../main"), ("tag", "-x"), ("source", "HEAD"),
                           ("sha256", "x"*64), ("bytes", True), ("bytes", 0), ("extra", "path")):
            pin.write_text(json.dumps({**payload, key: value}))
            with self.assertRaises(ValueError):
                pages.read_pin(pin)
        with self.assertRaisesRegex(ValueError, "Wrong release asset"):
            pages.unpack(pin, payload, self.temp / "stage")

    def test_never_follow_an_archive_link_even_with_an_allowed_name(self):
        pkg = self.temp / "archive.zip"
        with zipfile.ZipFile(pkg, "x") as archive:
            for name in pages.FILES:
                info = zipfile.ZipInfo(name)
                kind = stat.S_IFLNK if name == "index.html" else stat.S_IFREG
                info.external_attr = (kind | 0o644) << 16
                archive.writestr(info, b"target")
        data = pkg.read_bytes()
        pin = dict(bytes=len(data), sha256=sha256(data).hexdigest())
        with self.assertRaisesRegex(ValueError, "Invalid entry"):
            pages.unpack(pkg, pin, self.temp / "stage")
        self.assertFalse((self.temp / "stage").exists())

    def test_glb_and_static_files_reject_unknown_bytes(self):
        fake = self.temp / "rig.glb"
        fake.write_bytes(b"glTF")
        with self.assertRaisesRegex(ValueError, "Unrecognised rig"):
            pages.check_glb(fake)
        for name in pages.BAKE:
            (self.temp / name).write_bytes(b"test")
        with self.assertRaisesRegex(ValueError, "Static input differs"):
            pages.check_layers(self.temp)


if __name__ == "__main__":
    unittest.main()

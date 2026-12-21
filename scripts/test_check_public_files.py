"""Exercise the published-file guard without touching the developer's index."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

from check_public_files import ROOT, check_index


@unittest.skipUnless(shutil.which("git"), "Git is required to test the staging guard")
class PublicFilesTests(unittest.TestCase):
    def setUp(self):
        # A Git hook can pass an explicit index or working tree to its children.
        for key in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR",
                    "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES"):
            if key in os.environ:
                self.addCleanup(os.environ.__setitem__, key, os.environ.pop(key))
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.repo = Path(temp.name)
        self.git("init", "--quiet")
        self.stage(".gitignore", (ROOT / ".gitignore").read_bytes())

    def git(self, *args):
        subprocess.run(["git", "-c", "core.autocrlf=false", *args], cwd=self.repo, check=True)

    def stage(self, name, data):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        self.git("add", "--force", "--", name)
        return path

    def test_source_and_research(self):
        self.stage("crates/renderer/pages/bake/writer.rs", b"// test")
        self.stage("research/new table.csv", b"a" * 65535 + "é".encode())
        (self.repo / "walk.bin").write_bytes(b"unstaged")
        self.assertEqual(check_index(self.repo), 3)

    def test_force_added_package_files(self):
        files = (".local/session.csv", "build/PORTRAITS.WEBP", "build/bake/walk.bin",
                 "build/bake/fit-legs-1-21.bin", "build/bake/full.json",
                 "build/bake/viewport.json", "build/model.hgp", "normals.hgf",
                 "build/apps/web/pkg/human_host.js", "build/human-studio-server.exe",
                 "reference.blend1", "subject.vcf", "subject.vcf.gz", ".env.local",
                 "build/assembly/manifest.json", "patch.npz", "anchors.npy")
        for name in files:
            self.stage(name, b"text")
        (self.repo / ".gitignore").write_text("", encoding="utf8")
        with self.assertRaisesRegex(ValueError, "Local or generated") as result:
            check_index(self.repo)
        for name in files:
            self.assertIn(name, str(result.exception))

    def test_checks_staged_data_even_after_working_copy_edit(self):
        path = self.stage("hidden.md", b"a" * 65536 + b"\0capture")
        path.write_text("ordinary working copy", encoding="utf8")
        with self.assertRaisesRegex(ValueError, "Binary data"):
            check_index(self.repo)

    def test_no_pointers_or_non_text_payloads(self):
        for value, reason in ((b"version https://git-lfs.github.com/spec/v1\n", "LFS"),
                              (b"invalid utf8 \xff", "UTF-8")):
            with self.subTest(reason=reason):
                self.stage("payload.txt", value)
                with self.assertRaisesRegex(ValueError, reason):
                    check_index(self.repo)

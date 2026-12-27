import json
import shutil
import subprocess
import tempfile
import types
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ext = types.ModuleType("ext")
ext.__file__ = str(ROOT / "ext")
exec(compile((ROOT / "ext").read_text(), ext.__file__, "exec"), ext.__dict__)


class ExtTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "registry"
        self.config = Path(temp.name) / "config"
        self.folder = self.root / "extensions" / "demo"
        shutil.copytree(ROOT / "template", self.folder)
        (self.folder / "LICENSE").write_text("MIT")
        self.edit(id="demo")
        self.list_version("0.1.0")

    def edit(self, **changes):
        path = self.folder / "manifest.json"
        path.write_text(json.dumps({**json.loads(path.read_text()), **changes}))

    def list_version(self, version):
        (self.root / "extensions.toml").write_text(f'[demo]\nversion = "{version}"\n')

    def problems(self):
        return "\n".join(ext.inspect(self.folder)[1])

    def test_template_is_valid(self):
        self.assertEqual(self.problems(), "")
        self.assertEqual(len(ext.load_all(self.root)), 1)

    def test_bad_manifests_are_rejected(self):
        good = json.loads((self.folder / "manifest.json").read_text())
        for change, message in [
            ({"id": "../x"}, "id must"), ({"version": "1"}, "version must"),
            ({"exec": ["/bin/sh"]}, "absolute"), ({"exec": ["./../../x"]}, "not a file"),
            ({"exec": ["node"]}, "requires must list"), ({"exec": []}, "'exec' must"),
            ({"repository": "http://x"}, "https://"), ({"icon": "../a.png"}, "is missing"),
            ({"surprise": 1}, "unknown field"), ({"capabilities": ["org.anchor.sms"]}, "reserved"),
        ]:
            with self.subTest(change=change):
                self.edit(**{**good, **change})
                self.assertIn(message, self.problems())
                (self.folder / "manifest.json").write_text(json.dumps(good))

    def test_unsafe_files_are_rejected(self):
        (self.folder / "tool").write_bytes(b"\x7fELF123")
        self.assertIn("compiled programs", self.problems())
        (self.folder / "tool").unlink()
        (self.folder / "link").symlink_to("/etc/passwd")
        self.assertIn("symlinks", self.problems())

    def test_listing_must_match_manifest(self):
        self.list_version("0.2.0")
        with self.assertRaisesRegex(ext.Problem, "manifest version"):
            ext.load_all(self.root)

    def test_install_update_remove(self):
        target = self.config / "extensions" / "demo"
        (self.folder / "old.txt").write_text("x")
        ext.install(self.root, self.config, "demo")
        self.assertTrue((target / "old.txt").is_file())
        (self.folder / "old.txt").unlink()
        self.edit(version="0.2.0")
        self.list_version("0.2.0")
        ext.install(self.root, self.config, "demo")
        self.assertFalse((target / "old.txt").exists())
        self.assertEqual((target / ext.MARKER).read_text(), "0.2.0\n")
        self.assertEqual([p.name for p in self.config.iterdir()], ["extensions"])
        ext.remove(self.config, "demo")
        self.assertFalse(target.exists())

    def test_never_touches_other_folders(self):
        target = self.config / "extensions" / "demo"
        target.mkdir(parents=True)
        (target / "mine").write_text("keep")
        for action in (lambda: ext.install(self.root, self.config, "demo"),
                       lambda: ext.remove(self.config, "demo")):
            with self.assertRaisesRegex(ext.Problem, "left alone"):
                action()
        self.assertEqual((target / "mine").read_text(), "keep")
        for bad in ("..", ".", "../extensions", ""):
            with self.assertRaises(ext.Problem):
                ext.remove(self.config, bad)

    def test_changed_contents_need_a_new_version(self):
        def git(*args):
            subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com",
                            "-c", "commit.gpgsign=false", *args], cwd=self.root, check=True,
                           capture_output=True)
        git("init", "-b", "main")
        git("add", ".")
        git("commit", "-m", "first")
        ext.check_versions(self.root, "main")
        (self.folder / "main.py").write_text("print()")
        with self.assertRaisesRegex(ext.Problem, "raise the version"):
            ext.check_versions(self.root, "main")
        self.list_version("0.1.1")
        ext.check_versions(self.root, "main")


if __name__ == "__main__":
    unittest.main()

"""Safety checks for work-dir handling in the screenshot scripts."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"

CASES = {
    "compare-screens.sh": {
        "default_work": "5ed-compare-work",
        "marker": ".5ed-compare-work",
        "override": "FIVEED_COMPARE_WORK",
        "env": {"WL_KEYS": "/bin/true"},
        "args": ["/bin/true", "OUT"],
    },
    "docs-screenshots.sh": {
        "default_work": "5ed-docs-shots",
        "marker": ".5ed-docs-shots-work",
        "override": "FIVEED_DOCS_WORK",
        "env": {"EXE": "/bin/true", "KEYS": "/bin/true"},
        "args": ["OUT"],
    },
}


def clean_env(temporary, extra=None):
    env = os.environ.copy()
    for key in ("FIVEED_COMPARE_WORK", "FIVEED_DOCS_WORK", "WL_KEYS", "EXE", "KEYS", "ROOT"):
        env.pop(key, None)
    env["TMPDIR"] = str(temporary)
    env.update(extra or {})
    return env


def invoke(script, temporary, out, extra_env=None):
    case = CASES[script]
    env = clean_env(temporary, {**case["env"], **(extra_env or {})})
    args = [str(out) if arg == "OUT" else arg for arg in case["args"]]
    return subprocess.run([str(SCRIPTS / script), *args], capture_output=True,
                          text=True, env=env)


class WorkDirSafety(unittest.TestCase):
    def test_symlink_workdir_is_refused_without_touching_target(self):
        for script, case in CASES.items():
            with self.subTest(script=script), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                tmp = root / "tmp"
                tmp.mkdir()
                victim = root / "victim"
                victim.mkdir()
                sentinel = victim / "keep"
                sentinel.write_text("keep", encoding="utf8")
                work = root / "work"
                work.symlink_to(victim)

                result = invoke(script, tmp, root / "out",
                                {case["override"]: str(work)})
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("symlink", result.stderr)
                self.assertEqual(sentinel.read_text(encoding="utf8"), "keep")
                self.assertTrue(work.is_symlink())

    def test_predictable_default_symlink_is_refused(self):
        for script, case in CASES.items():
            with self.subTest(script=script), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                tmp = root / "tmp"
                tmp.mkdir()
                victim = root / "victim"
                victim.mkdir()
                sentinel = victim / "keep"
                sentinel.write_text("keep", encoding="utf8")
                link = tmp / case["default_work"]
                link.symlink_to(victim)

                result = invoke(script, tmp, root / "out")
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("symlink", result.stderr)
                self.assertEqual(sentinel.read_text(encoding="utf8"), "keep")
                self.assertTrue(link.is_symlink())

    def test_default_unmarked_directory_is_not_deleted(self):
        for script, case in CASES.items():
            with self.subTest(script=script), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                tmp = root / "tmp"
                tmp.mkdir()
                work = tmp / case["default_work"]
                work.mkdir()
                sentinel = work / "keep"
                sentinel.write_text("keep", encoding="utf8")

                result = invoke(script, tmp, root / "out")
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("refusing to remove", result.stderr)
                self.assertEqual(sentinel.read_text(encoding="utf8"), "keep")

    def test_symlink_marker_is_refused(self):
        for script, case in CASES.items():
            with self.subTest(script=script), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                tmp = root / "tmp"
                tmp.mkdir()
                work = tmp / case["default_work"]
                work.mkdir()
                sentinel = work / "keep"
                sentinel.write_text("keep", encoding="utf8")
                victim = root / "victim"
                victim.write_text("keep", encoding="utf8")
                (work / case["marker"]).symlink_to(victim)

                result = invoke(script, tmp, root / "out")
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("refusing to remove", result.stderr)
                self.assertEqual(victim.read_text(encoding="utf8"), "keep")
                self.assertEqual(sentinel.read_text(encoding="utf8"), "keep")

    @unittest.skipUnless(os.geteuid() == 0, "requires root to create an other-uid work dir")
    def test_other_owner_workdir_is_refused(self):
        for script, case in CASES.items():
            with self.subTest(script=script), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                tmp = root / "tmp"
                tmp.mkdir()
                work = tmp / case["default_work"]
                work.mkdir()
                (work / case["marker"]).write_text("", encoding="utf8")
                os.chown(work, 65534, 65534)

                result = invoke(script, tmp, root / "out")
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("refusing to remove", result.stderr)
                self.assertTrue(work.is_dir())

    def test_scripts_create_the_final_workdir_without_parents_flag(self):
        for script in CASES:
            with self.subTest(script=script):
                text = (SCRIPTS / script).read_text(encoding="utf8")
                self.assertIn('mkdir -- "$work"', text)
                self.assertNotIn('mkdir -p -- "$work"', text)
                self.assertIn('-O "$work"', text)
                self.assertIn('-O "$work/$marker"', text)
                self.assertIn("set -o noclobber", text)


if __name__ == "__main__":
    unittest.main()

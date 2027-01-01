"""Checks for the surviving repository scripts."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"

SURVIVING = {
    "check-docs.sh",
    "ci-apt-update.sh",
    "count-rust-lines.sh",
    "gen-docs.sh",
    "test-check-docs.sh",
}
REMOVED = [
    "bench.sh",
    "bench-median.py",
    "bench-reference.sh",
    "bench-rust.sh",
    "compare-screens.sh",
    "docs-screenshots.sh",
    "make-icon.py",
    "package.sh",
    "check-package.sh",
    "smoke-package.sh",
    "smoke-rust.sh",
    "update-flatpak-cargo-sources.sh",
    "screens",
]


def run(script, *args, env=None):
    return subprocess.run([str(SCRIPTS / script), *args], capture_output=True,
                          text=True, env=env)


class Layout(unittest.TestCase):
    def test_only_core_scripts_remain(self):
        self.assertEqual({p.name for p in SCRIPTS.iterdir()}, SURVIVING)
        for name in REMOVED:
            self.assertFalse((SCRIPTS / name).exists(), name)

    def test_scripts_are_executable(self):
        for name in SURVIVING:
            self.assertTrue(os.access(SCRIPTS / name, os.X_OK), name)

    def test_shell_syntax(self):
        for name in sorted(SURVIVING):
            path = SCRIPTS / name
            shebang = path.read_text(encoding="utf8").splitlines()[0]
            shell = "sh" if shebang.endswith("/sh") else "bash"
            result = subprocess.run([shell, "-n", str(path)], capture_output=True,
                                    text=True)
            self.assertEqual(result.returncode, 0, f"{name}: {result.stderr}")


class GeneratedDocs(unittest.TestCase):
    def test_generated_pages_match_the_committed_docs(self):
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory) / "out"
            tmp = Path(directory) / "tmp"
            tmp.mkdir()
            env = {**os.environ, "TMPDIR": str(tmp)}
            result = run("gen-docs.sh", str(ROOT), str(out), env=env)
            self.assertEqual(result.returncode, 0, result.stderr)
            for page in ("keys.md", "commands.md"):
                self.assertEqual((out / page).read_text(encoding="utf8"),
                                 (ROOT / "docs" / page).read_text(encoding="utf8"),
                                 page)
            self.assertEqual(list(tmp.iterdir()), [])

    def test_gen_docs_refuses_bad_arguments(self):
        result = run("gen-docs.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("usage", result.stdout)
        result = run("gen-docs.sh", str(ROOT / "no-such-root"))
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not exist", result.stdout)

    def test_check_docs_requires_a_source_root(self):
        result = run("check-docs.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("usage", result.stdout)
        result = run("check-docs.sh", str(ROOT / "no-such-root"))
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not exist", result.stdout)

    def test_check_docs_passes_on_this_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            env = {**os.environ, "TMPDIR": directory}
            result = run("check-docs.sh", str(ROOT), env=env)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn("PASS: check-docs", result.stdout)
            self.assertEqual(list(Path(directory).iterdir()), [])


class RustLineCount(unittest.TestCase):
    def test_counts_only_surviving_crates(self):
        result = run("count-rust-lines.sh", str(ROOT))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("TOTAL", result.stdout)
        for crate in ("fiveed-core", "fiveed-config", "fiveed-git",
                      "fiveed-project", "fiveed-syntax", "fiveed-terminal"):
            self.assertIn(crate, result.stdout)
        for crate in ("fiveed-ui", "fiveed-render", "fiveed-platform",
                      "fiveed-app"):
            self.assertNotIn(crate, result.stdout)


class AptUpdateScript(unittest.TestCase):
    def test_only_drops_the_microsoft_source(self):
        text = (SCRIPTS / "ci-apt-update.sh").read_text(encoding="utf8")
        self.assertIn("packages\\.microsoft\\.com", text)
        self.assertNotIn("curl", text)
        self.assertNotIn("wget", text)


if __name__ == "__main__":
    unittest.main()

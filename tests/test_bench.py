"""Integrity checks for the benchmark CLI, independent of graphics hardware."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"
BASE = "load\tfiles\t50\tfiles\nload\tsettled\t15\tms\n"


class Measurements(unittest.TestCase):
    def invoke(self, *samples):
        with tempfile.TemporaryDirectory() as directory:
            paths = []
            for i, data in enumerate(samples):
                path = Path(directory) / str(i)
                path.write_text(data, encoding="utf8")
                paths.append(path)
            cmd = ([SCRIPTS / "bench.sh", "--compare"] if len(paths) == 2
                   else [SCRIPTS / "bench-median.py"])
            return subprocess.run(cmd + paths, capture_output=True, text=True)

    def test_invalid_runs_never_print_partial_results(self):
        for bad in (BASE.splitlines()[0], BASE.replace("50", "51"),
                    BASE.replace("ms", "s"), BASE.replace("15", "120000"),
                    BASE.replace("15", "nan"), BASE + BASE, "",
                    BASE + "load\tload_frames\t0\tframes\n", BASE.replace("15", "-1")):
            for n in (2, 5):
                with self.subTest(bad=bad, n=n):
                    other = bad if "load_frames" in bad else BASE
                    result = self.invoke(*([other] * (n - 1)), bad)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(result.stdout, "")

    def test_valid_median_and_ratio(self):
        median = self.invoke(*(BASE.replace("15", str(n)) for n in (13, 17, 14, 16, 15)))
        self.assertEqual(median.returncode, 0, median.stderr)
        self.assertEqual(median.stdout, BASE)
        ratio = self.invoke(BASE, BASE.replace("15", "30"))
        self.assertEqual(ratio.returncode, 0, ratio.stderr)
        self.assertIn("2.00x", ratio.stdout)
        self.assertIn("slower", ratio.stdout)


class ResultWriting(unittest.TestCase):
    def write_result(self, source, dest=None, env=None):
        cmd = [SCRIPTS / "bench.sh", "--write-result", source]
        if dest is not None:
            cmd.append(dest)
        return subprocess.run(cmd, capture_output=True, text=True,
                              env={**os.environ, **(env or {})})

    def test_default_result_uses_a_unique_file_not_a_predictable_target(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            tmp = root / "tmp"
            tmp.mkdir()
            victim = root / "victim"
            victim.write_text("keep", encoding="utf8")
            predictable = tmp / "5ed-bench.txt"
            predictable.symlink_to(victim)
            source = root / "result.tsv"
            source.write_text(BASE, encoding="utf8")

            result = self.write_result(str(source), env={"TMPDIR": str(tmp)})
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(victim.read_text(encoding="utf8"), "keep")
            self.assertTrue(predictable.is_symlink())

            chosen = Path(result.stdout.strip())
            self.assertEqual(chosen.parent, tmp)
            self.assertNotEqual(chosen, predictable)
            self.assertTrue(chosen.name.startswith("5ed-bench."))
            self.assertEqual(chosen.read_text(encoding="utf8"), BASE)

    def test_explicit_result_refuses_a_symlink(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            victim = root / "victim"
            victim.write_text("keep", encoding="utf8")
            link = root / "result.tsv"
            link.symlink_to(victim)
            source = root / "result.tsv.in"
            source.write_text(BASE, encoding="utf8")

            result = self.write_result(str(source), str(link))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("symlink", result.stderr)
            self.assertEqual(victim.read_text(encoding="utf8"), "keep")
            self.assertTrue(link.is_symlink())

    def test_explicit_result_replaces_a_regular_file(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "result.tsv.in"
            source.write_text(BASE, encoding="utf8")
            dest = root / "result.tsv"
            dest.write_text("old", encoding="utf8")

            result = self.write_result(str(source), str(dest))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(dest.read_text(encoding="utf8"), BASE)
            self.assertEqual([p.name for p in root.iterdir() if p.name.startswith(".")], [])


class CorpusCheck(unittest.TestCase):
    def check_corpus(self, root=None):
        env = dict(os.environ)
        if root is not None:
            env["FIVEED_BENCH_ROOT"] = str(root)
        return subprocess.run([SCRIPTS / "bench.sh", "--check-corpus"],
                              capture_output=True, text=True, env=env)

    def test_current_tree_has_a_rust_corpus(self):
        result = self.check_corpus()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("PASS: benchmark corpus rust", result.stdout)

    def test_frozen_reference_tree_still_selects_cpp_corpus(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            src = root / "src"
            src.mkdir()
            (src / "helper.cpp").write_text("int helper() { return 1; }\n", encoding="utf8")
            result = self.check_corpus(root)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("PASS: benchmark corpus cpp", result.stdout)

    def test_missing_corpus_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            result = self.check_corpus(directory)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("missing benchmark corpus", result.stdout)


if __name__ == "__main__":
    unittest.main()

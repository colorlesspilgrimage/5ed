"""Integrity checks for the benchmark CLI, independent of graphics hardware."""
from pathlib import Path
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


if __name__ == "__main__":
    unittest.main()

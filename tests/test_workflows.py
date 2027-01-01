"""Lint the repository's workflow and repository safety invariants."""
from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS = ROOT / ".github" / "workflows"
RUST = (WORKFLOWS / "rust.yml").read_text(encoding="utf8")
NIGHTLY = (WORKFLOWS / "nightly.yml").read_text(encoding="utf8")


def job_block(text, name):
    lines = text.splitlines()
    start = next(i for i, line in enumerate(lines) if line == f"  {name}:")
    end = len(lines)
    for i in range(start + 1, len(lines)):
        line = lines[i]
        if line.startswith("  ") and not line.startswith("   ") and line.rstrip().endswith(":"):
            end = i
            break
    return "\n".join(lines[start:end])


class WorkflowSafety(unittest.TestCase):
    def test_only_core_workflows_remain(self):
        self.assertEqual({p.name for p in WORKFLOWS.iterdir()},
                         {"rust.yml", "nightly.yml"})

    def test_no_downloaded_script_is_piped_to_a_shell(self):
        pipe_to_shell = re.compile(
            r"\b(?:curl|wget)\b[^|\n]*\|\s*(?:env\s+\S+\s+)?(?:sudo\s+)?"
            r"(?:sh|bash|dash|zsh)\b")
        for path in sorted(WORKFLOWS.glob("*.yml")):
            for number, line in enumerate(path.read_text(encoding="utf8").splitlines(), 1):
                self.assertIsNone(
                    pipe_to_shell.search(line),
                    f"{path.name}:{number} pipes a download into a shell: {line}")

    def test_every_action_is_pinned_to_a_commit_sha(self):
        uses = re.compile(r"^\s*-?\s*uses:\s*(\S+)")
        for path in sorted(WORKFLOWS.glob("*.yml")):
            for number, line in enumerate(path.read_text(encoding="utf8").splitlines(), 1):
                match = uses.search(line)
                if not match:
                    continue
                action = match.group(1)
                if action.startswith("./"):
                    continue
                self.assertIn("@", action, f"{path.name}:{number}")
                ref = action.rsplit("@", 1)[1]
                self.assertRegex(ref, r"^[0-9a-f]{40}$",
                                 f"{path.name}:{number} is not pinned: {action}")

    def test_permissions_are_read_only(self):
        for path in sorted(WORKFLOWS.glob("*.yml")):
            text = path.read_text(encoding="utf8")
            self.assertIn("permissions:\n  contents: read", text, path.name)

    def test_rust_workflow_jobs_and_checks(self):
        jobs = {line.strip()[:-1] for line in RUST.splitlines()
                if line.startswith("  ") and not line.startswith("   ")
                and line.rstrip().endswith(":")}
        self.assertEqual(jobs, {"lint", "test", "scripts", "dependencies"})
        self.assertIn("cargo fmt --all --check", RUST)
        self.assertIn("cargo clippy --workspace --all-targets --locked -- -D warnings", RUST)
        self.assertIn("cargo test --workspace --locked", RUST)
        scripts = job_block(RUST, "scripts")
        self.assertIn("python3 tests/test_scripts.py", scripts)
        self.assertIn("python3 tests/test_workflows.py", scripts)
        self.assertIn('scripts/check-docs.sh "$PWD"', scripts)
        self.assertIn('scripts/test-check-docs.sh "$PWD"', scripts)

    def test_rust_workflow_has_no_gui_or_bench_jobs(self):
        lower = RUST.lower()
        for gone in ("test_bench", "smoke-rust", "smoke-package", "sway",
                     "wl_keys", "cmake", "libfreetype", "wayland", "xkbcommon",
                     "libegl", "opengl"):
            self.assertNotIn(gone, lower)

    def test_nightly_workflow_runs_ignored_heavy_tests(self):
        self.assertIn("schedule:", NIGHTLY)
        self.assertIn("cron:", NIGHTLY)
        self.assertIn("workflow_dispatch:", NIGHTLY)
        self.assertIn("cargo test --workspace --locked -- --ignored", NIGHTLY)
        self.assertNotIn("apt-get", NIGHTLY)
        self.assertNotIn("freetype", NIGHTLY.lower())
        self.assertNotIn("wayland", NIGHTLY.lower())

    def test_gitignore_covers_build_rust(self):
        lines = (ROOT / ".gitignore").read_text(encoding="utf8").splitlines()
        self.assertIn("/build-rust/", lines)


if __name__ == "__main__":
    unittest.main()

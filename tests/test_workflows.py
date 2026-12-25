"""Lint the repository's workflow and packaging safety invariants."""
from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS = ROOT / ".github" / "workflows"
PACKAGES = (WORKFLOWS / "packages.yml").read_text(encoding="utf8")
RELEASE = (WORKFLOWS / "release.yml").read_text(encoding="utf8")
MANIFEST = (ROOT / "packaging" / "flatpak" /
            "io.github.colorlesspilgrimage.FiveEd.yml").read_text(encoding="utf8")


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
    def test_no_downloaded_script_is_piped_to_a_shell(self):
        pipe_to_shell = re.compile(
            r"\b(?:curl|wget)\b[^|\n]*\|\s*(?:env\s+\S+\s+)?(?:sudo\s+)?"
            r"(?:sh|bash|dash|zsh)\b")
        for path in sorted(WORKFLOWS.glob("*.yml")):
            for number, line in enumerate(path.read_text(encoding="utf8").splitlines(), 1):
                self.assertIsNone(
                    pipe_to_shell.search(line),
                    f"{path.name}:{number} pipes a download into a shell: {line}")

    def test_rustup_bootstrap_is_pinned_and_checksummed(self):
        self.assertNotIn("sh.rustup.rs", PACKAGES)
        self.assertEqual(PACKAGES.count("rustup/archive/1.29.4/x86_64-unknown-linux-gnu/rustup-init"), 2)
        checksum = "dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13"
        self.assertEqual(PACKAGES.count(checksum), 2)
        self.assertEqual(PACKAGES.count("sha256sum --check --status"), 2)
        self.assertNotRegex(PACKAGES, r"curl[^\n]*\|\s*sh\b")

    def test_flatpak_manifest_is_confined_by_default(self):
        self.assertNotIn("--filesystem=host", MANIFEST)
        self.assertNotIn("org.freedesktop.Flatpak", MANIFEST)
        self.assertIn("--socket=wayland", MANIFEST)
        self.assertIn("--device=dri", MANIFEST)

    def test_flatpak_job_is_guarded_and_asserts_permissions(self):
        flatpak = job_block(PACKAGES, "flatpak")
        self.assertIn(
            "github.event_name != 'pull_request' || "
            "github.event.pull_request.head.repo.full_name == github.repository",
            flatpak)
        self.assertIn("--privileged", flatpak)
        self.assertIn("flatpak info --user --show-permissions", flatpak)
        self.assertIn("grep -Eq", flatpak)
        self.assertIn("org\\.freedesktop\\.Flatpak", flatpak)
        self.assertIn("exit 1", flatpak)

        collect = job_block(RELEASE, "collect")
        self.assertIn("github.event.pull_request.head.repo.full_name == github.repository", collect)
        self.assertIn("missing Flatpak bundle artifact", collect)

    def test_nightly_workflow_runs_ignored_heavy_tests(self):
        nightly = (WORKFLOWS / "nightly.yml").read_text(encoding="utf8")
        self.assertIn("schedule:", nightly)
        self.assertIn("cron:", nightly)
        self.assertIn("workflow_dispatch:", nightly)
        self.assertIn("cargo test --workspace --locked -- --ignored", nightly)
        self.assertIn("permissions:\n  contents: read", nightly)

    def test_gitignore_covers_build_rust(self):
        lines = (ROOT / ".gitignore").read_text(encoding="utf8").splitlines()
        self.assertIn("/build-rust/", lines)


if __name__ == "__main__":
    unittest.main()

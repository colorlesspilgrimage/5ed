> **Historical record (point-in-time).** This audit was written before the TUI pivot removed the graphical editor crates (`fiveed-ui`, `fiveed-render`, `fiveed-platform`, `fiveed-app`); references to them describe the former tree. See [README](../../README.md) and [docs](../README.md) for the current tree.

# Security process / filesystem / packaging / CI audit

**Date:** 2026-12-24  
**Scope:** process spawning, environment isolation, argument handling, project/build
approval, path/symlink handling, file permissions for config/cache/temp/state writes,
Flatpak/desktop packaging, GitHub workflows, dependency posture, unsafe blocks in
`fiveed-render` and `fiveed-platform`, IPC/clipboard/secrets, and repository scripts.  
**Not duplicated:** untrusted parser/input/UI-display data paths are covered by the
other audit stream (`SECURITY_AUDIT.md` and `docs/audit/...`). Read-only on source;
this file is the only file written.

## Prioritized findings

| ID | Severity | Component | File:line | Attack / impact | Concrete fix | Suggested regression test |
| --- | --- | --- | --- | --- | --- | --- |
| P-01 | High | Flatpak packaging / host command mode | `packaging/flatpak/io.github.colorlesspilgrimage.FiveEd.yml:14-18`; `crates/fiveed-project/src/jobs.rs:97-101,136-140`; `crates/fiveed-terminal/src/lib.rs:99-105`; `crates/fiveed-git/src/process.rs:454-456` | The Flatpak grants `--filesystem=host` and `--talk-name=org.freedesktop.Flatpak`, and host execution is enabled by default whenever `/.flatpak-info` exists (only `FIVEED_HOST_COMMANDS=0` disables it). This effectively removes the Flatpak sandbox: terminal/agent/build/git commands run unsandboxed on the host and the app can read/write the whole host filesystem. A malicious theme/font/driver bug or any untrusted project command that a user approves gets host privileges/file access instead of the sandbox; Flathub/sandbox users generally do not expect this. Intentional feature for terminal/build, but unsafe default/sandbox posture. | Remove `--filesystem=host` and `--talk-name=org.freedesktop.Flatpak` for the default confined build (use `--filesystem=home` or portals only if needed). Make host execution opt-in (e.g. default `false` inside Flatpak unless an explicit setting/CLI flag grants it, or ship a separate explicit host-integration manifest/flavor) and require a clear user confirmation before spawning host commands. Document the threat model in packaging docs. | CI parse/assert `flatpak info --show-permissions` contains neither `filesystem=host` nor `talk-name=org.freedesktop.Flatpak` for the hardened profile; unit test `host_mode` defaults false when `/.flatpak-info`/`FLATPAK_ID` is present without explicit opt-in, true only with explicit flag. |
| P-02 | Medium | Project/build trust checks (group/ACL bypass) | `crates/fiveed-project/src/lib.rs:22-24,28-65` (especially `trusted_writers` at `22-24`, parent check at `62`) | `trusted_writers` allows group-writable files/directories when the file's gid equals the process egid, and only mode bits are inspected: POSIX ACL write grants are ignored. On a shared primary group, group-writable directory/file, or ACL-enabled project, another user can modify `project.5ed`, `build.sh` or `Makefile`; the check still accepts it. `automatic_build` starts discovered build scripts without project approval, and an approved project command runs arbitrary shell text, so this is a path to code execution as the editor user. | Reject any group/other write bits (`mode & 0o022 != 0`) regardless of gid, for both files and parent directories; inspect `system.posix_acl_access` (and parent default/access ACL) via `fgetxattr`/`stat` and reject any named-user/group/other write ACL entry. Keep owner/root checks and symlink target validation. Consider refusing group-writable at all unless an explicit opt-in for single-user systems. | Unit test creates a file and directory with mode `0660`/`2770` matching the test egid and asserts `untrusted_reason` refuses; if `setfacl`/xattr is available, create a file with mode `0600` plus a write ACL for another uid and assert refusal; integration test `Project::load`/`Build::discover` refuses the group-writable `build.sh`/`project.5ed`. |
| P-03 | Medium | Packaging CI supply chain (rustup bootstrap) | `.github/workflows/packages.yml:60-66` and `106-111` | Both deb/tarball and RPM jobs download `https://sh.rustup.rs` and pipe it directly into `sh`; the bootstrap script is neither version-pinned nor checksum-verified. Compromise of the endpoint/DNS/TLS chain or the script executes attacker code in the build job that produces release artifacts (on release tag/manual runs). The rest of the workflow pins actions by SHA and avoids persisted credentials, but this step bypasses that posture. | Pin a specific `rustup-init` release and verify its SHA-256 before executing; or install Rust via a pinned container image / SHA-pinned action that validates `rust-toolchain.toml`. Prefer downloading to a file with `curl` and checking `sha256sum` before running. Add a CI policy check that forbids `curl ... | sh` in workflows. | Repository test/CI lint greps `.github/workflows` and rejects remote-pipe-to-shell patterns; a workflow shell test downloads the installer to a temp file and verifies the pinned digest step (or asserts the expected checksum literal is present and tested in a dry-run). |
| P-04 | Low | Benchmark result file (predictable `/tmp` path) | `scripts/bench.sh:17,433-437` | `RESULT` defaults to `${TMPDIR:-/tmp}/5ed-bench.txt` and is written with `cat ... > "$RESULT"`. Shell redirection follows symlinks and truncates the target: a local attacker who pre-creates the symlink can overwrite/truncate any user-writable file when the victim runs `scripts/bench.sh <build>` without a second argument (the file receives benchmark TSV content). Currently the harness itself is also blocked by missing `src/custom/5ed_helper.cpp` (see `docs/audit/code-quality.md` M1), so this is latent until the bench script is repaired, but the unsafe default remains. | Never write a predicted `/tmp` name directly. If no result path is supplied, create a unique file with `mktemp "${TMPDIR:-/tmp}/5ed-bench.XXXXXX"` (or use an atomic temp in the destination directory and `mv`), or open with `noclobber`/`O_NOFOLLOW` semantics; print the chosen path. Reject a path that is a symlink (`[ -L "$RESULT" ]` plus atomic replace) and document an explicit output argument for scripts. | Add a shell regression test with `TMPDIR=<dir>` containing a symlink `5ed-bench.txt -> victim` and a benign result source; run the result-writing portion and assert `victim` is unchanged and a fresh result file is created/refused safely. |
| P-05 | Low | Test/screenshot scripts: fixed `/tmp` work dirs and TOCTOU | `scripts/compare-screens.sh:150-195`; `scripts/docs-screenshots.sh:41-97` | Both default to predictable directories (`/tmp/5ed-compare-work`, `/tmp/5ed-docs-shots`) and check `-L`/existence *before* `mkdir -p`; a local attacker can race a symlink in the gap so `mkdir -p` succeeds through the symlink and the script subsequently writes `sway.conf`, `config/...`, `project.5ed`, `git init` data, etc. into a chosen victim directory. The default-path branch also bypasses the marker ownership refusal (`"$work" != "$resolved_default"`), so a pre-created directory with a marker is accepted without checking owner/uid; `rm -rf -- "$work"` is run before re-creation. | Use `mktemp -d` for a fresh work dir (or, if a stable path is required for screenshots, create with `mkdir` *without* `-p` so an existing symlink fails atomically, verify `[ ! -L "$work" ]`, `[ -d "$work" ]`, `[ -O "$work" ]` and marker ownership before any `rm -rf`; refuse unexpected ownership even on the default path). Avoid `rm -rf` on any path not owned by the current uid; use an atomic temp+rename for marker. | Shell tests pre-create a symlink and an other-uid/other-owner directory at the work path and assert refusal; race-style test can wrap/override `realpath`/inject a creation hook or assert the script uses `mkdir` (not `-p`) and checks `-O` before cleanup. A test can also create the predictable symlink after making the initial path absent and verify the target directory gains no files. |
| P-06 | Low | Start-screen git helper: process-group kill/reader-thread leak | `crates/fiveed-ui/src/start.rs:282-356` (spawn at `311`, kill only `child` at `325,331,342,351`, detached reader at `314,334,340`) | `read_git_log` spawns `git log` without `process_group(0)` and on timeout/limit kills only the direct child, then drops the reader `JoinHandle`. If git or any child spawned by it inherits the stdout pipe and outlives the direct child, `read_to_end` stays blocked forever, leaking a thread and pipe (and the grandchild process) for each timeout; repeated recents refreshes could accumulate leaks. Current read path disables the known repo helpers, so reachability is limited, but this is a residual hardening gap and future subcommands could make it exploitable. | Spawn in its own process group (`process_group(0)`), terminate the whole group with SIGTERM/SIGKILL on timeout/overflow/error (reuse the runner's group logic), and ensure reader termination (bounded drain/join) instead of detaching; set close-on-exec for pipe ends and consider `wait` after group kill. | Add a test using a fake `Command`/`sh -c 'sleep 30 & wait'`-style child that leaves a grandchild holding stdout, assert `read_git_log` returns `None` within its timeout and the child process group is gone (check `/proc/<pid>`/`kill -0`), and thread count/reader completion is bounded. |
| P-07 | Low | Recent-projects state file write semantics | `crates/fiveed-ui/src/start.rs:176-192` (`save_recents`) | `save_recents` opens with `create(true)` + `O_NOFOLLOW` (good) but truncates via `set_len(0)` and writes in place; a crash/write failure leaves an empty/partial file, and a newly created file uses default `0666 & umask` permissions (possibly world-readable local project paths). It also ignores write errors, so state can silently disappear. Not a privilege boundary, but a robustness/permissions weakness for a user-state file. | Write atomically in the same directory using `tempfile::Builder` with mode `0600`, fsync/rename (or `atomicwrites` pattern), preserve existing mode when updating, and handle errors; refuse symlinks/FIFOs as already done. | Test with a pre-existing file containing valid state: make destination parent read-only or inject write failure and assert old content remains; assert new state file mode lacks group/other bits (`mode & 0o077 == 0`); assert symlink/FIFO still refused. |
| P-08 | Low | CI Flatpak job runs untrusted PR code in a privileged container | `.github/workflows/packages.yml:122-147` | The Flatpak job runs on `pull_request`/all pushes in a `--privileged` container and builds/runs the PR tree (`flatpak-builder` + `flatpak install` + `flatpak run`). A malicious PR can exploit privileged-container/device access or build scripts; impact is limited to the ephemeral GitHub-hosted runner with read-only `contents` token and no persisted credentials, and PR artifacts are not release artifacts. The job also only *prints* `flatpak info --show-permissions` (line 147) rather than asserting a hardened permission set. | Remove `--privileged` if flatpak-builder supports user namespaces in that image; otherwise restrict the privileged build job to trusted refs/release workflow (not `pull_request` from forks) or split build vs. run into separate least-privilege jobs. Add an assertion on permissions if P-01 is fixed. | Workflow lint/CI test asserts the flatpak job is not triggered for untrusted PRs or has no `--privileged`; if retention of `--show-permissions`, make it a grep assertion for allowed permissions rather than informational output. |
| P-09 | Low | Unsafe GL renderer creation cleanup (resource leak only) | `crates/fiveed-render/src/lib.rs:165-252` | `Renderer::new` creates program/VAO/VBO/atlas inside an `unsafe` block and uses `?` for later GL object creation; if a later `create_*` fails, previously created GL objects are not deleted because no `Renderer` exists yet and glow handles are plain wrappers. No memory unsafety or input-driven data corruption (context destruction releases them; failure aborts startup), but it weakens the documented manual-lifetime invariant. | Use small RAII cleanup guards or a helper struct that deletes created objects on the error path, mirroring `theme::Post::create`'s explicit cleanup; keep the drop-order comment and `#![deny(clippy::undocumented_unsafe_blocks)]` discipline. | Add a unit test/injection seam for a failing GL creation after one object exists (or refactor creation into a testable cleanup function) asserting cleanup calls are made; keep existing glyph/surface bounds tests passing. |

## Verified protections (reviewed, no change required in this pass)

- **Git process runner** (`crates/fiveed-git/src/process.rs`):
  - Uses `Command` args (no shell) with `--literal-pathspecs`, `core.fsmonitor=false`,
    `color.ui=false`, `log.showSignature=false`, `--no-ext-diff`, `--no-textconv` on
    diff/show/log review paths; forces `LC_ALL=C`, `GIT_EDITOR=true`,
    `GIT_SEQUENCE_EDITOR=true`, `GIT_MERGE_AUTOEDIT=no`, `GIT_PAGER=cat`,
    `GIT_TERMINAL_PROMPT=0`; `GIT_OPTIONAL_LOCKS=0` on reads.
  - Read-only commands neutralize repository-local/worktree `filter.*` drivers via
    `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_*`/`GIT_CONFIG_VALUE_*` env (no shell split; handles
    `.`/`=`/quotes/backslashes; tested with hostile filter names and existing
    `read_only_commands_neutralize_repository_filters`/worktree tests). Explicit writes
    retain repository filters/hooks/network helpers as documented residual.
  - Ref/branch/tag/stash/cherry-pick/revert/worktree names pass `clean_ref`/hex `hash`
    validation and/or `--`/`--end-of-options`; commit messages go by stdin; history reword
    editor uses fixed shell text with values expanded inside double quotes
    (`FIVEED_GIT_TODO`, `FIVEED_GIT_MESSAGE`), never shell-parsed; NUL rejected for
    reword.
  - Bounded stdout/stderr, per-command timeouts, nonblocking poll, process-group
    termination with SIGTERM→SIGKILL grace, cancellation wake socket, no shell
    expansion. `flatpak-spawn --host --watch-bus --env=NAME=VALUE ... -- git` keeps each
    env value in one argument and terminates options with `--`.
- **Project/build process safety** (`crates/fiveed-project/src/jobs.rs`, `lib.rs`):
  - `project.5ed` is bounded (4 MiB), version-checked, and project commands require an
    explicit `Y` approval query (manual-input guarded; approval tied to loaded source
    hash/content, re-checked before command run); project file changes refuse command
    execution; `reprint` refuses untrusted or changed files.
  - Build discovery checks ownership/permissions/symlink target folder before running
    `build.sh`/`Makefile`; commands run in their own process group; stop sends CONT/TERM
    then escalates to KILL; drop kills stragglers; polling is bounded per frame and build
    output/line count is capped; Flatpak argv uses `--directory=... --` and `shell`
    program/args are fixed.
  - Residual documented TOCTOU between path trust check and shell/make reopen remains.
- **Terminal/agent PTY** (`crates/fiveed-terminal/src/lib.rs`, `watch.rs`):
  - PTY opened with CLOEXEC; `setsid --ctty --` after optional `flatpak-spawn --host
    --watch-bus --`; program starting with `-` cannot be parsed as an option; input queue
    capped at 1 MiB; grid clamped; watch uses inotify `DONT_FOLLOW`/nonblocking no-follow
    regular-file checks and bounded directories/files; agents are loaded only from user
    config (`Paths`), never project settings.
- **Filesystem writes** (`crates/fiveed-core/src/file.rs`, `themes.rs`, `start.rs`,
  project `lib.rs`):
  - `Document` refuses FIFOs/devices with O_NONBLOCK + regular-file checks; atomic saves
    create a same-directory temp file, sync, copy owner/mode/ACL, `persist` or
    `persist_noclobber`; rename/delete act on directory entry with symlink refusal;
    existing symlink save behavior is intentional and covered by `links_are_kept...`;
    temporary save files are cleaned up.
  - Theme/recents/read config reads use `O_NOFOLLOW | O_NONBLOCK` and bounded `take` reads
    (4 MiB themes/state/config); recents rejects symlink/FIFO and caps bytes/lines/path;
    project source uses bounded read for load/reprint/recheck; core temp inputs use
    `tempfile` (0600, random name); `bench.save` uses `create_new` (no symlink follow).
  - Verified existing tests: `fiveed-core/tests/safety.rs`, `crates/fiveed-project/src/lib.rs::tests::symlink...`,
    `broken_symlink...`, `fiveed-ui/src/start.rs::recents_fifo_and_symlink...`,
    `themes.rs` no-follow/FIFO tests.
- **Unsafe blocks** (`crates/fiveed-render/src/{lib,theme}.rs`,
  `crates/fiveed-platform/src/{lib,selection}.rs`):
  - All are covered by `#![deny(clippy::undocumented_unsafe_blocks)]` with SAFETY comments
    and reviewed: glyph buffer mode/pitch/length bounds (`glyph_fits`), atlas placement and
    reset recursion bound, clamped surface size (16384), shader source NUL check, program
    creation/error cleanup, VAO/VBO interleaved stride, post-pass empty VAO + fullscreen
    triangle, explicit field drop order `Frame { renderer, display }` and `Display` fields
    (clipboard worker joined while wl_display/window alive; reader dropped before window);
    GL loader CString conversion nulls bad symbol names. No new memory-unsafety finding.
  - Clipboard selection reads are bounded (1 s idle, 5 s total, 64 MiB) and lossy UTF-8;
    publish uses smithay clipboard; no other network/IPC sockets besides internal
    `UnixStream::pair` cancellation channels.
- **Scripts**:
  - `check-package.sh`, `smoke-package.sh`, `smoke-rust.sh`, `check-docs.sh`,
    `gen-docs.sh`, `test-check-docs.sh`, `bench.sh` workdir use `mktemp -d` (or
    documented safe patterns); `smoke-package.sh` sets 700 on work/run; package checks use
    fixed trusted paths and quoted package arguments; `ci-apt-update.sh` only removes
    matched apt source files; no eval/remote shell interpolation found. (P-04/P-05 are the
    remaining temp-path issues above.)
- **Packaging metadata**:
  - `packaging/io.github.colorlesspilgrimage.FiveEd.desktop` has `Exec=5ed %F`,
    `Terminal=false`, valid MimeType/Icon; CI runs `desktop-file-validate` and
    `appstreamcli validate --no-net`.
  - Flatpak manifest uses offline Cargo (`CARGO_NET_OFFLINE=true`), no `--share=network`,
    no X11 socket; `cargo-sources.json` has 186 archive entries matching the 186
    non-workspace `Cargo.lock` crates exactly, all from `https://static.crates.io` with
    SHA-256 checksums (verified by a script in this audit).
- **CI workflows**:
  - Top-level `permissions: contents: read` on all workflows; checkout steps set
    `persist-credentials: false`; `release` job alone has `contents: write` for
    tag/release; action versions pinned by commit SHA (`checkout`, `cache`,
    `upload-artifact`, `download-artifact`, `flatpak-builder`, `cargo-deny-action`);
    `workflow_dispatch` tag/commit inputs are regex-validated then passed through env
    variables (no expression interpolation into shell code); release tag check compares
    against `Cargo.toml` version and metainfo; checksums generated for release files.
    Remaining CI items: P-03 (rustup bootstrap), P-08 (privileged PR container), and
    release artifacts have checksums but no signing/attestation (residual).
- **Dependencies** (`Cargo.lock`, `deny.toml`):
  - `Cargo.lock` has 196 packages: 10 workspace crates + 186 crates.io registry packages;
    no git/path dependencies outside workspace; all `Cargo.lock` entries checked against
    `packaging/flatpak/cargo-sources.json`.
  - `deny.toml` allows only MIT/Apache-2.0/Unicode-3.0/ISC/BSD-2-Clause/Zlib; denies
    unknown registries/git sources. `cargo metadata --locked` succeeds. CI runs
    `cargo-deny-action` with `check advisories licenses sources --locked --target
    x86_64-unknown-linux-gnu`. Local `cargo-deny`/`cargo-audit` are not installed and no
    RustSec database/network was available, so no offline advisory/CVE verification was
    possible in this pass.

## Residual risks / limitations

- **Offline advisory gap:** dependency vulnerabilities, yanked crates, unmaintained
  crates and exact license compliance were not mechanically rechecked locally; CI's
  pinned `cargo-deny-action` is the only advisory gate observed. No local `cargo-audit`
  or `cargo-deny` binary exists in the environment.
- **Untrusted C libraries:** FreeType (font parsing) and the Wayland/GL/EGL/llvmpipe
  stack remain trusted C/foreign code. Malicious font files, GLSL shaders from theme
  shader files, and driver bugs are outside Rust unsafe review; no font/GL fuzzing or
  sanitizers were run.
- **Flatpak:** P-01 is the dominant packaging risk; even after removal of host
  permissions, `--filesystem=home`-style access is broad if retained, and `flatpak-spawn`
  host integration remains an escape hatch by design. Flatpak runtime/SDK and
  `flatpak-builder` action are external supply-chain inputs.
- **Git/repository trust:** Explicit write/network git operations still honor repository
  hooks (`core.hooksPath`), `core.sshCommand`, remote helpers (`remote.*.uploadpack`),
  filters, and submodule config (documented in `SECURITY_AUDIT.md`); users must trust a
  repository before committing/fetching/pushing. Build script/Makefile path check → spawn
  remains TOCTOU by design; P-02 group/ACL hole is additional. A hostile repo can also
  make `git config --includes` read a blocking FIFO; timeout/process-group cleanup
  bounds it, but untrusted repositories should still be treated as local code-influence
  unless executed commands are reviewed.
- **State/temp files:** P-04/P-05/P-07 remain; `save_recents` is best-effort non-atomic
  state; `bench.sh` currently also fails on missing corpus (`src/custom/5ed_helper.cpp`),
  so its insecure default write path is latent until repaired. `docs/audit/code-quality.md`
  M1 already tracks the broken bench harness.
- **Unsafe limits:** Unsafe code was reviewed statically; no Miri/ASan/coverage-guided
  fuzzing was available. GL context/driver limits and Wayland clipboard provider
  behavior are external; `fiveed-render`/`fiveed-platform` rely on the documented
  drop-order and lifetime invariants. P-09 is cleanup-only.
- **Release provenance:** Actions are SHA-pinned and checksums are generated, but release
  artifacts are not signed/attested and there is no SBOM/transparency artifact; the
  release workflow's build-time rustup bootstrap is P-03.
- **Secrets:** No hardcoded secrets found in the audited process/packaging/CI surface.
  The app has no network listener/client; git network commands inherit the user's
  existing credentials/agents by design. Config startup logging deliberately omits
  agent definitions (`agents`) because they can contain private arguments/environment
  values.

## Checks run in this audit (all read-only)

- Inspected `Cargo.lock`, `deny.toml`, all crate `Cargo.toml` files, Flatpak YAML,
  desktop/metainfo files, `cargo-sources.json`, all `.github/workflows/*.yml`, and
  `scripts/*.sh`/`*.py`.
- Ran `cargo metadata --locked` and a Python comparison of `Cargo.lock` packages against
  `cargo-sources.json` (186/186 exact match, all archive entries have SHA-256).
- Attempted local `cargo deny`/`cargo audit` (not installed: `cargo deny` reports no such
  command; no advisory tool present).
- Grepped all process/exec/unsafe/filesystem/symlink/temp/network patterns across
  `crates/` and reviewed every `unsafe` block in `fiveed-render` and `fiveed-platform`.
- Exercised hostile git filter-name/config parsing with a throwaway shell/Python
  reproduction (no repository files modified).

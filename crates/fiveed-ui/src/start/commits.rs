use super::recents::Recent;
use crate::clean_limited;
use std::{path::Path, process::Command, time::Duration};

/// How many recent projects contribute commits to the table.
const COMMIT_REPOS: usize = 4;
/// Commits read from each recent repository.
const COMMITS_PER_REPO: &str = "3";
/// Git log format: short hash, decorations, summary, unix author time.
const GIT_LOG_FORMAT: &str = "%h%x09%D%x09%s%x09%at";
/// Bound the start screen's git output; an untrusted repository can carry
/// arbitrarily long commit subjects.
const GIT_LOG_LIMIT: usize = 1 << 20;
/// Time a repository's `git log` may take before it is stopped.
const GIT_LOG_TIMEOUT: Duration = Duration::from_secs(3);

/// One commit row in the start screen's table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Commit {
    pub hash: String,
    pub branch: String,
    pub summary: String,
    pub repo: String,
    pub age: String,
    pub time: u64,
}

/// A compact relative age: `just now`, `2m ago`, `1h ago`, `yesterday`, `3d ago`.
pub(crate) fn relative_age(now: u64, then: u64) -> String {
    let secs = now.saturating_sub(then);
    match secs {
        0..60 => "just now".into(),
        60..3_600 => format!("{}m ago", secs / 60),
        3_600..86_400 => format!("{}h ago", secs / 3_600),
        86_400..172_800 => "yesterday".into(),
        _ => format!("{}d ago", secs / 86_400),
    }
}

/// The branch (or ref) label from git's `%D` decorations.
pub(crate) fn branch_from_decorations(decorations: &str) -> String {
    let parts: Vec<&str> = decorations
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    for part in &parts {
        if let Some(name) = part.strip_prefix("HEAD -> ") {
            return name.to_string();
        }
    }
    let mut head = false;
    for part in &parts {
        if *part == "HEAD" {
            head = true;
            continue;
        }
        if part.starts_with("tag: ") {
            continue;
        }
        return (*part).to_string();
    }
    if head { "HEAD".into() } else { "—".into() }
}

/// Parse `git log --format=<GIT_LOG_FORMAT>` output into table rows.
pub(crate) fn parse_log(output: &str, repo: &str, now: u64) -> Vec<Commit> {
    let mut commits = vec![];
    for line in output.lines() {
        let Some((rest, at)) = line.rsplit_once('\t') else {
            continue;
        };
        let Ok(time) = at.trim().parse::<u64>() else {
            continue;
        };
        let mut fields = rest.splitn(3, '\t');
        let (Some(hash), Some(decorations), Some(summary)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if hash.trim().is_empty() {
            continue;
        }
        commits.push(Commit {
            hash: clean_limited(hash.trim(), 64),
            branch: clean_limited(&branch_from_decorations(decorations), 256),
            summary: clean_limited(summary.trim_end(), 2048),
            repo: clean_limited(repo, 1024),
            age: relative_age(now, time),
            time,
        });
    }
    commits
}

/// Run `git log` in up to four of the most recent projects. Failures (not a
/// repository, no git, missing path) just contribute no rows.
pub(crate) fn collect_commits(recents: &[Recent], now: u64) -> Vec<Commit> {
    let mut commits = vec![];
    for recent in recents.iter().take(COMMIT_REPOS) {
        let Some(bytes) = bounded_log(&recent.path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut rows = parse_log(&text, &path_name(&recent.path), now);
        // Only ref tips carry `%D` decorations; repeat the repository's current
        // branch on its older commits so the Branch column is not mostly empty.
        if let Some(branch) = rows
            .iter()
            .find(|c| !c.branch.is_empty() && c.branch != "—" && c.branch != "HEAD")
            .map(|c| c.branch.clone())
        {
            for row in &mut rows {
                if row.branch == "—" {
                    row.branch = branch.clone();
                }
            }
        }
        commits.extend(rows);
    }
    commits.sort_by(|a, b| b.time.cmp(&a.time));
    commits
}

/// Read the start screen's `git log` output, stopping at the limit instead of
/// buffering all of a hostile commit's subject.
fn bounded_log(path: &Path) -> Option<Vec<u8>> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(path)
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "color.ui=false",
            "log",
            "--no-show-signature",
            "-n",
            COMMITS_PER_REPO,
            &format!("--format={GIT_LOG_FORMAT}"),
        ])
        .env("GIT_PAGER", "cat")
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0");
    read_git_log(cmd, GIT_LOG_TIMEOUT)
}

/// Run a git log command with a byte cap and a timeout using the shared
/// bounded Git process runner. The command runs in its own process group and
/// the whole group is terminated on timeout, overflow, read error or exit of a
/// parent that left a grandchild holding stdout. No reader thread is used.
pub(crate) fn read_git_log(cmd: Command, timeout: Duration) -> Option<Vec<u8>> {
    let out = fiveed_git::run_bounded(cmd, timeout, GIT_LOG_LIMIT).ok()?;
    (out.status == 0).then_some(out.bytes)
}

pub(crate) fn path_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string());
    clean_limited(&name, 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start::unix_now;
    use std::fs;
    use std::path::PathBuf;
    use std::time::Instant;

    #[test]
    fn commit_log_parser_reads_hash_branch_summary_and_age() {
        let now = 1_700_000_000u64;
        let sample = "\
a94f21c\tHEAD -> feature/git-hunk-staging, origin/feature/git-hunk-staging\tgit: stage individual lines inside hunk view\t1699999160
8c1d04e\tHEAD -> main\tpanel: preserve scroll offset on Alt+O split\t1699992800
4e7b9a2\t\tsearch: fast-path ASCII literal scan in mmap buffer\t1699740800
not a commit line
";
        let commits = parse_log(sample, "5ed", now);
        assert_eq!(commits.len(), 3);
        assert_eq!(commits[0].hash, "a94f21c");
        assert_eq!(commits[0].branch, "feature/git-hunk-staging");
        assert_eq!(
            commits[0].summary,
            "git: stage individual lines inside hunk view"
        );
        assert_eq!(commits[0].repo, "5ed");
        assert_eq!(commits[0].age, "14m ago");
        assert_eq!(commits[1].branch, "main");
        assert_eq!(commits[1].age, "2h ago");
        assert_eq!(commits[2].branch, "—");
        assert_eq!(commits[2].age, "3d ago");

        assert_eq!(relative_age(now, now - 30), "just now");
        assert_eq!(relative_age(now, now - 120), "2m ago");
        assert_eq!(relative_age(now, now - 3_700), "1h ago");
        assert_eq!(relative_age(now, now - 90_000), "yesterday");
        assert_eq!(relative_age(now, now - 3 * 86_400), "3d ago");
        assert_eq!(relative_age(now, now + 10), "just now");

        assert_eq!(branch_from_decorations("HEAD -> main, origin/main"), "main");
        assert_eq!(branch_from_decorations("tag: v1"), "—");
        assert_eq!(branch_from_decorations("HEAD, tag: v1"), "HEAD");
    }

    fn gone(pid: u32) -> bool {
        match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Err(_) => true,
            Ok(stat) => stat
                .rsplit(')')
                .next()
                .is_some_and(|rest| rest.trim_start().starts_with('Z')),
        }
    }

    fn wait_gone(pid: u32) -> bool {
        let start = Instant::now();
        while !gone(pid) {
            if start.elapsed() > Duration::from_millis(1500) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }

    #[test]
    fn log_helper_honours_the_timeout_and_byte_limit() {
        // A command that never writes or exits is stopped after the timeout.
        let started = Instant::now();
        let mut slow = Command::new("/bin/sh");
        slow.args(["-c", "sleep 10"]);
        assert!(read_git_log(slow, Duration::from_millis(150)).is_none());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "timeout took {:?}",
            started.elapsed()
        );
        // Output beyond the 1 MiB cap is rejected.
        let mut big = Command::new("/bin/sh");
        big.args(["-c", "head -c 1300000 /dev/zero | tr '\\0' x"]);
        assert!(read_git_log(big, Duration::from_secs(5)).is_none());
        // Normal output still comes back.
        let mut ok = Command::new("/bin/sh");
        ok.args(["-c", "printf hello"]);
        assert_eq!(
            read_git_log(ok, Duration::from_secs(5)).as_deref(),
            Some(&b"hello"[..])
        );
    }

    #[test]
    fn timeout_kills_a_grandchild_holding_stdout() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file: PathBuf = dir.path().join("grandchild.pid");
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            &format!("sleep 30 & echo $! > '{}'; wait", pid_file.display()),
        ]);
        let started = Instant::now();
        assert!(read_git_log(cmd, Duration::from_millis(200)).is_none());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "timeout took {:?}",
            started.elapsed()
        );
        let pid: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(wait_gone(pid), "grandchild {pid} survived the timeout");
    }

    #[test]
    fn child_exit_with_a_grandchild_holding_stdout_does_not_leak() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file: PathBuf = dir.path().join("grandchild.pid");
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            &format!("sleep 30 & echo $! > '{}'", pid_file.display()),
        ]);
        let started = Instant::now();
        let result = read_git_log(cmd, Duration::from_secs(5));
        assert_eq!(result.as_deref(), Some(&b""[..]));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "parent exit waited for the grandchild: {:?}",
            started.elapsed()
        );
        let pid: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(wait_gone(pid), "grandchild {pid} survived parent exit");
    }

    #[test]
    fn unix_now_is_reasonable() {
        assert!(unix_now() > 1_600_000_000);
    }
}

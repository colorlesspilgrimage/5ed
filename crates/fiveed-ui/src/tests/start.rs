use super::*;
use crate::start::{self, Recent};
use std::path::{Path, PathBuf};

const SHIPPED_BINDINGS: &str = include_str!("../../../../ship_files/bindings.5ed");

fn framed_editor() -> Editor {
    let cfg = Config::parse(SHIPPED_BINDINGS).unwrap();
    let (bindings, errors) = Bindings::load(&cfg);
    assert!(errors.is_empty());
    let theme = Config::parse("style_workspace_chrome = 2;").unwrap();
    Editor::new(&Config::default(), bindings, theme, "")
}

fn write_project(dir: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("project.5ed"),
        format!(
            "version(2);\nproject_name = \"{name}\";\npatterns = {{ \"*.txt\" }};\n\
             load_paths = {{ .linux = {{ {{ .path = \".\", .relative = true }} }} }};\n"
        ),
    )
    .unwrap();
    std::fs::write(dir.join("main.txt"), "hello\n").unwrap();
    dir.to_path_buf()
}

#[test]
fn recents_file_round_trip_dedupe_and_cap() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user");
    assert!(start::load_recents(Some(&user)).is_empty());
    assert!(start::load_recents(None).is_empty());
    assert_eq!(
        start::recents_path(Some(&user)),
        Some(user.join("recent-projects.txt"))
    );
    // Missing or corrupt lines are tolerated, duplicates keep the newest stamp.
    let text = "\
/home/a/one\t100
not a line
/home/a/two\t200
/home/a/one\t300
/home/a/bad\tnope

/home/a/three\t50
";
    let parsed = start::parse_recents(text);
    assert_eq!(
        parsed
            .iter()
            .map(|r| r.path.to_str().unwrap())
            .collect::<Vec<_>>(),
        ["/home/a/one", "/home/a/two", "/home/a/three"]
    );
    assert_eq!(
        parsed[0].opened, 300,
        "duplicate keeps the newest timestamp"
    );
    // Capped at twelve, most recent first.
    let many: Vec<Recent> = (0..20u64)
        .map(|i| Recent {
            path: PathBuf::from(format!("/p/{i}")),
            opened: 10_000 - i,
        })
        .collect();
    let formatted = start::format_recents(&many);
    let round = start::parse_recents(&formatted);
    assert_eq!(round.len(), start::RECENTS_CAP);
    assert_eq!(round[0].path, PathBuf::from("/p/0"));
    assert_eq!(round[11].path, PathBuf::from("/p/11"));
    assert!(formatted.lines().all(|line| line.split('\t').count() == 2));
    // Save and reload through the user directory.
    start::save_recents(Some(&user), &round);
    assert_eq!(start::load_recents(Some(&user)), round);
    assert!(user.join("recent-projects.txt").is_file());
    // A huge state file is read only up to the bound, and long lines are skipped.
    std::fs::write(user.join("recent-projects.txt"), vec![b'x'; 3 << 20]).unwrap();
    assert!(start::load_recents(Some(&user)).is_empty());
    let mut many = String::new();
    for i in 0..5000 {
        many.push_str(&format!("/p/{i}\t{}\n", 1000 + i));
    }
    let parsed = start::parse_recents(&many);
    assert_eq!(parsed.len(), start::RECENTS_CAP);
    assert!(parsed.iter().all(|r| r.path.as_os_str().len() <= 4096));
    // Without a user directory there is no persistence.
    start::save_recents(None, &round);
    assert!(start::load_recents(None).is_empty());
}

#[test]
fn start_is_visible_only_without_project_or_real_file_under_framed_chrome() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = framed_editor();
    assert!(e.start_visible());
    let file = dir.path().join("notes.txt");
    std::fs::write(&file, "one\n").unwrap();
    e.open(&file, Some(0)).unwrap();
    assert!(!e.start_visible(), "a real file hides the start surface");

    let mut e = framed_editor();
    let root = write_project(&dir.path().join("proj"), "alpha");
    e.load_project(&root).unwrap();
    assert!(e.build.project.is_some());
    assert!(
        !e.start_visible(),
        "a loaded project hides the start surface"
    );

    // Built-in scratch buffers do not count as real files.
    let mut e = framed_editor();
    let _ = add_file(&mut e, "*notes*", b"x");
    assert!(e.start_visible());

    // Other themes (unframed chrome) never show the start surface.
    let cfg = Config::parse(SHIPPED_BINDINGS).unwrap();
    let (bindings, _) = Bindings::load(&cfg);
    let e = Editor::new(&Config::default(), bindings, Config::default(), "");
    assert!(!e.start_visible());
}

#[test]
fn load_project_records_the_project_root() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user");
    let root = write_project(&dir.path().join("alpha"), "alpha");
    let mut e = framed_editor();
    e.user_directory = Some(user.clone());
    e.load_project(&root).unwrap();
    let recents = start::load_recents(Some(&user));
    assert_eq!(recents.len(), 1);
    assert_eq!(recents[0].path, std::path::absolute(&root).unwrap());
    assert!(recents[0].opened > 0);
}

#[test]
fn start_keys_move_selection_and_enter_opens_the_recent_project() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user");
    let one = write_project(&dir.path().join("one"), "one");
    let two = write_project(&dir.path().join("two"), "two");
    start::save_recents(
        Some(&user),
        &[
            Recent {
                path: two.clone(),
                opened: 2_000,
            },
            Recent {
                path: one.clone(),
                opened: 1_000,
            },
        ],
    );
    let mut e = framed_editor();
    e.user_directory = Some(user.clone());
    assert!(e.start_visible());
    // j/Down wrap forward, k/Up wrap backward.
    e.input("J", 0, None);
    assert_eq!(e.start.selected, 1);
    e.input("Down", 0, None);
    assert_eq!(e.start.selected, 0, "selection wraps forward");
    e.input("K", 0, None);
    assert_eq!(e.start.selected, 1, "k wraps backward");
    e.input("Up", 0, None);
    assert_eq!(e.start.selected, 0);
    // Only bare keys belong to the start surface.
    e.input("J", SHIFT, None);
    assert_eq!(e.start.selected, 0);
    // Enter opens the selected recent project and records it.
    e.input("Return", 0, None);
    assert_eq!(
        e.build.project.as_ref().map(|p| p.name.as_str()),
        Some("two")
    );
    assert_eq!(message(&e), "Loaded two");
    assert!(!e.start_visible());
    let saved = start::load_recents(Some(&user));
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0].path, two);
    assert_eq!(saved[1].path, one);
    assert_eq!(saved[0].opened, saved[0].opened.max(saved[1].opened));
}

#[test]
fn enter_on_a_stale_recent_reports_the_error_and_stays_on_the_start_screen() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user");
    start::save_recents(
        Some(&user),
        &[Recent {
            path: dir.path().join("missing"),
            opened: 5,
        }],
    );
    let mut e = framed_editor();
    e.user_directory = Some(user);
    e.input("Return", 0, None);
    assert!(e.build.project.is_none());
    assert!(e.start_visible());
    assert!(message(&e).contains("No project.5ed found"));
}

#[test]
fn commit_log_parser_reads_hash_branch_summary_and_age() {
    let now = 1_700_000_000u64;
    let sample = "\
a94f21c\tHEAD -> feature/git-hunk-staging, origin/feature/git-hunk-staging\tgit: stage individual lines inside hunk view\t1699999160
8c1d04e\tHEAD -> main\tpanel: preserve scroll offset on Alt+O split\t1699992800
4e7b9a2\t\tsearch: fast-path ASCII literal scan in mmap buffer\t1699740800
not a commit line
";
    let commits = start::parse_log(sample, "5ed", now);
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

    assert_eq!(start::relative_age(now, now - 30), "just now");
    assert_eq!(start::relative_age(now, now - 120), "2m ago");
    assert_eq!(start::relative_age(now, now - 3_700), "1h ago");
    assert_eq!(start::relative_age(now, now - 90_000), "yesterday");
    assert_eq!(start::relative_age(now, now - 3 * 86_400), "3d ago");
    assert_eq!(start::relative_age(now, now + 10), "just now");

    assert_eq!(
        start::branch_from_decorations("HEAD -> main, origin/main"),
        "main"
    );
    assert_eq!(start::branch_from_decorations("tag: v1"), "—");
    assert_eq!(start::branch_from_decorations("HEAD, tag: v1"), "HEAD");
    assert_eq!(start::chord_label("O", fiveed_config::CONTROL), "Ctrl O");
    assert_eq!(start::chord_label("G", fiveed_config::ALT), "Alt G");
    assert_eq!(
        start::chord_label("Comma", fiveed_config::CONTROL),
        "Ctrl ,"
    );
    assert_eq!(
        start::chord_label("K", fiveed_config::CONTROL | fiveed_config::SHIFT),
        "Ctrl Shift K"
    );
}

#[test]
fn start_log_helper_honours_the_timeout_and_byte_limit() {
    use std::process::Command;
    use std::time::{Duration, Instant};
    // A command that never writes or exits is stopped after the timeout.
    let started = Instant::now();
    let slow = start::read_git_log(
        {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", "sleep 10"]);
            c
        },
        Duration::from_millis(150),
    );
    assert!(slow.is_none());
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "timeout took {:?}",
        started.elapsed()
    );
    // Output beyond the 1 MiB cap is rejected.
    let mut big = Command::new("/bin/sh");
    big.args(["-c", "head -c 1300000 /dev/zero | tr '\\0' x"]);
    assert!(start::read_git_log(big, Duration::from_secs(5)).is_none());
    // Normal output still comes back.
    let mut ok = Command::new("/bin/sh");
    ok.args(["-c", "printf hello"]);
    assert_eq!(
        start::read_git_log(ok, Duration::from_secs(5)).as_deref(),
        Some(&b"hello"[..])
    );
}

#[test]
fn collect_commits_reads_a_real_repository_when_git_is_available() {
    use std::process::Command;
    if Command::new("git").arg("--version").output().is_err() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("demo");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "5ed test"]);
    git(&["config", "user.email", "test@example.invalid"]);
    git(&["config", "commit.gpgsign", "false"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&["add", "a.txt"]);
    git(&["commit", "-q", "-m", "first commit"]);

    std::fs::write(repo.join("a.txt"), "two\n").unwrap();
    git(&["add", "a.txt"]);
    git(&["commit", "-q", "-m", "second commit"]);

    let recents = [Recent {
        path: repo.clone(),
        opened: start::unix_now(),
    }];
    let commits = start::collect_commits(&recents, start::unix_now());
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0].summary, "second commit");
    assert_eq!(commits[1].summary, "first commit");
    assert_eq!(commits[0].repo, "demo");
    assert!(!commits[0].hash.is_empty());
    assert_eq!(
        commits[0].branch, commits[1].branch,
        "older commits reuse the current branch when %D is empty"
    );
    assert_ne!(commits[0].branch, "—");

    // prepare_start caches the table until the recents change.
    let mut e = framed_editor();
    e.user_directory = Some(dir.path().join("user"));
    e.start.recents = recents.to_vec();
    e.start.loaded = true;
    e.prepare_start();
    assert_eq!(e.start.commits.len(), 2);
    e.start.commits.clear();
    e.prepare_start();
    assert!(
        e.start.commits.is_empty(),
        "commits are cached until recents change"
    );
    e.start.recents[0].opened += 1;
    e.start.version += 1;
    e.prepare_start();
    assert_eq!(e.start.commits.len(), 2);

    // A hostile repository with a multi-megabyte commit subject is bounded
    // instead of buffering all of Git's output into memory.
    std::fs::write(repo.join("big.txt"), "x\n").unwrap();
    let message = dir.path().join("message.txt");
    std::fs::write(&message, "A".repeat(2 << 20)).unwrap();
    git(&["add", "big.txt"]);
    git(&["commit", "-q", "-F", message.to_str().unwrap()]);
    let started = std::time::Instant::now();
    let commits = start::collect_commits(&recents, start::unix_now());
    assert!(commits.is_empty());
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

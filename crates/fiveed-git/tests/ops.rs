//! Operations in progress, conflicts, discard, ignore and cancellation.
use fiveed_git::{
    Action, Change, Item, ListKind, Snapshot, Status, Task,
    ops::{Op, OpAction, ignore_line},
    refresh,
};
use std::{
    fs, io,
    path::Path,
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};
fn wait<T: Send + 'static>(t: Task<T>) -> io::Result<T> {
    let start = Instant::now();
    loop {
        if let Some(result) = t.poll() {
            return result;
        }
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn run(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .current_dir(root)
        .env("GIT_EDITOR", "true")
        .args(args)
        .output()
        .unwrap()
}
fn git(root: &Path, args: &[&str]) -> String {
    let out = run(root, args);
    assert!(
        out.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
/// A Git command expected to stop on a conflict.
fn conflict(root: &Path, args: &[&str]) {
    assert!(!run(root, args).status.success(), "{args:?} succeeded");
}
fn init() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-b", "main"]);
    for (k, v) in [
        ("user.name", "Tests"),
        ("user.email", "tests@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", "/dev/null"),
    ] {
        git(d.path(), &["config", k, v]);
    }
    d
}
fn read(root: &Path) -> Arc<Snapshot> {
    Arc::new(wait(refresh(root, 100)).unwrap())
}
fn file(state: &Snapshot, name: &str) -> Change {
    state.lists[ListKind::Files]
        .iter()
        .find_map(|r| match &r.item {
            Item::File(c) if c.path == Path::new(name) => Some(c.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{name} not in the file list"))
}
fn commit(root: &Path, name: &str, text: &str, message: &str) {
    fs::write(root.join(name), text).unwrap();
    git(root, &["add", "--", name]);
    git(root, &["commit", "-q", "-m", message]);
}
/// main and topic both change `f`; HEAD is main.
fn diverged() -> tempfile::TempDir {
    let d = init();
    let root = d.path();
    commit(root, "f", "base\n", "base");
    git(root, &["switch", "-q", "-c", "topic"]);
    commit(root, "f", "topic\n", "topic");
    commit(root, "g", "second\n", "topic 2");
    git(root, &["switch", "-q", "main"]);
    commit(root, "f", "main\n", "main");
    d
}
fn op(root: &Path) -> Option<Op> {
    read(root).in_progress
}

#[test]
fn merge_conflict_resolve_and_continue_without_an_editor() {
    let d = diverged();
    let root = d.path();
    assert_eq!(op(root), None);
    conflict(root, &["merge", "topic"]);
    let s = read(root);
    assert_eq!(s.in_progress, Some(Op::Merge));
    assert!(
        s.lists[ListKind::Status]
            .iter()
            .any(|r| r.label.starts_with("IN PROGRESS: merge")
                && r.item == Item::Operation(Op::Merge))
    );
    let f = file(&s, "f");
    assert!(f.conflicted());
    // Skip does not exist for a merge.
    assert!(
        wait(s.execute(Action::Op(OpAction::Skip)))
            .unwrap_err()
            .to_string()
            .contains("cannot be skipped")
    );
    fs::write(root.join("f"), "both\n").unwrap();
    wait(s.execute(Action::Toggle(f))).unwrap();
    let s = read(root);
    assert!(!file(&s, "f").conflicted());
    let start = Instant::now();
    wait(s.execute(Action::Op(OpAction::Continue))).unwrap();
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(op(root), None);
    assert_eq!(
        git(root, &["rev-list", "--count", "--merges", "HEAD"]).trim(),
        "1"
    );
    assert!(
        wait(read(root).execute(Action::Op(OpAction::Abort)))
            .unwrap_err()
            .to_string()
            .contains("No merge")
    );
}

#[test]
fn abort_a_merge() {
    let d = diverged();
    let root = d.path();
    conflict(root, &["merge", "topic"]);
    wait(read(root).execute(Action::Op(OpAction::Abort))).unwrap();
    assert_eq!(op(root), None);
    assert_eq!(fs::read_to_string(root.join("f")).unwrap(), "main\n");
}

#[test]
fn rebase_cherry_pick_and_revert_are_detected() {
    let d = diverged();
    let root = d.path();
    let main = git(root, &["rev-parse", "main"]);
    conflict(root, &["rebase", "topic"]);
    assert_eq!(op(root), Some(Op::Rebase));
    // Skip drops main's commit; the rebase then ends.
    wait(read(root).execute(Action::Op(OpAction::Skip))).unwrap();
    assert_eq!(op(root), None);
    git(root, &["reset", "-q", "--hard", main.trim()]);
    let topic = git(root, &["rev-parse", "topic~1"]);
    conflict(root, &["cherry-pick", topic.trim()]);
    assert_eq!(op(root), Some(Op::CherryPick));
    wait(read(root).execute(Action::Op(OpAction::Abort))).unwrap();
    assert_eq!(op(root), None);

    commit(root, "f", "later\n", "later");
    conflict(root, &["revert", "--no-edit", "HEAD~1"]);
    assert_eq!(op(root), Some(Op::Revert));
    assert!(!Op::Revert.skips() && !Op::Merge.skips());
    wait(read(root).execute(Action::Op(OpAction::Abort))).unwrap();
    assert_eq!(op(root), None);
}

#[test]
fn operation_in_a_linked_worktree() {
    let d = diverged();
    let root = d.path();
    let w = tempfile::tempdir().unwrap();
    let tree = w.path().join("tree");
    git(
        root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            tree.to_str().unwrap(),
            "main",
        ],
    );
    conflict(&tree, &["merge", "topic"]);
    assert_eq!(op(&tree), Some(Op::Merge));
    // The main worktree has nothing in progress.
    assert_eq!(op(root), None);
    wait(read(&tree).execute(Action::Op(OpAction::Abort))).unwrap();
    assert_eq!(op(&tree), None);
}

#[test]
fn discard_changes_and_new_files() {
    let d = init();
    let root = d.path();
    for name in ["-f", "tracked", ":(glob)*"] {
        commit(root, name, "base\n", name);
    }
    for name in ["-f", "tracked"] {
        fs::write(root.join(name), "changed\n").unwrap();
    }
    git(root, &["add", "--", "tracked"]);
    fs::write(root.join("--force"), "new\n").unwrap();
    fs::write(root.join("added"), "new\n").unwrap();
    git(root, &["add", "--", "added"]);
    fs::write(root.join("keep"), "new\n").unwrap();
    let s = read(root);
    for name in ["-f", "tracked", "--force", "added"] {
        wait(s.execute(Action::Op(OpAction::Discard(file(&s, name))))).unwrap();
    }
    assert_eq!(fs::read_to_string(root.join("-f")).unwrap(), "base\n");
    assert_eq!(fs::read_to_string(root.join("tracked")).unwrap(), "base\n");
    assert_eq!(fs::read_to_string(root.join(":(glob)*")).unwrap(), "base\n");
    assert!(!root.join("--force").exists() && !root.join("added").exists());
    let s = read(root);
    assert_eq!(s.lists[ListKind::Files].len(), 1);
    file(&s, "keep");
}

#[test]
fn discard_a_conflicted_file_and_a_rename() {
    let d = diverged();
    let root = d.path();
    conflict(root, &["merge", "topic"]);
    let s = read(root);
    wait(s.execute(Action::Op(OpAction::Discard(file(&s, "f"))))).unwrap();
    assert_eq!(fs::read_to_string(root.join("f")).unwrap(), "main\n");
    git(root, &["merge", "--abort"]);
    git(root, &["mv", "f", "moved"]);
    let s = read(root);
    wait(s.execute(Action::Op(OpAction::Discard(file(&s, "moved"))))).unwrap();
    assert!(!root.join("moved").exists());
    assert_eq!(fs::read_to_string(root.join("f")).unwrap(), "main\n");
    assert!(read(root).lists[ListKind::Files].is_empty());
}

#[test]
fn ignore_escapes_globs_and_refuses_unsafe_cases() {
    assert_eq!(
        ignore_line(Path::new("a*b?[c]#!\\ x ")),
        b"/a\\*b\\?\\[c]\\#\\!\\\\ x\\ \n"
    );
    let d = init();
    let root = d.path();
    commit(root, "tracked", "t\n", "t");
    fs::write(root.join(".gitignore"), "build").unwrap();
    git(root, &["add", ".gitignore"]);
    git(root, &["commit", "-q", "-m", "ignore"]);
    let names = ["*", "!x", "#y", "trail ", "sub/[ab]"];
    fs::create_dir(root.join("sub")).unwrap();
    for name in names.iter().chain(&["a", "sub/a"]) {
        fs::write(root.join(name), "x").unwrap();
    }
    for name in names {
        let s = read(root);
        wait(s.execute(Action::Op(OpAction::Ignore(file(&s, name))))).unwrap();
    }
    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(gitignore.starts_with("build\n/\\*\n"), "{gitignore:?}");
    // Only the files that were ignored went away; `*` did not hide others.
    let s = read(root);
    let left: Vec<_> = s.lists[ListKind::Files]
        .iter()
        .filter_map(|r| match &r.item {
            Item::File(c) => Some(c.path.to_str().unwrap().to_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(left, [".gitignore", "a", "sub/a"]);
    let tracked = Change {
        status: Status::from_porcelain(b' ', b'M'),
        path: "tracked".into(),
        original: None,
    };
    assert!(wait(s.execute(Action::Op(OpAction::Ignore(tracked)))).is_err());
    let newline = Change {
        status: Status::Untracked,
        path: "a\nb".into(),
        original: None,
    };
    assert!(wait(s.execute(Action::Op(OpAction::Ignore(newline)))).is_err());
    // A symbolic link is never followed.
    fs::remove_file(root.join(".gitignore")).unwrap();
    std::os::unix::fs::symlink(root.join("a"), root.join(".gitignore")).unwrap();
    let s = read(root);
    let err = wait(s.execute(Action::Op(OpAction::Ignore(file(&s, "sub/a"))))).unwrap_err();
    assert!(err.to_string().contains("regular file"));
    assert_eq!(fs::read_to_string(root.join("a")).unwrap(), "x");
}

#[test]
fn cancel_a_hanging_fetch() {
    let d = init();
    let root = d.path();
    commit(root, "f", "x\n", "x");
    git(root, &["config", "protocol.ext.allow", "always"]);
    git(root, &["remote", "add", "origin", "ext::sleep 60"]);
    let s = read(root);
    let task = s.execute(Action::Fetch);
    let start = Instant::now();
    while task.running().is_none() {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    let running = task.running().unwrap();
    assert_eq!(running.command, "git fetch");
    assert!(running.cancellable);
    std::thread::sleep(Duration::from_millis(200));
    assert!(task.cancel());
    let err = wait(task).unwrap_err();
    assert_eq!(err.to_string(), "Cancelled");
    assert!(start.elapsed() < Duration::from_secs(10));
    // The repository is usable: no lock was left behind.
    commit(root, "f", "y\n", "y");
}

#[test]
fn local_writes_are_not_cancelled() {
    let d = init();
    let root = d.path();
    fs::write(root.join("f"), "x").unwrap();
    let s = read(root);
    let task = s.execute(Action::All);
    let start = Instant::now();
    while task.running().is_none() {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!task.running().unwrap().cancellable);
    assert!(!task.cancel());
    wait(task).unwrap();
    assert!(file(&read(root), "f").fully_staged());
}

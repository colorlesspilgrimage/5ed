use fiveed_git::{
    Action, Item, ListKind, Snapshot, Task,
    history::{Edit, Reset, Step, Undo, undo_plan},
    refresh, refresh_graph,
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
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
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
/// Commit a file `name` with `content`, message `name`.
fn commit(root: &Path, name: &str, content: &str) {
    fs::write(root.join(name), content).unwrap();
    git(root, &["add", "--", name]);
    git(root, &["commit", "-q", "-m", name]);
}
/// Commits "a" (oldest) to "d" (newest), one file each.
fn four() -> tempfile::TempDir {
    let d = init();
    for n in ["a", "b", "c", "d"] {
        commit(d.path(), n, n)
    }
    d
}
fn subjects(root: &Path) -> String {
    git(root, &["log", "--format=%s"]).replace('\n', " ")
}
fn hash_of(s: &Snapshot, subject: &str) -> String {
    let c = s
        .history
        .commits
        .iter()
        .find(|c| c.subject == subject)
        .unwrap();
    c.hash.clone()
}
fn edit(s: &Arc<Snapshot>, e: Edit) -> io::Result<String> {
    wait(s.execute(Action::History(e)))
}
fn rebase(root: &Path, subject: &str, step: Step) -> io::Result<String> {
    let s = read(root);
    let h = hash_of(&s, subject);
    edit(&s, Edit::Rebase(h, step))
}

#[test]
fn log_rows_align_with_commit_info_under_a_graph() {
    let d = init();
    let root = d.path();
    commit(root, "base", "x");
    git(root, &["switch", "-q", "-c", "side"]);
    commit(root, "side", "x");
    git(root, &["switch", "-q", "main"]);
    commit(root, "main", "x");
    git(root, &["merge", "-q", "--no-edit", "side"]);
    git(root, &["tag", "v1"]);
    let s = Arc::new(wait(refresh_graph(root, 100, true)).unwrap());
    let rows = &s.lists[ListKind::Commits];
    assert_eq!(rows.len(), 4);
    assert_eq!(s.history.commits.len(), 4);
    for (row, c) in rows.iter().zip(&s.history.commits) {
        assert_eq!(row.item, Item::Commit(c.hash.clone()));
        assert!(row.label.contains(&c.short) && row.label.contains(&c.subject));
    }
    assert!(rows[0].label.starts_with("*"), "{}", rows[0].label);
    assert!(rows[0].label.contains("(HEAD -> main, tag: v1)"));
    assert!(rows.iter().any(|r| r.label.starts_with("| *")));
    assert_eq!(s.history.commits[0].parents, 2);
    assert_eq!(s.history.commits[3].parents, 0);
    let plain = read(root);
    assert!(
        plain.lists[ListKind::Commits][0]
            .label
            .starts_with(&plain.history.commits[0].short)
    );
    assert!(
        plain
            .history
            .reflog
            .as_deref()
            .unwrap()
            .starts_with("merge side")
    );
    // A rebase across the merge is refused.
    let e = rebase(root, "base", Step::Drop).unwrap_err().to_string();
    assert!(e.contains("merge"), "{e}");
}

#[test]
fn drop_squash_fixup_and_move() {
    let d = four();
    let root = d.path();
    rebase(root, "b", Step::Drop).unwrap();
    assert_eq!(subjects(root), "d c a ");
    assert!(!root.join("b").exists());
    rebase(root, "c", Step::Newer).unwrap();
    assert_eq!(subjects(root), "c d a ");
    rebase(root, "c", Step::Older).unwrap();
    assert_eq!(subjects(root), "d c a ");
    rebase(root, "c", Step::Fixup).unwrap();
    assert_eq!(subjects(root), "d a ");
    assert_eq!(git(root, &["show", "HEAD~1:c"]), "c");
    rebase(root, "d", Step::Squash).unwrap();
    assert_eq!(git(root, &["log", "--format=%s"]).lines().count(), 1);
    let body = git(root, &["log", "-1", "--format=%B"]);
    assert!(body.contains('a') && body.contains('d'), "{body}");
    let e = rebase(root, "a", Step::Fixup).unwrap_err().to_string();
    assert!(e.contains("no older commit"), "{e}");
    let e = rebase(root, "a", Step::Newer).unwrap_err().to_string();
    assert!(e.contains("newest"), "{e}");
}

#[test]
fn edit_stops_and_reword_keeps_shell_text_literal() {
    let d = four();
    let root = d.path();
    // Dirty trees are stashed around the rebase.
    fs::write(root.join("d"), "dirty").unwrap();
    let message = "new $(touch pwned) `touch pwned` 'q\" \\n\n\nbody; touch pwned";
    rebase(root, "b", Step::Reword(message.into())).unwrap();
    assert_eq!(
        subjects(root),
        "d c new $(touch pwned) `touch pwned` 'q\" \\n a "
    );
    assert_eq!(
        git(root, &["log", "-1", "--format=%B", "HEAD~2"]).trim_end(),
        message
    );
    assert!(!root.join("pwned").exists());
    assert_eq!(fs::read_to_string(root.join("d")).unwrap(), "dirty");
    assert!(rebase(root, "c", Step::Reword(" \n".into())).is_err());
    fs::write(root.join("d"), "d").unwrap();
    let log = rebase(root, "c", Step::Edit).unwrap();
    assert!(log.contains("stopped"), "{log}");
    assert!(root.join(".git/rebase-merge").exists());
    git(root, &["rebase", "--abort"]);
}

#[test]
fn stale_snapshots_and_option_names_are_refused() {
    let d = four();
    let root = d.path();
    let old = read(root);
    let b = hash_of(&old, "b");
    commit(root, "e", "e");
    assert!(edit(&old, Edit::Rebase(b.clone(), Step::Drop)).is_err());
    let s = read(root);
    for bad in ["-x", "--orphan=x", "HEAD", "--hard", "main"] {
        for e in [
            Edit::Checkout(bad.into()),
            Edit::Reset(bad.into(), Reset::Soft),
            Edit::Revert(bad.into()),
            Edit::FixupStaged(bad.into()),
            Edit::CherryPick(vec![b.clone(), bad.into()]),
            Edit::Rebase(bad.into(), Step::Drop),
        ] {
            assert!(edit(&s, e).is_err(), "{bad}");
        }
    }
    assert_eq!(subjects(root), "e d c b a ");
    assert!(!root.join("x").exists());
    // A reflog entry that moved from an option-like name is not run.
    assert_eq!(
        undo_plan("checkout: moving from -x to main"),
        Undo::Checkout("-x".into())
    );
    git(
        root,
        &[
            "update-ref",
            "-m",
            "checkout: moving from --orphan=y to main",
            "HEAD",
            "HEAD",
        ],
    );
    let s = read(root);
    let what = s.history.reflog.clone().unwrap();
    assert!(edit(&s, Edit::Undo(what)).is_err());
    assert!(edit(&s, Edit::Undo("commit: other".into())).is_err());
}

#[test]
fn reset_revert_checkout_and_fixup_staged() {
    let d = four();
    let root = d.path();
    let s = read(root);
    let b = hash_of(&s, "b");
    edit(&s, Edit::Reset(b.clone(), Reset::Soft)).unwrap();
    assert_eq!(subjects(root), "b a ");
    assert!(git(root, &["diff", "--cached", "--name-only"]).contains('c'));
    let s = read(root);
    edit(&s, Edit::Reset(b.clone(), Reset::Mixed)).unwrap();
    assert!(git(root, &["diff", "--cached"]).is_empty());
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "cd"]);
    let s = read(root);
    edit(&s, Edit::Reset(b.clone(), Reset::Hard)).unwrap();
    assert!(!root.join("c").exists());
    let s = read(root);
    edit(&s, Edit::Revert(hash_of(&s, "b"))).unwrap();
    assert!(!root.join("b").exists());
    // Revert of a merge uses the first parent.
    git(root, &["switch", "-q", "-c", "side", "HEAD~1"]);
    commit(root, "s", "s");
    git(root, &["switch", "-q", "main"]);
    git(root, &["merge", "-q", "--no-edit", "side"]);
    let s = read(root);
    edit(&s, Edit::Revert(s.history.commits[0].hash.clone())).unwrap();
    assert!(!root.join("s").exists());
    // Fixup of the staged changes.
    fs::write(root.join("a"), "fixed").unwrap();
    git(root, &["add", "a"]);
    let s = read(root);
    edit(&s, Edit::FixupStaged(hash_of(&s, "a"))).unwrap();
    assert_eq!(git(root, &["log", "-1", "--format=%s"]).trim(), "fixup! a");
    let s = read(root);
    let a = hash_of(&s, "a");
    edit(&s, Edit::Checkout(a.clone())).unwrap();
    assert_eq!(git(root, &["rev-parse", "HEAD"]).trim(), a);
    assert!(git(root, &["branch", "--show-current"]).trim().is_empty());
}

#[test]
fn cherry_pick_and_undo() {
    let d = four();
    let root = d.path();
    git(root, &["switch", "-q", "-c", "other", "HEAD~2"]);
    let s = read(root);
    // Undo of a checkout goes back to the branch it left.
    let what = s.history.reflog.clone().unwrap();
    assert_eq!(undo_plan(&what), Undo::Checkout("main".into()));
    edit(&s, Edit::Undo(what)).unwrap();
    assert_eq!(git(root, &["branch", "--show-current"]).trim(), "main");
    git(root, &["switch", "-q", "other"]);
    let main = git(root, &["rev-list", "--reverse", "main~2..main"]);
    let picks: Vec<String> = main.lines().map(String::from).collect();
    let s = read(root);
    edit(&s, Edit::CherryPick(picks)).unwrap();
    assert_eq!(subjects(root), "d c b a ");
    // Undo of a commit keeps its changes staged.
    commit(root, "e", "e");
    let s = read(root);
    let what = s.history.reflog.clone().unwrap();
    assert_eq!(undo_plan(&what), Undo::Soft);
    edit(&s, Edit::Undo(what)).unwrap();
    assert_eq!(subjects(root), "d c b a ");
    assert_eq!(git(root, &["diff", "--cached", "--name-only"]).trim(), "e");
}

#[test]
fn files_diff_and_message_of_a_commit() {
    let d = four();
    let root = d.path();
    git(root, &["mv", "--", "c", "-renamed\tc"]);
    fs::write(root.join("d"), "changed").unwrap();
    git(root, &["commit", "-q", "-am", "summary\n\ndescription"]);
    let s = read(root);
    let head = s.history.commits[0].hash.clone();
    let rows = wait(s.commit_files(head.clone())).unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let Item::File(renamed) = &rows[0].item else {
        panic!()
    };
    assert_eq!(renamed.path, Path::new("-renamed\tc"));
    assert_eq!(renamed.original.as_deref(), Some(Path::new("c")));
    let Item::File(changed) = &rows[1].item else {
        panic!()
    };
    let diff = wait(s.commit_file_diff(head.clone(), changed.path.clone())).unwrap();
    let diff = String::from_utf8(diff.work).unwrap();
    assert!(
        diff.contains("+changed") && !diff.contains("renamed"),
        "{diff}"
    );
    assert_eq!(
        wait(s.commit_message(head)).unwrap(),
        "summary\n\ndescription"
    );
    assert!(wait(s.commit_files("--root".into())).is_err());
}

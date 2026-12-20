use fiveed_git::{Action, Change, Item, ListKind, Snapshot, Task, refresh};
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
        assert!(start.elapsed() < Duration::from_secs(15));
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
fn change(state: &Snapshot, index: usize) -> Change {
    let Item::File(c) = &state.lists[ListKind::Files][index].item else {
        panic!()
    };
    c.clone()
}
#[test]
fn literal_file_operations_and_first_commit() {
    let d = init();
    let root = d.path();
    let names = ["-name\nwith spaces", ":(glob)*", "other"];
    for name in names {
        fs::write(root.join(name), "abc\n").unwrap()
    }
    let s = read(root);
    let first = change(&s, 0);
    assert_eq!(first.path, Path::new(names[0]));
    wait(s.execute(Action::Toggle(first.clone()))).unwrap();
    let s = read(root);
    assert!(change(&s, 0).fully_staged());
    assert!(!change(&s, 1).staged());
    wait(s.execute(Action::Toggle(change(&s, 0)))).unwrap();
    wait(s.execute(Action::Toggle(change(&s, 1)))).unwrap();
    let s = read(root);
    assert_eq!(
        s.lists[ListKind::Files]
            .iter()
            .filter(|r| matches!(&r.item,Item::File(c) if c.staged()))
            .count(),
        1
    );
    wait(s.execute(Action::All)).unwrap();
    wait(s.execute(Action::Commit("first\n\nbody".into()))).unwrap();
    assert!(read(root).lists[ListKind::Files].is_empty());
    assert_eq!(
        git(root, &["log", "-1", "--format=%B"]).trim(),
        "first\n\nbody"
    );
}
#[test]
fn stage_and_unstage_the_second_hunk_only() {
    let d = init();
    let root = d.path();
    let f = root.join("a file");
    let content = (0..50).map(|i| format!("line {i}\n")).collect::<String>();
    fs::write(&f, &content).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "initial"]);
    fs::write(
        &f,
        content
            .replace("line 0\n", "first\n")
            .replace("line 45\n", "second\n"),
    )
    .unwrap();
    let s = read(root);
    let preview = wait(s.preview(s.lists[ListKind::Files][0].item.clone())).unwrap();
    assert_eq!(preview.hunks(false).len(), 2);
    wait(s.execute(preview.hunk(false, 1).unwrap())).unwrap();
    let staged = git(root, &["diff", "--cached"]);
    assert!(staged.contains("+second") && !staged.contains("+first"));
    let preview = wait(s.preview(s.lists[ListKind::Files][0].item.clone())).unwrap();
    wait(s.execute(preview.hunk(true, 0).unwrap())).unwrap();
    assert!(git(root, &["diff", "--cached"]).is_empty())
}
#[test]
fn branches_stashes_and_history() {
    let d = init();
    let root = d.path();
    fs::write(root.join("one"), "one").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "demo"]);
    let s = read(root);
    assert_eq!(s.lists[ListKind::Commits].len(), 1);
    wait(s.execute(Action::CreateBranch("topic".into(), "main".into()))).unwrap();
    assert_eq!(git(root, &["branch", "--show-current"]).trim(), "topic");
    fs::write(root.join("one"), "two").unwrap();
    wait(s.execute(Action::Stash("WIP".into()))).unwrap();
    let stashed = read(root);
    assert_eq!(stashed.lists[ListKind::Stash].len(), 1);
    wait(stashed.execute(Action::Switch("main".into()))).unwrap();
    assert_eq!(git(root, &["branch", "--show-current"]).trim(), "main");
    wait(stashed.execute(Action::PopStash("stash@{0}".into()))).unwrap();
    assert_eq!(fs::read_to_string(root.join("one")).unwrap(), "two");
    assert!(wait(s.execute(Action::Switch("-".into()))).is_err())
}

#[test]
fn add_one_line_of_a_replacement_then_unstage_it() {
    let d = init();
    let root = d.path();
    fs::write(root.join("a"), "first\nold\nlast\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "before"]);
    fs::write(root.join("a"), "first\nnew\nlast\n").unwrap();
    let s = read(root);
    for staged in [false, true] {
        let preview = wait(s.preview(s.lists[ListKind::Files][0].item.clone())).unwrap();
        let i = preview
            .patch(staged)
            .split(|&b| b == b'\n')
            .position(|l| l == b"+new")
            .unwrap();
        wait(s.execute(preview.lines(staged, i..=i).unwrap())).unwrap();
        assert_eq!(
            git(root, &["show", ":a"]),
            if staged {
                "first\nold\nlast\n"
            } else {
                "first\nold\nnew\nlast\n"
            }
        );
    }
}

#[test]
fn reject_stale_stash_positions() {
    let d = init();
    let root = d.path();
    fs::write(root.join("one"), "one").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "base"]);
    fs::write(root.join("one"), "two").unwrap();
    git(root, &["stash", "push", "-m", "two"]);
    let old = read(root);
    fs::write(root.join("one"), "three").unwrap();
    git(root, &["stash", "push", "-m", "three"]);
    assert!(wait(old.execute(Action::DropStash("stash@{0}".into()))).is_err());
    assert_eq!(read(root).lists[ListKind::Stash].len(), 2);
}

#[test]
fn panel_refresh_and_previews_do_not_run_repository_filters() {
    let d = init();
    let root = d.path();
    fs::write(
        root.join(".gitattributes"),
        "*.txt filter=evil\n*.ptxt filter=proc\n",
    )
    .unwrap();
    fs::write(root.join("a.txt"), "one\n").unwrap();
    fs::write(root.join("b.ptxt"), "one\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "base"]);
    fs::write(root.join("a.txt"), "two\n").unwrap();
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    fs::write(root.join("a.txt"), "three\n").unwrap();
    fs::write(root.join("b.ptxt"), "three\n").unwrap();
    let marker_dir = root.join("markers");
    fs::create_dir(&marker_dir).unwrap();
    let clean = marker_dir.join("clean");
    let smudge = marker_dir.join("smudge");
    let process = marker_dir.join("process");
    git(
        root,
        &[
            "config",
            "filter.evil.clean",
            &format!("touch '{}'; cat", clean.display()),
        ],
    );
    git(
        root,
        &[
            "config",
            "filter.evil.smudge",
            &format!("touch '{}'; cat", smudge.display()),
        ],
    );
    git(root, &["config", "filter.evil.required", "true"]);
    git(
        root,
        &[
            "config",
            "filter.proc.process",
            &format!("touch '{}'; cat", process.display()),
        ],
    );
    git(root, &["config", "filter.proc.required", "true"]);
    let assert_no_markers = || {
        for marker in [&clean, &smudge, &process] {
            assert!(
                !marker.exists(),
                "{} ran a repository filter",
                marker.display()
            );
        }
    };
    assert_no_markers();

    let s = read(root);
    assert_no_markers();
    let file = |name: &str| {
        s.lists[ListKind::Files]
            .iter()
            .find_map(|r| match &r.item {
                Item::File(c) if c.path == Path::new(name) => Some(r.item.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name} not in the file list"))
    };
    let preview = wait(s.preview(file("a.txt"))).unwrap();
    assert!(String::from_utf8_lossy(&preview.work).contains("+three"));
    assert_no_markers();
    let preview = wait(s.preview(file("b.ptxt"))).unwrap();
    assert!(String::from_utf8_lossy(&preview.work).contains("+three"));
    assert_no_markers();
    let preview = wait(s.preview(s.lists[ListKind::Status][0].item.clone())).unwrap();
    assert!(String::from_utf8_lossy(&preview.work).contains("a.txt"));
    assert_no_markers();
    let preview = wait(s.preview(Item::Branch("main".into()))).unwrap();
    assert!(String::from_utf8_lossy(&preview.work).contains("base"));
    assert_no_markers();
    let hash = git(root, &["rev-parse", "HEAD"]).trim().to_string();
    let preview = wait(s.preview(Item::Commit(hash))).unwrap();
    assert!(String::from_utf8_lossy(&preview.work).contains("base"));
    assert_no_markers();
    let stash = s.lists[ListKind::Stash][0].item.clone();
    let preview = wait(s.preview(stash)).unwrap();
    assert!(String::from_utf8_lossy(&preview.work).contains("two"));
    assert_no_markers();
}

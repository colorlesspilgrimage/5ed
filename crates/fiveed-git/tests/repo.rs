mod common;

use common::{git, init, wait};
use fiveed_git::{Action, Change, Item, ListKind, Snapshot, refresh_graph, refs::RefAction};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::Arc,
    time::{Duration, SystemTime},
};

fn read(root: &Path) -> Arc<Snapshot> {
    Arc::new(wait(refresh_graph(root, 100, false)).unwrap())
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
    fn hunk_range(patch: &[u8], index: usize) -> std::ops::RangeInclusive<usize> {
        let lines: Vec<&[u8]> = patch.split_inclusive(|&b| b == b'\n').collect();
        let starts: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.starts_with(b"@@ "))
            .map(|(i, _)| i)
            .collect();
        let start = starts[index];
        let end = starts.get(index + 1).copied().unwrap_or(lines.len());
        start..=end - 1
    }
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
    assert_eq!(
        preview
            .patch(false)
            .split_inclusive(|&b| b == b'\n')
            .filter(|line| line.starts_with(b"@@ "))
            .count(),
        2
    );
    let range = hunk_range(preview.patch(false), 1);
    wait(s.execute(preview.lines(false, range).unwrap())).unwrap();
    let staged = git(root, &["diff", "--cached"]);
    assert!(staged.contains("+second") && !staged.contains("+first"));
    let preview = wait(s.preview(s.lists[ListKind::Files][0].item.clone())).unwrap();
    let range = hunk_range(preview.patch(true), 0);
    wait(s.execute(preview.lines(true, range).unwrap())).unwrap();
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
    wait(s.execute(Action::Refs(RefAction::CreateBranch(
        "topic".into(),
        "main".into(),
    ))))
    .unwrap();
    assert_eq!(git(root, &["branch", "--show-current"]).trim(), "topic");
    wait(s.execute(Action::Refs(RefAction::Rename(
        "topic".into(),
        "renamed".into(),
    ))))
    .unwrap();
    assert_eq!(git(root, &["branch", "--show-current"]).trim(), "renamed");
    fs::write(root.join("one"), "two").unwrap();
    wait(s.execute(Action::Stash("WIP".into()))).unwrap();
    let stashed = read(root);
    assert_eq!(stashed.lists[ListKind::Stash].len(), 1);
    wait(stashed.execute(Action::Refs(RefAction::Switch("main".into())))).unwrap();
    assert_eq!(git(root, &["branch", "--show-current"]).trim(), "main");
    wait(stashed.execute(Action::PopStash("stash@{0}".into()))).unwrap();
    assert_eq!(fs::read_to_string(root.join("one")).unwrap(), "two");
    assert!(wait(s.execute(Action::Refs(RefAction::Switch("-".into())))).is_err())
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

#[test]
fn submodule_worktree_filters_do_not_run_on_refresh_or_preview() {
    let origin = init();
    fs::write(
        origin.path().join(".gitattributes"),
        "*.txt filter=subclean\n",
    )
    .unwrap();
    fs::write(origin.path().join("s.txt"), "one\n").unwrap();
    git(origin.path(), &["add", "."]);
    git(origin.path(), &["commit", "-q", "-m", "sub base"]);

    let d = init();
    let root = d.path();
    git(
        root,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            origin.path().to_str().unwrap(),
            "sub",
        ],
    );
    git(root, &["commit", "-q", "-m", "add sub"]);

    let sub_dir = root.join("sub");
    let markers = tempfile::tempdir().unwrap();
    let clean_marker = markers.path().join("clean");
    git(
        &sub_dir,
        &[
            "config",
            "filter.subclean.clean",
            &format!("touch '{}'; cat", clean_marker.display()),
        ],
    );
    git(&sub_dir, &["config", "filter.subclean.required", "true"]);

    // Same-length worktree edit with a future mtime forces status to hash it.
    fs::write(sub_dir.join("s.txt"), "two\n").unwrap();
    let f = fs::OpenOptions::new()
        .write(true)
        .open(sub_dir.join("s.txt"))
        .unwrap();
    let future = SystemTime::now() + Duration::from_secs(3600);
    f.set_times(
        fs::FileTimes::new()
            .set_modified(future)
            .set_accessed(future),
    )
    .unwrap();

    // Baseline: plain `git status` runs the submodule's clean filter.
    let baseline = Command::new("git")
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(["status", "--porcelain=v1"])
        .output()
        .unwrap();
    assert!(baseline.status.success());
    assert!(
        clean_marker.exists(),
        "test setup did not trigger clean filter"
    );
    fs::remove_file(&clean_marker).unwrap();

    let s = Arc::new(wait(refresh_graph(root, 100, false)).unwrap());
    assert!(!clean_marker.exists(), "refresh ran submodule clean filter");
    // Dirty submodules remain visible (Option B keeps this UX).
    let sub_file = s.lists[ListKind::Files]
        .iter()
        .find_map(|r| match &r.item {
            Item::File(c) if c.path == Path::new("sub") => Some(r.item.clone()),
            _ => None,
        })
        .expect("dirty submodule is listed in Files");
    let preview = wait(s.preview(sub_file)).unwrap();
    assert!(
        !clean_marker.exists(),
        "diff preview ran submodule clean filter"
    );
    drop(preview);

    if let Some(sub_row) = s.lists[ListKind::Submodules]
        .iter()
        .find(|r| matches!(&r.item, Item::Submodule(p) if p == Path::new("sub")))
    {
        let _ = wait(s.preview(sub_row.item.clone())).unwrap();
        assert!(
            !clean_marker.exists(),
            "submodule status preview ran submodule clean filter"
        );
    }
}

#[test]
fn submodule_external_diff_does_not_run_on_preview() {
    let origin = init();
    fs::write(origin.path().join(".gitattributes"), "*.txt diff=subdrv\n").unwrap();
    fs::write(origin.path().join("s.txt"), "one\n").unwrap();
    git(origin.path(), &["add", "."]);
    git(origin.path(), &["commit", "-q", "-m", "sub base"]);

    let d = init();
    let root = d.path();
    git(
        root,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            origin.path().to_str().unwrap(),
            "sub",
        ],
    );
    git(root, &["commit", "-q", "-m", "add sub"]);

    let sub_dir = root.join("sub");
    let markers = tempfile::tempdir().unwrap();
    let diff_marker = markers.path().join("external-diff");
    git(
        &sub_dir,
        &[
            "config",
            "diff.subdrv.command",
            &format!("touch '{}'", diff_marker.display()),
        ],
    );
    // Move the submodule HEAD ahead of the superproject's recorded gitlink.
    fs::write(sub_dir.join("s.txt"), "two\n").unwrap();
    git(
        &sub_dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-q",
            "-am",
            "sub ahead",
        ],
    );
    git(root, &["config", "diff.submodule", "diff"]);

    // Baseline: plain outer `git diff` with diff.submodule=diff spawns an inner
    // `git diff` inside the submodule that runs the external diff driver.
    let baseline = Command::new("git")
        .current_dir(root)
        .args(["diff", "--no-ext-diff", "--no-textconv", "--", "sub"])
        .output()
        .unwrap();
    assert!(baseline.status.success());
    assert!(diff_marker.exists(), "test setup did not run external diff");
    fs::remove_file(&diff_marker).unwrap();

    let s = read(root);
    let sub_file = s.lists[ListKind::Files]
        .iter()
        .find_map(|r| match &r.item {
            Item::File(c) if c.path == Path::new("sub") => Some(r.item.clone()),
            _ => None,
        })
        .expect("modified gitlink is listed as a file");
    let preview = wait(s.preview(sub_file)).unwrap();
    assert!(String::from_utf8_lossy(&preview.work).contains("Subproject commit"));
    assert!(!diff_marker.exists(), "submodule preview ran external diff");

    let head = git(root, &["rev-parse", "HEAD"]).trim().to_owned();
    let commit_preview = wait(s.preview(Item::Commit(head))).unwrap();
    assert!(String::from_utf8_lossy(&commit_preview.work).contains("add sub"));
    assert!(
        !diff_marker.exists(),
        "commit preview ran submodule external diff"
    );
}

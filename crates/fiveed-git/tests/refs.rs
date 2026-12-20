use fiveed_git::{Action, Item, ListKind, Snapshot, Task, refresh, refs::RefAction};
use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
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
fn configure(root: &Path) {
    for (k, v) in [
        ("user.name", "Tests"),
        ("user.email", "tests@example.invalid"),
        ("commit.gpgsign", "false"),
        ("tag.gpgsign", "false"),
        ("core.hooksPath", "/dev/null"),
        ("protocol.file.allow", "always"),
        ("push.negotiate", "false"),
    ] {
        git(root, &["config", k, v]);
    }
}
fn init_at(root: &Path) {
    fs::create_dir_all(root).unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    configure(root);
}
fn commit(root: &Path, file: &str, content: &str) {
    fs::write(root.join(file), content).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", file]);
}
/// A temp dir (canonical path) with `up`, a repository with one commit, and
/// `clone`, a clone of it.
fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(d.path()).unwrap();
    let up = base.join("up");
    init_at(&up);
    commit(&up, "one", "one");
    git(&base, &["clone", "-q", "up", "clone"]);
    let clone = base.join("clone");
    configure(&clone);
    (d, up, clone)
}
fn read(root: &Path) -> Arc<Snapshot> {
    Arc::new(wait(refresh(root, 100)).unwrap())
}
fn run(s: &Arc<Snapshot>, a: RefAction) -> io::Result<String> {
    wait(s.execute(Action::Refs(a)))
}
fn names(s: &Snapshot, list: ListKind) -> Vec<String> {
    s.lists[list]
        .iter()
        .map(|r| match &r.item {
            Item::Branch(n) | Item::Remote(n) | Item::Tag(n) => n.to_string_lossy().into_owned(),
            Item::Worktree(p) | Item::Submodule(p) => p.display().to_string(),
            _ => String::new(),
        })
        .collect()
}
fn current(root: &Path) -> String {
    git(root, &["branch", "--show-current"]).trim().into()
}

#[test]
fn remotes_tags_and_upstream_header() {
    let (_d, up, clone) = setup();
    git(&up, &["branch", "feature"]);
    git(&up, &["tag", "-a", "v1", "-m", "release"]);
    git(&clone, &["fetch", "-q", "--tags"]);
    commit(&clone, "two", "two");
    let s = read(&clone);
    assert_eq!(s.refs.branch.as_deref(), Some("main".as_ref()));
    assert_eq!(s.refs.upstream.as_deref(), Some("origin/main"));
    assert_eq!((s.refs.ahead, s.refs.behind), (1, 0));
    assert_eq!(s.refs.push_remote(), Some("origin".as_ref()));
    assert!(s.lists[ListKind::Status][0].label.contains("origin/main"));
    assert!(s.lists[ListKind::Status][0].label.contains("ahead 1"));
    assert!(
        s.lists[ListKind::Branches][0]
            .label
            .starts_with("* main  -> origin/main")
    );
    assert!(s.lists[ListKind::Branches][0].current);
    let mut remotes = names(&s, ListKind::Remotes);
    remotes.sort();
    assert_eq!(remotes, ["origin/feature", "origin/main"]);
    assert_eq!(names(&s, ListKind::Tags), ["v1"]);
    assert!(s.lists[ListKind::Tags][0].label.contains("release"));
    assert_eq!(
        names(&s, ListKind::Worktrees),
        [clone.display().to_string()]
    );
    assert!(s.lists[ListKind::Worktrees][0].label.starts_with('*'));
    assert!(s.lists[ListKind::Worktrees][0].current);
    assert!(s.refs.superproject.is_none());
    let p = wait(s.preview(Item::Tag("v1".into()))).unwrap();
    assert!(String::from_utf8_lossy(&p.work).contains("one"));
    let p = wait(s.preview(Item::Remote("origin/feature".into()))).unwrap();
    assert!(String::from_utf8_lossy(&p.work).contains("one"));

    // Remote names with '/' split on the longest matching remote.
    git(&clone, &["remote", "add", "or/igin", "../up"]);
    let s = read(&clone);
    let (r, b) = s.refs.split_remote("or/igin/x/y".as_ref()).unwrap();
    assert_eq!((r, b), ("or/igin".as_ref(), "x/y".as_ref()));
}

#[test]
fn checkout_remote_tag_merge_and_rebase() {
    let (_d, up, clone) = setup();
    git(&up, &["switch", "-q", "-c", "feature"]);
    commit(&up, "feature", "f");
    git(&up, &["switch", "-q", "main"]);
    git(&up, &["tag", "v1"]);
    git(&clone, &["fetch", "-q", "--tags"]);
    let s = read(&clone);
    run(&s, RefAction::CheckoutRemote("origin/feature".into())).unwrap();
    assert_eq!(current(&clone), "feature");
    assert_eq!(
        git(&clone, &["rev-parse", "--abbrev-ref", "@{u}"]).trim(),
        "origin/feature"
    );
    git(&clone, &["switch", "-q", "main"]);
    // The local branch exists now: switch to it instead of a new one.
    let s = read(&clone);
    run(&s, RefAction::CheckoutRemote("origin/feature".into())).unwrap();
    assert_eq!(current(&clone), "feature");

    let s = read(&clone);
    run(&s, RefAction::CheckoutTag("v1".into())).unwrap();
    assert_eq!(current(&clone), "");
    let s = read(&clone);
    assert!(s.refs.branch.is_none());

    git(&clone, &["switch", "-q", "main"]);
    let s = read(&clone);
    run(&s, RefAction::Merge("origin/feature".into())).unwrap();
    assert!(clone.join("feature").exists());

    git(&clone, &["switch", "-q", "-c", "topic", "v1"]);
    commit(&clone, "topic", "t");
    let s = read(&clone);
    run(&s, RefAction::Rebase("feature".into())).unwrap();
    assert!(clone.join("feature").exists() && clone.join("topic").exists());
    assert_eq!(
        git(&clone, &["rev-parse", "HEAD~1"]),
        git(&clone, &["rev-parse", "feature"])
    );

    let s = read(&clone);
    run(&s, RefAction::DeleteTag("v1".into())).unwrap();
    assert!(read(&clone).lists[ListKind::Tags].is_empty());
}

#[test]
fn delete_unmerged_branch_needs_force() {
    let (_d, _up, clone) = setup();
    git(&clone, &["switch", "-q", "-c", "side"]);
    commit(&clone, "side", "s");
    git(&clone, &["switch", "-q", "main"]);
    let s = read(&clone);
    let e = wait(s.execute(Action::Delete("side".into()))).unwrap_err();
    assert!(e.to_string().contains("not fully merged"), "{e}");
    run(&s, RefAction::ForceDelete("side".into())).unwrap();
    assert_eq!(names(&read(&clone), ListKind::Branches), ["main"]);
}

#[test]
fn push_new_rejected_force_and_delete_on_remote() {
    let (_d, up, clone) = setup();
    git(&clone, &["switch", "-q", "-c", "topic"]);
    commit(&clone, "topic", "1");
    let s = read(&clone);
    assert!(s.refs.upstream.is_none());
    assert!(s.lists[ListKind::Status][0].label.contains("no upstream"));
    run(&s, RefAction::PushNew("origin".into(), "topic".into())).unwrap();
    let s = read(&clone);
    assert_eq!(s.refs.upstream.as_deref(), Some("origin/topic"));

    // Rewrite history: a plain push is rejected, the force push works.
    git(&clone, &["commit", "-q", "--amend", "-m", "rewritten"]);
    let s = read(&clone);
    let e = wait(s.execute(Action::Push)).unwrap_err().to_string();
    assert!(
        e.contains("rejected") || e.contains("non-fast-forward"),
        "{e}"
    );
    run(&s, RefAction::ForcePush).unwrap();
    assert_eq!(
        git(&up, &["log", "-1", "--format=%s", "topic"]).trim(),
        "rewritten"
    );

    let s = read(&clone);
    run(&s, RefAction::DeleteRemote("origin/topic".into())).unwrap();
    assert!(!git(&up, &["branch"]).contains("topic"));
}

#[test]
fn worktrees_add_preview_and_remove() {
    let (_d, _up, clone) = setup();
    let s = read(&clone);
    assert!(run(&s, RefAction::AddWorktree("../".into())).is_err());
    run(&s, RefAction::AddWorktree(" ../wt ".into())).unwrap();
    let wt = clone.parent().unwrap().join("wt");
    let s = read(&clone);
    assert_eq!(s.lists[ListKind::Worktrees].len(), 2);
    assert!(names(&s, ListKind::Branches).contains(&"wt".to_string()));
    let item = s.lists[ListKind::Worktrees][1].item.clone();
    assert_eq!(item, Item::Worktree(wt.clone()));
    fs::write(wt.join("new"), "x").unwrap();
    let p = wait(s.preview(item)).unwrap();
    assert!(String::from_utf8_lossy(&p.work).contains("?? new"));

    // The worktree's own panel sees the main one as another worktree.
    let other = read(&wt);
    assert!(other.lists[ListKind::Worktrees][1].label.starts_with('*'));
    assert!(other.lists[ListKind::Worktrees][1].current);
    assert!(!other.lists[ListKind::Worktrees][0].current);
    assert!(run(&other, RefAction::RemoveWorktree(wt.clone(), false)).is_err());

    assert!(run(&s, RefAction::RemoveWorktree(clone.clone(), false)).is_err());
    assert!(run(&s, RefAction::RemoveWorktree(wt.clone(), false)).is_err());
    run(&s, RefAction::RemoveWorktree(wt.clone(), true)).unwrap();
    assert!(!wt.exists());
    // A path that is not a listed worktree is refused.
    assert!(run(&s, RefAction::RemoveWorktree("/".into(), true)).is_err());
}

#[test]
fn submodules_update_enter_and_superproject() {
    let (_d, up, clone) = setup();
    let up_url = up.display().to_string();
    git(
        &clone,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &up_url,
            "sub mod",
        ],
    );
    git(&clone, &["commit", "-q", "-m", "submodule"]);
    // Deinitialized, the submodule's repository stays in .git/modules, so
    // the update below needs no clone over the file transport.
    git(&clone, &["submodule", "deinit", "-q", "-f", "sub mod"]);
    let fresh = clone;
    let s = read(&fresh);
    assert_eq!(names(&s, ListKind::Submodules), ["sub mod"]);
    assert!(
        s.lists[ListKind::Submodules][0]
            .label
            .contains("not initialized")
    );
    assert_eq!(s.refs.uninitialized, [PathBuf::from("sub mod")]);
    let p = wait(s.preview(Item::Submodule("sub mod".into()))).unwrap();
    assert!(String::from_utf8_lossy(&p.work).contains("Not initialized"));

    run(&s, RefAction::UpdateSubmodule("sub mod".into())).unwrap();
    let s = read(&fresh);
    assert!(s.refs.uninitialized.is_empty());
    assert!(
        !s.lists[ListKind::Submodules][0]
            .label
            .contains("not initialized")
    );
    let p = wait(s.preview(Item::Submodule("sub mod".into()))).unwrap();
    assert!(String::from_utf8_lossy(&p.work).contains("Submodule sub mod"));

    let inner = read(&fresh.join("sub mod"));
    assert_eq!(inner.refs.superproject.as_deref(), Some(fresh.as_path()));
}

#[test]
fn push_new_branch_with_leading_plus_is_not_a_force_refspec() {
    let (_d, up, clone) = setup();
    git(&clone, &["switch", "-q", "-c", "+forced"]);
    commit(&clone, "plus", "1");
    let s = read(&clone);
    run(&s, RefAction::PushNew("origin".into(), "+forced".into())).unwrap();
    let heads = git(&up, &["for-each-ref", "--format=%(refname)", "refs/heads"]);
    assert!(
        heads.lines().any(|line| line == "refs/heads/+forced"),
        "{heads}"
    );
    assert!(
        !heads.lines().any(|line| line == "refs/heads/forced"),
        "the leading + acted as a force prefix: {heads}"
    );
}

#[test]
fn previews_do_not_run_signature_checks_from_repository_config() {
    use std::io::Write;
    use std::process::Stdio;
    let (d, _up, clone) = setup();
    let marker = d.path().join("gpg-was-run");
    let script = d.path().join("fake-gpg");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    git(&clone, &["config", "log.showSignature", "true"]);
    git(&clone, &["config", "gpg.program", script.to_str().unwrap()]);
    let tree = git(&clone, &["rev-parse", "HEAD^{tree}"])
        .trim()
        .to_string();
    let parent = git(&clone, &["rev-parse", "HEAD"]).trim().to_string();
    let raw = format!(
        "tree {tree}\nparent {parent}\nauthor Tests <tests@example.invalid> 1700000000 +0000\ncommitter Tests <tests@example.invalid> 1700000000 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n ZmFrZQ==\n -----END PGP SIGNATURE-----\n\nsigned subject\n"
    );
    let mut child = Command::new("git")
        .current_dir(&clone)
        .args(["hash-object", "-t", "commit", "-w", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(raw.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let hash = String::from_utf8(out.stdout).unwrap().trim().to_string();
    git(&clone, &["update-ref", "refs/heads/main", &hash]);
    let s = read(&clone);
    assert!(!marker.exists(), "refresh ran the signature helper");
    let preview = wait(s.preview(Item::Commit(hash))).unwrap();
    assert!(String::from_utf8_lossy(&preview.work).contains("signed subject"));
    assert!(!marker.exists(), "commit preview ran the signature helper");
    let preview = wait(s.preview(Item::Branch("main".into()))).unwrap();
    assert!(String::from_utf8_lossy(&preview.work).contains("signed subject"));
    assert!(!marker.exists(), "branch preview ran the signature helper");
}

#[test]
fn names_that_look_like_options_are_refused() {
    let (_d, _up, clone) = setup();
    for r in [
        "refs/tags/--output=x",
        "refs/heads/-D",
        "refs/remotes/origin/--force",
    ] {
        git(&clone, &["update-ref", r, "HEAD"]);
    }
    let s = read(&clone);
    assert!(names(&s, ListKind::Tags).contains(&"--output=x".to_string()));
    assert!(names(&s, ListKind::Branches).contains(&"-D".to_string()));
    let bad: OsString = "--output=x".into();
    for a in [
        RefAction::DeleteTag(bad.clone()),
        RefAction::CheckoutTag(bad.clone()),
        RefAction::Merge("-D".into()),
        RefAction::Rebase("-D".into()),
        RefAction::ForceDelete("-D".into()),
        RefAction::PushNew("origin".into(), "-D".into()),
        RefAction::PushNew("--receive-pack=x".into(), "main".into()),
        RefAction::DeleteRemote("origin/--force".into()),
    ] {
        assert!(run(&s, a.clone()).is_err(), "{a:?}");
    }
    assert!(wait(s.preview(Item::Tag(bad))).is_err());
    assert!(wait(s.execute(Action::Revert("HEAD".into()))).is_err());
    assert!(!clone.join("x").exists());
    // The remote branch `origin/--force` checks out to a local branch named
    // `--force` only by refusing: the switch is never run.
    assert!(run(&s, RefAction::CheckoutRemote("--force".into())).is_err());
    // Git names the new branch after the folder, so a folder that starts
    // with '-' is refused too.
    for path in ["--detach", "../-b", "-x/y"] {
        assert!(
            run(&s, RefAction::AddWorktree(path.into())).is_err(),
            "{path}"
        );
    }
    assert!(!clone.join("--detach").exists());
    assert_eq!(names(&read(&clone), ListKind::Worktrees).len(), 1);
}

#[test]
fn status_header_sanitizes_and_bounds_branch_names() {
    let (_d, _up, clone) = setup();
    let bad = "feat\u{009b}31m";
    git(&clone, &["switch", "-q", "-c", bad]);
    let s = read(&clone);
    let label = &s.lists[ListKind::Status][0].label;
    assert!(!label.chars().any(char::is_control), "{label:?}");
    assert!(
        label.contains("feat") && label.contains("\u{fffd}31m"),
        "{label:?}"
    );

    git(&clone, &["switch", "-q", "main"]);
    let long_branch = (0..36)
        .map(|_| "b".repeat(100))
        .collect::<Vec<_>>()
        .join("/");
    let long_upstream = (0..5)
        .map(|_| "u".repeat(100))
        .collect::<Vec<_>>()
        .join("/");
    git(&clone, &["switch", "-q", "-c", &long_branch]);
    git(
        &clone,
        &["config", &format!("branch.{long_branch}.remote"), "origin"],
    );
    git(
        &clone,
        &[
            "config",
            &format!("branch.{long_branch}.merge"),
            &format!("refs/heads/{long_upstream}"),
        ],
    );
    let s = read(&clone);
    let label = &s.lists[ListKind::Status][0].label;
    assert!(!label.chars().any(char::is_control));
    assert!(label.ends_with('…'), "{}", label.len());
    assert!(label.len() <= 4099, "{}", label.len());
}

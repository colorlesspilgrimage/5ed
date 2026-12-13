use fiveed_config::Config;
use fiveed_project::{Build, Project};
use std::{
    fs,
    io::ErrorKind,
    os::unix::fs::{PermissionsExt, symlink},
    time::{Duration, Instant},
};

const PROJECT: &str = r#"
version(2);
project_name="demo";
patterns={"*.rs","file*name"};
blacklist_patterns={".*","skip"};
load_paths={.linux={{.path=".",.recursive=true,.relative=true}}};
commands={
 .build={.linux="printf build",.out="*compilation*",.footer_panel=true,.save_dirty_files=true},
 .test={.linux="printf test"}
};
fkey_command={.F1="build"};
fkey_command_override={.sam={.F1="test"}};
"#;

#[test]
fn discovery_filtering_user_keys_and_approval() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("project.5ed");
    fs::write(&path, PROJECT).unwrap();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("skip")).unwrap();
    symlink(root, root.join("src/loop")).unwrap();
    for f in [
        "src/app.rs",
        "skip/lib.rs",
        ".hidden.rs",
        "main.c",
        "file name",
    ] {
        fs::write(root.join(f), "").unwrap()
    }
    let settings = Config::parse("user_name=\"sam\";").unwrap();
    let load = || Project::load(&root.join("src"), &settings).unwrap();
    let mut p = load();
    assert_eq!(p.root, root);
    assert_eq!(p.binding("F1"), Some("test"));
    assert_eq!(p.files, [root.join("file name"), root.join("src/app.rs")]);
    assert!(p.command("build").is_err());
    p.approve();
    let spec = p.command("build").unwrap();
    assert!(spec.footer && spec.save);
    assert_eq!(spec.out, "*compilation*");
    assert!(!load().approved());
    fs::write(&path, "version(2);").unwrap();
    assert!(p.command("build").is_err());
    fs::write(&path, "version(1);").unwrap();
    assert!(Project::load(root, &settings).is_err());
}

#[test]
fn trust_failures_stop_discovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let child = root.join("nested");
    fs::create_dir(&child).unwrap();
    for name in ["project.5ed", "build.sh"] {
        fs::write(root.join(name), PROJECT).unwrap();
        let path = child.join(name);
        fs::write(&path, PROJECT).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o666)).unwrap();
    }
    assert_eq!(
        Project::load(&child, &Config::default())
            .err()
            .unwrap()
            .kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(
        Build::discover(&child, true).err().unwrap().kind(),
        ErrorKind::PermissionDenied
    );
}

#[test]
fn merged_output_exit_code_and_null_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("build.sh");
    fs::write(&script,"#!/bin/sh\nread line && exit 1\nprintf A\nprintf B >&2\nhead -c 400000 /dev/zero\nprintf C\nexit 7\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let build = Build::discover(dir.path(), true).unwrap();
    let mut job = build.spawn().unwrap();
    let mut bytes = vec![];
    let start = Instant::now();
    loop {
        if let Some(s) = job.poll(&mut bytes).unwrap() {
            assert_eq!(s.code(), Some(7));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(bytes.len(), 400003);
    assert!(bytes.starts_with(b"AB") && bytes.ends_with(b"C"));
    fs::set_permissions(&script, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(build.spawn().is_err());
}

#[test]
fn reprint_refuses_untrusted_and_changed_files() {
    use std::os::unix::fs::MetadataExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("project.5ed");
    fs::write(&path, PROJECT).unwrap();
    let mut p = Project::load(root, &Config::default()).unwrap();
    let text = p.reprint().unwrap();
    assert!(text.starts_with("version(2);\nproject_name = \"demo\";\n"));
    assert!(text.contains(".sam = {\n.F1 = \"test\",\n},"));
    fs::write(&path, &text).unwrap();
    assert!(p.reprint().is_err());
    p.rewritten(text.clone());
    assert_eq!(p.reprint().unwrap(), text);
    p.approve();
    assert!(p.command("build").is_ok());

    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    let err = p.reprint().unwrap_err();
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    assert_eq!(
        err.to_string(),
        format!(
            "Not rewriting {}: other users can change it.",
            path.display()
        )
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

    // Root can give a link to another user, as an attacker's link would be.
    if fs::metadata(root).unwrap().uid() == 0 {
        let victim = root.join("victim");
        fs::write(&victim, &text).unwrap();
        fs::remove_file(&path).unwrap();
        symlink(&victim, &path).unwrap();
        std::os::unix::fs::lchown(&path, Some(4242), Some(4242)).unwrap();
        assert_eq!(
            p.reprint().unwrap_err().to_string(),
            format!(
                "Not rewriting {}: it is a link owned by another user.",
                path.display()
            )
        );
    }
}

#![allow(dead_code)]

use fiveed_git::Task;
use std::{
    io,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

pub fn wait<T: Send + 'static>(t: Task<T>) -> io::Result<T> {
    let start = Instant::now();
    loop {
        if let Some(result) = t.poll() {
            return result;
        }
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn git(root: &Path, args: &[&str]) -> String {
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

pub fn init() -> tempfile::TempDir {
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

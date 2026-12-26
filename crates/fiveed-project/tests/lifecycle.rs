use fiveed_project::{Build, Job, STOP_GRACE, host_mode};
use std::{
    ffi::OsStr,
    fs,
    path::Path,
    time::{Duration, Instant},
};

fn job(root: &Path, script: &str) -> Job {
    Build::shell(root, script, "*out*").spawn().unwrap()
}

/// Poll until the first `lines` lines of output arrive.
fn pids(job: &mut Job, out: &mut Vec<u8>, lines: usize) -> Vec<u32> {
    let start = Instant::now();
    while out.iter().filter(|c| **c == b'\n').count() < lines {
        assert!(job.poll(out).unwrap().is_none(), "the job ended early");
        assert!(start.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(2));
    }
    String::from_utf8_lossy(out)
        .lines()
        .take(lines)
        .map(|l| l.trim().parse().unwrap())
        .collect()
}

/// A process is gone once it no longer exists or only remains as a zombie of
/// a parent other than the editor.
fn gone(pid: u32) -> bool {
    match fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat
            .rsplit(')')
            .next()
            .unwrap()
            .trim_start()
            .starts_with('Z'),
    }
}

/// A signal to the process group reaches every member, but a child may still
/// be handling it when the shell's exit is seen. Allow it a moment to die.
fn dead(pid: u32) -> bool {
    let start = Instant::now();
    while !gone(pid) {
        if start.elapsed() > Duration::from_millis(500) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

fn wait(job: &mut Job, limit: Duration) -> Option<std::process::ExitStatus> {
    let start = Instant::now();
    let mut out = vec![];
    while start.elapsed() < limit {
        if let Some(status) = job.poll(&mut out).unwrap() {
            return Some(status);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

#[test]
fn host_mode_requires_an_explicit_opt_in() {
    assert!(!host_mode(Some(OsStr::new("1")), false, false));
    assert!(host_mode(Some(OsStr::new("1")), true, false));
    assert!(host_mode(Some(OsStr::new("1")), false, true));
    assert!(host_mode(Some(OsStr::new("1")), true, true));
    assert!(!host_mode(Some(OsStr::new("yes")), false, false));
    assert!(!host_mode(Some(OsStr::new("yes")), true, true));
    assert!(!host_mode(Some(OsStr::new("0")), true, true));
    assert!(!host_mode(Some(OsStr::new("")), true, false));
    assert!(!host_mode(None, false, true));
    assert!(!host_mode(None, true, true));
    assert!(!host_mode(None, false, false));
}

#[test]
fn host_commands_run_in_the_project_directory() {
    let build = Build::shell(Path::new("/work/p q"), "make -j8", "*out*");
    let host: Vec<_> = build.argv(true);
    assert_eq!(
        host,
        [
            "flatpak-spawn",
            "--host",
            "--watch-bus",
            "--directory=/work/p q",
            "--",
            "/bin/sh",
            "-c",
            "make -j8"
        ]
    );
    assert_eq!(build.argv(false), ["/bin/sh", "-c", "make -j8"]);
}

#[test]
fn spawn_failures_name_the_problem() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone");
    let err = Build::shell(&gone, "true", "*out*").spawn().err().unwrap();
    assert!(
        err.to_string().contains("Missing command directory"),
        "{err}"
    );
}

#[test]
fn stop_is_prompt_for_a_command_that_honours_terminate() {
    let dir = tempfile::tempdir().unwrap();
    let mut job = job(dir.path(), "echo $$; sleep 30 & echo $!; wait");
    let mut out = vec![];
    let ids = pids(&mut job, &mut out, 2);
    let start = Instant::now();
    job.stop();
    assert!(job.stopping());
    let status = wait(&mut job, Duration::from_secs(1)).expect("SIGTERM was ignored");
    assert!(start.elapsed() < STOP_GRACE);
    assert!(!status.success());
    assert!(job.finished());
    for pid in ids {
        assert!(dead(pid), "{pid} survived the stop");
    }
}

#[test]
fn stop_escalates_to_kill_after_the_grace_period() {
    let dir = tempfile::tempdir().unwrap();
    let mut job = job(
        dir.path(),
        "trap '' TERM; echo $$; sleep 30 & echo $!; wait; wait",
    );
    let mut out = vec![];
    let ids = pids(&mut job, &mut out, 2);
    let start = Instant::now();
    job.stop();
    assert!(
        wait(&mut job, STOP_GRACE / 2).is_none(),
        "TERM was not ignored"
    );
    let status = wait(&mut job, STOP_GRACE * 2).expect("SIGKILL was not sent");
    assert!(start.elapsed() >= STOP_GRACE);
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(status.signal(), Some(9));
    for pid in ids {
        assert!(dead(pid), "{pid} survived SIGKILL");
    }
}

#[test]
fn a_grandchild_holding_the_pipe_does_not_hold_the_job() {
    let dir = tempfile::tempdir().unwrap();
    let mut job = job(dir.path(), "sleep 31 & echo $!; exit 3");
    let start = Instant::now();
    let mut out = vec![];
    let status = loop {
        if let Some(status) = job.poll(&mut out).unwrap() {
            break status;
        }
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "poll waited for EOF"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(status.code(), Some(3));
    assert!(job.poll(&mut vec![]).is_err());
    drop(job);
    // The orphan is outside the job's lifetime: clean it up here.
    let orphan = String::from_utf8_lossy(&out).trim().to_owned();
    let _ = std::process::Command::new("kill")
        .args(["-9", &orphan])
        .status();
}

#[test]
fn dropping_a_job_reaps_it_even_when_it_ignores_terminate() {
    let dir = tempfile::tempdir().unwrap();
    let mut job = job(
        dir.path(),
        "trap '' TERM; echo $$; sleep 30 & echo $!; wait; wait",
    );
    let mut out = vec![];
    let ids = pids(&mut job, &mut out, 2);
    let start = Instant::now();
    drop(job);
    assert!(start.elapsed() < Duration::from_secs(2));
    // The direct child was waited for: no zombie remains.
    assert!(!Path::new(&format!("/proc/{}", ids[0])).exists());
    assert!(dead(ids[1]));
}

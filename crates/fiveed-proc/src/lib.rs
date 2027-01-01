//! Process-group signalling shared by git commands, build jobs and terminals.
//!
//! Children are spawned in their own process group; terminating the leader is
//! not enough because grandchildren can hold pipes or keep working. [`Group`]
//! signals the whole group, waits a bounded grace period for the leader, then
//! escalates to `SIGKILL` and reaps it.
#![forbid(unsafe_code)]
pub mod host;
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    process::Child,
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(5);

/// The process group of a child spawned with `process_group(0)`.
pub struct Group {
    pid: Option<Pid>,
}

impl Group {
    pub fn new(child: &Child) -> Self {
        Self {
            pid: i32::try_from(child.id()).ok().and_then(Pid::from_raw),
        }
    }

    /// Send `signal` to every member of the group.
    pub fn signal(&self, signal: Signal) {
        if let Some(pid) = self.pid {
            let _ = kill_process_group(pid, signal);
        }
    }

    /// `SIGKILL` the whole group and the leader.
    pub fn kill(&self, child: &mut Child) {
        self.signal(Signal::KILL);
        let _ = child.kill();
    }

    /// Signal the group, wait up to `grace` for the leader to exit, then
    /// `SIGKILL` any stragglers and reap the leader.
    pub fn terminate(&self, child: &mut Child, signal: Signal, grace: Duration) {
        self.signal(signal);
        if !grace.is_zero() {
            let deadline = Instant::now() + grace;
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
                    _ => break,
                }
            }
        }
        // Kill any process-group member left behind, even if the leader exited
        // during the grace period.
        self.signal(Signal::KILL);
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{BufRead, BufReader},
        os::unix::process::{CommandExt, ExitStatusExt},
        process::{Command, Stdio},
    };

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
            thread::sleep(POLL);
        }
        true
    }

    fn first_line(child: &mut Child) -> String {
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        line.trim().to_owned()
    }

    #[test]
    fn terminate_escalates_after_grace_and_kills_the_whole_group() {
        // The shell and its child both ignore SIGTERM, so only the SIGKILL
        // escalation can end them.
        let mut child = Command::new("/bin/sh")
            .args(["-c", "trap '' TERM; sleep 30 & echo $!; wait"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let pid: u32 = first_line(&mut child).parse().unwrap();
        let group = Group::new(&child);
        let start = Instant::now();
        group.terminate(&mut child, Signal::TERM, Duration::from_millis(100));
        assert!(
            start.elapsed() >= Duration::from_millis(100),
            "returned before the grace period: {:?}",
            start.elapsed()
        );
        let status = child.try_wait().unwrap().expect("leader was reaped");
        assert_eq!(status.signal(), Some(Signal::KILL.as_raw()));
        assert!(wait_gone(pid), "grandchild {pid} survived terminate");
    }

    #[test]
    fn terminate_reaps_a_child_that_exits_during_grace() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "echo ready; exec sleep 0.05"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        assert_eq!(first_line(&mut child), "ready");
        thread::sleep(Duration::from_millis(100));
        let group = Group::new(&child);
        let start = Instant::now();
        group.terminate(&mut child, Signal::TERM, Duration::from_secs(2));
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "waited out the full grace after exit: {:?}",
            start.elapsed()
        );
        assert!(child.try_wait().unwrap().is_some());
    }
}

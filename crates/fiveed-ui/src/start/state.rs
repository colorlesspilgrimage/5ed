use super::chord_label;
use super::commits::{Commit, collect_commits};
use super::recents::{RECENTS_CAP, Recent, load_recents, save_recents};
use super::unix_now;
use crate::Editor;
use fiveed_config::{Command, Command::*};
use std::{
    path::Path,
    sync::mpsc::{self, TryRecvError},
};

/// Start-screen state kept on the editor.
#[derive(Default)]
pub(crate) struct Start {
    pub recents: Vec<Recent>,
    pub selected: usize,
    pub commits: Vec<Commit>,
    pub loaded: bool,
    pub(crate) version: u64,
    commits_version: Option<u64>,
    commits_rx: Option<mpsc::Receiver<Vec<Commit>>>,
    commits_pending_version: Option<u64>,
    /// Precomputed action-row chords, filled once per start-screen session.
    pub(super) action_chords: Option<[String; START_ACTIONS.len()]>,
}

/// The start screen's action rows.
pub(super) const START_ACTIONS: [(&str, Command); 5] = [
    ("Open file", InteractiveOpenOrNew),
    ("New file", InteractiveNew),
    ("Switch buffer", InteractiveSwitchBuffer),
    ("Git panel", GitOpen),
    ("Command lister", CommandLister),
];

impl Start {
    fn clamp_selection(&mut self) {
        self.selected = self.selected.min(self.recents.len().saturating_sub(1));
    }

    /// Move the selection by `delta`, wrapping at both ends.
    pub(crate) fn step(&mut self, delta: i32) {
        let len = self.recents.len() as i64;
        if len == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as i64 + delta as i64).rem_euclid(len) as usize;
    }
}

impl Editor {
    /// Load the state file once. A missing or unreadable file means no recents.
    pub(crate) fn ensure_recents(&mut self) {
        if self.start.loaded {
            return;
        }
        self.start.recents = load_recents(self.user_directory.as_deref());
        self.start.loaded = true;
        self.start.version = self.start.version.wrapping_add(1);
        self.start.clamp_selection();
    }

    /// Remember `root` as the most recently opened project and write the file
    /// best-effort. Called after a project loads successfully.
    pub(crate) fn record_project(&mut self, root: &Path) {
        let Ok(root) = std::path::absolute(root) else {
            return;
        };
        self.ensure_recents();
        let opened = unix_now();
        self.start.recents.retain(|r| r.path != root);
        self.start.recents.insert(0, Recent { path: root, opened });
        self.start.recents.truncate(RECENTS_CAP);
        self.start.selected = 0;
        self.start.version = self.start.version.wrapping_add(1);
        save_recents(self.user_directory.as_deref(), &self.start.recents);
    }

    /// The start surface replaces the panes when no project is loaded, no real
    /// file is open and the framed chrome is active.
    pub(crate) fn start_visible(&self) -> bool {
        self.chrome_style().is_framed()
            && self.build.project.is_none()
            && !self.files.iter().any(|f| f.doc.path().is_some())
    }

    /// Read the recents once and refresh the git log only when the recents
    /// changed. In the real editor the git calls run on a background thread and
    /// are polled non-blockingly from here; unit tests keep the synchronous
    /// path so their expectations stay deterministic.
    pub(crate) fn prepare_start(&mut self) {
        self.ensure_recents();
        if self.start.action_chords.is_none() {
            let chords = START_ACTIONS.map(|(_, cmd)| {
                self.bindings
                    .key_for("keys_file", cmd)
                    .map(|(key, mods)| chord_label(&key, mods))
                    .unwrap_or_default()
            });
            self.start.action_chords = Some(chords);
        }
        #[cfg(test)]
        {
            if self.start.commits_version == Some(self.start.version) {
                return;
            }
            self.start.commits = collect_commits(&self.start.recents, unix_now());
            self.start.commits_version = Some(self.start.version);
        }
        #[cfg(not(test))]
        {
            let _ = self.poll_start_commits();
        }
    }

    /// Poll the background commit collector from the periodic editor poll.
    /// Returns whether the visible start-screen rows changed.
    pub(crate) fn poll_start(&mut self) -> bool {
        #[cfg(test)]
        {
            false
        }
        #[cfg(not(test))]
        {
            if !self.start_visible() && self.start.commits_rx.is_none() {
                return false;
            }
            self.poll_start_commits()
        }
    }

    /// Poll the background commit collector and start a new one when the
    /// recents version changed. Never blocks the draw loop; stale results from
    /// an older version are discarded. Returns whether the commit rows changed.
    pub(crate) fn poll_start_commits(&mut self) -> bool {
        let mut changed = false;
        let polled = self.start.commits_rx.as_ref().map(mpsc::Receiver::try_recv);
        match polled {
            Some(Ok(commits)) => {
                let version = self.start.commits_pending_version.take();
                self.start.commits_rx = None;
                if version == Some(self.start.version) {
                    self.start.commits = commits;
                    self.start.commits_version = Some(self.start.version);
                    changed = true;
                }
            }
            Some(Err(TryRecvError::Empty)) => {}
            Some(Err(TryRecvError::Disconnected)) => {
                let version = self.start.commits_pending_version.take();
                self.start.commits_rx = None;
                if version == Some(self.start.version) {
                    self.start.commits.clear();
                    self.start.commits_version = Some(self.start.version);
                    changed = true;
                }
            }
            None => {}
        }
        if self.start.commits_version == Some(self.start.version)
            || self.start.commits_pending_version == Some(self.start.version)
        {
            return changed;
        }
        let recents = self.start.recents.clone();
        let now = unix_now();
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("start-commits".into())
            .spawn(move || {
                let commits = collect_commits(&recents, now);
                let _ = tx.send(commits);
            });
        if spawned.is_ok() {
            self.start.commits_rx = Some(rx);
            self.start.commits_pending_version = Some(self.start.version);
        } else {
            self.start.commits_version = Some(self.start.version);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start::Commit;
    use fiveed_config::{Bindings, Config};
    use std::time::{Duration, Instant};

    fn test_editor() -> Editor {
        let cfg = Config::parse(include_str!("../../../../ship_files/bindings.5ed")).unwrap();
        let (bindings, errors) = Bindings::load(&cfg);
        assert!(errors.is_empty());
        Editor::new(&Config::default(), bindings, Config::default(), "")
    }

    #[test]
    fn start_step_and_clamp_are_safe_without_recents() {
        let mut start = Start::default();
        start.step(1);
        start.step(-1);
        assert_eq!(start.selected, 0);
        start.selected = usize::MAX;
        start.clamp_selection();
        assert_eq!(start.selected, 0);
        start.recents = vec![
            Recent {
                path: "/one".into(),
                opened: 2,
            },
            Recent {
                path: "/two".into(),
                opened: 1,
            },
        ];
        start.selected = usize::MAX;
        start.clamp_selection();
        assert_eq!(start.selected, 1);
        start.step(1);
        assert_eq!(start.selected, 0);
    }

    #[test]
    fn background_commit_poll_is_non_blocking_and_discards_stale_results() {
        let mut e = test_editor();
        e.start.loaded = true;
        e.start.version = 1;
        e.start.commits = vec![Commit {
            summary: "previous".into(),
            ..Default::default()
        }];
        let (tx, rx) = mpsc::channel();
        e.start.commits_rx = Some(rx);
        e.start.commits_pending_version = Some(1);
        tx.send(vec![Commit {
            summary: "stale".into(),
            ..Default::default()
        }])
        .unwrap();
        e.start.version = 2;
        e.poll_start_commits();
        assert_eq!(
            e.start.commits.first().map(|c| c.summary.as_str()),
            Some("previous"),
            "a result from an older recents version is discarded"
        );
        assert_eq!(e.start.commits_version, None);
        let deadline = Instant::now() + Duration::from_secs(5);
        while e.start.commits_version != Some(2) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
            e.poll_start_commits();
        }
        assert_eq!(e.start.commits_version, Some(2));
        assert!(e.start.commits.is_empty());
        e.poll_start_commits();
        assert!(e.start.commits_rx.is_none());
        assert_eq!(e.start.commits_version, Some(2));
    }
}

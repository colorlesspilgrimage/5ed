use super::*;
use fiveed_project::{Build, Diagnostic, Job, Project, Severity};
use std::path::PathBuf;

pub(super) struct Builds {
    pub project: Option<Project>,
    pub settings: Config,
    pub root: PathBuf,
    pub pending: Option<String>,
    pub output: Option<usize>,
    pub visible: bool,
    pub status: String,
    /// `Severity::Error` diagnostics parsed from the current/last build.
    pub errors: usize,
    pub directory: PathBuf,
    pub shell_out: Option<String>,
    pub previous_shell: Option<Build>,
    follow: bool,
    job: Option<Job>,
    /// Replaced or abandoned commands that are still ending.
    stopping: Vec<Job>,
    scanned: usize,
}
impl Builds {
    pub fn new(cfg: &Config) -> Self {
        Self {
            project: None,
            settings: cfg.clone(),
            root: PathBuf::new(),
            pending: None,
            output: None,
            visible: false,
            status: String::new(),
            errors: 0,
            directory: std::env::current_dir().unwrap_or_default(),
            shell_out: None,
            previous_shell: None,
            follow: false,
            job: None,
            stopping: vec![],
            scanned: 0,
        }
    }
}
impl Editor {
    pub fn building(&self) -> bool {
        self.build.job.is_some() || !self.build.stopping.is_empty()
    }
    /// Stop the running command without blocking: SIGTERM now and SIGKILL
    /// from `poll_build` if it outlives the grace period.
    fn stop_build(&mut self) {
        if let Some(mut job) = self.build.job.take() {
            job.stop();
            self.build.stopping.push(job);
        }
    }
    pub fn load_project(&mut self, from: &Path) -> io::Result<()> {
        self.build.pending = None;
        self.build.project = None;
        let mut project = Project::load(from, &self.build.settings)?;
        self.save_all()?;
        for path in std::mem::take(&mut project.files) {
            self.open(&path, None)?;
        }
        self.message = format!("Loaded {}", project.name);
        self.build.project = Some(project);
        Ok(())
    }
    /// Rewrite project.5ed in the latest project-file version through its
    /// buffer, so an open copy stays in sync and the change can be undone.
    /// Saving follows your own link to the real file.
    pub(super) fn reprint_project(&mut self) -> io::Result<()> {
        let project = self
            .build
            .project
            .as_ref()
            .ok_or_else(|| io::Error::other("Load a project first"))?;
        let (path, text) = (project.path(), project.reprint()?);
        self.open(&path, None)?;
        let path = std::path::absolute(&path)?;
        let f = self
            .files
            .iter_mut()
            .find(|f| f.doc.path() == Some(&path))
            .ok_or_else(|| io::Error::other("Could not open the project file"))?;
        if f.doc.buffer.bytes() != text.as_bytes() {
            let range = 0..f.doc.buffer.len();
            f.doc
                .buffer
                .edit(
                    &[Edit {
                        range,
                        text: text.as_bytes(),
                    }],
                    &mut f.views,
                )
                .map_err(io::Error::other)?;
            f.doc.save()?;
        }
        self.message = format!("Reprinted {}", path.display());
        if let Some(project) = self.build.project.as_mut() {
            project.rewritten(text)
        }
        Ok(())
    }
    pub(super) fn save_all(&mut self) -> io::Result<()> {
        for id in 0..self.files.len() {
            let f = &self.files[id];
            if !f.readonly && f.doc.buffer.is_dirty() && f.doc.path().is_some() {
                self.indent_before_save(id);
                self.files[id].save()?
            }
        }
        Ok(())
    }
    pub(super) fn project_commands(&self) -> impl Iterator<Item = &str> {
        self.build.project.iter().flat_map(Project::names)
    }
    pub(super) fn project_key(&mut self, key: &str) -> io::Result<()> {
        let name = self
            .build
            .project
            .as_ref()
            .and_then(|p| p.binding(key))
            .ok_or_else(|| io::Error::other("No command for this function key"))?
            .to_owned();
        self.project_command(name)
    }
    pub(super) fn project_command(&mut self, name: String) -> io::Result<()> {
        let project = self
            .build
            .project
            .as_ref()
            .ok_or_else(|| io::Error::other("Load a project first"))?;
        if !project.approved() {
            self.build.pending = Some(name);
            self.ask(ProjectFkeyCommand);
            return Ok(());
        }
        self.start(project.command(&name)?)
    }
    pub(super) fn confirm(&mut self, yes: bool) -> io::Result<()> {
        if let Some(name) = self.build.pending.take()
            && yes
            && let Some(project) = self.build.project.as_mut()
        {
            project.approve();
            self.project_command(name)?;
        }
        Ok(())
    }
    pub(super) fn automatic_build(&mut self, footer: bool) -> io::Result<()> {
        let cwd = self.build.directory.clone();
        let dir = self
            .file()
            .doc
            .path()
            .and_then(Path::parent)
            .unwrap_or(&cwd);
        let save = self
            .build
            .settings
            .flag("automatically_save_changes_on_build", true);
        let mut build = match Build::discover(dir, save) {
            Err(e) if e.kind() == io::ErrorKind::NotFound && dir != cwd => {
                Build::discover(&cwd, save)?
            }
            result => result?,
        };
        build.footer = footer;
        self.start(build)
    }
    pub(super) fn start(&mut self, spec: Build) -> io::Result<()> {
        if spec.save {
            self.save_all()?
        }
        let job = spec.spawn()?;
        if self.build.job.is_some() {
            self.stop_build();
            self.message = "Stopped the previous command".into();
        }
        let id = self
            .files
            .iter()
            .enumerate()
            .skip(2)
            .find(|(_, f)| f.readonly && f.label == spec.out)
            .map(|(i, _)| i)
            .unwrap_or_else(|| {
                self.files
                    .push(File::new(Document::scratch(), &spec.out, true));
                self.files.len() - 1
            });
        self.files[id] = File::new(Document::scratch(), &spec.out, true);
        self.build.job = Some(job);
        self.build.root = spec.root.clone();
        self.build.status = "RUNNING".into();
        self.build.errors = 0;
        self.build.visible = spec.footer;
        self.build.output = Some(id);
        self.jump_list = Some(id);
        self.build.scanned = 0;
        if !spec.footer {
            self.show(self.active, id)
        }
        self.build.follow = spec.follow;
        Ok(())
    }
    pub fn poll_build(&mut self) -> bool {
        let mut discard = vec![];
        self.build.stopping.retain_mut(|job| {
            discard.clear();
            !matches!(job.poll(&mut discard), Ok(Some(_)) | Err(_))
        });
        let Some(job) = self.build.job.as_mut() else {
            return false;
        };
        let mut text = vec![];
        match job.poll(&mut text) {
            Ok(None) if text.is_empty() => return false,
            Ok(None) => (),
            Ok(Some(status)) => {
                self.build.status = if status.success() {
                    "PASSED".into()
                } else {
                    format!("FAILED ({status})")
                };
                self.build.job = None;
            }
            Err(e) => {
                self.build.status = format!("FAILED ({e})");
                self.build.job = None;
            }
        }
        let output = &mut self.files[self.build.output.unwrap()];
        let b = &mut output.doc.buffer;
        // Bound the in-memory log and line index. A process may keep
        // producing output long after its build panel is hidden.
        if b.len() + text.len() > 64 * 1024 * 1024 || b.line_count() > 1_000_000 {
            self.build.status = "STOPPED at build log limit".into();
            self.stop_build();
            return true;
        }
        b.append_output(&text);
        if self.build.follow {
            for view in &mut output.views {
                view.cursor = b.len()
            }
        }
        let end = b.line_count() - usize::from(self.build.job.is_some());
        let mut diagnostics = vec![];
        let mut errors = 0;
        for row in self.build.scanned..end {
            let bytes = b.slice(b.line(row));
            if let Some(mut d) = Diagnostic::parse(&String::from_utf8_lossy(&bytes)) {
                if d.severity == Severity::Error {
                    errors += 1
                }
                d.path = self.build.root.join(d.path);
                diagnostics.push((row, d))
            }
        }
        self.build.errors += errors;
        let id = self.build.output.unwrap();
        for (row, diagnostic) in diagnostics {
            let hit = navigation::Hit::diagnostic(row, diagnostic, &mut self.files, self.tab);
            self.files[id].list.hits.push(hit);
        }
        self.build.scanned = end;
        true
    }
}

#[cfg(test)]
mod lifecycle {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn build_errors_count_diagnostics_and_reset() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        let script = "printf 'a.c:1:1: error: one\\nb.c:2:3: warning: w\\nc.c:3:4: error: two\\n'";
        e.start(Build::shell(dir.path(), script, "*out*")).unwrap();
        assert_eq!(e.build.errors, 0);
        let start = Instant::now();
        while e.building() {
            e.poll_build();
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(e.build.errors, 2);
        e.start(Build::shell(
            dir.path(),
            "printf 'a.c:1:1: error: one\\n'",
            "*out*",
        ))
        .unwrap();
        assert_eq!(e.build.errors, 0, "a new build resets the count");
        let start = Instant::now();
        while e.building() {
            e.poll_build();
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(e.build.errors, 1, "the count does not accumulate");
        e.start(Build::shell(dir.path(), "printf clean", "*out*"))
            .unwrap();
        let start = Instant::now();
        while e.building() {
            e.poll_build();
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(e.build.errors, 0);
    }

    #[test]
    fn a_new_command_stops_the_running_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        let marker = dir.path().join("first-ended");
        let first = format!(
            "trap 'touch {}; exit 143' TERM; echo ready; sleep 30 & wait",
            marker.display()
        );
        e.start(Build::shell(dir.path(), &first, "*out*")).unwrap();
        let start = Instant::now();
        while e.files[e.build.output.unwrap()].doc.buffer.is_empty() {
            e.poll_build();
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(2));
        }
        e.start(Build::shell(dir.path(), "printf second", "*out*"))
            .unwrap();
        assert_eq!(e.message, "Stopped the previous command");
        let start = Instant::now();
        while e.building() {
            e.poll_build();
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(marker.exists(), "the first command never saw SIGTERM");
        assert_eq!(e.build.status, "PASSED");
        let out = &e.files[e.build.output.unwrap()];
        assert_eq!(out.doc.buffer.bytes().as_ref(), b"second");
    }
}

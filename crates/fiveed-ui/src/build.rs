use super::*;
use fiveed_project::{Build, Diagnostic, Job, Project, Severity};
use std::path::PathBuf;

type CountKey = (Option<FileId>, usize, u64, u64, u64);
type CountCache = std::cell::RefCell<Option<(CountKey, (usize, usize))>>;

#[derive(Default)]
pub(super) struct Builds {
    pub project: Option<Project>,
    /// Bumped when a project is loaded so menu caches keyed on command names
    /// invalidate without hashing unbounded names.
    pub(super) project_revision: u64,
    pub settings: Config,
    pub root: PathBuf,
    pub output: Option<FileId>,
    pub visible: bool,
    pub status: String,
    /// Keycap text of the `build_in_build_panel` binding, refreshed when a build starts.
    pub again: String,
    pub directory: PathBuf,
    pub shell_out: Option<String>,
    pub previous_shell: Option<Build>,
    follow: bool,
    job: Option<Job>,
    /// Replaced or abandoned commands that are still ending.
    stopping: Vec<Job>,
    scanned: usize,
    /// Bumped when a new build output buffer starts, invalidating count caches.
    generation: u64,
    count_cache: CountCache,
}
impl Builds {
    pub fn new(cfg: &Config) -> Self {
        Self {
            settings: cfg.clone(),
            directory: std::env::current_dir().unwrap_or_default(),
            ..Default::default()
        }
    }
}
/// Cached error and warning counts from the last build's diagnostics.
pub(super) fn counts(build: &Builds, files: &Files) -> (usize, usize) {
    let Some(id) = build.output else {
        return (0, 0);
    };
    let Some(file) = files.get(id) else {
        return (0, 0);
    };
    let key = (
        Some(id),
        file.list.hits.len(),
        file.list.generation,
        file.doc.buffer.revision(),
        build.generation,
    );
    if let Some((cached_key, counts)) = *build.count_cache.borrow()
        && cached_key == key
    {
        return counts;
    }
    let (mut errors, mut warnings) = (0, 0);
    for hit in &file.list.hits {
        match hit.severity {
            Severity::Error => errors += 1,
            Severity::Warning => warnings += 1,
            _ => (),
        }
    }
    *build.count_cache.borrow_mut() = Some((key, (errors, warnings)));
    (errors, warnings)
}

/// `Severity::Error` diagnostics in the last build's output.
pub(super) fn error_count(build: &Builds, files: &Files) -> usize {
    counts(build, files).0
}

/// `Severity::Warning` diagnostics in the last build's output.
#[cfg(test)]
pub(super) fn warning_count(build: &Builds, files: &Files) -> usize {
    counts(build, files).1
}

/// The exit code in a settled build status; `None` while running or when a
/// signal ended the process.
pub(super) fn exit_code(status: &str) -> Option<i32> {
    if status == "PASSED" {
        return Some(0);
    }
    let rest = status.strip_prefix("FAILED (")?.strip_suffix(')')?;
    ["exit status: ", "exit code: "]
        .iter()
        .find_map(|marker| rest.strip_prefix(marker)?.trim().parse().ok())
}

impl ViewContext<'_> {
    /// `Severity::Error` diagnostics in the last build's output.
    pub(super) fn build_errors(&self) -> usize {
        error_count(self.build, self.files)
    }
    /// Error and warning counts from the last build's diagnostics.
    pub(super) fn build_counts(&self) -> (usize, usize) {
        counts(self.build, self.files)
    }
    /// Exit code of the last build, once settled.
    pub(super) fn build_exit(&self) -> Option<i32> {
        exit_code(&self.build.status)
    }
}

impl Editor {
    pub fn building(&self) -> bool {
        self.build.job.is_some() || !self.build.stopping.is_empty()
    }
    /// `Severity::Error` diagnostics in the last build's output.
    #[cfg(test)]
    pub(super) fn build_errors(&self) -> usize {
        error_count(&self.build, &self.files)
    }
    #[cfg(test)]
    pub(super) fn build_warnings(&self) -> usize {
        warning_count(&self.build, &self.files)
    }
    #[cfg(test)]
    pub(super) fn build_counts(&self) -> (usize, usize) {
        (self.build_errors(), self.build_warnings())
    }
    #[cfg(test)]
    pub(super) fn build_exit(&self) -> Option<i32> {
        exit_code(&self.build.status)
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
        self.load_project_with_limits(from, crate::files::AutoOpenLimits::default())
    }
    pub(super) fn load_project_with_limits(
        &mut self,
        from: &Path,
        limits: crate::files::AutoOpenLimits,
    ) -> io::Result<()> {
        self.build.project = None;
        let mut project = Project::load(from, &self.build.settings)?;
        self.save_all()?;
        let report = self.open_scanned(std::mem::take(&mut project.files), limits);
        let message = match report.skipped_summary() {
            Some(summary) => format!(
                "Loaded {} (opened {}, {summary})",
                project.name, report.opened
            ),
            None => format!("Loaded {}", project.name),
        };
        if report.skipped() > 0 {
            self.log_to_messages(&message);
        }
        self.session.message = message;
        if let Some(root) = project.path().parent().map(Path::to_path_buf) {
            self.record_project(&root);
        }
        self.build.project = Some(project);
        self.build.project_revision = self.build.project_revision.wrapping_add(1);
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
        self.session.message = format!("Reprinted {}", path.display());
        if let Some(project) = self.build.project.as_mut() {
            project.rewritten(text)
        }
        Ok(())
    }
    pub(super) fn save_all(&mut self) -> io::Result<()> {
        let ids = self.files.iter().map(|f| f.id).collect::<Vec<_>>();
        for id in ids {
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
        let approved = self
            .build
            .project
            .as_ref()
            .ok_or_else(|| io::Error::other("Load a project first"))?
            .approved();
        if !approved {
            self.set_query(Some(Query::ProjectApproval { name }));
            return Ok(());
        }
        let spec = self
            .build
            .project
            .as_ref()
            .ok_or_else(|| io::Error::other("Load a project first"))?
            .command(&name)?;
        self.start(spec)
    }
    /// Confirm the pending project command after the approval query.
    pub(super) fn approve_project(&mut self, name: &str) -> io::Result<()> {
        let approve = if let Some(project) = self.build.project.as_mut() {
            project.approve();
            true
        } else {
            false
        };
        if approve {
            self.project_command(name.to_owned())?;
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
            self.session.message = "Stopped the previous command".into();
        }
        let (scratch, messages) = (self.scratch, self.messages);
        let out = clean_limited(&spec.out, 1024);
        let existing = self
            .files
            .iter()
            .find(|f| f.id != scratch && f.id != messages && f.readonly && f.label == out)
            .map(|f| f.id);
        let output = File::new(Document::scratch(), &out, true);
        let id = match existing {
            Some(id) => {
                self.files.replace(id, output);
                id
            }
            None => self.files.push(output),
        };
        let again = self
            .bindings
            .key_for(self.file_key_map(), BuildInBuildPanel)
            .map(|(key, mods)| crate::chrome::keycap(&key, mods))
            .unwrap_or_default();
        self.build.job = Some(job);
        self.build.root = spec.root.clone();
        self.build.status = "RUNNING".into();
        self.build.again = again;
        self.build.visible = spec.footer;
        self.build.output = Some(id);
        self.session.jump_list = Some(id);
        self.build.scanned = 0;
        self.build.generation = self.build.generation.wrapping_add(1);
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
        let Some(id) = self.build.output else {
            self.build.status = "FAILED (missing build output)".into();
            self.build.job = None;
            return true;
        };
        let Some(output) = self.files.get_mut(id) else {
            self.build.output = None;
            self.build.status = "FAILED (missing build output)".into();
            self.build.job = None;
            return true;
        };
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
        let end = b
            .line_count()
            .saturating_sub(usize::from(self.build.job.is_some()));
        let mut diagnostics = vec![];
        for row in self.build.scanned..end {
            let range = b.line(row);
            let end_at = range.start + (range.end - range.start).min(4096);
            let bytes = b.slice(range.start..end_at);
            if let Some(mut d) = Diagnostic::parse(&String::from_utf8_lossy(&bytes)) {
                d.path = self.build.root.join(d.path);
                diagnostics.push((row, d))
            }
        }
        for (row, diagnostic) in diagnostics {
            let hit = navigation::Hit::diagnostic(row, diagnostic, &mut self.files, self.view.tab);
            self.files[id].list.push_hit(hit);
        }
        self.build.scanned = end;
        true
    }
    pub(super) fn build_command(&mut self, cmd: Command) -> io::Result<bool> {
        match cmd {
            LoadProject => self.load_project(&self.build.directory.clone())?,
            ProjectReprint => self.reprint_project()?,
            ProjectGoToRootDirectory => {
                if let Some(project) = &self.build.project {
                    self.build.directory = project.root.clone();
                    self.session.message = self.build.directory.display().to_string()
                }
            }
            ExecuteAnyCli => {
                self.build.shell_out = None;
                self.ask(ExecuteAnyCli)
            }
            ExecutePreviousCli => {
                if let Some(spec) = self.build.previous_shell.clone() {
                    self.start(spec)?
                }
            }
            ProjectCommandLister => self.ask(ProjectCommandLister),
            BuildInBuildPanel | BuildSearch => self.automatic_build(cmd == BuildInBuildPanel)?,
            CloseBuildPanel => self.build.visible = false,
            ChangeToBuildPanel => {
                if let Some(id) = self.build.output {
                    self.show(self.active, id);
                    self.build.visible = false
                }
            }
            ProjectCommandF1 => self.project_key("F1")?,
            ProjectCommandF2 => self.project_key("F2")?,
            ProjectCommandF3 => self.project_key("F3")?,
            ProjectCommandF4 => self.project_key("F4")?,
            ProjectCommandF5 => self.project_key("F5")?,
            ProjectCommandF6 => self.project_key("F6")?,
            ProjectCommandF7 => self.project_key("F7")?,
            ProjectCommandF8 => self.project_key("F8")?,
            ProjectCommandF9 => self.project_key("F9")?,
            ProjectCommandF10 => self.project_key("F10")?,
            ProjectCommandF11 => self.project_key("F11")?,
            ProjectCommandF12 => self.project_key("F12")?,
            ProjectCommandF13 => self.project_key("F13")?,
            ProjectCommandF14 => self.project_key("F14")?,
            ProjectCommandF15 => self.project_key("F15")?,
            ProjectCommandF16 => self.project_key("F16")?,
            _ => return Ok(false),
        }
        Ok(true)
    }
}

#[cfg(test)]
mod lifecycle {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_for_build(e: &mut Editor) {
        let start = Instant::now();
        while e.building() {
            e.poll_build();
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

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
        assert_eq!(e.build_errors(), 0);
        wait_for_build(&mut e);
        assert_eq!(e.build_errors(), 2);
        e.start(Build::shell(
            dir.path(),
            "printf 'a.c:1:1: error: one\\n'",
            "*out*",
        ))
        .unwrap();
        assert_eq!(e.build_errors(), 0, "a new build resets the count");
        wait_for_build(&mut e);
        assert_eq!(e.build_errors(), 1, "the count does not accumulate");
        e.start(Build::shell(dir.path(), "printf clean", "*out*"))
            .unwrap();
        wait_for_build(&mut e);
        assert_eq!(e.build_errors(), 0);
    }

    #[test]
    fn build_counts_warnings_and_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        let script =
            "printf 'a.c:1:1: error: one\\nb.c:2:3: warning: w\\nc.c:3:4: error: two\\n'; exit 1";
        e.start(Build::shell(dir.path(), script, "*out*")).unwrap();
        assert_eq!(e.build_counts(), (0, 0));
        assert_eq!(e.build_exit(), None, "running builds have no exit code yet");
        wait_for_build(&mut e);
        assert_eq!(e.build_counts(), (2, 1));
        assert_eq!(e.build_exit(), Some(1));
        e.start(Build::shell(dir.path(), "printf clean", "*out*"))
            .unwrap();
        wait_for_build(&mut e);
        assert_eq!(e.build_counts(), (0, 0), "a new build resets both counts");
        assert_eq!(e.build_exit(), Some(0));
    }

    #[test]
    fn build_counts_cache_follows_hit_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        e.start(Build::shell(
            dir.path(),
            "printf 'a.c:1:1: error: one\\n'",
            "*out*",
        ))
        .unwrap();
        wait_for_build(&mut e);
        assert_eq!(e.build_counts(), (1, 0));
        let id = e.build.output.unwrap();
        let d = fiveed_project::Diagnostic::parse("b.c:2:3: warning: w").unwrap();
        let hit = navigation::Hit::diagnostic(1, d, &mut e.files, 4);
        e.files[id].list.push_hit(hit);
        assert_eq!(e.build_counts(), (1, 1));
        assert_eq!(e.build_warnings(), 1);
    }

    #[test]
    fn exit_code_parses_settled_statuses() {
        assert_eq!(exit_code("PASSED"), Some(0));
        assert_eq!(exit_code("FAILED (exit status: 2)"), Some(2));
        assert_eq!(exit_code("FAILED (exit code: 3)"), Some(3));
        assert_eq!(exit_code("RUNNING"), None);
        assert_eq!(exit_code("FAILED (signal: 9 (SIGKILL))"), None);
    }

    #[test]
    fn build_again_key_follows_the_binding() {
        let cfg = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
        let (bindings, errors) = Bindings::load(&cfg);
        assert!(errors.is_empty());
        let dir = tempfile::tempdir().unwrap();
        let mut e = Editor::new(&Config::default(), bindings, Config::default(), "");
        e.start(Build::shell(dir.path(), "printf ok", "*out*"))
            .unwrap();
        assert_eq!(e.build.again, "ALT M");
        wait_for_build(&mut e);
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
        assert_eq!(e.session.message, "Stopped the previous command");
        wait_for_build(&mut e);
        assert!(marker.exists(), "the first command never saw SIGTERM");
        assert_eq!(e.build.status, "PASSED");
        let out = &e.files[e.build.output.unwrap()];
        assert_eq!(out.doc.buffer.bytes().as_ref(), b"second");
    }

    fn load_editor() -> Editor {
        Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        )
    }

    fn project_with(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("project.5ed"),
            "version(2);\nproject_name = \"p\";\npatterns = { \"*.txt\" };\n\
             load_paths = { .linux = { { .path = \".\", .relative = true } } };\n",
        )
        .unwrap();
        for (name, data) in files {
            std::fs::write(dir.path().join(name), data).unwrap();
        }
        dir
    }

    fn opened_labels(e: &Editor) -> Vec<String> {
        e.files
            .iter()
            .filter(|f| f.doc.path().is_some())
            .map(|f| f.label.clone())
            .collect()
    }

    #[test]
    fn load_project_opens_normal_files_and_reports_cleanly() {
        let dir = project_with(&[("a.txt", b"a"), ("b.txt", b"b")]);
        let mut e = load_editor();
        e.load_project(dir.path()).unwrap();
        assert_eq!(e.session.message, "Loaded p");
        assert_eq!(opened_labels(&e), ["a.txt", "b.txt"]);
        assert!(e.build.project.is_some());
    }

    #[test]
    fn load_project_bounds_auto_open_count_and_byte_budget() {
        let dir = project_with(&[
            ("a.txt", b"a"),
            ("b.txt", b"b"),
            ("c.txt", b"c"),
            ("d.txt", b"d"),
            ("e.txt", b"e"),
        ]);
        let mut e = load_editor();
        e.load_project_with_limits(
            dir.path(),
            crate::files::AutoOpenLimits {
                files: 2,
                bytes: 1 << 20,
                file_bytes: 1 << 20,
            },
        )
        .unwrap();
        assert_eq!(opened_labels(&e), ["a.txt", "b.txt"]);
        assert!(
            e.session.message.contains("opened 2") && e.session.message.contains("skipped 3"),
            "{}",
            e.session.message
        );
        assert_eq!(e.build.project.as_ref().map(|p| p.name.as_str()), Some("p"));
        let log = e.files[e.messages].doc.buffer.bytes();
        assert!(String::from_utf8_lossy(&log).contains("skipped 3"));

        // Aggregate bytes stop opening even when the count budget is larger.
        let dir = project_with(&[
            ("a.txt", &[b'x'; 64]),
            ("b.txt", &[b'y'; 64]),
            ("c.txt", &[b'z'; 64]),
            ("d.txt", &[b'w'; 64]),
        ]);
        let mut e = load_editor();
        e.load_project_with_limits(
            dir.path(),
            crate::files::AutoOpenLimits {
                files: 10,
                bytes: 100,
                file_bytes: 1000,
            },
        )
        .unwrap();
        assert_eq!(opened_labels(&e), ["a.txt"]);
        assert!(
            e.session.message.contains("3 over the size limit"),
            "{}",
            e.session.message
        );
    }

    #[test]
    fn load_project_skips_oversized_files_and_does_not_double_count_open_buffers() {
        let dir = project_with(&[("a.txt", b"a")]);
        let big = dir.path().join("b.txt");
        std::fs::File::create(&big)
            .unwrap()
            .set_len((16 << 20) + 1)
            .unwrap();
        let mut e = load_editor();
        e.load_project(dir.path()).unwrap();
        assert_eq!(opened_labels(&e), ["a.txt"]);
        assert!(
            e.session.message.contains("skipped 1: 1 too large"),
            "{}",
            e.session.message
        );

        // An already-open project file neither counts against the cap nor is
        // re-read when the rest of the project fits.
        let dir = project_with(&[("a.txt", b"a"), ("b.txt", b"b")]);
        let mut e = load_editor();
        e.open(&dir.path().join("a.txt"), None).unwrap();
        e.load_project_with_limits(
            dir.path(),
            crate::files::AutoOpenLimits {
                files: 1,
                bytes: 1 << 20,
                file_bytes: 1 << 20,
            },
        )
        .unwrap();
        assert_eq!(opened_labels(&e), ["a.txt", "b.txt"]);
        assert_eq!(e.session.message, "Loaded p");
    }

    #[test]
    fn project_command_without_a_project_reports_an_error() {
        let mut e = load_editor();
        let err = e.project_command("build".into()).unwrap_err();
        assert!(err.to_string().contains("Load a project first"));
    }

    #[test]
    fn build_counts_ignore_a_missing_output_buffer() {
        let mut e = load_editor();
        e.build.output = Some(FileId(999));
        assert_eq!(e.build_counts(), (0, 0));
    }
}

use super::*;
use fiveed_project::{Build, Diagnostic, Job, Project};
use std::path::PathBuf;

pub(super) struct Builds {
    pub project: Option<Project>,
    pub settings: Config,
    pub root: PathBuf,
    pub pending: Option<String>,
    pub output: Option<usize>,
    pub visible: bool,
    pub status: String,
    pub diagnostics: Vec<Diagnostic>,
    pub directory: PathBuf,
    pub shell_out: Option<String>,
    pub previous_shell: Option<Build>,
    follow: bool,
    job: Option<Job>,
    jump: Option<usize>,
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
            diagnostics: vec![],
            directory: std::env::current_dir().unwrap_or_default(),
            shell_out: None,
            previous_shell: None,
            follow: false,
            job: None,
            jump: None,
            scanned: 0,
        }
    }
}
impl Editor {
    pub fn building(&self) -> bool {
        self.build.job.is_some()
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
    pub(super) fn save_all(&mut self) -> io::Result<()> {
        for f in &mut self.files {
            if !f.readonly && f.doc.buffer.is_dirty() && f.doc.path().is_some() {
                f.doc.save()?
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
        self.build.visible = spec.footer;
        self.build.output = Some(id);
        self.build.jump = None;
        self.build.scanned = 0;
        self.build.diagnostics.clear();
        if !spec.footer {
            self.show(self.active, id)
        }
        self.build.follow = spec.follow;
        Ok(())
    }
    pub fn poll_build(&mut self) -> bool {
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
            self.build.status = "Stopped at build log limit".into();
            self.build.job = None;
            return true;
        }
        b.append_output(&text);
        if self.build.follow {
            for view in &mut output.views {
                view.cursor = b.len()
            }
        }
        let end = b.line_count() - usize::from(self.build.job.is_some());
        for row in self.build.scanned..end {
            let bytes = b.slice(b.line(row));
            if let Some(mut d) = Diagnostic::parse(&String::from_utf8_lossy(&bytes)) {
                d.path = self.build.root.join(d.path);
                self.build.diagnostics.push(d)
            }
        }
        self.build.scanned = end;
        true
    }
    pub(super) fn diagnostic_jump(&mut self, cmd: Command) -> io::Result<()> {
        let previous = matches!(cmd, GotoPrevJump | GotoPrevJumpNoSkips);
        let first = matches!(cmd, GotoFirstJump | GotoFirstJumpSamePanelSticky);
        let include_notes = matches!(cmd, GotoNextJumpNoSkips | GotoPrevJumpNoSkips);
        let valid = |i: &usize| include_notes || !self.build.diagnostics[*i].sub;
        let n = self.build.diagnostics.len();
        let next = if previous {
            (0..self.build.jump.unwrap_or(n)).rev().find(valid)
        } else {
            let start = if first {
                0
            } else {
                self.build.jump.map_or(0, |i| i + 1)
            };
            (start..n).find(valid)
        };
        let idx = next.ok_or_else(|| io::Error::other("No more diagnostics"))?;
        let d = &self.build.diagnostics[idx];
        let (path, row, col) = (d.path.clone(), d.line - 1, d.column - 1);
        let old = (
            self.panes[self.active].file,
            self.file().views[self.active].cursor,
        );
        if !path.is_file() {
            return Err(io::Error::other("Diagnostic file not found"));
        }
        self.open(&path, Some(self.active))?;
        self.jumps.push(old);
        let file = &mut self.files[self.panes[self.active].file];
        let b = &file.doc.buffer;
        file.views[self.active].cursor = position(b, row.min(b.line_count() - 1), col, self.tab);
        self.build.jump = Some(idx);
        Ok(())
    }
}

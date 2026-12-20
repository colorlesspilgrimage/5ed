//! The Juice 1 start surface: hero, recent projects, primary actions and the
//! recent commits table, plus the small `recent-projects.txt` state file.
use super::*;
use crate::chrome;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// File name of the recent-projects state inside the user directory.
pub(super) const RECENTS_FILE: &str = "recent-projects.txt";
/// How many recent projects are kept.
pub(super) const RECENTS_CAP: usize = 12;
/// How many recent projects contribute commits to the table.
const COMMIT_REPOS: usize = 4;
/// Commits read from each recent repository.
const COMMITS_PER_REPO: &str = "3";
/// Git log format: short hash, decorations, summary, unix author time.
const GIT_LOG_FORMAT: &str = "%h%x09%D%x09%s%x09%at";
/// Bound the start screen's git output; an untrusted repository can carry
/// arbitrarily long commit subjects.
const GIT_LOG_LIMIT: usize = 1 << 20;
/// Time a repository's `git log` may take before it is stopped.
const GIT_LOG_TIMEOUT: Duration = Duration::from_secs(3);
/// Bounds for the recent-projects state file (user-writable, parsed on start).
const RECENTS_MAX_BYTES: usize = 1 << 20;
const RECENTS_MAX_LINES: usize = 512;
const RECENTS_MAX_PATH: usize = 4096;

/// One remembered project root and the unix second it was last opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Recent {
    pub path: PathBuf,
    pub opened: u64,
}

/// One commit row in the start screen's table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Commit {
    pub hash: String,
    pub branch: String,
    pub summary: String,
    pub repo: String,
    pub age: String,
    pub time: u64,
}

/// Start-screen state kept on the editor.
#[derive(Default)]
pub(super) struct Start {
    pub recents: Vec<Recent>,
    pub selected: usize,
    pub commits: Vec<Commit>,
    pub loaded: bool,
    pub(super) version: u64,
    commits_version: Option<u64>,
    commits_rx: Option<mpsc::Receiver<Vec<Commit>>>,
    commits_pending_version: Option<u64>,
    /// Precomputed action-row chords, filled once per start-screen session.
    action_chords: Option<[String; START_ACTIONS.len()]>,
}

/// The start screen's action rows.
const START_ACTIONS: [(&str, Command); 5] = [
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
    pub(super) fn step(&mut self, delta: i32) {
        let len = self.recents.len() as i64;
        if len == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as i64 + delta as i64).rem_euclid(len) as usize;
    }
}

pub(super) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// A compact relative age: `just now`, `2m ago`, `1h ago`, `yesterday`, `3d ago`.
pub(super) fn relative_age(now: u64, then: u64) -> String {
    let secs = now.saturating_sub(then);
    match secs {
        0..60 => "just now".into(),
        60..3_600 => format!("{}m ago", secs / 60),
        3_600..86_400 => format!("{}h ago", secs / 3_600),
        86_400..172_800 => "yesterday".into(),
        _ => format!("{}d ago", secs / 86_400),
    }
}

/// Parse `path<TAB>unix_secs` lines, tolerating corrupt lines. Most recent
/// first, deduplicated by path and capped.
pub(super) fn parse_recents(text: &str) -> Vec<Recent> {
    let mut list: Vec<Recent> = vec![];
    for line in text.lines().take(RECENTS_MAX_LINES) {
        let Some((path, secs)) = line.rsplit_once('\t') else {
            continue;
        };
        let path = path.trim();
        let Ok(opened) = secs.trim().parse::<u64>() else {
            continue;
        };
        if path.is_empty() || path.len() > RECENTS_MAX_PATH {
            continue;
        }
        let path = PathBuf::from(path);
        match list.iter_mut().find(|r| r.path == path) {
            Some(existing) => existing.opened = existing.opened.max(opened),
            None => list.push(Recent { path, opened }),
        }
    }
    list.sort_by(|a, b| b.opened.cmp(&a.opened));
    list.truncate(RECENTS_CAP);
    list
}

pub(super) fn format_recents(recents: &[Recent]) -> String {
    let mut out = String::new();
    for r in recents.iter().take(RECENTS_CAP) {
        let path = r.path.to_string_lossy();
        if path.is_empty() || path.chars().any(|c| matches!(c, '\t' | '\n' | '\r')) {
            continue;
        }
        out.push_str(&path);
        out.push('\t');
        out.push_str(&r.opened.to_string());
        out.push('\n');
    }
    out
}

pub(super) fn recents_path(user_directory: Option<&Path>) -> Option<PathBuf> {
    user_directory.map(|dir| dir.join(RECENTS_FILE))
}

pub(super) fn load_recents(user_directory: Option<&Path>) -> Vec<Recent> {
    let Some(path) = recents_path(user_directory) else {
        return vec![];
    };
    let Ok(file) = crate::themes::open_regular(
        &path,
        "Expected the recent-projects file to be a regular file",
        false,
    ) else {
        return vec![];
    };
    let mut bytes = Vec::new();
    let mut limited = file.take((RECENTS_MAX_BYTES + 1) as u64);
    match limited.read_to_end(&mut bytes) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return vec![],
        Err(_) => return vec![],
    }
    bytes.truncate(RECENTS_MAX_BYTES);
    parse_recents(&String::from_utf8_lossy(&bytes))
}

pub(super) fn save_recents(user_directory: Option<&Path>, recents: &[Recent]) {
    let Some(path) = recents_path(user_directory) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut file) = crate::themes::open_regular(
        &path,
        "Expected the recent-projects file to be a regular file",
        true,
    ) else {
        return;
    };
    let _ = file.set_len(0);
    let _ = file.write_all(format_recents(recents).as_bytes());
}

/// The branch (or ref) label from git's `%D` decorations.
pub(super) fn branch_from_decorations(decorations: &str) -> String {
    let parts: Vec<&str> = decorations
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    for part in &parts {
        if let Some(name) = part.strip_prefix("HEAD -> ") {
            return name.to_string();
        }
    }
    let mut head = false;
    for part in &parts {
        if *part == "HEAD" {
            head = true;
            continue;
        }
        if part.starts_with("tag: ") {
            continue;
        }
        return (*part).to_string();
    }
    if head { "HEAD".into() } else { "—".into() }
}

/// Parse `git log --format=<GIT_LOG_FORMAT>` output into table rows.
pub(super) fn parse_log(output: &str, repo: &str, now: u64) -> Vec<Commit> {
    let mut commits = vec![];
    for line in output.lines() {
        let Some((rest, at)) = line.rsplit_once('\t') else {
            continue;
        };
        let Ok(time) = at.trim().parse::<u64>() else {
            continue;
        };
        let mut fields = rest.splitn(3, '\t');
        let (Some(hash), Some(decorations), Some(summary)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if hash.trim().is_empty() {
            continue;
        }
        commits.push(Commit {
            hash: clean_limited(hash.trim(), 64),
            branch: clean_limited(&branch_from_decorations(decorations), 256),
            summary: clean_limited(summary.trim_end(), 2048),
            repo: clean_limited(repo, 1024),
            age: relative_age(now, time),
            time,
        });
    }
    commits
}

/// Run `git log` in up to four of the most recent projects. Failures (not a
/// repository, no git, missing path) just contribute no rows.
pub(super) fn collect_commits(recents: &[Recent], now: u64) -> Vec<Commit> {
    let mut commits = vec![];
    for recent in recents.iter().take(COMMIT_REPOS) {
        let Some(bytes) = bounded_log(&recent.path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut rows = parse_log(&text, &path_name(&recent.path), now);
        // Only ref tips carry `%D` decorations; repeat the repository's current
        // branch on its older commits so the Branch column is not mostly empty.
        if let Some(branch) = rows
            .iter()
            .find(|c| !c.branch.is_empty() && c.branch != "—" && c.branch != "HEAD")
            .map(|c| c.branch.clone())
        {
            for row in &mut rows {
                if row.branch == "—" {
                    row.branch = branch.clone();
                }
            }
        }
        commits.extend(rows);
    }
    commits.sort_by(|a, b| b.time.cmp(&a.time));
    commits
}

/// Read the start screen's `git log` output, stopping at the limit instead of
/// buffering all of a hostile commit's subject.
fn bounded_log(path: &Path) -> Option<Vec<u8>> {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C")
        .arg(path)
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "color.ui=false",
            "log",
            "--no-show-signature",
            "-n",
            COMMITS_PER_REPO,
            &format!("--format={GIT_LOG_FORMAT}"),
        ])
        .env("GIT_PAGER", "cat")
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0");
    read_git_log(cmd, GIT_LOG_TIMEOUT)
}

/// Run a git log command with a byte cap and a timeout, killing the child on
/// overflow, read error or timeout instead of waiting forever.
pub(super) fn read_git_log(mut cmd: std::process::Command, timeout: Duration) -> Option<Vec<u8>> {
    use std::process::Stdio;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut limited = (&mut stdout).take((GIT_LOG_LIMIT + 1) as u64);
        let _ = limited.read_to_end(&mut out);
        let _ = tx.send(out);
    });
    let deadline = Instant::now() + timeout;
    let out = loop {
        match rx.recv_timeout(Duration::from_millis(10)) {
            Ok(out) => break out,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    // The reader ends when the killed child's pipe closes.
                    drop(reader);
                    return None;
                }
            }
        }
    };
    drop(reader);
    if out.len() > GIT_LOG_LIMIT {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    status.success().then_some(out)
}

impl Editor {
    /// Load the state file once. A missing or unreadable file means no recents.
    pub(super) fn ensure_recents(&mut self) {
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
    pub(super) fn record_project(&mut self, root: &Path) {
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
    pub(super) fn start_visible(&self) -> bool {
        self.chrome_style().is_framed()
            && self.build.project.is_none()
            && !self.files.iter().any(|f| f.doc.path().is_some())
    }

    /// Read the recents once and refresh the git log only when the recents
    /// changed. In the real editor the git calls run on a background thread and
    /// are polled non-blockingly from here; unit tests keep the synchronous
    /// path so their expectations stay deterministic.
    pub(super) fn prepare_start(&mut self) {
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
    pub(super) fn poll_start(&mut self) -> bool {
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
    pub(super) fn poll_start_commits(&mut self) -> bool {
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

fn path_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string());
    clean_limited(&name, 1024)
}

/// `Ctrl O`, `Alt G`, `Ctrl Shift K` for the action rows.
pub(super) fn chord_label(key: &str, mods: u8) -> String {
    use fiveed_config::{ALT, CONTROL, SHIFT, SUPER};
    let mut parts: Vec<String> = [
        (CONTROL, "Ctrl"),
        (ALT, "Alt"),
        (SUPER, "Cmd"),
        (SHIFT, "Shift"),
    ]
    .into_iter()
    .filter(|(bit, _)| mods & bit != 0)
    .map(|(_, name)| name.to_string())
    .collect();
    let name = match chrome::key_symbol(key) {
        Some(symbol) => symbol.to_string(),
        None => match key {
            "Return" => "Enter".into(),
            "Escape" => "Esc".into(),
            "PageUp" => "PgUp".into(),
            "PageDown" => "PgDn".into(),
            "Delete" => "Del".into(),
            "Backspace" => "Bksp".into(),
            other => clean_limited(other, 64).to_uppercase(),
        },
    };
    parts.push(clean_limited(&name, 128));
    clean_limited(&parts.join(" "), 160)
}

fn row_height(r: &Renderer) -> i32 {
    (r.height.max(r.ui_height()) + 14).max(30)
}

fn section_header(
    r: &mut Renderer,
    region: Rect,
    title: &str,
    meta: &str,
    palette: &Palette,
) -> i32 {
    let ui_h = r.ui_height();
    let code_h = r.height;
    r.text(region.x, region.y, title, palette.ink, true);
    let meta = chrome::fit_text(r, meta, (region.w / 2 - 8).max(0), false);
    let meta_w = r.measure(&meta, false);
    if meta_w > 0 && meta_w + 16 < region.w {
        let y = region.y + (ui_h.saturating_sub(code_h)) / 2;
        let color = palette.comment;
        let meta_x = region.x + region.w - meta_w;
        r.text(meta_x, y, &meta, color, false);
    }
    let line_y = region.y + ui_h + 6;
    r.rect(Rect::new(region.x, line_y, region.w, 1), palette.margin);
    line_y + 9
}

/// The theme name shown in the start status strip, sanitized and bounded.
fn theme_label(theme_name: &str) -> String {
    clean_limited(theme_name, 256)
}

fn draw_status(r: &mut Renderer, bar: Rect, theme_name: &str, palette: &Palette) {
    if bar.h <= 0 {
        return;
    }
    let theme_name = theme_label(theme_name);
    r.rect(bar, palette.bar);
    r.rect(Rect::new(bar.x, bar.y, bar.w, 1), palette.margin);
    let inner = Rect::new(bar.x, bar.y + 1, bar.w, (bar.h - 1).max(0));
    let (_, tag_h) = chrome::tag_size(r, "START", chrome::FILLED | chrome::PILL);
    let tag_y = inner.y + (inner.h - tag_h) / 2;
    let tag = chrome::mint_pill(r, bar.x + 12, tag_y, "START", palette.pop);
    let ui_h = r.ui_height();
    let msg_y = inner.y + (inner.h - ui_h) / 2;
    let color = palette.ink2;
    r.text(tag.x + tag.w + 10, msg_y, "no project open", color, true);
    let label = "THEME: ";
    let label_w = r.measure(label, true);
    let name_w = r.measure(&theme_name, false);
    let x = bar.x + bar.w - 12 - label_w - name_w;
    if x > tag.x + tag.w + 60 {
        r.text(x, msg_y, label, palette.comment, true);
        let code_y = inner.y + (inner.h - r.height) / 2;
        r.text(x + label_w, code_y, &theme_name, palette.ink2, false);
    }
}

fn draw_chord(r: &mut Renderer, row: Rect, right: i32, tokens: &[&str], palette: &Palette) {
    let gap = 4;
    let total: i32 = tokens
        .iter()
        .map(|token| chrome::tag_size(r, token, chrome::THIN).0)
        .sum::<i32>()
        + gap * tokens.len().saturating_sub(1) as i32;
    let mut x = right - total;
    for token in tokens {
        let rect =
            chrome::pill_keycap_box(r, row, x, token, palette.hover, palette.card, palette.ink2);
        x = rect.x + rect.w + gap;
    }
}

fn draw_projects(r: &mut Renderer, ctx: &ViewContext, region: Rect, palette: &Palette) {
    let body_y = section_header(
        r,
        region,
        "Recent Projects",
        "j/k select · Enter open",
        palette,
    );
    let ui_h = r.ui_height();
    let code_h = r.height;
    let row_h = row_height(r);
    let rows_fit = ((region.y + region.h - body_y) / row_h).max(0) as usize;
    let recents = &ctx.start.recents;
    if recents.is_empty() {
        let text = chrome::fit_text(
            r,
            "No recent projects yet — open a file with Ctrl+O",
            region.w,
            true,
        );
        r.text(region.x + 2, body_y + 10, &text, palette.ink2, true);
        return;
    }
    if rows_fit == 0 {
        return;
    }
    let selected = ctx.start.selected.min(recents.len() - 1);
    let offset = selected.saturating_sub(rows_fit - 1);
    let home = crate::deck::home();
    let now = unix_now();
    for (index, recent) in recents.iter().enumerate().skip(offset).take(rows_fit) {
        let row_y = body_y + (index - offset) as i32 * row_h;
        let row = Rect::new(region.x, row_y, region.w, (row_h - 2).max(12));
        let active = index == selected;
        if active {
            chrome::round_rect(r, row, 10, chrome::alpha(palette.pop, 0.10));
            let bar_h = (row.h - 8).max(4);
            let bar = Rect::new(row.x, row.y + (row.h - bar_h) / 2, 3, bar_h);
            chrome::round_rect(r, bar, 1, palette.pop);
        }
        let dot_y = row.y + (row.h - 6) / 2;
        chrome::round_rect(r, Rect::new(row.x + 13, dot_y, 6, 6), 3, palette.pop);
        let name_x = row.x + 27;
        let name_w = (region.w / 4).clamp(70, 140).min((region.w / 2).max(40));
        let name = chrome::fit_text(r, &path_name(&recent.path), name_w, true);
        let y_ui = row.y + (row.h - ui_h) / 2;
        r.text(name_x, y_ui, &name, palette.ink, true);
        let age = relative_age(now, recent.opened);
        let age_w = r.measure(&age, false);
        let age_x = row.x + row.w - 12 - age_w;
        let path_x = name_x + name_w + 10;
        let path_w = age_x - 10 - path_x;
        let y_code = row.y + (row.h - code_h) / 2;
        if path_w > 8 {
            let shown = clean_limited(
                &crate::deck::tilde(&recent.path.to_string_lossy(), home),
                2048,
            );
            let shown = chrome::fit_text(r, &shown, path_w, false);
            r.text(path_x, y_code, &shown, palette.comment, false);
        }
        r.text(age_x, y_code, &age, palette.comment, false);
    }
}

fn draw_actions(r: &mut Renderer, ctx: &ViewContext, region: Rect, palette: &Palette) {
    let body_y = section_header(r, region, "Actions", "no project open", palette);
    let ui_h = r.ui_height();
    let row_h = row_height(r);
    let bottom = region.y + region.h + 4;
    for (i, (label, cmd)) in START_ACTIONS.iter().enumerate() {
        let row_y = body_y + i as i32 * row_h;
        if row_y + row_h > bottom {
            break;
        }
        let row = Rect::new(region.x, row_y, region.w, (row_h - 2).max(12));
        let fallback;
        let chord: &str = match ctx.start.action_chords.as_ref() {
            Some(chords) => chords[i].as_str(),
            None => {
                fallback = ctx
                    .bindings
                    .key_for("keys_file", *cmd)
                    .map(|(key, mods)| chord_label(&key, mods))
                    .unwrap_or_default();
                &fallback
            }
        };
        let tokens: Vec<&str> = chord.split(' ').filter(|t| !t.is_empty()).collect();
        let chord_w = tokens
            .iter()
            .map(|token| chrome::tag_size(r, token, chrome::THIN).0)
            .sum::<i32>()
            + 4 * tokens.len().saturating_sub(1) as i32;
        let label_w = if tokens.is_empty() {
            region.w - 16
        } else {
            region.w - 16 - chord_w - 16
        };
        let text = chrome::fit_text(r, label, label_w.max(0), true);
        let y_ui = row.y + (row.h - ui_h) / 2;
        r.text(region.x + 8, y_ui, &text, palette.ink2, true);
        if !tokens.is_empty() && chord_w + 20 < region.w {
            draw_chord(r, row, region.x + region.w - 4, &tokens, palette);
        }
    }
}

fn draw_commits(r: &mut Renderer, ctx: &ViewContext, region: Rect, palette: &Palette) {
    let body_y = section_header(
        r,
        region,
        "Recent Commits",
        "across recent repositories",
        palette,
    );
    let ui_h = r.ui_height();
    let code_h = r.height;
    let row_h = row_height(r);
    let head_h = code_h + 12;
    let hash_w = (region.w * 9 / 100).clamp(48, 90).min(region.w / 5);
    let age_w = (region.w * 8 / 100).clamp(48, 84).min(region.w / 6);
    let repo_w = (region.w * 11 / 100).clamp(48, 120).min(region.w / 5);
    let branch_w = (region.w * 20 / 100).clamp(56, 220).min(region.w / 4);
    let summary_w = (region.w - hash_w - age_w - repo_w - branch_w).max(0);
    let x0 = region.x;
    let x1 = x0 + hash_w;
    let x2 = x1 + branch_w;
    let x3 = x2 + summary_w;
    let x5 = region.x + region.w;
    let th_y = body_y;
    let hy = th_y + (head_h - ui_h) / 2;
    let heads = [
        (x0 + 12, (hash_w - 12).max(0), "Commit"),
        (x1 + 10, (branch_w - 12).max(0), "Branch"),
        (x2 + 10, (summary_w - 12).max(0), "Summary"),
        (x3 + 10, (repo_w - 12).max(0), "Repo"),
    ];
    for (x, w, label) in heads {
        if w > 0 {
            let text = chrome::fit_text(r, label, w, true);
            r.text(x, hy, &text, palette.comment, true);
        }
    }
    let age_label = chrome::fit_text(r, "Age", (age_w - 10).max(0), true);
    let age_label_w = r.measure(&age_label, true);
    r.text(x5 - 10 - age_label_w, hy, &age_label, palette.comment, true);
    let rule = Rect::new(region.x, th_y + head_h - 1, region.w, 1);
    r.rect(rule, palette.margin);
    let rows_y = th_y + head_h;
    let commits = &ctx.start.commits;
    if commits.is_empty() {
        let text = chrome::fit_text(
            r,
            "No recent commits — open a project to see its history",
            region.w,
            true,
        );
        let color = palette.ink2;
        r.text(region.x + 12, rows_y + 7, &text, color, true);
        return;
    }
    let rows_fit = ((region.y + region.h - rows_y) / row_h).max(0) as usize;
    for (i, commit) in commits.iter().take(rows_fit).enumerate() {
        let row_y = rows_y + i as i32 * row_h;
        let y_code = row_y + (row_h - code_h) / 2;
        let y_ui = row_y + (row_h - ui_h) / 2;
        if hash_w > 12 {
            let hash = chrome::fit_text(r, &commit.hash, hash_w - 12, false);
            r.text(x0 + 12, y_code, &hash, palette.preproc, false);
        }
        if branch_w > 12 {
            let branch = chrome::fit_text(r, &commit.branch, branch_w - 12, false);
            r.text(x1 + 10, y_code, &branch, palette.accent, false);
        }
        if summary_w > 12 {
            let summary = chrome::fit_text(r, &commit.summary, summary_w - 12, true);
            r.text(x2 + 10, y_ui, &summary, palette.ink2, true);
        }
        if repo_w > 12 {
            let repo = chrome::fit_text(r, &commit.repo, repo_w - 12, false);
            r.text(x3 + 10, y_code, &repo, palette.comment, false);
        }
        let age = chrome::fit_text(r, &commit.age, (age_w - 10).max(0), false);
        let age_w_px = r.measure(&age, false);
        r.text(x5 - 10 - age_w_px, y_code, &age, palette.comment, false);
        if i + 1 < rows_fit && i + 1 < commits.len() {
            let rule = Rect::new(region.x, row_y + row_h - 1, region.w, 1);
            r.rect(rule, chrome::alpha(palette.ink, 0.06));
        }
    }
}

/// Draw the start surface over `area` (the work area between the title strip
/// and the footer/build panel) for one frame.
pub(super) fn draw(ctx: &ViewContext, r: &mut Renderer, area: Rect, palette: &Palette) {
    let saved = r.clip;
    let screen = area.intersect(saved);
    if screen.w <= 0 || screen.h <= 0 {
        return;
    }
    r.clip = screen;
    let status_h = 30.min(screen.h);
    draw_status(
        r,
        Rect::new(screen.x, screen.y + screen.h - status_h, screen.w, status_h),
        ctx.theme_name,
        palette,
    );
    let content = Rect::new(screen.x, screen.y, screen.w, (screen.h - status_h).max(0));
    let side = ((content.w - 1088) / 2).max(24);
    let inner_x = content.x + side;
    let inner_w = content.w - side * 2;
    if inner_w < 260 || content.h < 140 {
        r.clip = saved;
        return;
    }
    let ui_h = r.ui_height();
    let row_h = row_height(r);
    let header_h = ui_h + 15;
    let gap = if inner_w >= 760 { 48 } else { 24 };
    let top = content.y + 24;

    // Hero: filled 5ED tag, wordmark and the one-line promise.
    let tag = chrome::logo(r, inner_x, top, palette.pop);
    let hero_h = tag.h.max(ui_h);
    let word_x = tag.x + tag.w + 14;
    r.text(word_x, top + (hero_h - ui_h) / 2, "5ed", palette.ink, true);
    let sub_y = top + hero_h + 8;
    let subtitle = chrome::fit_text(
        r,
        "Keyboard-driven code editor with split panels, built-in git, and agent panes.",
        inner_w,
        true,
    );
    r.text(inner_x, sub_y, &subtitle, palette.ink2, true);
    let columns_y = sub_y + ui_h + 26;
    let bottom = content.y + content.h - 16;
    let avail = bottom - columns_y;
    let min_upper = header_h + 5 * row_h;
    let table_head_h = r.height + 12;
    let empty_h = ui_h + 14;
    let commit_count = ctx.start.commits.len();
    let can_show_commits = avail >= min_upper + 24 + header_h + table_head_h + row_h;
    let (upper_h, commits_region) = if can_show_commits {
        let max_rows = ((avail - min_upper - 24 - header_h - table_head_h) / row_h).max(1) as usize;
        let rows = commit_count.min(max_rows).min(6);
        let body_h = if commit_count == 0 {
            empty_h
        } else {
            rows as i32 * row_h
        };
        let commits_h = header_h + table_head_h + body_h;
        let upper = (avail - commits_h - 24).max(0);
        (
            upper,
            Some(Rect::new(
                inner_x,
                columns_y + upper + 24,
                inner_w,
                commits_h,
            )),
        )
    } else {
        (avail.max(0), None)
    };
    let left_w = ((inner_w - gap) as f32 * 1.35 / 2.35).round() as i32;
    let right_w = inner_w - gap - left_w;
    if left_w > 120 && right_w > 90 && upper_h > header_h {
        draw_projects(
            r,
            ctx,
            Rect::new(inner_x, columns_y, left_w, upper_h),
            palette,
        );
        draw_actions(
            r,
            ctx,
            Rect::new(inner_x + left_w + gap, columns_y, right_w, upper_h),
            palette,
        );
    }
    if let Some(region) = commits_region {
        draw_commits(r, ctx, region, palette);
    }
    r.clip = saved;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_editor() -> Editor {
        let cfg = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
        let (bindings, errors) = Bindings::load(&cfg);
        assert!(errors.is_empty());
        Editor::new(&Config::default(), bindings, Config::default(), "")
    }

    #[test]
    fn recents_fifo_and_symlink_are_refused_without_blocking() {
        use std::sync::mpsc as std_mpsc;
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user");
        std::fs::create_dir_all(&user).unwrap();
        let path = user.join(RECENTS_FILE);
        let mkfifo = |path: &Path| {
            std::process::Command::new("mkfifo")
                .arg(path)
                .status()
                .is_ok_and(|s| s.success())
        };
        if mkfifo(&path) {
            let (tx, rx) = std_mpsc::channel();
            let dir = user.clone();
            std::thread::spawn(move || {
                let _ = tx.send(load_recents(Some(&dir)).is_empty());
            });
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(2)),
                Ok(true),
                "a FIFO recents file must not block loading"
            );
            // Saving to a FIFO must not block either.
            let (tx, rx) = std_mpsc::channel();
            let dir = user.clone();
            std::thread::spawn(move || {
                save_recents(Some(&dir), &[]);
                let _ = tx.send(true);
            });
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(2)),
                Ok(true),
                "a FIFO recents file must not block saving"
            );
            std::fs::remove_file(&path).unwrap();
        }
        // Ordinary files round-trip, and symlinks are refused.
        std::fs::write(&path, "/a/one\t10\n").unwrap();
        assert_eq!(load_recents(Some(&user)).len(), 1);
        let real = dir.path().join("real.txt");
        std::fs::write(&real, "/a/two\t20\n").unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        assert!(load_recents(Some(&user)).is_empty());
    }

    #[test]
    fn chord_and_theme_labels_drop_controls_and_are_bounded() {
        let chord = chord_label("Bad\x1b[31m\n\u{9b}Key", fiveed_config::CONTROL);
        assert!(!chord.chars().any(char::is_control), "{chord:?}");
        let long = chord_label(&"k".repeat(5000), 0);
        assert!(long.len() <= 160, "{}", long.len());
        let theme = theme_label(&format!("theme\x1b[31m\u{9b}{}", "x".repeat(1000)));
        assert!(!theme.chars().any(char::is_control), "{theme:?}");
        assert!(theme.len() <= 259, "{}", theme.len());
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

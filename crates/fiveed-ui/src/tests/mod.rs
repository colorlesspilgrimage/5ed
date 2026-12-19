//! Shared test helpers. Anything that has to look at or arrange `Editor`
//! internals lives here, so the test bodies keep expressing behaviour through
//! input, commands and the observed results.
use super::*;
use fiveed_config::{ALT, CONTROL};
use fiveed_terminal::Terminal;
use std::borrow::Cow;

mod agents;
mod buffers;
mod command_spec;
mod editing;
mod files;
mod fuzz;
mod hints;
mod listers;
mod macros;
mod panes;
mod replace;
mod session;
mod start;
mod themes;

// --- Arrangement -----------------------------------------------------------

fn editor(bytes: &[u8]) -> Editor {
    let cfg = Config::parse(include_str!("../../../../ship_files/bindings.5ed")).unwrap();
    let (bindings, errors) = Bindings::load(&cfg);
    assert!(errors.is_empty());
    let mut e = Editor::new(&Config::default(), bindings, Config::default(), "");
    e.files[0].doc.buffer = Buffer::new(bytes.to_vec());
    e
}

/// Poll, then wait for the reader thread and apply what it found.
fn settle(e: &mut Editor) {
    e.poll();
    for _ in 0..5000 {
        if !e.reading() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        e.poll_index();
    }
    panic!("disk read did not finish");
}

fn check(e: &Editor, bytes: &[u8]) {
    assert_eq!(e.buffer().bytes().as_ref(), bytes);
    assert!(cursor(e) <= bytes.len());
}

fn answer(e: &mut Editor, text: &str) {
    e.input("", 0, Some(text));
    e.input("Return", 0, None);
}

/// Treat the active file as code without having to open a path with a code
/// extension.
fn mark_code(e: &mut Editor) {
    let id = e.panes[e.active].file;
    e.files[id].code = true;
}

fn set_active_pane(e: &mut Editor, pane: usize) {
    e.active = pane;
}

fn set_view(e: &mut Editor, cursor: usize, mark: Option<usize>) {
    let p = e.active;
    let id = e.panes[p].file;
    e.files[id].views[p] = View { cursor, mark };
}

fn set_file_bytes(e: &mut Editor, index: usize, bytes: &[u8]) {
    e.files[index].doc.buffer = Buffer::new(bytes.to_vec());
}

/// Add a writable scratch buffer after the built-in ones.
fn add_file(e: &mut Editor, label: &str, bytes: &[u8]) -> FileId {
    let mut file = File::new(Document::scratch(), label, false);
    file.doc.buffer = Buffer::new(bytes.to_vec());
    e.files.push(file)
}

fn add_code_file(e: &mut Editor, label: &str, bytes: &[u8]) -> FileId {
    let id = add_file(e, label, bytes);
    e.files[id].code = true;
    id
}

/// Add a read-only output buffer (search results, build logs).
fn add_output_file(e: &mut Editor, label: &str, bytes: &[u8]) -> FileId {
    let mut file = File::new(Document::scratch(), label, true);
    file.doc.buffer = Buffer::new(bytes.to_vec());
    e.files.push(file)
}

fn edit_file(
    e: &mut Editor,
    index: usize,
    pane: usize,
    range: std::ops::Range<usize>,
    text: &[u8],
) {
    e.files[index].change(pane, range, text);
}

fn set_clipboard(e: &mut Editor, text: impl AsRef<[u8]>) {
    e.clipboard.record(text.as_ref().to_vec(), false);
}

fn set_directory(e: &mut Editor, path: impl Into<std::path::PathBuf>) {
    e.build.directory = path.into();
}

fn set_build_settings(e: &mut Editor, settings: Config) {
    e.build.settings = settings;
}

fn set_extensions(e: &mut Editor, extensions: &str) {
    e.session.extensions = extensions.into();
}

fn set_jumps(e: &mut Editor, jumps: Vec<(FileId, usize)>) {
    e.session.jumps = jumps;
}

fn set_jump_list(e: &mut Editor, file: FileId) {
    e.session.jump_list = Some(file);
}

fn set_regular_indent(e: &mut Editor, indent: usize) {
    e.view.regular_indent = indent;
}

fn set_pane_cols(e: &mut Editor, pane: usize, cols: usize) {
    e.panes[pane].cols = cols;
}

fn set_pane_metrics(e: &mut Editor, pane: usize, metrics: (i32, i32)) {
    e.panes[pane].metrics = Some(metrics);
}

fn set_pane_rect(e: &mut Editor, pane: usize, rect: fiveed_render::Rect) {
    e.panes[pane].rect = Some(rect);
}

fn set_active_pane_rect(e: &mut Editor, rect: fiveed_render::Rect) {
    let pane = e.active;
    set_pane_rect(e, pane, rect);
}

fn arrange(e: &mut Editor, rect: fiveed_render::Rect) {
    e.layout.arrange(&mut e.panes, rect);
}

/// Tell the agent input code where the session was drawn: the active pane
/// starts at (100, 100) and each cell is `cell` pixels.
fn place_agent_grid(e: &mut Editor, cell: (i32, i32)) {
    let pane = e.active;
    e.agents.grid.push((pane, [100, 100, cell.0, cell.1]));
}

/// White-box: attach a parsed diagnostic to a build/search list, as the build
/// poller does.
fn add_diagnostic_hit(
    e: &mut Editor,
    list: FileId,
    row: usize,
    diagnostic: fiveed_project::Diagnostic,
) {
    let hit = navigation::Hit::diagnostic(row, diagnostic, &mut e.files, 4);
    e.files[list].list.hits.push(hit);
}

// --- Inspection ------------------------------------------------------------

fn cursor(e: &Editor) -> usize {
    e.file().views[e.active].cursor
}

fn selection(e: &Editor) -> Option<std::ops::Range<usize>> {
    e.file().views[e.active].selection()
}

fn mark(e: &Editor) -> Option<usize> {
    e.file().views[e.active].mark
}

fn active_label(e: &Editor) -> &str {
    &e.file().label
}

fn active_path(e: &Editor) -> Option<&Path> {
    e.file().doc.path()
}

fn active_code(e: &Editor) -> bool {
    e.file().code
}

fn active_font_size(e: &Editor) -> Option<u32> {
    e.file().font_size
}

fn active_indent_cols(e: &Editor) -> Option<Vec<usize>> {
    e.file().indents.as_ref().map(|(_, cols)| cols.clone())
}

fn active_pane(e: &Editor) -> usize {
    e.active
}

fn pane_count(e: &Editor) -> usize {
    e.panes.len()
}

fn pane_file(e: &Editor, pane: usize) -> FileId {
    e.panes[pane].file
}

fn pane_files(e: &Editor) -> Vec<FileId> {
    e.panes.iter().map(|p| p.file).collect()
}

fn pane_top(e: &Editor, pane: usize) -> usize {
    e.panes[pane].top
}

fn pane_hide_bar(e: &Editor, pane: usize) -> bool {
    e.panes[pane].hide_bar
}

fn pane_rect(e: &Editor, pane: usize) -> Option<fiveed_render::Rect> {
    e.panes[pane].rect
}

fn pane_scrollbar_visible(e: &Editor, pane: usize, lines: usize) -> bool {
    e.panes[pane].scrollbar(lines).is_some()
}

fn file_count(e: &Editor) -> usize {
    e.files.len()
}

fn file_id(e: &Editor, index: usize) -> FileId {
    e.files[index].id
}

fn extra_file_ids(e: &Editor) -> Vec<FileId> {
    e.files.iter().skip(2).map(|f| f.id).collect()
}

fn nth_extra_file_id(e: &Editor, n: usize) -> Option<FileId> {
    e.files.iter().skip(2).nth(n).map(|f| f.id)
}

fn file_label(e: &Editor, index: usize) -> &str {
    &e.files[index].label
}

fn file_label_of(e: &Editor, id: FileId) -> &str {
    &e.files[id].label
}

fn file_path(e: &Editor, index: usize) -> Option<&Path> {
    e.files[index].doc.path()
}

fn file_path_of(e: &Editor, id: FileId) -> Option<&Path> {
    e.files[id].doc.path()
}

fn file_bytes(e: &Editor, index: usize) -> Cow<'_, [u8]> {
    e.files[index].doc.buffer.bytes()
}

fn file_bytes_of(e: &Editor, id: FileId) -> Cow<'_, [u8]> {
    e.files[id].doc.buffer.bytes()
}

/// White-box: the live buffer of a file, for tests that compute an oracle.
fn file_buffer_of(e: &Editor, id: FileId) -> &Buffer {
    &e.files[id].doc.buffer
}

fn file_dirty_of(e: &Editor, id: FileId) -> bool {
    e.files[id].doc.buffer.is_dirty()
}

fn file_find(e: &Editor, index: usize, needle: &[u8]) -> bool {
    e.files[index].doc.buffer.find(needle, 0, false).is_some()
}

fn file_font_size(e: &Editor, index: usize) -> Option<u32> {
    e.files[index].font_size
}

fn file_hits_len_of(e: &Editor, id: FileId) -> usize {
    e.files[id].list.hits.len()
}

fn file_buffer_len_of(e: &Editor, id: FileId) -> usize {
    e.files[id].doc.buffer.len()
}

fn file_revision_of(e: &Editor, id: FileId) -> u64 {
    e.files[id].doc.buffer.revision()
}

fn file_indexed_of(e: &Editor, id: FileId) -> Option<u64> {
    e.files[id].indexed
}

fn file_pending_of(e: &Editor, id: FileId) -> Option<usize> {
    e.files[id].pending
}

/// White-box: the first symbol the syntax index found for a buffer.
fn first_symbol_of(e: &Editor, id: FileId) -> &[u8] {
    &e.files[id].syntax.symbols[0].name
}

fn file_id_by_path(e: &Editor, path: &Path) -> Option<FileId> {
    e.files
        .iter()
        .find(|f| f.doc.path() == Some(path))
        .map(|f| f.id)
}

fn file_bytes_by_path<'a>(e: &'a Editor, path: &Path) -> Option<Cow<'a, [u8]>> {
    e.files
        .iter()
        .find(|f| f.doc.path() == Some(path))
        .map(|f| f.doc.buffer.bytes())
}

fn any_file_path(e: &Editor, path: &Path) -> bool {
    e.files.iter().any(|f| f.doc.path() == Some(path))
}

fn clean_file_bytes_at_path<'a>(e: &'a Editor, path: &Path) -> Option<Cow<'a, [u8]>> {
    e.files
        .iter()
        .find(|f| f.doc.path() == Some(path) && !f.doc.buffer.is_dirty())
        .map(|f| f.doc.buffer.bytes())
}

/// White-box: every disk-backed clean buffer still matches what was read.
fn clean_disk_backed_files(e: &Editor) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    e.files
        .iter()
        .filter_map(|f| {
            let path = f.doc.path()?;
            (!f.doc.buffer.is_dirty() && path.exists())
                .then(|| (path.to_owned(), f.doc.buffer.bytes().to_vec()))
        })
        .collect()
}

fn all_extra_files_indexed(e: &Editor) -> bool {
    e.files
        .iter()
        .skip(2)
        .all(|f| f.indexed == Some(f.doc.buffer.revision()))
}

fn view_cursor_of(e: &Editor, id: FileId, pane: usize) -> usize {
    e.files[id].views[pane].cursor
}

fn scratch_id(e: &Editor) -> FileId {
    e.scratch
}

fn messages_buffer(e: &Editor) -> &Buffer {
    &e.files[e.messages].doc.buffer
}

/// White-box: indentation the worker computed for a large file.
fn indent_cols_of(e: &Editor, id: FileId) -> Option<Vec<usize>> {
    e.files[id].indents.as_ref().map(|(_, cols)| cols.clone())
}

fn indent_revision_of(e: &Editor, id: FileId) -> Option<u64> {
    e.files[id].indents.as_ref().map(|(rev, _)| *rev)
}

fn indents_stale_of(e: &Editor, id: FileId) -> bool {
    let want = (e.view.regular_indent.max(1), e.view.tab);
    e.files[id].indents_stale(want)
}

fn indents_width_of(e: &Editor, id: FileId) -> usize {
    e.files[id].indents_for.0
}

fn regular_indent(e: &Editor) -> usize {
    e.view.regular_indent
}

fn tab_width(e: &Editor) -> usize {
    e.view.tab
}

fn directory(e: &Editor) -> &Path {
    &e.build.directory
}

fn message(e: &Editor) -> &str {
    &e.session.message
}

fn jump_list(e: &Editor) -> Option<FileId> {
    e.session.jump_list
}

fn jumps(e: &Editor) -> &[(FileId, usize)] {
    &e.session.jumps
}

fn clipboard_bytes(e: &Editor) -> Vec<u8> {
    e.clipboard.top().to_vec()
}

fn theme_count(e: &Editor) -> usize {
    e.themes.entries.len()
}

fn theme_current(e: &Editor) -> &str {
    &e.themes.current
}

fn theme_number(e: &Editor, key: &str) -> Option<u32> {
    e.theme.number(key)
}

fn query_open(e: &Editor) -> bool {
    e.query.is_some()
}

fn query_field(e: &Editor) -> &str {
    e.query.as_ref().expect("query open").text()
}

fn query_selected(e: &Editor) -> usize {
    e.query.as_ref().expect("query open").selected()
}

fn lister_folded(e: &Editor) -> bool {
    e.lister_folded
}

fn query_text(e: &Editor) -> (String, String) {
    e.query_text(e.query.as_ref().expect("query open"))
}

pub(crate) struct RowInfo {
    pub text: String,
    pub status: String,
    pub key: String,
}

pub(crate) struct MenuInfo {
    pub title: String,
    pub total: Option<usize>,
    pub rows: Vec<RowInfo>,
}

fn query_menu(e: &Editor) -> Option<MenuInfo> {
    let q = e.query.as_ref()?;
    let menu = e.menu(q)?;
    Some(MenuInfo {
        title: menu.title.to_owned(),
        total: menu.total,
        rows: menu
            .rows
            .into_iter()
            .map(|r| RowInfo {
                text: r.text,
                status: r.status,
                key: r.key,
            })
            .collect(),
    })
}

/// White-box: the confirmation variant currently awaiting a Y/N answer.
fn pending_close_confirm(e: &Editor) -> Option<command::CloseConfirm> {
    match e.query.as_ref() {
        Some(Query::Confirm { action, .. }) => Some(*action),
        _ => None,
    }
}

fn git_panel_mut(e: &mut Editor) -> &mut crate::git::Panel {
    e.git.as_mut().expect("git panel open")
}

fn git_focused(e: &Editor) -> bool {
    e.git.as_ref().is_some_and(|g| g.focus)
}

fn agent_session(e: &Editor, pane: usize) -> &Terminal {
    e.agents.session(pane).expect("agent session in pane")
}

fn active_agent_session(e: &Editor) -> &Terminal {
    let pane = e.active;
    agent_session(e, pane)
}

fn has_agent_session(e: &Editor, pane: usize) -> bool {
    e.agents.session(pane).is_some()
}

fn agent_destination(e: &Editor, panes: usize) -> Option<usize> {
    e.agents.destination(panes)
}

/// White-box: whether follow mode currently has a replay in flight.
fn replay_active(e: &Editor) -> bool {
    e.replay.is_some()
}

/// White-box: approve the loaded project and resolve one of its commands.
fn project_allows_command(e: &mut Editor, name: &str) -> bool {
    let Some(project) = e.build.project.as_mut() else {
        return false;
    };
    project.approve();
    project.command(name).is_ok()
}

/// White-box fuzz invariant: every pane, view, jump and hit list stays
/// consistent with the live files and buffers.
fn session_invariants(e: &Editor) {
    assert!(!e.panes.is_empty() && e.panes.len() <= layout::LIMIT);
    assert!(e.active < e.panes.len());
    assert!(e.files.len() >= 2);
    for p in &e.panes {
        assert!(e.files.get(p.file).is_some());
        assert!(p.previous.is_none_or(|f| e.files.get(f).is_some()));
    }
    for (file, _) in &e.session.jumps {
        assert!(e.files.get(*file).is_some());
    }
    if let Some(list) = e.session.jump_list {
        assert!(e.files.get(list).is_some());
    }
    for f in e.files.iter() {
        let len = f.doc.buffer.len();
        for v in &f.views {
            assert!(v.cursor <= len, "{}: cursor {} > {len}", f.label, v.cursor);
            assert!(v.mark.is_none_or(|m| m <= len));
        }
        assert!(f.list.hits.len() <= 50_000);
    }
}

use super::*;
use crate::ident::is_word;
use fiveed_core::Anchor;
use fiveed_project::{Diagnostic, Severity};
use fiveed_syntax::index::SymbolKind;
use std::path::PathBuf;

const MAX_RESULTS: usize = 50_000;
#[derive(Default)]
pub(super) struct List {
    pub hits: Vec<Hit>,
    current: Option<usize>,
    /// Bumped by mutating helpers so per-frame marker caches refresh even
    /// when a hit is replaced without changing the list length.
    pub(super) generation: u64,
    pub(super) marker_cache: std::cell::RefCell<crate::draw::markers::MarkerCache>,
}
impl List {
    /// Buffer row of the selected hit, or the first hit before any jump is picked.
    pub(super) fn selected_row(&self) -> Option<usize> {
        self.current
            .and_then(|i| self.hits.get(i).map(|hit| hit.row))
            .or_else(|| self.hits.first().map(|hit| hit.row))
    }
    pub(super) fn push_hit(&mut self, hit: Hit) {
        self.hits.push(hit);
        self.generation = self.generation.wrapping_add(1);
    }
    pub(super) fn bump(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }
}
#[derive(Clone)]
pub(super) struct Hit {
    row: usize,
    pub target: Option<FileId>,
    pub anchor: Option<Anchor>,
    pub(super) path: Option<PathBuf>,
    line: usize,
    col: usize,
    sub: bool,
    pub severity: Severity,
}
impl Hit {
    fn attach(&mut self, files: &mut Files, tab: usize) {
        if self.anchor.is_some() {
            return;
        }
        let Some(path) = self.path.as_deref() else {
            return;
        };
        if let Some(f) = files.iter_mut().find(|f| f.doc.path() == Some(path)) {
            let id = f.id;
            let b = &mut f.doc.buffer;
            let at = position(b, self.line.min(b.line_count() - 1), self.col, tab);
            self.target = Some(id);
            self.anchor = Some(b.anchor(at));
        }
    }
    pub(super) fn diagnostic(row: usize, d: Diagnostic, files: &mut Files, tab: usize) -> Self {
        let mut hit = Self {
            row,
            target: None,
            anchor: None,
            path: Some(d.path),
            line: d.line - 1,
            col: d.column - 1,
            sub: d.sub,
            severity: d.severity,
        };
        hit.attach(files, tab);
        hit
    }
}

fn locations(
    f: &File,
    spec: command::LocationSpec,
    query: &[u8],
    limit: usize,
) -> Vec<(usize, &'static str)> {
    let mut matches = Vec::new();
    let b = &f.doc.buffer;
    if spec.functions || spec.types || spec.definition {
        if !f.code {
            return matches;
        }
        let parsed;
        let index = if f.indexed == Some(b.revision()) {
            &f.syntax
        } else {
            parsed = Index::parse(&b.bytes());
            &parsed
        };
        for symbol in index.symbols.iter().chain(&index.declarations) {
            if matches.len() >= limit {
                break;
            }
            let kind = match symbol.kind {
                SymbolKind::Function if !spec.types => "function",
                SymbolKind::Declaration if spec.functions => "declaration",
                SymbolKind::Type if !spec.functions && (!spec.types || symbol.name == query) => {
                    "type"
                }
                SymbolKind::Macro if spec.definition => "macro",
                _ => continue,
            };
            matches.push((symbol.offset, kind))
        }
        matches.sort_by_key(|&(at, _)| at);
    } else if !query.is_empty() {
        for pos in find_matches(b, query, spec.substring, spec.folded, limit) {
            matches.push((pos, ""));
        }
    }
    matches
}

/// All positions in `b` where `query` occurs, using a single streaming KMP
/// pass over bounded chunks so neither long queries nor an interior gap copy
/// or rescan the whole buffer. Overlapping matches and word-boundary rules
/// match the historical windows scan.
fn find_matches(
    b: &Buffer,
    query: &[u8],
    substring: bool,
    folded: bool,
    limit: usize,
) -> Vec<usize> {
    let mut matches = Vec::new();
    let len = b.len();
    let qlen = query.len();
    if qlen == 0 || qlen > len || limit == 0 {
        return matches;
    }
    let fold = |c: u8| {
        if folded { c.to_ascii_lowercase() } else { c }
    };
    let mut pi = Vec::new();
    if pi.try_reserve_exact(qlen).is_err() {
        return matches;
    }
    pi.resize(qlen, 0);
    let mut k = 0usize;
    for i in 1..qlen {
        let c = fold(query[i]);
        while k > 0 && c != fold(query[k]) {
            k = pi[k - 1];
        }
        if c == fold(query[k]) {
            k += 1;
        }
        pi[i] = k;
    }
    const CHUNK: usize = 64 << 10;
    let mut j = 0usize;
    let mut base = 0usize;
    let mut pos = 0usize;
    'outer: while base < len {
        let end = (base + CHUNK).min(len);
        let cow = b.slice(base..end);
        for &raw in cow.as_ref() {
            let c = fold(raw);
            pos += 1;
            while j > 0 && c != fold(query[j]) {
                j = pi[j - 1];
            }
            if c == fold(query[j]) {
                j += 1;
            }
            if j == qlen {
                let start = pos - qlen;
                j = pi[j - 1];
                if !substring
                    && ((start > 0 && b.byte(start - 1).is_some_and(is_word))
                        || b.byte(start + qlen).is_some_and(is_word))
                {
                    continue;
                }
                matches.push(start);
                if matches.len() >= limit {
                    break 'outer;
                }
            }
        }
        base = end;
    }
    matches
}

fn jump_line_matches(line: &str, lowered_filter: &str) -> bool {
    line.to_lowercase().contains(lowered_filter)
}

fn bounded_query(b: &Buffer, range: Range<usize>) -> io::Result<Vec<u8>> {
    if range.end.saturating_sub(range.start) > MAX_QUERY_INPUT {
        return Err(io::Error::other(format!(
            "Search text is too long (max {MAX_QUERY_INPUT} bytes)"
        )));
    }
    Ok(b.slice(range).into_owned())
}

impl Editor {
    pub(super) fn collect_locations(
        &mut self,
        cmd: Command,
        input: Option<&str>,
    ) -> io::Result<()> {
        let Some(spec) = command::location(cmd) else {
            return Err(io::Error::other("Not a location command"));
        };
        let f = self.file();
        let query = match spec.query {
            command::LocationQuery::Identifier => {
                let range = f.identifier(self.active);
                bounded_query(&f.doc.buffer, range)?
            }
            command::LocationQuery::Selection => {
                let range = f.views[self.active]
                    .selection()
                    .ok_or_else(|| io::Error::other("Select some text first"))?;
                bounded_query(&f.doc.buffer, range)?
            }
            command::LocationQuery::Input => {
                let text = input.unwrap_or("");
                if text.len() > MAX_QUERY_INPUT {
                    return Err(io::Error::other(format!(
                        "Search text is too long (max {MAX_QUERY_INPUT} bytes)"
                    )));
                }
                text.as_bytes().to_vec()
            }
        };
        let local = spec.local;
        let defs = spec.defs;
        let picker = spec.picker;
        if query.is_empty() && !defs {
            return Err(io::Error::other("No search text"));
        }
        let label = if defs { "*decls*" } else { "*search*" };
        let mut output = File::new(Document::scratch(), label, true);
        let mut data = vec![];
        let mut line_buf = String::new();
        let active = self.panes[self.active].file;
        'files: for f in self.files.iter_mut() {
            if f.readonly || (local && f.id != active) {
                continue;
            }
            let hits = locations(f, spec, &query, MAX_RESULTS - output.list.hits.len());
            let path = f.doc.path().map(Path::to_owned);
            let name = path
                .as_ref()
                .map_or_else(|| f.label.clone(), |p| p.display().to_string())
                .replace('\n', "\\n");
            let name = clean_limited(&name, 1024);
            let id = f.id;
            let b = &mut f.doc.buffer;
            for (at, kind) in hits {
                if data.len() >= 32 << 20 || output.list.hits.len() >= MAX_RESULTS {
                    break 'files;
                }
                let line = b.row(at);
                let start = b.start(line);
                let end = b.line(line).end;
                let col = at - start;
                let from = start.max(at.saturating_sub(160));
                let sample = b.slice(from..end.min(from + 512));
                let text = String::from_utf8_lossy(&sample);
                let row = output.list.hits.len();
                use std::fmt::Write as _;
                let _ = writeln!(
                    line_buf,
                    "{name}:{}:{}: {kind} {}",
                    line + 1,
                    col + 1,
                    text.trim()
                );
                data.extend_from_slice(line_buf.as_bytes());
                line_buf.clear();
                output.list.push_hit(Hit {
                    row,
                    target: Some(id),
                    anchor: Some(b.anchor(at)),
                    path: path.clone(),
                    line,
                    col,
                    sub: false,
                    severity: Severity::Other,
                });
            }
        }
        if output.list.hits.is_empty() {
            return Err(io::Error::other("No matches"));
        }
        if data.len() >= 32 << 20 || output.list.hits.len() >= MAX_RESULTS {
            self.session.message = "Result list truncated".into()
        }
        output.doc.buffer = Buffer::new(data);
        let (scratch, messages, build_output) = (self.scratch, self.messages, self.build.output);
        let existing = self
            .files
            .iter()
            .find(|f| {
                f.id != scratch
                    && f.id != messages
                    && Some(f.id) != build_output
                    && f.readonly
                    && f.label == label
            })
            .map(|f| f.id);
        let slot = match existing {
            Some(id) => {
                self.files.replace(id, output);
                id
            }
            None => self.files.push(output),
        };
        self.session.jump_list = Some(slot);
        if picker {
            self.ask(ViewJumpListWithLister)
        } else {
            let other = self.other()?;
            self.show(other, slot);
            self.panes[other].top = 0;
            self.panes[other].sub = 0;
            self.panes[other].left = 0
        }
        Ok(())
    }
    /// Visit matching jump-list hits in list order using the shared filter
    /// rule, returning how many matched.
    fn jump_entries(&self, filter: &str, mut emit: impl FnMut(usize, &Buffer, &Hit)) -> usize {
        let Some(slot) = self.session.jump_list else {
            return 0;
        };
        let out = &self.files[slot];
        let b = &out.doc.buffer;
        let needle = (!filter.is_empty()).then(|| filter.to_lowercase());
        let mut count = 0;
        for (i, hit) in out.list.hits.iter().enumerate() {
            if let Some(needle) = &needle {
                let bytes = b.slice(b.line(hit.row));
                let line = String::from_utf8_lossy(&bytes);
                if !jump_line_matches(&line, needle) {
                    continue;
                }
            }
            emit(i, b, hit);
            count += 1;
        }
        count
    }
    pub(super) fn jump_choices(&self, filter: &str) -> Vec<Choice> {
        let mut choices = Vec::new();
        self.jump_entries(filter, |i, b, hit| {
            let bytes = b.slice(b.line(hit.row));
            let line = String::from_utf8_lossy(&bytes);
            choices.push(Choice {
                text: line.into_owned(),
                action: ChoiceAction::Jump(i),
                ..Choice::default()
            });
        });
        choices
    }
    pub(super) fn jump_choices_len(&self, filter: &str) -> usize {
        self.jump_entries(filter, |_, _, _| {})
    }
    pub(super) fn pick_jump(&mut self, q: &CommandQuery) -> io::Result<()> {
        let slot = self
            .session
            .jump_list
            .ok_or_else(|| io::Error::other("No jump list"))?;
        let choice = q
            .choices(self)
            .into_iter()
            .nth(q.selected)
            .ok_or_else(|| io::Error::other("No matching jump"))?;
        let i = match choice.action {
            ChoiceAction::Jump(i) => i,
            _ => return Err(io::Error::other("No matching jump")),
        };
        self.follow_hit(slot, i, self.active)
    }
    fn follow_hit(&mut self, slot: FileId, index: usize, dest: usize) -> io::Result<()> {
        let mut hit = self
            .files
            .get(slot)
            .and_then(|f| f.list.hits.get(index))
            .cloned()
            .ok_or_else(|| io::Error::other("Jump target no longer exists"))?;
        if hit.anchor.is_none() {
            let path = hit
                .path
                .as_ref()
                .filter(|p| p.is_file())
                .ok_or_else(|| io::Error::other("Jump file not found"))?;
            self.open(path, None)?;
            hit.attach(&mut self.files, self.view.tab);
        }
        let target = hit
            .target
            .ok_or_else(|| io::Error::other("Jump target no longer exists"))?;
        let offset = hit
            .anchor
            .as_ref()
            .ok_or_else(|| io::Error::other("Jump target no longer exists"))?
            .offset();
        let previous = self.panes[dest].file;
        self.session
            .jumps
            .push((previous, self.files[previous].views[dest].cursor));
        let output = &mut self.files[slot];
        let row = output.doc.buffer.start(hit.row);
        for (i, pane) in self.panes.iter().enumerate() {
            if pane.file == slot {
                output.views[i].cursor = row
            }
        }
        output.list.hits[index] = hit;
        output.list.bump();
        output.list.current = Some(index);
        self.session.jump_list = Some(slot);
        self.show(dest, target);
        self.panes[dest].scrolled = false;
        self.files[target].views[dest].cursor = offset;
        self.active = dest;
        Ok(())
    }
    pub(super) fn jump_at_cursor(&mut self, same: bool) -> io::Result<()> {
        let slot = self.panes[self.active].file;
        let row = self.buffer().row(self.file().views[self.active].cursor);
        let index = if let Some(i) = self.files[slot].list.hits.iter().position(|h| h.row == row) {
            i
        } else {
            let b = self.buffer();
            let mut d = Diagnostic::parse(&String::from_utf8_lossy(&b.slice(b.line(row))))
                .ok_or_else(|| io::Error::other("No jump on this line"))?;
            d.path = self.build.directory.join(d.path);
            let hit = Hit::diagnostic(row, d, &mut self.files, self.view.tab);
            self.files[slot].list.push_hit(hit);
            self.files[slot].list.hits.len() - 1
        };
        let dest = if same { self.active } else { self.other()? };
        self.follow_hit(slot, index, dest)
    }
    pub(super) fn next_jump(&mut self, cmd: Command) -> io::Result<()> {
        let Some(jump) = command::jump_move(cmd) else {
            return Err(io::Error::other("Not a jump command"));
        };
        let slot = self
            .session
            .jump_list
            .ok_or_else(|| io::Error::other("No jump list"))?;
        let list = &self.files[slot].list;
        let previous = jump.previous();
        let first = jump.first();
        let all = jump.include_sub();
        let valid = |i: &usize| all || !list.hits[*i].sub;
        let n = list.hits.len();
        let i = if previous {
            (0..list.current.unwrap_or(n)).rev().find(valid)
        } else {
            let start = if first {
                0
            } else {
                list.current.map_or(0, |i| i + 1)
            };
            (start..n).find(valid)
        };
        let i = i.ok_or_else(|| io::Error::other("No more jumps"))?;
        let dest = if self.panes[self.active].file == slot && !jump.sticky() {
            self.other()?
        } else {
            self.active
        };
        self.follow_hit(slot, i, dest)
    }
}

impl Editor {
    pub(super) fn jump(&mut self, back: bool) {
        let pane = self.active;
        let id = self.panes[pane].file;
        let f = &self.files[id];
        let pos = f.views[pane].cursor;
        let target = if back {
            self.session.jumps.pop()
        } else {
            if f.indexed != Some(f.doc.buffer.revision()) {
                return;
            }
            let Some(token) = f.syntax.at(pos) else {
                return;
            };
            if token.end().saturating_sub(token.at()) > MAX_QUERY_INPUT {
                return;
            }
            let name = f.doc.buffer.slice(token.at()..token.end());
            self.files.iter().find_map(|candidate| {
                if candidate.indexed != Some(candidate.doc.buffer.revision()) {
                    return None;
                }
                candidate
                    .syntax
                    .symbols
                    .iter()
                    .find(|s| s.name == name.as_ref())
                    .map(|s| (candidate.id, s.offset))
            })
        };
        if let Some((file, at)) = target {
            if !back {
                self.session.jumps.push((id, pos))
            }
            self.show(pane, file);
            self.files[file].views[pane].cursor = at.min(self.files[file].doc.buffer.len());
        }
    }
}

impl Editor {
    pub(super) fn navigation_command(&mut self, cmd: Command) -> io::Result<bool> {
        if cmd == ViewJumpListWithLister || command::location(cmd).is_some_and(|spec| spec.prompt) {
            self.ask(cmd);
            return Ok(true);
        }
        if command::location(cmd).is_some() {
            self.collect_locations(cmd, None)?;
            return Ok(true);
        }
        let p = self.active;
        match cmd {
            GotoJumpAtCursor | GotoJumpAtCursorSamePanel => {
                self.jump_at_cursor(cmd == GotoJumpAtCursorSamePanel)?
            }
            IfReadOnlyGotoPosition | IfReadOnlyGotoPositionSamePanel => {
                if !self.files[self.panes[p].file].readonly {
                    return Ok(false);
                }
                self.jump_at_cursor(cmd == IfReadOnlyGotoPositionSamePanel)?;
            }
            JumpToDefinitionAtCursor | JumpToLastPoint => self.jump(cmd == JumpToLastPoint),
            Search | ReverseSearch | GotoLine => self.ask(cmd),
            SearchIdentifier | ReverseSearchIdentifier => {
                let id = self.panes[p].file;
                let f = &mut self.files[id];
                let range = f.identifier(p);
                let b = &f.doc.buffer;
                if range.end - range.start > MAX_QUERY_INPUT {
                    self.session.message = "Identifier is too long to search".into();
                    return Ok(true);
                }
                let needle = b.slice(range.clone());
                let reverse = cmd == ReverseSearchIdentifier;
                let start = if reverse { range.start } else { range.end };
                if let Some(at) = b
                    .find(&needle, start, reverse)
                    .or_else(|| b.find(&needle, if reverse { b.len() } else { 0 }, reverse))
                {
                    f.views[p].cursor = at;
                } else {
                    self.session.message = "No match".into()
                }
            }
            GotoNextJump
            | GotoNextJumpNoSkips
            | GotoPrevJump
            | GotoPrevJumpNoSkips
            | GotoFirstJump
            | GotoFirstJumpSamePanelSticky => self.next_jump(cmd)?,
            _ => return Ok(false),
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_query_search_is_linear_and_capped_sources_are_rejected() {
        let data = vec![b'a'; 1 << 20];
        let mut needle = vec![b'a'; 8192];
        *needle.last_mut().unwrap() = b'b';
        let b = Buffer::new(data.clone());
        let started = std::time::Instant::now();
        assert!(find_matches(&b, &needle, true, false, 100).is_empty());
        assert!(started.elapsed() < std::time::Duration::from_secs(1));

        let len = MAX_QUERY_INPUT + 100;
        let mut e = Editor::new(
            &fiveed_config::Config::default(),
            fiveed_config::Bindings::default(),
            fiveed_config::Config::default(),
            "",
        );
        let id = e.panes[0].file;
        e.files[id].doc.buffer = Buffer::new(vec![b'a'; len]);
        e.files[id].views[0] = View {
            cursor: 0,
            mark: Some(len),
        };
        let err = e
            .collect_locations(crate::Command::ListAllLocationsOfSelection, None)
            .unwrap_err();
        assert!(err.to_string().contains("too long"));
        assert!(e.session.jump_list.is_none());
    }

    #[test]
    fn jump_choices_and_count_share_filter_and_order() {
        let mut e = Editor::new(
            &fiveed_config::Config::default(),
            fiveed_config::Bindings::default(),
            fiveed_config::Config::default(),
            "",
        );
        let id = e.panes[0].file;
        e.files[id].doc.buffer = Buffer::new(b"Alpha\nbeta\nALPHA two".to_vec());
        for row in 0..3 {
            e.files[id].list.hits.push(Hit {
                row,
                target: None,
                anchor: None,
                path: None,
                line: row,
                col: 0,
                sub: false,
                severity: Severity::Other,
            });
        }
        e.session.jump_list = Some(id);
        assert_eq!(e.jump_choices_len(""), 3);
        assert_eq!(e.jump_choices("").len(), 3);
        assert_eq!(
            e.jump_choices("AlPhA")
                .into_iter()
                .map(|c| c.text)
                .collect::<Vec<_>>(),
            ["Alpha", "ALPHA two"]
        );
        assert_eq!(e.jump_choices_len("AlPhA"), 2);
        assert!(jump_line_matches("Éclair", &"éclair".to_lowercase()));
    }

    #[test]
    fn chunked_location_search_matches_windows_scan() {
        let mut data = vec![b'a'; 200_000];
        for at in [0usize, 1, 65_534, 65_535, 65_536, 131_070] {
            data[at] = b'X';
        }
        // Put the gap inside the buffer so scans cross it without one big copy.
        let mut b = Buffer::new(data.clone());
        let mut views = [View::default()];
        b.edit(
            &[Edit {
                range: 70_000..70_000,
                text: b"tiny",
            }],
            &mut views,
        )
        .unwrap();
        let query = b"X";
        let got = find_matches(&b, query, true, false, 100);
        let bytes = b.bytes();
        let want: Vec<usize> = bytes
            .windows(1)
            .enumerate()
            .filter_map(|(i, w)| (w == query).then_some(i))
            .collect();
        assert_eq!(got, want);
        // Multi-byte query straddling a chunk boundary, case-folded, overlapping.
        let mut big = vec![b'a'; 70_000];
        big.extend_from_slice(b"Ab_aB");
        let b = Buffer::new(big);
        let got = find_matches(&b, b"ab", true, true, 100);
        assert_eq!(got, vec![70_000, 70_003]);
        let got = find_matches(&b, b"aa", true, false, 100_000);
        assert_eq!(got.len(), 69_999);
        // Word-boundary mode rejects matches touching identifier bytes.
        assert!(find_matches(&b, b"ab", false, true, 100).is_empty());
        let spaced = Buffer::new(b"ab ab_ab (ab)".to_vec());
        assert_eq!(find_matches(&spaced, b"ab", false, false, 100), vec![0, 10]);
    }
}

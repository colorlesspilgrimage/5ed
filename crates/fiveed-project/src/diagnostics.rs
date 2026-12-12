use std::path::PathBuf;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Other,
}
#[derive(Debug)]
pub struct Diagnostic {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub severity: Severity,
    pub sub: bool,
}
fn location(s: &str) -> Option<(&str, &str, Option<&str>)> {
    if let Some((path, rest)) = s.rsplit_once('(')
        && let Some((pair, _)) = rest.split_once("):")
    {
        let mut nums = pair.split(',');
        return Some((path, nums.next()?, nums.next()));
    }
    for (offset, _) in s.match_indices(':') {
        let mut nums = s[offset + 1..].split(':');
        let Some(line) = nums
            .next()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let column = nums
            .next()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
        return Some((&s[..offset], line, column));
    }
    None
}
impl Diagnostic {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim_start();
        let rust = trimmed.strip_prefix("--> ");
        let (file, line, col) = location(rust.unwrap_or(trimmed))?;
        let file = file.trim();
        let line = line.parse::<usize>().ok()?;
        if file.is_empty() || line == 0 {
            return None;
        }
        let column = col.unwrap_or("1").parse::<usize>().ok()?.max(1);
        let severity = if raw.contains("warning") {
            Severity::Warning
        } else if raw.contains("error") {
            Severity::Error
        } else {
            Severity::Other
        };
        Some(Self {
            path: file.into(),
            line,
            column,
            severity,
            sub: rust.is_none() && (trimmed != raw || raw.contains(": note:")),
        })
    }
}

#[test]
fn jump_formats() {
    for text in [
        "my app.c:12:3: error: message",
        "my app.c(12,3): warning",
        "   --> my app.c:12:3",
    ] {
        let d = Diagnostic::parse(text).unwrap();
        assert_eq!(d.path, PathBuf::from("my app.c"));
        assert_eq!((d.line, d.column, d.sub), (12, 3, false));
    }
    assert!(Diagnostic::parse("src/a.c:0: invalid").is_none());
    assert!(Diagnostic::parse("src/a.c:2: note: next").unwrap().sub);
    assert_eq!(
        Diagnostic::parse("src/a.c:2: warning: next")
            .unwrap()
            .severity,
        Severity::Warning
    );
}

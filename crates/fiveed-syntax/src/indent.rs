//! Indentation columns derived from text and its token stream.
use crate::{Category, Kind::*, Token};

/// Bounds for indentation layout output and scanning. A pathological file
/// yields a valid bounded prefix instead of unbounded work or memory.
const MAX_INDENT_LINES: usize = 65_536;
const MAX_INDENT_BYTES: usize = 4 << 20;
const MAX_INDENT_TOKENS: usize = 1_000_000;
const MAX_INDENT_COLUMN: usize = 4096;
const MAX_SCAN: usize = 1 << 16;

/// Indentation column of every line of `bytes`, for the index worker which
/// has only the text and its tokens. Only the first 4 MiB and 65,536 lines
/// are examined. Columns are brace depth times `width`, aligned to the last
/// open parenthesis/bracket, with preprocessor lines at column 0.
pub fn indent_columns(bytes: &[u8], tokens: &[Token], width: usize, tab: usize) -> Vec<usize> {
    let bytes = &bytes[..bytes.len().min(MAX_INDENT_BYTES)];
    let line_count = bytes.iter().filter(|&&c| c == b'\n').count() + 1;
    let last = line_count.saturating_sub(1).min(MAX_INDENT_LINES - 1);
    let mut out = Vec::new();
    if out.try_reserve(last + 1).is_err() {
        return out;
    }
    let mut braces = 0usize;
    let mut parens: Vec<usize> = Vec::new();
    let mut iter = tokens
        .iter()
        .copied()
        .filter(|t| !matches!(t.kind(), Whitespace | Eof))
        .peekable();
    let mut token_count = 0usize;
    let mut line_start = 0usize;
    for _ in 0..=last {
        let line_end = bytes[line_start..]
            .iter()
            .position(|&c| c == b'\n')
            .map_or(bytes.len(), |i| line_start + i);
        let begin = leading(bytes, line_start, line_end);
        let first = iter.peek().filter(|t| t.at() < line_end).copied();
        let outdent = first.is_some_and(|t| matches!(t.kind(), BraceCl | Case | Default));
        let pre = first
            .is_some_and(|t| t.preprocessor() || t.kind().category() == Category::Preprocessor);
        let mut cols = if pre {
            0
        } else {
            braces
                .saturating_sub(usize::from(outdent))
                .saturating_mul(width)
        };
        if !pre && let Some(&align) = parens.last() {
            cols = align;
        }
        cols = cols.min(MAX_INDENT_COLUMN);
        out.push(cols);
        // Each opener continues the same column scan, including tab stops.
        let (mut scanned, mut col) = (begin, 0);
        while token_count < MAX_INDENT_TOKENS
            && let Some(t) = iter.next_if(|t| t.at() < line_end)
        {
            token_count += 1;
            if t.preprocessor() {
                continue;
            }
            match t.kind() {
                BraceOp => braces += 1,
                BraceCl => braces = braces.saturating_sub(1),
                ParenOp | BrackOp => {
                    let end = t.end().min(bytes.len());
                    col = advance_column(bytes, scanned, end, tab, col);
                    scanned = end;
                    parens.push(cols + col);
                }
                ParenCl | BrackCl => {
                    parens.pop();
                }
                _ => (),
            }
        }
        if token_count >= MAX_INDENT_TOKENS {
            break;
        }
        line_start = line_end.saturating_add(1);
    }
    out
}

/// End of the leading space/tab run, capped so one pathological line stays
/// bounded.
fn leading(bytes: &[u8], start: usize, end: usize) -> usize {
    let stop = end.min(start.saturating_add(MAX_SCAN));
    match (start..stop).find(|&i| !matches!(bytes[i], b' ' | b'\t')) {
        Some(i) => i,
        None if stop < end => stop,
        None => end,
    }
}

/// Step over one character as the editor does: CRLF moves as one unit and a
/// valid UTF-8 sequence moves by its encoded width.
fn next_char(bytes: &[u8], at: usize) -> usize {
    let Some(&first) = bytes.get(at) else {
        return at + 1;
    };
    if first == b'\r' && bytes.get(at + 1) == Some(&b'\n') {
        return at + 2;
    }
    let width = match first {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => 1,
    };
    if width > 1 && at + width <= bytes.len() && std::str::from_utf8(&bytes[at..at + width]).is_ok()
    {
        at + width
    } else {
        at + 1
    }
}

fn advance_column(bytes: &[u8], mut at: usize, end: usize, tab: usize, mut col: usize) -> usize {
    let tab = tab.max(1);
    while at < end && at < bytes.len() {
        col += if bytes[at] == b'\t' {
            tab - col % tab
        } else {
            1
        };
        at = next_char(bytes, at);
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lexer;

    #[test]
    fn indentation_columns_follow_braces_parens_and_preprocessor_lines() {
        let src = b"int f() {\nreturn 1;\n}\n";
        let tokens: Vec<Token> = Lexer::new(src).collect();
        assert_eq!(indent_columns(src, &tokens, 4, 4), vec![0, 4, 0, 0]);
        let src = b"#define X \\\n  1\nint g(int a,\n      int b)\n{\n  return a;\n}\n";
        let tokens: Vec<Token> = Lexer::new(src).collect();
        assert_eq!(
            indent_columns(src, &tokens, 4, 4),
            vec![0, 0, 0, 6, 0, 4, 0, 0]
        );
    }

    #[test]
    fn indentation_is_bounded_for_huge_inputs() {
        let lines = vec![b'\n'; 1_000_000];
        let started = std::time::Instant::now();
        let out = indent_columns(&lines, &[], 4, 4);
        assert!(out.len() <= MAX_INDENT_LINES);
        assert!(!out.is_empty());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        // A single long line is capped at the scan bound without panicking.
        let mut long = vec![b' '; MAX_SCAN + 100];
        long.push(b'x');
        let tokens: Vec<Token> = Lexer::new(&long).collect();
        assert_eq!(indent_columns(&long, &tokens, 4, 4), vec![0]);
    }

    #[test]
    fn tabs_and_multibyte_characters_advance_columns_like_the_editor() {
        let src = "int f() {\n\té(\n".as_bytes();
        let tokens: Vec<Token> = Lexer::new(src).collect();
        // The opener sits two characters after the leading whitespace (é is
        // one column even though it is two bytes), so it aligns the following
        // line at the brace column 4 plus 2.
        assert_eq!(indent_columns(src, &tokens, 4, 4), vec![0, 4, 6]);
    }
}

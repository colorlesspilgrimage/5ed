//! The byte predicate that defines an identifier in the editor.

/// Whether `c` is part of an identifier: ASCII alphanumeric, `_`, or a
/// non-ASCII byte (UTF-8 text is treated as word characters).
pub(super) fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 128
}

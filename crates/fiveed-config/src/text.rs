//! Text helpers shared by crates that bound untrusted labels.

/// The longest prefix of `s` that is at most `max` bytes long and ends on a
/// UTF-8 character boundary.
pub fn truncate_at(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_at_respects_byte_and_character_boundaries() {
        assert_eq!(truncate_at("hello", 10), "hello");
        assert_eq!(truncate_at("hello", 5), "hello");
        assert_eq!(truncate_at("hello", 4), "hell");
        assert_eq!(truncate_at("hello", 0), "");
        assert_eq!(truncate_at("éé", 3), "é");
        assert_eq!(truncate_at("éé", 1), "");
        assert_eq!(truncate_at("aé", 2), "a");
        assert_eq!(truncate_at("aé", 3), "aé");
    }
}

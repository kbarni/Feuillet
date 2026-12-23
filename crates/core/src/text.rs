//! Text helpers on char offsets: positions in the model count Unicode scalar values (`char`s), and the
//! caret moves by grapheme clusters, so "é" written as `e` + U+0301 is one step.

use unicode_segmentation::UnicodeSegmentation;

/// Number of chars in `s`.
pub fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Byte index of char offset `off`, clamped to the end of `s`.
pub fn byte_of(s: &str, off: usize) -> usize {
    s.char_indices().nth(off).map_or(s.len(), |(b, _)| b)
}

/// Char offset of byte index `b` (which must be on a char boundary).
fn char_of(s: &str, b: usize) -> usize {
    s[..b].chars().count()
}

/// The grapheme boundary after `off`, or the end.
pub fn next_grapheme(s: &str, off: usize) -> usize {
    let b = byte_of(s, off);
    match s[b..].graphemes(true).next() {
        Some(g) => off + char_len(g),
        None => off,
    }
}

/// The grapheme boundary before `off`, or 0.
pub fn prev_grapheme(s: &str, off: usize) -> usize {
    let b = byte_of(s, off);
    match s[..b].graphemes(true).next_back() {
        Some(g) => off - char_len(g),
        None => 0,
    }
}

/// Snaps `off` to the start of the grapheme that contains it.
pub fn snap_grapheme(s: &str, off: usize) -> usize {
    let b = byte_of(s, off);
    if b >= s.len() {
        return char_len(s);
    }
    s.grapheme_indices(true)
        .take_while(|(gb, _)| *gb <= b)
        .last()
        .map_or(0, |(gb, _)| char_of(s, gb))
}

/// The narrow no-break space, which Unicode counts as part of the word before it; to a reader (and before
/// `;`, `!` and `?` in French) it is a space.
const NARROW: char = '\u{202f}';

/// The words of `s` and what is between them, with their byte offsets.
fn segments(s: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    for (at, seg) in s.split_word_bound_indices() {
        let word = seg.trim_end_matches(NARROW);
        if !word.is_empty() {
            out.push((at, word));
        }
        if word.len() < seg.len() {
            out.push((at + word.len(), &seg[word.len()..]));
        }
    }
    out
}

fn is_word(seg: &str) -> bool {
    seg.chars().any(char::is_alphanumeric)
}

/// The end of the next word after `off` (skipping spaces and punctuation first), or the end of `s`.
pub fn next_word(s: &str, off: usize) -> usize {
    let b = byte_of(s, off);
    for (sb, seg) in segments(&s[b..]) {
        if is_word(seg) {
            return char_of(s, b + sb + seg.len());
        }
    }
    char_len(s)
}

/// The start of the word before `off` (skipping spaces and punctuation first), or 0.
pub fn prev_word(s: &str, off: usize) -> usize {
    let b = byte_of(s, off);
    for (sb, seg) in segments(&s[..b]).into_iter().rev() {
        if is_word(seg) {
            return char_of(s, sb);
        }
    }
    0
}

/// The word (or run of non-word characters) around `off`, as a char range. Used for double-click.
pub fn word_at(s: &str, off: usize) -> (usize, usize) {
    let b = byte_of(s, off);
    let mut found = None;
    for (sb, seg) in segments(s) {
        let end = sb + seg.len();
        if b < end || (b == end && end == s.len()) {
            // Prefer the word on the left when the caret sits just after it and before a space.
            if b == sb
                && !is_word(seg)
                && let Some((psb, pseg)) = found
                && is_word(pseg)
            {
                return (char_of(s, psb), char_of(s, psb + pseg.len()));
            }
            return (char_of(s, sb), char_of(s, end));
        }
        found = Some((sb, seg));
    }
    (off, off)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combining_accent_is_one_step() {
        let s = "cafe\u{301} noir";
        assert_eq!(next_grapheme(s, 3), 5);
        assert_eq!(prev_grapheme(s, 5), 3);
        assert_eq!(snap_grapheme(s, 4), 3);
        assert_eq!(snap_grapheme("e\u{301}", 2), 2);
    }

    #[test]
    fn word_motion_skips_punctuation() {
        let s = "Été, déjà là !";
        assert_eq!(next_word(s, 0), 3);
        assert_eq!(next_word(s, 3), 9);
        assert_eq!(prev_word(s, 9), 5);
        assert_eq!(prev_word(s, char_len(s)), 10);
    }

    #[test]
    fn a_narrow_space_before_a_sign_is_not_part_of_the_word() {
        let s = "Un mot\u{202f}? Oui";
        assert_eq!(word_at(s, 4), (3, 6));
        assert_eq!(next_word(s, 3), 6);
        assert_eq!(prev_word(s, 8), 3);
    }

    #[test]
    fn word_at_prefers_word_before_space() {
        let s = "un mot ici";
        assert_eq!(word_at(s, 6), (3, 6));
        assert_eq!(word_at(s, 4), (3, 6));
    }
}

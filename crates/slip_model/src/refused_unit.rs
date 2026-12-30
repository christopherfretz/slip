//! How the extract says that it refuses a whole translation unit
//! (`spec/landed/migrate/WP-1007.md` §1). Such a unit has no facts, and all that reaches the
//! fold is the `Outcome.message` of a failed shard. A worker that crashed or was stopped
//! leaves one too, so the last line of a refusal says that it is one, and where the place in
//! the source is that it is about, if it is about one.

use crate::formats::MESSAGE_MAX;

const MARK: &str = "refused unit";

/// The kind of a refusal that does not begin with a word of its own.
pub const WORDLESS: &str = "extract_refused";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefusedUnit<'a> {
    /// What the extract said.
    pub words: &'a str,
    /// A file and an offset in it.
    pub place: Option<(&'a str, u64)>,
}

/// The message of a refusal with `words`, which are cut if there is no room for the whole.
/// A message that is one already stays as it is. A path that is not UTF-8, or that does not
/// fit a line, is left out.
#[must_use]
pub fn message(words: &str, place: Option<(&[u8], u64)>) -> String {
    if RefusedUnit::read(words).is_some() {
        return words.to_owned();
    }
    let path = |path| std::str::from_utf8(path).ok().filter(|path: &&str| !path.contains('\n'));
    let place = place.and_then(|(file, offset)| Some(format!(" at {offset} {}", path(file)?)));
    let place = place.filter(|place| place.len() < MESSAGE_MAX / 2).unwrap_or_default();
    let mut end = words.len().min(MESSAGE_MAX - MARK.len() - place.len() - 1);
    while !words.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n{MARK}{place}", &words[..end])
}

/// `message` without the line that marks a refusal, if it has one.
#[must_use]
pub fn words(message: &str) -> &str {
    RefusedUnit::read(message).map_or(message, |refused| refused.words)
}

impl<'a> RefusedUnit<'a> {
    /// None if `message` is not that of a refusal.
    #[must_use]
    pub fn read(message: &'a str) -> Option<Self> {
        let (words, mark) = message.rsplit_once('\n')?;
        let place = mark.strip_prefix(MARK)?;
        if place.is_empty() {
            return Some(Self { words, place: None });
        }
        let (offset, path) = place.strip_prefix(" at ")?.split_once(' ')?;
        Some(Self { words, place: Some((path, offset.parse().ok()?)) })
    }
}

/// The word that `words` begin with, before a colon.
#[must_use]
pub fn first_word(words: &str) -> &str {
    let word = words.split_once(':').map(|(word, _)| word);
    let is_word =
        |word: &&str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    word.filter(is_word).unwrap_or(WORDLESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp1007_a_refusal_keeps_its_words_and_its_place() {
        for place in [None, Some((&b"/src/a b.cpp"[..], 17))] {
            let said = message("lookup_unknown: a\nb", place);
            let read = RefusedUnit::read(&said).unwrap();
            assert_eq!(read.words, "lookup_unknown: a\nb");
            assert_eq!(read.place.map(|(path, at)| (path.as_bytes(), at)), place);
            assert_eq!(message(&said, Some((b"/other", 1))), said);
            assert_eq!(words(&said), read.words);
        }
        for path in [&b"/src/\xff"[..], b"/src/a\nb", &[b'a'; MESSAGE_MAX]] {
            let said = message("x: y", Some((path, 1)));
            assert_eq!(RefusedUnit::read(&said), Some(RefusedUnit { words: "x: y", place: None }));
        }
    }

    #[test]
    fn wp1007_a_long_refusal_is_cut_and_still_one() {
        let said = message(&"é".repeat(MESSAGE_MAX), Some((b"/src/a.cpp", 3)));
        assert!(said.len() <= MESSAGE_MAX);
        assert_eq!(RefusedUnit::read(&said).unwrap().place, Some(("/src/a.cpp", 3)));
    }

    #[test]
    fn wp1007_what_is_no_refusal_is_not_read_as_one() {
        for said in ["the worker crashed", "unit_unknown: a", "a\nrefused unit at x /b", ""] {
            assert_eq!((RefusedUnit::read(said), words(said)), (None, said));
        }
    }

    #[test]
    fn wp1007_the_kind_is_the_first_word() {
        for (said, word) in [
            ("lookup_unknown: f: g", "lookup_unknown"),
            ("unit has no main file", WORDLESS),
            ("rule table: x", WORDLESS),
            (": x", WORDLESS),
        ] {
            assert_eq!(first_word(said), word);
        }
    }
}

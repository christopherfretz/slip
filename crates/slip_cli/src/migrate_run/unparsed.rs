//! WP-1028 (`spec/landed/migrate/WP-1028.md` §4): when so many units did not parse that the
//! set-up is wrong and not the code. Such a run judges nothing.
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_model::Shard;
use slip_reduce::fold::{PlanGapKind, split_place};

/// Fewer units than this are always listed.
const LEAST: usize = 10;
/// How many of the first diagnostics are shown.
const SHOWN: usize = 5;

/// The first diagnostic of each selected unit that did not parse.
#[derive(Default)]
pub(super) struct Unparsed(Vec<String>);

impl Unparsed {
    pub fn observe(&mut self, kind: PlanGapKind, shard: &Shard) {
        if kind == PlanGapKind::Unparsed {
            self.0.push(shard.outcome.message.clone());
        }
    }

    /// If they are at least [`LEAST`] and more than half of the `selected` units: the two
    /// counts, and the most frequent texts, each with the number of its units and with the
    /// least of its places.
    pub fn too_many(&self, selected: usize) -> Option<String> {
        let n = self.0.len();
        if n < LEAST || n <= selected / 2 {
            return None;
        }
        let mut texts = BTreeMap::<&str, (usize, Option<&str>)>::new();
        for message in &self.0 {
            let (place, text) = split_place(message);
            let (units, least) = texts.entry(text).or_insert((0, place));
            *units += 1;
            *least = (*least).min(place);
        }
        let mut texts: Vec<_> = texts.into_iter().collect();
        texts.sort_by_key(|&(text, (units, _))| (Reverse(units), text));
        let mut said = format!(
            "{n} of {selected} selected units did not parse, more than half, so nothing is \
             judged: look for a wrong set-up, as a missing include path or a wrong standard. \
             The most frequent first diagnostics:"
        );
        for (text, (units, place)) in texts.into_iter().take(SHOWN) {
            let place = place.map_or_else(String::new, |place| format!(" (at {place})"));
            let _ = write!(said, "\n  {units} unit(s): {text}{place}");
        }
        Some(said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unparsed(n: usize) -> Unparsed {
        Unparsed((0..n).map(|i| format!("{i}.cpp:1:1: why")).collect())
    }

    #[test]
    fn wp1028_more_than_half_and_at_least_ten_are_too_many() {
        for (n, selected, ends) in [
            (9, 9, false),
            (10, 10, true),
            (10, 19, true),
            (10, 20, false),
            (11, 21, true),
            (11, 22, false),
            (0, 0, false),
        ] {
            assert_eq!(unparsed(n).too_many(selected).is_some(), ends, "{n} of {selected}");
        }
    }

    /// The same text at two places is one diagnostic. A text can have no place.
    #[test]
    fn wp1028_the_five_most_frequent_texts_are_told() {
        let mut all = Vec::new();
        for (text, units) in [("a: b", 2), ("c", 4), ("d", 1), ("e", 1), ("f", 1), ("g", 1)] {
            all.extend((0..units).map(|i| format!("/s/{}.cpp:7:{i}: {text}", units - i)));
        }
        all.extend(["bad flag".to_owned(), "bad flag".to_owned(), "bad flag".to_owned()]);
        let said = Unparsed(all).too_many(13).unwrap();
        assert!(said.starts_with("13 of 13 selected units did not parse, "), "{said}");
        let lines: Vec<_> = said.lines().skip(1).collect();
        assert_eq!(
            lines,
            [
                "  4 unit(s): c (at /s/1.cpp:7:3)",
                "  3 unit(s): bad flag",
                "  2 unit(s): a: b (at /s/1.cpp:7:1)",
                "  1 unit(s): d (at /s/1.cpp:7:0)",
                "  1 unit(s): e (at /s/1.cpp:7:0)",
            ]
        );
    }
}

//! Cover: a declared dependent token that an observer compared mapped with
//! no row of its own (`spec/digest.md` §8.2, `spec/verify.md` §9.4,
//! `spec/landed/edits/WP-154.md` §6.7 and its WP-294 section).
//!
//! Each verify shard lists, per declared token, the entries whose name the
//! walk compared mapped, with their rows and their homes (section 39,
//! `token_homes`). An entry with rows is **vouched** in its observer: every
//! row binds a renamed subject (else the name is not compared mapped and
//! the holder differs). An entry with no row is **covered** when another
//! observer of the run, whose state is `verified`, vouches an entry of the
//! same token whose homes include every home of this one: the same unit
//! key, the same digest, the same ordinal. The covered entry must be
//! `complete` and have a home. Nothing else covers: an entry with no row
//! that is not covered is **not instantiated**, and its token is residue
//! `not_instantiated` (`spec/edits.md` §8.4): the edit is written, the
//! state is `verified_with_residue`, and the site is listed.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::token_homes::TokenHomes;
use slip_model::token_use::Home;

/// One observer's `token_homes` and whether its state is `verified`.
#[derive(Clone, Copy, Debug)]
pub struct Observed<'a> {
    pub verified: bool,
    pub tokens: &'a [TokenHomes],
}

/// The fold of one declared token over the run (counts are observers).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenCover {
    /// Index into `Declared.tokens`.
    pub token: u64,
    /// Observers that compared the token mapped.
    pub read: u64,
    /// Observers in which every entry has rows.
    pub vouched: u64,
    /// Observers in which every entry has rows or is covered, and one is
    /// covered.
    pub covered: u64,
    /// Observers with an entry that has no row and is not covered: given
    /// as indices into the slice [`cover`] was given, ascending.
    pub not_instantiated: Vec<usize>,
}

/// Per token, each verified observer with the homes of its entries that
/// have rows.
type Vouching<'a> = BTreeMap<u64, Vec<(usize, Vec<&'a [Home]>)>>;

/// The cover of every token some observer compared mapped, ascending by
/// token (the module's rule).
pub fn cover(observers: &[Observed<'_>]) -> Vec<TokenCover> {
    // Per token: the vouched homes of each verified observer.
    let mut vouching: Vouching<'_> = BTreeMap::new();
    for (i, o) in observers.iter().enumerate() {
        if !o.verified {
            continue;
        }
        for t in o.tokens {
            let homes: Vec<&[Home]> =
                t.entries.iter().filter(|e| e.rows > 0).map(|e| e.homes.as_slice()).collect();
            if !homes.is_empty() {
                vouching.entry(t.token).or_default().push((i, homes));
            }
        }
    }
    let mut out: BTreeMap<u64, TokenCover> = BTreeMap::new();
    for (i, o) in observers.iter().enumerate() {
        for t in o.tokens {
            let c = out
                .entry(t.token)
                .or_insert_with(|| TokenCover { token: t.token, ..TokenCover::default() });
            c.read += 1;
            let (mut covered, mut uncovered) = (0u64, false);
            for e in t.entries.iter().filter(|e| e.rows == 0) {
                let mine: BTreeSet<&Home> = e.homes.iter().collect();
                let by_another = e.complete
                    && !mine.is_empty()
                    && vouching.get(&t.token).is_some_and(|list| {
                        list.iter().any(|(a, entries)| {
                            *a != i
                                && entries.iter().any(|h| {
                                    let theirs: BTreeSet<&Home> = h.iter().collect();
                                    mine.is_subset(&theirs)
                                })
                        })
                    });
                if by_another {
                    covered += 1;
                } else {
                    uncovered = true;
                }
            }
            if uncovered {
                c.not_instantiated.push(i);
            } else if covered > 0 {
                c.covered += 1;
            } else {
                c.vouched += 1;
            }
        }
    }
    out.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::Digest;
    use slip_model::token_homes::EntryHomes;

    fn d(b: u8) -> Digest {
        Digest([b; 32])
    }

    fn home(k: u8, g: u8, ordinal: u64) -> Home {
        Home { key: d(k), digest: d(g), ordinal }
    }

    fn entry(rows: u64, complete: bool, homes: Vec<Home>) -> EntryHomes {
        EntryHomes { rows, complete, homes }
    }

    fn token(token: u64, entries: Vec<EntryHomes>) -> Vec<TokenHomes> {
        vec![TokenHomes { token, entries }]
    }

    #[test]
    fn a_rowless_entry_is_covered_by_another_verified_observer_with_its_homes() {
        let a = token(0, vec![entry(1, true, vec![home(1, 2, 0), home(3, 4, 0)])]);
        let b = token(0, vec![entry(0, true, vec![home(1, 2, 0)])]);
        let got = cover(&[
            Observed { verified: true, tokens: &a },
            Observed { verified: true, tokens: &b },
        ]);
        assert_eq!(
            got,
            vec![TokenCover {
                token: 0,
                read: 2,
                vouched: 1,
                covered: 1,
                not_instantiated: Vec::new()
            }]
        );
    }

    #[test]
    fn no_cover_without_the_same_key_digest_and_ordinal() {
        let b = token(0, vec![entry(0, true, vec![home(1, 2, 0)])]);
        for theirs in [home(9, 2, 0), home(1, 9, 0), home(1, 2, 1)] {
            let a = token(0, vec![entry(1, true, vec![theirs])]);
            let got = cover(&[
                Observed { verified: true, tokens: &a },
                Observed { verified: true, tokens: &b },
            ]);
            assert_eq!(got[0].not_instantiated, vec![1], "{theirs:?}");
        }
    }

    #[test]
    fn no_cover_from_an_observer_not_verified_from_itself_or_from_rows_of_none() {
        let b = token(0, vec![entry(0, true, vec![home(1, 2, 0)])]);
        let a = token(0, vec![entry(1, true, vec![home(1, 2, 0)])]);
        let got = cover(&[
            Observed { verified: false, tokens: &a },
            Observed { verified: true, tokens: &b },
        ]);
        assert_eq!(got[0].not_instantiated, vec![1]);
        // Another rowless copy covers nothing.
        let a = token(0, vec![entry(0, true, vec![home(1, 2, 0)])]);
        let got = cover(&[
            Observed { verified: true, tokens: &a },
            Observed { verified: true, tokens: &b },
        ]);
        assert_eq!(got[0].not_instantiated, vec![0, 1]);
        // An observer's own vouched entry does not cover its rowless one.
        let ab = token(
            0,
            vec![entry(1, true, vec![home(1, 2, 0)]), entry(0, true, vec![home(1, 2, 0)])],
        );
        let got = cover(&[Observed { verified: true, tokens: &ab }]);
        assert_eq!(got[0].not_instantiated, vec![0]);
    }

    #[test]
    fn an_incomplete_or_homeless_entry_is_never_covered() {
        let a = token(0, vec![entry(1, true, vec![home(1, 2, 0)])]);
        for b in [
            token(0, vec![entry(0, false, vec![home(1, 2, 0)])]),
            token(0, vec![entry(0, true, Vec::new())]),
        ] {
            let got = cover(&[
                Observed { verified: true, tokens: &a },
                Observed { verified: true, tokens: &b },
            ]);
            assert_eq!(got[0].not_instantiated, vec![1]);
        }
    }

    #[test]
    fn every_home_must_be_covered_by_one_entry() {
        let b = token(0, vec![entry(0, true, vec![home(1, 2, 0), home(3, 4, 0)])]);
        let a = token(
            0,
            vec![entry(1, true, vec![home(1, 2, 0)]), entry(1, true, vec![home(3, 4, 0)])],
        );
        let got = cover(&[
            Observed { verified: true, tokens: &a },
            Observed { verified: true, tokens: &b },
        ]);
        assert_eq!(got[0].not_instantiated, vec![1]);
    }
}

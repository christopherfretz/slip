//! What became of a written token, read from Kiln's forward record
//! (`PpRecord::fates`, KM-1; design macro-sites §1.1, §1.2, §5 KM-1).
//!
//! A written token (file text, argument text, a replacement list) reaches
//! the parser zero or more times. Kiln lists every copy's *fate*: delivered
//! to the parser at a location, stringized into a made string, pasted into a
//! made token, dropped, invoked as a macro's name or punctuation, consumed by
//! a directive, or unrecorded where its walk is not exact. Unless an
//! `Unrecorded` is listed the list is closed (Kiln's F1): every location the
//! parser received from the token is exactly one `Delivered` of it.
//!
//! This module only reads that list: it decides no token boundary and
//! re-derives no expansion structure. [`Account`] is one token's list,
//! grouped; [`reaches_nothing`] follows made tokens to say whether any copy
//! reached anyone; [`argument_runs`] groups the written tokens of each macro
//! argument in kept files into runs of tokens that satisfy a predicate.

use slip_kiln::Unit;
use slip_kiln::kiln::pp::{DefIx, ExpIx, Fate, PpRecord, SpelledIn};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};

/// Bound on the made tokens followed from one written token
/// ([`reaches_nothing`]): a `#` or `##` result fed to another `#` or `##`.
const MAX_MADE: usize = 64;

/// Why the copies of a written token cannot all be the parser's names
/// (design macro-sites §1.2 (P)), in the order a refusal names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Block {
    /// `##` joined it into another token (`Fate::Pasted`; only a pasted
    /// argument's first or last token, Kiln's F3).
    Pasted,
    /// It became a macro's name, or an invocation's punctuation, on
    /// pre-expansion or rescan (`Fate::Invoked`).
    Invoked,
    /// A directive consumed it (`Fate::Directive`).
    Directive,
    /// Kiln's walk is not exact here: the list is not closed
    /// (`Fate::Unrecorded`, or no fates record at all).
    Unrecorded,
}

/// Every fate of one written token in one observer, grouped
/// ([`PpRecord::fates`]). Each entry keeps the expansion Kiln gives it (a
/// replacement-list token's expansion of its definition; `None` for file and
/// argument text).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Account {
    /// `Delivered { at }`: the locations the parser received.
    pub delivered: Vec<(Option<ExpIx>, Loc)>,
    /// `Stringized { made }`: the strings made from it.
    pub stringized: Vec<(Option<ExpIx>, Loc)>,
    /// `Pasted { made }`: the tokens made from it by `##`.
    pub pasted: Vec<(Option<ExpIx>, Loc)>,
    /// `Dropped`: copies substituted nowhere.
    pub dropped: usize,
    /// `Invoked`: copies that were an invocation's name or punctuation.
    pub invoked: usize,
    /// `Directive`: copies a directive consumed.
    pub directive: usize,
    /// An `Unrecorded` was listed, or the observer has no record: the list is
    /// not closed.
    pub unrecorded: bool,
}

impl Account {
    /// The fates of the token written at `at` (its spelling location). With
    /// no record the account is [`Account::unrecorded`].
    pub(crate) fn of(pp: Option<&PpRecord>, sm: &SourceManager, at: Loc) -> Account {
        let Some(pp) = pp else {
            return Account { unrecorded: true, ..Account::default() };
        };
        let mut a = Account::default();
        for (exp, fate) in pp.fates(sm, at) {
            match fate {
                Fate::Delivered { at } => a.delivered.push((exp, at)),
                Fate::Stringized { made } => a.stringized.push((exp, made)),
                Fate::Pasted { made } => a.pasted.push((exp, made)),
                Fate::Dropped { .. } => a.dropped += 1,
                Fate::Invoked { .. } => a.invoked += 1,
                Fate::Directive { .. } => a.directive += 1,
                Fate::Unrecorded => a.unrecorded = true,
            }
        }
        a
    }

    /// The first [`Block`] of the list, in [`Block`]'s order.
    pub(crate) fn block(&self) -> Option<Block> {
        if !self.pasted.is_empty() {
            Some(Block::Pasted)
        } else if self.invoked > 0 {
            Some(Block::Invoked)
        } else if self.directive > 0 {
            Some(Block::Directive)
        } else if self.unrecorded {
            Some(Block::Unrecorded)
        } else {
            None
        }
    }

    /// Stringized and otherwise only dropped: no copy reaches the parser as
    /// a token, and at least one reaches a string (design macro-sites §6 A3,
    /// `m4.rq.t1.stringize_only_runs`).
    pub(crate) fn stringize_only(&self) -> bool {
        !self.stringized.is_empty() && self.delivered.is_empty() && self.block().is_none()
    }
}

/// The definition whose `#` made the string at `made` (a
/// [`Fate::Stringized`] location), read from Kiln's made-token record.
pub(crate) fn stringizer(pp: &PpRecord, sm: &SourceManager, made: Loc) -> Option<DefIx> {
    let exp = pp.made(sm, made)?.exp?;
    Some(pp.exp(exp).def)
}

/// Whether the `##` that made the token at `made` (a [`Fate::Pasted`] location) joined the
/// argument token written at `at` to one before it. A path before the name is then no
/// token (`visit##T`), and behind it nothing changes (`T##Class`).
pub(crate) fn joined(pp: &PpRecord, sm: &SourceManager, made: Loc, at: Loc) -> bool {
    let behind = pp.made(sm, made).and_then(|made| made.operands.get(1..)).unwrap_or_default();
    behind.iter().any(|&operand| pp.spelled_in(sm, operand) == SpelledIn::Arg(at))
}

/// Whether no copy of the token written at `at` reaches the parser or a
/// directive: it has fates, each is `Dropped`, or a made token (`#`, `##`)
/// whose own fates (`PpRecord::fates_of_made`) reach nothing in turn. An
/// `Unrecorded`, an `Invoked` or a `Directive` fate is an answer this does
/// not give: `false`.
pub(crate) fn reaches_nothing(pp: &PpRecord, sm: &SourceManager, at: Loc) -> bool {
    let mut made: Vec<Loc> = Vec::new();
    let mut any = false;
    for (_, fate) in pp.fates(sm, at) {
        any = true;
        match fate {
            Fate::Dropped { .. } => {}
            Fate::Stringized { made: m } | Fate::Pasted { made: m } => made.push(m),
            Fate::Delivered { .. }
            | Fate::Invoked { .. }
            | Fate::Directive { .. }
            | Fate::Unrecorded => return false,
        }
    }
    any && made_reach_nothing(pp, sm, made)
}

/// Whether the made tokens `made`, and what is made of them, reach nothing,
/// as [`reaches_nothing`] asks of a written one.
pub(crate) fn made_reach_nothing(pp: &PpRecord, sm: &SourceManager, mut made: Vec<Loc>) -> bool {
    let mut followed = 0;
    while let Some(m) = made.pop() {
        followed += 1;
        if followed > MAX_MADE {
            return false;
        }
        let mut seen = false;
        for fate in pp.fates_of_made(sm, m) {
            seen = true;
            match fate {
                Fate::Dropped { .. } => {}
                Fate::Stringized { made: m2 } | Fate::Pasted { made: m2 } => made.push(m2),
                Fate::Delivered { .. }
                | Fate::Invoked { .. }
                | Fate::Directive { .. }
                | Fate::Unrecorded => return false,
            }
        }
        if !seen {
            return false;
        }
    }
    true
}

/// The runs of each macro argument's written tokens in a file `keep`
/// accepts: maximal sequences of consecutive tokens of one argument (as
/// Kiln lists them, `PpRecord::args`) that each satisfy `pred`, as `(file,
/// lo, hi)` from the first token's offset to the end of the last. A token
/// that is not written in a file (an argument of an invocation inside a
/// macro) belongs to no run; a run nested in another (an invocation written
/// inside an argument) is reported once, as the outer run.
pub(crate) fn argument_runs(
    unit: &Unit<'_>,
    mut keep: impl FnMut(FileId) -> bool,
    mut pred: impl FnMut(Loc) -> bool,
) -> Vec<(FileId, u32, u32)> {
    let Some(pp) = unit.pp_record() else { return Vec::new() };
    let sm = unit.sm();
    let mut memo: std::collections::HashMap<Loc, bool> = std::collections::HashMap::new();
    let mut runs: Vec<(FileId, u32, u32)> = Vec::new();
    for e in 0..pp.exps().len() {
        for arg in pp.args(ExpIx::from_index(e)) {
            let mut cur: Option<(FileId, u32, Loc)> = None;
            let close = |cur: &mut Option<(FileId, u32, Loc)>, runs: &mut Vec<_>| {
                if let Some((file, lo, last)) = cur.take()
                    && let Some(end) = unit.token_end(last)
                    && let Some((f, hi)) = sm.offset_of(end)
                    && f == file
                    && lo < hi
                {
                    runs.push((file, lo, hi));
                }
            };
            for &t in arg.toks {
                let written = if t.is_macro() { None } else { sm.offset_of(t) };
                let Some((file, off)) = written.filter(|&(f, _)| keep(f)) else {
                    close(&mut cur, &mut runs);
                    continue;
                };
                let ok = *memo.entry(t).or_insert_with(|| pred(t));
                if !ok {
                    close(&mut cur, &mut runs);
                    continue;
                }
                match &mut cur {
                    Some((f, _, last)) if *f == file => *last = t,
                    _ => {
                        close(&mut cur, &mut runs);
                        cur = Some((file, off, t));
                    }
                }
            }
            close(&mut cur, &mut runs);
        }
    }
    runs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(b.2.cmp(&a.2)));
    let mut kept: Vec<(FileId, u32, u32)> = Vec::new();
    for r in runs {
        if kept.last().is_some_and(|k| k.0 == r.0 && k.1 <= r.1 && r.2 <= k.2) {
            continue;
        }
        kept.push(r);
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::{Account, Block};
    use slip_kiln::kiln::source::Loc;

    /// The (P) causes in refusal order: each alone is its own block, and the
    /// first listed wins (`Pasted`, `Invoked`, `Directive`, `Unrecorded`).
    /// `Directive` and `Unrecorded` on a name's own tokens have no compiling
    /// case (WP-374), so their order is pinned here.
    #[test]
    fn rq_t1_account_block_order() {
        let at = Loc::from_raw(1);
        let pasted = Account { pasted: vec![(None, at)], ..Account::default() };
        let invoked = Account { invoked: 1, ..Account::default() };
        let directive = Account { directive: 1, ..Account::default() };
        let unrecorded = Account { unrecorded: true, ..Account::default() };
        assert_eq!(pasted.block(), Some(Block::Pasted));
        assert_eq!(invoked.block(), Some(Block::Invoked));
        assert_eq!(directive.block(), Some(Block::Directive));
        assert_eq!(unrecorded.block(), Some(Block::Unrecorded));
        let all = Account {
            pasted: vec![(None, at)],
            invoked: 1,
            directive: 1,
            unrecorded: true,
            ..Account::default()
        };
        assert_eq!(all.block(), Some(Block::Pasted));
        let late = Account { directive: 1, unrecorded: true, ..Account::default() };
        assert_eq!(late.block(), Some(Block::Directive));
        let clear = Account { delivered: vec![(None, at)], dropped: 2, ..Account::default() };
        assert_eq!(clear.block(), None);
    }

    /// `stringize_only_runs`: stringized, nothing delivered, no block;
    /// dropped copies allowed.
    #[test]
    fn rq_t1_account_stringize_only() {
        let at = Loc::from_raw(1);
        let s = Account { stringized: vec![(None, at)], dropped: 1, ..Account::default() };
        assert!(s.stringize_only());
        assert!(!Account { delivered: vec![(None, at)], ..s.clone() }.stringize_only());
        assert!(!Account { unrecorded: true, ..s.clone() }.stringize_only());
        assert!(!Account { directive: 1, ..s.clone() }.stringize_only());
        assert!(!Account { dropped: 1, ..Account::default() }.stringize_only());
    }
}

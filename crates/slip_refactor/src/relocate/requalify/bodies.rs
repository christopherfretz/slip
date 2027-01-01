//! Names written in a macro's replacement list (tier 2; `spec/migrate.md`
//! §11.8, `spec/landed/migrate/WP-373.md`; design macro-sites §1.2, §1.4,
//! package B1).
//!
//! A token of a replacement list reaches the parser once per expansion of its
//! definition, possibly forwarded through further invocations, stringized,
//! pasted or dropped on the way. Every row of one name whose whole written
//! range is the same replacement-list bytes is a landing of one tier-2 site
//! (`Row::landing`, `Row::body`); the landings are combined like a tier-1
//! site's, always at rung 3 ([`super::landings::combine`]). Before a site's
//! `replace` is written, this module reads Kiln's forward record of every body
//! token of the site, `PpRecord::fates` (Kiln WP-4967), and checks the lemma's
//! conditions (design macro-sites §1.2) on every landing in this observer:
//!
//! - **(C)** every `Delivered` landing of an identifier of the name is a row of
//!   this name at this site (a component of a landing), else `use_unrecorded`:
//!   a declaring use, a use the parser read as part of another name, a use no
//!   row records (in the judged search no refusal for a whole name, WP-897);
//! - **(P)** no landing is `Pasted` (`pasted`), `Invoked` (`invoked`),
//!   consumed by a directive (`directive_use`) or `Unrecorded`
//!   (`record_gap`); an empty list for a token of an expanded definition is a
//!   record gap too;
//! - **(S)** a `Stringized` landing is admitted only in an expansion where the
//!   name also has a delivered landing that is a row of this name (the
//!   amended K8 rule; the string then changes by the respelled name, G-str);
//!   else `stringized_only`.
//!
//! Slip reads the fates and compares locations; it decides no token boundary
//! and derives no expansion structure. The site's tokens are Kiln's body
//! tokens `toks` of the definition (`PpRecord::written_range`'s `Place::Body`).
//! A definition read again from the same bytes (a header without a guard
//! included twice) is another `DefIx` with the same name token: its
//! expansions are landings of the same bytes, so its tokens' fates are read
//! too.

use std::collections::{BTreeSet, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::lex::TokKind;
use slip_kiln::kiln::pp::{DefIx, ExpIx, Fate};
use slip_kiln::kiln::source::{FileId, Loc};
use slip_model::edits::{MacroSite, Reason};

use super::rows::BodyKey;

/// Why a tier-2 site's `replace` is refused by its tokens' fates (design
/// macro-sites §1.4, §8), in the order a refusal names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Cause {
    /// A landing joined by `##` (`refuse(pasted)`).
    Pasted,
    /// A landing is the name or punctuation of an invocation, on
    /// pre-expansion or rescan.
    Invoked,
    /// A landing is consumed by a directive (`#if`, `#include`, `_Pragma`).
    DirectiveUse,
    /// The record is not closed for a token (`Unrecorded`, no fate, a
    /// definition whose tokens Kiln does not give).
    RecordGap,
    /// (C): a delivered landing that is no row of this name at this site.
    UseUnrecorded,
    /// (S): a stringized landing in an expansion where the name is not
    /// delivered as a row of this name.
    StringizedOnly,
}

impl Cause {
    /// The cause's name, in notes and counters (`m4.rq.t2.<cause>`).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Cause::Pasted => "pasted",
            Cause::Invoked => "invoked",
            Cause::DirectiveUse => "directive_use",
            Cause::RecordGap => "record_gap",
            Cause::UseUnrecorded => "use_unrecorded",
            Cause::StringizedOnly => "stringized_only",
        }
    }

    /// The refusal's reason: `pasted` for a paste, else `macro_body` (§8).
    pub(crate) fn reason(self) -> Reason {
        match self {
            Cause::Pasted => Reason::Pasted,
            _ => Reason::MacroBody,
        }
    }
}

/// One body token of a site and every fate Kiln gives for it.
#[derive(Clone, Debug)]
pub(crate) struct TokenFates {
    /// An identifier (a component of the name), not a `::`.
    pub(crate) ident: bool,
    pub(crate) fates: Vec<(Option<ExpIx>, Fate)>,
}

/// The verdict on one site's fates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Judged {
    /// Every cause that refuses the site; empty when it may be written.
    pub(crate) causes: BTreeSet<Cause>,
    /// The locations of the strings an admitted stringized landing made.
    pub(crate) stringized: BTreeSet<Loc>,
}

/// (C), (P) and (S) over the fates of a site's tokens (module docs).
/// `rows`: the locations the parser received for the components of the
/// site's landings in this observer.
pub(crate) fn judge(tokens: &[TokenFates], rows: &HashSet<Loc>) -> Judged {
    let mut out = Judged::default();
    // The expansions in which the name is delivered as a row of this name.
    let delivered: HashSet<Option<ExpIx>> = tokens
        .iter()
        .filter(|t| t.ident)
        .flat_map(|t| &t.fates)
        .filter_map(|&(e, f)| match f {
            Fate::Delivered { at } if rows.contains(&at) => Some(e),
            _ => None,
        })
        .collect();
    for t in tokens {
        if t.fates.is_empty() {
            out.causes.insert(Cause::RecordGap);
        }
        for &(e, f) in &t.fates {
            match f {
                Fate::Delivered { at } => {
                    if t.ident && !rows.contains(&at) {
                        out.causes.insert(Cause::UseUnrecorded);
                    }
                }
                Fate::Stringized { made } => {
                    if e.is_some() && delivered.contains(&e) {
                        out.stringized.insert(made);
                    } else {
                        out.causes.insert(Cause::StringizedOnly);
                    }
                }
                Fate::Pasted { .. } => {
                    out.causes.insert(Cause::Pasted);
                }
                Fate::Invoked { .. } => {
                    out.causes.insert(Cause::Invoked);
                }
                Fate::Directive { .. } => {
                    out.causes.insert(Cause::DirectiveUse);
                }
                Fate::Unrecorded => {
                    out.causes.insert(Cause::RecordGap);
                }
                Fate::Dropped { .. } => {}
            }
        }
    }
    out
}

/// Kiln's fates of every body token of the sites `keys` (one site's bytes:
/// its definitions and their tokens), each definition read again from the
/// same bytes included. `Err(RecordGap)` when the record is not there or a
/// definition's tokens are not the ones the site names.
pub(crate) fn site_fates(
    unit: &Unit<'_>,
    keys: &BTreeSet<BodyKey>,
) -> Result<Vec<TokenFates>, Cause> {
    let pp = unit.pp_record().ok_or(Cause::RecordGap)?;
    let sm = unit.sm();
    let mut defs: BTreeSet<(DefIx, (u32, u32))> = BTreeSet::new();
    for k in keys {
        let base = &pp.def(k.def).def;
        let at = sm.offset_of(base.span().lo).ok_or(Cause::RecordGap)?;
        let toks: Vec<_> = base.body().map(|t| sm.offset_of(t.span.lo)).collect();
        for d in pp.defs() {
            if d.def.name() != base.name() || sm.offset_of(d.def.span().lo) != Some(at) {
                continue;
            }
            let ix = pp.def_of(&d.def).ok_or(Cause::RecordGap)?;
            // The same bytes give the same tokens: Kiln's, compared, not assumed.
            if !d.def.body().map(|t| sm.offset_of(t.span.lo)).eq(toks.iter().copied()) {
                return Err(Cause::RecordGap);
            }
            defs.insert((ix, k.toks));
        }
        defs.insert((k.def, k.toks));
    }
    let mut out = Vec::new();
    for (def, (lo, hi)) in defs {
        let body = &pp.def(def).def;
        for k in lo..=hi {
            let tok = body.body().nth(k as usize).ok_or(Cause::RecordGap)?;
            out.push(TokenFates {
                ident: matches!(tok.kind, TokKind::Identifier(_)),
                fates: pp.fates(sm, tok.span.lo).collect(),
            });
        }
    }
    Ok(out)
}

/// The name token of the `#define` of `def`, which lies in `file`: the
/// `MacroSite` of a claim in its replacement list (`spec/edits.md` §4.2;
/// design macro-sites §1.4), read from Kiln's definition.
pub(crate) fn define_site(unit: &Unit<'_>, def: DefIx, file: FileId) -> Option<MacroSite> {
    let name = unit.pp_record()?.def(def).def.span();
    let sm = unit.sm();
    let (f, lo) = sm.offset_of(name.lo)?;
    let (g, hi) = sm.offset_of(name.hi)?;
    let text = sm.text(f).as_bytes().get(lo as usize..hi as usize)?;
    (f == file && g == file).then(|| MacroSite { name_start: u64::from(lo), name: text.to_vec() })
}

/// The names of the macros whose `#` made the strings `made` (the claim's
/// `stringized <macro>` notes).
pub(crate) fn stringizers(unit: &Unit<'_>, made: &BTreeSet<Loc>) -> BTreeSet<Vec<u8>> {
    let Some(pp) = unit.pp_record() else { return BTreeSet::new() };
    let sm = unit.sm();
    let symbols = unit.ast().symbols();
    made.iter()
        .filter_map(|&m| {
            let e = pp.made(sm, m)?.exp?;
            let name = symbols.as_str(pp.def(pp.exp(e).def).def.name());
            Some(name.as_bytes().to_vec())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(n: u32) -> Loc {
        Loc::default().with_offset(n)
    }

    fn ident(fates: Vec<(Option<ExpIx>, Fate)>) -> TokenFates {
        TokenFates { ident: true, fates }
    }

    // (C), (P) and (S), one fate at a time (design macro-sites §1.2, §1.4).
    #[test]
    fn rq_t2_judge_each_fate() {
        let e1 = Some(ExpIx::from_index(1));
        let e2 = Some(ExpIx::from_index(2));
        let rows: HashSet<Loc> = [loc(10), loc(20)].into_iter().collect();
        let d = |n| Fate::Delivered { at: loc(n) };
        let causes = |t: Vec<TokenFates>| judge(&t, &rows).causes.into_iter().collect::<Vec<_>>();
        // Every landing a row: nothing refuses.
        assert_eq!(causes(vec![ident(vec![(e1, d(10)), (e2, d(20))])]), []);
        // (C): a delivered landing that is no row.
        assert_eq!(causes(vec![ident(vec![(e1, d(10)), (e2, d(30))])]), [Cause::UseUnrecorded]);
        // A `::` delivered anywhere is not (C)'s.
        let colons = TokenFates { ident: false, fates: vec![(e2, d(31))] };
        assert_eq!(causes(vec![ident(vec![(e1, d(10))]), colons]), []);
        // (P).
        for (f, c) in [
            (Fate::Pasted { made: loc(5) }, Cause::Pasted),
            (Fate::Invoked { exp: ExpIx::from_index(2) }, Cause::Invoked),
            (Fate::Directive { exp: e2 }, Cause::DirectiveUse),
            (Fate::Unrecorded, Cause::RecordGap),
        ] {
            assert_eq!(causes(vec![ident(vec![(e1, d(10)), (e2, f)])]), [c]);
        }
        // Dropped: nothing.
        let dropped = Fate::Dropped { exp: ExpIx::from_index(2), arg: None };
        assert_eq!(causes(vec![ident(vec![(e1, d(10)), (e2, dropped)])]), []);
        // No fate at all for a token of the site: a gap.
        assert_eq!(causes(vec![ident(Vec::new())]), [Cause::RecordGap]);
        // (S): stringized beside a delivered row in the same expansion.
        let s = |n| Fate::Stringized { made: loc(n) };
        let j = judge(&[ident(vec![(e1, d(10)), (e1, s(40))])], &rows);
        assert!(j.causes.is_empty() && j.stringized == [loc(40)].into_iter().collect());
        // Stringized only in its expansion, whatever another expansion does.
        assert_eq!(causes(vec![ident(vec![(e1, d(10)), (e2, s(41))])]), [Cause::StringizedOnly]);
        // A delivered landing that is no row does not admit a string either.
        assert_eq!(
            causes(vec![ident(vec![(e2, d(30)), (e2, s(41))])]),
            [Cause::UseUnrecorded, Cause::StringizedOnly]
        );
    }
}

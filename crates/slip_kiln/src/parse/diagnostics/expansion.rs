//! Diagnostic records outlive the source manager. Keep Kiln's physical
//! invocation bounds and stringization origins until the driver returns.
use super::{Kind, Site};
use kiln_diag::{DiagRecord, PhysicalLoc, PrimaryRange, SiteLoc, TokenSite, token_site};
use kiln_driver::front_end::FrontEnd;
use kiln_source::FileId;
use slip_model::FileRef;
use std::collections::HashMap;

type Point = (FileId, u32);

struct Stringization {
    begin: TokenSite,
    end: TokenSite,
    tokens: Vec<u32>,
}

#[derive(Default)]
pub(in crate::parse) struct Expansions {
    ends: HashMap<Point, u32>,
    strings: HashMap<Point, Vec<Stringization>>,
}

pub(super) fn invocation(caret: &TokenSite) -> Option<&PhysicalLoc> {
    caret.outermost_expansion().or(match &caret.loc {
        SiteLoc::Known(at) => Some(at),
        _ => None,
    })
}

impl Expansions {
    pub(in crate::parse) fn collect(fe: &FrontEnd<'_, '_>) -> Self {
        let mut index = Self::default();
        let Some(pp) = fe.pp.record() else { return index };
        let sm = fe.sm;
        for exp in pp.exps() {
            // Only an invocation actually written in the buffer can
            // delimit an argument write. The closing ')' is exclusive. A
            // macro without arguments ends where it begins, and so does an
            // invocation whose end is in another file or differs between
            // two readings: it has a place and delimits nothing.
            if let Some((file, lo)) = sm.offset_of(exp.name) {
                let end = sm.offset_of(exp.end).filter(|end| end.0 == file && lo < end.1);
                let hi = end.map_or(lo, |end| end.1);
                index
                    .ends
                    .entry((file, lo))
                    .and_modify(|end| {
                        if *end != hi {
                            *end = lo;
                        }
                    })
                    .or_insert(hi);
            }
        }
        for loc in pp.mades() {
            if let Some(operands) = pp.stringized_tokens(sm, loc)
                && let Some(made) = pp.made(sm, loc)
            {
                let begin = token_site(sm, made.from.lo);
                let Some(at) = begin.outermost_expansion() else { continue };
                let key = (at.file, at.offset);
                let Some(&hi) = index.ends.get(&key) else { continue };
                let tokens = operands
                    .filter_map(|(token, _)| {
                        let site = token_site(sm, token);
                        let p = site.spelled_at()?;
                        (p.file == key.0 && (key.1..hi).contains(&p.offset)).then_some(p.offset)
                    })
                    .collect();
                index.strings.entry(key).or_default().push(Stringization {
                    begin,
                    end: token_site(sm, made.from.hi),
                    tokens,
                });
            }
        }
        index
    }

    pub(super) fn append(
        &self,
        record: &DiagRecord,
        at: &PhysicalLoc,
        file: &FileRef,
        sites: &mut Vec<Site>,
    ) {
        let key = (at.file, at.offset);
        let Some(&hi) = self.ends.get(&key) else { return };
        if u64::from(hi) >= file.size {
            return;
        }
        sites.push(Site { file: file.clone(), lo: at.offset, hi, kind: Kind::Expansion });
        if hi == at.offset {
            return;
        }
        let PrimaryRange::Range { begin, end } = &record.range else { return };
        let (Some(lo), Some(hi)) = (begin.spelled_at(), end.spelled_at()) else { return };
        if begin.expansions != record.caret.expansions || end.expansions != begin.expansions {
            return;
        }
        for s in self.strings.get(&key).into_iter().flatten() {
            let (Some(a), Some(b)) = (s.begin.spelled_at(), s.end.spelled_at()) else { continue };
            if s.begin.expansions == begin.expansions
                && s.end.expansions == end.expansions
                && lo.file == a.file
                && a.file == b.file
                && b.file == hi.file
                && lo.offset <= a.offset
                && a.offset < b.offset
                && b.offset <= hi.offset
            {
                for &offset in &s.tokens {
                    sites.push(Site {
                        file: file.clone(),
                        lo: offset,
                        hi: offset,
                        kind: Kind::StringizedToken,
                    });
                }
            }
        }
    }
}

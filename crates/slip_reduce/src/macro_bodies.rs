//! WP-773: the owned macro bodies that spell the migration root, joined over every
//! command's facts (kinds 23, 25, 33 and 36). It adds nothing to the fold's result.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use slip_model::Digest;
use slip_model::migrate::{
    BeforeName, FACT_KIND_MACRO_NAMES, FACT_KIND_MACRO_OPENINGS, FACT_KIND_READING,
    FACT_KIND_UNCOVERED, FactRow, MacroNameEntry, MacroNamesFact, MacroOpeningFate,
    MacroOpeningUse, ReadingFact, StayReason, UncoveredCause, UncoveredFact, UncoveredRange,
};

use crate::fold::{FoldContext, FoldRule};
use crate::survey::intersect_uncovered_ranges;

/// One definition: its file, the range of the directive, and the macro's name.
pub type Definition = (Vec<u8>, u64, u64, Vec<u8>);

/// A token of a replacement list that spells the root's last component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootToken {
    pub before: BeforeName,
    /// Some command opens the root with it.
    pub opens_root: bool,
    /// Some command delivers it, and no command does anything else with it.
    delivered: bool,
    /// Some command pastes, stringizes, drops or does not account for it.
    unsettled: bool,
}

/// What every command says of one definition. A body with no such token is here too
/// when its expansions name something under the root: an edit can write the root there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RootBody {
    pub tokens: BTreeMap<(u64, u64), RootToken>,
    /// How many commands expand it.
    pub commands: u64,
    /// The units under the root that its expansions name.
    pub referents: BTreeSet<Digest>,
    /// The openings of the root that its expansions write, by file and offset.
    pub openings: BTreeSet<(Vec<u8>, u64)>,
    /// Some expansion names the root or something under it.
    named: bool,
    /// Some command's observations can be incomplete: it reads the file twice, and
    /// kind 23 has the first definition only.
    partial: bool,
}

/// Whether a token is the root's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Names {
    /// It names something else.
    Other,
    Possibly,
    Root,
}

impl RootBody {
    /// Whether the token at `at` names the root.
    pub fn names(&self, at: (u64, u64)) -> Names {
        let Some(token) = self.tokens.get(&at) else { return Names::Possibly };
        if token.opens_root {
            return Names::Root;
        }
        let told_apart = self.commands > 0
            && !self.named
            && !self.partial
            && token.delivered
            && !token.unsettled;
        match token.before {
            // The parser got the token, and no name under the root came of it.
            _ if told_apart => Names::Other,
            BeforeName::Start | BeforeName::Global => Names::Root,
            BeforeName::Unclear => Names::Possibly,
            // `alias::legacy::f()`: an expansion names the root, and no other token can.
            BeforeName::Other
                if self.named && self.tokens.values().all(|t| t.before == BeforeName::Other) =>
            {
                Names::Possibly
            }
            BeforeName::Other => Names::Other,
        }
    }
}

/// The joined facts of a run's unchanged sources.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacroBodies {
    pub bodies: BTreeMap<Definition, RootBody>,
    /// The ranges that every command which reads the file skips.
    skipped: BTreeMap<Vec<u8>, Vec<UncoveredRange>>,
}

impl MacroBodies {
    /// How many outermost groups every command skips, and how many of them hold both a
    /// `define` and `name`. Their replacement lists are not recorded.
    pub fn skipped_groups(&self, name: &[u8]) -> (u64, u64) {
        let (mut all, mut with_name) = (0, 0);
        for ranges in self.skipped.values() {
            let mut end = 0;
            let mut ranges: Vec<_> = ranges.iter().collect();
            ranges.sort_unstable_by_key(|r| (r.lo, std::cmp::Reverse(r.hi)));
            for range in ranges {
                if range.hi <= end {
                    continue;
                }
                end = range.hi;
                all += 1;
                let holds = |text: &[u8]| range.tokens.iter().any(|t| t == text);
                with_name += u64::from(holds(b"define") && holds(name));
            }
        }
        (all, with_name)
    }
}

/// Where the caller finds the joined facts after the fold.
#[derive(Clone, Debug, Default)]
pub struct MacroBodiesHandle(Arc<Mutex<Option<MacroBodies>>>);

impl MacroBodiesHandle {
    pub fn take(&self) -> Option<MacroBodies> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// The rows of the blob being read, which arrive one by one.
#[derive(Debug, Default)]
struct Blob {
    file: Vec<u8>,
    multiplicity: u64,
    macros: Vec<MacroNameEntry>,
    uses: Vec<MacroOpeningUse>,
    reading: ReadingFact,
}

/// The [`FoldRule`] that joins the facts. It holds nothing.
#[derive(Debug, Default)]
pub struct MacroBodiesCollector {
    handle: MacroBodiesHandle,
    state: MacroBodies,
    blob: Blob,
}

impl MacroBodiesCollector {
    pub fn new(handle: MacroBodiesHandle) -> Self {
        MacroBodiesCollector { handle, ..Self::default() }
    }

    fn close_blob(&mut self) {
        let blob = std::mem::take(&mut self.blob);
        for m in blob.macros {
            if m.is_readonly {
                continue;
            }
            let key = (blob.file.clone(), m.def_lo, m.def_hi, m.name);
            let body = self.state.bodies.entry(key).or_default();
            let mut expanded = m.expansion_count > 0;
            for t in m.body_tokens {
                let token = body.tokens.entry((t.lo, t.hi)).or_insert(RootToken {
                    before: t.before,
                    opens_root: false,
                    delivered: false,
                    unsettled: false,
                });
                let first = blob.uses.partition_point(|u| (u.lo, u.hi) < (t.lo, t.hi));
                let here = |u: &&MacroOpeningUse| (u.lo, u.hi) == (t.lo, t.hi);
                for u in blob.uses[first..].iter().take_while(here) {
                    match &u.fate {
                        MacroOpeningFate::Unused => {}
                        MacroOpeningFate::Root { file, offset } => {
                            (expanded, token.opens_root) = (true, true);
                            body.openings.insert((file.clone(), *offset));
                        }
                        MacroOpeningFate::OtherRole => (expanded, token.delivered) = (true, true),
                        MacroOpeningFate::Unrecorded => token.unsettled = true,
                        _ => (expanded, token.unsettled) = (true, true),
                    }
                }
            }
            if expanded {
                body.commands += blob.multiplicity;
            }
            let lexed = blob.reading.instances.iter().filter(|r| r.lexes(m.def_lo, m.def_hi));
            body.partial |= lexed.count() > 1;
            body.named |= !m.expansions.is_empty();
            body.referents.extend(m.expansions.into_iter().flat_map(|e| e.referents));
        }
    }
}

impl FoldRule for MacroBodiesCollector {
    fn name(&self) -> &'static str {
        "macro-bodies"
    }

    fn fact_kinds(&self) -> &[u64] {
        &[FACT_KIND_MACRO_NAMES, FACT_KIND_UNCOVERED, FACT_KIND_READING, FACT_KIND_MACRO_OPENINGS]
    }

    fn reset(&mut self) {
        (self.state, self.blob) = Default::default();
    }

    fn ingest(
        &mut self,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        multiplicity: u64,
    ) -> Result<(), String> {
        // A blob is one command's rows for one file, ascending by kind. Kind 23 opens
        // the group that kinds 33 and 36 complete.
        if self.blob.file != file || kind == FACT_KIND_MACRO_NAMES {
            self.close_blob();
            self.blob = Blob { file: file.to_vec(), multiplicity, ..Blob::default() };
        }
        match kind {
            FACT_KIND_MACRO_NAMES => {
                self.blob.macros =
                    MacroNamesFact::from_bytes(payload).map_err(|e| e.to_string())?.macros;
            }
            FACT_KIND_READING => {
                self.blob.reading = ReadingFact::from_bytes(payload).map_err(|e| e.to_string())?;
            }
            FACT_KIND_MACRO_OPENINGS => {
                self.blob.uses = MacroOpeningUse::read_row(payload).map_err(|e| e.to_string())?;
            }
            FACT_KIND_UNCOVERED => {
                let mut ranges =
                    UncoveredFact::from_bytes(payload).map_err(|e| e.to_string())?.ranges;
                ranges.retain(|r| r.cause == UncoveredCause::SkippedGroup);
                match self.state.skipped.get_mut(file) {
                    None => {
                        self.state.skipped.insert(file.to_vec(), ranges);
                    }
                    Some(seen) => *seen = intersect_uncovered_ranges(seen, &ranges),
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn step_stay(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        Ok(Vec::new())
    }

    fn finish_root(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        self.close_blob();
        let state = std::mem::take(&mut self.state);
        *self.handle.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(state);
        Ok(Vec::new())
    }
}

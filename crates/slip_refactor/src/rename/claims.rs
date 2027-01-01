//! Claims before §4.3's join: one derivation per name token the parser
//! saw, located by `slip_kiln::sites` (`spec/edits.md` §2.2, §2.3, §4.2).
//!
//! A derivation is one span Kiln gave, with one stance. Two written
//! entries of one span (a name the table records in two roles) are one
//! derivation: their subjects are united and, for a `replace`, two
//! different spelled keys make it a literal. Derivations of different
//! spans that land on one range of a file (an argument substituted
//! twice, a header included twice) stay apart and become claims of one
//! vote each, which `Edits::normalise` joins (§4.3). The piece of a
//! `replace` is decided over all derivations of its range ("The
//! pieces", §9.3): all spelled with one key, `spelled(K, new)`;
//! anything else, `literal(new)`.
//!
//! Nothing here computes a range: every range is a `Located` answer of
//! `Sites::name_token` for a span Kiln gave, of `Sites::body_token` for a
//! reference in a macro's body ([`super::bodies`]), or `[0, 0)` of the main
//! file where `sites` gives none (§4.2).

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::source::{FileId, Loc, Span};
use slip_kiln::sites::{Located, Reason as SiteReason, Sites};
use slip_model::FileRef;
use slip_model::edits::{
    Claim, Instance, KeyId, MacroSite, PASTED_NOTE, Piece, Place, Reason, Report, Severity, Stance,
    tiers,
};

use super::bodies;
use super::pastes::{self, Note};

/// How a replacement is written (§9.3 "The pieces").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Written {
    /// `literal(new)`: a declaration's name, or a token whose
    /// derivations have different origins.
    Literal,
    /// `spelled(K, new)`, `K` the key id of the referent's origin.
    Spelled(KeyId),
    /// `dependent(new, old)`: a dependent name (§9.4), which the
    /// verification compares with the old name mapped
    /// (`spec/landed/edits/WP-154.md`, `spec/digest.md` §8.2).
    Dependent,
}

impl Written {
    /// Two derivations of one token: one key stays spelled, a dependent
    /// name stays dependent, anything else is a literal.
    fn join(self, other: Written) -> Written {
        if self == other { self } else { Written::Literal }
    }
}

/// One derivation.
#[derive(Debug)]
pub(super) struct Derivation {
    /// The range; `None` is `[0, 0)` of the main file.
    pub(super) at: Option<(FileId, u64, u64)>,
    pub(super) stance: Stance,
    pub(super) written: Option<Written>,
    pub(super) subjects: BTreeSet<KeyId>,
    pub(super) reason: Reason,
    pub(super) tier: u64,
    pub(super) macro_site: Option<MacroSite>,
}

/// The derivations of a run, by the span Kiln gave and the stance.
#[derive(Debug)]
pub(crate) struct Claims {
    pub(super) old: Vec<u8>,
    new: Vec<u8>,
    pub(super) derivations: BTreeMap<(u32, u32, Stance), Derivation>,
    /// Instances (§4.5) of the claim of a span: placed at its range by
    /// [`Claims::finish`], dropped if the span has no claim with a range.
    instances: Vec<((u32, u32), Instance)>,
    /// Reports (§4.5) attached to the claim of a span (WP-152: naming the
    /// specialisation and declaration found for `captured_at_instance`).
    reports: Vec<((u32, u32), Report)>,
    /// The notes of each refused site in a macro's body, by its range
    /// ([`Claims::prove_bodies`]).
    pub(super) body_notes: BTreeMap<(FileId, u64, u64), Vec<Vec<u8>>>,
    /// What [`Claims::note_pastes`] says, each with a place of its own.
    notes: Vec<Note>,
    /// The ranges it says a copy of is pasted.
    pasted: BTreeSet<(FileId, u64, u64)>,
}

/// What [`Claims::finish`] gives: the files, the claims, the instances and
/// the reports, each with its file an index of the files.
pub(crate) type Finished = (Vec<FileRef>, Vec<Claim>, Vec<Instance>, Vec<Report>);

impl Claims {
    /// No derivation yet; `old` is the spelling `sites` checks a name
    /// token against, `new` the text of every piece.
    pub fn new(old: &[u8], new: &[u8]) -> Claims {
        Claims {
            old: old.to_vec(),
            new: new.to_vec(),
            derivations: BTreeMap::new(),
            instances: Vec::new(),
            reports: Vec::new(),
            body_notes: BTreeMap::new(),
            notes: Vec::new(),
            pasted: BTreeSet::new(),
        }
    }

    /// `instance` is evidence of the claim of the name token `name`; its
    /// place is set to the claim's range.
    pub fn instance(&mut self, name: Span, instance: Instance) {
        self.instances.push(((name.lo.to_raw(), name.hi.to_raw()), instance));
    }

    /// `report` explains the claim of the name token `name`; its place is
    /// set to the claim's range when the span has one.
    pub fn report(&mut self, name: Span, report: Report) {
        self.reports.push(((name.lo.to_raw(), name.hi.to_raw()), report));
    }

    /// The name token `name` denotes `subjects` and becomes the new name,
    /// written as `written` says; a `refuse` with `sites`' reason when it
    /// cannot be edited. In a macro's body it is a `replace` that
    /// [`Claims::prove_bodies`] has still to prove.
    pub fn replace(
        &mut self,
        sites: &Sites<'_, '_>,
        name: Span,
        subjects: &[KeyId],
        written: Written,
    ) {
        match sites.name_token(name, &self.old) {
            Located::At { file, lo, hi, tier, macro_site } => self.add(
                name,
                Derivation {
                    at: Some((file, lo, hi)),
                    stance: Stance::Replace,
                    written: Some(written),
                    subjects: subjects.iter().copied().collect(),
                    reason: Reason::None,
                    tier,
                    macro_site,
                },
            ),
            Located::Refused { reason, tier, at, macro_site } => {
                let body = (reason == SiteReason::MacroBody)
                    .then(|| {
                        let stance = Stance::Replace;
                        bodies::derivation(sites, name, &self.old, stance, Some(written), subjects)
                    })
                    .flatten();
                let refused = || Derivation {
                    at,
                    stance: Stance::Refuse,
                    written: None,
                    subjects: subjects.iter().copied().collect(),
                    reason: reason.wire(),
                    tier,
                    macro_site,
                };
                self.add(name, body.unwrap_or_else(refused));
            }
        }
    }

    /// The name token `name` denotes something that is not a subject.
    /// Dropped when it cannot be located (nothing would be edited there). In
    /// a macro's body it is a `keep` too, for another observer can read a
    /// subject there and replace it (§5.4).
    pub fn keep(&mut self, sites: &Sites<'_, '_>, name: Span) {
        self.located_only(sites, name, Stance::Keep);
        if let Some(d) = bodies::derivation(sites, name, &self.old, Stance::Keep, None, &[]) {
            self.add(name, d);
        }
    }

    /// The name token `name` may denote a subject; this observer cannot
    /// tell. Dropped when it cannot be located.
    pub fn unresolved(&mut self, sites: &Sites<'_, '_>, name: Span) {
        self.located_only(sites, name, Stance::Unresolved);
    }

    /// The name token `name` would have to change and cannot, for
    /// `reason` (one of §4.2's that `sites` does not give: `mixed_set`,
    /// `mixed_instances`). Its range is the token's when `sites` locates
    /// it, else the range of `sites`' own refusal.
    pub fn refuse(
        &mut self,
        sites: &Sites<'_, '_>,
        name: Span,
        subjects: &[KeyId],
        reason: Reason,
    ) {
        let (at, tier, macro_site) = match sites.name_token(name, &self.old) {
            Located::At { file, lo, hi, tier, macro_site } => {
                (Some((file, lo, hi)), tier, macro_site)
            }
            Located::Refused { tier, at, macro_site, .. } => (at, tier, macro_site),
        };
        self.add(
            name,
            Derivation {
                at,
                stance: Stance::Refuse,
                written: None,
                subjects: subjects.iter().copied().collect(),
                reason,
                tier,
                macro_site,
            },
        );
    }

    fn located_only(&mut self, sites: &Sites<'_, '_>, name: Span, stance: Stance) {
        if let Located::At { file, lo, hi, tier, macro_site } = sites.name_token(name, &self.old) {
            self.add(
                name,
                Derivation {
                    at: Some((file, lo, hi)),
                    stance,
                    written: None,
                    subjects: BTreeSet::new(),
                    reason: Reason::None,
                    tier,
                    macro_site,
                },
            );
        }
    }

    /// Says what `##` makes of the names claimed (§2.2, "An argument also
    /// stringised or pasted"): of an argument that is edited and that a macro
    /// also pastes, which stays an edit, and of a name that is refused because
    /// a macro pasted it. Asked when every claim is made: two edited arguments
    /// may be pasted into one token.
    pub fn note_pastes(&mut self, unit: &Unit<'_>) {
        let mut edited = pastes::Arguments::new();
        for (&(lo, _, stance), d) in &self.derivations {
            let name = Loc::from_raw(lo);
            if stance == Stance::Refuse && d.reason == Reason::Pasted {
                self.notes.extend(pastes::of_name(unit, name));
            } else if stance == Stance::Replace && d.tier == tiers::T1 {
                edited.extend(pastes::argument(unit, name).zip(d.at));
            }
        }
        // A list that is included more than once is one text with a use in
        // each: the edit is of them all.
        let edited = pastes::in_every_inclusion(unit, edited);
        let arguments: BTreeSet<Loc> = edited.keys().copied().collect();
        let new = String::from_utf8_lossy(&self.new);
        for (&argument, &at) in &edited {
            let notes = pastes::of_argument(unit, argument, &arguments, &new);
            if !notes.is_empty() {
                self.pasted.insert(at);
            }
            self.notes.extend(notes);
        }
    }

    /// Records `d` for span `name`, or joins it to the derivation of that
    /// span with that stance.
    pub(super) fn add(&mut self, name: Span, d: Derivation) {
        let key = (name.lo.to_raw(), name.hi.to_raw(), d.stance);
        match self.derivations.get_mut(&key) {
            None => {
                self.derivations.insert(key, d);
            }
            Some(have) => {
                have.subjects.extend(d.subjects);
                have.written = match (have.written, d.written) {
                    (Some(a), Some(b)) => Some(a.join(b)),
                    (a, b) => a.or(b),
                };
                have.reason = match (have.reason, d.reason) {
                    (Reason::None, r) | (r, Reason::None) => r,
                    (a, b) => a.min(b),
                };
            }
        }
    }

    /// The claims, one vote each, and the files they name (in `FileId`
    /// order; `Edits::normalise` sorts them by path). `files` gives the
    /// `FileRef` of a buffer; `main` is the main file, the file of a
    /// refusal `sites` gives no range for.
    ///
    /// # Errors
    ///
    /// A claim in a buffer `files` does not know.
    pub fn finish(
        self,
        files: &dyn Fn(FileId) -> Option<FileRef>,
        main: FileId,
    ) -> Result<Finished, String> {
        // The piece of each replaced range, over all its derivations.
        let mut pieces: BTreeMap<(FileId, u64, u64), Written> = BTreeMap::new();
        for d in self.derivations.values() {
            if let (Stance::Replace, Some(at), Some(w)) = (d.stance, d.at, d.written) {
                pieces.entry(at).and_modify(|have| *have = have.join(w)).or_insert(w);
            }
        }
        // The located range of each span's claims.
        let mut claimed: BTreeMap<(u32, u32), (FileId, u64, u64)> = BTreeMap::new();
        for (&(lo, hi, _), d) in &self.derivations {
            if let Some(at) = d.at.filter(|a| a.1 < a.2) {
                claimed.entry((lo, hi)).or_insert(at);
            }
        }
        let mut index: BTreeMap<FileId, u64> = BTreeMap::new();
        let mut refs: Vec<FileRef> = Vec::new();
        let mut claims = Vec::with_capacity(self.derivations.len());
        let mut index_of = |file: FileId| -> Result<u64, String> {
            if let Some(&i) = index.get(&file) {
                return Ok(i);
            }
            let r = files(file).ok_or_else(|| {
                format!("a claim lies in buffer {} that is not one of the inputs", file.index())
            })?;
            refs.push(r);
            let i = (refs.len() - 1) as u64;
            index.insert(file, i);
            Ok(i)
        };
        for d in self.derivations.into_values() {
            let (file, lo, hi) = d.at.unwrap_or((main, 0, 0));
            let i = index_of(file)?;
            let pieces = match (d.stance, pieces.get(&(file, lo, hi))) {
                (Stance::Replace, Some(Written::Spelled(key))) => {
                    vec![Piece::Spelled { key: *key, text: self.new.clone() }]
                }
                (Stance::Replace, Some(Written::Dependent)) => {
                    vec![Piece::Dependent { text: self.new.clone(), was: self.old.clone() }]
                }
                (Stance::Replace, _) => vec![Piece::Literal(self.new.clone())],
                _ => Vec::new(),
            };
            let notes = match (d.stance, d.tier, d.at) {
                (Stance::Refuse, tiers::T2, Some(at)) => self.body_notes.get(&at).cloned(),
                (Stance::Replace, _, Some(at)) if self.pasted.contains(&at) => {
                    Some(vec![PASTED_NOTE.to_vec()])
                }
                _ => None,
            };
            claims.push(Claim {
                file: i,
                lo,
                hi,
                stance: d.stance,
                pieces,
                subjects: d.subjects.into_iter().collect(),
                reason: d.reason,
                tiers: d.tier,
                macro_site: d.macro_site,
                votes: 1,
                notes: notes.unwrap_or_default(),
            });
        }
        let mut noted = Vec::with_capacity(self.notes.len());
        for (at, message) in self.notes {
            let place = match at {
                Some((file, lo, hi)) => Some(Place { file: index_of(file)?, lo, hi }),
                None => None,
            };
            noted.push(Report { place, severity: Severity::Note, message, attached: false });
        }
        // Every range below is a claim's, so its file is indexed.
        let place = |at: (FileId, u64, u64)| {
            index.get(&at.0).map(|&file| Place { file, lo: at.1, hi: at.2 })
        };
        let instances = self
            .instances
            .into_iter()
            .filter_map(|(span, i)| Some(Instance { place: place(*claimed.get(&span)?)?, ..i }))
            .collect();
        let reports = self
            .reports
            .into_iter()
            .map(|(span, r)| Report { place: claimed.get(&span).and_then(|&at| place(at)), ..r })
            .chain(noted)
            .collect();
        Ok((refs, claims, instances, reports))
    }
}

#[cfg(test)]
mod tests {
    use slip_kiln::ParseOptions;
    use slip_kiln::sites::Sites;
    use slip_kiln::tree::Tree;
    use slip_kiln::written;
    use slip_model::edits::{Reason, Stance};
    use slip_model::transform::Ownership;

    use super::Claims;

    /// §4.2: two refusals of one span with different reasons are one
    /// claim whose reason is the least number. At this pin every refusal
    /// of a run comes from `Sites::name_token`, a function of the span, so
    /// a run cannot give one span two reasons; `refuse` (for
    /// `docs/wp/WP-073.md`) can, and the join is asked directly.
    #[test]
    fn two_reasons_of_one_span_join_to_the_least() {
        let exe = std::env::current_exe().unwrap();
        let tree = Tree::new(
            exe.parent().unwrap(),
            "claims-two-reasons",
            &[("main.cpp", &b"void f();\n"[..])],
        )
        .unwrap();
        let root = tree.root().to_str().unwrap().as_bytes().to_vec();
        let ownership = Ownership { owned: vec![root], readonly: Vec::new() };
        let obs = tree.observer("main.cpp", "c++20", &[]);
        let mut o = ParseOptions::default();
        o.written = true;
        o.pp_record = true;
        let (_, r) = tree
            .parse(&obs, &o, |u| {
                let sites = Sites::new(u, &ownership);
                let name = written::decl_names(u)[0].name;
                let mut c = Claims::new(b"f", b"g");
                c.refuse(&sites, name, &[], Reason::MixedInstances);
                c.refuse(&sites, name, &[], Reason::MixedSet);
                c.refuse(&sites, name, &[], Reason::MixedInstances);
                let (_, claims, ..) =
                    c.finish(&|f| sites.file_ref(f), u.main_file().unwrap()).unwrap();
                claims.iter().map(|c| (c.stance, c.reason)).collect::<Vec<_>>()
            })
            .unwrap();
        assert_eq!(r.unwrap(), [(Stance::Refuse, Reason::MixedSet)]);
    }
}

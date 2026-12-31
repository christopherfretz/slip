//! Pass-local proposal reduction (WP-462). A reader has no vote against
//! another reader's proposal. It will judge the same image as that reader.
//! Coordinates and copies use paths in one checked base, never map indices.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use slip_model::Digest;
use slip_model::edits::{Edits, GroupMember, InsertStance, Reason, Stance, TokenRange, split_name};

use crate::groups::Ties;
use crate::pass1::kpieces;
pub use crate::records::{ISite as Insertion, KPiece as Piece, Site as Range};
use crate::records::{insert_variant, variant};

/// Which bytes are at stake. The insertion's bound token belongs to the
/// candidate, so two different anchors at one slot still compete.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Site {
    Range(Range),
    Insert(Insertion),
}

impl Site {
    // A unit joins *places*, irrespective of the pieces an observer chose.
    fn id(&self) -> Digest {
        match self {
            Self::Range(s) => variant(s, Stance::Replace, &[]),
            Self::Insert(s) => insert_variant(s, InsertStance::Insert, None, &[]),
        }
    }
}

/// Rung zero is distinct even from an edit deleting the whole range.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rung {
    Base,
    Write { pieces: Vec<Piece>, token: Option<TokenRange> },
}

impl Rung {
    /// Content only. The constant empty slot deliberately contributes
    /// no map-local allocation rank or physical place to the digest.
    pub fn content_id(&self) -> Digest {
        let (stance, token) = match self {
            Self::Base => (InsertStance::Keep, None),
            Self::Write { token, .. } => (InsertStance::Insert, *token),
        };
        // A claimed entity is no byte of the image. Two writes of one text
        // are one step, whatever the readers expect it to denote.
        let mut pieces: Vec<Piece> = Vec::new();
        for atom in self.spelling() {
            match (atom, pieces.last_mut()) {
                (Atom::Byte(b), Some(Piece::Literal(text))) => text.push(b),
                (Atom::Byte(b), _) => pieces.push(Piece::Literal(vec![b])),
                (Atom::Copy(range), _) => pieces.push(Piece::Copy(range.clone())),
            }
        }
        let slot =
            Insertion { path: Vec::new(), at: 0, side: slip_model::edits::Side::After, rank: 0 };
        insert_variant(&slot, stance, token, &pieces)
    }

    pub fn replace(pieces: Vec<Piece>) -> Self {
        Self::Write { pieces, token: None }
    }

    // Compare actual spelling before record tags or keys. Copies are
    // symbolic until layout, so compare each by its base path and bounds.
    fn spelling(&self) -> Vec<Atom<'_>> {
        let mut out = Vec::new();
        if let Self::Write { pieces, .. } = self {
            for piece in pieces {
                match piece {
                    Piece::Copy(range) => out.push(Atom::Copy(range)),
                    Piece::Literal(text)
                    | Piece::Spelled { text, .. }
                    | Piece::Identifier { text, .. }
                    | Piece::Dependent { text, .. } => {
                        out.extend(text.iter().copied().map(Atom::Byte));
                    }
                }
            }
        }
        out
    }

    /// The entities that it names at its writes.
    fn named(&self) -> impl Iterator<Item = &Digest> {
        let pieces = if let Self::Write { pieces, .. } = self { &pieces[..] } else { &[] };
        pieces.iter().filter_map(|piece| match piece {
            Piece::Spelled { key, .. } => Some(key),
            Piece::Identifier { key, .. } => key.as_ref(),
            Piece::Literal(_) | Piece::Copy(_) | Piece::Dependent { .. } => None,
        })
    }

    /// Whether it ends with a name of which it does not say what it denotes.
    fn ends_unnamed(&self) -> bool {
        let Self::Write { pieces, .. } = self else { return false };
        matches!(pieces.last(), Some(Piece::Identifier { key: None, .. }))
    }

    /// The same write without the entities.
    fn unnamed(&self) -> Self {
        let Self::Write { pieces, token } = self else { return self.clone() };
        let mut out = Vec::with_capacity(pieces.len() + 1);
        for piece in pieces {
            match piece {
                Piece::Spelled { text, .. } => {
                    let (path, name) = split_name(text.clone());
                    out.extend((!path.is_empty()).then_some(Piece::Literal(path)));
                    let name = (!name.is_empty()).then_some(name);
                    out.extend(name.map(|text| Piece::Identifier { text, key: None }));
                }
                Piece::Identifier { text, .. } => {
                    out.push(Piece::Identifier { text: text.clone(), key: None });
                }
                piece => out.push(piece.clone()),
            }
        }
        Self::Write { pieces: out, token: *token }
    }

    /// Whether both are the same edit: the same bytes, of an insertion at the same token.
    pub(crate) fn is_edit_of(&self, other: &Self) -> bool {
        let token = |rung: &Self| match rung {
            Self::Base => None,
            Self::Write { token, .. } => Some(*token),
        };
        token(self) == token(other) && self.spelling() == other.spelling()
    }

    /// What it writes, if no byte of that is copied.
    pub fn text(&self) -> Option<Vec<u8>> {
        let atoms = self.spelling().into_iter();
        let bytes = atoms.map(|atom| if let Atom::Byte(b) = atom { Some(b) } else { None });
        bytes.collect()
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Atom<'a> {
    Byte(u8),
    Copy(&'a Range),
}

/// One observer's offer. Lower ranks come first. A unit can also be
/// supplied separately via `tie` when reading atomic groups from a shard.
#[derive(Debug)]
pub struct Proposal {
    pub site: Site,
    pub rungs: Vec<(u32, Rung)>,
    pub subjects: Vec<Digest>,
    pub unit: Vec<Site>,
}

#[derive(Debug, Default)]
struct Entry {
    candidates: BTreeMap<Rung, u32>,
    /// What [`Proposals::add_late`] had for the place.
    late: BTreeMap<Rung, u32>,
    subjects: BTreeSet<Digest>,
    reasons: BTreeSet<Reason>,
}

/// Collects proposals in any observer order, keeping one copy of a rung.
#[derive(Debug, Default)]
pub struct Proposals {
    entries: BTreeMap<Site, Entry>,
    ties: Ties,
    /// Each reader is judged by what it does and not by the names that it finds.
    by_outcome: bool,
}

impl Proposals {
    /// For a run that compares what each reader does: proposals of one text that name
    /// different entities are one rung that names none (`spec/landed/migrate/WP-1055.md`
    /// §1). Without this the rung keeps the entity of the first, from which verify
    /// starts when it compares the names (`spec/landed/migrate/WP-610.md`).
    pub fn judge_by_outcome(&mut self) {
        self.by_outcome = true;
    }

    /// A qualified-name candidate can cover the same token as an
    /// opening in another command. Only the joined body decision may
    /// write those bytes. Preserve comparison points for the judge.
    pub fn reserve_definitions(&mut self, tokens: &BTreeMap<Vec<u8>, BTreeMap<u64, u64>>) {
        if tokens.is_empty() {
            return;
        }
        for (at, entry) in &mut self.entries {
            if let Site::Range(r) = at
                && let Some(spans) = tokens.get(&r.path)
                && spans.range(..r.hi).next_back().is_some_and(|(_, &hi)| hi > r.lo)
            {
                entry.candidates.clear();
                entry.late.clear();
                entry.reasons.remove(&Reason::MacroBody);
            }
        }
    }

    /// No text can be written at `at`: it keeps its own, whatever was proposed.
    pub fn withhold(&mut self, at: &Site) {
        if let Some(entry) = self.entries.get_mut(at) {
            entry.candidates.clear();
            entry.late.clear();
        }
    }

    /// In a header one reader can have the last name of `a::NAME` from a macro and
    /// offer to write `a`, and another can have it from the file and offer to write the
    /// whole name (WP-1034). A using-directive `a::B` through an alias in a moved opening gets
    /// both from one reader. No image holds both, so only the wider one is written, which each
    /// reader then judges. One that is in a unit, or that a copy of the wider one can hold,
    /// stays.
    pub fn join_qualifiers(&mut self) {
        let mut wider: Option<Range> = None;
        // Of the ranges with one start the widest is the last.
        for (at, entry) in self.entries.iter_mut().rev() {
            let Site::Range(r) = at else { continue };
            if entry.candidates.is_empty() {
                continue;
            }
            if wider.as_ref().is_some_and(|w| w.path == r.path && w.lo == r.lo) {
                if self.ties.find(&at.id()).is_none() {
                    entry.candidates.clear();
                }
            } else if entry.candidates.keys().all(|rung| rung.text().is_some()) {
                wider = Some(r.clone());
            }
        }
    }

    /// A comparison-only name consumes no bytes. Attribute it to the
    /// shared write without inventing a replacement or an unwritable rung.
    /// Real writes in this same replacement list move as one unit.
    pub fn join_body(&mut self, definition: &Site, extent: &Range) -> Vec<Range> {
        let mut comparisons = Vec::new();
        let start = Site::Range(Range { path: extent.path.clone(), lo: extent.lo, hi: extent.lo });
        for (at, entry) in self.entries.range_mut(start..) {
            let Site::Range(r) = at else { break };
            if r.path != extent.path || r.lo >= extent.hi {
                break;
            }
            if r.hi > extent.hi || at == definition {
                continue;
            }
            entry.reasons.remove(&Reason::MacroBody);
            entry.late.clear();
            if entry.candidates.is_empty() {
                comparisons.push(r.clone());
            } else {
                self.ties.union(definition.id(), at.id());
            }
        }
        comparisons
    }

    /// A primary may live in a nested namespace. The map's root claim
    /// already carries the movers of its entire subtree.
    pub fn join_primaries(
        &mut self,
        roots: &BTreeSet<Range>,
        by_key: &BTreeMap<Digest, Vec<Site>>,
    ) {
        if by_key.is_empty() {
            return;
        }
        for root in roots {
            let at = Site::Range(root.clone());
            let Some(entry) = self.entries.get(&at) else { continue };
            for key in &entry.subjects {
                for definition in by_key.get(key).into_iter().flatten() {
                    self.ties.union(definition.id(), at.id());
                }
            }
        }
    }

    pub fn add(&mut self, proposal: Proposal) {
        let Proposal { site, rungs, subjects, unit } = proposal;
        if !unit.is_empty() {
            self.tie(std::iter::once(&site).chain(&unit));
        }
        let entry = self.entries.entry(site).or_default();
        entry.subjects.extend(subjects);
        for (rank, rung) in rungs {
            entry.candidates.entry(rung).and_modify(|r| *r = (*r).min(rank)).or_insert(rank);
        }
    }

    /// Other spellings of a name that keeps its text (WP-896). They are no
    /// proposal: they have no subjects and tie nothing, and [`Self::reduce`]
    /// drops them where the place has a refusal, a write or a unit. Elsewhere
    /// they follow the base, and only a judgment leads to them.
    pub fn add_late(&mut self, site: Site, rungs: impl IntoIterator<Item = (u32, Rung)>) {
        let entry = self.entries.entry(site).or_default();
        for (rank, rung) in rungs {
            entry.late.entry(rung).and_modify(|r| *r = (*r).min(rank)).or_insert(rank);
        }
    }

    /// A reader's refusal can make another reader's keep alternatives
    /// useful even though an uncontested keep needs no speculative write.
    pub fn refused(&self, at: &Site) -> bool {
        self.entries.get(at).is_some_and(|entry| !entry.reasons.is_empty())
    }

    /// A comparison point with no proposed write. This is evidence for
    /// the judge, never a competing stance or a geometry obstacle.
    pub fn observe(&mut self, site: Site, subjects: &[Digest], reason: Reason) {
        let entry = self.entries.entry(site).or_default();
        entry.subjects.extend(subjects);
        if reason != Reason::None {
            entry.reasons.insert(reason);
        }
    }

    /// Join unit memberships across observers, including mixed insertions.
    pub fn tie<'a>(&mut self, sites: impl IntoIterator<Item = &'a Site>) {
        let ids: Vec<_> = sites
            .into_iter()
            .map(|site| {
                self.entries.entry(site.clone()).or_default();
                site.id()
            })
            .collect();
        self.ties.tie(&ids);
    }

    /// Read a validated edits section. Silent keeps do not accumulate in
    /// the table. The judge reads unchanged input independently. The pass
    /// can add further alternatives from its own records via `add`.
    pub fn add_shard(&mut self, shard: &slip_model::Shard, rank: u32) -> Result<(), String> {
        shard.validate()?;
        if let Some(edits) = &shard.edits {
            self.extend(edits, rank);
        }
        Ok(())
    }

    fn extend(&mut self, edits: &Edits, rank: u32) {
        let range = |c: &slip_model::edits::Claim| {
            Site::Range(Range {
                path: edits.files[c.file as usize].path.clone(),
                lo: c.lo,
                hi: c.hi,
            })
        };
        let insert = |c: &slip_model::edits::InsertClaim| {
            Site::Insert(Insertion {
                path: edits.files[c.file as usize].path.clone(),
                at: c.at,
                side: c.side,
                rank: c.rank,
            })
        };
        for c in &edits.claims {
            match c.stance {
                Stance::Replace => self.add(Proposal {
                    site: range(c),
                    rungs: vec![(rank, Rung::replace(kpieces(edits, &c.pieces)))],
                    subjects: c.subjects.clone(),
                    unit: Vec::new(),
                }),
                Stance::Refuse | Stance::Unresolved => {
                    self.observe(range(c), &c.subjects, c.reason);
                }
                Stance::Keep => (),
            }
        }
        for c in &edits.insertions {
            match c.stance {
                InsertStance::Insert => self.add(Proposal {
                    site: insert(c),
                    rungs: vec![(
                        rank,
                        Rung::Write { pieces: kpieces(edits, &c.pieces), token: c.token },
                    )],
                    subjects: c.subjects.clone(),
                    unit: Vec::new(),
                }),
                InsertStance::Refuse | InsertStance::Unresolved => {
                    self.observe(insert(c), &c.subjects, c.reason);
                }
                InsertStance::Keep => (),
            }
        }
        for group in &edits.groups {
            self.ties.tie(
                &group.iter().map(|&i| range(&edits.claims[i as usize]).id()).collect::<Vec<_>>(),
            );
        }
        for group in &edits.insert_groups {
            self.ties.tie(
                &group
                    .iter()
                    .map(|member| match *member {
                        GroupMember::Replace(i) => range(&edits.claims[i as usize]).id(),
                        GroupMember::Insert(i) => insert(&edits.insertions[i as usize]).id(),
                    })
                    .collect::<Vec<_>>(),
            );
        }
    }

    /// The pass ranks base independently at every site, after seeing all
    /// observations. Only independent sites may start at base by request.
    /// A unit needs a write at every member, regardless of base rank.
    pub fn reduce(mut self, base: impl Fn(&Site, &BTreeSet<Reason>) -> Base) -> Ladders {
        let mut sites = BTreeMap::new();
        let mut unwritable = BTreeMap::new();
        let mut units: BTreeMap<Digest, Vec<Site>> = BTreeMap::new();
        for (site, entry) in self.entries {
            let Entry { mut candidates, late, subjects, reasons } = entry;
            let unit = self.ties.find(&site.id());
            let kept = candidates.is_empty() && reasons.is_empty() && unit.is_none();
            let Base { rank, start } = base(&site, &reasons);
            candidates.insert(Rung::Base, rank);
            let mut rungs = ranked(candidates, self.by_outcome);
            let proposed = rungs.len();
            if kept {
                rungs.extend(ranked(late, self.by_outcome));
            }
            if let Some(id) = unit {
                units.entry(id).or_default().push(site.clone());
            }
            let (rungs, subjects) = (Arc::new(rungs), Arc::new(subjects));
            let mut ladder =
                Ladder { rungs, proposed, chosen_late: 0, subjects, reasons, unit, current: 0 };
            if unit.is_some() {
                if let Some(first) = ladder.rungs.iter().position(|(_, r)| r != &Rung::Base) {
                    ladder.current = first;
                } else {
                    unwritable.insert(site.clone(), ladder.reasons.clone());
                }
            } else if start {
                ladder.reset();
            }
            sites.insert(site, ladder);
        }
        let mut result = Ladders { sites, units, unwritable, ..Ladders::default() };
        // A unit that cannot start together stays together.
        for members in result.units.values() {
            if members.iter().any(|s| result.unwritable.contains_key(s)) {
                for site in members {
                    if let Some(ladder) = result.sites.get_mut(site) {
                        ladder.reset();
                    }
                }
            }
        }
        result.resolve_crossings();
        result
    }
}

/// By rank, then by text. Of equal texts keep the first that names its entity. If
/// another names a different one, or none, the kept one names none in a run that judges
/// by the outcome ([`Proposals::judge_by_outcome`]).
fn ranked(rungs: BTreeMap<Rung, u32>, by_outcome: bool) -> Vec<(u32, Rung)> {
    let mut rungs: Vec<_> = rungs.into_iter().map(|(rung, rank)| (rank, rung)).collect();
    rungs.sort_unstable_by(|(pa, a), (pb, b)| {
        pa.cmp(pb).then_with(|| a.spelling().cmp(&b.spelling())).then_with(|| a.cmp(b))
    });
    let mut kept: Vec<(u32, Rung)> = Vec::with_capacity(rungs.len());
    for (rank, rung) in rungs {
        let Some((_, first)) = kept.iter_mut().find(|(_, first)| first.is_edit_of(&rung)) else {
            kept.push((rank, rung));
            continue;
        };
        if !by_outcome {
            if first.ends_unnamed() && !rung.ends_unnamed() {
                *first = rung;
            }
            continue;
        }
        let others = rung.named().next().is_some() && !rung.named().eq(first.named());
        if first.named().next().is_some() && (others || rung.ends_unnamed()) {
            *first = first.unnamed();
        }
    }
    kept
}

/// Position of the implicit base rung, and whether to start on it.
#[derive(Debug)]
pub struct Base {
    pub rank: u32,
    pub start: bool,
}

/// The order is fixed for the whole pass. The cursor only moves forward
/// except for a forced return to the original bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ladder {
    /// The proposed rungs with the base among them, then the late ones. Copies of a
    /// ladder share them (WP-1050).
    rungs: Arc<Vec<(u32, Rung)>>,
    /// How many are proposed. The late rungs begin here.
    proposed: usize,
    /// How many of the last ones came by [`Ladders::choose_late`].
    chosen_late: usize,
    pub subjects: Arc<BTreeSet<Digest>>,
    pub reasons: BTreeSet<Reason>,
    pub unit: Option<Digest>,
    current: usize,
}

impl Ladder {
    /// The base and what is proposed beside it, without the late rungs.
    pub fn rungs(&self) -> &[(u32, Rung)] {
        &self.rungs[..self.proposed]
    }

    /// Only a judgment that puts a failure on the place leads to these.
    pub fn late(&self) -> &[(u32, Rung)] {
        &self.rungs[self.proposed..self.own()]
    }

    /// Whether the place is a kept name: it has late rungs only.
    pub fn is_kept(&self) -> bool {
        !self.late().is_empty() || self.current >= self.own()
    }

    /// The end of the rungs that the ladder began with.
    fn own(&self) -> usize {
        self.rungs.len() - self.chosen_late
    }

    fn base(&self) -> usize {
        self.rungs.iter().position(|(_, r)| r == &Rung::Base).expect("implicit base rung")
    }

    /// What is left after the chosen rung, the late rungs last.
    pub fn after_chosen(&self) -> impl Iterator<Item = &Rung> {
        // A rung that was put behind these was taken up at the base.
        let at = if self.current < self.own() { self.current } else { self.base() };
        self.rungs[at + 1..self.own()].iter().map(|(_, rung)| rung)
    }

    /// WP-973: whether a path is chosen, and the form after it is the last
    /// component of that path.
    pub fn goes_to_name(&self) -> bool {
        let path = self.chosen().text();
        let name = self.after_chosen().next().and_then(Rung::text);
        let name = name.filter(|name| !name.is_empty() && !name.contains(&b':'));
        path.zip(name).is_some_and(|(path, name)| {
            path.strip_suffix(name.as_slice()).is_some_and(|scope| scope.ends_with(b"::"))
        })
    }

    /// WP-1038: whether the text of the source is chosen, and a proposed form comes
    /// after it.
    pub fn goes_from_name(&self) -> bool {
        self.chosen() == &Rung::Base && self.current + 1 < self.proposed
    }

    /// WP-1038: whether a proposed form is chosen that comes after the text of the source.
    pub fn came_from_name(&self) -> bool {
        (self.base() + 1..self.proposed).contains(&self.current)
    }

    pub fn chosen(&self) -> &Rung {
        &self.rungs[self.current].1
    }

    /// Rung zero always denotes the original bytes, regardless of rank.
    pub fn number(&self) -> usize {
        if self.chosen() == &Rung::Base {
            0
        } else {
            self.rungs[..=self.current].iter().filter(|(_, r)| r != &Rung::Base).count()
        }
    }

    fn reset(&mut self) {
        self.current = self.base();
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ladders {
    /// Exactly one input shard contributes the claim for a joined body token.
    pub bodies: BTreeMap<Range, Digest>,
    /// A judge-created nomination has one contributing input. Its
    /// directive is not a declaration to withdraw with a namespace.
    pub nominations: BTreeMap<Range, Digest>,
    /// Names of directives that a step of the judge writes, with a reader that asks for it: the
    /// survey of no reader need claim the place (WP-1045).
    pub renamed: BTreeMap<Range, Digest>,
    /// Insertion slots added by a judge repair. These are run through
    /// ordinary insertion reduction and geometry on each application.
    pub(crate) repairs: BTreeSet<Insertion>,
    pub sites: BTreeMap<Site, Ladder>,
    pub units: BTreeMap<Digest, Vec<Site>>,
    /// Unit members with no proposed write, with any observer reasons.
    /// Even a tie alone (empty reasons) identifies a physical stay.
    pub unwritable: BTreeMap<Site, BTreeSet<Reason>>,
    /// Losing crossing site to the incompatible retained site.
    pub dropped: BTreeMap<Site, Site>,
}

impl Ladders {
    /// All but [`Ladders::sites`], for who keeps those in another form.
    #[must_use]
    pub fn without_sites(&self) -> Self {
        let Self { bodies, nominations, renamed, repairs, sites: _, units, unwritable, dropped } =
            self;
        Self {
            bodies: bodies.clone(),
            nominations: nominations.clone(),
            renamed: renamed.clone(),
            repairs: repairs.clone(),
            sites: BTreeMap::new(),
            units: units.clone(),
            unwritable: unwritable.clone(),
            dropped: dropped.clone(),
        }
    }

    /// Make all but the sites what `other` has.
    pub fn restore_but_sites(&mut self, other: &Self) {
        let sites = std::mem::take(&mut self.sites);
        *self = Self { sites, ..other.without_sites() };
    }

    /// A joined definition has one contributing input, even if all map
    /// shards contain that definition and many expansions of its body.
    pub fn body_claims(&self, observer: Digest) -> impl Iterator<Item = &Range> {
        self.bodies.iter().filter_map(move |(site, owner)| (*owner == observer).then_some(site))
    }

    /// Add fresh slots for one judge repair, as an atomic group if
    /// there are two halves. Existing map claims can never be replaced.
    pub fn insert_repair(
        &mut self,
        slots: &[(Insertion, TokenRange, Vec<u8>)],
        key: Digest,
    ) -> bool {
        if slots.is_empty()
            || slots.iter().any(|(s, _, _)| self.sites.contains_key(&Site::Insert(s.clone())))
        {
            return false;
        }
        let mut offers = Proposals::default();
        let sites: Vec<_> = slots.iter().map(|(s, _, _)| Site::Insert(s.clone())).collect();
        if sites.len() > 1 {
            offers.tie(&sites);
        }
        for (slot, token, text) in slots {
            self.repairs.insert(slot.clone());
            offers.add(Proposal {
                site: Site::Insert(slot.clone()),
                rungs: vec![(
                    0,
                    Rung::Write { pieces: vec![Piece::Literal(text.clone())], token: Some(*token) },
                )],
                subjects: vec![key],
                unit: vec![],
            });
        }
        let result = offers.reduce(|_, _| Base { rank: u32::MAX, start: false });
        self.sites.extend(result.sites);
        self.units.extend(result.units);
        true
    }

    /// False hands the site to repair. Never advance one member of a unit.
    /// The late rungs are for the judged engine, which goes to them by `retry`.
    pub fn advance(&mut self, site: &Site) -> bool {
        let Some(ladder) = self.sites.get_mut(site) else { return false };
        if ladder.unit.is_some()
            || self.dropped.contains_key(site)
            || ladder.current + 1 >= ladder.proposed
        {
            return false;
        }
        ladder.current += 1;
        true
    }

    /// Give a previously proposed write another comparison. An atomic
    /// group can be retried in place but cannot change one member alone.
    pub fn retry(&mut self, site: &Site, rung: &Rung) -> bool {
        let Some(ladder) = self.sites.get_mut(site) else { return false };
        if self.dropped.contains_key(site) || ladder.unit.is_some() {
            return ladder.chosen() == rung;
        }
        let Some(index) = ladder.rungs.iter().position(|(_, r)| r == rung) else { return false };
        ladder.current = index;
        true
    }

    /// [`Ladders::retry`] of a rung that the ladder need not have (WP-987). A new one
    /// goes behind all others: neither [`Ladder::late`] nor [`Ladder::after_chosen`]
    /// has it, so nothing comes to it by itself. While it is chosen the place is a
    /// kept name.
    pub fn choose_late(&mut self, site: &Site, rung: &Rung) -> bool {
        if self.retry(site, rung) {
            return true;
        }
        let Some(ladder) = self.sites.get_mut(site) else { return false };
        if self.dropped.contains_key(site) || ladder.unit.is_some() {
            return false;
        }
        let rank = ladder.rungs.iter().map(|(rank, _)| *rank).max().unwrap_or_default();
        ladder.current = ladder.rungs.len();
        Arc::make_mut(&mut ladder.rungs).push((rank, rung.clone()));
        ladder.chosen_late += 1;
        true
    }

    /// [`Ladders::retry`] of a rung that the ladder need not have (WP-1045). A new one goes
    /// right after the chosen one, so what was to come after that comes after the new one.
    pub fn choose_next(&mut self, site: &Site, rung: &Rung) -> bool {
        if self.retry(site, rung) {
            return true;
        }
        let Some(ladder) = self.sites.get_mut(site) else { return false };
        if self.dropped.contains_key(site) || ladder.unit.is_some() || ladder.is_kept() {
            return false;
        }
        let rank = ladder.rungs[ladder.current].0;
        ladder.current += 1;
        ladder.proposed += 1;
        Arc::make_mut(&mut ladder.rungs).insert(ladder.current, (rank, rung.clone()));
        true
    }

    /// Undo all joined members together. No changes to subjects or pins.
    pub fn undo(&mut self, site: &Site) {
        if let Some(id) = self.sites.get(site).and_then(|l| l.unit) {
            for member in &self.units[&id] {
                if let Some(ladder) = self.sites.get_mut(member) {
                    ladder.reset();
                }
            }
        } else if let Some(ladder) = self.sites.get_mut(site) {
            ladder.reset();
        }
    }

    /// Discard the whole tentative pass without manufacturing any pins.
    pub fn reset_all(&mut self) {
        for ladder in self.sites.values_mut() {
            ladder.reset();
        }
    }

    fn resolve_crossings(&mut self) {
        // Reserve the ranges with reachable writes, including writes
        // after a mid-ladder base. A late rung reserves nothing. Adjacent,
        // equal-ended or contained intervals never cross. An insertion is
        // a point.
        // A reference cannot displace a unit. Within each class rank
        // wins, then the least site (members are in site order).
        let mut order = Vec::new();
        for (site, ladder) in &self.sites {
            if let Some(id) = ladder.unit {
                let members = &self.units[&id];
                if members.first() == Some(site) && ladder.chosen() != &Rung::Base {
                    // A group competes once, at its weakest rank. Commit
                    // its reservations together or roll all of them back.
                    let rank = members
                        .iter()
                        .map(|s| {
                            let l = &self.sites[s];
                            l.rungs[l.current].0
                        })
                        .max();
                    if let Some(rank) = rank {
                        order.push((false, rank, site.clone()));
                    }
                }
            } else if matches!(site, Site::Range(_))
                && let Some((priority, _)) =
                    ladder.rungs()[ladder.current..].iter().find(|(_, r)| r != &Rung::Base)
            {
                order.push((true, *priority, site.clone()));
            }
        }
        order.sort_unstable();
        let mut accepted: BTreeMap<Vec<u8>, Endpoints> = BTreeMap::new();
        for (_, _, site) in order {
            let members = self.sites[&site]
                .unit
                .map_or_else(|| std::slice::from_ref(&site), |id| self.units[&id].as_slice());
            let mut conflict = None;
            for (i, member) in members.iter().enumerate() {
                let Site::Range(range) = member else { continue };
                let intervals = accepted.entry(range.path.clone()).or_default();
                if let Some(other) = intervals.crossing(range) {
                    conflict = Some((member.clone(), Site::Range(other.clone())));
                    for previous in &members[..i] {
                        if let Site::Range(r) = previous
                            && let Some(index) = accepted.get_mut(&r.path)
                        {
                            index.start.remove(&(r.lo, r.hi));
                            index.end.remove(&(r.hi, r.lo));
                        }
                    }
                    break;
                }
                intervals.start.insert((range.lo, range.hi), range.clone());
                intervals.end.insert((range.hi, range.lo), range.clone());
            }
            if let Some((member, other)) = conflict {
                self.undo(&site);
                self.dropped.insert(member, other);
            }
        }
    }
}

#[derive(Debug, Default)]
struct Endpoints {
    start: BTreeMap<(u64, u64), Range>,
    end: BTreeMap<(u64, u64), Range>,
}

impl Endpoints {
    fn crossing(&self, r: &Range) -> Option<&Range> {
        if r.lo >= r.hi {
            return None;
        }
        let inside = (r.lo + 1, 0)..(r.hi, 0);
        self.start
            .range(inside.clone())
            .find(|(_, other)| other.hi > r.hi)
            .or_else(|| self.end.range(inside).find(|(_, other)| other.lo < r.lo))
            .map(|(_, other)| other)
    }
}

#[cfg(test)]
mod tests;

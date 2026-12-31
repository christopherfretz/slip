//! Map-worker offers for one D-1 basis. The ordinary claims retain their
//! refusal and pins until the reducer has a usable candidate.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use slip_digest::spelling::Requirement;
use slip_model::edits::{Piece, Place, Stance, tiers};
use slip_model::editset::{Cause, EditSet};
use slip_model::overlay::{Obligation, Overlay, SpellingRole};
use slip_model::transform::is_file_path;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, FileRef, Observer, Shard};
use slip_reduce::ClaimAlternative;
use slip_refactor::relocate::requalify::recheck::{DefinitionSite, Failure as RecheckFailure};
use slip_refactor::relocate::requalify::{
    ExpectedBinding, JudgeAction, JudgeCertificate, JudgeRung, JudgeSite, NextRung,
};
use slip_verify::run::migration::{
    CandidateReading, CandidateSite, OrdinarySlots, PhysicalSite, SiteAnswer, SlotUse,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Candidate {
    pub rung: JudgeRung,
    pub action: JudgeAction,
    pub expected: ExpectedBinding,
    pub certified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Site {
    /// One for all sites of a file ([`Files`]).
    pub file: Arc<FileRef>,
    pub lo: u32,
    pub hi: u32,
}

/// What a reader offers at a site. Equal ones are held once ([`Bodies`]), whoever
/// offers them and wherever. Nothing writes to one: a reader whose key changes gets
/// another ([`Offers::adopt`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Body {
    pub original: Stance,
    pub start: JudgeRung,
    pub candidates: Vec<Candidate>,
}

impl Hash for Body {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.original, self.start as u8, self.candidates.len()).hash(state);
        for Candidate { rung, action, expected, certified } in &self.candidates {
            let text = match action {
                JudgeAction::Keep => None,
                JudgeAction::Replace(text) => Some(text),
            };
            (*rung as u8, text, expected.key, expected.requirement.wire(), certified).hash(state);
        }
    }
}

/// The distinct bodies.
#[derive(Clone, Default)]
struct Bodies(HashSet<Arc<Body>>);

impl Bodies {
    fn share(&mut self, mut body: Body) -> Arc<Body> {
        if let Some(held) = self.0.get(&body) {
            return Arc::clone(held);
        }
        body.candidates.shrink_to_fit();
        let body = Arc::new(body);
        self.0.insert(Arc::clone(&body));
        body
    }
}

/// The files of the sites, each with its path once.
#[derive(Clone, Default)]
struct Files(BTreeSet<Arc<FileRef>>);

impl Files {
    fn share(&mut self, file: FileRef) -> Arc<FileRef> {
        if let Some(held) = self.0.get(&file) {
            return Arc::clone(held);
        }
        let file = Arc::new(file);
        self.0.insert(Arc::clone(&file));
        file
    }
}

/// What the readers of one site offer there, in the order of the readers' ids. As
/// offers are read, the sites that the same readers offer at hold one list of them.
/// After [`Offers::withhold`] two sites whose readers are now the same may hold a list
/// each, and a site may name an equal body once per reader.
#[derive(Clone, Debug, Default)]
pub(super) struct Readings {
    readers: Arc<[Digest]>,
    bodies: Given,
}

#[derive(Clone, Debug)]
enum Given {
    /// Every reader offers this.
    One(Arc<Body>),
    /// What each reader offers, in the order of the readers.
    Each(Vec<Arc<Body>>),
}

impl Default for Given {
    fn default() -> Self {
        Self::Each(Vec::new())
    }
}

/// One change to the lists of readers of many sites: each list with what it becomes,
/// so that the sites that shared the one share the other. The key is the address of
/// the list, which its entry keeps alive.
#[derive(Default)]
struct Change(HashMap<*const Digest, [Arc<[Digest]>; 2]>);

impl Change {
    fn of(
        &mut self,
        readers: &Arc<[Digest]>,
        change: impl FnOnce() -> Arc<[Digest]>,
    ) -> Arc<[Digest]> {
        // Two empty lists need not have one address.
        let key = if readers.is_empty() { std::ptr::null() } else { readers.as_ptr() };
        let [_, changed] = self.0.entry(key).or_insert_with(|| [Arc::clone(readers), change()]);
        Arc::clone(changed)
    }
}

impl Readings {
    pub fn readers(&self) -> &[Digest] {
        &self.readers
    }

    fn body(&self, at: usize) -> &Arc<Body> {
        match &self.bodies {
            Given::One(body) => body,
            Given::Each(bodies) => &bodies[at],
        }
    }

    pub fn get(&self, reader: &Digest) -> Option<&Body> {
        Some(self.body(self.readers.binary_search(reader).ok()?))
    }

    pub fn iter(&self) -> impl Iterator<Item = (Digest, &Body)> {
        self.readers.iter().enumerate().map(|(at, &reader)| (reader, &**self.body(at)))
    }

    pub fn values(&self) -> impl Iterator<Item = &Body> {
        self.iter().map(|(_, body)| body)
    }

    /// `joins` is the change of this reader alone.
    fn insert(&mut self, reader: Digest, body: Arc<Body>, joins: &mut Change) {
        let at = match self.readers.binary_search(&reader) {
            Ok(at) => return self.set(at, body),
            Err(at) => at,
        };
        match &mut self.bodies {
            _ if self.readers.is_empty() => self.bodies = Given::One(body),
            Given::One(one) if *one == body => {}
            Given::One(one) => {
                let mut each = Vec::with_capacity(self.readers.len() + 1);
                each.resize(self.readers.len(), Arc::clone(one));
                each.insert(at, body);
                self.bodies = Given::Each(each);
            }
            Given::Each(each) => {
                each.reserve_exact(1);
                each.insert(at, body);
            }
        }
        self.readers = joins.of(&self.readers, || {
            let (before, after) = self.readers.split_at(at);
            before.iter().chain([&reader]).chain(after).copied().collect()
        });
    }

    /// Gives the reader at `at` another body.
    fn set(&mut self, at: usize, body: Arc<Body>) {
        let mut each = match std::mem::take(&mut self.bodies) {
            Given::One(one) => vec![one; self.readers.len()],
            Given::Each(each) => each,
        };
        each[at] = body;
        self.bodies = if each.iter().all(|body| *body == each[0]) {
            Given::One(each.swap_remove(0))
        } else {
            Given::Each(each)
        };
    }

    /// `leaves` is the change of these readers alone.
    fn withhold(&mut self, withheld: &BTreeSet<Digest>, leaves: &mut Change) {
        let stays = |reader: &Digest| !withheld.contains(reader);
        if let Given::Each(each) = &mut self.bodies {
            let mut readers = self.readers.iter();
            each.retain(|_| readers.next().is_some_and(stays));
        }
        self.readers =
            leaves.of(&self.readers, || self.readers.iter().copied().filter(stays).collect());
    }
}

/// An offer as [`decode`] reads it. What is kept is its [`Body`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Offer {
    pub site: Site,
    pub original: Stance,
    pub start: JudgeRung,
    pub candidates: Vec<Candidate>,
}

impl From<Offer> for Body {
    fn from(Offer { original, start, candidates, .. }: Offer) -> Self {
        Self { original, start, candidates }
    }
}

pub(crate) fn encode(sites: &[JudgeSite], next: &[NextRung]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(sites.len());
    for site in sites {
        e.bytes(&site.file.path)
            .uv(site.file.size)
            .digest(&site.file.content)
            .uv(u64::from(site.lo))
            .uv(u64::from(site.hi))
            .u8(site.original as u8)
            .u8(site.start as u8)
            .count(site.candidates.len());
        for c in &site.candidates {
            e.u8(c.rung as u8)
                .digest(&c.expected.key)
                .u8(c.expected.requirement.wire())
                .bool(c.check == JudgeCertificate::Plan);
            match &c.action {
                JudgeAction::Keep => e.u8(0),
                JudgeAction::Replace(bytes) => e.u8(1).bytes(bytes),
            };
        }
    }
    e.count(next.len());
    for rung in next {
        e.bytes(&rung.file.path)
            .uv(rung.file.size)
            .digest(&rung.file.content)
            .uv(u64::from(rung.lo))
            .uv(u64::from(rung.hi))
            .bytes(&rung.text)
            .bool(rung.late)
            .bool(rung.call_end.is_some());
        if let Some(end) = rung.call_end {
            e.uv(u64::from(end));
        }
    }
    e.into_bytes()
}

fn read_rung(d: &mut Decoder<'_>) -> Result<JudgeRung, String> {
    let rungs = [
        JudgeRung::Keep,
        JudgeRung::Reroot,
        JudgeRung::Relative,
        JudgeRung::Full,
        JudgeRung::Rooted,
    ];
    rungs
        .get(usize::from(d.u8().map_err(wire_error)?))
        .copied()
        .ok_or_else(|| "invalid judge rung".into())
}

fn read_site(d: &mut Decoder<'_>, files: &mut Files) -> Result<Site, String> {
    let path = d.bytes().map_err(wire_error)?.to_vec();
    let size = d.uv().map_err(wire_error)?;
    let content = d.digest().map_err(wire_error)?;
    let lo = u32::try_from(d.uv().map_err(wire_error)?).map_err(|_| "judge site lo exceeds u32")?;
    let hi = u32::try_from(d.uv().map_err(wire_error)?).map_err(|_| "judge site hi exceeds u32")?;
    if !is_file_path(&path) || lo >= hi || u64::from(hi) > size {
        return Err("invalid physical judge site".into());
    }
    Ok(Site { file: files.share(FileRef { path, size, content }), lo, hi })
}

fn wire_error(error: slip_model::wire::Error) -> String {
    format!("migration judge offers: {error}")
}

fn decode(
    bytes: &[u8],
    files: &mut Files,
    pasted: &mut BTreeMap<Vec<u8>, BTreeSet<u32>>,
    next: &mut BTreeMap<Site, Next>,
) -> Result<Vec<Offer>, String> {
    let mut d = Decoder::new(bytes);
    let n = d.count().map_err(wire_error)?;
    let mut offers = Vec::new();
    let mut sites = BTreeSet::new();
    for _ in 0..n {
        let site = read_site(&mut d, files)?;
        let original = match d.u8().map_err(wire_error)? {
            x if x == Stance::Keep as u8 => Stance::Keep,
            x if x == Stance::Replace as u8 => Stance::Replace,
            x if x == Stance::Refuse as u8 => Stance::Refuse,
            _ => return Err("invalid original judge stance".into()),
        };
        let start = read_rung(&mut d)?;
        let n = d.count().map_err(wire_error)?;
        if n == 0 {
            return Err("invalid physical judge site".into());
        }
        if !sites.insert(site.clone()) {
            return Err("duplicate physical judge site in one observer".into());
        }
        let mut candidates = Vec::new();
        for _ in 0..n {
            let rung = read_rung(&mut d)?;
            let key = d.digest().map_err(wire_error)?;
            let requirement = Requirement::from_wire(d.u8().map_err(wire_error)?)
                .ok_or("invalid judge candidate requirement")?;
            let certified = d.bool().map_err(wire_error)?;
            if certified && requirement == Requirement::DefinitionCandidates {
                return Err("definition candidates require a post-image answer".into());
            }
            let action = match d.u8().map_err(wire_error)? {
                0 if rung == JudgeRung::Keep => JudgeAction::Keep,
                1 if rung != JudgeRung::Keep => {
                    let text = d.bytes().map_err(wire_error)?;
                    if text.is_empty() {
                        return Err("empty judge replacement".into());
                    }
                    JudgeAction::Replace(text.to_vec())
                }
                _ => return Err("invalid judge candidate action".into()),
            };
            let expected = ExpectedBinding { key, requirement };
            if rung < start
                || candidates.last().is_some_and(|c: &Candidate| c.rung > rung)
                || candidates.first().is_some_and(|c| c.expected != expected)
            {
                return Err("judge candidates are out of ladder order".into());
            }
            candidates.push(Candidate { rung, action, expected, certified });
        }
        offers.push(Offer { site, original, start, candidates });
    }
    for _ in 0..d.count().map_err(wire_error)? {
        let site = read_site(&mut d, files)?;
        let text = d.bytes().map_err(wire_error)?;
        if text.is_empty() {
            return Err("empty judge replacement".into());
        }
        let text = text.to_vec();
        let late = d.bool().map_err(wire_error)?;
        let call_end = if d.bool().map_err(wire_error)? {
            let end = d.uv().map_err(wire_error)?;
            if end < u64::from(site.hi) || end >= site.file.size {
                return Err("invalid end of a call".into());
            }
            Some(end)
        } else {
            None
        };
        let row = next.entry(site).or_default();
        if late { &mut row.late } else { &mut row.texts }.insert(text);
        row.call_ends.extend(call_end);
    }
    while d.remaining() != 0 {
        let path = d.bytes().map_err(wire_error)?;
        if !is_file_path(path) {
            return Err("invalid paste evidence path".into());
        }
        let offsets = pasted.entry(path.to_vec()).or_default();
        for _ in 0..d.count().map_err(wire_error)? {
            let offset = u32::try_from(d.uv().map_err(wire_error)?)
                .map_err(|_| "paste offset exceeds u32")?;
            offsets.insert(offset);
        }
    }
    d.finish().map_err(wire_error)?;
    Ok(offers)
}

/// What the readers of a changed movement answer ([`Offers::recheck_definitions`]).
/// It changes no offer before [`Offers::adopt`].
pub(super) struct Rechecked {
    keys: Vec<(Site, Digest, Result<Digest, RecheckFailure>)>,
}

impl Rechecked {
    /// Why the first reader without an answer has none.
    pub fn failure(&self) -> Option<RecheckFailure> {
        self.keys.iter().find_map(|(_, _, key)| key.err())
    }
}

/// The readers without a key at a site, and why each has none.
pub(super) type Unkeyed = BTreeMap<Site, BTreeMap<Digest, RecheckFailure>>;

/// The readers without a key at a site of an image that nothing decided, each
/// with why it has none. `sites` and `answers` are in one order.
pub(super) fn unread<'a>(
    unkeyed: &Unkeyed,
    sites: impl IntoIterator<Item = &'a Site>,
    answers: &[SiteAnswer],
) -> BTreeMap<Digest, RecheckFailure> {
    let open = sites.into_iter().zip(answers).filter(|(_, a)| **a == SiteAnswer::Unobserved);
    let readers = open.filter_map(|(site, _)| unkeyed.get(site)).flatten();
    readers.map(|(&reader, &why)| (reader, why)).collect()
}

pub(super) type DefinitionKeys = Result<BTreeMap<DefinitionSite, Digest>, RecheckFailure>;

// Even a named failure belongs to this round only on identical inputs.
pub(super) fn checked_keys(
    status: slip_model::Status,
    inputs: Option<&[FileRef]>,
    original: Option<&[FileRef]>,
    answer: Option<DefinitionKeys>,
) -> DefinitionKeys {
    if status != slip_model::Status::Ok || inputs.is_none() || inputs != original {
        return Err(RecheckFailure::Unavailable);
    }
    answer.unwrap_or(Err(RecheckFailure::Unavailable))
}

#[derive(Clone, Default)]
pub(super) struct Offers {
    pasted: BTreeMap<Vec<u8>, BTreeSet<u32>>,
    arguments: BTreeSet<(Site, Digest)>,
    readers: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
    shards: BTreeMap<Digest, Digest>,
    by_site: BTreeMap<Site, Readings>,
    files: Files,
    bodies: Bodies,
    /// The definition sets that a reader has no key for in the current movement.
    /// It is not asked there, as a reader that never had a key (WP-798).
    pub unkeyed: Unkeyed,
    /// Spellings to try after a site's claim, with no binding to check.
    next: BTreeMap<Site, Next>,
}

/// What the readers say of a site with a form that has no binding to check.
#[derive(Clone, Default)]
struct Next {
    texts: BTreeSet<Vec<u8>>,
    /// Those of a name that keeps its text unless a judgment refuses it
    /// ([`NextRung::late`]).
    late: BTreeSet<Vec<u8>>,
    /// [`NextRung::call_end`]. The readers of one text can parse it in two ways.
    call_ends: BTreeSet<u64>,
}

/// What [`Offers`] holds, counted and in bytes ([`Offers::held`]). The bytes are
/// those the values ask for: no slack of a map node or of the allocator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Held {
    pub sites: u64,
    /// Pairs of a site and a reader.
    pub offers: u64,
    /// Bodies held. Two equal ones count twice where each has its own copy.
    pub bodies: u64,
    /// The rows that lead from a site and a reader to a body.
    pub row_bytes: u64,
    pub path_bytes: u64,
    pub candidate_bytes: u64,
    pub replacement_bytes: u64,
}

impl std::fmt::Display for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { sites, offers, bodies, .. } = self;
        write!(f, "judge offers: {offers} at {sites} sites, {bodies} bodies; bytes: ")?;
        let (rows, paths) = (self.row_bytes, self.path_bytes);
        write!(f, "rows {rows}, paths {paths}, candidates {}, ", self.candidate_bytes)?;
        write!(f, "replacements {}", self.replacement_bytes)
    }
}

fn bytes_of<T>(n: usize) -> u64 {
    (n * size_of::<T>()) as u64
}

impl Offers {
    pub fn held(&self) -> Held {
        let mut held = Held { sites: self.by_site.len() as u64, ..Held::default() };
        // What several share counts once, by its address.
        let mut files = HashSet::new();
        let mut path = |site: &Site| {
            let new = files.insert(Arc::as_ptr(&site.file));
            if new { site.file.path.capacity() as u64 } else { 0 }
        };
        held.path_bytes += self.by_site.keys().map(&mut path).sum::<u64>();
        held.path_bytes += self.arguments.iter().map(|(site, _)| path(site)).sum::<u64>();
        held.path_bytes += self.next.keys().map(path).sum::<u64>();
        let (mut lists, mut bodies) = (HashSet::new(), HashSet::new());
        held.row_bytes += bytes_of::<Readings>(self.by_site.len());
        for readings in self.by_site.values() {
            held.offers += readings.readers.len() as u64;
            if lists.insert(readings.readers.as_ptr()) {
                held.row_bytes += bytes_of::<Digest>(readings.readers.len());
            }
            let each = match &readings.bodies {
                Given::One(body) => std::slice::from_ref(body),
                Given::Each(each) => {
                    held.row_bytes += bytes_of::<Arc<Body>>(each.capacity());
                    each
                }
            };
            for body in each {
                if bodies.insert(Arc::as_ptr(body)) {
                    held.bodies += 1;
                    held.candidate_bytes += bytes_of::<Candidate>(body.candidates.capacity());
                    held.replacement_bytes += replacement_bytes(&body.candidates);
                }
            }
        }
        held
    }

    pub fn add_readers(&mut self, observers: &[super::UnitTrack]) {
        for observer in observers {
            for path in &observer.inputs {
                self.readers.entry(path.clone()).or_default().insert(observer.observer);
            }
        }
    }

    /// Drops the readers the publication gate froze (`withheld`): reduce
    /// reads their map shards as unparsed, so they claim nothing and have no
    /// checked shard to take an alternative from. As in the ordinary set,
    /// the other readers of a site decide it without them, and verify still
    /// reads the frozen readers' images. A withheld reader's offer left a
    /// site's alternative naming a shard reduce does not read, which it
    /// refuses (WP-250, WP-292).
    pub fn withhold(&mut self, withheld: &BTreeSet<Digest>) {
        for readers in self.readers.values_mut() {
            readers.retain(|reader| !withheld.contains(reader));
        }
        let mut leaves = Change::default();
        for offers in self.by_site.values_mut() {
            offers.withhold(withheld, &mut leaves);
        }
    }

    pub fn add(&mut self, shard: &Shard, id: Digest, raw: &[u8]) -> Result<(), String> {
        let (Some(inputs), Some(edits)) = (&shard.inputs, &shard.edits) else {
            return Err("judge offers have no map inputs or claims".into());
        };
        self.shards.insert(shard.observer, id);
        for file in inputs {
            self.readers.entry(file.path.clone()).or_default().insert(shard.observer);
        }
        let mut joins = Change::default();
        for offer in decode(raw, &mut self.files, &mut self.pasted, &mut self.next)? {
            let Ok(file) = edits.files.binary_search(&offer.site.file) else {
                return Err("a judge offer names a file outside its map claims".into());
            };
            if inputs.binary_search(&offer.site.file).is_err() {
                return Err("a judge offer names content outside its map inputs".into());
            }
            let range = (file as u64, u64::from(offer.site.lo), u64::from(offer.site.hi));
            let at = edits.claims.partition_point(|c| (c.file, c.lo, c.hi) < range);
            let mut claims =
                edits.claims[at..].iter().take_while(|c| (c.file, c.lo, c.hi) == range);
            let Some(claim) = claims.next() else { continue };
            // The mapper emits a T1 offer only for a refused argument, one that
            // is stringized or whose lookup had no answer, after checking every
            // landing. Still match the original stance and unique range against
            // this shard.
            let argument = claim.tiers == tiers::T1;
            if claim.stance != offer.original
                || (claim.tiers != tiers::T0 && !argument)
                || claims.next().is_some()
            {
                // A later claim with this site's coordinates won or added a
                // second reading. Keep ordinary agreement for that site.
                continue;
            }
            if argument {
                self.arguments.insert((offer.site.clone(), shard.observer));
            }
            let readings = self.by_site.entry(offer.site.clone()).or_default();
            readings.insert(shard.observer, self.bodies.share(offer.into()), &mut joins);
        }
        Ok(())
    }

    pub fn choices(
        &self,
        observed: &BTreeSet<Digest>,
        ordinary: &EditSet,
    ) -> (BTreeMap<Site, Choice<'_>>, u64) {
        let divergent: BTreeSet<_> = ordinary
            .refusals
            .iter()
            .filter(|r| r.cause == Cause::Divergent && r.macro_site.is_none())
            .filter_map(|r| {
                let file = ordinary.files.get(usize::try_from(r.file?).ok()?)?;
                Some((file, u32::try_from(r.lo).ok()?, u32::try_from(r.hi).ok()?))
            })
            .collect();
        let mut offered_refusals = 0;
        let choices = self
            .by_site
            .iter()
            .filter_map(|(site, offers)| {
                let readers = self.readers.get(&site.file.path)?;
                let declined = offers.values().any(|offer| offer.original == Stance::Refuse)
                    || divergent.contains(&(&*site.file, site.lo, site.hi));
                if !declined {
                    return None;
                }
                offered_refusals += 1;
                if readers.iter().any(|reader| !observed.contains(reader)) {
                    return None;
                }
                let joined = choose(readers, offers, None, &[])?;
                Some((site.clone(), Choice { joined, readers, offers, tried: Vec::new() }))
            })
            .collect();
        (choices, offered_refusals)
    }

    pub fn alternatives(
        &self,
        choices: &BTreeMap<Site, Choice<'_>>,
    ) -> BTreeMap<Digest, Vec<ClaimAlternative>> {
        let mut out: BTreeMap<Digest, Vec<ClaimAlternative>> = BTreeMap::new();
        for (site, choice) in choices {
            let replacement = match choice.joined.action {
                JudgeAction::Keep => None,
                JudgeAction::Replace(text) => Some(text.clone()),
            };
            for &observer in choice.joined.readings.keys() {
                out.entry(observer).or_default().push(ClaimAlternative {
                    shard: self.shards[&observer],
                    file: FileRef::clone(&site.file),
                    lo: u64::from(site.lo),
                    hi: u64::from(site.hi),
                    original: choice.offers.get(&observer).expect("it reads the site").original,
                    replacement: replacement.clone(),
                });
            }
        }
        out
    }
}

#[derive(Clone)]
pub(super) struct Choice<'a> {
    pub joined: Joined<'a>,
    readers: &'a BTreeSet<Digest>,
    offers: &'a Readings,
    tried: Vec<JudgeAction>,
}

impl Choice<'_> {
    /// Return whether this site still has a candidate. A diagnosis at a
    /// different site does not consume this site's current spelling.
    pub fn review(&mut self, answer: SiteAnswer) -> bool {
        if matches!(answer, SiteAnswer::Blinded | SiteAnswer::Confirmed) {
            return true;
        }
        self.tried.push(self.joined.action.clone());
        let Some(joined) = choose(self.readers, self.offers, Some(self.joined.rung), &self.tried)
        else {
            return false;
        };
        self.joined = joined;
        true
    }

    pub fn plan_certified(&self) -> bool {
        self.joined.readings.values().all(|reading| reading.certified)
    }
}

pub(super) fn place(set: &EditSet, site: &Site) -> Option<Place> {
    let file = set.files.binary_search(&site.file).ok()?;
    Some(Place { file: file as u64, lo: u64::from(site.lo), hi: u64::from(site.hi) })
}

pub(super) fn kept_spellings(
    set: &EditSet,
    choices: &BTreeMap<Site, Choice<'_>>,
    kept: &mut Vec<(Place, Digest)>,
) {
    for (site, choice) in choices {
        if choice.joined.action == &JudgeAction::Keep
            && let Some(place) = place(set, site)
            && set.kept.binary_search(&place).is_ok()
        {
            kept.extend(choice.joined.readings.values().filter_map(|candidate| {
                matches!(candidate.expected.requirement, Requirement::Role(_))
                    .then_some((place, candidate.expected.key))
            }));
        }
    }
}

// Prefix maxima of copy ends, separately for each file. The ordinary
// judge looked through every edit for each of a few declined names. A
// sweep visits every offer, including names with no change.
fn copy_ends(set: &EditSet) -> BTreeMap<u64, Vec<(u64, u64)>> {
    let mut ranges = BTreeMap::<u64, Vec<(u64, u64)>>::new();
    for p in set.edits.iter().flat_map(|e| &e.pieces) {
        if let Piece::Copy(copy) = p {
            ranges.entry(copy.file).or_default().push((copy.lo, copy.hi));
        }
    }
    for spans in ranges.values_mut() {
        spans.sort_unstable();
        let mut end = 0;
        for (_, hi) in spans {
            end = end.max(*hi);
            *hi = end;
        }
    }
    ranges
}

fn post_range(
    copies: &BTreeMap<u64, Vec<(u64, u64)>>,
    set: &EditSet,
    overlay: &Overlay,
    site: &Site,
    action: &JudgeAction,
) -> Option<(u64, u64, u64)> {
    let place = place(set, site)?;
    let file = overlay.find(&site.file.path)?;
    let record = &overlay.files[file];
    // One physical candidate must still have one landing after ordinary
    // reduction and composition.
    if copies.get(&place.file).is_some_and(|spans| {
        let stop = spans.partition_point(|&(lo, _)| lo < place.hi);
        stop > 0 && spans[stop - 1].1 > place.lo
    }) {
        return None;
    }
    let (lo, hi) = match action {
        JudgeAction::Keep => {
            set.kept.binary_search(&place).ok()?;
            record.kept_post_range(place.lo, place.hi)?
        }
        JudgeAction::Replace(text) => {
            let start = record.spans.partition_point(|s| s.pre_lo < place.lo);
            let span = record.spans[start..]
                .iter()
                .take_while(|s| s.pre_lo == place.lo)
                .find(|s| s.pre_hi == place.hi)?;
            let edit = set
                .edits
                .binary_search_by_key(&(place.file, place.lo, place.hi), |e| (e.file, e.lo, e.hi))
                .ok()?;
            if span.post_hi - span.post_lo != text.len() as u64
                || !matches!(set.edits[edit].pieces.as_slice(), [Piece::Literal(bytes)] if bytes == text)
            {
                return None;
            }
            (span.post_lo, span.post_hi)
        }
    };
    Some((file as u64, lo, hi))
}

/// Bind every provisional reading to its exact post-image slot. A candidate
/// that was swallowed by composition has no post evidence and must advance.
pub(super) fn bind(
    set: &EditSet,
    overlay: &mut Overlay,
    choices: &BTreeMap<Site, Choice<'_>>,
    ordinary_kept: &[(Place, Digest)],
) -> Vec<CandidateSite> {
    let copies = copy_ends(set);
    let ordinary_kept: BTreeSet<_> = ordinary_kept.iter().copied().collect();
    let unqualified: BTreeSet<_> = overlay.spellings.iter().copied().collect();
    let work: Vec<_> = choices
        .iter()
        .map(|(site, choice)| {
            (site, choice, post_range(&copies, set, overlay, site, choice.joined.action))
        })
        .collect();
    for (_, choice, range) in &work {
        if let Some((file, lo, hi)) = *range {
            overlay.spellings.extend(choice.joined.readings.values().map(|c| Obligation {
                file,
                lo,
                hi,
                key: c.expected.key,
            }));
        }
    }
    overlay.spellings.sort_unstable();
    overlay.spellings.dedup();
    // Many readers ask for one slot, so most of the room is not used.
    overlay.spellings.shrink_to_fit();

    let mut sites = Vec::with_capacity(work.len());
    for (site, choice, range) in work {
        let mut indices = BTreeMap::new();
        let mut readers = BTreeMap::new();
        let ordinary = range.map(|(file, lo, hi)| {
            for (&observer, candidate) in &choice.joined.readings {
                let ob = Obligation { file, lo, hi, key: candidate.expected.key };
                let index = overlay.spellings.binary_search(&ob).expect("candidate slot inserted");
                let unconditional = candidate.expected.requirement
                    != Requirement::DefinitionCandidates
                    && match choice.joined.action {
                        JudgeAction::Keep => place(set, site)
                            .is_some_and(|place| ordinary_kept.contains(&(place, ob.key))),
                        JudgeAction::Replace(_) => unqualified.contains(&ob),
                    };
                indices.insert(
                    index,
                    if unconditional { SlotUse::AlsoUnconditional } else { SlotUse::CandidateOnly },
                );
                readers.insert(observer, CandidateReading::Slot(index));
                overlay.spelling_roles.push(SpellingRole {
                    spelling: index as u64,
                    observer,
                    role: candidate.expected.requirement.wire(),
                    pre_lo: u64::from(site.lo),
                    pre_hi: u64::from(site.hi),
                    candidate_only: !unconditional,
                });
            }
            OrdinarySlots { lo, hi, indices }
        });
        // No reader states a key here (WP-793). There is no obligation then, and
        // no slot: nobody answers for the place, which says nothing of another one.
        let ordinary = ordinary.filter(|slots| !slots.indices.is_empty());
        if choice.joined.readings.is_empty() {
            let unread = CandidateReading::Answer(SiteAnswer::Unobserved);
            readers.extend(choice.offers.readers().iter().map(|&id| (id, unread)));
        }
        if ordinary.is_none() {
            readers.extend(
                choice
                    .joined
                    .readings
                    .keys()
                    .map(|&id| (id, CandidateReading::Answer(SiteAnswer::Unobserved))),
            );
        }
        sites.push(CandidateSite {
            location: PhysicalSite {
                path: site.file.path.clone(),
                lo: u64::from(site.lo),
                hi: u64::from(site.hi),
                pre_content: site.file.content,
            },
            ordinary,
            readers: Some(readers),
        });
    }
    overlay.spelling_roles.sort_unstable();
    overlay.spelling_roles.shrink_to_fit();
    sites
}

#[derive(Clone)]
pub(super) struct Joined<'a> {
    pub rung: JudgeRung,
    pub action: &'a JudgeAction,
    pub readings: BTreeMap<Digest, &'a Candidate>,
}

fn replacement_bytes(candidates: &[Candidate]) -> u64 {
    let texts = candidates.iter().map(|candidate| match &candidate.action {
        JudgeAction::Keep => 0,
        JudgeAction::Replace(text) => text.capacity() as u64,
    });
    texts.sum()
}

/// Choose from the intersection of the complete set of reader offers.
pub(super) fn choose<'a>(
    readers: &BTreeSet<Digest>,
    offers: &'a Readings,
    after: Option<JudgeRung>,
    tried: &[JudgeAction],
) -> Option<Joined<'a>> {
    // Both are in the order of the ids, each once.
    if readers.is_empty() || !readers.iter().eq(offers.readers()) {
        return None;
    }
    let action_bytes = |action: &'a JudgeAction| match action {
        JudgeAction::Keep => &[][..],
        JudgeAction::Replace(bytes) => bytes.as_slice(),
    };
    // A reader can certify the same bytes at a lower rung than another.
    // Use the highest of their required rungs for the physical action.
    offers
        .values()
        .next()?
        .candidates
        .iter()
        .filter(|c| !tried.contains(&c.action))
        .filter_map(|candidate| {
            let readings: BTreeMap<_, _> = offers
                .iter()
                .map(|(id, offer)| {
                    let reading = offer
                        .candidates
                        .iter()
                        .find(|c| c.rung >= offer.start && c.action == candidate.action)?;
                    Some((id, reading))
                })
                .collect::<Option<_>>()?;
            let rung = readings.values().map(|c| c.rung).max()?;
            after.is_none_or(|after| rung > after).then_some(Joined {
                rung,
                action: &candidate.action,
                readings,
            })
        })
        .min_by(|a, b| {
            a.rung.cmp(&b.rung).then_with(|| action_bytes(a.action).cmp(action_bytes(b.action)))
        })
}

// WP-463. The map has already checked each offer against its claim and
// original binding. Any reader may supply a spelling. All readers with
// a binding test that spelling against their own key and written role.
impl Site {
    pub(super) fn physical(&self) -> slip_reduce::ladder::Site {
        slip_reduce::ladder::Site::Range(slip_reduce::ladder::Range {
            path: self.file.path.clone(),
            lo: self.lo.into(),
            hi: self.hi.into(),
        })
    }
}

/// A reader, and the sites of its definition sets.
pub(super) type Asked<'a> = (&'a Observer, BTreeSet<DefinitionSite>);

impl Offers {
    pub(super) fn propose(&self, proposals: &mut slip_reduce::ladder::Proposals) {
        use slip_reduce::ladder::{Piece as Part, Proposal, Rung};
        for (site, Next { texts, late, .. }) in &self.next {
            let rank = 1 + JudgeRung::Rooted as u32;
            let rung = |text: &Vec<u8>| (rank, Rung::replace(vec![Part::Literal(text.clone())]));
            proposals.add(Proposal {
                site: site.physical(),
                rungs: texts.iter().chain(late).map(rung).collect(),
                subjects: Vec::new(),
                unit: Vec::new(),
            });
        }
        for (site, readers) in &self.by_site {
            let pasted = self
                .pasted
                .get(&site.file.path)
                .is_some_and(|offsets| offsets.range(site.lo..site.hi).next().is_some());
            // A path names one entity, so it is no cure where two readers bound two.
            let mut keys =
                readers.values().filter_map(|o| Some(o.candidates.first()?.expected.key));
            let first = keys.next();
            let agreed = keys.all(|key| Some(key) == first);
            for (reader, offer) in readers.iter() {
                // Exclude only the additional T1 offer. An existing mapped
                // write or a file spelling still goes to the full judge.
                if pasted && self.arguments.contains(&(site.clone(), reader)) {
                    proposals.observe(site.physical(), &[], slip_model::edits::Reason::Pasted);
                    continue;
                }
                let texts = offer.candidates.iter().filter_map(|c| match &c.action {
                    JudgeAction::Replace(bytes) => Some((1 + c.rung as u32, bytes)),
                    JudgeAction::Keep => None,
                });
                let rung = |(rank, bytes): (u32, &Vec<u8>)| {
                    (rank, Rung::replace(vec![Part::Literal(bytes.clone())]))
                };
                if offer.original == Stance::Keep && !proposals.refused(&site.physical()) {
                    // Uncontested keeps are comparison points. A refused
                    // site may also use another reader's alternatives, and
                    // a judgment can refuse the kept text itself.
                    proposals.observe(site.physical(), &[], slip_model::edits::Reason::None);
                    if agreed {
                        proposals.add_late(site.physical(), texts.map(rung));
                    }
                    continue;
                }
                // Entity keys of written roles are not necessarily unit
                // keys. Only the shard supplies the latter.
                proposals.add(Proposal {
                    site: site.physical(),
                    rungs: texts.map(rung).collect(),
                    subjects: Vec::new(),
                    unit: Vec::new(),
                });
            }
        }
    }

    /// The names that keep their text until a judgment refuses it, and have a path for
    /// then (WP-1038). An instance in one reader that needs the path puts it first for all
    /// readers. A reader without an instance says nothing here, so it changes no order, and
    /// a name without an instance in any reader has no other form.
    pub(super) fn names_first(&self) -> BTreeSet<slip_reduce::ladder::Site> {
        let first = |next: &Next| next.texts.is_empty() && !next.late.is_empty();
        self.next.iter().filter(|(_, next)| first(next)).map(|(site, _)| site.physical()).collect()
    }

    /// The callees of dependent calls, each with where its call ends. A call that
    /// two readers end at two places is none of them.
    pub(super) fn calls(&self) -> BTreeMap<slip_reduce::ladder::Site, u64> {
        let calls = self.next.iter().filter_map(|(site, next)| {
            let mut ends = next.call_ends.iter();
            let end = ends.next().filter(|_| ends.next().is_none())?;
            Some((site.physical(), *end))
        });
        calls.collect()
    }

    /// The place of each offer, with its file and the key of what a reader bound.
    pub(super) fn names(
        &self,
    ) -> impl Iterator<Item = (slip_reduce::ladder::Site, (Vec<u8>, Digest))> {
        self.by_site.iter().filter_map(|(site, offers)| {
            let key = offers.values().find_map(|o| Some(o.candidates.first()?.expected.key))?;
            Some((site.physical(), (site.file.path.clone(), key)))
        })
    }

    /// Role obligations always name entities in the pre-image key space.
    /// A closed definition set instead embeds destination identities. Read
    /// the exact original lookup again for observers whose movement changed.
    pub(super) fn recheck_definitions(
        &self,
        basis: &super::judge::Basis<'_>,
        rule: &slip_model::migrate::MigrateRule,
        live: &BTreeSet<Digest>,
        affected: &BTreeSet<Digest>,
        err: &mut dyn std::io::Write,
    ) -> crate::commands::Result<Rechecked> {
        self.recheck_readers(basis.selected, affected, |asked| {
            let answers = super::reread::run(basis, rule, live, asked, err)?;
            Ok(move |observer: &Observer, sites: &_| answers.of(observer, sites, err))
        })
    }

    /// `ask` gets every reader once, in the order of `selected`, with its sites.
    /// What it returns is then asked for the answers in that order, so the first
    /// reader that ends the run is the same however many are read at once.
    fn recheck_readers<R>(
        &self,
        selected: &[Observer],
        affected: &BTreeSet<Digest>,
        ask: impl FnOnce(&[Asked<'_>]) -> crate::commands::Result<R>,
    ) -> crate::commands::Result<Rechecked>
    where
        R: FnMut(
            &Observer,
            &BTreeSet<DefinitionSite>,
        ) -> crate::commands::Result<super::reread::Read>,
    {
        let mut requests = BTreeMap::<_, BTreeSet<_>>::new();
        for (site, offers) in &self.by_site {
            for (reader, offer) in offers.iter() {
                if affected.contains(&reader)
                    && offer.candidates[0].expected.requirement == Requirement::DefinitionCandidates
                {
                    requests.entry(reader).or_default().insert(site.clone());
                }
            }
        }
        let at = |s: &Site| (s.file.path.clone(), s.lo, s.hi);
        let (mut asked, mut wanted) = (Vec::new(), Vec::new());
        for observer in selected {
            let Some(sites) = requests.remove(&observer.id) else { continue };
            asked.push((observer, sites.iter().map(at).collect()));
            wanted.push(sites);
        }
        let of = "definition sets, re-read";
        slip_exec::progress::next(of);
        slip_exec::progress::begin(&format!("{of} #"), asked.len(), "readers");
        slip_exec::progress::note(|| {
            let affected = affected.len();
            let sites: usize = wanted.iter().map(BTreeSet::len).sum();
            format!("for units that stay: {affected} readers affected, {sites} sites to look up")
        });
        let mut rechecked = Rechecked { keys: Vec::new() };
        if asked.is_empty() {
            return Ok(rechecked);
        }
        let mut read = ask(&asked)?;
        for ((observer, places), sites) in asked.into_iter().zip(wanted) {
            let (files, keys) = read(observer, &places)?;
            let known = |s: &Site| files.iter().any(|f| f.path == s.file.path);
            let keys = keys.and_then(|keys| {
                let key = |s: &Site| keys.get(&at(s)).copied().filter(|_| known(s));
                let all: Option<Vec<_>> = sites.iter().map(key).collect();
                all.ok_or(RecheckFailure::Unavailable)
            });
            let keys = match keys {
                Ok(keys) => keys.into_iter().map(Ok).collect(),
                Err(why) => vec![Err(why); sites.len()],
            };
            let rows = sites.into_iter().zip(keys);
            rechecked.keys.extend(rows.map(|(site, key)| (site, observer.id, key)));
        }
        Ok(rechecked)
    }

    /// All affected readers describe one movement, so their keys change together.
    /// The key that a reader had belongs to another movement: in an image where
    /// `legacy::f` stays it would confirm `acme::f`, a different function. So a
    /// reader that has no new key loses the old one, and the image is judged
    /// without its answer.
    pub(super) fn adopt(&mut self, rechecked: Rechecked) {
        for (site, reader, key) in rechecked.keys {
            let key = match key {
                Ok(key) => key,
                Err(why) => {
                    self.unkeyed.entry(site).or_default().insert(reader, why);
                    continue;
                }
            };
            let offers = self.by_site.get_mut(&site).expect("requested site");
            let at = offers.readers.binary_search(&reader).expect("requested reading");
            let mut body = Body::clone(offers.body(at));
            for candidate in &mut body.candidates {
                candidate.expected.key = key;
            }
            offers.set(at, self.bodies.share(body));
            if let Some(readers) = self.unkeyed.get_mut(&site) {
                readers.remove(&reader);
            }
        }
    }

    /// A retirement consumes a candidate-only slot. Such a slot requires
    /// an offer from that observer at the site. Rechecking definitions
    /// changes expected keys, never the set of offers.
    pub(super) fn offered_readings(&self) -> u64 {
        self.by_site.values().fold(0, |n, offers| n.saturating_add(offers.readers().len() as u64))
    }

    pub(super) fn sweep_choices<'a>(
        &'a self,
        actions: &'a BTreeMap<Site, JudgeAction>,
    ) -> BTreeMap<Site, Choice<'a>> {
        let mut result = BTreeMap::new();
        for (site, action) in actions {
            let Some(offers) = self.by_site.get(site) else { continue };
            let Some(readers) = self.readers.get(&site.file.path) else { continue };
            // decode requires a common expected binding across a reader's
            // rungs, including when that reader did not suggest this text.
            let unkeyed = self.unkeyed.get(site);
            let readings = offers
                .iter()
                .filter(|(id, _)| !unkeyed.is_some_and(|readers| readers.contains_key(id)))
                .filter_map(|(id, offer)| offer.candidates.first().map(|c| (id, c)))
                .collect();
            let joined = Joined { rung: JudgeRung::Keep, action, readings };
            result.insert(site.clone(), Choice { joined, readers, offers, tried: Vec::new() });
        }
        result
    }

    pub(super) fn sweep_actions(
        &self,
        ladders: &slip_reduce::ladder::Ladders,
    ) -> BTreeMap<Site, JudgeAction> {
        use slip_reduce::ladder::{Piece as Part, Rung};
        self.by_site
            .keys()
            .filter_map(|site| {
                let action = match ladders.sites.get(&site.physical())?.chosen() {
                    Rung::Base => JudgeAction::Keep,
                    Rung::Write { pieces, .. } => {
                        let [Part::Literal(bytes)] = pieces.as_slice() else { return None };
                        JudgeAction::Replace(bytes.clone())
                    }
                };
                Some((site.clone(), action))
            })
            .collect()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The readings of a fixture. Each reader keeps the body it is given: equal ones
    /// are not made one.
    impl FromIterator<(Digest, Offer)> for Readings {
        fn from_iter<I: IntoIterator<Item = (Digest, Offer)>>(offers: I) -> Self {
            let mut readings = Self::default();
            for (reader, offer) in offers {
                readings.insert(reader, Arc::new(offer.into()), &mut Change::default());
            }
            readings
        }
    }

    impl<const N: usize> From<[(Digest, Offer); N]> for Readings {
        fn from(offers: [(Digest, Offer); N]) -> Self {
            offers.into_iter().collect()
        }
    }

    impl Offers {
        /// The same offers with a body, a list of readers and a file for each use, as
        /// they were held before WP-1024.
        fn apart(&self) -> Self {
            let site = |site: &Site| Site { file: Arc::new(FileRef::clone(&site.file)), ..*site };
            let mut apart = self.clone();
            (apart.files, apart.bodies) = (Files::default(), Bodies::default());
            let by_site = self.by_site.iter().map(|(at, readings)| {
                let each = readings.values().map(|body| Arc::new(body.clone())).collect();
                let readers = readings.readers().to_vec().into();
                (site(at), Readings { readers, bodies: Given::Each(each) })
            });
            apart.by_site = by_site.collect();
            apart.arguments = self.arguments.iter().map(|(at, r)| (site(at), *r)).collect();
            apart
        }

        /// All that a run reads from the offers, in the order in which it reads it.
        fn answers(&self, observed: &BTreeSet<Digest>, ordinary: &EditSet) -> String {
            use slip_reduce::ladder::{Base, Proposals};
            let (choices, declined) = self.choices(observed, ordinary);
            let told = |choices: &BTreeMap<Site, Choice<'_>>| -> Vec<_> {
                let told = choices.iter().map(|(site, choice)| {
                    let Joined { rung, action, readings } = &choice.joined;
                    format!("{site:?} {rung:?} {action:?} {readings:?}")
                });
                told.collect()
            };
            let mut proposals = Proposals::default();
            self.propose(&mut proposals);
            let ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
            let actions = self.sweep_actions(&ladders);
            let swept = told(&self.sweep_choices(&actions));
            let names: Vec<_> = self.names().collect();
            let alternatives = self.alternatives(&choices);
            let first = told(&choices);
            format!(
                "{first:#?} {declined} {alternatives:#?} {ladders:#?} {swept:#?} {names:#?} {}",
                self.offered_readings()
            )
        }
    }

    /// The map shard of a golden file, cut to one claim at `10..11`, and its site.
    fn one_claim(stance: Stance) -> (Shard, Site) {
        let json = slip_model::json::parse(include_bytes!(
            "../../../slip_model/tests/golden/shard-edits.json"
        ));
        let mut map = Shard::from_json(&json.unwrap()).unwrap();
        let edits = map.edits.as_mut().unwrap();
        edits.groups.clear();
        edits.claims.truncate(1);
        edits.claims[0].stance = stance;
        let file = Arc::new(edits.files[0].clone());
        (map, Site { file, lo: 10, hi: 11 })
    }

    /// The offers of readers 1, 2, ... at one site, read from their bytes. Each gives
    /// its text for the full path, whether its plan certified it, and the tiers of its claim.
    fn read(stance: Stance, readers: &[(&[u8], bool, u64)]) -> (Offers, Site) {
        use slip_refactor::relocate::requalify::{JudgeCandidate, PostReason};
        let (map, site) = one_claim(stance);
        let mut offers = Offers::default();
        for (id, &(text, certified, tier)) in (1..).zip(readers) {
            let mut shard = map.clone();
            shard.observer = Digest([id; 32]);
            shard.edits.as_mut().unwrap().claims[0].tiers = tier;
            let candidate = |rung, text: &[u8], check| JudgeCandidate {
                rung,
                action: JudgeAction::Replace(text.to_vec()),
                expected: ExpectedBinding {
                    key: Digest([9; 32]),
                    requirement: Requirement::Role(slip_digest::spelling::Role::Expr),
                },
                check,
            };
            let post = JudgeCertificate::Post(PostReason::UnrootedFull);
            let full = if certified { JudgeCertificate::Plan } else { post };
            let raw = encode(
                &[JudgeSite {
                    file: FileRef::clone(&site.file),
                    lo: site.lo,
                    hi: site.hi,
                    original: stance,
                    start: JudgeRung::Full,
                    candidates: vec![
                        candidate(JudgeRung::Full, text, full),
                        candidate(JudgeRung::Rooted, b"::to::x", JudgeCertificate::Plan),
                    ],
                }],
                &[],
            );
            offers.add(&shard, Digest([id + 100; 32]), &raw).unwrap();
        }
        (offers, site)
    }

    fn ordinary() -> EditSet {
        let json = include_bytes!("../../../slip_model/tests/golden/editset.json");
        EditSet::from_json(&slip_model::json::parse(json).unwrap()).unwrap()
    }

    const T0: u64 = tiers::T0;

    /// What each of these readers says of one name: whether its path is for later, and
    /// where its call ends. One without an instance says nothing.
    fn nexts(readers: &[Option<(bool, u32)>]) -> Offers {
        let mut offers = Offers::default();
        for reader in readers {
            let rung = reader.map(|(late, end)| NextRung {
                file: FileRef { path: b"/a.h".to_vec(), size: 90, content: Digest([1; 32]) },
                lo: 10,
                hi: 14,
                text: if late { b"::a::swab".to_vec() } else { b"swab".to_vec() },
                late,
                call_end: Some(end),
            });
            let raw = encode(&[], rung.as_slice());
            let Offers { files, pasted, next, .. } = &mut offers;
            assert!(decode(&raw, files, pasted, next).unwrap().is_empty());
        }
        offers
    }

    /// WP-1038: two readers can parse one text in two ways. A callee whose call they end at
    /// two places has no call, so no error is put on it for its place in one.
    #[test]
    fn wp1038_a_call_that_two_readers_end_at_two_places_is_none() {
        let ends = |readers: &[(bool, u32)]| -> Vec<u64> {
            let readers: Vec<_> = readers.iter().copied().map(Some).collect();
            nexts(&readers).calls().into_values().collect()
        };
        assert_eq!(ends(&[(false, 20), (false, 20)]), [20]);
        assert_eq!(ends(&[(false, 20), (false, 30)]), []);
        assert_eq!(ends(&[(false, 30), (false, 20)]), []);
    }

    /// WP-1038 §1: the path is first where an instance of one reader needs it, and else the
    /// name. A reader without an instance changes neither, and where no reader has one, the
    /// name has no other form.
    #[test]
    fn wp1038_a_reader_without_an_instance_has_no_say_in_the_first_form() {
        use slip_reduce::ladder::{Base, Proposals, Rung};
        const NAME: Option<(bool, u32)> = Some((true, 20));
        const PATH: Option<(bool, u32)> = Some((false, 20));
        for (readers, name_first) in [
            (&[NAME][..], Some(true)),
            (&[NAME, NAME], Some(true)),
            (&[NAME, None], Some(true)),
            (&[None, NAME], Some(true)),
            (&[PATH], Some(false)),
            (&[PATH, None], Some(false)),
            (&[None, PATH], Some(false)),
            (&[NAME, PATH], Some(false)),
            (&[NAME, None, PATH], Some(false)),
            (&[None], None),
            (&[None, None], None),
        ] {
            let offers = nexts(readers);
            let names = offers.names_first();
            assert_eq!(names.len(), usize::from(name_first == Some(true)), "{readers:?}");
            let mut proposals = Proposals::default();
            offers.propose(&mut proposals);
            let rank = |at: &_| if names.contains(at) { 0 } else { u32::MAX };
            let ladders = proposals.reduce(|at, _| Base { rank: rank(at), start: false });
            let ladders: Vec<_> = ladders.sites.values().collect();
            assert_eq!(ladders.len(), usize::from(name_first.is_some()), "{readers:?}");
            for ladder in ladders {
                assert_eq!(Some(ladder.chosen() == &Rung::Base), name_first, "{readers:?}");
                assert_eq!(Some(ladder.goes_from_name()), name_first, "{readers:?}");
            }
        }
    }

    /// WP-1024 ("What is held once"). Readers that offer the same hold one body, one
    /// path and one list, and every answer is that of a body for each.
    #[test]
    fn wp1024_readers_with_an_equal_offer_hold_one_body() {
        for stance in [Stance::Refuse, Stance::Replace] {
            let same: (&[u8], _, _) = (b"to::x", false, T0);
            let (offers, site) = read(stance, &[same, same, same]);
            let held = offers.held();
            assert_eq!((held.sites, held.offers, held.bodies), (1, 3, 1), "{stance:?}");
            assert!(matches!(offers.by_site[&site].bodies, Given::One(_)));
            assert_eq!(held.path_bytes, site.file.path.len() as u64);
            assert_eq!(held.replacement_bytes, (b"to::x".len() + b"::to::x".len()) as u64);
            let apart = offers.apart();
            assert_eq!(apart.held().bodies, 3);
            let observed = (1..=3).map(|id| Digest([id; 32])).collect();
            assert_eq!(
                offers.answers(&observed, &ordinary()),
                apart.answers(&observed, &ordinary())
            );
            // They are not equal because nothing was asked.
            let asked = offers.choices(&observed, &ordinary()).0.len();
            assert_eq!(asked, usize::from(stance == Stance::Refuse));
        }
    }

    /// WP-1024 ("What is held once"). The whole body is compared: a certificate or one
    /// byte of a text makes another, and its reader is asked with its own, also when the
    /// other reader is withheld.
    #[test]
    fn wp1024_readers_whose_offers_differ_keep_two_bodies() {
        let first: (&[u8], _, _) = (b"to::x", false, T0);
        for second in [(&b"to::x"[..], true, T0), (b"to::y", false, T0)] {
            let (mut offers, site) = read(Stance::Refuse, &[first, second]);
            assert_eq!(offers.held().bodies, 2);
            let observed = BTreeSet::from([Digest([1; 32]), Digest([2; 32])]);
            let ordinary = ordinary();
            let (choices, _) = offers.choices(&observed, &ordinary);
            let joined = &choices[&site].joined;
            let certified: Vec<_> = joined.readings.values().map(|c| c.certified).collect();
            if second.1 {
                assert_eq!((joined.rung, certified), (JudgeRung::Full, vec![false, true]));
            } else {
                // The one text that both offer.
                assert_eq!((joined.rung, certified), (JudgeRung::Rooted, vec![true, true]));
            }
            let texts: Vec<_> =
                offers.by_site[&site].values().map(|b| b.candidates[0].action.clone()).collect();
            let text = |text: &[u8]| JudgeAction::Replace(text.to_vec());
            assert_eq!(texts, [text(first.0), text(second.0)]);
            assert_eq!(
                offers.answers(&observed, &ordinary),
                offers.apart().answers(&observed, &ordinary)
            );
            offers.withhold(&BTreeSet::from([Digest([1; 32])]));
            let left = &offers.by_site[&site].get(&Digest([2; 32])).unwrap().candidates[0];
            assert_eq!((&left.action, left.certified), (&text(second.0), second.1));
            assert_eq!(offers.held().bodies, 1);
        }
    }

    /// Adds what reader `id` offers at the site of [`one_claim`], read from its bytes: one
    /// text for each `(rung, text)`, all under the requirement `needs`.
    fn give(
        offers: &mut Offers,
        id: u8,
        (original, start, needs): (Stance, JudgeRung, Requirement),
        texts: &[(JudgeRung, &[u8])],
    ) -> Site {
        use slip_refactor::relocate::requalify::{JudgeCandidate, PostReason};
        let (mut shard, site) = one_claim(original);
        shard.observer = Digest([id; 32]);
        let candidates = texts.iter().map(|&(rung, text)| JudgeCandidate {
            rung,
            action: JudgeAction::Replace(text.to_vec()),
            expected: ExpectedBinding { key: Digest([9; 32]), requirement: needs },
            check: JudgeCertificate::Post(PostReason::UnrootedFull),
        });
        let offer = JudgeSite {
            file: FileRef::clone(&site.file),
            lo: site.lo,
            hi: site.hi,
            original,
            start,
            candidates: candidates.collect(),
        };
        offers.add(&shard, Digest([id + 100; 32]), &encode(&[offer], &[])).unwrap();
        site
    }

    const EXPR: Requirement = Requirement::Role(slip_digest::spelling::Role::Expr);

    /// WP-1024 ("What is held once"). Whatever the order in which the readers come, each is
    /// asked with its own body. A site whose readers are equal once one is withheld still
    /// names their body for each.
    #[test]
    fn wp1024_a_reader_keeps_its_body_in_any_order_of_arrival() {
        let text = |id| -> &[u8] { [b"to::a", b"to::b", b"to::c"][usize::from(id) - 1] };
        for order in [&[1, 3, 2][..], &[2, 1], &[3, 1, 2], &[3, 2, 1]] {
            let mut offers = Offers::default();
            for &id in order {
                let what = (Stance::Refuse, JudgeRung::Full, EXPR);
                let site = give(&mut offers, id, what, &[(JudgeRung::Full, text(id))]);
                assert_eq!(offers.by_site.first_key_value().unwrap().0, &site);
            }
            let readings = offers.by_site.first_key_value().unwrap().1;
            for &id in order {
                let body = readings.get(&Digest([id; 32])).unwrap();
                let own = JudgeAction::Replace(text(id).to_vec());
                assert_eq!(body.candidates[0].action, own, "reader {id} of {order:?}");
            }
        }
        let mut offers = Offers::default();
        for (id, text) in [(1, b"to::a"), (2, b"to::b"), (3, b"to::a")] {
            let what = (Stance::Refuse, JudgeRung::Full, EXPR);
            give(&mut offers, id, what, &[(JudgeRung::Full, text)]);
        }
        offers.withhold(&BTreeSet::from([Digest([2; 32])]));
        let left = &offers.by_site.first_key_value().unwrap().1.bodies;
        assert!(matches!(left, Given::Each(each) if each.len() == 2 && each[0] == each[1]));
        assert_eq!(offers.held().bodies, 1);
    }

    /// WP-1024 ("What is held once"). Two bodies are one only if all of them is equal: the
    /// stance of the claim, the first rung, a candidate's rung and its requirement too.
    #[test]
    fn wp1024_one_different_field_makes_another_body() {
        use JudgeRung::{Full, Rooted};
        let base = (Stance::Refuse, Full, EXPR);
        for (name, second, rung) in [
            ("stance", (Stance::Replace, Full, EXPR), Rooted),
            ("start", (Stance::Refuse, Rooted, EXPR), Rooted),
            ("rung", base, Full),
            ("requirement", (Stance::Refuse, Full, Requirement::DefinitionCandidates), Rooted),
        ] {
            let mut offers = Offers::default();
            let site = give(&mut offers, 1, base, &[(Rooted, b"::to::x")]);
            give(&mut offers, 2, second, &[(rung, b"::to::x")]);
            for (id, (original, start, needs), rung) in [(1, base, Rooted), (2, second, rung)] {
                let body = offers.by_site[&site].get(&Digest([id; 32])).unwrap();
                let [candidate] = &body.candidates[..] else { panic!("{name}: {body:?}") };
                let own = (body.original, body.start, candidate.rung);
                assert_eq!(own, (original, start, rung), "{name}: reader {id}");
                assert_eq!(candidate.expected.requirement, needs, "{name}: reader {id}");
            }
            assert_eq!(offers.held().bodies, 2, "{name}");
        }
    }

    /// WP-1024 ("What is held once"). That a place is an argument for a reader is no part
    /// of the body: the readers share one, and only the argument in a paste is left out.
    #[test]
    fn wp1024_an_argument_of_one_reader_stays_its_own() {
        use slip_reduce::ladder::{Base, Proposals};
        let same: &[u8] = b"to::x";
        let (mut offers, site) =
            read(Stance::Refuse, &[(same, false, T0), (same, false, tiers::T1)]);
        assert_eq!(offers.held().bodies, 1);
        assert_eq!(offers.arguments, BTreeSet::from([(site.clone(), Digest([2; 32]))]));
        // The site is held as the first reader gave it, the argument as the second did.
        assert!(Arc::ptr_eq(
            &offers.arguments.first().unwrap().0.file,
            &offers.by_site.first_key_value().unwrap().0.file
        ));
        let observed = BTreeSet::from([Digest([1; 32]), Digest([2; 32])]);
        let rungs = |offers: &Offers| {
            let mut proposals = Proposals::default();
            offers.propose(&mut proposals);
            let ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
            ladders.sites[&site.physical()].rungs().len()
        };
        let free = rungs(&offers);
        for pasted in [false, true] {
            if pasted {
                offers.pasted.insert(site.file.path.clone(), BTreeSet::from([site.lo]));
            }
            // The reader for which it is no argument still offers its texts.
            assert_eq!(rungs(&offers), free);
            assert_eq!(
                offers.answers(&observed, &ordinary()),
                offers.apart().answers(&observed, &ordinary())
            );
        }
        // Where it is an argument for both, a paste leaves no text.
        offers.arguments.insert((site.clone(), Digest([1; 32])));
        assert!(rungs(&offers) < free);
    }

    /// WP-1024 ("A key that changes"). A new key goes to the reader it was read for. The
    /// others keep the body that they shared with it, and equal bodies are one again.
    #[test]
    fn wp1024_a_new_key_of_one_reader_leaves_the_others_theirs() {
        let same: (&[u8], _, _) = (b"to::x", false, T0);
        let (mut offers, site) = read(Stance::Refuse, &[same, same, same]);
        let ids = [1, 2, 3].map(|id| Digest([id; 32]));
        let keys = |offers: &Offers| -> Vec<_> {
            offers.by_site[&site].values().map(|b| b.candidates[1].expected.key.0[0]).collect()
        };
        let before = offers.clone();
        for (reader, want, bodies) in [(1, [9, 7, 9], 2), (0, [7, 7, 9], 2), (2, [7, 7, 7], 1)] {
            let keys_read = vec![(site.clone(), ids[reader], Ok(Digest([7; 32])))];
            offers.adopt(Rechecked { keys: keys_read });
            assert_eq!((keys(&offers), offers.held().bodies), (want.to_vec(), bodies));
        }
        assert!(matches!(offers.by_site[&site].bodies, Given::One(_)));
        // A copy made before the change is not written to.
        assert_eq!(keys(&before), [9, 9, 9]);
    }

    /// WP-1024 ("What is held once"). The sites that the same readers offer at hold one
    /// list of them, also when a reader is withheld, and equal bodies of two sites are one.
    #[test]
    fn wp1024_sites_with_the_same_readers_hold_one_list() {
        let keep = Candidate {
            rung: JudgeRung::Keep,
            action: JudgeAction::Keep,
            expected: ExpectedBinding {
                key: Digest([9; 32]),
                requirement: Requirement::DefinitionCandidates,
            },
            certified: false,
        };
        let body = |site: &Site| {
            Body::from(Offer {
                site: site.clone(),
                original: Stance::Refuse,
                start: JudgeRung::Keep,
                candidates: vec![keep.clone(), keep.clone()],
            })
        };
        let (_, first) = one_claim(Stance::Refuse);
        let sites = [0, 1, 2].map(|lo| Site { lo, hi: lo + 1, ..first.clone() });
        let mut offers = Offers::default();
        // Not in the order of the ids. The last site lacks one reader.
        for id in [2, 3, 1] {
            let mut joins = Change::default();
            for site in &sites[..if id == 3 { 2 } else { 3 }] {
                let body = offers.bodies.share(body(site));
                let readings = offers.by_site.entry(site.clone()).or_default();
                readings.insert(Digest([id; 32]), body, &mut joins);
            }
        }
        let lists = |offers: &Offers| {
            let [a, b, c] = [0, 1, 2].map(|at| offers.by_site[&sites[at]].readers.clone());
            let ids = |list: &[Digest]| list.iter().map(|id| id.0[0]).collect::<Vec<_>>();
            (Arc::ptr_eq(&a, &b), Arc::ptr_eq(&a, &c), ids(&a), ids(&c))
        };
        assert_eq!(lists(&offers), (true, false, vec![1, 2, 3], vec![1, 2]));
        assert_eq!((offers.held().offers, offers.held().bodies), (8, 1));
        // A row for each site, each list once, and the one body's two candidates.
        let bytes = |offers: &Offers| (offers.held().row_bytes, offers.held().candidate_bytes);
        let known =
            |ids| (bytes_of::<Readings>(3) + bytes_of::<Digest>(ids), bytes_of::<Candidate>(2));
        assert_eq!(bytes(&offers), known(3 + 2));
        // Two sites that come to have the same readers keep a list each.
        let mut same = offers.clone();
        same.withhold(&BTreeSet::from([Digest([3; 32])]));
        assert_eq!(lists(&same), (true, false, vec![1, 2], vec![1, 2]));
        offers.withhold(&BTreeSet::from([Digest([2; 32])]));
        assert_eq!(lists(&offers), (true, false, vec![1, 3], vec![1]));
        assert_eq!(bytes(&offers), known(2 + 1));
    }

    #[test]
    fn wp471_only_a_refusal_activates_the_keep_readers_alternative() {
        use slip_model::edits::Reason;
        use slip_reduce::ladder::{Base, Proposals};

        let site = Site {
            file: Arc::new(FileRef {
                path: b"/src/shared.h".to_vec(),
                size: 1,
                content: Digest([1; 32]),
            }),
            lo: 0,
            hi: 1,
        };
        let expected = ExpectedBinding {
            key: Digest([2; 32]),
            requirement: Requirement::Role(slip_digest::spelling::Role::Expr),
        };
        let write = JudgeAction::Replace(b"::acme::f".to_vec());
        let keep = Offer {
            site: site.clone(),
            original: Stance::Keep,
            start: JudgeRung::Keep,
            candidates: vec![
                Candidate {
                    rung: JudgeRung::Keep,
                    action: JudgeAction::Keep,
                    expected,
                    certified: true,
                },
                Candidate {
                    rung: JudgeRung::Rooted,
                    action: write.clone(),
                    expected,
                    certified: false,
                },
            ],
        };
        let mut offers = Offers::default();
        offers.by_site.insert(site.clone(), Readings::from([(Digest([3; 32]), keep.clone())]));
        // The second reader supplies only a refusal. Its shard has no replacement bytes.
        // WP-896: without one the text is written after a failure, not before.
        for (reason, action, late) in [
            (Reason::None, JudgeAction::Keep, Some(write.clone())),
            (Reason::SpellRejected, write, None),
        ] {
            let mut proposals = Proposals::default();
            proposals.observe(site.physical(), &[expected.key], reason);
            offers.propose(&mut proposals);
            let mut ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
            assert_eq!(offers.sweep_actions(&ladders)[&site], action, "{reason:?}");
            let at = site.physical();
            let rungs: Vec<_> = ladders.sites[&at].late().iter().map(|(_, r)| r.clone()).collect();
            assert_eq!(rungs.len(), usize::from(late.is_some()), "{reason:?}");
            for (rung, action) in rungs.iter().zip(late) {
                assert!(ladders.retry(&at, rung));
                assert_eq!(offers.sweep_actions(&ladders)[&site], action);
            }
        }
        // WP-896: a path names one entity. It is offered where all readers bound the same.
        for (key, late) in [(expected.key, 1), (Digest([4; 32]), 0)] {
            let mut other = keep.clone();
            for candidate in &mut other.candidates {
                candidate.expected.key = key;
            }
            let readers = [(Digest([3; 32]), keep.clone()), (Digest([5; 32]), other)];
            offers.by_site.insert(site.clone(), Readings::from(readers));
            let mut proposals = Proposals::default();
            offers.propose(&mut proposals);
            let ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
            assert_eq!(ladders.sites[&site.physical()].late().len(), late);
        }
    }

    #[test]
    fn wp465_named_failure_is_evidence_only_for_the_original_successful_inputs() {
        use slip_model::Status;
        let file = FileRef { path: b"/shared.h".to_vec(), size: 8, content: Digest([4; 32]) };
        let files = [file.clone()];
        let changed = [FileRef { content: Digest([1; 32]), ..file }];
        let named = RecheckFailure::Unit(Digest([9; 32]));
        for (status, read, original) in [
            (Status::Failed, Some(files.as_slice()), Some(files.as_slice())),
            (Status::Ok, None, None),
            (Status::Ok, Some(changed.as_slice()), Some(files.as_slice())),
            (Status::Ok, Some(files.as_slice()), None),
        ] {
            assert_eq!(
                checked_keys(status, read, original, Some(Err(named))),
                Err(RecheckFailure::Unavailable)
            );
        }
        let check = |answer| checked_keys(Status::Ok, Some(&files), Some(&files), answer);
        assert_eq!(check(None), Err(RecheckFailure::Unavailable));
        assert_eq!(check(Some(Err(named))), Err(named));
    }

    /// WP-793 ("When a set cannot be read again"). A reader without a key counts
    /// only at a place that nothing decided. A place with an answer is no reason to
    /// hold what its reader names.
    #[test]
    fn wp793_only_a_place_that_nothing_decided_has_unread_readers() {
        let file =
            Arc::new(FileRef { path: b"/m.cpp".to_vec(), size: 9, content: Digest([4; 32]) });
        let [a, b] = [0, 4].map(|lo| Site { file: file.clone(), lo, hi: lo + 3 });
        let [first, second] = [Digest([1; 32]), Digest([2; 32])];
        let why = RecheckFailure::Unavailable;
        let unkeyed = Unkeyed::from([
            (a.clone(), BTreeMap::from([(first, why)])),
            (b.clone(), BTreeMap::from([(second, why)])),
        ]);
        for decided in [SiteAnswer::Refuted, SiteAnswer::Blinded, SiteAnswer::Confirmed] {
            let answers = [SiteAnswer::Unobserved, decided];
            let open = unread(&unkeyed, [&a, &b], &answers);
            assert_eq!(open, BTreeMap::from([(first, why)]), "{decided:?}");
        }
    }

    /// Six readers, each with two places of the header, and the place of its key.
    fn six() -> (crate::case_scratch::Scratch, Vec<Observer>, Offers) {
        let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("wp1008-readers").unwrap();
        let names = ["a.cpp", "b.cpp", "c.cpp", "d.cpp", "e.cpp", "f.cpp"];
        let files = names.map(|name| (name, &b""[..]));
        let tree = slip_kiln::tree::Tree::new(&scratch, "shared", &files).unwrap();
        // Not the order of the ids: that of the caller counts.
        let mut readers: Vec<_> = names.iter().map(|f| tree.observer(f, "c++20", &[])).collect();
        readers.sort_by_key(|o| std::cmp::Reverse(o.id));
        let candidate = Candidate {
            rung: JudgeRung::Keep,
            action: JudgeAction::Keep,
            certified: false,
            expected: ExpectedBinding {
                key: Digest([1; 32]),
                requirement: Requirement::DefinitionCandidates,
            },
        };
        let mut offers = Offers::default();
        for lo in [4, 0] {
            let content = Digest([2; 32]);
            let file = Arc::new(FileRef { path: b"/header.h".to_vec(), size: 9, content });
            let site = Site { file, lo, hi: lo + 1 };
            let offer = Offer {
                site: site.clone(),
                start: JudgeRung::Keep,
                original: Stance::Refuse,
                candidates: vec![candidate.clone()],
            };
            let of = readers.iter().map(|o| (o.id, offer.clone())).collect();
            offers.by_site.insert(site, of);
        }
        (scratch, readers, offers)
    }

    /// The key of a place for a reader.
    fn key(reader: &Observer, lo: u32) -> Digest {
        let mut key = reader.id;
        key.0[0] ^= u8::try_from(lo).unwrap() + 1;
        key
    }

    fn answer(reader: &Observer, sites: &BTreeSet<DefinitionSite>) -> super::super::reread::Read {
        let file = FileRef { path: b"/header.h".to_vec(), size: 9, content: Digest([2; 32]) };
        (vec![file], Ok(sites.iter().map(|s| (s.clone(), key(reader, s.1))).collect()))
    }

    /// WP-1008. All readers are asked at once, each one time, and the rows are in the
    /// order of the readers and of their places, whichever reader is ready first.
    #[test]
    fn wp1008_readers_that_end_in_any_order_give_the_rows_of_one_after_the_other() {
        let (_scratch, readers, offers) = six();
        let ids: BTreeSet<_> = readers.iter().map(|o| o.id).collect();
        let serial = offers.recheck_readers(&readers, &ids, each(|o: &_, s: &_| Ok(answer(o, s))));
        let want: Vec<_> =
            readers.iter().flat_map(|o| [0, 4].map(|lo| (lo, o.id, Ok(key(o, lo))))).collect();
        let rows = |r: Rechecked| -> Vec<_> {
            r.keys.into_iter().map(|(site, reader, key)| (site.lo, reader, key)).collect()
        };
        assert_eq!(rows(serial.unwrap()), want);
        let mut calls = Vec::new();
        let at_once = offers.recheck_readers(&readers, &ids, |asked| {
            calls.push(asked.iter().map(|(o, _)| o.id).collect::<Vec<_>>());
            // The last reader is ready first.
            let ready: BTreeMap<_, _> =
                asked.iter().rev().map(|(o, sites)| (o.id, answer(o, sites))).collect();
            Ok(move |o: &Observer, _: &BTreeSet<_>| Ok(ready[&o.id].clone()))
        });
        assert_eq!(rows(at_once.unwrap()), want);
        assert_eq!(calls, [readers.iter().map(|o| o.id).collect::<Vec<_>>()]);
        // Nobody is asked for nothing.
        let none = offers.recheck_readers(&readers, &BTreeSet::new(), |_| {
            Ok(|_: &Observer, _: &BTreeSet<_>| panic!("no reader is affected"))
        });
        assert!(none.unwrap().keys.is_empty());
    }

    /// WP-1008. Two readers end the run. It ends with the failure of the first of them
    /// in the order of the readers, though both have answered.
    #[test]
    fn wp1008_the_first_reader_that_fails_ends_the_run() {
        let (_scratch, readers, offers) = six();
        let ids = readers.iter().map(|o| o.id).collect();
        let result = offers.recheck_readers(&readers, &ids, |asked| {
            let ready: BTreeMap<_, _> = asked
                .iter()
                .enumerate()
                .rev()
                .map(|(n, (o, sites))| {
                    let failed = (n == 2 || n == 4).then(|| format!("reader {n}"));
                    (o.id, failed.map_or_else(|| Ok(answer(o, sites)), Err))
                })
                .collect();
            Ok(move |o: &Observer, _: &BTreeSet<_>| {
                ready[&o.id].clone().map_err(crate::commands::Failure::Input)
            })
        });
        let Err(crate::commands::Failure::Input(why)) = result else { panic!("it ends the run") };
        assert_eq!(why, "reader 2");
    }

    /// Asks nobody before the answers are taken: each reader answers in its turn.
    fn each<R>(read: R) -> impl FnOnce(&[Asked<'_>]) -> crate::commands::Result<R> {
        |_| Ok(read)
    }

    #[test]
    fn wp465_late_recheck_failure_leaves_every_reader_at_the_previous_movement() {
        let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("wp465-readers").unwrap();
        let tree =
            slip_kiln::tree::Tree::new(&scratch, "shared", &[("a.cpp", b""), ("b.cpp", b"")])
                .unwrap();
        let readers = ["a.cpp", "b.cpp"].map(|f| tree.observer(f, "c++20", &[]));
        let ids = BTreeSet::from([readers[0].id, readers[1].id]);
        let site = Site {
            file: Arc::new(FileRef {
                path: b"/header.h".to_vec(),
                size: 3,
                content: Digest([2; 32]),
            }),
            lo: 0,
            hi: 1,
        };
        let initial = Digest([1; 32]);
        let candidate = Candidate {
            rung: JudgeRung::Keep,
            action: JudgeAction::Keep,
            certified: false,
            expected: ExpectedBinding {
                key: initial,
                requirement: Requirement::DefinitionCandidates,
            },
        };
        let offer = Offer {
            site: site.clone(),
            start: JudgeRung::Keep,
            original: Stance::Refuse,
            candidates: vec![candidate.clone(), candidate],
        };
        let mut offers = Offers::default();
        offers.by_site.insert(site.clone(), ids.iter().map(|&id| (id, offer.clone())).collect());
        let check = |offers: &Offers, want| {
            assert!(
                offers.by_site[&site]
                    .values()
                    .flat_map(|o| &o.candidates)
                    .all(|c| c.expected.key == want)
            );
        };
        let failed = RecheckFailure::Unit(Digest([7; 32]));
        let next = Digest([5; 32]);
        let mut seen = Vec::new();
        for retry in [false, true] {
            let result = offers
                .recheck_readers(
                    &readers,
                    &ids,
                    each(|reader: &Observer, sites: &BTreeSet<_>| {
                        seen.push(reader.id);
                        let key = if retry { next } else { Digest([3; 32]) };
                        let answer = if !retry && reader.id == readers[1].id {
                            Err(failed)
                        } else {
                            Ok(sites.iter().cloned().map(|s| (s, key)).collect())
                        };
                        Ok((vec![FileRef::clone(&site.file)], answer))
                    }),
                )
                .unwrap();
            assert_eq!(result.failure(), (!retry).then_some(failed));
            // An answer changes nothing before it is adopted.
            check(&offers, initial);
            let mut adopted = offers.clone();
            adopted.adopt(result);
            // The reader that failed is not asked. It never keeps the old key.
            let actions = BTreeMap::from([(site.clone(), JudgeAction::Keep)]);
            adopted.readers.insert(site.file.path.clone(), ids.clone());
            let asked = adopted.sweep_choices(&actions).remove(&site).unwrap().joined.readings;
            let keys: Vec<_> = asked.iter().map(|(&id, c)| (id, c.expected.key)).collect();
            if retry {
                assert_eq!(keys, ids.iter().map(|&id| (id, next)).collect::<Vec<_>>());
                offers = adopted;
            } else {
                assert_eq!(keys, [(readers[0].id, Digest([3; 32]))]);
                // The next movement that it can describe gives it a key again.
                let again = adopted.recheck_readers(
                    &readers,
                    &ids,
                    each(|_: &_, sites: &BTreeSet<_>| {
                        let keys = sites.iter().cloned().map(|s| (s, next)).collect();
                        Ok((vec![FileRef::clone(&site.file)], Ok(keys)))
                    }),
                );
                adopted.adopt(again.unwrap());
                assert_eq!(adopted.sweep_choices(&actions)[&site].joined.readings.len(), 2);
            }
        }
        check(&offers, next);
        let [a, b] = [readers[0].id, readers[1].id];
        assert_eq!(seen, [a, b, a, b]);
        let none = each(|_: &_, _: &_| Ok((vec![FileRef::clone(&site.file)], Ok(BTreeMap::new()))));
        let missing = offers.recheck_readers(&readers, &ids, none).unwrap();
        assert_eq!(missing.failure(), Some(RecheckFailure::Unavailable));
        let no_file = each(|_: &_, sites: &BTreeSet<_>| {
            Ok((vec![], Ok(sites.iter().cloned().map(|s| (s, initial)).collect())))
        });
        let missing = offers.recheck_readers(&readers, &ids, no_file).unwrap();
        assert_eq!(missing.failure(), Some(RecheckFailure::Unavailable));
        check(&offers, next);
    }

    #[test]
    fn header_ladder_requires_one_action_for_every_reader() {
        use JudgeRung::{Full, Relative, Reroot, Rooted};
        use slip_refactor::relocate::requalify::ContestTally;

        let a = Digest([1; 32]);
        let b = Digest([2; 32]);
        let site = Site {
            file: Arc::new(FileRef {
                path: b"/src/header.h".to_vec(),
                size: 8,
                content: Digest([3; 32]),
            }),
            lo: 1,
            hi: 2,
        };
        let offer = |key, start, rungs: &[(JudgeRung, &[u8])]| Offer {
            site: site.clone(),
            original: Stance::Replace,
            start,
            candidates: rungs
                .iter()
                .map(|&(rung, text)| Candidate {
                    rung,
                    action: JudgeAction::Replace(text.to_vec()),
                    expected: ExpectedBinding {
                        key,
                        requirement: Requirement::Role(slip_digest::spelling::Role::Expr),
                    },
                    certified: rung == Rooted,
                })
                .collect(),
        };
        let offers = Readings::from([
            (a, offer(a, Reroot, &[(Reroot, b"n::x"), (Relative, b"to::x"), (Rooted, b"::to::x")])),
            (b, offer(b, Relative, &[(Relative, b"m::x"), (Full, b"to::x"), (Rooted, b"::to::x")])),
        ]);
        let readers = BTreeSet::from([a, b]);
        // WP-463 has no common-action requirement. The old driver below
        // must still pick the common text when the switch is absent.
        let mut union = Offers::default();
        union.by_site.insert(site.clone(), offers.clone());
        union.readers.insert(site.file.path.clone(), readers.clone());
        let pass = super::super::sweep::Sweep::default().finish(&union, &ContestTally::default());
        let actions = union.sweep_actions(&pass.ladders);
        let choices = union.sweep_choices(&actions);
        let first = &choices[&site].joined;
        assert_eq!(first.action, &JudgeAction::Replace(b"n::x".to_vec()));
        assert_eq!(first.readings[&a].expected.key, a);
        assert_eq!(first.readings[&b].expected.key, b);
        let joined = choose(&readers, &offers, None, &[]).unwrap();
        assert_eq!(joined.rung, Full);
        assert_eq!(joined.action, &JudgeAction::Replace(b"to::x".to_vec()));
        assert_eq!(joined.readings[&a].expected.key, a);
        assert_eq!(joined.readings[&a].rung, Relative);
        assert_eq!(joined.readings[&b].expected.key, b);
        assert_eq!(joined.readings[&b].rung, Full);
        let mut choice = Choice { joined, readers: &readers, offers: &offers, tried: Vec::new() };
        assert!(!choice.plan_certified());
        let mut neighbour = choice.clone();
        assert!(choice.review(SiteAnswer::Refuted));
        assert!(neighbour.review(SiteAnswer::Blinded));
        assert_eq!(neighbour.joined.rung, Full);
        assert!(neighbour.review(SiteAnswer::Confirmed));
        assert_eq!(neighbour.joined.action, &JudgeAction::Replace(b"to::x".to_vec()));
        assert_eq!(choice.joined.rung, Rooted);
        assert!(choice.plan_certified());
        assert!(!choice.review(SiteAnswer::Refuted));
        assert!(choose(&BTreeSet::from([a, b, Digest([4; 32])]), &offers, None, &[]).is_none());
    }

    /// A reader the publication gate froze is withheld from reduce, so it
    /// is no reader of the judge's sites and has no alternative: the site
    /// of a header it shares with a live reader is judged by that reader
    /// alone, and a site only frozen readers read is not judged.
    #[test]
    fn a_withheld_reader_neither_reads_nor_offers() {
        let (frozen, live) = (Digest([1; 32]), Digest([2; 32]));
        let site = |path: &[u8]| Site {
            file: Arc::new(FileRef { path: path.to_vec(), size: 8, content: Digest([3; 32]) }),
            lo: 1,
            hi: 2,
        };
        let (shared, own) = (site(b"/src/header.h"), site(b"/src/frozen.cpp"));
        let offer = |site: &Site, key| Offer {
            site: site.clone(),
            original: Stance::Refuse,
            start: JudgeRung::Rooted,
            candidates: vec![Candidate {
                rung: JudgeRung::Rooted,
                action: JudgeAction::Replace(b"::to::x".to_vec()),
                expected: ExpectedBinding {
                    key,
                    requirement: Requirement::Role(slip_digest::spelling::Role::Expr),
                },
                certified: true,
            }],
        };
        let mut offers = Offers::default();
        let mut read = |site: &Site, observer: Digest| {
            offers.readers.entry(site.file.path.clone()).or_default().insert(observer);
            offers.shards.insert(observer, Digest([observer.0[0] + 10; 32]));
            let body = Arc::new(offer(site, observer).into());
            let readings = offers.by_site.entry(site.clone()).or_default();
            readings.insert(observer, body, &mut Change::default());
        };
        read(&shared, frozen);
        read(&shared, live);
        read(&own, frozen);
        let observed = BTreeSet::from([frozen, live]);
        let ordinary = EditSet::from_json(
            &slip_model::json::parse(include_bytes!(
                "../../../slip_model/tests/golden/editset.json"
            ))
            .unwrap(),
        )
        .unwrap();
        // Each observer named by an alternative, with the sites it names.
        let named = |offers: &Offers| -> Vec<(Digest, Vec<Vec<u8>>)> {
            let (choices, _) = offers.choices(&observed, &ordinary);
            offers
                .alternatives(&choices)
                .into_iter()
                .map(|(observer, alts)| (observer, alts.into_iter().map(|a| a.file.path).collect()))
                .collect()
        };
        let paths = |sites: &[&Site]| sites.iter().map(|s| s.file.path.clone()).collect::<Vec<_>>();
        assert_eq!(named(&offers), [(frozen, paths(&[&own, &shared])), (live, paths(&[&shared]))]);
        let offered = |offers: &Offers| offers.choices(&observed, &ordinary).1;
        assert_eq!(offered(&offers), 2);
        offers.withhold(&BTreeSet::new());
        assert_eq!(named(&offers).len(), 2);
        offers.withhold(&BTreeSet::from([frozen]));
        // The live reader still decides the shared site; the frozen reader's
        // own site is no offered refusal.
        assert_eq!(named(&offers), [(live, paths(&[&shared]))]);
        assert_eq!(offered(&offers), 1);
        // Every reader withheld: no site is left to judge.
        offers.withhold(&BTreeSet::from([live]));
        assert!(named(&offers).is_empty());
        assert_eq!(offered(&offers), 0);
    }

    fn verified_reader(
        observer: Digest,
        header: &slip_verify::run::Header,
        overlay: Digest,
        input: &FileRef,
        bound: bool,
    ) -> Shard {
        use slip_model::digests::{Digests, SCHEME, tu_digest};
        use slip_model::names::Names;
        use slip_model::spellings::{Failed, Span, Spellings};
        use slip_model::verdict::{Verdict, VerdictKind};
        use slip_model::{Binding, Counter, Outcome, Phase, Status};

        let shard = Shard {
            observer,
            phase: Phase::Verify,
            round: header.round,
            outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
            inputs: Some(vec![input.clone()]),
            counters: [
                "verify.findings",
                "verify.findings.added",
                "verify.findings.changed",
                "verify.findings.derived_changed",
                "verify.findings.derived_indeterminate",
                "verify.findings.derived_only_post",
                "verify.findings.derived_only_pre",
                "verify.findings.indeterminate",
                "verify.findings.removed",
                "verify.findings.side_effect_unplaced",
            ]
            .into_iter()
            .map(|name| Counter { name: name.into(), value: 0 })
            .collect(),
            digests: Some(Digests {
                scheme: SCHEME,
                tu: tu_digest(&[]),
                groups: vec![],
                alt: None,
            }),
            verdict: Some(Verdict {
                kind: VerdictKind::Verified,
                pre: Digest([7; 32]),
                rules: header.rules,
                reason: String::new(),
                only_pre: 0,
                only_post: 0,
                used: vec![],
                total: 0,
                findings: vec![],
            }),
            edits: None,
            binding: Some(Binding { overlay: Some(overlay), declared: header.declared, pre: 0 }),
            rule_use: None,
            spellings: Some(Spellings {
                seen: 1,
                held: if bound { vec![Span { first: 0, count: 1 }] } else { vec![] },
                failed: if bound {
                    vec![]
                } else {
                    vec![Failed { index: 0, found: None, name: "acme::f".into() }]
                },
                incomplete: vec![],
            }),
            names: Some(Names::default()),
            negatives: None,
            found: None,
            surplus: None,
            existing_use: None,
            ownership: None,
            token_use: None,
            watched_rows: None,
            facts: None,
            consulted: None,
            relaxed: None,
            owned_lists: None,
            ownership_pending: None,
            pending_sites: None,
            differing_rows: None,
            outcome_digest: None,
            spelling_answers: None,
            symbols: None,
            pins: None,
            cmdline_skipped: None,
            token_homes: None,
            read_only_cuts: None,
            made_by: None,
            by_outcome: None,
            causes: None,
            blame: None,
            one_sided_derived: None,
            uncovered: None,
            fresh_name: None,
            fresh_names: None,
            line_edits: None,
            base_image: None,
        };
        shard.validate().unwrap();
        shard
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "keeps the header, its offer, and both reader inputs together"
    )]
    fn wp438_a_plan_certificate_cannot_cover_an_unjoined_judged_reader() {
        use super::super::judge::Pass;
        use slip_model::Status;
        use slip_model::declared::Declared;
        use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
        use slip_verify::run::migration::{JudgeInput, MigrationReason};
        use slip_verify::run::{Header, MapShard, Report};

        let [a, b, old, new, key, image, plan, declared_id] =
            [1, 2, 3, 4, 5, 6, 8, 9].map(|id| Digest([id; 32]));
        let file = FileRef { path: b"/src/shared.h".to_vec(), size: 9, content: old };
        let physical = Site { file: Arc::new(file.clone()), lo: 1, hi: 2 };
        let readers = BTreeSet::from([a]);
        let offers = Readings::from([(
            a,
            Offer {
                site: physical,
                original: Stance::Refuse,
                start: JudgeRung::Rooted,
                candidates: vec![Candidate {
                    rung: JudgeRung::Rooted,
                    action: JudgeAction::Replace(b"::acme::f".to_vec()),
                    expected: ExpectedBinding {
                        key,
                        requirement: Requirement::Role(slip_digest::spelling::Role::Expr),
                    },
                    certified: true,
                }],
            },
        )]);
        let joined = choose(&readers, &offers, None, &[]).unwrap();
        let choice = Choice { joined, readers: &readers, offers: &offers, tried: vec![] };
        assert!(choice.plan_certified());

        let declared = Declared::none();
        let header = Header {
            plan,
            round: 1,
            declared: declared_id,
            rules: declared.rules_id(),
            image: vec![],
            limit: 8,
            locate: 0,
            plan_observers: 2,
            run: b"/store/verify.run".to_vec(),
        };
        let input = FileRef { path: file.path.clone(), size: 17, content: new };
        let mut report = Report::new(header.clone(), &declared);
        report.enable_migration_verdicts();
        report.overlay(
            image,
            &Overlay {
                edits: old,
                files: vec![OverlayFile {
                    path: file.path.clone(),
                    pre: Content { size: file.size, content: old },
                    post: Content { size: input.size, content: new },
                    spans: vec![OverlaySpan { pre_lo: 1, pre_hi: 2, post_lo: 1, post_hi: 10 }],
                }],
                spellings: vec![Obligation { file: 0, lo: 1, hi: 10, key }],
                heads: vec![],
                spelling_roles: vec![],
                residue: vec![],
            },
        );
        let pre = Some(MapShard::Read { status: Status::Ok, id: Digest([7; 32]) });
        let a_shard = verified_reader(a, &header, image, &input, true);
        let b_shard = verified_reader(b, &header, image, &input, false);
        report.add_at(0, &a, b"/src/a.cpp", Some(&a_shard), pre);
        report.add_at(1, &b, b"/src/b.cpp", Some(&b_shard), pre);
        let site = CandidateSite {
            location: PhysicalSite { path: file.path, pre_content: old, lo: 1, hi: 2 },
            ordinary: Some(OrdinarySlots {
                lo: 1,
                hi: 10,
                indices: BTreeMap::from([(0, SlotUse::CandidateOnly)]),
            }),
            readers: Some(BTreeMap::from([(a, CandidateReading::Slot(0))])),
        };
        let checked = report
            .migration_verdicts(JudgeInput {
                plan,
                declared: declared_id,
                round: 1,
                overlay: image,
                sites: std::slice::from_ref(&site),
            })
            .unwrap();
        assert_eq!(checked.sites, [SiteAnswer::Unobserved]);
        assert!(checked.failed_spellings.is_empty());
        assert!(checked.parsed_readers.contains(&a));
        assert!(checked.parsed_readers.contains(&b));
        assert_eq!(checked.observers[1].observer, b);
        assert_eq!(checked.observers[1].reasons, BTreeSet::from([MigrationReason::SiteUnobserved]));

        let mut pass = Pass {
            verify_cpu_ns: 0,
            verify_round: 1,
            overlay: image,
            preview: false,
            classes: BTreeMap::new(),
            plan: 0,
            post: 0,
            refuted: 0,
            unobserved: 0,
            blinded: 0,
            unattributed: BTreeSet::new(),
        };
        assert!(!pass.record_site(&site, checked.sites[0], &choice, &checked.observers));
        assert_eq!((pass.plan, pass.post, pass.unobserved), (0, 0, 1));
        assert!(!pass.accepted(true));
        let mut choice = choice;
        assert!(!choice.review(SiteAnswer::Unobserved));
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "exercise both planted slot failures on one exact image"
    )]
    fn wp463_i5_a_silent_keep_and_a_declined_write_are_both_compared() {
        use slip_model::declared::Declared;
        use slip_model::overlay::{Content, OverlayFile};
        use slip_model::spellings::{Failed, Span};
        use slip_model::{Phase, Status};
        use slip_reduce::ladder::{Base, Proposals};
        use slip_verify::run::migration::JudgeInput;
        use slip_verify::run::{Header, MapShard, Report};

        let [reader, old, key, image, plan, declared_id] =
            [1, 3, 5, 6, 8, 9].map(|id| Digest([id; 32]));
        let file = FileRef { path: b"/src/shared.h".to_vec(), size: 9, content: old };
        let mut offers = Offers::default();
        offers.readers.insert(file.path.clone(), BTreeSet::from([reader]));
        let mut set = EditSet::from_json(
            &slip_model::json::parse(include_bytes!(
                "../../../slip_model/tests/golden/editset.json"
            ))
            .unwrap(),
        )
        .unwrap();
        set.files = vec![file.clone()];
        set.edits.clear();
        set.kept.clear();
        for (lo, original) in [(1, Stance::Keep), (5, Stance::Refuse)] {
            let site = Site { file: Arc::new(file.clone()), lo, hi: lo + 1 };
            set.kept.push(place(&set, &site).unwrap());
            let offer = Offer {
                site: site.clone(),
                original,
                start: JudgeRung::Rooted,
                candidates: vec![Candidate {
                    rung: JudgeRung::Rooted,
                    action: JudgeAction::Replace(b"::acme::f".to_vec()),
                    expected: ExpectedBinding {
                        key,
                        requirement: Requirement::Role(slip_digest::spelling::Role::Expr),
                    },
                    certified: true,
                }],
            };
            offers.by_site.insert(site, Readings::from([(reader, offer)]));
        }
        let mut proposals = Proposals::default();
        offers.propose(&mut proposals);
        let ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: true });
        let actions = offers.sweep_actions(&ladders);
        let choices = offers.sweep_choices(&actions);
        let content = Content { size: file.size, content: old };
        let mut overlay = Overlay {
            edits: old,
            files: vec![OverlayFile {
                path: file.path.clone(),
                pre: content,
                post: content,
                spans: vec![],
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        let sites = bind(&set, &mut overlay, &choices, &[]);
        assert_eq!(sites.len(), 2);
        overlay.validate().unwrap();
        let declared = Declared::none();
        let header = Header {
            plan,
            round: 1,
            declared: declared_id,
            rules: declared.rules_id(),
            image: vec![],
            limit: 8,
            locate: 0,
            plan_observers: 1,
            run: b"/store/verify.run".to_vec(),
        };
        for bad in 0..2 {
            let mut report = Report::new(header.clone(), &declared);
            report.enable_migration_verdicts();
            report.migration_edits(false);
            report.overlay(image, &overlay);
            report.identities(BTreeMap::from([(file.path.clone(), (1, 1))]));
            let mut shard = verified_reader(reader, &header, image, &file, true);
            let s = shard.spellings.as_mut().unwrap();
            s.seen = 2;
            s.held = vec![Span { first: 1 - bad, count: 1 }];
            s.failed = vec![Failed { index: bad, found: Some(Digest([42; 32])), name: "f".into() }];
            shard.validate().unwrap();
            let mut pre = shard.clone();
            (pre.phase, pre.round, pre.binding, pre.verdict) = (Phase::Map, 0, None, None);
            let read = Some(MapShard::Read { status: Status::Ok, id: Digest([7; 32]) });
            report.add_unchanged_with_job_at(0, &reader, b"/src/m.cpp", Some(&shard), read, &pre);
            let checked = report
                .migration_verdicts(JudgeInput {
                    plan,
                    declared: declared_id,
                    round: 1,
                    overlay: image,
                    sites: &sites,
                })
                .unwrap();
            assert_eq!(checked.sites[bad as usize], SiteAnswer::Refuted);
            assert_eq!(checked.sites[1 - bad as usize], SiteAnswer::Confirmed);
            assert!(checked.run_wide_failure);
            assert_eq!(report.migration_base_readers(), BTreeSet::from([reader]));
            assert_eq!(report.migration_refuted_bindings()[&bad][&reader], Digest([42; 32]));
        }
    }

    /// The first reader's expensive fallback is the second reader's
    /// preferred spelling. Arrival order must not set the merged rank.
    #[test]
    fn wp463_observer_and_offer_order_preserve_the_lowest_rank() {
        use super::super::sweep::Sweep;
        use JudgeRung::{Relative, Reroot, Rooted};
        use slip_reduce::ladder::{Piece as Part, Rung};
        use slip_refactor::relocate::requalify::{ContestTally, JudgeCandidate};

        let json = slip_model::json::parse(include_bytes!(
            "../../../slip_model/tests/golden/shard-edits.json"
        ))
        .unwrap();
        let mut map = Shard::from_json(&json).unwrap();
        let edits = map.edits.as_mut().unwrap();
        edits.groups.clear();
        edits.claims.truncate(1);
        edits.claims[0].pieces = vec![Piece::Literal(b"z".to_vec())];
        map.counters = edits.section_counters();
        let file = edits.files[0].clone();
        let site = Site { file: Arc::new(file.clone()), lo: 10, hi: 11 };
        let reader = |id, alternatives: &[(JudgeRung, &[u8])]| {
            let mut shard = map.clone();
            shard.observer = Digest([id; 32]);
            let raw = encode(
                &[JudgeSite {
                    file: file.clone(),
                    lo: site.lo,
                    hi: site.hi,
                    original: Stance::Replace,
                    start: Reroot,
                    candidates: alternatives
                        .iter()
                        .map(|&(rung, text)| JudgeCandidate {
                            rung,
                            action: JudgeAction::Replace(text.to_vec()),
                            expected: ExpectedBinding {
                                key: shard.observer,
                                requirement: Requirement::Role(slip_digest::spelling::Role::Expr),
                            },
                            check: JudgeCertificate::Plan,
                        })
                        .collect(),
                }],
                &[],
            );
            (shard, raw)
        };
        let expensive = reader(1, &[(Relative, b"a"), (Rooted, b"x")]);
        let cheap = reader(2, &[(Reroot, b"x"), (Rooted, b"z")]);
        let project = |maps: [usize; 2], proposals: [usize; 2]| {
            let readers = [&expensive, &cheap];
            let mut sweep = Sweep::default();
            let mut offers = Offers::default();
            for i in maps {
                sweep.observe(&readers[i].0, &[]).unwrap();
            }
            for i in proposals {
                let (shard, raw) = readers[i];
                offers
                    .add(shard, slip_model::hash::content_digest(&shard.to_bytes()), raw)
                    .unwrap();
            }
            sweep.finish(&offers, &ContestTally::default()).ladders
        };
        let forward = [0, 1];
        let reverse = [1, 0];
        let reference = project(forward, forward);
        let ladder = &reference.sites[&site.physical()];
        let write = |byte| Rung::replace(vec![Part::Literal(vec![byte])]);
        assert_eq!(
            ladder.rungs(),
            &[(0, write(b'z')), (2, write(b'x')), (3, write(b'a')), (u32::MAX, Rung::Base)]
        );
        assert_eq!(ladder.chosen(), &write(b'z'));
        for (maps, proposals) in [(reverse, forward), (forward, reverse), (reverse, reverse)] {
            assert_eq!(project(maps, proposals), reference);
        }
    }
    /// Makes of a verified reader one with a single row that differs.
    fn row_differs(shard: &mut Shard) {
        use slip_model::differing::{DifferingRow, HolderKind, RowHolder, RowSites};
        use slip_model::verdict::{Finding, FindingKind, VerdictKind};
        let kind = FindingKind::DerivedChanged;
        let (key, file, name) = (Digest([9; 32]), b"/src/shared.h".to_vec(), "f<int>".to_owned());
        let verdict = shard.verdict.as_mut().unwrap();
        (verdict.kind, verdict.total) = (VerdictKind::Mismatch, 1);
        let (pre, post) = (Some(Digest([10; 32])), Some(Digest([11; 32])));
        let (f, n) = (file.clone(), name.clone());
        verdict.findings =
            vec![Finding { kind, key: Some(key), file: f, pre, post, name: n, location: None }];
        for counter in &mut shard.counters {
            if ["verify.findings", "verify.findings.derived_changed"].contains(&&*counter.name) {
                counter.value = 1;
            }
        }
        let units = vec![Digest([12; 32])];
        let place = RowHolder { kind: HolderKind::Compiled, units, file: file.clone(), line: 1 };
        let pre = Some(RowSites { holders: vec![place], ..RowSites::default() });
        shard.differing_rows =
            Some(vec![DifferingRow { key, kind, assertion: false, file, name, pre, post: None }]);
    }

    #[test]
    fn wp477_ordinary_spelling_failures_keep_the_exact_post_slot_and_expected_key() {
        use super::super::{issues, publication};
        use slip_model::Status;
        use slip_model::declared::Declared;
        use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
        use slip_verify::run::migration::JudgeInput;
        use slip_verify::run::{Header, MapShard, Report};
        let [reader, old, new, key, image, plan, declared_id] =
            [1, 2, 3, 4, 5, 6, 7].map(|v| Digest([v; 32]));
        let declared = Declared::none();
        let header = Header {
            plan,
            round: 1,
            declared: declared_id,
            rules: declared.rules_id(),
            image: vec![],
            limit: 8,
            locate: 0,
            plan_observers: 1,
            run: b"/store/verify.run".to_vec(),
        };
        let input = FileRef { path: b"/src/shared.h".to_vec(), size: 17, content: new };
        let overlay = Overlay {
            edits: old,
            files: vec![OverlayFile {
                path: input.path.clone(),
                pre: Content { size: 9, content: old },
                post: Content { size: 17, content: new },
                spans: vec![OverlaySpan { pre_lo: 1, pre_hi: 2, post_lo: 1, post_hi: 10 }],
            }],
            spellings: vec![Obligation { file: 0, lo: 1, hi: 10, key }],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        // WP-799: the reader is verified, or rejected for a row that differs,
        // and then the comparison accepts it. The spelling counts all the same.
        let reasons = ["unseen", "denotes_other", "passed"];
        for (reason, differs) in reasons.into_iter().flat_map(|r| [(r, false), (r, true)]) {
            let mut report = Report::new(header.clone(), &declared);
            report.enable_migration_verdicts();
            report.overlay(image, &overlay);
            if reason != "unseen" || differs {
                let mut shard = verified_reader(reader, &header, image, &input, reason == "passed");
                if differs {
                    row_differs(&mut shard);
                }
                if reason == "unseen"
                    && let Some(spellings) = &mut shard.spellings
                {
                    spellings.failed.clear();
                }
                let pre = Some(MapShard::Read { status: Status::Ok, id: Digest([7; 32]) });
                report.add_at(0, &reader, b"/src/a.cpp", Some(&shard), pre);
            }
            let mut checked = report
                .migration_verdicts(JudgeInput {
                    plan,
                    declared: declared_id,
                    round: 1,
                    overlay: image,
                    sites: &[],
                })
                .unwrap();
            if reason == "unseen" {
                // The file appeared in a failed parse. With no rejected
                // reader to repair, the spelling must still be charged.
                checked.unparsed_files.insert(input.path.clone());
                assert!(issues::collect(&report, &checked, &overlay, true).is_empty());
            }
            let fold = issues::tests::fold_with_movers(&[key]);
            let plan = (&fold, [].as_slice());
            let mut verdict =
                publication::verdict_of(&report, &checked, &overlay, 1, BTreeSet::new(), plan);
            assert_eq!(verdict.rejected.contains_key(&reader), differs);
            assert_eq!(verdict.undecided.contains_key(&reader), differs);
            assert!(!differs || !verdict.accepts());
            // Without a source image to compare with, a reader is not judged.
            let gap = BTreeSet::from([reader]);
            let without = publication::verdict_of(&report, &checked, &overlay, 1, gap, plan);
            assert!(without.rejected.is_empty() && without.undecided.is_empty());
            verdict.accept(&super::super::second::tests::covered(reader));
            assert!(verdict.rejected.is_empty());
            if reason == "passed" {
                assert!(checked.failed_spellings.is_empty());
                assert!(verdict.accepts());
                continue;
            }
            assert_eq!(checked.failed_spellings, BTreeSet::from([0]));
            assert!(!verdict.accepts());
            let [row] = verdict.issues.as_slice() else { panic!("{verdict:?}") };
            assert!(
                matches!(row.source,issues::Source::Spelling{file:0,lo:1,hi:10,key:k} if k==key)
            );
            assert_eq!(row.evidence.get("why"), Some(&slip_model::json::Value::Str(reason.into())));
        }
    }

    /// What verify says of `reader` with these findings, and its shard.
    pub(in super::super) fn mismatching_reader(
        reader: Digest,
        findings: Vec<slip_model::verdict::Finding>,
    ) -> (slip_verify::run::Report, Shard) {
        use slip_model::Status;
        use slip_model::declared::Declared;
        use slip_model::verdict::{FindingKind, VerdictKind};
        use slip_verify::run::{Header, MapShard, Report};
        let declared = Declared::none();
        let header = Header {
            plan: Digest([6; 32]),
            round: 1,
            declared: Digest([7; 32]),
            rules: declared.rules_id(),
            image: vec![],
            limit: 8,
            locate: 0,
            plan_observers: 1,
            run: b"/store/verify.run".to_vec(),
        };
        let input = FileRef { path: b"/src/m.cpp".to_vec(), size: 17, content: Digest([3; 32]) };
        let mut shard = verified_reader(reader, &header, Digest([5; 32]), &input, true);
        shard.spellings = None;
        shard.binding.as_mut().unwrap().overlay = None;
        for c in &mut shard.counters {
            let of = |kind| findings.iter().filter(|f| f.kind == kind).count() as u64;
            c.value = match &*c.name {
                "verify.findings" => findings.len() as u64,
                "verify.findings.changed" => of(FindingKind::Changed),
                "verify.findings.indeterminate" => of(FindingKind::Indeterminate),
                _ => 0,
            };
        }
        let verdict = shard.verdict.as_mut().unwrap();
        verdict.kind = VerdictKind::Mismatch;
        verdict.total = findings.len() as u64;
        verdict.findings = findings;
        shard.validate().unwrap();
        let mut report = Report::new(header, &declared);
        report.enable_ladder_findings();
        let pre = Some(MapShard::Read { status: Status::Ok, id: Digest([7; 32]) });
        report.add_at(0, &reader, b"/src/m.cpp", Some(&shard), pre);
        // The fields are in the order of the report: one `mismatch`.
        assert_eq!(report.states(), [0, 0, 1, 0, 0, 0, 0], "{}", report.to_text());
        (report, shard)
    }

    /// The answers for an image that `reader` verified. It kept the name of
    /// `left`, as its stale row says.
    pub(in super::super) fn stale_reader(
        reader: Digest,
        left: Digest,
    ) -> (slip_verify::run::Report, slip_verify::run::migration::MigrationReport, Overlay) {
        use slip_model::Status;
        use slip_model::agreement::{How, Named, RuleUse, Use};
        use slip_model::declared::Declared;
        use slip_model::migrate::MigrateRule;
        use slip_model::overlay::{Content, OverlayFile};
        use slip_verify::ownership::OwnershipFoldResult;
        use slip_verify::run::migration::JudgeInput;
        use slip_verify::run::{Header, MapShard, Report};
        let [old, new, image, plan, declared_id] = [2, 3, 5, 6, 7].map(|v| Digest([v; 32]));
        let rule = MigrateRule::parse("acme", "legacy").unwrap().to_key_rule();
        let declared = Declared::new(vec![rule], vec![], vec![], vec![]).unwrap();
        let header = Header {
            plan,
            round: 1,
            declared: declared_id,
            rules: declared.rules_id(),
            image: vec![],
            limit: 8,
            locate: 0,
            plan_observers: 1,
            run: b"/store/verify.run".to_vec(),
        };
        let input = FileRef { path: b"/src/m.cpp".to_vec(), size: 17, content: new };
        let overlay = Overlay {
            edits: old,
            files: vec![OverlayFile {
                path: input.path.clone(),
                pre: Content { size: 17, content: old },
                post: Content { size: 17, content: new },
                spans: vec![],
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        let mut report = Report::new(header.clone(), &declared);
        report.enable_migration_verdicts();
        report.overlay(image, &overlay);
        let mut shard = verified_reader(reader, &header, image, &input, true);
        shard.spellings = None;
        shard.ownership = Some(vec![]);
        let name = "legacy::f()".to_owned();
        shard.rule_use = Some(RuleUse {
            rules: header.rules,
            uses: vec![Use { rule: 0, via: 0, direct: 1, kept_via: 0 }],
            kept: vec![],
            named: vec![Named { how: How::Direct, rule: 0, key: left, keyed: true, name }],
            named_more: [0; 3],
            created: vec![],
        });
        let pre = Some(MapShard::Read { status: Status::Ok, id: Digest([7; 32]) });
        report.add_at(0, &reader, b"/src/m.cpp", Some(&shard), pre);
        report.set_ownership(OwnershipFoldResult {
            folded_observers: 1,
            ..OwnershipFoldResult::default()
        });
        assert_eq!(report.stale().len(), 1, "{:?}", report.states());
        let checked = report
            .migration_verdicts(JudgeInput {
                plan,
                declared: declared_id,
                round: 1,
                overlay: image,
                sites: &[],
            })
            .unwrap();
        (report, checked, overlay)
    }

    /// The only reader verifies, no spelling fails and every other fact lets
    /// both drivers publish. Its stale row decides, and only for a mover.
    #[test]
    fn wp571_a_verified_image_that_splits_a_mover_is_refuted() {
        use super::super::issues::{self, SPLIT};
        use super::super::publication::{self, Decision};
        let [reader, left, other] = [1, 4, 8].map(|v| Digest([v; 32]));
        let (report, checked, overlay) = stale_reader(reader, left);
        for (mover, splits) in [(left, true), (other, false)] {
            let fold = issues::tests::fold_with_movers(&[mover]);
            let none = BTreeSet::new();
            let plan = (&fold, [].as_slice());
            let verdict =
                publication::verdict_of(&report, &checked, &overlay, 1, none.clone(), plan);
            assert!(verdict.rejected.is_empty() && verdict.missing.is_empty(), "{verdict:?}");
            let expected = if splits { Decision::Repair } else { Decision::Publish };
            assert_eq!(publication::decide(&none, &none, Some(&verdict)), expected);
            assert_eq!(super::super::sweep::publishable(&checked, &verdict, 0, 1), !splits);
            let named: Vec<_> = verdict.issues.iter().map(|i| (i.cause, i.entity)).collect();
            assert_eq!(named, if splits { vec![(SPLIT, Some(left))] } else { vec![] });
        }
    }
}

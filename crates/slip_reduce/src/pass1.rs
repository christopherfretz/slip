//! The first pass (`spec/edits.md` §5.1, §5.3, §5.6): each shard checked,
//! its subjects, links, rules and group ties joined in memory, its claims,
//! reports, `changed` entries, failures and files collapsed into the run's
//! records.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::edits::{
    Edits, GroupMember, InsertStance, Piece, PinEntry, PinSite, Place, Reason, Stance,
};
use slip_model::editset::InsertSite;
use slip_model::keys::Rule;
use slip_model::transform::{Transform, is_file_path};
use slip_model::{Digest, Phase, Shard, Status};

use crate::groups::Ties;
use crate::meter::{Held, Meter};
use crate::records::{
    ClaimVal, Entry, FailVal, IEntry, ISite, KPiece, Key, NOTES_MAX, PinVal, RefusalK, Sample,
    Site, Val, identity, insert_identity, insert_variant, variant,
};
use crate::runs::BasisEntry;
use crate::subjects::SubjectJoin;
use crate::{ClaimAlternative, Shards};

/// What the first pass reads of the request and the shards.
pub(crate) struct Ctx<'a> {
    pub request: &'a Transform,
    pub request_id: Digest,
    pub round: u64,
    pub shards: &'a dyn Shards,
    pub meter: &'a Meter,
}

/// Counts of the first pass (§6.3).
#[derive(Clone, Debug, Default)]
pub(crate) struct Stats {
    pub ok: u64,
    pub failed_runs: u64,
    pub claims: u64,
    /// By stance: replace, keep, refuse, unresolved.
    pub by_stance: [u64; 4],
}

/// What is held in memory across shards (§5.6): joined subjects, links,
/// rules and group ties, and the shard counters' sums.
#[derive(Clone, Debug, Default)]
pub(crate) struct Joined {
    pub subjects: BTreeMap<Digest, SubjectJoin>,
    pub links: BTreeSet<(Digest, Digest)>,
    pub rules: BTreeSet<Rule>,
    pub ties: Ties,
    pub counters: BTreeMap<String, u64>,
    pub stats: Stats,
    /// First decoded shard's `(index, base_image)` for mixed-image basis check
    /// (`spec/edits.md` §8, M4; WP-464).
    pub base_image: Option<(usize, Option<Digest>)>,
    /// Least `(index, message)` where a shard's `base_image` disagreed with an
    /// earlier shard's (internal consistency error, never a site outcome).
    pub base_image_conflict: Option<(usize, String)>,
    /// The answers to the request's `free_in` (§9.5, WP-943).
    pub free_in: FreeInJoin,
}

/// The join of the shards' `free_in` sections (`spec/edits.md` §9.5).
#[derive(Clone, Debug, Default)]
pub(crate) struct FreeInJoin {
    /// The shards that have the section.
    pub answers: u64,
    /// The indices of the namespaces some observer declares.
    pub declared: BTreeSet<u64>,
    /// The observers that found the new name taken.
    pub taken: Sample,
}

/// §6.3: a shard counter named `api.*` or `edits.*` is summed; for
/// `api.peak_bytes` the largest is kept.
fn add_counter(counters: &mut BTreeMap<String, u64>, name: &str, value: u64) {
    if !(name.starts_with("api.") || name.starts_with("edits.")) {
        return;
    }
    let slot = counters.entry(name.to_owned()).or_insert(0);
    *slot = if name == "api.peak_bytes" { (*slot).max(value) } else { slot.saturating_add(value) };
}

impl Joined {
    pub fn join(&mut self, other: Joined) {
        for (id, s) in other.subjects {
            match self.subjects.get_mut(&id) {
                Some(mine) => mine.join(&s),
                None => {
                    self.subjects.insert(id, s);
                }
            }
        }
        self.links.extend(other.links);
        self.free_in.answers += other.free_in.answers;
        self.free_in.declared.extend(other.free_in.declared);
        self.free_in.taken.join(&other.free_in.taken);
        self.rules.extend(other.rules);
        self.ties.join(other.ties);
        for (name, v) in other.counters {
            add_counter(&mut self.counters, &name, v);
        }
        let (a, b) = (&mut self.stats, other.stats);
        a.ok += b.ok;
        a.failed_runs += b.failed_runs;
        a.claims += b.claims;
        for (x, y) in a.by_stance.iter_mut().zip(b.by_stance) {
            *x += y;
        }
        if let Some((idx, img)) = other.base_image {
            self.record_base_image(idx, img);
        }
        if let Some((idx, msg)) = other.base_image_conflict
            && self.base_image_conflict.as_ref().is_none_or(|(cur, _)| idx < *cur)
        {
            self.base_image_conflict = Some((idx, msg));
        }
    }

    /// Records the base image observed by shard `index` and flags an internal
    /// consistency error if the basis mixes images (`spec/edits.md` §8, M4).
    pub fn record_base_image(&mut self, index: usize, image: Option<Digest>) {
        match self.base_image {
            None => self.base_image = Some((index, image)),
            Some((_, expected)) if expected == image => {}
            Some((_, expected)) => {
                if self.base_image_conflict.as_ref().is_none_or(|(cur, _)| index < *cur) {
                    let show = |x: Option<Digest>| match x {
                        None => "base T(0)".to_owned(),
                        Some(id) => format!("image {id}"),
                    };
                    self.base_image_conflict = Some((
                        index,
                        format!(
                            "mixed-image basis: shard observes {}, earlier shard observed {}",
                            show(image),
                            show(expected),
                        ),
                    ));
                }
            }
        }
    }

    /// The least observer index whose subject's rule disagrees with an
    /// earlier observer's, and the subject (§5.2 rule 1).
    pub fn rule_conflict(&self) -> Option<(u64, Digest)> {
        self.subjects.iter().filter_map(|(id, s)| s.conflict.map(|c| (c, *id))).min()
    }
}

/// The site of a place of `edits`, by path.
fn site_of(edits: &Edits, p: &Place) -> Site {
    // `Shard::validate` made every place's file an index of `files`.
    Site { path: edits.files[p.file as usize].path.clone(), lo: p.lo, hi: p.hi }
}

pub(crate) fn kpieces(edits: &Edits, pieces: &[Piece]) -> Vec<KPiece> {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Literal(b) => KPiece::Literal(b.clone()),
            Piece::Copy(place) => KPiece::Copy(site_of(edits, place)),
            Piece::Spelled { key, text } => KPiece::Spelled { key: *key, text: text.clone() },
            Piece::Identifier { text, key } => KPiece::Identifier { text: text.clone(), key: *key },
            Piece::Dependent { text, was } => {
                KPiece::Dependent { text: text.clone(), was: was.clone() }
            }
        })
        .collect()
}

/// What base image (if any) a decoded shard observed (`spec/edits.md` §8.7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ObservedImage {
    /// No shard was present for this observer.
    Absent,
    /// Decoded shard observed `T(0)` (`shard.base_image == None`).
    Base,
    /// Decoded shard observed image `id` (`shard.base_image == Some(id)`).
    Image(Digest),
}

impl ObservedImage {
    fn from_shard(base_image: Option<Digest>) -> Self {
        match base_image {
            None => Self::Base,
            Some(id) => Self::Image(id),
        }
    }
}

/// A shard read and checked: its basis entry, and the shard if it is `ok`,
/// counted as held (`reduce.peak.sections`) while it is.
pub(crate) struct Read<'a> {
    pub entry: BasisEntry,
    pub shard: Option<Shard>,
    /// Base image observed by this shard, or [`ObservedImage::Absent`].
    pub base_image: ObservedImage,
    pub _held: Option<Held<'a>>,
}

impl Read<'_> {
    fn unparsed(observer: Digest, base_image: ObservedImage) -> Self {
        Self { entry: BasisEntry { observer, shard: None }, shard: None, base_image, _held: None }
    }
}

/// Decodes the bytes a store gave for a shard, and their content id: the
/// trailer, the digest of every byte before it, which the container's
/// reader has checked (`spec/core.md` §5). One read gives both, so the
/// id is of the very bytes decoded (landed WP-062 §1).
pub(crate) fn decode(bytes: &[u8]) -> Result<(Shard, Digest), String> {
    let shard = Shard::from_bytes(bytes).map_err(|e| format!("the shard is not valid: {e}"))?;
    let mut id = [0u8; 32];
    // A file the reader accepts ends in its 32-byte trailer.
    id.copy_from_slice(&bytes[bytes.len() - 32..]);
    Ok((shard, Digest(id)))
}

/// Opens and checks the shard at `index` (§5.1). `Err` is the message of
/// an `Input` error naming the shard's observer.
pub(crate) fn read<'a>(ctx: &Ctx<'a>, index: usize) -> Result<Read<'a>, String> {
    let observer = ctx.shards.observer(index);
    let Some(bytes) =
        ctx.shards.open(index).map_err(|e| format!("the shard cannot be read: {e}"))?
    else {
        return Ok(Read::unparsed(observer, ObservedImage::Absent));
    };
    let (shard, id) = decode(&bytes)?;
    let held = ctx.meter.sections.hold();
    drop(bytes);
    if shard.observer != observer {
        return Err("the shard is of another observer".into());
    }
    if shard.phase != Phase::Map {
        return Err("the shard is not of phase map".into());
    }
    if shard.round != ctx.round {
        return Err(format!("the shard is of round {}, not {}", shard.round, ctx.round));
    }
    let observed_base_image = ObservedImage::from_shard(shard.base_image);
    if shard.outcome.status != Status::Ok {
        return Ok(Read::unparsed(observer, observed_base_image));
    }
    let Some(edits) = &shard.edits else {
        return Err("an ok shard has no edits section".into());
    };
    if edits.transform != ctx.request_id {
        return Err("the edits section is of another transform request".into());
    }
    // The shard's reader checks that `inputs` is sorted, not that its paths
    // are canonical (landed WP-062 §2): reduce checks them, as it checks
    // `edits.files`, before comparing the two.
    for (j, f) in shard.inputs.iter().flatten().enumerate() {
        if !is_file_path(&f.path) {
            return Err(format!("inputs[{j}] is not a canonical absolute path of a file"));
        }
    }
    for (j, f) in edits.files.iter().enumerate() {
        if !is_file_path(&f.path) {
            return Err(format!("edits.files[{j}] is not a canonical absolute path of a file"));
        }
        if let Some(inputs) = &shard.inputs {
            match inputs.binary_search_by(|i| i.path.cmp(&f.path)) {
                Ok(k) if inputs[k] == *f => {}
                Ok(_) => return Err(format!("edits.files[{j}] disagrees with the shard's inputs")),
                Err(_) => return Err(format!("edits.files[{j}] is not in the shard's inputs")),
            }
        }
    }
    // §5.1: a rule that no rule table may hold (`spec/verify.md` §2.1,
    // `Rule::refusal`) is not an observer's to give.
    free_in_answers(ctx, edits)?;
    for (j, r) in edits.renamed.iter().enumerate() {
        if let Some(what) = r.refusal() {
            return Err(format!("edits.renamed[{j}] is a rule no table may hold: {what}"));
        }
    }
    for (j, s) in edits.subjects.iter().enumerate() {
        if let Some(what) = s.rule.as_ref().and_then(Rule::refusal) {
            return Err(format!("edits.subjects[{j}].rule is a rule no table may hold: {what}"));
        }
    }
    let is_subject = |k: &Digest| edits.subjects.binary_search_by(|s| s.id.cmp(k)).is_ok();
    for (j, l) in edits.links.iter().enumerate() {
        if !is_subject(&l.a) || !is_subject(&l.b) {
            return Err(format!("edits.links[{j}] names a key that is no subject of the shard"));
        }
    }
    for (j, c) in edits.claims.iter().enumerate() {
        if !c.subjects.iter().all(is_subject) {
            return Err(format!("edits.claims[{j}] names a key that is no subject of the shard"));
        }
        if c.stance == Stance::Replace
            && !ctx.request.ownership.is_owned(&edits.files[c.file as usize].path)
        {
            return Err(format!(
                "edits.claims[{j}] replaces bytes of a file the request does not own"
            ));
        }
    }
    for (j, c) in edits.insertions.iter().enumerate() {
        if !c.subjects.iter().all(is_subject) {
            return Err(format!(
                "edits.insertions[{j}] names a key that is no subject of the shard"
            ));
        }
        if c.stance == InsertStance::Insert
            && !ctx.request.ownership.is_owned(&edits.files[c.file as usize].path)
        {
            return Err(format!(
                "edits.insertions[{j}] inserts into a file the request does not own"
            ));
        }
    }
    Ok(Read {
        entry: BasisEntry { observer, shard: Some(id) },
        shard: Some(shard),
        base_image: observed_base_image,
        _held: Some(held),
    })
}

fn put(records: &mut BTreeMap<Key, Val>, key: Key, val: Val) -> Result<(), String> {
    if let Some(v) = records.get_mut(&key) {
        v.join(&val)
    } else {
        records.insert(key, val);
        Ok(())
    }
}

/// Looks up a pin set in a shard's sorted section 46 (`pins`).
fn lookup_pins(pins: Option<&[PinEntry]>, site: PinSite) -> Option<PinVal> {
    let entries = pins?;
    entries
        .binary_search_by_key(&site, |e| e.site)
        .ok()
        .map(|i| (entries[i].pins.clone(), entries[i].reasons.clone()))
}

fn checked_alternatives<'a>(
    ctx: &Ctx<'a>,
    index: usize,
    id: Option<Digest>,
    edits: &Edits,
) -> Result<BTreeMap<Place, &'a ClaimAlternative>, String> {
    let mut alternatives = BTreeMap::new();
    for candidate in ctx.shards.claim_alternatives(index) {
        if Some(candidate.shard) != id
            || !ctx.request.indivisible
            || ctx.request.script.as_ref().is_none_or(|s| s.file != b"<migrate>")
            || edits.failure.is_some()
        {
            return Err("a judge alternative is not bound to this migration shard".into());
        }
        let file = edits.files.binary_search_by(|f| f.path.cmp(&candidate.file.path));
        let Ok(file) = file else {
            return Err("a judge alternative names no map file".into());
        };
        if edits.files[file] != candidate.file
            || !ctx.request.ownership.is_owned(&candidate.file.path)
            || candidate.lo >= candidate.hi
            || candidate.replacement.as_ref().is_some_and(Vec::is_empty)
        {
            return Err("a judge alternative has no exact owned file range".into());
        }
        let place = Place { file: file as u64, lo: candidate.lo, hi: candidate.hi };
        let site = (place.file, place.lo, place.hi);
        let first = edits.claims.partition_point(|c| (c.file, c.lo, c.hi) < site);
        let mut claims = edits.claims[first..].iter().take_while(|c| (c.file, c.lo, c.hi) == site);
        let valid = claims.next().is_some_and(|c| {
            c.stance == candidate.original && c.stance != Stance::Unresolved && c.tiers == 1
        });
        if !valid || claims.next().is_some() || alternatives.insert(place, candidate).is_some() {
            return Err("a judge alternative must name exactly one original tier-0 claim".into());
        }
    }
    Ok(alternatives)
}

/// §5.1 (WP-943): a shard answers `free_in` exactly when the request has
/// it and its run did not fail, and only of the namespaces it lists.
fn free_in_answers(ctx: &Ctx<'_>, edits: &Edits) -> Result<(), String> {
    let wanted = ctx.request.rename.as_ref().map_or(0, |r| r.free_in.len());
    match &edits.free_in {
        None if wanted > 0 && edits.failure.is_none() => {
            Err("the request has free_in and the shard no free_in section".into())
        }
        Some(_) if wanted == 0 => {
            Err("the shard has a free_in section and the request no free_in".into())
        }
        Some(f) if f.declared.iter().any(|&i| i >= wanted as u64) => {
            Err("free_in.declared names a namespace the request does not".into())
        }
        _ => Ok(()),
    }
}

/// Folds an `ok` shard, checked by [`read`], into a run.
#[allow(clippy::too_many_lines)]
pub(crate) fn fold(
    ctx: &Ctx<'_>,
    position: usize,
    shard: &Shard,
    shard_id: Option<Digest>,
    records: &mut BTreeMap<Key, Val>,
    joined: &mut Joined,
) -> Result<(), String> {
    let Some(edits) = &shard.edits else { return Ok(()) };
    let alternatives = checked_alternatives(ctx, position, shard_id, edits)?;
    let index = position as u64;
    let shard_pins = shard.pins.as_deref();
    // WP-193 FR4 (OPEN-1): a namespace migration's shard (section 41) carries a
    // pin vocabulary: its subjects are unit keys a `stay` names.
    let vocab = shard.consulted.is_some();
    joined.stats.ok += 1;
    for c in &shard.counters {
        add_counter(&mut joined.counters, &c.name, c.value);
    }
    for f in &edits.files {
        put(
            records,
            Key::File { path: f.path.clone(), size: f.size, content: f.content },
            Val::File,
        )?;
    }
    if let Some(f) = &edits.failure {
        joined.stats.failed_runs += 1;
        let key = Key::Failure {
            kind: f.kind,
            message: f.message.clone(),
            place: f.place.as_ref().map(|p| (p.file.clone(), p.line, p.column)),
        };
        let refusal = f.refusal.as_ref().map(|r| RefusalK {
            function: r.function.clone(),
            errc: r.errc.clone(),
            message: r.message.clone(),
            subject: r.subject.as_ref().map(|p| site_of(edits, p)),
        });
        let val = Val::Failure(FailVal {
            sample: Sample::one(index),
            from: index,
            rendered: f.rendered.clone(),
            refusal,
        });
        return put(records, key, val);
    }
    // Claims are sorted by site first (§4.7): the claims of one site are
    // adjacent.
    let mut at = 0;
    while at < edits.claims.len() {
        let c0 = &edits.claims[at];
        let end = at
            + edits.claims[at..]
                .iter()
                .take_while(|c| (c.file, c.lo, c.hi) == (c0.file, c0.lo, c0.hi))
                .count();
        let site = Site { path: edits.files[c0.file as usize].path.clone(), lo: c0.lo, hi: c0.hi };
        let alone = end - at == 1;
        let mut variants = Vec::new();
        for c in &edits.claims[at..end] {
            let place = Place { file: c.file, lo: c.lo, hi: c.hi };
            let (stance, pieces, reason) = match alternatives.get(&place) {
                Some(candidate) => match &candidate.replacement {
                    Some(bytes) => {
                        (Stance::Replace, vec![KPiece::Literal(bytes.clone())], Reason::None)
                    }
                    None => (Stance::Keep, Vec::new(), Reason::None),
                },
                None => (c.stance, kpieces(edits, &c.pieces), c.reason),
            };
            joined.stats.claims += 1;
            joined.stats.by_stance[stance as usize] += 1;
            if !alone {
                variants.push(variant(&site, stance, &pieces));
            }
            let key = Key::Claim { site: site.clone(), entry: Entry::Claim { stance, pieces } };
            let pins = if stance == Stance::Refuse {
                lookup_pins(shard_pins, PinSite::Range(place))
            } else {
                None
            };
            let val = Val::Claim(ClaimVal {
                subjects: c.subjects.clone(),
                tiers: c.tiers,
                macro_site: c.macro_site.clone(),
                reason,
                notes: c.notes.iter().take(NOTES_MAX).cloned().collect(),
                votes: c.votes,
                sample: Sample::one(index),
                single: if alone { Sample::one(index) } else { Sample::default() },
                pins,
                vocab,
            });
            put(records, key, val)?;
        }
        if !alone {
            variants.sort_unstable();
            variants.dedup();
            put(
                records,
                Key::Claim { site, entry: Entry::Observed(variants) },
                Val::Sample(Sample::one(index)),
            )?;
        }
        at = end;
    }
    // Judge-generated insertion proposals share the exact map's file
    // table and the usual insertion checks, without changing its basis id.
    if let Some(ladders) = ctx.shards.site_ladders() {
        let renamed =
            ladders.renamed.iter().filter(|(site, _)| !ladders.nominations.contains_key(*site));
        let directives = ladders.nominations.iter().chain(renamed).filter_map(|(site, &reader)| {
            (reader == shard.observer).then_some((site, slip_model::edits::tiers::T0))
        });
        for (site, tier) in ladders
            .body_claims(shard.observer)
            .map(|site| (site, slip_model::edits::tiers::T2))
            .chain(directives)
        {
            let ladder = &ladders.sites[&crate::ladder::Site::Range(site.clone())];
            let f = shard
                .inputs
                .iter()
                .flatten()
                .find(|f| f.path == site.path)
                .ok_or("missing macro definition input")?;
            if !ctx.request.ownership.is_owned(&site.path) || site.lo >= site.hi || site.hi > f.size
            {
                return Err("invalid macro definition site".into());
            }
            put(
                records,
                Key::File { path: f.path.clone(), size: f.size, content: f.content },
                Val::File,
            )?;
            // Keep the same checked comparison range at zero, including
            // when the body was the map's only write.
            let (stance, pieces) = match ladder.chosen() {
                crate::ladder::Rung::Write { token: None, pieces } => {
                    (Stance::Replace, pieces.clone())
                }
                crate::ladder::Rung::Base => (Stance::Keep, Vec::new()),
                crate::ladder::Rung::Write { token: Some(_), .. } => {
                    return Err("invalid macro body rung".into());
                }
            };
            put(
                records,
                Key::Claim { site: site.clone(), entry: Entry::Claim { stance, pieces } },
                Val::Claim(ClaimVal {
                    subjects: ladder.subjects.iter().copied().collect(),
                    tiers: tier,
                    macro_site: None,
                    reason: Reason::None,
                    notes: vec![],
                    votes: 1,
                    sample: Sample::one(index),
                    single: Sample::one(index),
                    pins: None,
                    vocab,
                }),
            )?;
        }
        for slot in &ladders.repairs {
            let Ok(file) = edits.files.binary_search_by(|f| f.path.cmp(&slot.path)) else {
                continue;
            };
            let ladder = &ladders.sites[&crate::ladder::Site::Insert(slot.clone())];
            let crate::ladder::Rung::Write { token: Some(token), pieces } = ladder.chosen() else {
                continue;
            };
            if !ctx.request.ownership.is_owned(&slot.path)
                || token.lo >= token.hi
                || token.hi > edits.files[file].size
                || slot.at > edits.files[file].size
            {
                return Err("invalid migration repair placement".into());
            }
            put(
                records,
                Key::InsertClaim {
                    site: slot.clone(),
                    entry: IEntry::Claim {
                        stance: InsertStance::Insert,
                        token: Some(*token),
                        pieces: pieces.clone(),
                    },
                },
                Val::Claim(ClaimVal {
                    subjects: ladder.subjects.iter().copied().collect(),
                    tiers: slip_model::edits::tiers::T0,
                    macro_site: None,
                    reason: Reason::None,
                    notes: vec![],
                    votes: 1,
                    sample: Sample::one(index),
                    single: Sample::one(index),
                    pins: None,
                    vocab,
                }),
            )?;
        }
    }
    // Insertion claims are sorted by `(file, at, side, rank)` first (§4.7):
    // the claims of one insertion site are adjacent.
    let mut iat = 0;
    while iat < edits.insertions.len() {
        let c0 = &edits.insertions[iat];
        let end = iat
            + edits.insertions[iat..]
                .iter()
                .take_while(|c| {
                    (c.file, c.at, c.side, c.rank) == (c0.file, c0.at, c0.side, c0.rank)
                })
                .count();
        let site = ISite {
            path: edits.files[c0.file as usize].path.clone(),
            at: c0.at,
            side: c0.side,
            rank: c0.rank,
        };
        let alone = end - iat == 1;
        let mut variants = Vec::new();
        for c in &edits.insertions[iat..end] {
            let pieces = kpieces(edits, &c.pieces);
            if !alone {
                variants.push(insert_variant(&site, c.stance, c.token, &pieces));
            }
            let key = Key::InsertClaim {
                site: site.clone(),
                entry: IEntry::Claim { stance: c.stance, token: c.token, pieces },
            };
            let pins = if c.stance == InsertStance::Refuse {
                lookup_pins(
                    shard_pins,
                    PinSite::Insert(InsertSite {
                        file: c.file,
                        at: c.at,
                        side: c.side,
                        rank: c.rank,
                    }),
                )
            } else {
                None
            };
            let val = Val::Claim(ClaimVal {
                subjects: c.subjects.clone(),
                tiers: c.tiers,
                macro_site: c.macro_site.clone(),
                reason: c.reason,
                notes: c.notes.iter().take(NOTES_MAX).cloned().collect(),
                votes: c.votes,
                sample: Sample::one(index),
                single: if alone { Sample::one(index) } else { Sample::default() },
                pins,
                vocab,
            });
            put(records, key, val)?;
        }
        if !alone {
            variants.sort_unstable();
            variants.dedup();
            put(
                records,
                Key::InsertClaim { site, entry: IEntry::Observed(variants) },
                Val::Sample(Sample::one(index)),
            )?;
        }
        iat = end;
    }
    for r in &edits.reports {
        let key = Key::Report {
            place: r.place.as_ref().map(|p| site_of(edits, p)),
            severity: r.severity,
            message: r.message.clone(),
            attached: r.attached,
        };
        put(records, key, Val::Sample(Sample::one(index)))?;
    }
    for c in &edits.changed {
        let key =
            Key::Changed { key: c.key, place: site_of(edits, &c.place), reason: c.reason.clone() };
        put(records, key, Val::Sample(Sample::one(index)))?;
    }
    for i in &edits.instances {
        let key = Key::Instance {
            place: site_of(edits, &i.place),
            spec: i.spec,
            display: i.display.clone(),
            subjects: i.subjects.clone(),
        };
        put(records, key, Val::Sample(Sample::one(index)))?;
    }
    joined.rules.extend(edits.renamed.iter().cloned());
    if let Some(f) = &edits.free_in {
        joined.free_in.answers += 1;
        joined.free_in.declared.extend(f.declared.iter().copied());
        if f.taken {
            joined.free_in.taken.join(&Sample::one(index));
        }
    }
    let taken = edits.free_in.as_ref().is_some_and(|f| f.taken);
    for s in &edits.subjects {
        let mine = SubjectJoin::of_record(s, index, taken);
        match joined.subjects.get_mut(&s.id) {
            Some(j) => j.join(&mine),
            None => {
                joined.subjects.insert(s.id, mine);
            }
        }
    }
    joined.links.extend(edits.links.iter().map(|l| (l.a, l.b)));
    if !ctx.request.indivisible {
        for g in &edits.groups {
            let members: Vec<Digest> = g
                .iter()
                .map(|&m| {
                    let c = &edits.claims[m as usize];
                    let site = Site {
                        path: edits.files[c.file as usize].path.clone(),
                        lo: c.lo,
                        hi: c.hi,
                    };
                    identity(&site, &kpieces(edits, &c.pieces))
                })
                .collect();
            joined.ties.tie(&members);
        }
        for g in &edits.insert_groups {
            let members: Vec<Digest> = g
                .iter()
                .map(|&m| match m {
                    GroupMember::Replace(idx) => {
                        let c = &edits.claims[idx as usize];
                        let site = Site {
                            path: edits.files[c.file as usize].path.clone(),
                            lo: c.lo,
                            hi: c.hi,
                        };
                        identity(&site, &kpieces(edits, &c.pieces))
                    }
                    GroupMember::Insert(idx) => {
                        let c = &edits.insertions[idx as usize];
                        let site = ISite {
                            path: edits.files[c.file as usize].path.clone(),
                            at: c.at,
                            side: c.side,
                            rank: c.rank,
                        };
                        let tok = c.token.expect("validated insert group member has a bound token");
                        insert_identity(&site, tok, &kpieces(edits, &c.pieces))
                    }
                })
                .collect();
            joined.ties.tie(&members);
        }
    }
    Ok(())
}

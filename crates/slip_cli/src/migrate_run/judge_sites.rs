//! Map-worker offers for one D-1 basis. The ordinary claims retain their
//! refusal and pins until the reducer has a usable candidate.

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::spelling::Requirement;
use slip_model::edits::{Piece, Place, Stance};
use slip_model::editset::{Cause, EditSet};
use slip_model::overlay::{Obligation, Overlay, SpellingRole};
use slip_model::transform::is_file_path;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, FileRef, Shard};
use slip_reduce::ClaimAlternative;
use slip_refactor::relocate::requalify::{
    ExpectedBinding, JudgeAction, JudgeCertificate, JudgeRung, JudgeSite,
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
    pub file: FileRef,
    pub lo: u32,
    pub hi: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Offer {
    pub site: Site,
    pub original: Stance,
    pub start: JudgeRung,
    pub candidates: Vec<Candidate>,
}

pub(crate) fn encode(sites: &[JudgeSite]) -> Vec<u8> {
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

fn wire_error(error: slip_model::wire::Error) -> String {
    format!("migration judge offers: {error}")
}

pub(super) fn decode(bytes: &[u8]) -> Result<Vec<Offer>, String> {
    let mut d = Decoder::new(bytes);
    let n = d.count().map_err(wire_error)?;
    let mut offers = Vec::new();
    let mut sites = BTreeSet::new();
    for _ in 0..n {
        let path = d.bytes().map_err(wire_error)?.to_vec();
        let file_size = d.uv().map_err(wire_error)?;
        let content = d.digest().map_err(wire_error)?;
        let lo =
            u32::try_from(d.uv().map_err(wire_error)?).map_err(|_| "judge site lo exceeds u32")?;
        let hi =
            u32::try_from(d.uv().map_err(wire_error)?).map_err(|_| "judge site hi exceeds u32")?;
        let original = match d.u8().map_err(wire_error)? {
            x if x == Stance::Keep as u8 => Stance::Keep,
            x if x == Stance::Replace as u8 => Stance::Replace,
            x if x == Stance::Refuse as u8 => Stance::Refuse,
            _ => return Err("invalid original judge stance".into()),
        };
        let start = read_rung(&mut d)?;
        let n = d.count().map_err(wire_error)?;
        if !is_file_path(&path) || lo >= hi || u64::from(hi) > file_size || n == 0 {
            return Err("invalid physical judge site".into());
        }
        let site = Site { file: FileRef { path, size: file_size, content }, lo, hi };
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
    d.finish().map_err(wire_error)?;
    Ok(offers)
}

#[derive(Default)]
pub(super) struct Offers {
    readers: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
    shards: BTreeMap<Digest, Digest>,
    by_site: BTreeMap<Site, BTreeMap<Digest, Offer>>,
}

impl Offers {
    pub fn add_readers(&mut self, observers: &[super::UnitTrack]) {
        for observer in observers {
            for path in &observer.inputs {
                self.readers.entry(path.clone()).or_default().insert(observer.observer);
            }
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
        for offer in decode(raw)? {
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
            if !claims.next().is_some_and(|c| c.stance == offer.original && c.tiers == 1)
                || claims.next().is_some()
            {
                // A later claim with this site's coordinates won or added a
                // second reading. Keep ordinary agreement for that site.
                continue;
            }
            self.by_site.entry(offer.site.clone()).or_default().insert(shard.observer, offer);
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
                    || divergent.contains(&(&site.file, site.lo, site.hi));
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
                    file: site.file.clone(),
                    lo: u64::from(site.lo),
                    hi: u64::from(site.hi),
                    original: choice.offers[&observer].original,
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
    offers: &'a BTreeMap<Digest, Offer>,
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

fn post_range(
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
    if set.edits.iter().flat_map(|e| &e.pieces).any(|p| {
        matches!(p, Piece::Copy(copy)
            if copy.file == place.file && copy.lo < place.hi && place.lo < copy.hi)
    }) {
        return None;
    }
    let (lo, hi) =
        match action {
            JudgeAction::Keep => {
                set.kept.binary_search(&place).ok()?;
                record.kept_post_range(place.lo, place.hi)?
            }
            JudgeAction::Replace(text) => {
                let span =
                    record.spans.iter().find(|s| s.pre_lo == place.lo && s.pre_hi == place.hi)?;
                if span.post_hi - span.post_lo != text.len() as u64 || !set.edits.iter().any(|e| {
                    e.file == place.file
                        && e.lo == place.lo
                        && e.hi == place.hi
                        && matches!(e.pieces.as_slice(), [Piece::Literal(bytes)] if bytes == text)
                }) {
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
    let unqualified: BTreeSet<_> = overlay.spellings.iter().copied().collect();
    let work: Vec<_> = choices
        .iter()
        .map(|(site, choice)| (site, choice, post_range(set, overlay, site, choice.joined.action)))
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
    sites
}

#[derive(Clone)]
pub(super) struct Joined<'a> {
    pub rung: JudgeRung,
    pub action: &'a JudgeAction,
    pub readings: BTreeMap<Digest, &'a Candidate>,
}

/// Choose from the intersection of the complete set of reader offers.
pub(super) fn choose<'a>(
    readers: &BTreeSet<Digest>,
    offers: &'a BTreeMap<Digest, Offer>,
    after: Option<JudgeRung>,
    tried: &[JudgeAction],
) -> Option<Joined<'a>> {
    if readers.is_empty()
        || readers.len() != offers.len()
        || readers.iter().any(|id| !offers.contains_key(id))
    {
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
                .map(|(&id, offer)| {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_ladder_requires_one_action_for_every_reader() {
        use JudgeRung::{Full, Relative, Reroot, Rooted};

        let a = Digest([1; 32]);
        let b = Digest([2; 32]);
        let site = Site {
            file: FileRef { path: b"/src/header.h".to_vec(), size: 8, content: Digest([3; 32]) },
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
        let offers = BTreeMap::from([
            (a, offer(a, Reroot, &[(Reroot, b"n::x"), (Relative, b"to::x"), (Rooted, b"::to::x")])),
            (b, offer(b, Relative, &[(Relative, b"m::x"), (Full, b"to::x"), (Rooted, b"::to::x")])),
        ]);
        let readers = BTreeSet::from([a, b]);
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
}

#[cfg(test)]
#[path = "../../../../evidence/201-dependent-anchor-gates/join_probe.rs"]
mod join_probe;

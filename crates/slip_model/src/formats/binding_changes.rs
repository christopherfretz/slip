//! Section 66, the ignorable binding witnesses of a verify shard.

use std::collections::BTreeSet;

use crate::json::Value;
use crate::relaxed::{
    BindingChange, BindingEvidence, CandidateDirection, SelectionOutcome, SelectionTarget,
};
use crate::verdict::{FindingKind, VerdictKind};
use crate::wire::{Decoder, Encoder};
use crate::{Digest, Phase, Shard, Status};

use super::At;
use super::common::{
    JResult, Result, dec_list, dec_opt, json_digest, json_opt, json_uv, malformed, object,
    read_bool, read_digest, read_list, read_opt, read_record, read_str, read_uv,
};

pub(super) const ID: u64 = 66;

#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Entry(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        match self {
            Loc::Section => "sections.binding_changes".to_owned(),
            Loc::Entry(i) => format!("sections.binding_changes[{i}]"),
        }
    }
}

impl BindingChange {
    /// The finding key and the evidence coordinate within its unit.
    pub fn coordinate(&self) -> (Digest, u64, u8, u8, Digest) {
        let (kind, slot, specialization) = match self.evidence {
            BindingEvidence::Selection { slot, specialization, .. } => (0, slot, specialization),
            BindingEvidence::Candidate { .. } => (1, 0, Digest([0; 32])),
        };
        (self.key, self.site, kind, slot, specialization)
    }

    /// The migration harness report's record for this witness and its observer.
    pub fn report_json(&self, observer: &Digest) -> Value {
        let mut members = vec![("observer", json_digest(observer))];
        members.extend(self.fields(Value::Int(i128::from(self.site))));
        object(members)
    }

    fn fields(&self, site: Value) -> Vec<(&'static str, Value)> {
        let mut fields = vec![("finding", json_digest(&self.key)), ("site", site)];
        match self.evidence {
            BindingEvidence::Selection { slot, specialization, before, after } => fields.extend([
                ("kind", Value::Str("selection".to_owned())),
                ("slot", json_uv(u64::from(slot))),
                ("specialization", json_digest(&specialization)),
                ("before", render_outcome(&before)),
                ("after", render_outcome(&after)),
            ]),
            BindingEvidence::Candidate { direction, key } => fields.extend([
                ("kind", Value::Str("candidate".to_owned())),
                (
                    "direction",
                    Value::Str(
                        match direction {
                            CandidateDirection::Lost => "lost",
                            CandidateDirection::Gained => "gained",
                        }
                        .to_owned(),
                    ),
                ),
                ("candidate", json_digest(&key)),
            ]),
        }
        fields.extend([
            ("before_unit", json_opt(self.before_unit.as_ref(), json_digest)),
            ("after_unit", json_opt(self.after_unit.as_ref(), json_digest)),
            ("holder", json_opt(self.holder.as_ref(), json_digest)),
        ]);
        fields
    }
}

pub(super) fn violation(s: &Shard) -> Option<(Loc, &'static str)> {
    let changes = s.binding_changes.as_ref()?;
    let Some(verdict) = s.verdict.as_ref().filter(|v| {
        s.phase == Phase::Verify
            && s.outcome.status == Status::Ok
            && v.kind == VerdictKind::Mismatch
    }) else {
        return Some((Loc::Section, "binding_changes requires an ok verify mismatch"));
    };
    if changes.is_empty() {
        return Some((Loc::Section, "binding_changes is empty"));
    }
    let findings: BTreeSet<_> = verdict
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Changed)
        .filter_map(|f| f.key)
        .collect();
    for (i, change) in changes.iter().enumerate() {
        if i > 0 && changes[i - 1].coordinate() >= change.coordinate() {
            return Some((Loc::Entry(i), "binding_changes coordinates are not strictly ascending"));
        }
        if !findings.contains(&change.key) {
            return Some((Loc::Entry(i), "binding change has no stored changed finding"));
        }
        if !change.valid() {
            return Some((Loc::Entry(i), "invalid binding change evidence"));
        }
    }
    None
}

pub(super) fn encode(e: &mut Encoder, changes: &[BindingChange]) {
    e.count(changes.len());
    for change in changes {
        e.digest(&change.key).uv(change.site);
        match change.evidence {
            BindingEvidence::Selection { slot, specialization, before, after } => {
                e.u8(0).u8(slot).digest(&specialization);
                encode_outcome(e, &before);
                encode_outcome(e, &after);
            }
            BindingEvidence::Candidate { direction, key } => {
                e.u8(1).bool(direction == CandidateDirection::Gained).digest(&key);
            }
        }
        for digest in [&change.before_unit, &change.after_unit, &change.holder] {
            e.bool(digest.is_some());
            if let Some(digest) = digest {
                e.digest(digest);
            }
        }
    }
}

fn encode_outcome(e: &mut Encoder, outcome: &SelectionOutcome) {
    match &outcome.target {
        SelectionTarget::Entity(key) => {
            e.u8(0).digest(key);
        }
        SelectionTarget::Builtin => {
            e.u8(1);
        }
    }
    e.bool(outcome.rewritten).bool(outcome.reversed);
}

#[derive(Debug)]
pub(super) struct Offsets {
    section: usize,
    entries: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, loc: Loc) -> usize {
        match loc {
            Loc::Section => self.section,
            Loc::Entry(i) => self.entries[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<BindingChange>, Offsets)> {
    let mut offsets = Offsets { section: d.offset(), entries: Vec::new() };
    let changes = dec_list(d, Some(&mut offsets.entries), |d| {
        let key = d.digest()?;
        let site = d.uv()?;
        let at = d.offset();
        let evidence = match d.u8()? {
            0 => BindingEvidence::Selection {
                slot: d.u8()?,
                specialization: d.digest()?,
                before: decode_outcome(d)?,
                after: decode_outcome(d)?,
            },
            1 => BindingEvidence::Candidate {
                direction: if d.bool()? {
                    CandidateDirection::Gained
                } else {
                    CandidateDirection::Lost
                },
                key: d.digest()?,
            },
            _ => return Err(malformed(at, "unlisted binding evidence tag")),
        };
        Ok(BindingChange {
            key,
            site,
            evidence,
            before_unit: dec_opt(d, Decoder::digest)?,
            after_unit: dec_opt(d, Decoder::digest)?,
            holder: dec_opt(d, Decoder::digest)?,
        })
    })?;
    Ok((changes, offsets))
}

fn decode_outcome(d: &mut Decoder<'_>) -> Result<SelectionOutcome> {
    let at = d.offset();
    let target = match d.u8()? {
        0 => SelectionTarget::Entity(d.digest()?),
        1 => SelectionTarget::Builtin,
        _ => return Err(malformed(at, "unlisted selection target tag")),
    };
    Ok(SelectionOutcome { target, rewritten: d.bool()?, reversed: d.bool()? })
}

fn render_outcome(outcome: &SelectionOutcome) -> Value {
    let target = match &outcome.target {
        SelectionTarget::Entity(key) => {
            object(vec![("kind", Value::Str("entity".to_owned())), ("key", json_digest(key))])
        }
        SelectionTarget::Builtin => object(vec![("kind", Value::Str("builtin".to_owned()))]),
    };
    object(vec![
        ("target", target),
        ("rewritten", Value::Bool(outcome.rewritten)),
        ("reversed", Value::Bool(outcome.reversed)),
    ])
}

pub(super) fn render(changes: &[BindingChange]) -> Value {
    Value::Array(changes.iter().map(|change| object(change.fields(json_uv(change.site)))).collect())
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<BindingChange>> {
    read_list(v, at, |v, at| {
        let kind_at = at.key("kind");
        let kind = v.get("kind").ok_or_else(|| kind_at.error("missing binding evidence kind"))?;
        let (finding, site, evidence, before_unit, after_unit, holder) =
            match read_str(kind, &kind_at)? {
                "selection" => {
                    let [
                        finding,
                        site,
                        _,
                        slot,
                        specialization,
                        before,
                        after,
                        before_unit,
                        after_unit,
                        holder,
                    ] = read_record(
                        v,
                        at,
                        [
                            "finding",
                            "site",
                            "kind",
                            "slot",
                            "specialization",
                            "before",
                            "after",
                            "before_unit",
                            "after_unit",
                            "holder",
                        ],
                    )?;
                    let slot_at = at.key("slot");
                    let evidence = BindingEvidence::Selection {
                        slot: u8::try_from(read_uv(slot, &slot_at)?)
                            .map_err(|_| slot_at.error("slot is larger than 255"))?,
                        specialization: read_digest(specialization, &at.key("specialization"))?,
                        before: read_outcome(before, &at.key("before"))?,
                        after: read_outcome(after, &at.key("after"))?,
                    };
                    (finding, site, evidence, before_unit, after_unit, holder)
                }
                "candidate" => {
                    let [finding, site, _, direction, candidate, before_unit, after_unit, holder] =
                        read_record(
                            v,
                            at,
                            [
                                "finding",
                                "site",
                                "kind",
                                "direction",
                                "candidate",
                                "before_unit",
                                "after_unit",
                                "holder",
                            ],
                        )?;
                    let direction_at = at.key("direction");
                    let direction = match read_str(direction, &direction_at)? {
                        "lost" => CandidateDirection::Lost,
                        "gained" => CandidateDirection::Gained,
                        _ => return Err(direction_at.error("expected lost or gained")),
                    };
                    let evidence = BindingEvidence::Candidate {
                        direction,
                        key: read_digest(candidate, &at.key("candidate"))?,
                    };
                    (finding, site, evidence, before_unit, after_unit, holder)
                }
                _ => return Err(kind_at.error("expected selection or candidate")),
            };
        Ok(BindingChange {
            key: read_digest(finding, &at.key("finding"))?,
            site: read_uv(site, &at.key("site"))?,
            evidence,
            before_unit: read_opt(before_unit, &at.key("before_unit"), read_digest)?,
            after_unit: read_opt(after_unit, &at.key("after_unit"), read_digest)?,
            holder: read_opt(holder, &at.key("holder"), read_digest)?,
        })
    })
}

fn read_outcome(v: &Value, at: &At<'_>) -> JResult<SelectionOutcome> {
    let [target, rewritten, reversed] = read_record(v, at, ["target", "rewritten", "reversed"])?;
    let target_at = at.key("target");
    let kind_at = target_at.key("kind");
    let kind = target.get("kind").ok_or_else(|| kind_at.error("missing selection target kind"))?;
    let target = match read_str(kind, &kind_at)? {
        "entity" => {
            let [_, key] = read_record(target, &target_at, ["kind", "key"])?;
            SelectionTarget::Entity(read_digest(key, &target_at.key("key"))?)
        }
        "builtin" => {
            read_record(target, &target_at, ["kind"])?;
            SelectionTarget::Builtin
        }
        _ => return Err(kind_at.error("expected entity or builtin")),
    };
    Ok(SelectionOutcome {
        target,
        rewritten: read_bool(rewritten, &at.key("rewritten"))?,
        reversed: read_bool(reversed, &at.key("reversed"))?,
    })
}

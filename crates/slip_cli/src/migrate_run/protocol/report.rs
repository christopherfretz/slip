//! Content-addressed trace. The ledger describes each unit once, even when
//! several generations or both sides of a split refer to it.
use super::{
    BTreeMap, BTreeSet, Decision, Delta, Digest, Generation, ImageId, Ledger, Outcome, Readers,
    State, Trial, UnitId,
};
use crate::migrate_run::{json_obj, json_u64};
use slip_model::hash::tagged_digest;
use slip_model::json::Value;
use slip_model::wire::Encoder;

fn text(s: &str) -> Value {
    Value::Str(s.to_owned())
}
fn hex(d: &Digest) -> Value {
    Value::Str(slip_model::Digest(*d).to_string())
}
fn readers(ids: &Readers) -> Value {
    Value::Array(ids.iter().map(hex).collect())
}
fn image(id: ImageId) -> Value {
    json_obj(vec![
        ("plan", hex(&id.plan)),
        ("overlay", hex(&id.overlay)),
        ("declared", hex(&id.declared)),
    ])
}

// The same unambiguous encoding is used for standalone and compound units.
// Requesters, decisions and proposal ordering are deliberately absent.
fn encode(e: &mut Encoder, d: &Delta) {
    match d {
        Delta::Step { site, write } => {
            e.u8(0).raw(site).raw(write);
        }
        Delta::Insert { kind, anchor, text } => {
            e.u8(1).str(kind).raw(anchor).raw(text);
        }
        Delta::Withdraw { target } => {
            e.u8(2);
            encode(e, target);
        }
    }
}

pub(crate) fn unit_id(deltas: &UnitId) -> Value {
    let mut e = Encoder::new();
    e.count(deltas.len());
    for d in deltas {
        encode(&mut e, d);
    }
    Value::Str(tagged_digest("slip.ladder.protocol.unit.v1", e.as_bytes()).to_string())
}

fn ids(units: &BTreeSet<UnitId>) -> Value {
    Value::Array(units.iter().map(unit_id).collect())
}

fn delta(d: &Delta) -> Value {
    match d {
        Delta::Step { site, write } => {
            json_obj(vec![("kind", text("step")), ("site", hex(site)), ("write", hex(write))])
        }
        Delta::Insert { kind, anchor, text: body } => json_obj(vec![
            ("kind", text("insert")),
            ("repair", text(kind)),
            ("anchor", hex(anchor)),
            ("text", hex(body)),
        ]),
        Delta::Withdraw { target } => {
            json_obj(vec![("kind", text("withdraw")), ("target", delta(target))])
        }
    }
}

fn state(s: State) -> Value {
    text(match s {
        State::First => "first",
        State::Generation => "generation",
        State::Trial => "trial",
        State::Pass => "pass",
        State::Charge => "charge",
        State::Bisect => "bisect",
        State::Retreat => "retreat",
        State::Publish => "publish",
        State::Stopped => "stopped",
    })
}

fn status(d: &Decision) -> Value {
    text(match d {
        Decision::Proposed => "proposed",
        Decision::InTrial => "in_trial",
        Decision::Accepted => "accepted",
        Decision::Refuted { .. } => "refuted",
        Decision::Declined(_) => "declined",
        Decision::Withdrawn => "withdrawn",
    })
}

fn decision(d: &Decision) -> Value {
    let mut fields = vec![("state", status(d))];
    match d {
        Decision::Refuted { control, readers: lost } => {
            fields.push(("control", image(*control)));
            fields.push(("readers", readers(lost)));
        }
        Decision::Declined(reason) => fields.push(("reason", text(reason))),
        _ => (),
    }
    json_obj(fields)
}

fn by_reader<T>(values: &BTreeMap<Digest, T>, f: impl Fn(&T) -> Value) -> Value {
    Value::Object(
        values.iter().map(|(&id, v)| (slip_model::Digest(id).to_string(), f(v))).collect(),
    )
}

fn units(ledger: &Ledger) -> Value {
    let mut grouped = BTreeMap::<&UnitId, Vec<&Decision>>::new();
    for (id, d) in &ledger.history {
        grouped.entry(id).or_default().push(d);
    }
    Value::Array(
        grouped
            .into_iter()
            .map(|(id, history)| {
                let mut requests = BTreeMap::new();
                for d in id {
                    if let Some(rows) = ledger.requesters.get(d) {
                        super::ledger::add_requests(&mut requests, rows);
                    }
                }
                json_obj(vec![
                    ("id", unit_id(id)),
                    ("deltas", Value::Array(id.iter().map(delta).collect())),
                    ("requesters", by_reader(&requests, readers)),
                    ("state", history.last().map_or(Value::Null, |d| status(d))),
                    ("history", Value::Array(history.into_iter().map(decision).collect())),
                ])
            })
            .collect(),
    )
}

fn trial(t: &Trial) -> Value {
    json_obj(vec![
        ("control", t.control.map_or(Value::Null, image)),
        ("units", ids(&t.units)),
        ("image", t.image.map_or(Value::Null, image)),
        ("declined", t.declined.map_or(Value::Null, text)),
        ("reused", Value::Bool(t.reused)),
        ("regressed", readers(&t.regressed)),
        ("improved", readers(&t.improved)),
        ("changed", readers(&t.changed)),
        ("suspects", by_reader(&t.suspects, ids)),
        ("exact", by_reader(&t.exact, unit_id)),
        (
            "split",
            t.split
                .as_ref()
                .map_or(Value::Null, |halves| Value::Array(halves.iter().map(ids).collect())),
        ),
    ])
}

fn generation(g: &Generation) -> Value {
    json_obj(vec![
        ("proposed", Value::Array(g.proposed.iter().map(|u| unit_id(&u.deltas)).collect())),
        ("trials", Value::Array(g.trials.iter().map(trial).collect())),
        ("judgments", json_u64(g.judgments)),
        ("control", g.control.map_or(Value::Null, image)),
        ("accepted", ids(&g.accepted)),
        ("rejected", readers(&g.rejected)),
        ("untargeted", json_u64(g.untargeted)),
    ])
}

/// Serialize only protocol facts. In a trial, control is the starting image.
/// A generation's control, accepted units and rejected readers are its result.
/// `forward_accepted` is the membership before any terminal file withdrawal.
/// A whole-file reset is judged separately and may supersede those writes.
/// Reader keys are command digests. Unit ids are stable across runs and keyed
/// only by the canonical set of deltas.
pub fn report<I, E>(result: &Outcome<I, E>) -> Value {
    let control = result.control.as_ref();
    json_obj(vec![
        ("states", Value::Array(result.states.iter().copied().map(state).collect())),
        ("stop", text(result.stop.as_str())),
        ("forward_stop", text(result.forward_stop)),
        ("judgments", json_u64(result.judgments)),
        ("reader_retries", json_u64(result.reader_retries)),
        ("reuses", json_u64(result.reuses)),
        ("failure_readers", readers(&result.failure_readers)),
        (
            "retreat_trials",
            Value::Array(
                result
                    .retreat_trials
                    .iter()
                    .map(|t| {
                        json_obj(vec![
                            ("stage", text(t.stage)),
                            ("control", image(t.control)),
                            ("image", t.image.map_or(Value::Null, image)),
                            (
                                "sites",
                                Value::Array(
                                    t.sites
                                        .iter()
                                        .map(|u| {
                                            json_obj(vec![
                                                ("id", unit_id(&u.deltas)),
                                                (
                                                    "deltas",
                                                    Value::Array(
                                                        u.deltas.iter().map(delta).collect(),
                                                    ),
                                                ),
                                                ("requesters", by_reader(&u.requesters, readers)),
                                            ])
                                        })
                                        .collect(),
                                ),
                            ),
                            ("files", readers(&t.files)),
                            ("rejected_before", readers(&t.before)),
                            ("rejected_after", readers(&t.after)),
                            ("decision", text(t.decision)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "withdrawal_trial",
            result.withdrawal_trial.as_ref().map_or(Value::Null, |t| {
                json_obj(vec![
                    ("control", image(t.control)),
                    ("image", image(t.image)),
                    ("rejected_before", readers(&t.before)),
                    ("rejected_after", readers(&t.after)),
                ])
            }),
        ),
        ("control", control.map_or(Value::Null, |c| image(c.id))),
        ("forward_accepted", control.map_or_else(|| Value::Array(vec![]), |c| ids(&c.accepted))),
        ("units", units(&result.ledger)),
        ("generations", Value::Array(result.generations.iter().map(generation).collect())),
    ])
}

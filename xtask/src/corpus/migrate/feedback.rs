//! Verified binding witnesses become trial stays only for the judged mover set.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::json::Value;
use slip_model::verdict::VerifyFedPin;

use super::{
    Attempt, ExecuteFailure, Sides, UnitOutcome, UnitResult, get_field, get_str, obj, u64_val,
};

pub(super) struct Settled {
    pub selected: Attempt,
    pub attempt: u64,
    pub details: Value,
}

/// Each call to `run` must judge that attempt's own image and return its
/// validated evidence. Only this loop selects which attempt to publish.
pub(super) fn settle(
    limit: u64,
    mut run: impl FnMut(u64, &BTreeSet<VerifyFedPin>) -> Result<Attempt, ExecuteFailure>,
) -> Result<Settled, ExecuteFailure> {
    let mut pins_in_force = BTreeSet::new();
    let mut pinned_units = BTreeSet::new();
    let mut attempt = 0;
    let mut selected = run(attempt, &pins_in_force)?;
    let mut rounds = Vec::new();
    let stop = loop {
        if selected.wrong > 0 {
            break "wrong";
        }
        if limit == 0 {
            break "disabled";
        }
        if !selected.ready {
            break "unsettled_plan";
        }
        let Some(candidates) = selected.feedback_pins.as_ref() else {
            break "invalid_binding_changes";
        };
        let added: Vec<_> =
            candidates.iter().filter(|pin| !pinned_units.contains(&pin.unit)).copied().collect();
        if added.is_empty() {
            break "no_eligible_pin";
        }
        if attempt == limit {
            break "bound";
        }
        pins_in_force.extend(added.iter().copied());
        pinned_units.extend(added.iter().map(|pin| pin.unit));
        let trial = run(attempt + 1, &pins_in_force)?;
        let movers_lost = moved_to_stay(selected.sides.as_ref(), trial.sides.as_ref());
        let result = if trial.wrong != 0 {
            Err("wrong")
        } else if trial.plan != selected.plan {
            Err("plan_changed")
        } else if !trial.ready {
            Err("unsettled_trial")
        } else if !pins_honoured(&pinned_units, trial.sides.as_ref()) {
            Err("pin_not_honoured")
        } else {
            improvement(&selected.units, &trial.units)
        };
        let cured = result.unwrap_or(0);
        let eligible = cured != 0;
        let distinct_pins = added.iter().map(|pin| pin.unit).collect::<BTreeSet<_>>().len();
        rounds.push(obj(vec![
            ("attempt", u64_val(attempt + 1)),
            ("pins_added", u64_val(distinct_pins as u64)),
            ("pins", Value::Array(added.iter().map(pin_json).collect())),
            ("movers_lost", u64_val(movers_lost)),
            ("units_cured", u64_val(cured)),
            ("selected", Value::Bool(eligible)),
        ]));
        if trial.wrong > 0 {
            // Keep the failed trial in the diagnostic curve and never mask it
            // by publishing an earlier attempt with wrong zero.
            attempt += 1;
            selected = trial;
            break "wrong";
        }
        if !eligible {
            break result.err().unwrap_or("nothing_cured");
        }
        attempt += 1;
        selected = trial;
    };

    if stop == "bound" {
        selected.passed = false;
    }
    let witnessed: BTreeSet<_> =
        selected.feedback_pins.iter().flatten().map(|pin| pin.observer.to_string()).collect();
    let unmapped = selected
        .units
        .iter()
        .filter(|unit| unit.outcome == UnitOutcome::VerifyRejected)
        .filter(|unit| !witnessed.contains(&unit.observer))
        .map(|unit| Value::Str(unit.observer.clone()))
        .collect();
    let details = obj(vec![
        ("limit", u64_val(limit)),
        ("stop", Value::Str(stop.to_owned())),
        ("selected_attempt", u64_val(attempt)),
        ("rounds", Value::Array(rounds)),
        ("rejected_without_a_binding_pin", Value::Array(unmapped)),
    ]);
    Ok(Settled { selected, attempt, details })
}

fn pins_honoured(pins: &BTreeSet<Digest>, sides: Option<&Sides>) -> bool {
    sides.is_some_and(|sides| pins.iter().all(|pin| sides.stayers.contains(&pin.to_string())))
}

fn moved_to_stay(before: Option<&Sides>, after: Option<&Sides>) -> u64 {
    match (before, after) {
        (Some(pre), Some(post)) => pre.movers.intersection(&post.stayers).count() as u64,
        _ => 0,
    }
}

/// Reads witnesses from a report whose plan, image, selection and verdict have
/// already been checked. `None` denotes malformed feedback, not a verdict.
pub(super) fn pins(
    report: &Value,
    sides: &Sides,
    units: &[UnitResult],
    attempt: u64,
) -> Option<BTreeSet<VerifyFedPin>> {
    if get_field(report, "run_wide_failure") != Some(&Value::Bool(false)) {
        return Some(BTreeSet::new());
    }
    let Some(changes) = get_field(report, "binding_changes") else {
        return Some(BTreeSet::new());
    };
    let Value::Array(changes) = changes else { return None };
    let rejected: BTreeSet<&str> = units
        .iter()
        .filter(|unit| unit.outcome == UnitOutcome::VerifyRejected)
        .map(|unit| unit.observer.as_str())
        .collect();

    let mut out = BTreeSet::new();
    for change in changes {
        let observer = get_str(change, "observer")?;
        if !rejected.contains(observer) {
            continue;
        }
        let observer = Digest::from_hex(observer)?;
        let finding = Digest::from_hex(get_str(change, "finding")?)?;
        let mut targets =
            [mover(change, "before_unit", sides).ok()?, mover(change, "after_unit", sides).ok()?];
        if targets == [None, None] {
            targets[0] = mover(change, "holder", sides).ok()?;
        }
        for unit in targets.into_iter().flatten() {
            out.insert(VerifyFedPin { unit, observer, finding, attempt });
        }
    }
    Some(out)
}

fn mover(change: &Value, field: &str, sides: &Sides) -> Result<Option<Digest>, ()> {
    match get_field(change, field) {
        Some(Value::Null) => Ok(None),
        Some(Value::Str(id)) => {
            let key = Digest::from_hex(id).ok_or(())?;
            Ok(sides.movers.contains(id).then_some(key))
        }
        _ => Err(()),
    }
}

/// The number of previously rejected observers now accepted by both judges.
/// A trial with a loss of evidence or a regression is ineligible.
pub(super) fn improvement(
    before: &[UnitResult],
    after: &[UnitResult],
) -> Result<u64, &'static str> {
    let previous: BTreeMap<_, _> =
        before.iter().map(|unit| (&unit.observer, unit.outcome)).collect();
    if previous.len() != before.len() || before.len() != after.len() {
        return Err("observer_set_changed");
    }
    let mut seen = BTreeSet::new();
    let mut cured = 0;
    for unit in after {
        let Some(&old) = previous.get(&unit.observer) else { return Err("observer_set_changed") };
        if !seen.insert(&unit.observer) {
            return Err("observer_set_changed");
        }
        let new = unit.outcome;
        if new == old {
            continue;
        }
        let improves = new == UnitOutcome::Verified
            || (new == UnitOutcome::VerifiedByOutcome
                && !matches!(old, UnitOutcome::Verified | UnitOutcome::Unchanged));
        if !improves {
            return Err("observer_outcome_regressed");
        }
        cured += u64::from(old == UnitOutcome::VerifyRejected);
    }
    Ok(cured)
}

pub(super) fn pin_json(pin: &VerifyFedPin) -> Value {
    obj(vec![
        ("unit", Value::Str(pin.unit.to_string())),
        ("observer", Value::Str(pin.observer.to_string())),
        ("finding", Value::Str(pin.finding.to_string())),
        ("attempt", u64_val(pin.attempt)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Digest {
        Digest([n; 32])
    }

    fn unit(n: u8, outcome: UnitOutcome) -> UnitResult {
        UnitResult { observer: id(n).to_string(), main: format!("{n}.cpp"), outcome, cause: None }
    }

    fn candidate(n: u8, attempt: u64) -> VerifyFedPin {
        VerifyFedPin { unit: id(n + 10), observer: id(n), finding: id(n + 20), attempt }
    }

    fn attempt(units: Vec<UnitResult>, pin: Option<VerifyFedPin>) -> Attempt {
        Attempt {
            plan: id(100),
            ready: true,
            wrong: 0,
            passed: true,
            sides: Some(Sides {
                movers: BTreeSet::new(),
                stayers: BTreeSet::from([id(11).to_string()]),
            }),
            units,
            feedback_pins: Some(pin.into_iter().collect()),
            result: Value::Null,
            history: Vec::new(),
        }
    }

    #[test]
    fn wp421_bound_keeps_the_second_observer_rejected() {
        use UnitOutcome::{Verified, VerifyRejected};
        let settled = settle(1, |index, stays| match index {
            0 => {
                assert!(stays.is_empty());
                Ok(attempt(
                    vec![unit(1, VerifyRejected), unit(2, VerifyRejected)],
                    Some(candidate(1, 0)),
                ))
            }
            1 => {
                assert_eq!(*stays, BTreeSet::from([candidate(1, 0)]));
                Ok(attempt(vec![unit(1, Verified), unit(2, VerifyRejected)], Some(candidate(2, 1))))
            }
            _ => panic!("the retry bound allowed attempt {index}"),
        })
        .ok()
        .unwrap();
        assert_eq!(get_str(&settled.details, "stop"), Some("bound"));
        assert_eq!(settled.attempt, 1);
        assert!(!settled.selected.passed);
        assert_eq!(settled.selected.units[1].outcome, VerifyRejected);
    }

    #[test]
    fn wp421_a_trial_without_new_judge_acceptance_stays_rejected() {
        use UnitOutcome::{Indeterminate, Unchanged, Verified, VerifyRejected};
        for (trial, stop) in [
            (vec![unit(1, VerifyRejected), unit(2, Verified)], "nothing_cured"),
            (vec![unit(1, Unchanged), unit(2, Verified)], "observer_outcome_regressed"),
            (vec![unit(1, Verified), unit(2, Indeterminate)], "observer_outcome_regressed"),
        ] {
            let settled = settle(2, |index, _| match index {
                0 => Ok(attempt(
                    vec![unit(1, VerifyRejected), unit(2, Verified)],
                    Some(candidate(1, 0)),
                )),
                1 => Ok(attempt(trial.clone(), None)),
                _ => panic!("a failed trial should end the loop"),
            })
            .ok()
            .unwrap();
            assert_eq!(get_str(&settled.details, "stop"), Some(stop));
            assert_eq!(settled.attempt, 0);
            assert_eq!(settled.selected.units[0].outcome, VerifyRejected);
        }
    }

    #[test]
    fn wp421_missing_mover_leaves_the_finding_rejected() {
        let observer = id(1);
        let change = obj(vec![
            ("observer", Value::Str(observer.to_string())),
            ("finding", Value::Str(id(21).to_string())),
            ("before_unit", Value::Null),
            ("after_unit", Value::Str(id(11).to_string())),
            ("holder", Value::Str(id(12).to_string())),
        ]);
        let report = obj(vec![
            ("run_wide_failure", Value::Bool(false)),
            ("binding_changes", Value::Array(vec![change])),
        ]);
        let unit = unit(1, UnitOutcome::VerifyRejected);
        let sides = Sides { movers: BTreeSet::from([id(42).to_string()]), ..Sides::default() };
        assert!(pins(&report, &sides, std::slice::from_ref(&unit), 0).unwrap().is_empty());
        let settled = settle(2, |i, _| {
            assert_eq!(i, 0, "unattributed rejection started a trial");
            Ok(attempt(vec![unit.clone()], None))
        })
        .ok()
        .unwrap();
        assert_eq!(get_str(&settled.details, "stop"), Some("no_eligible_pin"));
        assert_eq!(settled.selected.units[0].outcome, UnitOutcome::VerifyRejected);
    }

    #[test]
    fn wp421_run_wide_failure_withholds_a_pin_for_a_known_mover() {
        let pin = candidate(1, 0);
        let report = obj(vec![
            ("run_wide_failure", Value::Bool(true)),
            (
                "binding_changes",
                Value::Array(vec![obj(vec![
                    ("observer", Value::Str(pin.observer.to_string())),
                    ("finding", Value::Str(pin.finding.to_string())),
                    ("before_unit", Value::Str(pin.unit.to_string())),
                    ("after_unit", Value::Null),
                    ("holder", Value::Null),
                ])]),
            ),
        ]);
        let sides = Sides { movers: BTreeSet::from([pin.unit.to_string()]), ..Sides::default() };
        let result = unit(1, UnitOutcome::VerifyRejected);
        assert!(pins(&report, &sides, &[result], 0).unwrap().is_empty());
    }

    #[test]
    fn wp421_a_wrong_trial_is_visible_in_the_terminal_result() {
        use UnitOutcome::{VerifyRejected, Wrong};
        let settled = settle(2, |index, _| match index {
            0 => Ok(attempt(vec![unit(1, VerifyRejected)], Some(candidate(1, 0)))),
            1 => Ok(Attempt { passed: false, wrong: 1, ..attempt(vec![unit(1, Wrong)], None) }),
            _ => panic!("continued after a wrong verdict"),
        })
        .ok()
        .unwrap();
        assert_eq!(get_str(&settled.details, "stop"), Some("wrong"));
        assert!(!settled.selected.passed);
        assert_eq!(settled.selected.units[0].outcome, Wrong);
    }
}

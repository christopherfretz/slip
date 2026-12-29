//! The final census describes the published image. Round attempts remain
//! useful for pin diagnostics even when all their writes are withheld.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::migrate::{
    FACT_KIND_OWNERSHIP, FactBlob, MigrateRule, OwnershipFact, local_unit_key,
};
use slip_model::{Digest, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FoldOutput, Physical};

use super::{
    EditSet, Failure, Result, RoundSummary, Value, json_obj, json_u64, map_to_json, moved_pct_json,
};

/// Subjects on the actual writes, independent of the subject table, votes
/// and exemptions. Other subjects may legitimately receive writes too. A
/// write of a later pass has the key that its input gave the mover. A class that
/// only friend lines declare has no opening. The write of a class with such a line
/// covers it, unless the two are tied: then it is in that class's opening (WP-827).
pub(super) fn check_mover_writes(
    movers: &[Digest],
    table: Option<&Physical>,
    set: &EditSet,
    frames: &[super::passes::Frame],
) -> Result<()> {
    let written: BTreeSet<_> = set
        .edits
        .iter()
        .flat_map(|e| &e.subjects)
        .chain(set.insertions.edits.iter().flat_map(|e| &e.subjects))
        .copied()
        .collect();
    let first: BTreeSet<_> =
        frames.iter().flat_map(|f| written.iter().map(|&k| f.first(k))).collect();
    let direct = |id: &Digest| written.contains(id) || first.contains(id);
    let by_line = |id: &Digest| {
        table.is_some_and(|table| {
            table
                .friend_writers
                .get(id)
                .is_some_and(|w| w.iter().any(|class| direct(class) && !table.tied(id, class)))
                && !table.roots.values().flatten().any(|root| root.units.contains(id))
        })
    };
    let covered = movers.iter().filter(|id| direct(id) || by_line(id)).count();
    if covered != movers.len() {
        return Err(Failure::Input(format!(
            "migrate run: internal error: {} reported movers, {covered} covered by final writes ({} distinct write subjects)",
            movers.len(),
            written.len()
        )));
    }
    Ok(())
}

/// A file and the bytes of a name in it.
pub(super) type Place = (Vec<u8>, u64, u64);

/// The moving specializations that the readers of a plan declare, each at a written name,
/// with the movers that their text writes, and what its edits and refusals decide.
#[derive(Default)]
pub(super) struct Unwritten {
    declared: BTreeMap<Digest, Place>,
    decided: BTreeSet<Digest>,
}

impl Unwritten {
    pub(super) fn observe(
        &mut self,
        sites: &[super::SiteProposal],
        edits: Option<&slip_model::edits::Edits>,
    ) {
        // A reader that failed planned nothing, which says nothing.
        let Some(edits) = edits.filter(|e| e.failure.is_none()) else { return };
        for name in sites {
            for &key in &name.specialization {
                let at = (name.path.clone(), name.lo.into(), name.hi.into());
                let least = self.declared.entry(key).or_insert_with(|| at.clone());
                *least = at.min(least.clone());
            }
        }
        self.decided.extend(edits.claims.iter().flat_map(|c| &c.subjects));
        self.decided.extend(edits.insertions.iter().flat_map(|c| &c.subjects));
    }

    /// The movers among them that no edit writes, each with the first such name. A
    /// specialization has no opening, and its name can be a using-declaration's,
    /// which is no write of it. What its text writes stays with it. `ladder`: the units
    /// that a site only the ladders have can write, and that they keep if it stays.
    pub(super) fn movers(
        mut self,
        movers: &[Digest],
        ladder: &BTreeSet<Digest>,
    ) -> BTreeMap<Digest, Place> {
        self.declared.retain(|key, _| {
            !self.decided.contains(key) && !ladder.contains(key) && movers.contains(key)
        });
        self.declared
    }
}

/// Each unit of `held` that stays, by name, with its place: no edit writes the name there.
pub(super) fn unwritten_names<'a>(
    fold: Option<&'a FoldOutput>,
    held: &'a BTreeMap<Digest, Place>,
) -> Vec<(&'a str, &'a Place)> {
    let why = fold.iter().flat_map(|fold| fold.stay_why.iter().map(move |why| (*fold, why)));
    why.filter_map(|(fold, why)| Some((unit_name(fold, Some(why), &why.key), held.get(&why.key)?)))
        .collect()
}

fn unit_name<'a>(
    fold: &'a FoldOutput,
    why: Option<&'a slip_reduce::fold::StayWhy>,
    key: &Digest,
) -> &'a str {
    why.map(|w| w.name.as_str())
        .filter(|name| !name.is_empty())
        .or_else(|| fold.physical.as_ref()?.label(key))
        .unwrap_or_default()
}

/// Only needed on a fold error. Count the same owned units as the fold
/// from available survey evidence, once per key (file-scoped for locals).
/// A reader which never supplied valid facts contributes no invented keys.
fn survey_units(
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    rule: &MigrateRule,
) -> BTreeMap<Digest, String> {
    let mut ids = BTreeSet::new();
    for i in 0..shards.len() {
        if let Ok(Some(bytes)) = shards.open(i)
            && let Ok(s) = Shard::from_bytes(&bytes)
            && s.observer == shards.observer(i)
            && s.outcome.status == Status::Ok
            && let Some(facts) = s.facts
            && facts.rule == *rule
        {
            ids.extend(facts.blobs);
        }
    }
    let mut keys = BTreeMap::<Digest, (bool, bool, String)>::new();
    for id in ids {
        let Ok(Some(bytes)) = blobs.get(&id) else { continue };
        if slip_model::hash::content_digest(&bytes) != id {
            continue;
        }
        let Ok(blob) = FactBlob::from_bytes(&bytes) else { continue };
        for row in blob.rows.iter().filter(|r| r.kind == FACT_KIND_OWNERSHIP) {
            let Ok(fact) = OwnershipFact::from_bytes(&row.payload) else { continue };
            for (k, ent) in fact
                .entities
                .iter()
                .map(|e| (e.key, e))
                .chain(fact.local.iter().map(|e| (local_unit_key(&e.key, &blob.file), e)))
            {
                let (owned, unit, name) = keys.entry(k).or_default();
                if name.is_empty() {
                    name.clone_from(&ent.name);
                }
                *owned |= !ent.dependency;
                *unit |= ent.is_unit;
            }
        }
    }
    keys.into_iter()
        .filter_map(|(k, (owned, unit, name))| (owned && unit).then_some((k, name)))
        .collect()
}

pub(super) struct Unpublished<'a> {
    pub(super) owned: BTreeSet<Digest>,
    names: BTreeMap<Digest, String>,
    pub(super) stop: &'a str,
}

impl<'a> Unpublished<'a> {
    pub(super) fn new(
        stop: &'a str,
        fold: Option<&FoldOutput>,
        shards: &dyn Shards,
        blobs: &dyn BlobStore,
        rule: &MigrateRule,
    ) -> Self {
        let mut names = BTreeMap::new();
        let owned = if let Some(f) = fold {
            f.mover_units.iter().chain(&f.stayer_units).copied().collect()
        } else {
            names = survey_units(shards, blobs, rule);
            names.keys().copied().collect()
        };
        Self { owned, names, stop }
    }

    pub(super) fn json(&self, ladder: bool, fold: Option<&FoldOutput>) -> Value {
        let mut value = self.census(fold).json();
        if ladder && let Value::Object(fields) = &mut value {
            let rows = self
                .owned
                .iter()
                .map(|key| {
                    row(
                        *key,
                        self.names.get(key).map_or("", String::as_str),
                        format!("stop:{}", self.stop),
                        Value::Null,
                    )
                })
                .collect();
            fields.push(("rows".into(), Value::Array(rows)));
            fields.push(("unexplained".into(), json_u64(0)));
        }
        value
    }

    pub(super) fn project(&self, last: &mut RoundSummary, attempted: Option<StayerCensus>) {
        last.attempted = attempted;
        last.movers = 0;
        last.stayers = self.owned.len() as u64;
    }

    pub(super) fn census(&self, fold: Option<&FoldOutput>) -> StayerCensus {
        let stayers = self.owned.len() as u64;
        StayerCensus {
            written: fold
                .and_then(|f| f.physical.as_ref())
                .map(|t| t.census(&[], &self.owned.iter().copied().collect::<Vec<_>>())),
            movers: 0,
            stayers,
            by_rule: BTreeMap::from([(format!("stop:{}", self.stop), stayers)]),
            pinned: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct StayerCensus {
    pub(super) written: Option<(u64, u64)>,
    pub(super) movers: u64,
    pub(super) stayers: u64,
    pub(super) by_rule: BTreeMap<String, u64>,
    pub(super) pinned: BTreeMap<String, u64>,
}

impl StayerCensus {
    pub(super) fn json(&self) -> Value {
        let mut fields = vec![
            ("movers", json_u64(self.movers)),
            ("stayers", json_u64(self.stayers)),
            ("moved_pct", moved_pct_json(self.movers, self.stayers)),
            ("by_rule", map_to_json(&self.by_rule)),
            ("pinned_by_class", map_to_json(&self.pinned)),
        ];
        if let Some((yes, no)) = self.written {
            fields.push((
                "written_declarations",
                json_obj(vec![
                    ("movers", json_u64(yes)),
                    ("stayers", json_u64(no)),
                    ("moved_pct", moved_pct_json(yes, no)),
                ]),
            ));
        }
        json_obj(fields)
    }
}

/// On a composed or replayed image read the final comparison against
/// T(0). The union of the intermediate winners is only a projection.
pub(super) fn recount(fold: &mut FoldOutput, evidence: &crate::verify_diagnostics::Evidence) {
    let owned: BTreeSet<_> = fold.mover_units.iter().chain(&fold.stayer_units).copied().collect();
    (fold.mover_units, fold.stayer_units) = owned
        .into_iter()
        .partition(|key| !evidence.missing && evidence.placement.get(key) == Some(&true));
    fold.stay_why.retain(|why| fold.stayer_units.binary_search(&why.key).is_ok());
    if let Some(table) = &fold.physical {
        fold.adl_reach_lost = table.reach_lost(&|key| fold.mover_units.binary_search(key).is_err());
    }
}

/// The units that a new plan keeps beside those it was made for: the name of
/// each and the unit that it is tied to.
pub(super) type Follows = BTreeMap<Digest, (String, Option<Digest>)>;

/// What moves in this fold and stays in the next beside the units pinned for
/// it, with its name and the unit it is tied to.
pub(super) fn follows(fold: &FoldOutput, next: &FoldOutput, pins: &BTreeSet<Digest>) -> Follows {
    let why: BTreeMap<_, _> = next.stay_why.iter().map(|w| (w.key, w)).collect();
    let stays =
        |key: &&Digest| !pins.contains(*key) && next.mover_units.binary_search(key).is_err();
    let tied = fold.mover_units.iter().filter(stays).map(|key| {
        let why = why.get(key);
        let name = why.map_or_else(String::new, |w| w.name.clone());
        (*key, (name, why.and_then(|w| w.via.first()).map(|(of, _)| *of)))
    });
    tied.collect()
}

/// Same label for the aggregate and each individual key. A bracketed
/// member detail belongs to its own explanation, not the histogram.
pub(super) fn label(why: Option<&slip_reduce::fold::StayWhy>, ladder: bool) -> String {
    let Some(why) = why else {
        return if ladder { "-:unexplained" } else { "-:unrecorded" }.into();
    };
    let rule = why.rule.map_or("-", super::stay_rule_name);
    let arm = why.arm.split('[').next().unwrap_or_default();
    format!("{rule}:{arm}")
}

fn row(key: Digest, name: &str, rule: String, finding: Value) -> Value {
    json_obj(vec![
        ("name", Value::Str(name.into())),
        ("key", Value::Str(key.to_string())),
        ("rule", Value::Str(rule)),
        ("finding_id", finding),
    ])
}

pub(super) fn summary(
    fold: Option<&FoldOutput>,
    unpublished: Option<&Unpublished<'_>>,
    pinned_by: &BTreeMap<Digest, BTreeSet<String>>,
    follows: &BTreeMap<Digest, Option<Digest>>,
    rounds: &[RoundSummary],
    ladder: bool,
) -> Value {
    if let Some(stopped) = unpublished {
        return stopped.json(ladder, fold);
    }
    let Some(fold) = fold else { return Value::Null };
    let mut value = super::stayer_census(fold, pinned_by).json();
    let Value::Object(fields) = &mut value else { return value };
    if ladder {
        list(fields, fold, (pinned_by, follows), rounds);
    }
    value
}

fn finding_id(rounds: &[RoundSummary], key: &Digest) -> Value {
    rounds
        .iter()
        .rev()
        .find_map(|r| {
            let &(site, finding) = r.rung_zero_findings.get(key)?;
            Some(json_obj(vec![
                ("round", json_u64(r.round)),
                ("site", json_u64(site as u64)),
                ("refutation", json_u64(finding as u64)),
            ]))
        })
        .unwrap_or(Value::Null)
}

type Causes<'a> = (&'a BTreeMap<Digest, BTreeSet<String>>, &'a BTreeMap<Digest, Option<Digest>>);

fn list(
    fields: &mut Vec<(String, Value)>,
    fold: &FoldOutput,
    (pinned_by, follows): Causes<'_>,
    rounds: &[RoundSummary],
) {
    let why: BTreeMap<_, _> = fold.stay_why.iter().map(|w| (w.key, w)).collect();
    let mut unexplained = 0;
    let mut followers = 0;
    let rows = fold
        .stayer_units
        .iter()
        .map(|&key| {
            let reason = why.get(&key).copied();
            let name = unit_name(fold, reason, &key);
            let rule = label(reason, true);
            unexplained += u64::from(rule == "-:unexplained");
            let finding =
                if rule == "-:rung_zero" { finding_id(rounds, &key) } else { Value::Null };
            // What is tied to a pin has the rule of that tie.
            let kept = rule == "S6:pin" || follows.contains_key(&key);
            let pinned = kept.then(|| pinned_by.get(&key)).flatten();
            let mut row = row(key, name, rule, finding);
            if let Value::Object(fields) = &mut row {
                if let Some(causes) = pinned {
                    let causes: Vec<_> = causes.iter().map(String::as_str).collect();
                    fields.push(("cause".into(), Value::Str(causes.join(","))));
                }
                if let Some(of) = follows.get(&key) {
                    followers += 1;
                    let of = of.map_or(Value::Null, |of| Value::Str(of.to_string()));
                    fields.push(("follows".into(), of));
                }
            }
            row
        })
        .collect();
    fields.push(("rows".into(), Value::Array(rows)));
    fields.push(("followers".into(), json_u64(followers)));
    fields.push(("unexplained".into(), json_u64(unexplained)));
}

pub(super) fn report_defect(out: &mut dyn std::io::Write, census: &StayerCensus) {
    if let Some(&count) = census.by_rule.get("-:unexplained")
        && count != 0
    {
        let _ = writeln!(out, "migrate run: census defect: {count} unexplained stayers");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::edits::{Piece, Side, TokenRange, tiers};
    use slip_model::editset::InsertEdit;

    #[test]
    fn wp501_finding_id_preserves_the_map_round_and_both_indices() {
        let key = Digest([7; 32]);
        let rounds = [
            RoundSummary {
                round: 14,
                rung_zero_findings: BTreeMap::from([(key, (6, 2))]),
                ..RoundSummary::default()
            },
            RoundSummary::default(),
        ];
        let id = finding_id(&rounds, &key);
        assert_eq!(id.get("round"), Some(&json_u64(14)));
        assert_eq!(id.get("site"), Some(&json_u64(6)));
        assert_eq!(id.get("refutation"), Some(&json_u64(2)));
        assert_eq!(finding_id(&rounds, &Digest([9; 32])), Value::Null);
    }

    /// Spec §9, WP-726. A unit can have a pin and stay for another rule. Its
    /// row has no `cause` then, as `pinned_by_class` counts it nowhere.
    #[test]
    fn only_a_row_of_a_pin_has_the_cause_of_the_pin() {
        use slip_model::migrate::StayReason::{S6Pin, S8Frozen};
        let keys = [Digest([1; 32]), Digest([2; 32])];
        let mut fold = crate::migrate_run::issues::tests::fold_with_movers(&[]);
        for (key, rule, arm) in [(keys[0], S6Pin, "pin"), (keys[1], S8Frozen, "failed_reader")] {
            fold.stayer_units.push(key);
            let (name, arm) = (String::new(), arm.to_owned());
            let why = slip_reduce::fold::StayWhy {
                key,
                rule: Some(rule),
                arm,
                name,
                via: vec![],
                via_count: 0,
                at: None,
            };
            fold.stay_why.push(why);
        }
        let pinned = keys.map(|key| (key, BTreeSet::from(["judge".to_owned()]))).into();
        let census = summary(Some(&fold), None, &pinned, &BTreeMap::new(), &[], true);
        let Some(Value::Array(rows)) = census.get("rows") else { panic!("{census:?}") };
        let causes: Vec<_> = rows.iter().map(|row| row.get("cause")).collect();
        assert_eq!(causes, [Some(&Value::Str("judge".into())), None]);
        let classes = census.get("pinned_by_class").unwrap();
        assert_eq!(classes.get("judge"), Some(&json_u64(1)));
    }

    /// A reader's names and the subjects of its edits. A name counts only in a reader that
    /// planned, and an insertion writes a name as a claim does.
    #[test]
    fn a_specialization_is_unwritten_by_what_the_readers_that_planned_decide() {
        use slip_model::edits::{
            Edits, Failure, FailureKind, InsertClaim, InsertStance, Reason, SCHEME,
        };
        let key = Digest([1; 32]);
        let name = crate::migrate_run::SiteProposal {
            path: b"/src/m.cpp".to_vec(),
            lo: 4,
            hi: 9,
            proposal: "keep".into(),
            declaration: Some(key),
            specialization: vec![key],
            retained_spelling: None,
            found_breaks_h: false,
            found: vec![],
            entities: vec![],
            found_refused: false,
            demanded: vec![],
            head: None,
        };
        let edits = |failure, insertions| Edits {
            scheme: SCHEME,
            transform: Digest([0; 32]),
            failure,
            files: vec![],
            subjects: vec![],
            links: vec![],
            claims: vec![],
            groups: vec![],
            reports: vec![],
            changed: vec![],
            renamed: vec![],
            instances: vec![],
            insertions,
            insert_groups: vec![],
            free_in: None,
        };
        let movers = |edits: Edits| {
            let mut names = Unwritten::default();
            names.observe(std::slice::from_ref(&name), Some(&edits));
            names.movers(&[key], &BTreeSet::new())
        };
        let place = (b"/src/m.cpp".to_vec(), 4, 9);
        assert_eq!(movers(edits(None, vec![])), BTreeMap::from([(key, place)]));

        let failure = Failure {
            kind: FailureKind::Uncaught,
            message: String::new(),
            place: None,
            rendered: String::new(),
            refusal: None,
        };
        assert_eq!(movers(edits(Some(failure), vec![])), BTreeMap::new());

        let pair = InsertClaim {
            file: 0,
            at: 4,
            side: Side::After,
            rank: 2,
            stance: InsertStance::Insert,
            token: Some(TokenRange { lo: 3, hi: 4 }),
            pieces: vec![Piece::Literal(b" using namespace acme;".to_vec())],
            subjects: vec![key],
            reason: Reason::None,
            tiers: tiers::T0,
            macro_site: None,
            votes: 1,
            notes: vec![],
        };
        assert_eq!(movers(edits(None, vec![pair])), BTreeMap::new());
    }

    #[test]
    fn wp501_unexplained_is_a_visible_defect() {
        let mut report = Vec::new();
        let mut census = StayerCensus {
            written: None,
            movers: 2,
            stayers: 1,
            by_rule: BTreeMap::new(),
            pinned: BTreeMap::new(),
        };
        report_defect(&mut report, &census);
        assert!(report.is_empty());
        census.by_rule.insert(label(None, true), 1);
        assert_eq!(census.json().get("by_rule").unwrap().get("-:unexplained"), Some(&json_u64(1)));
        report_defect(&mut report, &census);
        assert_eq!(report, b"migrate run: census defect: 1 unexplained stayers\n");
    }

    #[test]
    fn wp496_mover_must_be_on_a_write_even_when_the_counts_agree() {
        let json = slip_model::json::parse(include_bytes!(
            "../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let mut set = EditSet::from_json(&json).unwrap();
        let replace = set.edits[0].subjects[0];
        let insert = slip_model::hash::content_digest(b"insertion");
        let absent = slip_model::hash::content_digest(b"unwritten");
        set.edits.truncate(1);
        set.edits[0].subjects = vec![replace];
        set.insertions.edits = vec![InsertEdit {
            file: 0,
            at: 1,
            side: Side::After,
            rank: 0,
            token: TokenRange { lo: 0, hi: 1 },
            pieces: vec![Piece::Literal(b"ns".to_vec())],
            subjects: vec![insert],
            tiers: tiers::T0,
            macro_site: None,
            notes: vec![],
            observers: 1,
            votes: 1,
            first: vec![],
        }];
        check_mover_writes(&[insert, replace], None, &set, &[]).unwrap();
        check_mover_writes(&[insert], None, &set, &[]).unwrap();
        set.subjects[0].id = absent;
        let Err(Failure::Input(message)) = check_mover_writes(&[replace, absent], None, &set, &[])
        else {
            panic!("the subject table is not a write");
        };
        assert!(message.contains("internal error: 2 reported movers, 1 covered"), "{message}");
    }

    // These stops can withhold an already reduced set. Neither the state
    // of that set nor the stop label can authorize a moved count.
    fn withheld(stop: &str) {
        let stopped =
            Unpublished { names: BTreeMap::new(), owned: BTreeSet::from([Digest([1; 32])]), stop };
        let mut last =
            RoundSummary { movers: 1, stop_reason: stop.into(), ..RoundSummary::default() };
        let attempted = StayerCensus {
            written: None,
            movers: 1,
            stayers: 0,
            by_rule: BTreeMap::new(),
            pinned: BTreeMap::new(),
        };
        stopped.project(&mut last, Some(attempted));
        assert_eq!((last.movers, last.stayers), (0, 1));
        assert_eq!(stopped.census(None).by_rule[&format!("stop:{stop}")], 1);
        assert_eq!(super::super::PinBudget::of(&[last]).budget, 1);
    }

    #[test]
    fn wp496_stuck() {
        withheld("stuck");
    }
    #[test]
    fn wp496_verify_rejected() {
        withheld("verify_rejected");
    }
    #[test]
    fn wp496_rq_unemitted_without_publication() {
        withheld("rq_unemitted");
    }
}

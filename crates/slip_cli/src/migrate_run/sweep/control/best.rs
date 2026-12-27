//! WP-818, TRIAL. The best image that all readers accepted, kept to be
//! published at any other stop, and what each plan held.
use super::*;
use crate::migrate_run::trial::FoldInputs;

/// An accepted image with all that its plan was made from.
pub(in super::super::super) struct Best {
    pub(super) image: Prepared,
    pub(super) evidence: Measured,
    /// The report of the search that accepted it.
    pub(super) trace: Value,
    pub(in super::super::super) inputs: Rc<FoldInputs>,
    /// How many stays the run had then. Those after it are of plans that are
    /// dropped.
    stays: usize,
    unwritten: usize,
    /// The stop in whose place it is published, and why that was.
    ended: Option<(String, String)>,
}

impl Best {
    /// None outside of a plan that can be made again.
    pub(super) fn new(
        image: Prepared,
        evidence: Measured,
        report: Value,
        basis: &Basis<'_>,
        trace: &Trace,
    ) -> Option<Self> {
        Some(Self {
            image,
            evidence,
            trace: report,
            inputs: Rc::clone(basis.inputs?),
            stays: trace.stays.len(),
            unwritten: trace.unwritten.len(),
            ended: None,
        })
    }

    pub(super) fn moved(&self) -> usize {
        self.image.movers.len()
    }

    pub(super) fn ended(&self) -> bool {
        self.ended.is_some()
    }

    /// Whether this is the first end of the run.
    pub(in super::super::super) fn end(&mut self, stop: &str, why: &str) -> bool {
        let first = self.ended.is_none();
        if first {
            self.ended = Some((stop.to_owned(), why.to_owned()));
        }
        first
    }

    /// The stop that the image is published in place of, and the plan and size
    /// of the image. The later stays leave the report of the published plan
    /// and are listed here.
    pub(super) fn report(&mut self, trace: &mut Trace, refused: Option<&Refused>) -> Value {
        let (stop, why) = self.ended.take().unwrap_or_default();
        let dropped = trace.stays.split_off(self.stays.min(trace.stays.len()));
        trace.unwritten.truncate(self.unwritten);
        trace.refused_stay = None;
        let mut fields = vec![
            ("stop", Value::Str(stop)),
            ("why", Value::Str(why)),
            ("plan", json_u64(self.inputs.round)),
            ("moved", json_u64(self.moved() as u64)),
            ("published", Value::Bool(refused.is_none())),
            ("dropped_stays", Value::Array(dropped)),
        ];
        fields.extend(refused.map(|r| ("differs", Value::Str(r.why.clone()))));
        json_obj(fields)
    }
}

/// Whether `made` is the image `kept` to the byte (equal sets have equal bytes): only then does the judgment
/// of `kept` speak of it.
pub(super) fn same_image(kept: &Prepared, made: &Prepared) -> std::result::Result<(), Refused> {
    let differs = |what: &str| {
        let why = format!("the kept image was made again with another {what}");
        Err(Refused { stop: "kept_image_differs", why })
    };
    if kept.id != made.id {
        return differs("id");
    }
    if kept.set_id != made.set_id || kept.set != made.set {
        return differs("edit set");
    }
    if kept.overlay.to_bytes() != made.overlay.to_bytes() || kept.files != made.files {
        return differs("text");
    }
    if kept.movers != made.movers || kept.declared.to_bytes() != made.declared.to_bytes() {
        return differs("set of movers");
    }
    Ok(())
}

impl Engine<'_, '_> {
    /// Make the image of `best` again, in its own plan. Nothing of the plans
    /// after it is asked: neither the openings that they left out nor the
    /// edits that their judgments refuted.
    pub(super) fn remake(&mut self, best: &Best) -> Result<std::result::Result<(), Refused>> {
        best.image.frame.restore(self.p);
        Ok(self.prepare(None)?.and_then(|made| same_image(&best.image, &made)))
    }
}

impl Projection {
    /// Ask for the plan of the best image again.
    pub(super) fn replay_plan(
        mut self,
        basis: &Basis<'_>,
        basis_id: Digest,
        driver: &Driver,
        counts: Counts,
        judges: u64,
    ) -> Outcome {
        let kept = driver.kept_inputs().expect("there is a best image");
        self.pins.clear();
        self.trace.follows.clone_from(&kept.follows);
        let mut outcome = self.plan_again(basis.round, basis_id, 0, counts, judges);
        if let Outcome::Replan(next) = &mut outcome {
            next.replace = Some(kept);
        }
        outcome
    }

    /// What this plan held, by reason, and what is tied to that, by the kind of
    /// the last tie.
    pub(super) fn plan_row(
        &self,
        basis: &Basis<'_>,
        plan: &FoldOutput,
        table: &Physical,
        judgments: u64,
        best: Option<&Best>,
    ) -> Value {
        let none = BTreeSet::new();
        let pins = basis.inputs.map_or(&none, |inputs| &inputs.pins);
        let mut reasons = BTreeMap::<String, &str>::new();
        let text = |unit: &Value, key| unit.get(key).and_then(Value::as_str).map(str::to_owned);
        let units = |steps: &[Value]| {
            let steps = steps.iter().filter_map(|step| step.get("units")?.as_array());
            steps.flatten().cloned().collect::<Vec<_>>()
        };
        let (opened, stayed) = (units(&self.trace.unwritten), units(&self.trace.stays));
        reasons.extend(opened.iter().filter_map(|u| Some((text(u, "key")?, "opening"))));
        reasons.extend(
            stayed.iter().filter_map(|u| Some((text(u, "key")?, u.get("reason")?.as_str()?))),
        );
        let mut holds = BTreeMap::<String, u64>::new();
        for pin in pins {
            let reason = reasons.get(&pin.to_string()).copied().unwrap_or("other");
            *holds.entry(reason.to_owned()).or_default() += 1;
        }
        let mut tied = BTreeMap::<String, u64>::new();
        for (_, kind) in table.closure_edges(pins).into_values() {
            *tied.entry(kind.to_owned()).or_default() += 1;
        }
        json_obj(vec![
            ("plan", json_u64(basis.round)),
            ("movers", json_u64(plan.mover_units.len() as u64)),
            ("stayers", json_u64(plan.stayer_units.len() as u64)),
            ("judgments", json_u64(judgments)),
            ("holds", map_to_json(&holds)),
            ("tied", map_to_json(&tied)),
            ("best_moved", json_u64(best.map_or(0, Best::moved) as u64)),
        ])
    }
}

/// One line for a row of [`Projection::plan_row`].
pub(super) fn plan_line(row: &Value) -> String {
    let n = |key| row.get(key).and_then(Value::as_u64).unwrap_or_default();
    let by = |key| {
        let Some(Value::Object(fields)) = row.get(key) else { return "none".into() };
        let each = fields.iter().map(|(kind, n)| format!("{kind} {}", n.as_u64().unwrap_or(0)));
        let each: Vec<_> = each.collect();
        if each.is_empty() { "none".into() } else { each.join(", ") }
    };
    format!(
        "plan {}: {} mover(s), {} stayer(s), {} judgment(s); holds: {}; tied to them: {}; best \
         image: {} moved",
        n("plan"),
        n("movers"),
        n("stayers"),
        n("judgments"),
        by("holds"),
        by("tied"),
        n("best_moved")
    )
}

/// One line for [`Best::report`].
pub(super) fn kept_line(kept: &Value) -> String {
    let n = |key| kept.get(key).and_then(Value::as_u64).unwrap_or_default();
    let text = |key| kept.get(key).and_then(Value::as_str).unwrap_or_default();
    let (stop, plan, moved) = (text("stop"), n("plan"), n("moved"));
    match text("differs") {
        "" => format!("stopped by {stop}: published the image of plan {plan}, {moved} moved"),
        why => format!("internal error: stopped by {stop}, and nothing is published: {why}"),
    }
}

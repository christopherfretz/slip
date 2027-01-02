//! WP-1068 (`spec/landed/migrate/WP-1068.md`). A stay that drags others is the largest
//! cause of what does not move, and no reader refuses the image for it. So it is an item
//! of its own, ahead of the others. It changes nothing about who stays.
use super::*;
use crate::migrate_run::stay_rule_name;
use slip_reduce::fold::PlanGapKind;

/// The kind of such an item.
pub(in super::super) const SPREADS: &str = "stay_spreads";
/// How many members of the root, and of the units that did not parse, an item names.
const NAMED: usize = 3;
/// How many of the entities that are tied to the root itself it names.
const TIED: usize = 5;

impl Judged<'_> {
    /// An item for each root of the plan that has followers, the one with the most first.
    /// A plan that looks past a collision has stays that nothing but the list asked for.
    pub(super) fn spreads(
        &self,
        told: &BTreeMap<Digest, Told>,
        texts: &mut Texts<'_>,
    ) -> Vec<Value> {
        let roots = self.plan.stay_roots().filter(|_| self.p.trace.past.plans == 0);
        let Some(mut roots) = roots else { return Vec::new() };
        // What a split call keeps back is told by the item of the call.
        let told_there: BTreeSet<_> =
            self.splits().flat_map(|split| split.locals.iter().chain(&split.kept)).collect();
        let all_told = |key| {
            let followers = self.table.followers_of(key, &roots.followers);
            followers.iter().all(|follower| told_there.contains(follower))
        };
        roots.roots.retain(|root| {
            root.followers > 0 && (told_there.is_empty() || !all_told(&root.why.key))
        });
        let places = self.table.places(&roots.roots.iter().map(|root| root.why.key).collect());
        let not_parsed = self.not_parsed();
        let one = |root: &slip_reduce::fold::StayRoot<'_>| {
            let why = root.why;
            let rule = why.rule.map_or("-", stay_rule_name);
            let mut row = Row::new(None, Class::Stay, SPREADS);
            row.at = match (places.get(&why.key), &why.at) {
                (Some((path, lo)), _) => Some(self.at(path, *lo)),
                // The rule S2 has the file alone.
                (None, Some((path, _))) => Some(At::File(self.root.shown(path).to_vec())),
                (None, None) => None,
            };
            row.subjects.insert(why.key);
            self.name_locals(&mut row);
            let name = self.name(&why.key).unwrap_or_else(|| why.name.clone());
            let (n, s) = (root.followers, if root.followers == 1 { "y" } else { "ies" });
            let message = format!(
                "`{name}` stays by the rule {rule} ({}), and {n} entit{s} tied to it, directly \
                 or through others, with it",
                why.arm
            );
            let mut evidence = Encoder::new();
            evidence.str(rule).str(&why.arm).uv(n);
            let evidence = tagged_digest("slip.control.evidence.v1", evidence.as_bytes());
            let tied = self.table.directly_tied(&why.key, &roots.followers);
            let direct = tied.iter().take(TIED).map(|(key, tie)| {
                json_obj(vec![
                    ("name", or_null(self.name(key).as_deref())),
                    ("tie", Value::Str((*tie).into())),
                ])
            });
            let readers = vec![
                ("count", json_u64(0)),
                ("first", Value::Array(vec![])),
                ("witness", Value::Null),
                ("all_readers", Value::Array(vec![])),
            ];
            let mut fields = vec![
                ("id", Value::Str(row.id())),
                ("class", Value::Str(row.class.name().into())),
                ("kind", Value::Str(row.kind.clone())),
                ("label", Value::Str(row.class.label().into())),
                ("state", Value::Str("open".into())),
                ("order", json_u64(1)),
                ("blocks", Value::Str("refused".into())),
                ("readers", json_obj(readers)),
                ("place", place(row.at.as_ref(), None, &self.root, texts)),
                ("message", Value::Str(message)),
                ("name", Value::Str(name)),
                ("rule", Value::Str(rule.into())),
                ("arm", Value::Str(why.arm.clone())),
            ];
            if why.rule == Some(slip_model::migrate::StayReason::S2DeclaredOnly) {
                let first = why.via.iter().take(NAMED).map(|(key, name)| {
                    Value::Str(if name.is_empty() { key.to_string() } else { name.clone() })
                });
                fields.push(("members", json_u64(why.via_count)));
                fields.push(("held_by_members", Value::Array(first.collect())));
            }
            fields.extend([
                ("followers", json_u64(n)),
                ("tied", json_u64(tied.len() as u64)),
                ("tied_first", Value::Array(direct.collect())),
            ]);
            fields.extend(not_parsed.clone().into_iter().flatten());
            fields.extend([
                ("entities", Value::Array(vec![self.entity(&why.key, ("subject", None), told)])),
                ("entities_omitted", json_u64(0)),
                ("evidence", Value::Str(evidence.to_string())),
                ("tried", Value::Array(vec![])),
                ("resolutions", Value::Array(vec![])),
                no_step_of(row.gap()),
            ]);
            json_obj(fields)
        };
        roots.roots.iter().map(one).collect()
    }

    /// What is said of the units without a parse, and the first of them by path, which is
    /// the order of the gaps.
    fn not_parsed(&self) -> Option<[(&'static str, Value); 2]> {
        let gaps = self.basis.plan_gaps.iter().filter(|gap| gap.kind == PlanGapKind::Unparsed);
        let paths: Vec<_> = gaps.map(|gap| self.main(&gap.what)).collect();
        let said = format!(
            "{} unit(s) of the database did not parse: a definition may be in one of them",
            paths.len()
        );
        let first = paths.iter().take(NAMED).cloned().map(Value::Str).collect();
        let fields = [("not_parsed", Value::Str(said)), ("not_parsed_first", Value::Array(first))];
        (!paths.is_empty()).then_some(fields)
    }
}

/// The lines of such an item after its place, at most ten.
pub(super) fn lines(item: &Value) -> Vec<String> {
    let array = |key: &str| item.get(key).and_then(Value::as_array).unwrap_or_default();
    let names =
        |key: &str| array(key).iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
    let number = |key: &str| item.get(key).and_then(Value::as_u64).unwrap_or_default();
    let more = |all: u64, shown: usize| match all.saturating_sub(shown as u64) {
        0 => String::new(),
        left => format!(" and {left} more"),
    };
    let mut lines = vec![word(item, "message")];
    let members = array("held_by_members");
    if !members.is_empty() {
        let left = more(number("members"), members.len());
        lines.push(format!("held by {}{left}", names("held_by_members")));
    }
    if item.get("not_parsed").is_some() {
        lines.push(format!("{}: {}", word(item, "not_parsed"), names("not_parsed_first")));
    }
    let tied = array("tied_first");
    lines.extend(tied.iter().map(|of| format!("tied {} ({})", word(of, "name"), word(of, "tie"))));
    let left = number("tied").saturating_sub(tied.len() as u64);
    if left > 0 {
        lines.push(format!("and {left} more tied to it"));
    }
    lines
}

#[cfg(test)]
mod tests;

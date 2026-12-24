//! WP-726. A mover stays if the first image writes one of its openings and not
//! another: its class is declared in the new namespace and defined in the old
//! one, say. That image is wrong before it is judged, and no step of the search
//! writes a refused opening. It needs a new plan, as a unit does that stays
//! after a rejection. A mover with no written opening needs none: the map that
//! refused its opening has the old name at each use.
use super::*;
use crate::migrate_run::census::Follows;

/// Every refusal of the planner by file and first byte: the reason, and the
/// certificate's word for it if there is one.
#[derive(Default)]
pub(super) struct Refusals(BTreeMap<Vec<u8>, BTreeMap<u64, BTreeSet<String>>>);

impl Refusals {
    pub(super) fn observe(&mut self, shard: &Shard) {
        let Some(edits) = &shard.edits else { return };
        for c in edits.claims.iter().filter(|c| c.stance == Stance::Refuse) {
            // What follows the first word of a note names a place.
            let note = c.notes.iter().map(|n| String::from_utf8_lossy(n)).find_map(|n| {
                n.split([' ', '(']).next().filter(|w| !w.is_empty()).map(ToOwned::to_owned)
            });
            let mut why = c.reason.name().to_owned();
            why.extend(note.into_iter().flat_map(|word| [":".to_owned(), word]));
            let path = &edits.files[c.file as usize].path;
            if !self.0.contains_key(path) {
                self.0.insert(path.clone(), BTreeMap::new());
            }
            self.0.get_mut(path).unwrap().entry(c.lo).or_default().insert(why);
        }
    }

    /// Why the opening with this name was refused. The refusal is at its first
    /// token.
    fn why(&self, table: &Physical, at: &Site) -> &str {
        let (path, lo, hi, _) = coordinates(at);
        let root = table.roots.get(path).into_iter().flatten();
        let mut root = root.filter(|root| root.open == lo || root.sites.contains(&(lo, hi)));
        let found = root.next().and_then(|root| {
            let file = self.0.get(path)?;
            let names = root.sites.iter().map(|site| site.0);
            std::iter::once(root.open).chain(names).find_map(|lo| file.get(&lo)?.first())
        });
        found.map_or("no_refusal", String::as_str)
    }
}

impl Trace {
    /// The plans in which movers stay for an opening that is not written. Null
    /// if the rule is off.
    pub(super) fn unwritten(&self) -> Value {
        if self.unwritten_off { Value::Null } else { Value::Array(self.unwritten.clone()) }
    }
}

impl Projection {
    /// Pin each mover that the first image moves in one opening and leaves in
    /// another. False if there is none, or if the fold refuses the plan in
    /// which they stay.
    pub(super) fn keep_unwritten(
        &mut self,
        basis: &Basis<'_>,
        first_id: Digest,
        plan: &FoldOutput,
        table: &Physical,
        driver: &Driver,
    ) -> Result<bool> {
        // A later pass starts from this one's image and may write the opening.
        // The report and the text say that the rule is off.
        if basis.args.passes > 1 {
            self.trace.unwritten_off = true;
            return Ok(false);
        }
        let Ok((_, set, _)) = self.edits(basis, Some(first_id))? else { return Ok(false) };
        let (mut unwritten, moved) = Self::openings(table, &set);
        unwritten
            .retain(|key, _| moved.contains(key) && plan.mover_units.binary_search(key).is_ok());
        if unwritten.is_empty() {
            return Ok(false);
        }
        let name = |key: &Digest| table.label(key).unwrap_or_default().to_owned();
        let pins = self.pins.iter().chain(unwritten.keys()).copied().collect();
        let Some(refold) = basis.refold else { return Ok(false) };
        let (follows, refused) = match refold(&pins, driver) {
            Ok(follows) => (follows, None),
            Err(why) => (Follows::new(), Some(why)),
        };
        let units = unwritten.iter().map(|(key, at)| {
            json_obj(vec![
                ("key", Value::Str(key.to_string())),
                ("name", Value::Str(name(key))),
                ("reason", Value::Str(self.refusals.why(table, at).into())),
                ("opening", blame::location(at)),
            ])
        });
        let followers = follows.iter().map(|(key, (name, of))| {
            json_obj(vec![
                ("key", Value::Str(key.to_string())),
                ("name", Value::Str(name.clone())),
                ("follows", of.map_or(Value::Null, |of| Value::Str(of.to_string()))),
            ])
        });
        let mut row = vec![
            ("map_round", json_u64(basis.round)),
            ("units", Value::Array(units.collect())),
            ("followers", Value::Array(followers.collect())),
        ];
        let kept = refused.is_none();
        row.extend(refused.map(|why| ("refused", Value::Str(why))));
        self.trace.unwritten.push(json_obj(row));
        if kept {
            for (key, at) in unwritten {
                let reason = format!("unwritten_opening:{}", self.refusals.why(table, &at));
                let _ = writeln!(self.explain, "adopted\t{key}\topening\t0\t{reason}\tunit");
                self.pins.insert(key);
                self.trace.causes.insert(key, reason);
            }
            self.trace.follows.extend(follows.into_iter().map(|(key, (_, of))| (key, of)));
        }
        Ok(kept)
    }
}

/// What a run with more than one pass prints, since the rule is off in it.
pub(in super::super) const OFF: &str =
    "openings that are not written keep no mover back: --passes is above 1";

/// One line for each opening that was not written, with what stays for it.
pub(in super::super) fn text(out: &mut dyn Write, ladders: &Value) {
    let rows = |v: &Value, key| {
        v.get(key).and_then(Value::as_array).map(<[Value]>::to_vec).unwrap_or_default()
    };
    let field = |v: &Value, key| v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    for step in rows(ladders, "unwritten_openings") {
        let mut openings = BTreeMap::<_, u64>::new();
        for unit in rows(&step, "units") {
            let at = unit.get("opening");
            let lo = at.and_then(|at| at.get("lo")).and_then(Value::as_u64).unwrap_or_default();
            let path = at.map(|at| field(at, "path")).unwrap_or_default();
            *openings.entry((path, lo, field(&unit, "reason"))).or_default() += 1;
        }
        for ((path, lo, reason), units) in openings {
            let _ = writeln!(out, "not written {path}:{lo}: {units} mover(s) stay, {reason}");
        }
        let followers = rows(&step, "followers").len();
        if followers != 0 {
            let _ = writeln!(out, "with them {followers} unit(s) stay that are tied to one");
        }
        if step.get("refused").is_some() {
            let _ = writeln!(out, "they move all the same: {}", field(&step, "refused"));
        }
    }
}

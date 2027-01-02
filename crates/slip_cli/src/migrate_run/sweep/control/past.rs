//! WP-950. Two declarations that get one name keep their readers from parsing,
//! and every cause behind them from being seen. So the run plans again as if the
//! movers of these collisions stayed, only to list what such an image shows. No
//! plan of that kind is published, whatever its verdict is.
use super::conflicts;
use super::*;
use std::cmp::Reverse;
use std::path::{Path, PathBuf};

/// What moves in each collision of declarations of a list, by the item's id.
pub(super) type Collisions = BTreeMap<String, BTreeSet<Digest>>;

#[derive(Clone, Default)]
pub(in super::super::super) struct LookPast {
    /// The plans made only to look past a collision.
    pub plans: u64,
    /// What stays in them, with its name.
    stays: BTreeMap<Digest, String>,
    /// The collisions that they stay for.
    past: BTreeSet<String>,
    /// The list of all plans so far, and where it is. Its header is that of the
    /// first plan, whose image is the one that was proposed.
    list: Option<Value>,
    /// What can be done about each item of it.
    steps: conflicts::Steps,
    written: Option<Value>,
    /// What the search of each plan reports.
    pub(super) searched: Vec<Value>,
    /// Why the fold makes no plan with them.
    refused: Option<String>,
}

/// What drags others stays first, as the list has it (WP-1068), and the open places come
/// after each other item of their order (WP-1133).
fn order(item: &Value) -> (bool, u64, bool, Reverse<u64>) {
    let count = item.get("readers").and_then(|r| r.get("count")).and_then(Value::as_u64);
    let open = word(item, "kind") == conflicts::slots::SLOT;
    // The readers of an open place are not refused for it.
    let count = count.filter(|_| !open);
    let order = item.get("order").and_then(Value::as_u64).unwrap_or_default();
    let other = word(item, "kind") != conflicts::SPREADS;
    (other, order, open, Reverse(count.unwrap_or_default()))
}

fn word<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn set(of: &mut Value, key: &str, value: Value) {
    let Value::Object(fields) = of else { return };
    match fields.iter_mut().find(|(k, _)| k == key) {
        Some((_, old)) => *old = value,
        None => fields.push((key.into(), value)),
    }
}

fn take_items(list: &mut Value) -> Vec<Value> {
    let Value::Object(fields) = list else { return Vec::new() };
    match fields.iter_mut().find(|(key, _)| key == "items") {
        Some((_, Value::Array(items))) => std::mem::take(items),
        _ => Vec::new(),
    }
}

impl LookPast {
    /// All that stays in the next plan for this alone.
    pub fn stays(&self) -> impl Iterator<Item = Digest> + '_ {
        self.stays.keys().copied()
    }

    /// Where the list is, for the report of the run.
    pub(super) fn written(&self) -> Option<Value> {
        self.written.clone()
    }

    /// Add to the list what the last plan shows and no plan before it did, with
    /// the collisions that hid it.
    fn add(&mut self, mut list: Value, steps: conflicts::Steps) {
        self.steps.add(steps);
        let Some(all) = &mut self.list else {
            self.list = Some(list);
            return;
        };
        let mut items = take_items(all);
        let has = |item: &Value| items.iter().any(|old| word(old, "id") == word(item, "id"));
        let mut new: Vec<_> = take_items(&mut list).into_iter().filter(|i| !has(i)).collect();
        for item in &mut new {
            let past = self.past.iter().cloned().map(Value::Str).collect();
            set(item, "seen_past", Value::Array(past));
        }
        items.append(&mut new);
        items.sort_by_key(order);
        set(all, "items", Value::Array(items));
    }

    /// Add to the report of the plan that was proposed what the others found.
    pub(in super::super::super) fn report(self, ladders: &mut Value) {
        let Value::Object(fields) = ladders else { return };
        let Some((_, first)) = fields.iter_mut().find(|(key, _)| key == "judged_control") else {
            return;
        };
        set(first, "look_past", Value::Array(self.searched));
        if let Some(written) = self.written {
            set(first, conflicts::FIELD, written);
        }
    }

    /// Fill in the header of the list with what is known now.
    fn complete(&mut self) -> Option<&Value> {
        let list = self.list.as_mut()?;
        let mut items = take_items(list);
        for item in &mut items {
            if self.past.contains(word(item, "id")) {
                set(item, "state", Value::Str("looked_past".into()));
            }
        }
        conflicts::count(list, &items);
        set(list, "items", Value::Array(items));
        let mut names: Vec<_> = self.stays.values().cloned().collect();
        names.sort();
        let names = names.into_iter().map(Value::Str).collect();
        let mut header = vec![("plans", json_u64(self.plans)), ("stays", Value::Array(names))];
        header.extend(self.refused.clone().map(|why| ("refused", Value::Str(why))));
        set(list, "look_past", json_obj(header));
        set(list, "tool_gaps", self.steps.gaps());
        Some(list)
    }

    /// Write what is known now. A later plan can end without an image, and then
    /// this is the list of the run.
    fn write(&mut self, dir: &Path, basis: &Basis<'_>) -> Result<()> {
        self.complete();
        let Some(list) = &self.list else { return Ok(()) };
        self.written = Some(conflicts::write(dir, list, &self.steps, basis)?);
        Ok(())
    }
}

/// WP-1091. Write the list of judgment `number` alone, and say where it is and how many items
/// it has. It has the header of the list of a run, but for why the search stopped. `trial`: the
/// image is of a batch that the search tries, and not the first one of a plan.
pub(super) fn write_judgment(
    dir: &Path,
    number: u64,
    trial: bool,
    (list, _, steps): conflicts::Listed,
) -> Result<(PathBuf, usize)> {
    let mut only = LookPast::default();
    only.add(list, steps);
    only.complete();
    let mut list = only.list.unwrap_or(Value::Null);
    if let Value::Object(fields) = &mut list {
        let of = [
            (conflicts::OF_JUDGMENT.to_owned(), json_u64(number)),
            ("trial".to_owned(), Value::Bool(trial)),
            ("search".to_owned(), Value::Str("went_on".into())),
        ];
        fields.splice(1..1, of);
    }
    conflicts::write_list(dir, &conflicts::of_judgment(number), &list)
}

/// The step that makes the list is about its items.
fn count_items(list: &Value) {
    let items = list.get("items").and_then(Value::as_array);
    slip_exec::progress::count(items.map_or(0, <[Value]>::len));
}

impl Projection {
    /// Write the list of a run that ends with it.
    pub(super) fn list_alone(
        &mut self,
        (list, _, steps): conflicts::Listed,
        basis: &Basis<'_>,
    ) -> Result<()> {
        count_items(&list);
        let Some(dir) = &basis.args.rounds_dir else { return Ok(()) };
        self.trace.past.add(list, steps);
        self.trace.past.write(dir, basis)
    }

    /// List what the image shows, and say whether the run plans again to see
    /// what its collisions hide: at most `--look-past` times, and only for a
    /// collision that no plan before had.
    pub(super) fn look_past(
        &mut self,
        (list, collisions, steps): conflicts::Listed,
        basis: &Basis<'_>,
        table: &Physical,
        judges: u64,
    ) -> Result<bool> {
        count_items(&list);
        let Some(dir) = &basis.args.rounds_dir else { return Ok(false) };
        self.trace.past.add(list, steps);
        let past = &self.trace.past;
        let new: BTreeMap<_, _> =
            collisions.into_iter().filter(|(id, _)| !past.past.contains(id)).collect();
        let more: BTreeSet<_> = new.values().flatten().copied().collect();
        let left = past.plans < basis.args.look_past
            && judges < basis.args.judge_rounds
            && !basis.args.back_out
            && basis.args.passes <= 1
            && more.iter().any(|key| !past.stays.contains_key(key));
        let mut again = false;
        if let Some(refold) = basis.refold.filter(|_| left) {
            let all = self.trace.run.pins_with(past.stays().chain(more.iter().copied()));
            let folded = refold(&Pins::Exactly(all));
            let past = &mut self.trace.past;
            match folded {
                Ok(_) => {
                    let name = |key: &Digest| {
                        table.label(key).map_or_else(|| key.to_string(), ToOwned::to_owned)
                    };
                    past.plans += 1;
                    past.stays.extend(more.iter().map(|key| (*key, name(key))));
                    past.past.extend(new.into_keys());
                    again = true;
                }
                Err(why) => past.refused = Some(why),
            }
        }
        self.trace.past.write(dir, basis)?;
        Ok(again)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, kind: &str, readers: u64) -> Value {
        json_obj(vec![
            ("id", Value::Str(id.into())),
            ("kind", Value::Str(kind.into())),
            ("order", json_u64(1)),
            ("readers", json_obj(vec![("count", json_u64(readers))])),
        ])
    }

    /// The ids of the list that the items of `plans` make, one plan after the other.
    fn merged(plans: Vec<Vec<Value>>) -> Vec<String> {
        let mut past = LookPast::default();
        for items in plans {
            let list = json_obj(vec![("items", Value::Array(items))]);
            past.add(list, conflicts::Steps::default());
        }
        let items = take_items(past.list.as_mut().unwrap());
        items.iter().map(|item| word(item, "id").to_owned()).collect()
    }

    /// WP-1068: what a later plan adds comes after the stays that others follow, which keep
    /// their own order.
    #[test]
    fn wp1068_a_later_plan_leaves_the_stays_that_others_follow_first() {
        let stays = [item("many", conflicts::SPREADS, 0), item("few", conflicts::SPREADS, 0)];
        let first = [&stays[..], &[item("one", "sema_redefinition", 1)]].concat();
        let ids = merged(vec![first, vec![item("more", "sema_redefinition", 9)]]);
        assert_eq!(ids, ["many", "few", "more", "one"]);
    }

    /// `spec/landed/migrate/WP-1133.md` §2: open places come after each other root, also after
    /// one that a later plan adds and that has no refused reader.
    #[test]
    fn wp1133_a_root_of_a_later_plan_comes_before_the_open_places() {
        let open = item("open", conflicts::slots::SLOT, 3);
        let first = vec![item("clash", "sema_redefinition", 1), open];
        let later =
            vec![item("unwritten", "opening_not_written", 0), item("name", "denotes_other", 2)];
        assert_eq!(merged(vec![first, later]), ["name", "clash", "unwritten", "open"]);
    }
}

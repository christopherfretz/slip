//! WP-950. Two declarations that get one name keep their readers from parsing,
//! and every cause behind them from being seen. So the run plans again as if the
//! movers of these collisions stayed, only to list what such an image shows. No
//! plan of that kind is published, whatever its verdict is.
use super::conflicts;
use super::*;
use crate::migrate_run::census::Follows;
use std::cmp::Reverse;
use std::collections::btree_map::Entry;

/// What moves in each collision of declarations of a list, by the item's id.
pub(super) type Collisions = BTreeMap<String, BTreeSet<Digest>>;

/// Why such a unit stays in the words of the census.
const REASON: &str = "look_past";

#[derive(Default)]
pub(in super::super) struct LookPast {
    /// The plans made only to look past a collision.
    pub plans: u64,
    /// What stays in them, with its name.
    stays: BTreeMap<Digest, String>,
    ties: BTreeMap<Digest, Option<Digest>>,
    /// The collisions that they stay for.
    past: BTreeSet<String>,
    /// The list of all plans so far, and where it is. Its header is that of the
    /// first plan, whose image is the one that was proposed.
    list: Option<Value>,
    written: Option<Value>,
    /// What the search of each plan reports.
    pub(super) searched: Vec<Value>,
    /// Why the fold makes no plan with them.
    refused: Option<String>,
}

fn order(item: &Value) -> (u64, Reverse<u64>) {
    let count = item.get("readers").and_then(|r| r.get("count")).and_then(Value::as_u64);
    let order = item.get("order").and_then(Value::as_u64).unwrap_or_default();
    (order, Reverse(count.unwrap_or_default()))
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

    pub(in super::super) fn explain(&self, kept: &mut Causes) {
        for &key in self.stays.keys() {
            kept.causes.entry(key).or_insert_with(|| REASON.into());
        }
        for (&key, &of) in &self.ties {
            if let Entry::Vacant(cause) = kept.causes.entry(key) {
                cause.insert(format!("{REASON}:tie"));
                kept.follows.insert(key, of);
            }
        }
    }

    /// Add to the list what the last plan shows and no plan before it did, with
    /// the collisions that hid it.
    fn add(&mut self, mut list: Value) {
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

    /// The report of the run: that of the first plan, with those of the others.
    pub(super) fn report(&mut self, last: Value) -> Value {
        if self.searched.is_empty() {
            return last;
        }
        self.searched.push(last);
        let mut first = self.searched.remove(0);
        set(&mut first, "look_past", Value::Array(std::mem::take(&mut self.searched)));
        first
    }

    /// Write what is known now. A later plan can end without an image, and then
    /// this is the list of the run.
    fn write(&mut self, dir: &std::path::Path) -> Result<()> {
        let Some(list) = &mut self.list else { return Ok(()) };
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
        self.written = Some(conflicts::write(dir, list)?);
        Ok(())
    }
}

impl Projection {
    /// List what the image shows, and say whether the run plans again to see
    /// what its collisions hide: at most `--look-past` times, and only for a
    /// collision that no plan before had.
    pub(super) fn look_past(
        &mut self,
        (list, collisions): (Value, Collisions),
        basis: &Basis<'_>,
        table: &Physical,
        driver: &Driver,
        judges: u64,
    ) -> Result<bool> {
        let Some(dir) = &basis.args.rounds_dir else { return Ok(false) };
        self.trace.past.add(list);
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
            let folded: std::result::Result<Follows, _> = refold(&Pins::Exactly(all), driver);
            let past = &mut self.trace.past;
            match folded {
                Ok(follows) => {
                    let name = |key: &Digest| {
                        table.label(key).map_or_else(|| key.to_string(), ToOwned::to_owned)
                    };
                    past.plans += 1;
                    past.stays.extend(more.iter().map(|key| (*key, name(key))));
                    past.ties.extend(follows.into_iter().map(|(key, (_, of))| (key, of)));
                    past.past.extend(new.into_keys());
                    again = true;
                }
                Err(why) => past.refused = Some(why),
            }
        }
        self.trace.past.write(dir)?;
        Ok(again)
    }
}

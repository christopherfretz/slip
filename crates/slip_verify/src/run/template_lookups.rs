//! What the run says of the templates whose unqualified lookups changed and
//! that it accepted (`spec/verify.md` §9.3, WP-730): how many the comparison
//! of their instantiations covers, and for each lookup that no instantiation
//! of the run uses, its line and the declarations that it lost and gained.
//! Nothing here affects a verdict.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use slip_model::Digest;
use slip_model::json::Value;
use slip_model::relaxed::{Accepted, Declarations, Uninstantiated};

use super::world::World;
use super::{TEXT_MAX, bytes, obj, path, text, uv};

/// The lines that the console has for them; the record has all.
const SHOWN: usize = if TEXT_MAX < 16 { TEXT_MAX } else { 16 };

/// The fold, by the digest of the definition in the pre-image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fold {
    definitions: BTreeMap<Digest, Definition>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Definition {
    file: Vec<u8>,
    name: String,
    /// The changed lookups that an instantiation of some reader uses.
    compared: BTreeSet<u64>,
    /// Those that none uses in some reader, as the first such reader has them.
    declared: BTreeMap<u64, (u64, Uninstantiated)>,
}

impl Definition {
    /// The lookups that no instantiation of the run uses.
    fn open(&self) -> impl Iterator<Item = &Uninstantiated> {
        self.declared.iter().filter(|(i, _)| !self.compared.contains(i)).map(|(_, (_, u))| u)
    }
}

impl Fold {
    /// Adds an accepted pair of the reader at plan position `reader`.
    pub(super) fn add(&mut self, reader: u64, a: &Accepted) {
        let mut sites = a.changed.iter().filter(|c| !c.is_string()).peekable();
        if sites.peek().is_none() {
            return;
        }
        let entry = self.definitions.entry(a.pattern).or_default();
        if entry.name.is_empty() || (&a.file, &a.name) < (&entry.file, &entry.name) {
            entry.file.clone_from(&a.file);
            entry.name.clone_from(&a.name);
        }
        entry.compared.extend(sites.filter(|c| c.rows > 0).map(|c| c.index));
        for u in &a.uninstantiated {
            let first = entry.declared.entry(u.index).or_insert_with(|| (reader, u.clone()));
            if reader < first.0 {
                *first = (reader, u.clone());
            }
        }
    }

    /// How many definitions the comparison of instantiations covers whole,
    /// and how many have a lookup that no instantiation of the run uses.
    pub fn counts(&self) -> (u64, u64) {
        let open = self.definitions.values().filter(|d| d.open().next().is_some()).count();
        ((self.definitions.len() - open) as u64, open as u64)
    }

    fn open(&self) -> Vec<(&Definition, &Uninstantiated)> {
        let mut out: Vec<_> =
            self.definitions.values().flat_map(|d| d.open().map(move |u| (d, u))).collect();
        out.sort_by_key(|(d, u)| (&d.file, u.line, &d.name, u.index));
        out
    }

    /// The console lines: none when no lookup of an accepted template changed.
    pub fn text(&self, world: &World, out: &mut String) {
        if self.definitions.is_empty() {
            return;
        }
        let (compared, open) = self.counts();
        let _ = write!(out, "template lookups: {compared} accepted by compared instantiations");
        if open > 0 {
            let _ = write!(out, ", {open} with a lookup that no instantiation uses");
            if world.holds() {
                out.push_str(" (they rest on the closed world)");
            }
        }
        out.push('\n');
        let rows = self.open();
        for (d, u) in rows.iter().take(SHOWN) {
            let at = if u.line == 0 { String::new() } else { format!(":{}", u.line) };
            let _ = write!(out, "  {}{at}: {}", path(&d.file), text(&d.name));
            for (what, found) in [("no longer finds", &u.lost), ("now finds", &u.gained)] {
                if !found.names.is_empty() {
                    let _ = write!(out, "; {what} {}", listed(found));
                }
            }
            out.push('\n');
        }
        if rows.len() > SHOWN {
            let _ = writeln!(out, "  {} more (see the report)", rows.len() - SHOWN);
        }
    }

    /// The record's member; `None` when no lookup of an accepted template
    /// changed.
    pub fn to_json(&self) -> Option<Value> {
        if self.definitions.is_empty() {
            return None;
        }
        let (compared, _) = self.counts();
        let declarations = |d: &Declarations| {
            let names = d.names.iter().map(|n| Value::Str(n.clone())).collect();
            obj(vec![("names", Value::Array(names)), ("more", uv(d.more))])
        };
        let rows = self.open().into_iter().map(|(d, u)| {
            obj(vec![
                ("entity", Value::Str(d.name.clone())),
                ("file", bytes(&d.file)),
                ("line", uv(u.line)),
                ("lost", declarations(&u.lost)),
                ("gained", declarations(&u.gained)),
            ])
        });
        Some(obj(vec![("compared", uv(compared)), ("declared_only", Value::Array(rows.collect()))]))
    }
}

fn listed(found: &Declarations) -> String {
    let names: Vec<String> = found.names.iter().map(|n| text(n)).collect();
    let more = if found.more == 0 { String::new() } else { format!(" and {} more", found.more) };
    format!("{}{more}", names.join(", "))
}

#[cfg(test)]
mod tests {
    use slip_model::digests::GroupClass;
    use slip_model::relaxed::{CHANGED_STRING, ChangedSite};

    use super::*;

    fn accepted(pattern: u8, name: &str, sites: &[(u64, u64)]) -> Accepted {
        let site = |&(index, rows)| ChangedSite { index, rows, flags: 1 };
        let found = |&(index, _): &(u64, u64)| Uninstantiated {
            index,
            line: 10 + index,
            lost: Declarations::new(vec![format!("f{index} at a.h:1")]),
            gained: Declarations::default(),
        };
        Accepted {
            class: GroupClass::Declared,
            key: Digest([pattern; 32]),
            relaxed: Digest([0; 32]),
            pattern: Digest([pattern; 32]),
            changed: sites.iter().map(site).collect(),
            strings: 0,
            file: b"/t.h".to_vec(),
            name: name.to_owned(),
            uninstantiated: sites.iter().filter(|(_, rows)| *rows == 0).map(found).collect(),
        }
    }

    /// One reader with an instantiation is enough for a lookup, in any order
    /// of the readers; another lookup of the same template stays open.
    #[test]
    fn a_lookup_that_some_reader_compares_is_not_listed() {
        let mut readers = [
            (0, accepted(1, "one", &[(0, 0), (3, 0)])),
            (1, accepted(1, "one", &[(0, 2), (3, 0)])),
            (2, accepted(2, "two", &[(0, 0)])),
            (3, accepted(2, "two", &[(0, 1)])),
        ];
        for _ in 0..2 {
            let mut fold = Fold::default();
            for (at, a) in &readers {
                fold.add(*at, a);
            }
            assert_eq!(fold.counts(), (1, 1));
            let mut out = String::new();
            fold.text(&World::default(), &mut out);
            assert_eq!(
                out,
                "template lookups: 1 accepted by compared instantiations, 1 with a \
                 lookup that no instantiation uses\n  /t.h:13: one; no longer finds f3 at a.h:1\n"
            );
            readers.reverse();
        }
    }

    /// Two readers see another line of one lookup. The row is that of the
    /// first reader in plan order, whichever is folded first.
    #[test]
    fn wp730_the_row_is_the_first_readers() {
        let mut last = accepted(1, "one", &[(0, 0)]);
        last.uninstantiated[0].line = 90;
        let mut readers = [(4, accepted(1, "one", &[(0, 0)])), (7, last)];
        for _ in 0..2 {
            let mut fold = Fold::default();
            for (at, a) in &readers {
                fold.add(*at, a);
            }
            let mut out = String::new();
            fold.text(&World::default(), &mut out);
            assert!(out.contains("  /t.h:10: one;") && !out.contains(":90:"), "{out}");
            readers.reverse();
        }
    }

    #[test]
    fn the_console_has_the_first_lines_and_a_string_is_no_lookup() {
        let mut fold = Fold::default();
        let mut string = accepted(1, "text", &[(0, 0)]);
        string.changed[0].flags = CHANGED_STRING;
        string.uninstantiated.clear();
        fold.add(0, &string);
        assert_eq!((fold.counts(), fold.to_json()), ((0, 0), None));
        for i in 0..20 {
            let mut a = accepted(i + 2, "many", &[(u64::from(i), 0)]);
            a.uninstantiated[0].gained = Declarations { names: vec!["g".to_owned(); 4], more: 3 };
            fold.add(0, &a);
        }
        let mut out = String::new();
        fold.text(&World::default(), &mut out);
        assert_eq!(out.lines().count(), 18);
        assert!(out.contains(
            "/t.h:10: many; no longer finds f0 at a.h:1; now finds g, g, g, g and 3 more\n"
        ));
        assert!(out.ends_with("  4 more (see the report)\n"), "{out}");
        let listed = fold.to_json().unwrap();
        assert_eq!(listed.get("declared_only").unwrap().as_array().unwrap().len(), 20);
    }
}

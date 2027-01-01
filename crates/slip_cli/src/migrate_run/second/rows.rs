//! The rows that differ in a reader and that the comparison of its compiled
//! code decides (WP-799): which of them hold the reader all the same, and the
//! list of the released ones.
//!
//! LIMIT: the comparison sees what the commands of the run compile. A row in
//! code that none of them compiles, or of which no record says that one does, is
//! released and listed. A later
//! instantiation, or a build with other macros, can choose otherwise there.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_model::Digest;
use slip_model::verdict::FindingKind;
use slip_verify::run::migration::{JudgedRow, RowClass, Undecided};

use super::super::{Value, json_obj, json_u64};

/// Why the rows of a reader bar its acceptance although its compiled code is
/// equal; `None`: they do not. A row without a known place always does: nothing says
/// whose code to look at. An equal outcome digest asks this only with `hold`. With
/// `hold` (`--hold-unseen-rows`) so does each row of which the reader's own
/// code may not show everything.
pub(super) fn held(rows: &Undecided, hold: bool) -> Option<String> {
    let first = |bars: &dyn Fn(&&JudgedRow) -> bool| {
        let mut found = rows.differing.iter().filter(bars);
        found.next().map(|row| (row, found.count() + 1))
    };
    if let Some((row, n)) = first(&|row| row.class == RowClass::Unknown) {
        return Some(format!(
            "{n} row(s) that differ have no known place: `{}`, {}",
            row.name, row.why
        ));
    }
    let (row, n) = first(&|row| hold && (row.class != RowClass::Compiled || row.further))?;
    Some(format!(
        "--hold-unseen-rows: {n} row(s) that differ are not wholly in code that it compiles: `{}` at {}, {}{}",
        row.name,
        place(row),
        row.class.name(),
        if row.further { ", further places may exist" } else { "" },
    ))
}

/// Why the rows of a reader bar its acceptance if the compiler emits nothing for
/// it that is written with a moved name; `None`: they do not (WP-907). Nothing
/// that is emitted speaks for a row there. So each row that differs has to be one
/// that verify decided equal but for the sets of its lookups.
pub(super) fn held_without_a_name(rows: &Undecided) -> Option<String> {
    let mut found = rows.differing.iter().filter(|row| !equal_but_for_sets(row.kind));
    let row = found.next()?;
    Some(format!(
        "the compiler emits nothing that is written with a moved name, and {} row(s) differ in more than the sets of lookups: {} `{}` at {}",
        found.count() + 1,
        row.kind_name(),
        row.name,
        place(row)
    ))
}

/// Whether verify leaves a row of this kind to the comparison only for what
/// lookups could find. It decided all else in the row, and that is equal. A new
/// kind has to be decided here.
fn equal_but_for_sets(kind: FindingKind) -> bool {
    match kind {
        // A marked declaration, and one assertion under two keys. No other row
        // of these kinds is left to the comparison (`SETS_ONLY`, `ASSERTION`).
        FindingKind::Changed | FindingKind::Removed => true,
        // `DerivedChanged` is another choice in an instantiation. One undecided
        // part makes a whole row `DerivedIndeterminate`, and a decided change
        // beside it does not show. Verify leaves no differing row of the other
        // kinds to the comparison.
        FindingKind::DerivedChanged
        | FindingKind::DerivedIndeterminate
        | FindingKind::Added
        | FindingKind::Indeterminate
        | FindingKind::DerivedOnlyPre
        | FindingKind::DerivedOnlyPost
        | FindingKind::SideEffectUnplaced => false,
    }
}

fn place(row: &JudgedRow) -> String {
    format!("{}:{}", String::from_utf8_lossy(&row.file), row.line)
}

/// Why verify could not decide a `changed` row that is left to the comparison:
/// no other `changed` row is (WP-875).
const SETS_ONLY: &str = "sets of unresolved lookups only";
/// The same of a `static_assert` whose key such sets changed, and of the class
/// that lists it (WP-877).
const ASSERTION: &str = "one assertion under two keys";
const MEMBER_ASSERTION: &str = "member assertion under two keys";

pub(super) fn json(row: &JudgedRow) -> Value {
    let why = match row.kind {
        _ if !row.why.is_empty() => &row.why,
        FindingKind::Removed => ASSERTION,
        FindingKind::Changed if row.assertion => MEMBER_ASSERTION,
        FindingKind::Changed => SETS_ONLY,
        _ => "",
    };
    json_obj(vec![
        ("key", Value::Str(row.key.to_string())),
        ("name", Value::Str(row.name.clone())),
        ("row", Value::Str(row.kind_name().to_owned())),
        ("class", Value::Str(row.class.name().to_owned())),
        ("file", Value::Str(String::from_utf8_lossy(&row.file).into_owned())),
        ("line", json_u64(row.line)),
        ("further_places_may_exist", Value::Bool(row.further)),
        ("why", if why.is_empty() { Value::Null } else { Value::Str(why.to_owned()) }),
    ])
}

/// The field of the summary for [`Unplaced`].
pub(super) const BY_DIGEST: &str = "released_by_digest";

/// Those of `rows` that differ and have no known place.
pub(super) fn unplaced(rows: &Undecided) -> Vec<JudgedRow> {
    rows.differing.iter().filter(|row| row.class == RowClass::Unknown).cloned().collect()
}

/// The name of a row, why it has no place, its kind and its key.
type RowOrder<'a> = (&'a str, &'a str, &'static str, Digest);

/// The rows without a known place in the readers of one image that the outcome digest
/// accepts (`spec/landed/migrate/WP-1104.md`). The compiled comparison releases none.
#[derive(Debug, Default)]
pub(super) struct Unplaced<'a> {
    readers: usize,
    /// Each row once, with the main files of its readers.
    rows: BTreeMap<RowOrder<'a>, (&'a JudgedRow, Vec<String>)>,
}

impl<'a> Unplaced<'a> {
    /// `readers`: each with its main file.
    pub fn of(
        accepted: impl IntoIterator<Item = (Digest, &'a [JudgedRow])>,
        main: impl Fn(Digest) -> String,
    ) -> Self {
        let mut out = Self::default();
        for (id, rows) in accepted {
            out.readers += 1;
            let main = main(id);
            for row in rows {
                let at = (row.name.as_str(), row.why.as_str(), row.kind_name(), row.key);
                out.rows.entry(at).or_insert((row, Vec::new())).1.push(main.clone());
            }
        }
        for (_, readers) in out.rows.values_mut() {
            readers.sort();
            readers.dedup();
        }
        out
    }

    pub fn json(&self) -> Value {
        let rows = self.rows.values().map(|(row, readers)| {
            let mut row = json(row);
            if let Value::Object(fields) = &mut row {
                let readers = readers.iter().cloned().map(Value::Str).collect();
                fields.push(("readers".into(), Value::Array(readers)));
            }
            row
        });
        json_obj(vec![
            ("readers", json_u64(self.readers as u64)),
            ("rows", Value::Array(rows.collect())),
        ])
    }

    pub fn lines(&self) -> Vec<String> {
        if self.rows.is_empty() {
            return Vec::new();
        }
        let head = format!(
            "released by the outcome digest: {} row(s) that differ and have no known place, in {} reader(s)",
            self.rows.len(),
            self.readers
        );
        let each = self.rows.iter().map(|((name, why, kind, _), (row, readers))| {
            format!(
                "released, {}: {why}: {kind} `{name}`, in {} reader(s), first {}",
                row.class.name(),
                readers.len(),
                readers[0]
            )
        });
        std::iter::once(head).chain(each).collect()
    }
}

/// The released rows of the accepted readers of one image.
#[derive(Debug, Default)]
pub(super) struct Released<'a> {
    /// The readers with such a row: only the comparison accepts them.
    readers: usize,
    classes: BTreeMap<RowClass, u64>,
    /// By main file, the readers of which a row may have further places, and
    /// how many of their rows.
    further: Vec<(String, u64)>,
    /// What is not wholly in code that its reader compiles, with its readers.
    unseen: BTreeMap<(RowClass, String, &'a str, &'a str), Vec<String>>,
}

impl<'a> Released<'a> {
    /// `readers`: each with its main file.
    pub fn of(
        accepted: impl IntoIterator<Item = (Digest, &'a Undecided)>,
        main: impl Fn(Digest) -> String,
    ) -> Self {
        let mut out = Self::default();
        for (id, rows) in accepted.into_iter().filter(|(_, u)| !u.differing.is_empty()) {
            out.readers += 1;
            let main = main(id);
            for row in &rows.differing {
                *out.classes.entry(row.class).or_default() += 1;
                if row.class != RowClass::Compiled {
                    let at = (row.class, place(row), row.kind_name(), row.name.as_str());
                    out.unseen.entry(at).or_default().push(main.clone());
                }
            }
            let further = rows.differing.iter().filter(|row| row.further).count() as u64;
            if further > 0 {
                out.further.push((main, further));
            }
        }
        out.further.sort();
        out
    }

    pub fn json(&self) -> Value {
        let classes = RowClass::ALL.into_iter().filter(|c| *c != RowClass::Unknown);
        let count = |class| json_u64(self.classes.get(&class).copied().unwrap_or(0));
        let further = self.further.iter().map(|(main, rows)| {
            json_obj(vec![("main", Value::Str(main.clone())), ("rows", json_u64(*rows))])
        });
        json_obj(vec![
            ("readers", json_u64(self.readers as u64)),
            ("rows", json_obj(classes.map(|class| (class.name(), count(class))).collect())),
            ("further_places_may_exist", Value::Array(further.collect())),
        ])
    }

    pub fn lines(&self) -> Vec<String> {
        if self.readers == 0 {
            return Vec::new();
        }
        let n = |class| self.classes.get(&class).copied().unwrap_or(0);
        let mut lines = vec![format!(
            "released by the code comparison alone: {} row(s) that differ, in {} reader(s); {} in code that the reader compiles, {} at a class, {} in code that another reader compiles, {} in code that no record says a reader compiles, {} in code that no reader compiles",
            self.classes.values().sum::<u64>(),
            self.readers,
            n(RowClass::Compiled),
            n(RowClass::Class),
            n(RowClass::OtherReader),
            n(RowClass::NotKnown),
            n(RowClass::NotCompiled),
        )];
        if !self.further.is_empty() {
            let mut line = "further places may exist (front end WP-6645) for rows of".to_owned();
            for (i, (main, rows)) in self.further.iter().enumerate() {
                let _ = write!(line, "{} {main} ({rows})", if i == 0 { "" } else { "," });
            }
            lines.push(line);
        }
        for ((class, at, kind, name), readers) in &self.unseen {
            lines.push(format!(
                "released, {}: {at}: {kind} `{name}`, in {} reader(s), first {}",
                class.name(),
                readers.len(),
                readers[0]
            ));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(class: RowClass, further: bool) -> JudgedRow {
        JudgedRow {
            key: Digest([1; 32]),
            kind: FindingKind::DerivedChanged,
            assertion: false,
            name: "f<int>".into(),
            class,
            file: b"/s/a.h".to_vec(),
            line: 7,
            why: if class == RowClass::Unknown { "place/none".into() } else { String::new() },
            further,
        }
    }

    fn of(differing: Vec<JudgedRow>) -> Undecided {
        Undecided { equal: 1, differing }
    }

    /// Without the option only a row without a known place holds the reader;
    /// with it, each row but one wholly in code that the reader compiles.
    #[test]
    fn the_rows_that_hold_a_reader() {
        assert_eq!(held(&of(Vec::new()), true), None);
        for class in RowClass::ALL {
            for further in [false, true] {
                let rows = of(vec![row(RowClass::Compiled, false), row(class, further)]);
                let unknown = class == RowClass::Unknown;
                assert_eq!(held(&rows, false).is_some(), unknown, "{class:?}");
                let whole = class == RowClass::Compiled && !further;
                assert_eq!(held(&rows, true).is_some(), !whole, "{class:?} {further}");
            }
        }
        let two = of(vec![row(RowClass::Unknown, true), row(RowClass::Unknown, false)]);
        let why = "2 row(s) that differ have no known place: `f<int>`, place/none";
        assert_eq!(held(&two, true).as_deref(), Some(why));
        let why = "--hold-unseen-rows: 1 row(s) that differ are not wholly in code that it compiles: `f<int>` at /s/a.h:7, compiled_here, further places may exist";
        let one = of(vec![row(RowClass::Compiled, true)]);
        assert_eq!(held(&one, true).as_deref(), Some(why));
    }

    /// A `changed` row says that only the sets differ, unless its place is not
    /// known; then it says why.
    #[test]
    fn a_changed_row_says_what_differs() {
        let of = |kind, class| {
            let value = json(&JudgedRow { kind, ..row(class, false) });
            value.get("why").and_then(Value::as_str).map(str::to_owned)
        };
        let (changed, derived) = (FindingKind::Changed, FindingKind::DerivedChanged);
        assert_eq!(of(changed, RowClass::NotCompiled).as_deref(), Some(SETS_ONLY));
        assert_eq!(of(changed, RowClass::Unknown).as_deref(), Some("place/none"));
        assert_eq!(of(derived, RowClass::NotCompiled), None);
    }

    /// An assertion under two keys is one row, and the class that lists it says
    /// that it is the assertion that differs.
    #[test]
    fn an_assertion_and_its_class_say_what_differs() {
        let of = |kind, class| {
            let value = json(&JudgedRow { kind, assertion: true, ..row(class, false) });
            ["row", "why"].map(|f| value.get(f).and_then(Value::as_str).map(str::to_owned))
        };
        let said = |row: &str, why: &str| [row, why].map(|s| Some(s.to_owned()));
        let (pair, class) = (FindingKind::Removed, FindingKind::Changed);
        assert_eq!(of(pair, RowClass::Class), said("removed+added", ASSERTION));
        assert_eq!(of(class, RowClass::Class), said("changed", MEMBER_ASSERTION));
        assert_eq!(of(pair, RowClass::Unknown), said("removed+added", "place/none"));
    }

    /// WP-1104: of the readers that the digest accepts only the rows without a known place
    /// are listed, each once with its reason and its readers.
    #[test]
    fn wp1104_the_rows_without_a_place_are_listed_with_their_readers() {
        let all = of(RowClass::ALL.into_iter().map(|class| row(class, false)).collect());
        let found = unplaced(&all);
        assert_eq!(found, [row(RowClass::Unknown, false)]);
        let other = [JudgedRow { key: Digest([2; 32]), name: "g<int>".into(), ..found[0].clone() }];
        let readers = [(2, &found[..]), (1, &found[..]), (3, &other[..])];
        let readers = readers.map(|(id, rows)| (Digest([id; 32]), rows));
        let released = Unplaced::of(readers, |id| format!("{}.cpp", id.0[0]));
        let lines = [
            "released by the outcome digest: 2 row(s) that differ and have no known place, in 3 reader(s)",
            "released, place_not_known: place/none: derived_changed `f<int>`, in 2 reader(s), first 1.cpp",
            "released, place_not_known: place/none: derived_changed `g<int>`, in 1 reader(s), first 3.cpp",
        ];
        assert_eq!(released.lines(), lines);
        let json = released.json();
        assert_eq!(json_u64(3), *json.get("readers").unwrap());
        let Some(Value::Array(rows)) = json.get("rows") else { panic!("{json:?}") };
        let text = |row: &Value, key| row.get(key).and_then(Value::as_str).map(str::to_owned);
        assert_eq!(rows.len(), 2);
        assert_eq!(text(&rows[0], "why").as_deref(), Some("place/none"));
        assert_eq!(text(&rows[0], "class").as_deref(), Some("place_not_known"));
        let mains = ["1.cpp", "2.cpp"].map(|main| Value::Str(main.into())).to_vec();
        assert_eq!(rows[0].get("readers"), Some(&Value::Array(mains)));
        assert_eq!(Unplaced::of([], |_| String::new()).lines(), [""; 0]);
    }

    /// Each released row is counted by its class, and listed once with its
    /// readers where the comparison does not see all of it.
    #[test]
    fn the_released_rows_are_counted_and_listed() {
        let equal = of(Vec::new());
        let a = of(vec![row(RowClass::Compiled, false), row(RowClass::NotCompiled, true)]);
        let b = of(vec![
            row(RowClass::NotCompiled, false),
            row(RowClass::NotKnown, false),
            row(RowClass::Class, false),
        ]);
        let readers = [(Digest([1; 32]), &a), (Digest([2; 32]), &b), (Digest([3; 32]), &equal)];
        let released = Released::of(readers, |id| format!("{}.cpp", id.0[0]));
        assert_eq!(
            released.lines(),
            [
                "released by the code comparison alone: 5 row(s) that differ, in 2 reader(s); 1 in code that the reader compiles, 1 at a class, 0 in code that another reader compiles, 1 in code that no record says a reader compiles, 2 in code that no reader compiles",
                "further places may exist (front end WP-6645) for rows of 1.cpp (1)",
                "released, compiled_by_no_reader: /s/a.h:7: derived_changed `f<int>`, in 2 reader(s), first 1.cpp",
                "released, not_known_compiled: /s/a.h:7: derived_changed `f<int>`, in 1 reader(s), first 2.cpp",
                "released, site_is_a_class: /s/a.h:7: derived_changed `f<int>`, in 1 reader(s), first 2.cpp",
            ]
        );
        assert_eq!(Released::of([(Digest([3; 32]), &equal)], |_| String::new()).lines(), [""; 0]);
    }
}

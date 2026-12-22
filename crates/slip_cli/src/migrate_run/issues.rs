//! WP-477. Project the exact post-image findings once for both migration
//! drivers. The ownership join key of a merge belongs to the dependency.
//! Only the made entry tells us which declaration moved.
use super::{Digest, FoldOutput, Value, json_obj, json_u64, local_unit_key};
use slip_model::agreement::{How, Named};
use slip_model::overlay::{ObligationAt, Overlay};
use slip_verify::ownership::{ConflictKind, UnkeyableKind};
use slip_verify::run::Report;
use slip_verify::run::migration::{MigrationReason, MigrationReport, Referent, Renamed};
use slip_verify::spelling::Outcome;
use std::collections::{BTreeMap, BTreeSet};

/// The cause and class of [`splits`].
pub(super) const SPLIT: &str = "split";

/// The cause and class of [`callees`].
pub(super) const CALLEE: &str = "callee";

#[derive(Clone, Debug)]
pub(super) enum Source {
    Made {
        file: Vec<u8>,
        key: Digest,
    },
    Spelling {
        file: usize,
        lo: u64,
        hi: u64,
        key: Digest,
    },
    Pending {
        file: usize,
        lo: u64,
        hi: u64,
    },
    /// The mover a stale row names.
    Unit(Digest),
    Missing,
}

#[derive(Clone, Debug)]
pub(super) struct Issue {
    pub cause: &'static str,
    pub source: Source,
    pub evidence: Value,
    pub entity: Option<Digest>,
}

/// The stop for the classes of the issues with no entity.
pub(super) fn unplaced(classes: &BTreeSet<&'static str>) -> Option<&'static str> {
    match (classes.contains("ownership"), classes.contains("spelling")) {
        (true, true) => Some("unattributed_ownership_and_spelling"),
        (true, false) => Some("unattributed_ownership"),
        (false, true) => Some("unattributed_spelling"),
        (false, false) => classes.contains(SPLIT).then_some("unattributed_split"),
    }
}

fn digest(key: &Digest) -> Value {
    Value::Str(key.to_string())
}
fn text(bytes: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(bytes).into_owned())
}
fn place(file: &[u8], line: u64, column: u64) -> Value {
    json_obj(vec![("file", text(file)), ("line", json_u64(line)), ("column", json_u64(column))])
}
fn made(file: &[u8], line: u64, column: u64, key: Digest) -> Source {
    if file.is_empty() || line == 0 || column == 0 {
        Source::Missing
    } else {
        Source::Made { file: file.to_vec(), key }
    }
}
impl Issue {
    pub(super) fn new(cause: &'static str, source: Source, fields: Vec<(&str, Value)>) -> Self {
        Self { cause, source, evidence: json_obj(fields), entity: None }
    }

    pub fn ownership(&self) -> bool {
        self.cause.starts_with("ownership_")
    }

    pub fn class(&self) -> &'static str {
        match self.cause {
            SPLIT => SPLIT,
            CALLEE => CALLEE,
            _ if self.ownership() => "ownership",
            _ => "spelling",
        }
    }

    pub fn json(&self, round: u64, pinned: bool) -> Value {
        let mut fields = vec![
            ("round".to_owned(), json_u64(round)),
            ("cause".to_owned(), Value::Str(self.cause.into())),
            ("entity".to_owned(), self.entity.as_ref().map_or(Value::Null, digest)),
            ("pin".to_owned(), self.entity.filter(|_| pinned).as_ref().map_or(Value::Null, digest)),
        ];
        if let Value::Object(rows) = &self.evidence {
            fields.extend(rows.iter().cloned());
        }
        Value::Object(fields)
    }

    /// A declaration which is not itself a namespace unit may name its
    /// unique recorded owner. Never take every subject of an opening.
    pub fn attribute(&mut self, fold: &FoldOutput, overlay: &Overlay, set: &super::EditSet) {
        let mover = |key: Digest, file: &[u8]| {
            let candidates = [key, local_unit_key(&key, file)];
            candidates.into_iter().find_map(|k| {
                let u = fold.member_owners.get(&k).copied().unwrap_or(k);
                fold.mover_units.binary_search(&u).ok().map(|_| u)
            })
        };
        self.entity = match &self.source {
            Source::Missing => None,
            Source::Unit(key) => Some(*key),
            Source::Made { file, key } => mover(*key, file),
            Source::Pending { file, lo, hi } => {
                let path = &overlay.files[*file].path;
                let points = [(*file, *lo), (*file, *hi - 1)];
                let mut units = super::publication::edits_at(set, overlay, &points)
                    .flatten()
                    .filter_map(|s| mover(*s, path));
                units.next().filter(|first| units.all(|unit| unit == *first))
            }
            Source::Spelling { file, lo, hi, key } => {
                let path = &overlay.files[*file].path;
                let expected = mover(*key, path);
                // A retained spelling can have no edit. For a written
                // spelling of a stationary target the edit itself may
                // instead have a single moving subject.
                let points = [(*file, *lo), (*file, *hi - 1)];
                let mut subjects = super::publication::edits_at(set, overlay, &points)
                    .flatten()
                    .filter_map(|s| mover(*s, path));
                expected.or_else(|| {
                    let first = subjects.next()?;
                    subjects.all(|u| u == first).then_some(first)
                })
            }
        }
    }
}

fn folded(o: &slip_verify::ownership::OwnershipFoldResult, out: &mut Vec<Issue>) {
    for c in &o.conflicts {
        let cause = match c.kind {
            ConflictKind::Merge => "ownership_merge",
            ConflictKind::Split => "ownership_split",
        };
        out.push(Issue::new(
            cause,
            made(&c.made_file, c.made_line, c.made_column, c.made_key),
            vec![
                ("kind", Value::Str(c.kind.name().into())),
                ("key", digest(&c.key)),
                ("made_key", digest(&c.made_key)),
                ("made", place(&c.made_file, c.made_line, c.made_column)),
                ("fixed", place(&c.fixed_file, c.fixed_line, c.fixed_column)),
                ("through", text(&c.fixed_through)),
                ("rule", json_u64(c.made_rule)),
                ("made_first", json_u64(c.made_first)),
                ("fixed_first", json_u64(c.fixed_first)),
            ],
        ));
    }
    for u in &o.unkeyable {
        let source = if u.kind == UnkeyableKind::Made {
            made(&u.file, u.line, u.column, u.key)
        } else {
            Source::Missing
        };
        out.push(Issue::new(
            "ownership_unkeyable",
            source,
            vec![
                ("kind", Value::Str("unkeyable".into())),
                ("side", Value::Str(u.kind.name().into())),
                ("key", digest(&u.key)),
                ("place", place(&u.file, u.line, u.column)),
                ("through", text(&u.through)),
                ("first", json_u64(u.first)),
                ("rule", u.rule.map_or(Value::Null, json_u64)),
            ],
        ));
    }
    if o.issue_count() > o.conflicts.len() + o.unkeyable.len() {
        out.push(Issue::new(
            "ownership_incomplete",
            Source::Missing,
            vec![(
                "omitted",
                json_u64((o.issue_count() - o.conflicts.len() - o.unkeyable.len()) as u64),
            )],
        ));
    }
}

fn ownership(report: &Report, out: &mut Vec<Issue>) {
    if let Some(o) = report.ownership() {
        folded(o, out);
    }
    for p in report.ownership_pending() {
        out.push(Issue::new(
            "ownership_pending",
            Source::Missing,
            vec![
                ("kind", Value::Str("pending".into())),
                ("observer", digest(&p.observer)),
                ("place", place(&p.pending.file, p.pending.line, p.pending.column)),
                (
                    "causes",
                    Value::Array(p.pending.causes.iter().cloned().map(Value::Str).collect()),
                ),
            ],
        ));
    }
    if out.is_empty() || report.migration_ownership_incomplete() {
        out.push(Issue::new("ownership_incomplete", Source::Missing, vec![]));
    }
}

pub(super) fn collect(
    report: &Report,
    checked: &MigrationReport,
    image: &Overlay,
    repairing_readers: bool,
) -> Vec<Issue> {
    let mut out = Vec::new();
    if report.ownership().is_some_and(|o| o.issue_count() > 0)
        || checked.observers.iter().any(|r| r.reasons.contains(&MigrationReason::Ownership))
    {
        ownership(report, &mut out);
    }
    for &i in &checked.failed_spellings {
        let Some(ob) = image.obligation(i) else {
            out.push(Issue::new("spelling", Source::Missing, vec![("index", json_u64(i as u64))]));
            continue;
        };
        let file = ob.file() as usize;
        let path = &image.files[file].path;
        let key = ob.key();
        let mut fields =
            vec![("index", json_u64(i as u64)), ("key", digest(&key)), ("file", text(path))];
        let (lo, hi) = match ob {
            ObligationAt::Spelled(s) => {
                fields.push(("lo", json_u64(s.lo)));
                (s.lo, s.hi)
            }
            ObligationAt::Head(h, m) => {
                fields.push(("ident", text(&m.ident)));
                (h.hi - 1, h.hi)
            }
        };
        fields.push(("hi", json_u64(hi)));
        match &report.spellings()[i] {
            Outcome::DenotesOther { first, found, observers, .. } => fields.extend([
                ("why", Value::Str("denotes_other".into())),
                ("first", json_u64(*first as u64)),
                ("observers", json_u64(*observers)),
                ("found", found.as_ref().map_or(Value::Null, digest)),
            ]),
            // Failed parses cannot witness absence. Rejudge after the
            // existing reader repair, before publishing any image.
            Outcome::Unseen if repairing_readers && checked.unparsed_files.contains(path) => {
                continue;
            }
            Outcome::Unseen => fields.push(("why", Value::Str("unseen".into()))),
            Outcome::Passed { .. } => unreachable!("failed obligation"),
        }
        out.push(Issue::new("spelling", Source::Spelling { file, lo, hi, key }, fields));
    }
    out
}

/// A stale row names an entity one reader left under the old name, or moved
/// although it stays (`spec/verify.md` §9.2). When the plan moves that
/// entity, the image splits it: each half can be consistent in every reader
/// that parses it, so the row may be the only evidence. Other rows are what
/// §9.2 says they are, and refute nothing here.
///
/// A shard lists its first rows only. An unlisted one may name a mover, so
/// it stops the run, unless a listed one is a repair to try first.
pub(super) fn splits(
    report: &Report,
    fold: &FoldOutput,
    tracks: &[super::UnitTrack],
) -> Vec<Issue> {
    let reads = |observer: &Digest, file: &Vec<u8>| {
        tracks.iter().find(|t| t.observer == *observer).is_none_or(|t| t.inputs.contains(file))
    };
    split_rows(
        report.stale_entities().map(|(s, main, rows, more)| (s.observer, main, rows, more)),
        fold,
        reads,
    )
}

/// The movers this image moves (none of `kept`) that `to` can mean to
/// `observer`: the one of its key, or that holds it, or one of each file
/// the reader read that has a TU-local entity of that key.
fn movers_named<'a>(
    fold: &'a FoldOutput,
    tracks: &'a [super::UnitTrack],
    observer: &'a Digest,
    to: &Referent,
    kept: &'a BTreeSet<Digest>,
) -> impl Iterator<Item = Digest> + 'a {
    // A specialisation the program declares is a unit of its own; one the
    // front end made moves with its template.
    let holder = fold.member_owners.get(&to.key).copied();
    let is_unit = |unit: &Digest| fold.mover_units.binary_search(unit).is_ok();
    let whole = [to.key, holder.unwrap_or(to.home), to.home].into_iter().find(is_unit);
    let whole = whole.filter(|unit| !kept.contains(unit));
    let key = to.home;
    let from = (key, Vec::new());
    let files = fold.local_movers.range(from..).take_while(move |(k, _)| *k == key);
    let read = move |file: &Vec<u8>| {
        tracks.iter().find(|t| t.observer == *observer).is_none_or(|t| t.inputs.contains(file))
    };
    let local = files
        .filter(move |(_, file)| whole.is_none() && !kept.contains(&key) && read(file))
        .map(|(key, file)| local_unit_key(key, file));
    whole.into_iter().chain(local)
}

fn split_rows<'a>(
    pairs: impl Iterator<Item = (Digest, &'a [u8], &'a [Named], u64)>,
    fold: &FoldOutput,
    reads: impl Fn(&Digest, &Vec<u8>) -> bool,
) -> Vec<Issue> {
    let mut found = BTreeMap::<(Digest, How), (&Named, Digest, &[u8], u64)>::new();
    let mut unlisted: Option<(Digest, &[u8], u64)> = None;
    for (observer, main, rows, more) in pairs {
        for row in rows.iter().filter(|row| row.keyed) {
            let mut units = Vec::new();
            if fold.mover_units.binary_search(&row.key).is_ok() {
                units.push(row.key);
            } else if row.how == How::Direct {
                // `Declared.kept` holds a TU-local entity's key without its
                // file. A `kept_via` row can thus be a mover beside another
                // file's stayer of the same key, and is no evidence.
                let from = (row.key, Vec::new());
                let files = fold.local_movers.range(from..).take_while(|(key, _)| *key == row.key);
                units.extend(
                    files
                        .filter(|(_, file)| reads(&observer, file))
                        .map(|(key, file)| local_unit_key(key, file)),
                );
            }
            for unit in units {
                found.entry((unit, row.how)).or_insert((row, observer, main, 0)).3 += 1;
            }
        }
        if more > 0 {
            unlisted.get_or_insert((observer, main, 0)).2 += more;
        }
    }
    if found.is_empty()
        && let Some((observer, main, more)) = unlisted
    {
        let fields = vec![
            ("why", Value::Str("unlisted".into())),
            ("omitted", json_u64(more)),
            ("observer", digest(&observer)),
            ("main", text(main)),
        ];
        return vec![Issue::new(SPLIT, Source::Missing, fields)];
    }
    let issue =
        |((unit, how), (row, observer, main, observers)): ((Digest, How), (&Named, _, _, _))| {
            let fields = vec![
                ("why", Value::Str(how.word().into())),
                ("key", digest(&row.key)),
                ("name", Value::Str(row.name.clone())),
                ("rule", json_u64(row.rule)),
                ("observer", digest(&observer)),
                ("main", text(main)),
                ("observers", json_u64(observers)),
            ];
            Issue { entity: Some(unit), ..Issue::new(SPLIT, Source::Unit(unit), fields) }
        };
    found.into_iter().map(issue).collect()
}

/// What [`callees`] reads from a report.
#[derive(Default)]
pub(super) struct Callees {
    pub issues: Vec<Issue>,
    /// Readers with a changed name that no mover accounts for.
    pub rejected: BTreeSet<Digest>,
    /// Readers whose rows were lost.
    pub missing: BTreeSet<Digest>,
}

/// A unit no edit changed names another function or variable than in the
/// pre-image (`spec/landed/migrate/WP-578.md`): the image has another
/// meaning, like one with a changed unit. A mover the pre-image named and
/// this image does not is what to keep; else one that is named instead.
/// With neither, the reader itself is refuted.
pub(super) fn callees(report: &Report, fold: &FoldOutput, tracks: &[super::UnitTrack]) -> Callees {
    let kept: BTreeSet<Digest> = report.kept().into_iter().map(|(key, ..)| key).collect();
    let mut out = Callees::default();
    let mut found = BTreeMap::<Digest, (Digest, &Renamed, &Referent, u64)>::new();
    for (observer, rows) in report.renamed() {
        let Some(rows) = rows else {
            out.missing.insert(*observer);
            continue;
        };
        for row in rows {
            let movers = |side: &'_ Vec<Referent>| {
                let mut units = Vec::new();
                for (i, to) in side.iter().enumerate() {
                    let named = movers_named(fold, tracks, observer, to, &kept);
                    units.extend(named.map(|unit| (unit, i)));
                }
                units
            };
            let mut side = &row.before;
            let mut units = movers(side);
            if units.is_empty() {
                side = &row.after;
                units = movers(side);
            }
            if units.is_empty() {
                out.rejected.insert(*observer);
            }
            for (unit, i) in units {
                found.entry(unit).or_insert((*observer, row, &side[i], 0)).3 += 1;
            }
        }
    }
    let names = |side: &[Referent]| {
        Value::Array(side.iter().map(|to| Value::Str(to.name.clone())).collect())
    };
    out.issues.extend(found.into_iter().map(|(unit, (observer, row, to, rows))| {
        let fields = vec![
            ("why", Value::Str("names_another".into())),
            ("key", digest(&to.key)),
            ("name", Value::Str(to.name.clone())),
            ("unit", Value::Str(row.unit.1.clone())),
            ("place", place(&row.file, row.line, row.column)),
            ("before", names(&row.before)),
            ("after", names(&row.after)),
            ("observer", digest(&observer)),
            ("rows", json_u64(rows)),
        ];
        Issue { entity: Some(unit), ..Issue::new(CALLEE, Source::Unit(unit), fields) }
    }));
    out
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use slip_model::ownership::{FixedAs, FixedEntry, MadeEntry, OwnershipList};
    use slip_verify::ownership::fold_lists;

    const PRE: Digest = Digest([7; 32]);
    const POST: Digest = Digest([8; 32]);

    fn join(kind: FixedAs, located: bool, post: Option<Digest>) -> Vec<Issue> {
        let made = OwnershipList {
            file: if located { b"/src/m.cpp".to_vec() } else { vec![] },
            made: vec![MadeEntry {
                key: PRE,
                post,
                rule: 3,
                line: u64::from(located),
                column: u64::from(located),
            }],
            ..Default::default()
        };
        let fixed = OwnershipList {
            file: b"/dep/d.h".to_vec(),
            fixed: vec![FixedEntry {
                key: if kind == FixedAs::T { PRE } else { POST },
                as_: kind,
                line: 1,
                column: 9,
                name: "hook".into(),
            }],
            ..Default::default()
        };
        let result = fold_lists(&[(made, 0, 1), (fixed, 1, 1)], 2, 8, &|_| vec![]);
        let mut out = Vec::new();
        folded(&result, &mut out);
        out
    }

    #[test]
    fn wp477_both_joins_refute_the_made_declaration_only_with_a_place() {
        for (kind, cause, key) in
            [(FixedAs::T, "ownership_split", PRE), (FixedAs::M, "ownership_merge", POST)]
        {
            let issues = join(kind, true, Some(POST));
            let [issue] = issues.as_slice() else { panic!("{issues:?}") };
            assert_eq!(issue.cause, cause);
            assert!(matches!(&issue.source,Source::Made{file,key:PRE} if file==b"/src/m.cpp"));
            assert_eq!(issue.evidence.get("key"), Some(&digest(&key)));
            assert_eq!(issue.evidence.get("made_key"), Some(&digest(&PRE)));
            assert_eq!(issue.evidence.get("fixed"), Some(&place(b"/dep/d.h", 1, 9)));
            let unplaced = join(kind, false, Some(POST));
            assert!(matches!(unplaced[0].source, Source::Missing));
            assert_eq!(unplaced[0].evidence.get("made"), Some(&place(b"", 0, 0)));
        }
    }

    #[test]
    fn wp477_unkeyable_fixed_side_never_supplies_a_mover() {
        let rows = join(FixedAs::Unkeyable, true, None);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|i| i.cause == "ownership_unkeyable"));
        assert!(matches!(rows[0].source, Source::Made { key: PRE, .. }));
        assert!(matches!(rows[1].source, Source::Missing));
    }

    // Only the mover and member tables are used by attribution. Start
    // with an empty real fold so the other tables cannot supply an owner.
    pub(in super::super) fn fold_with_movers(movers: &[Digest]) -> FoldOutput {
        use slip_model::migrate::MigrateRule;
        use slip_model::transform::Ownership;
        use slip_reduce::fold::{Derived, FoldOptions, NoFiles, Wraps, fold};
        use std::collections::BTreeMap;

        struct Empty;
        impl slip_reduce::Shards for Empty {
            fn len(&self) -> usize {
                0
            }
            fn observer(&self, _: usize) -> Digest {
                unreachable!()
            }
            fn open(&self, _: usize) -> Result<Option<Vec<u8>>, String> {
                unreachable!()
            }
        }
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let files = Ownership { owned: vec![b"/src".to_vec()], readonly: vec![], rebuilt: vec![] };
        let mut options = FoldOptions::new(rule, files, Wraps::Wired, Derived::Unwired);
        let mut out = fold(&Empty, &BTreeMap::new(), &NoFiles, &mut options).unwrap();
        out.mover_units = movers.to_vec();
        out.mover_units.sort_unstable();
        out
    }

    #[test]
    fn wp477_pending_span_with_two_movers_is_unattributed() {
        use super::super::publication::tests::{golden_set, image};
        let mut set = golden_set();
        let overlay = image(&set);
        let span = &overlay.files[0].spans[0];
        let (lo, hi) = (span.post_lo, span.post_hi);
        let [one, two] = [1, 2].map(|n| Digest([n; 32]));
        let fold = fold_with_movers(&[one, two]);
        let mut attribute = |subjects: &[Digest]| {
            set.edits[0].subjects = subjects.to_vec();
            let mut issue =
                Issue::new("ownership_pending", Source::Pending { file: 0, lo, hi }, vec![]);
            issue.attribute(&fold, &overlay, &set);
            issue.entity
        };
        assert_eq!(attribute(&[one]), Some(one));
        assert_eq!(attribute(&[one, two]), None, "two movers at one new pending span");
    }

    #[test]
    fn wp477_spelling_prefers_the_expected_mover_or_one_unambiguous_writer() {
        use super::super::publication::tests::{golden_set, image};
        let mut set = golden_set();
        let overlay = image(&set);
        let span = &overlay.files[0].spans[0];
        let [one, two, expected, member, stationary] = [1, 2, 3, 4, 5].map(|n| Digest([n; 32]));
        let mut fold = fold_with_movers(&[one, two, expected]);
        fold.member_owners.insert(member, expected);
        let mut attribute = |key, subjects: &[Digest], lo, hi| {
            set.edits[0].subjects = subjects.to_vec();
            let source = Source::Spelling { file: 0, lo, hi, key };
            let mut issue = Issue::new("spelling", source, vec![]);
            issue.attribute(&fold, &overlay, &set);
            issue.entity
        };
        let (lo, hi) = (span.post_lo, span.post_hi);
        assert_eq!(attribute(expected, &[one, two], lo, hi), Some(expected));
        assert_eq!(attribute(member, &[one], lo, hi), Some(expected));
        assert_eq!(attribute(stationary, &[one, two], lo, hi), None);
        assert_eq!(attribute(stationary, &[one, stationary], lo, hi), Some(one));
        assert_eq!(attribute(stationary, &[member, expected], lo, hi), Some(expected));
        assert_eq!(attribute(stationary, &[stationary], lo, hi), None);
        // Keep the old and new bytes adjacent. A half-open span may charge
        // the last byte, never its right neighbour.
        assert_eq!(attribute(stationary, &[two], hi - 1, hi + 1), Some(two));
        assert_eq!(attribute(stationary, &[two], hi, hi + 1), None);
        assert_eq!(attribute(expected, &[two], hi, hi + 1), Some(expected));
    }

    /// `spec/landed/migrate/WP-578.md`: whom a changed name accuses.
    #[test]
    fn wp578_a_changed_name_accuses_the_mover_it_lost() {
        use super::super::{UnitTrack, tests::track};
        use slip_model::{declared::Declared, migrate::MigrateRule};
        use slip_verify::run::Header;
        let [lost, found, member, stayer, stays, local, made, reader] =
            [1, 2, 3, 4, 5, 6, 7, 8].map(|n| Digest([n; 32]));
        let mut fold = fold_with_movers(&[lost, found, stays]);
        fold.member_owners.insert(member, lost);
        let file = |n: u8| vec![b'/', b'a' + n];
        let in_file = |n: u8| local_unit_key(&local, &file(n));
        for n in [0, 1] {
            fold.mover_units.push(in_file(n));
            fold.local_movers.insert((local, file(n)));
        }
        fold.mover_units.sort_unstable();
        let rule = MigrateRule::parse("acme", "legacy").unwrap().to_key_rule();
        let declared = Declared::new(vec![rule], vec![], vec![], vec![]).unwrap();
        let declared = declared.with_kept(vec![stayer, stays]).unwrap();
        let header = Header {
            plan: lost,
            round: 1,
            declared: lost,
            rules: declared.rules_id(),
            image: vec![],
            limit: 8,
            locate: 0,
            plan_observers: 1,
            run: vec![],
        };
        let tracks = [UnitTrack { observer: reader, inputs: BTreeSet::from([file(1)]), ..track() }];
        let to = |(key, home): (Digest, Digest)| Referent { key, home, name: "n".into() };
        let row = |before: &[(Digest, Digest)], after: &[(Digest, Digest)]| Renamed {
            unit: (stayer, "u".into()),
            file: b"/m.cpp".to_vec(),
            line: 3,
            column: 4,
            before: before.iter().copied().map(to).collect(),
            after: after.iter().copied().map(to).collect(),
        };
        let read = |rows: Option<Vec<Renamed>>| {
            let mut report = Report::new(header.clone(), &declared);
            report.migration_renamed(reader, rows);
            let out = callees(&report, &fold, &tracks);
            let named: Vec<_> = out.issues.iter().map(|i| i.entity.unwrap()).collect();
            for issue in &out.issues {
                assert_eq!((issue.cause, issue.class()), (CALLEE, CALLEE));
                assert!(matches!(issue.source, Source::Unit(u) if Some(u) == issue.entity));
            }
            (named, out.rejected.len(), out.missing.len())
        };
        let own = |key| (key, key);
        let one = |before: &[_], after: &[_]| read(Some(vec![row(before, after)]));
        assert_eq!(one(&[own(lost)], &[own(found)]), (vec![lost], 0, 0));
        assert_eq!(one(&[own(stayer)], &[own(found)]), (vec![found], 0, 0));
        assert_eq!(one(&[(made, lost)], &[own(found)]), (vec![lost], 0, 0), "a specialization");
        assert_eq!(one(&[(member, made)], &[]), (vec![lost], 0, 0), "a member");
        assert_eq!(one(&[own(stays)], &[own(found)]), (vec![found], 0, 0), "it stays already");
        assert_eq!(one(&[own(local)], &[]), (vec![in_file(1)], 0, 0), "of a file it read");
        assert_eq!(one(&[(made, local)], &[]), (vec![in_file(1)], 0, 0));
        // No mover to keep: the reader is refused.
        assert_eq!(one(&[own(stayer)], &[own(made)]), (vec![], 1, 0));
        assert_eq!(one(&[own(stays)], &[]), (vec![], 1, 0));
        assert_eq!(one(&[], &[]), (vec![], 1, 0), "unreadable");
        // Each row counts, and a mover is named once.
        let rows = vec![row(&[own(lost)], &[]), row(&[], &[]), row(&[own(lost), own(found)], &[])];
        assert_eq!(read(Some(rows)), (vec![lost, found], 1, 0));
        assert_eq!(read(Some(vec![])), (vec![], 0, 0));
        assert_eq!(read(None), (vec![], 0, 1), "lost rows");
    }

    #[test]
    fn wp477_missing_made_place_stops_before_any_other_pin() {
        use super::super::publication::{
            self, Decision, Verdict,
            tests::{golden_set, image},
        };
        use std::collections::{BTreeMap, BTreeSet};
        let set = golden_set();
        let overlay = image(&set);
        let fold = fold_with_movers(&[PRE]);
        let mut verdict = Verdict {
            checked: true,
            verify_round: 1,
            issues: join(FixedAs::M, true, Some(POST)),
            ..Verdict::default()
        };
        let repair = |v: &Verdict| {
            publication::repairs(
                &set,
                &overlay,
                v,
                (&BTreeSet::new(), &fold.stay_set, &publication::Trials::new()),
                &BTreeMap::new(),
                (&BTreeMap::new(), &BTreeMap::new()),
                (1, false),
            )
        };
        verdict.attribute(&fold, &overlay, &set);
        assert_eq!(repair(&verdict).pins, BTreeSet::from([PRE]));
        // The second join has a key but no location. Do not pin the
        // placed declaration and replan before stopping on that row.
        verdict.issues.extend(join(FixedAs::T, false, Some(POST)));
        verdict.attribute(&fold, &overlay, &set);
        let missing = &verdict.issues[1];
        assert_eq!(missing.entity, None);
        assert_eq!(missing.json(1, false).get("pin"), Some(&Value::Null));
        assert_eq!(unplaced(&BTreeSet::from([missing.class()])), Some("unattributed_ownership"));
        assert_eq!(
            publication::decide(&BTreeSet::new(), &BTreeSet::new(), Some(&verdict)),
            Decision::Repair
        );
        assert!(repair(&verdict).is_empty());
    }

    const LOCAL: Digest = Digest([3; 32]);

    fn row(how: How, key: Digest) -> Named {
        Named { how, rule: 0, key, keyed: true, name: "legacy::f()".into() }
    }

    /// The pins of a stale pair of `/src/m.cpp`'s reader, which reads
    /// `/src/h.h` too, or `None` for a stop.
    fn pins(rows: &[Named], more: u64) -> Option<Vec<Digest>> {
        let files = ["/src/h.h", "/src/m.cpp", "/src/other.cpp"].map(|f| f.as_bytes().to_vec());
        let movers: Vec<_> = files.iter().map(|f| local_unit_key(&LOCAL, f)).collect();
        let mut fold = fold_with_movers(&[&[PRE], movers.as_slice()].concat());
        fold.local_movers = files.into_iter().map(|f| (LOCAL, f)).collect();
        // A second reader has the same rows. They are one issue.
        let pairs = [9, 10].map(|n| (Digest([n; 32]), b"/src/m.cpp".as_slice(), rows, more));
        let issues = split_rows(pairs.into_iter(), &fold, |_, f| f != b"/src/other.cpp");
        assert!(issues.iter().all(|i| i.class() == SPLIT && !i.ownership()));
        if let [stop] = issues.as_slice()
            && stop.entity.is_none()
        {
            assert_eq!(stop.evidence.get("omitted"), Some(&json_u64(2 * more)));
            assert_eq!(unplaced(&BTreeSet::from([stop.class()])), Some("unattributed_split"));
            return None;
        }
        assert!(issues.iter().all(|i| i.evidence.get("observers") == Some(&json_u64(2))));
        Some(issues.iter().map(|i| i.entity.unwrap()).collect())
    }

    #[test]
    fn wp571_only_a_row_of_a_mover_is_a_split() {
        assert_eq!(pins(&[], 0), Some(vec![]));
        assert_eq!(pins(&[row(How::Direct, PRE)], 0), Some(vec![PRE]));
        assert_eq!(pins(&[row(How::KeptVia, PRE)], 0), Some(vec![PRE]));
        assert_eq!(pins(&[row(How::Direct, POST)], 0), Some(vec![]), "a stayer");
        let unkeyed = Named { keyed: false, ..row(How::Direct, PRE) };
        assert_eq!(pins(&[unkeyed], 0), Some(vec![]));
    }

    #[test]
    fn wp571_a_local_key_names_the_movers_of_the_files_read() {
        let mut both = [b"/src/h.h".as_slice(), b"/src/m.cpp"].map(|f| local_unit_key(&LOCAL, f));
        both.sort_unstable();
        assert_eq!(pins(&[row(How::Direct, LOCAL)], 0), Some(both.to_vec()));
        assert_eq!(pins(&[row(How::KeptVia, LOCAL)], 0), Some(vec![]));
    }

    #[test]
    fn wp571_an_unlisted_row_stops_unless_a_listed_one_is_a_repair() {
        assert_eq!(pins(&[], 1), None);
        assert_eq!(pins(&[row(How::Direct, POST)], 1), None);
        assert_eq!(pins(&[row(How::Direct, POST), row(How::Direct, PRE)], 1), Some(vec![PRE]));
    }
}

use super::*;
use slip_model::edits::TokenRange;
use slip_reduce::ladder::Proposal;

const KEY: Digest = Digest([31; 32]);

fn write(s: &str) -> Rung {
    Rung::replace(vec![Piece::Literal(s.as_bytes().to_vec())])
}

/// The planner's own pieces for `using namespace ::<name>;`, bound to the
/// semicolon ending at `end`.
fn planned(name: &str, end: u64) -> Rung {
    Rung::Write {
        pieces: vec![
            Piece::Literal(b"using namespace ::".to_vec()),
            Piece::Identifier { text: name.as_bytes().to_vec(), key: None },
            Piece::Literal(b";".to_vec()),
        ],
        token: Some(TokenRange { lo: end - 1, hi: end }),
    }
}

fn slot(end: u64) -> Site {
    Site::Insert(Insertion { path: b"/file".to_vec(), at: end, side: Side::After, rank: 2 })
}

struct Fixture {
    p: Projection,
    table: Physical,
    rule: MigrateRule,
    changes: BTreeMap<Delta, Change>,
}

impl Fixture {
    /// Directives of 23 bytes `using namespace legacy;` at these offsets,
    /// each with the rungs of a missing view and this write behind it.
    fn new(directives: &[(u64, Option<Rung>)]) -> Self {
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let mut offers = Proposals::default();
        let mut table = Physical::default();
        let mut p = Projection::default();
        for (start, inserted) in directives {
            let (lo, hi, end) = (start + 16, start + 22, start + 23);
            let at = site(b"/file", lo, hi);
            offers.add(Proposal {
                site: at,
                rungs: vec![
                    (1, write("::acme")),
                    (2, write("::acme; namespace legacy { } using namespace ::legacy")),
                ],
                subjects: vec![KEY],
                unit: vec![],
            });
            if let Some(rung) = inserted {
                offers.add(Proposal {
                    site: slot(end),
                    rungs: vec![(0, rung.clone())],
                    subjects: vec![KEY],
                    unit: vec![],
                });
            }
            let paths = p.survey.directives.entry((b"/file".to_vec(), *start)).or_default();
            paths.insert(rule.from.clone());
            let rows = table.directives.entry(b"/file".to_vec()).or_default();
            rows.entry((*start, end)).or_default().insert((lo, hi, KEY, true));
        }
        p.ladders = offers.reduce(|s, _| Base {
            rank: if matches!(s, Site::Range(_)) { 0 } else { u32::MAX },
            start: matches!(s, Site::Range(_)),
        });
        let mut nominees = Vec::new();
        for s in p.ladders.sites.keys() {
            if let Site::Range(r) = s {
                nominees.push((r.clone(), Digest([17; 32])));
            }
        }
        p.ladders.nominations.extend(nominees);
        Self { p, table, rule, changes: BTreeMap::new() }
    }

    fn step(&mut self, at: &Site, rung: &Rung) -> Option<Next> {
        let cx = Context { table: &self.table, rule: &self.rule };
        step_unit(&self.p, cx, &mut self.changes, at, rung)
    }

    /// Apply a unit the way a projection does and forget other recipes, as
    /// the next generation would after the control accepted it.
    fn accept(&mut self, unit: &Unit) {
        for d in &unit.deltas {
            let (at, rung) = match &self.changes[d] {
                Change::Step(at, rung, _) => (at, rung),
                Change::Retire(r) => (&r.slot, &Rung::Base),
                _ => unreachable!(),
            };
            assert!(self.p.ladders.retry(at, rung));
        }
        self.changes.retain(|d, _| unit.deltas.contains(d));
    }

    fn written(&self, at: &Site) -> &Rung {
        self.p.ladders.sites[at].chosen()
    }
}

#[test]
fn wp550_retarget_retires_only_the_matching_planned_second_directive() {
    let at = site(b"/file", 16, 22);
    let new = write("::acme");
    let mut f = Fixture::new(&[(0, Some(planned("acme", 23)))]);
    assert!(f.p.paired.is_empty(), "written by the planner, not by a repair");
    let next = f.step(&at, &new).unwrap();
    assert_eq!(next.unit.deltas.len(), 2);
    assert_eq!(next.retired, Some(slot(23)));
    assert!(next.names_destination);
    f.accept(&next.unit);
    assert_eq!(f.written(&at), &new);
    assert_eq!(f.written(&slot(23)), &Rung::Base);

    // All forms naming the destination, but not the original name alone.
    for (text, names) in [
        ("::acme", true),
        ("::legacy; using namespace ::acme", true),
        ("::acme; namespace legacy { } using namespace ::legacy", true),
        ("::legacy", false),
        ("::legacy; namespace legacy { } using namespace ::legacy", false),
    ] {
        let mut f = Fixture::new(&[(0, Some(planned("acme", 23)))]);
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: at.clone(),
            rungs: vec![(1, write(text))],
            subjects: vec![KEY],
            unit: vec![],
        });
        f.p.ladders.sites.extend(offers.reduce(|_, _| Base { rank: 0, start: true }).sites);
        let next = f.step(&at, &write(text)).unwrap();
        assert_eq!(next.names_destination, names, "{text}");
        assert_eq!(next.retired.is_some(), names, "{text}");
        assert_eq!(next.unit.deltas.len(), 1 + usize::from(names), "{text}");
    }
    // Without the second directive there is nothing to reset.
    let mut f = Fixture::new(&[(0, None)]);
    assert_eq!(f.step(&at, &new).unwrap().unit.deltas.len(), 1);
}

#[test]
fn wp550_a_second_directive_in_a_joined_unit_or_with_other_content_declines_the_step() {
    let at = site(b"/file", 16, 22);
    let new = write("::acme");
    let mut f = Fixture::new(&[(0, Some(planned("acme", 23)))]);
    f.p.ladders.sites.get_mut(&slot(23)).unwrap().unit = Some(KEY);
    assert!(f.step(&at, &new).is_none(), "one member of a joined edit");

    let mut f = Fixture::new(&[(0, Some(planned("acme", 23)))]);
    f.p.paired.insert(slot(23));
    assert!(f.step(&at, &new).is_none(), "a pair the control accepted as its own unit");

    let mut f = Fixture::new(&[(0, Some(planned("acme", 23)))]);
    f.p.ladders.dropped.insert(slot(23), at.clone());
    assert!(f.step(&at, &new).is_none(), "a held write");

    let literal = |s: &str, lo, hi| Rung::Write {
        pieces: vec![Piece::Literal(s.as_bytes().to_vec())],
        token: Some(TokenRange { lo, hi }),
    };
    for other in [
        planned("other", 23),
        literal("namespace acme { } using namespace ::acme;", 22, 23),
        literal("using namespace ::acme; int x;", 22, 23),
        literal("using namespace ::acme;", 21, 23),
        literal("using namespace ::acme;", 21, 22),
        write("using namespace ::acme;"),
    ] {
        let mut f = Fixture::new(&[(0, Some(other.clone()))]);
        assert!(f.step(&at, &new).is_none(), "{other:?}");
        assert!(f.changes.is_empty());
        assert_eq!(f.written(&slot(23)), &other);
        // The original name alone does not compete with the second one.
        assert!(f.step(&at, &Rung::Base).is_some());
    }
}

#[test]
fn wp550_equal_directives_elsewhere_keep_their_own_companions() {
    // The same text twice in one file, for example in two scopes.
    let new = write("::acme");
    let both = [(0, Some(planned("acme", 23))), (60, Some(planned("acme", 83)))];
    for (at, own, other) in
        [(site(b"/file", 16, 22), slot(23), slot(83)), (site(b"/file", 76, 82), slot(83), slot(23))]
    {
        let mut f = Fixture::new(&both);
        let next = f.step(&at, &new).unwrap();
        assert_eq!(next.retired.as_ref(), Some(&own));
        f.accept(&next.unit);
        assert_eq!(f.written(&own), &Rung::Base);
        assert_ne!(f.written(&other), &Rung::Base);
    }
    // A neighbour without a companion of its own never takes one.
    let mut f = Fixture::new(&[(0, None), (60, Some(planned("acme", 83)))]);
    let next = f.step(&site(b"/file", 16, 22), &new).unwrap();
    assert_eq!((next.unit.deltas.len(), next.retired), (1, None));
}

#[test]
fn wp550_unclear_directive_records_decline_the_step() {
    let at = site(b"/file", 16, 22);
    let new = write("::acme");
    let rows = |f: &mut Fixture, row| {
        let rows = f.table.directives.get_mut(b"/file".as_slice()).unwrap();
        rows.get_mut(&(0, 23)).unwrap().insert(row);
    };
    let mut f = Fixture::new(&[(0, Some(planned("acme", 23)))]);
    rows(&mut f, (16, 22, Digest([32; 32]), true));
    assert!(f.step(&at, &new).is_none(), "two owners");
    let mut f = Fixture::new(&[(0, Some(planned("acme", 23)))]);
    f.table.directives.clear();
    rows_at(&mut f.table, (0, 23), (17, 22, KEY, true));
    assert!(f.step(&at, &new).is_none(), "another nominee");
    let mut f = Fixture::new(&[(0, Some(planned("acme", 23)))]);
    let paths = f.p.survey.directives.get_mut(&(b"/file".to_vec(), 0)).unwrap();
    paths.insert(vec![b"legacy".to_vec(), b"sub".to_vec()]);
    assert!(f.step(&at, &new).is_none(), "two nominated paths");
}

fn rows_at(table: &mut Physical, extent: (u64, u64), row: (u64, u64, Digest, bool)) {
    let rows = table.directives.entry(b"/file".to_vec()).or_default();
    rows.entry(extent).or_default().insert(row);
}

#[test]
fn wp550_the_reset_belongs_to_one_write_and_ends_with_it() {
    let at = site(b"/file", 16, 22);
    let first = write("::acme");
    let guarded = write("::acme; namespace legacy { } using namespace ::legacy");
    let second = planned("acme", 23);
    // A reader can refute the first form with its reset. The guarded form
    // must still be available as a unit nobody has judged.
    let mut f = Fixture::new(&[(0, Some(second.clone()))]);
    let a = f.step(&at, &first).unwrap().unit;
    let b = f.step(&at, &guarded).unwrap().unit;
    assert_eq!((a.deltas.len(), b.deltas.len()), (2, 2));
    assert!(a.deltas.is_disjoint(&b.deltas));

    // Moving on from an accepted form keeps the reset in the new unit.
    let mut f = Fixture::new(&[(0, Some(second.clone()))]);
    let unit = f.step(&at, &first).unwrap().unit;
    f.accept(&unit);
    let unit = f.step(&at, &guarded).unwrap().unit;
    assert_eq!(unit.deltas.len(), 2);
    f.accept(&unit);
    assert_eq!(f.written(&slot(23)), &Rung::Base);

    // Back at the original name both views are needed again.
    let deltas = original(&f.p.ladders, &mut f.changes, &at);
    assert_eq!(deltas.len(), 2);
    f.accept(&Unit::new(deltas));
    assert_eq!(f.written(&at), &Rung::Base);
    assert_eq!(f.written(&slot(23)), &second);
    assert_eq!(original(&f.p.ladders, &mut f.changes, &at).len(), 1);
}

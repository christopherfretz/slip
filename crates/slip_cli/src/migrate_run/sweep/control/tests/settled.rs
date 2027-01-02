//! WP-1147: what `spec/landed/migrate/WP-1128.md` section 1, "With judgments left", says of a
//! settled place. The answers are made, since most of it changes the end of no known program.
//! Each test names the change of the code that it is there for.
use super::*;
use slip_model::migrate::WaiverStep;
use slip_reduce::fold::SplitMacroLocals;

/// What a run has beside its image.
#[derive(Clone, Copy, Debug)]
enum Run {
    Plain,
    /// Its steps file has a line `waive`.
    Waives,
    /// A call of a read-only macro has users on both sides (WP-1123).
    Split,
    /// It looks past a collision (WP-950).
    LooksPast,
}

/// Three kept names, of which those at 30 and at 50 have a late spelling.
fn late_names() -> Projection {
    let mut p = kept_names();
    for lo in [30, 50] {
        assert!(p.ladders.retry(&at(lo), &write(b"a::f")));
    }
    p
}

/// The names at 10 and at 30 are one, and every judgment of the run is made.
fn no_judgment_left(engine: &mut Engine<'_, '_>) {
    for (lo, text) in [(10, b"f"), (30, b"f"), (50, b"g")] {
        engine.late.groups.insert(at(lo), Some((text.to_vec(), ENTITY)));
    }
    engine.judges = engine.basis.args.judge_rounds;
}

/// The image with the answer `m` of its one reader, which refuses it.
fn judged(image: Prepared, m: Measured) -> Control {
    let readers = BTreeMap::from([(READER.0, protocol::Reader::default())]);
    let judgment = Rc::new(protocol::Judgment { evidence: m, readers });
    Control { id: image.id, image, judgment, accepted: BTreeSet::new() }
}

/// The places that step in `units`.
fn places_of(engine: &Engine<'_, '_>, units: &[Unit]) -> Vec<Site> {
    let deltas = units.iter().flat_map(|unit| &unit.deltas);
    let places: BTreeSet<_> = deltas.map(|delta| engine.steps[delta].0.clone()).collect();
    places.into_iter().collect()
}

/// The places that step after an image with three kept names. The one at 10 is settled for the
/// one reader and has its first text. Those at 30, of the same name, and at 50 have a late
/// spelling. The reader refuses the image at 10 and at 50, and the end does not accept the
/// reader. The late spellings have had their half of the judgments, so each name that is refused
/// takes its text back, at all of its places.
fn steps_after(run: Run) -> Vec<Site> {
    let mut p = late_names();
    if let Run::LooksPast = run {
        p.trace.past.plans = 1;
    }
    let mut m = measured(&p, &[at(10), at(50)], &[at(10), at(50)]);
    m.but_for = Some(BTreeSet::from([READER]));
    m.settled.insert(at(10), BTreeSet::from([READER]));
    assert!(m.only_settled());
    let mut fold = fold_with_movers(&[UNIT]);
    if let Run::Split = run {
        let at = (b"/src/n.cpp".to_vec(), 0);
        let [locals, staying, kept] = [3, 4, 5].map(|n| BTreeSet::from([Digest([n; 32])]));
        fold.split_macro_locals.push(SplitMacroLocals { at, locals, staying, kept });
    }
    with_basis("wp1147-settled", |basis| {
        with_unedited_of(p, &Basis { fold: &fold, ..*basis }, |engine, image| {
            no_judgment_left(engine);
            if let Run::Waives = run {
                let [id, evidence] = ["0123456789abcdef"; 2].map(str::to_owned);
                let line = WaiverStep { line: 1, differs: false, id, evidence, reason: "x".into() };
                engine.driver.waivers.push(line);
            }
            let c = judged(image, m);
            assert!(!engine.end_accepts(&c).unwrap(), "{run:?}");
            let units = engine.next_or_end(&c, &protocol::Ledger::default()).unwrap();
            assert!(!engine.ends_accepted, "{run:?}");
            places_of(engine, &units)
        })
    })
}

/// The places that step after the last of these judgments of one image. Each is the list of
/// the places that the reader refuses. In the first the one at 10 is settled, and in a later
/// one none is. The end accepts the image in none.
fn places(judgments: &[&[u64]]) -> Vec<Site> {
    let p = late_names();
    let mut answers = Vec::new();
    for refused in judgments {
        let sites: Vec<_> = refused.iter().map(|&lo| at(lo)).collect();
        answers.push(measured(&p, &sites, &sites));
    }
    answers[0].settled.insert(at(10), BTreeSet::from([READER]));
    let fold = fold_with_movers(&[UNIT]);
    with_basis("wp1148-settled", |basis| {
        with_unedited_of(p, &Basis { fold: &fold, ..*basis }, |engine, mut image| {
            no_judgment_left(engine);
            let mut last = Vec::new();
            for m in answers {
                let c = judged(image, m);
                let units = engine.next_or_end(&c, &protocol::Ledger::default()).unwrap();
                assert!(!engine.ends_accepted, "{judgments:?}");
                last = places_of(engine, &units);
                image = c.image;
            }
            last
        })
    })
}

/// A settled place is held back also where its own readers alone refuse the image, if the end
/// does not accept one of them for what it has elsewhere: `settled` is of a place, and
/// `only_settled` asks of readers.
///
/// Mutant: `!(accepts && m.only_settled())` as `!m.only_settled()` in `next_or_end`.
#[test]
fn wp1147_a_settled_place_is_held_back_where_its_reader_refuses_at_another() {
    assert_eq!(steps_after(Run::Plain), [at(50)]);
}

/// A run with a waiver line holds no place back.
///
/// Mutants: `plain &&` dropped, and `may_end = true`, in `next_or_end`.
#[test]
fn wp1147_a_run_with_a_waiver_line_holds_no_place_back() {
    assert_eq!(steps_after(Run::Waives), [at(30), at(50)]);
}

/// Nor does a plan whose image could not be published.
///
/// Mutants: `can_publish` dropped, and `may_end = true`, in `next_or_end`.
#[test]
fn wp1147_a_plan_that_cannot_be_published_holds_no_place_back() {
    for run in [Run::Split, Run::LooksPast] {
        assert_eq!(steps_after(run), [at(30), at(50)], "{run:?}");
    }
}

/// Nothing else steps and the end does not accept the image, so the settled place steps
/// (section 1, point 3). And a place that was held back after one judgment steps after a later
/// one in which it is not settled (point 2).
///
/// Mutants, in `next_or_end`: (1) the `self.withheld.clear()` at the end of the block
/// `if may_end && ..` removed, for the first assertion; (2) the one at the top of the function
/// removed, for the second.
#[test]
fn wp1148_a_place_is_held_back_only_while_others_step() {
    assert!(!places(&[&[10]]).is_empty());
    assert!(!places(&[&[10, 50], &[10]]).is_empty());
}

/// A judgment refuses a name at 50 while a late spelling of it stands at 30, so the name steps
/// at all of its places. The one at 10 is settled and keeps its text.
///
/// Mutant: `holding.extend(withheld)` removed in `Engine::holding` (`late.rs`).
#[test]
fn wp1147_a_settled_place_takes_no_late_spelling_with_its_name() {
    let mut p = kept_names();
    assert!(p.ladders.retry(&at(30), &write(b"a::f")));
    let m = measured(&p, &[at(50)], &[]);
    with_groups(p, |engine| {
        let file = |lo| (at(lo), (b"/src/n.cpp".to_vec(), ENTITY));
        engine.late.names = Some([10, 30, 50].map(file).into());
        engine.late.groups.insert(at(50), engine.late.groups[&at(10)].clone());
        let first = |places: &[u64]| -> Vec<_> {
            places.iter().map(|&lo| (at(lo), write(b"a::f"))).collect()
        };
        assert_eq!(chosen(engine, &m), [first(&[10, 50])]);
        engine.withheld.insert(at(10));
        assert_eq!(chosen(engine, &m), [first(&[50])]);
    });
}

/// The name of a using-directive in a block has an answer as any other name (WP-1076), so the
/// digest can settle it. It is not written as the new name of its pair alone then.
///
/// Mutant: the filter by `withheld` removed in `new_alone`.
#[test]
fn wp1147_a_settled_directive_in_a_block_does_not_step_to_its_new_name_alone() {
    let ledger = protocol::Ledger::default();
    let mut table = one_directive();
    let Site::Range(name) = at(16) else { unreachable!() };
    table.in_block.insert(name, true);
    // The gate settles no directive that this says yes to.
    assert!(!directive(&table, &at(16)));
    let m = measured(&pair(), &[], &[at(16)]);
    with_table(&table, pair(), |engine| {
        assert_eq!(engine.new_alone(&m, &ledger).len(), 1);
        engine.withheld.insert(at(16));
        assert!(engine.new_alone(&m, &ledger).is_empty());
    });
}

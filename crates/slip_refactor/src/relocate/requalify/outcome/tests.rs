use std::sync::{Arc, LazyLock};

use slip_digest::DeclId;
use slip_kiln::ParseOptions;
use slip_kiln::kiln::outcome::{Digest, Order, Row, RowState, UnknownReason};
use slip_kiln::tree::Tree;

use super::*;
use crate::case_scratch::Scratch;

fn digest(core: u128, position: u128) -> RowState {
    RowState::Digest(Digest { core, position, ..Digest::default() })
}

/// The front end's own outcome of a unit with one function. The made ones are
/// changed copies, so that a new field has the front end's value.
fn one_function() -> &'static UnitOutcome {
    static ONE: LazyLock<UnitOutcome> = LazyLock::new(|| {
        let scratch = Scratch::in_test_root_or_temp("wp953-made").unwrap();
        let files = [("m.cpp", &b"int f() { return 0; }\n"[..])];
        let tree = Tree::new(&scratch, "case", &files).unwrap();
        let observer = tree.observer("m.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        options.decl_extents_only = true;
        let outcome = |unit: &Unit<'_>| unit.outcome(OutcomeMap::Identity).unwrap();
        let (_, outcome) = tree.parse(&observer, &options, outcome).unwrap();
        outcome.unwrap()
    });
    &ONE
}

/// A unit of functions with the keys `1..`. Each has a state, and is live or
/// not.
fn unit(rows: &[(RowState, bool)]) -> UnitOutcome {
    let decl = |n: usize| DeclId::new(u32::try_from(n).unwrap() + 1);
    let mut out = one_function().clone();
    let of_function = |row: &&Row| row.kind == KilnKind::Function;
    let made = *out.rows.values().find(of_function).unwrap();
    let entity = out.entities.get(&made.decl).unwrap().clone();
    let row = |(n, &(state, live))| {
        let mut row = made;
        (row.decl, row.live, row.state) = (decl(n), live, state);
        (n as u128 + 1, row)
    };
    let entity = |n| {
        let mut entity = entity.clone();
        entity.name = format!("old::f{n}()");
        let place = entity.place.as_mut().unwrap();
        (place.file, place.offset) = (Arc::from("/s/a.h"), 10);
        (decl(n), entity)
    };
    out.unit = digest(0, 0);
    out.rows = rows.iter().enumerate().map(row).collect();
    out.unkeyed.clear();
    out.entities = (0..rows.len()).map(entity).collect();
    out
}

/// A unit that has no rows.
fn no_unit(why: UnknownReason) -> UnitOutcome {
    UnitOutcome { unknown: Some(why), unit: RowState::Unknown(why), ..unit(&[]) }
}

const LIVE: bool = true;

/// Each verdict of the front end is the one that the shard keeps.
#[test]
fn wp953_each_verdict_is_told_as_it_is() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let unknown = RowState::Unknown(UnknownReason::Reflection);
    let of = |rows: &[(RowState, bool)]| compared(&one, &unit(rows));

    let equal = of(&[(digest(1, 1), LIVE)]);
    assert_eq!((equal.unit, &*equal.reason, equal.live.equal), (UnitVerdict::Equal, "", 1));
    assert!(equal.rows.is_empty());

    let core = of(&[(digest(1, 2), LIVE)]);
    assert_eq!((core.unit, core.live.equal_in_core), (UnitVerdict::EqualInCore, 1));
    assert_eq!(core.rows[0].components.names(), ["position"]);

    let different = of(&[(digest(2, 1), LIVE)]);
    assert_eq!((different.unit, different.live.different), (UnitVerdict::Different, 1));
    let row = &different.rows[0];
    assert_eq!((&*row.name, &*row.file, row.offset), ("old::f0()", &b"/s/a.h"[..], 10));
    assert_eq!((row.key, row.verdict), (Some(1), RowVerdict::Different));

    let open = of(&[(unknown, LIVE)]);
    assert_eq!((open.unit, open.live.unknown), (UnitVerdict::Unknown, 1));
    let why = format!("image: {}", UnknownReason::Reflection);
    assert_eq!(open.rows[0].reason, why);
    assert_eq!(open.reasons, [(why, 1)]);
}

/// A row that only one side has is no equal, on either side.
#[test]
fn wp953_a_live_row_of_one_side_is_a_difference() {
    let [none, one] = [unit(&[]), unit(&[(digest(1, 1), LIVE)])];
    let added = compared(&none, &one);
    assert_eq!((added.unit, added.live.added), (UnitVerdict::Different, 1));
    assert_eq!(added.rows[0].name, "old::f0()");
    let removed = compared(&one, &none);
    assert_eq!((removed.unit, removed.live.removed), (UnitVerdict::Different, 1));
}

/// What the unit does not use decides nothing, and is counted.
#[test]
fn wp953_a_row_that_is_not_live_is_counted_only() {
    let of = |core| unit(&[(digest(1, 1), LIVE), (digest(core, 1), !LIVE)]);
    let said = compared(&of(1), &of(2));
    assert_eq!((said.unit, said.live.equal, said.not_live.different), (UnitVerdict::Equal, 1, 1));
    assert!(said.rows.is_empty());
}

/// A row that lives in one of the two units has a digest there alone. The front
/// end calls the units different, or unknown if a row is not known, and the row is
/// `unknown` with the front end's word for it.
#[test]
fn wp956_a_row_that_lives_on_one_side_accepts_nothing() {
    let equal = (digest(1, 1), LIVE);
    let lives = unit(&[equal, (digest(2, 1), LIVE)]);
    let does_not = unit(&[equal, (RowState::NotLive, !LIVE)]);
    for (before, after) in [(&lives, &does_not), (&does_not, &lives)] {
        let said = compared(before, after);
        assert_eq!(said.unit, UnitVerdict::Different);
        assert_eq!((said.live.equal, said.live.unknown), (1, 1));
        assert_eq!(said.reasons, [("LiveOnOneSide".to_owned(), 1)]);
        assert_eq!((said.rows[0].verdict, said.rows[0].key), (RowVerdict::Unknown, Some(2)));
    }
    let open = (RowState::Unknown(UnknownReason::Reflection), LIVE);
    let said =
        compared(&unit(&[open, (digest(2, 1), LIVE)]), &unit(&[open, (RowState::NotLive, !LIVE)]));
    assert_eq!((said.unit, said.live.unknown), (UnitVerdict::Unknown, 2));
}

/// A row that lives in neither unit was not compared: it is counted as not known,
/// beside the live ones, and decides nothing. One that is live and has no digest
/// all the same is not known.
#[test]
fn wp956_a_row_that_lives_nowhere_is_never_equal() {
    let of = |live| unit(&[(digest(1, 1), LIVE), (RowState::NotLive, live)]);
    let said = compared(&of(!LIVE), &of(!LIVE));
    assert_eq!((said.unit, said.live.equal), (UnitVerdict::Equal, 1));
    assert_eq!((said.not_live.equal, said.not_live.unknown), (0, 1));
    assert!(said.rows.is_empty() && said.reasons.is_empty());
    let said = compared(&of(LIVE), &of(LIVE));
    assert_eq!((said.unit, said.live.unknown), (UnitVerdict::Unknown, 1));
    assert_eq!(said.reasons, [("NotCompared".to_owned(), 1)]);
}

/// What the front end counts as `non_live_unequal` refuses nothing, and is what
/// the shard counts of the rows that are not live.
#[test]
fn wp956_unequal_rows_that_are_not_live_are_counted_and_refuse_nothing() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let more = unit(&[(digest(1, 1), LIVE), (RowState::NotLive, !LIVE)]);
    for (before, after, counts) in [(&one, &more, [1, 0]), (&more, &one, [0, 1])] {
        assert_eq!(compare(before, after).non_live_unequal, 1);
        let said = compared(before, after);
        assert_eq!((said.unit, &*said.reason), (UnitVerdict::Equal, ""));
        assert_eq!([said.not_live.added, said.not_live.removed], counts);
    }
}

/// The order in which the unit starts its variables is in no row. Another one is
/// at best equal in core, and one that is not known is unknown.
#[test]
fn wp956_the_order_of_the_start_is_part_of_the_verdict() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let of = |init_order| UnitOutcome { init_order, ..one.clone() };
    let said = compared(&of(digest(1, 0)), &of(digest(2, 0)));
    assert_eq!((said.unit, said.live.equal), (UnitVerdict::EqualInCore, 1));
    assert!(said.reason.contains("in another order"), "{}", said.reason);
    let why = UnknownReason::Reflection;
    let said = compared(&of(digest(1, 0)), &of(RowState::Unknown(why)));
    assert_eq!(said.unit, UnitVerdict::Unknown);
    assert_eq!(said.reason, format!("init_order: image: {why}"));
}

/// A unit without rows names its reason, whichever side it is. So does one
/// that was digested with other settings, and one whose items beside the rows
/// differ.
#[test]
fn wp953_a_unit_without_a_verdict_names_its_reason() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let errors = no_unit(UnknownReason::UnitHasErrors);
    for (before, after, side) in
        [(&errors, &one, "source"), (&one, &errors, "image"), (&errors, &errors, "source")]
    {
        let said = compared(before, after);
        assert_eq!(said.unit, UnitVerdict::Unknown);
        assert_eq!(said.reason, format!("{side}: {}", UnknownReason::UnitHasErrors));
        assert_eq!(said.live, RowCounts::default());
    }
    let other = UnitOutcome { config: 2, ..one.clone() };
    let said = compared(&one, &other);
    assert_eq!(said.unit, UnitVerdict::Unknown);
    assert!(said.reason.contains("other settings"), "{}", said.reason);
    let asm = UnitOutcome { unit: digest(9, 0), ..one.clone() };
    let said = compared(&one, &asm);
    assert_eq!((said.unit, said.live.equal), (UnitVerdict::Different, 1));
    assert!(said.reason.contains("that no row has"), "{}", said.reason);
}

/// The front end's verdict can be nearer to equal than a row that this version
/// does not know. The unit's is not.
#[test]
fn wp953_a_unit_is_no_nearer_to_equal_than_its_rows() {
    use UnitVerdict::{Different, Equal, EqualInCore, Unknown};
    let of = |verdict: Option<RowVerdict>| {
        let mut live = RowCounts::default();
        live.add(RowVerdict::Equal);
        if let Some(verdict) = verdict {
            live.add(verdict);
        }
        live
    };
    for said in [Equal, EqualInCore, Unknown, Different] {
        assert_eq!(no_nearer(said, of(None), false), said);
        for differs in [RowVerdict::Different, RowVerdict::Added, RowVerdict::Removed] {
            assert_eq!(no_nearer(said, of(Some(differs)), false), Different);
        }
    }
    for said in [Equal, EqualInCore] {
        assert_eq!(no_nearer(said, of(Some(RowVerdict::Unknown)), false), Unknown);
        assert_eq!(no_nearer(said, of(Some(RowVerdict::EqualInCore)), false), EqualInCore);
    }
    assert_eq!(no_nearer(Equal, of(None), true), Unknown);
    let none = KilnComponents::default();
    let (row, _, reason) = verdict(KilnVerdict::EqualInCore(none));
    assert_eq!(row, RowVerdict::Unknown);
    assert!(reason.starts_with("EqualInCore"), "{reason}");
}

/// The counts have all rows, and the list has the first.
#[test]
fn wp953_the_list_has_an_end() {
    let of = |core| unit(&vec![(digest(core, 0), LIVE); LISTED_MAX + 3]);
    let said = compared(&of(1), &of(2));
    assert_eq!(said.live.different, LISTED_MAX as u64 + 3);
    assert_eq!(said.rows.len(), LISTED_MAX);
}

/// A known difference is listed before what is not known, however late it is.
#[test]
fn wp953_a_known_difference_is_listed_first() {
    let unknown = RowState::Unknown(UnknownReason::Reflection);
    let of = |core| {
        let mut rows = vec![(unknown, LIVE); LISTED_MAX];
        rows.push((digest(core, 0), LIVE));
        unit(&rows)
    };
    let said = compared(&of(1), &of(2));
    assert_eq!((said.live.unknown, said.live.different), (LISTED_MAX as u64, 1));
    assert_eq!(said.rows.len(), LISTED_MAX);
    let last = LISTED_MAX as u128 + 1;
    assert_eq!((said.rows[0].verdict, said.rows[0].key), (RowVerdict::Different, Some(last)));
    assert_eq!((said.rows[1].verdict, said.rows[1].key), (RowVerdict::Unknown, Some(1)));
}

/// The class that some targets have in each unit is no demand of a program.
#[test]
fn wp953_the_class_of_the_target_is_named_apart() {
    let unknown = RowState::Unknown(UnknownReason::Reflection);
    let mut one = unit(&[(unknown, LIVE), (unknown, LIVE)]);
    one.entities.get_mut(&DeclId::new(1)).unwrap().name = VA_LIST.to_owned();
    let said = compared(&one, &one);
    let why = format!("source: {}", UnknownReason::Reflection);
    let apart = format!("{why}, `{VA_LIST}` of the target");
    assert_eq!(said.reasons, [(why, 1), (apart, 1)]);
}

/// What the front end would say of two units with the rows `rows`.
fn said(unit: KilnUnit, init_order: KilnVerdict, rows: &[KilnVerdict]) -> Comparison {
    let row = |(n, &verdict): (usize, &KilnVerdict)| RowPair {
        key: Some(n as u128 + 1),
        kind: KilnKind::Function,
        before: (verdict != KilnVerdict::Added).then(|| DeclId::new(1)),
        after: (verdict != KilnVerdict::Removed).then(|| DeclId::new(1)),
        live: true,
        verdict,
    };
    let rows = rows.iter().enumerate().map(row).collect();
    Comparison { unit, rows, non_live_unequal: 0, init_order }
}

/// The two outcomes give names and places, and what is told is the comparison's.
fn told_of(said: &Comparison) -> OutcomeDigest {
    let one = unit(&[(digest(1, 1), LIVE)]);
    told(said, &one, &one)
}

/// WP-978 §1, R2. The unit and the order of the start are both equal, or the reader
/// is not. Each of the front end's other verdicts on the order is tried, also beside
/// a unit that is called equal, which the front end does not do.
#[test]
fn wp978_equal_needs_an_equal_order_of_the_start() {
    let equal = [KilnVerdict::Equal];
    let both = told_of(&said(KilnUnit::Equal, KilnVerdict::Equal, &equal));
    assert_eq!((both.unit, &*both.reason), (UnitVerdict::Equal, ""));
    let unknown = KilnVerdict::Unknown(EditSide::Before, UnknownReason::Reflection);
    let in_core = KilnVerdict::EqualInCore(KilnComponents { position: true, ..Default::default() });
    for order in [
        KilnVerdict::Different,
        unknown,
        in_core,
        KilnVerdict::Added,
        KilnVerdict::Removed,
        KilnVerdict::LiveOnOneSide,
        KilnVerdict::NotCompared,
    ] {
        for of in [KilnUnit::Equal, KilnUnit::EqualInCore, KilnUnit::Unknown(None)] {
            let one = told_of(&said(of, order, &equal));
            assert_ne!(one.unit, UnitVerdict::Equal, "{of:?} {order:?}");
            assert!(one.reason.starts_with("init_order: "), "{of:?} {order:?}: {}", one.reason);
        }
    }
    // No verdict but `Equal` is ever told as it.
    let changed = Some((EditSide::After, UnknownReason::Reflection));
    for (of, told) in [
        (KilnUnit::EqualInCore, UnitVerdict::EqualInCore),
        (KilnUnit::Unknown(None), UnitVerdict::Unknown),
        (KilnUnit::Unknown(changed), UnitVerdict::Unknown),
        (KilnUnit::Different, UnitVerdict::Different),
    ] {
        assert_eq!(told_of(&said(of, KilnVerdict::Equal, &equal)).unit, told, "{of:?}");
    }
}

/// WP-978 §1, R3. A live row that one side has alone is a difference, whatever the
/// comparison calls the unit. It is in the counts and in the list, under its key.
#[test]
fn wp978_a_row_of_one_side_is_a_difference() {
    let alone =
        [(KilnVerdict::Added, RowVerdict::Added), (KilnVerdict::Removed, RowVerdict::Removed)];
    for (verdict, told) in alone {
        for of in
            [KilnUnit::Equal, KilnUnit::EqualInCore, KilnUnit::Unknown(None), KilnUnit::Different]
        {
            let one = told_of(&said(of, KilnVerdict::Equal, &[KilnVerdict::Equal, verdict]));
            assert_eq!(one.unit, UnitVerdict::Different, "{of:?} {verdict:?}");
            assert_eq!(one.live.unequal(), Some(1));
            let [row] = &one.rows[..] else { panic!("{:?}", one.rows) };
            assert_eq!((row.verdict, row.key), (told, Some(2)));
        }
    }
    // One of each is no pair, though both have one name.
    let two = [KilnVerdict::Removed, KilnVerdict::Added];
    let one = told_of(&said(KilnUnit::Different, KilnVerdict::Equal, &two));
    assert_eq!((one.unit, one.live.removed, one.live.added), (UnitVerdict::Different, 1, 1));
}

/// WP-978 §1, R4. The front end's words for what is not known are told as they are,
/// after the side: of the unit, of the order of the start and of a row.
#[test]
fn wp978_the_reason_of_an_unknown_has_its_side() {
    let why = UnknownReason::DuplicateKey;
    for (side, name) in [(EditSide::Before, "source"), (EditSide::After, "image")] {
        let want = format!("{name}: {why}");
        let open = KilnVerdict::Unknown(side, why);
        let unit = told_of(&said(KilnUnit::Unknown(Some((side, why))), KilnVerdict::Equal, &[]));
        assert_eq!((unit.unit, &unit.reason), (UnitVerdict::Unknown, &want));
        let start = told_of(&said(KilnUnit::Unknown(None), open, &[]));
        assert_eq!(
            (start.unit, start.reason),
            (UnitVerdict::Unknown, format!("init_order: {want}"))
        );
        let row = told_of(&said(KilnUnit::Unknown(None), KilnVerdict::Equal, &[open]));
        assert_eq!((row.unit, &row.rows[0].reason), (UnitVerdict::Unknown, &want));
        assert_eq!(row.reasons, [(want, 1)]);
    }
}

/// WP-978 §1, R1. The front end folds the order of the declarations into its verdict.
/// Another sequence is its `Unknown`, with its reason. The model of the effects is
/// read by nobody: with equal sequences the unit is equal, whatever the model says.
#[test]
fn wp978_the_order_of_the_declarations_is_the_front_ends_verdict() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let of = |sequence, effects| UnitOutcome { order: Order { sequence, effects }, ..one.clone() };
    let open = RowState::Unknown(UnknownReason::Reflection);
    for effects in [digest(3, 0), digest(4, 0), open] {
        let before = of(digest(1, 0), digest(3, 0));
        let same = compared(&before, &of(digest(1, 0), effects));
        assert_eq!((same.unit, &*same.reason), (UnitVerdict::Equal, ""), "{effects:?}");
        let other = compared(&before, &of(digest(2, 0), effects));
        assert_eq!(other.unit, UnitVerdict::Unknown, "{effects:?}");
        assert_eq!(other.reason, "image: NotCovered(order of declarations changed)");
    }
}

/// WP-978 §1, R1. A unit that the front end calls different stays that beside an order
/// of the start that is not known. The shard takes both.
#[test]
fn wp978_a_difference_beside_an_unknown_stays_one() {
    let open = KilnVerdict::Unknown(EditSide::After, UnknownReason::Reflection);
    let one = told_of(&said(KilnUnit::Different, open, &[KilnVerdict::Different]));
    assert_eq!((one.unit, one.live.different), (UnitVerdict::Different, 1));
    assert!(one.reason.starts_with("init_order: image: "), "{}", one.reason);
}

/// WP-978 §1, R1. The image instantiates another specialization: the front end calls
/// the caller different and has a row on each side alone. What either outcome says of
/// the effects of the order takes none of that away.
#[test]
fn wp978_unknown_effects_take_no_row_away() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let of = |sequence, effects| UnitOutcome { order: Order { sequence, effects }, ..one.clone() };
    let open = RowState::Unknown(UnknownReason::Reflection);
    let rows = [KilnVerdict::Different, KilnVerdict::Removed, KilnVerdict::Added];
    let said = said(KilnUnit::Different, KilnVerdict::Equal, &rows);
    for (before, after) in [(open, open), (open, digest(3, 0)), (digest(3, 0), open)] {
        for sequence in [digest(1, 0), digest(2, 0)] {
            let one = told(&said, &of(digest(1, 0), before), &of(sequence, after));
            assert_eq!((one.unit, &*one.reason), (UnitVerdict::Different, ""));
            let kept: Vec<_> = one.rows.iter().map(|row| (row.key, row.verdict)).collect();
            let want = [
                (Some(1), RowVerdict::Different),
                (Some(2), RowVerdict::Removed),
                (Some(3), RowVerdict::Added),
            ];
            assert_eq!(kept, want);
        }
    }
}

/// WP-978 §1. The image has the moved namespace without its attribute. With
/// `-fvisibility=hidden` what is in it is exported no more. The front end does not call
/// that equal, on either standard. With the attribute it does.
#[test]
fn wp978_another_visibility_is_not_equal() {
    use slip_kiln::kiln::definition_lookup::{DeclIdentityMove, NamespaceRename};

    let program = |name: &str, api: &str| {
        format!(
            "namespace {name} {api} {{\nstruct S {{ static int n; int v; }};\n\
             inline int f() {{ static int c = 3; return ++c; }}\n}}\n\
             int {name}::S::n = 3;\nint main() {{ return {name}::S::n + {name}::f() - 7; }}\n"
        )
    };
    let visible = "__attribute__((visibility(\"default\")))";
    let outcome = |standard: &str, text: &str, moves: bool| {
        let scratch = Scratch::in_test_root_or_temp("wp978-visibility").unwrap();
        let tree = Tree::new(&scratch, "case", &[("m.cpp", text.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", standard, &["-fvisibility=hidden"]);
        let mut options = ParseOptions::default();
        options.decl_extents_only = true;
        let of = |unit: &Unit<'_>| {
            if !moves {
                return unit.outcome(OutcomeMap::Identity).unwrap();
            }
            let ast = unit.ast();
            let named = |&d: &DeclId| slip_digest::display_name(ast, d) == "legacy";
            let from = ast.decls.ids().find(named).unwrap();
            let rename = NamespaceRename { from: &["legacy"], to: &["acme"] };
            let map = DeclIdentityMove::with_stays(ast, unit.sm(), rename, &[from], &[], &[]);
            unit.outcome(OutcomeMap::Move(&map.unwrap())).unwrap()
        };
        tree.parse(&observer, &options, of).unwrap().1.unwrap()
    };
    for standard in ["c++17", "gnu++23"] {
        let before = outcome(standard, &program("legacy", visible), true);
        let same = compared(&before, &outcome(standard, &program("acme", visible), false));
        assert_eq!((same.unit, &*same.reason), (UnitVerdict::Equal, ""), "{standard}");
        let hidden = compared(&before, &outcome(standard, &program("acme", ""), false));
        assert_eq!(hidden.unit, UnitVerdict::Different, "{standard}: {hidden:?}");
        let named = |name| hidden.rows.iter().any(|row| row.name.contains(name));
        assert!(named("f()") && named("::n"), "{standard}: {:?}", hidden.rows);
    }
}

/// WP-978 §1. A row that is live on one side alone explains a unit that is different, so
/// the reason does not say that no row has the difference.
#[test]
fn wp978_a_row_live_on_one_side_explains_the_difference() {
    let one =
        told_of(&said(KilnUnit::Different, KilnVerdict::Equal, &[KilnVerdict::LiveOnOneSide]));
    assert_eq!((one.unit, &*one.reason), (UnitVerdict::Different, ""));
}

/// WP-978 §1. So does an order of the start that is equal in core explain a unit that is.
#[test]
fn wp978_the_order_of_the_start_explains_equal_in_core() {
    let in_core = KilnVerdict::EqualInCore(KilnComponents { position: true, ..Default::default() });
    let one = told_of(&said(KilnUnit::EqualInCore, in_core, &[KilnVerdict::Equal]));
    assert!(one.reason.starts_with("init_order: "), "{}", one.reason);
    assert!(!one.reason.contains("items that no row has"), "{}", one.reason);
}

/// `spec/landed/migrate/WP-982.md` §1: with the table of the literals that builtin macros
/// made, a stringized place is a place. Without it, it is a spelled text, and a comparison
/// with such a side says so.
#[test]
fn wp982_the_table_tells_a_stringized_place_from_a_spelled_text() {
    let scratch = Scratch::in_test_root_or_temp("wp982-table").unwrap();
    let text = "#define STR_I(x) #x\n#define STR(x) STR_I(x)\nconst char *f() { return ";
    let of = |case: &str, line: &str, what: &str, table: bool| {
        let source = format!("{line}{text}{what}; }}\n");
        let tree = Tree::new(&scratch, case, &[("m.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        (options.decl_extents_only, options.builtin_literals) = (true, table);
        let (_, outcome) = tree.parse(&observer, &options, ReaderOutcome::plain).unwrap();
        outcome.unwrap().unwrap()
    };
    for (table, place) in [(true, "position"), (false, "spelled_text")] {
        let case = |name: &str| format!("{name}-{table}");
        let before = of(&case("a"), "", "STR(__LINE__)", table);
        let after = of(&case("b"), "\n", "STR(__LINE__)", table);
        assert_eq!(before.compare(&after).rows[0].components.names(), [place]);
        assert_eq!(before.tells_places(&after), table);
        let [before, after] =
            [("c", "STR(a)"), ("d", "STR(b)")].map(|(name, what)| of(&case(name), "", what, table));
        assert_eq!(before.compare(&after).rows[0].components.names(), ["spelled_text"]);
    }
    let [with, without] = [true, false].map(|table| of(&format!("e-{table}"), "", "\"\"", table));
    assert!(!with.tells_places(&without) && !without.tells_places(&with));
}

/// What the digest says of `before` and `after`, each the text of a unit, read as the judge
/// reads them.
fn of_texts(tag: &str, before: &str, after: &str) -> OutcomeDigest {
    let scratch = Scratch::in_test_root_or_temp(tag).unwrap();
    let [before, after] = [("before", before), ("after", after)].map(|(case, text)| {
        let tree = Tree::new(&scratch, case, &[("m.cpp", text.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        (options.decl_extents_only, options.builtin_literals) = (true, true);
        let (_, outcome) = tree.parse(&observer, &options, ReaderOutcome::plain).unwrap();
        outcome.unwrap().unwrap()
    });
    before.compare(&after)
}

/// `spec/landed/migrate/WP-984.md` §1: where an `asm` statement is is no difference. A line
/// above it, or a word before it in its line, leaves the unit equal. What it says is in the
/// core.
#[test]
fn wp1144_the_line_of_an_asm_statement_is_no_difference() {
    let text = "void f() { __asm__ __volatile__(\"nop\"); }\n";
    for (tag, after) in [
        ("line", text.replace("{ ", "{\n\n")),
        ("column", text.replace("{ ", "{     ")),
        ("above", format!("\n{text}")),
    ] {
        let said = of_texts(&format!("wp1144-{tag}"), text, &after);
        assert_eq!((said.unit, &*said.reason), (UnitVerdict::Equal, ""), "{tag}: {said:?}");
        assert_eq!((said.live.equal, said.rows.len()), (1, 0), "{tag}: {said:?}");
    }
    let said = of_texts("wp1144-template", text, &text.replace("nop", "nop;nop"));
    assert_eq!(said.unit, UnitVerdict::Different, "{said:?}");
}

/// `spec/landed/migrate/WP-984.md` §1: an operand whose value is the line of the statement
/// is another operand on another line. The program differs, so this is no gap.
#[test]
fn wp1144_an_operand_that_is_its_line_is_still_a_difference() {
    let text = "void f() { __asm__ __volatile__(\"\" : : \"i\"(__builtin_LINE())); }\n";
    let said = of_texts("wp1144-operand", text, &format!("\n{text}"));
    assert_eq!(said.unit, UnitVerdict::EqualInCore, "{said:?}");
    let [row] = &said.rows[..] else { panic!("{said:?}") };
    assert_eq!(row.components.names(), ["position"], "{said:?}");
}

/// `spec/landed/migrate/WP-963.md` §3, `spec/landed/migrate/WP-982.md` §2: each row is told of
/// a unit in which nothing differs but the texts of strings. With any other row the list
/// ends.
#[test]
fn wp963_the_rows_that_differ_by_a_text_are_all_listed() {
    for (name, spelled) in [(1, 0), (0, 1), (1, 1)] {
        texts_are_all_listed(|position, text| {
            let [name_text, spelled_text] = [name * text, spelled * text];
            let of = Digest { core: 1, position, name_text, ..Digest::default() };
            RowState::Digest(Digest { spelled_text, ..of })
        });
    }
}

fn texts_are_all_listed(state: impl Fn(u128, u128) -> RowState) {
    let of = |name, last| {
        let mut rows = vec![(state(0, name), LIVE); LISTED_MAX + 3];
        rows.extend(last);
        unit(&rows)
    };
    let said = compared(&of(1, None), &of(2, None));
    assert_eq!((said.unit, said.rows.len()), (UnitVerdict::EqualInCore, LISTED_MAX + 3));
    assert!(said.lists_all());
    // An equal row, and one that is not live, change nothing.
    let not_live = |core| Some((digest(core, 0), !LIVE));
    assert!(compared(&of(1, not_live(1)), &of(2, not_live(2))).lists_all());
    assert!(
        compared(&of(1, Some((digest(1, 1), LIVE))), &of(2, Some((digest(1, 1), LIVE))))
            .lists_all()
    );
    let unknown = RowState::Unknown(UnknownReason::Reflection);
    for (what, before, after) in [
        ("a position", state(1, 0), state(2, 0)),
        ("both", state(1, 1), state(2, 2)),
        ("another core", digest(1, 0), digest(2, 0)),
        ("not known", unknown, unknown),
    ] {
        let said = compared(&of(1, Some((before, LIVE))), &of(2, Some((after, LIVE))));
        assert_eq!(said.rows.len(), LISTED_MAX, "{what}");
        assert!(!said.lists_all(), "{what}");
    }
}

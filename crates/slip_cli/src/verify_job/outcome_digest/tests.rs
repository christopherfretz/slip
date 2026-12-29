use std::sync::Arc;

use slip_digest::DeclId;
use slip_kiln::kiln::outcome::{Digest, EntityInfo, Place, Row, UnknownReason};

use super::*;

/// Made outcomes, for the tests of every reader of them.
pub(crate) mod made {
    use super::*;

    pub(crate) fn digest(core: u128, position: u128) -> RowState {
        RowState::Digest(Digest { core, position, ..Digest::default() })
    }

    /// A unit of functions with the keys `1..`. Each has a state, and is live or
    /// not.
    pub(crate) fn unit(rows: &[(RowState, bool)]) -> UnitOutcome {
        let decl = |n: usize| DeclId::new(u32::try_from(n).unwrap() + 1);
        let row = |(n, &(state, live))| {
            (n as u128 + 1, Row { kind: KilnKind::Function, decl: decl(n), live, state })
        };
        let entity = |n| {
            let place = Some(Place { file: Arc::from("/s/a.h"), offset: 10 });
            (decl(n), EntityInfo { name: format!("old::f{n}()"), place })
        };
        UnitOutcome {
            scheme: "made",
            config: 1,
            unknown: None,
            unit: digest(0, 0),
            rows: rows.iter().enumerate().map(row).collect(),
            unkeyed: Vec::new(),
            entities: (0..rows.len()).map(entity).collect(),
        }
    }

    /// A unit that has no rows.
    pub(crate) fn no_unit(why: UnknownReason) -> UnitOutcome {
        UnitOutcome { unknown: Some(why), unit: RowState::Unknown(why), ..unit(&[]) }
    }
}

use made::{digest, no_unit, unit};

const LIVE: bool = true;

/// Each verdict of the front end is the one that the shard keeps.
#[test]
fn wp953_each_verdict_is_told_as_it_is() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let unknown = RowState::Unknown(UnknownReason::Reflection);
    let of = |rows: &[(RowState, bool)]| told(&one, &unit(rows));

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
    let why = UnknownReason::Reflection.to_string();
    assert_eq!(open.rows[0].reason, why);
    assert_eq!(open.reasons, [(why, 1)]);
}

/// A row that only one side has is no equal, on either side.
#[test]
fn wp953_a_live_row_of_one_side_is_a_difference() {
    let [none, one] = [unit(&[]), unit(&[(digest(1, 1), LIVE)])];
    let added = told(&none, &one);
    assert_eq!((added.unit, added.live.added), (UnitVerdict::Different, 1));
    assert_eq!(added.rows[0].name, "old::f0()");
    let removed = told(&one, &none);
    assert_eq!((removed.unit, removed.live.removed), (UnitVerdict::Different, 1));
}

/// What the unit does not use decides nothing, and is counted.
#[test]
fn wp953_a_row_that_is_not_live_is_counted_only() {
    let of = |core| unit(&[(digest(1, 1), LIVE), (digest(core, 1), !LIVE)]);
    let said = told(&of(1), &of(2));
    assert_eq!((said.unit, said.live.equal, said.not_live.different), (UnitVerdict::Equal, 1, 1));
    assert!(said.rows.is_empty());
}

/// A unit without rows names its reason, whichever side it is. So does one
/// that was digested with other settings, and one whose items beside the rows
/// differ.
#[test]
fn wp953_a_unit_without_a_verdict_names_its_reason() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let errors = no_unit(UnknownReason::UnitHasErrors);
    for (before, after) in [(&errors, &one), (&one, &errors), (&errors, &errors)] {
        let said = told(before, after);
        assert_eq!(said.unit, UnitVerdict::Unknown);
        assert_eq!(said.reason, UnknownReason::UnitHasErrors.to_string());
        assert_eq!(said.live, RowCounts::default());
    }
    let other = UnitOutcome { config: 2, ..one.clone() };
    let said = told(&one, &other);
    assert_eq!(said.unit, UnitVerdict::Unknown);
    assert!(said.reason.contains("other settings"), "{}", said.reason);
    let asm = UnitOutcome { unit: digest(9, 0), ..one.clone() };
    let said = told(&one, &asm);
    assert_eq!((said.unit, said.live.equal), (UnitVerdict::Different, 1));
    assert!(said.reason.contains("that no row has"), "{}", said.reason);
}

/// The counts have all rows, and the list has the first.
#[test]
fn wp953_the_list_has_an_end() {
    let of = |core| unit(&vec![(digest(core, 0), LIVE); LISTED_MAX + 3]);
    let said = told(&of(1), &of(2));
    assert_eq!(said.live.different, LISTED_MAX as u64 + 3);
    assert_eq!(said.rows.len(), LISTED_MAX);
}

/// The class that some targets have in each unit is no demand of a program.
#[test]
fn wp953_the_class_of_the_target_is_named_apart() {
    let unknown = RowState::Unknown(UnknownReason::Reflection);
    let mut one = unit(&[(unknown, LIVE), (unknown, LIVE)]);
    one.entities.get_mut(&DeclId::new(1)).unwrap().name = VA_LIST.to_owned();
    let said = told(&one, &one);
    let why = UnknownReason::Reflection.to_string();
    let apart = format!("{why}, `{VA_LIST}` of the target");
    assert_eq!(said.reasons, [(why, 1), (apart, 1)]);
}

/// A panic of the front end is no verdict, and no end of the run either.
#[test]
fn wp953_a_panic_is_a_reason() {
    let text = "a made panic".to_owned();
    let of = |ask: fn(String) -> UnitOutcome| caught(|| ask(text.clone())).unwrap_err();
    assert_eq!(of(|text| panic!("{text}")), "panicked: a made panic");
    assert_eq!(of(|_| panic!("a literal")), "panicked: a literal");
    assert_eq!(caught(|| 7), Ok(7));
    let why = of_side("source", of(|_| panic!("a literal")));
    let said = unknown(&why);
    assert_eq!((said.unit, &*said.reason), (UnitVerdict::Unknown, "panicked: a literal"));
    assert_eq!(of_side("source", "no map shard".to_owned()), "source: no map shard");
}

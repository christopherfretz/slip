//! Review probe: a refused anchor whose rejecting reader has a recorded
//! nominee row with an EMPTY member set (Kiln knows the opening, no owned
//! declaration in it) and no banked opening. The hard pin has nothing to
//! pin, so the site records `hard_pin=opening_unknown` and asks for no
//! recheck, exactly like a reader with no row at all.
use super::*;
use slip_reduce::fold::Nominee;

fn without_bank(skip: &str, disabled: bool) -> (Projection, Physical, Site) {
    let (mut p, mut table, at) = refused_anchor(true);
    p.banked_anchors.clear();
    table.anchors_disabled = disabled;
    for by_reader in table.nominees.values_mut().flat_map(|rows| rows.values_mut()) {
        for rows in by_reader.values_mut() {
            *rows = rows.iter().map(|n| Nominee { skip: skip.to_owned(), ..n.clone() }).collect();
            assert!(rows.iter().all(|n| n.members.as_ref().is_some_and(BTreeSet::is_empty)));
        }
    }
    (p, table, at)
}

fn check(skip: &str, disabled: bool, reason: &str) {
    let (mut p, table, at) = without_bank(skip, disabled);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    assert!(
        !p.after_nomination(&at, cx, 1),
        "empty recorded members and no bank must not schedule a recheck ({reason})"
    );
    let req = &p.trials.requests[&at];
    assert!(!req.recheck);
    assert!(!req.members.is_empty(), "the reader's row is recorded (empty set)");
    assert!(req.members.values().all(BTreeSet::is_empty));
    let skipped: Vec<_> = req
        .skipped
        .iter()
        .map(|row| {
            (row.get("kind").and_then(Value::as_str), row.get("reason").and_then(Value::as_str))
        })
        .collect();
    assert_eq!(
        skipped,
        vec![(Some("namespace_anchor"), Some(reason)), (Some("hard_pin"), Some("opening_unknown"))]
    );
}

#[test]
fn zz_review356_enclosing_scope_with_empty_members_hard_pins_without_recheck() {
    check("enclosing_scope", false, "enclosing_scope");
}

#[test]
fn zz_review356_disabled_anchor_with_empty_members_hard_pins_without_recheck() {
    check("", true, "disabled");
}

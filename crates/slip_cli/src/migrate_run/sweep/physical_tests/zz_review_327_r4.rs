use super::*;

/// Review probe (round 4): a declaration site that carries NO specific
/// reason must not replace a plain reference that sorts first. The hold
/// keeps the reference's position and the generic `base` reason.
#[test]
fn zz_a_reasonless_declaration_does_not_replace_a_plain_reference() {
    use slip_reduce::fold::DeclarationRoot;
    let movers = BTreeSet::from([MOVING]);
    let reference = site(b"/a.cpp", 10, 16);
    let opening = site(b"/t.h", 10, 19);
    let mut table = Physical::default();
    table.roots.insert(
        b"/t.h".to_vec(),
        vec![DeclarationRoot {
            open: 10,
            end: 60,
            sites: BTreeSet::from([(20, 26)]),
            units: movers.clone(),
        }],
    );
    let mut pass = Sweep::default();
    pass.proposals.observe(reference.clone(), &[MOVING], Reason::None);
    pass.proposals.observe(opening.clone(), &[MOVING], Reason::None);
    let p = pass.finish(&Offers::default(), &ContestTally::default());
    let held = p.base_only(&movers, &table);
    assert_eq!(held[&MOVING].reason, "base");
    assert_eq!(&held[&MOVING].site, &reference);
    assert_eq!(held[&MOVING].pin, None);
}

/// Review probe (round 4): only a RANGE at the opening token is the
/// declaration's block refusal. An insertion slot at the opening offset
/// that carries a reason must not replace a plain reference that sorts first.
#[test]
fn zz_an_insertion_at_the_opening_does_not_replace_a_plain_reference() {
    use slip_model::edits::Side;
    use slip_reduce::fold::DeclarationRoot;
    use slip_reduce::ladder::Insertion;
    let movers = BTreeSet::from([MOVING]);
    let reference = site(b"/a.cpp", 10, 16);
    let slot =
        Site::Insert(Insertion { path: b"/t.h".to_vec(), at: 10, side: Side::Before, rank: 1 });
    let mut table = Physical::default();
    table.roots.insert(
        b"/t.h".to_vec(),
        vec![DeclarationRoot {
            open: 10,
            end: 60,
            sites: BTreeSet::from([(20, 26)]),
            units: movers.clone(),
        }],
    );
    let mut pass = Sweep::default();
    pass.proposals.observe(reference.clone(), &[MOVING], Reason::None);
    pass.proposals.observe(slot, &[MOVING], Reason::StayNotHonoured);
    let p = pass.finish(&Offers::default(), &ContestTally::default());
    let held = p.base_only(&movers, &table);
    assert_eq!(held[&MOVING].reason, "base");
    assert_eq!(&held[&MOVING].site, &reference);
}

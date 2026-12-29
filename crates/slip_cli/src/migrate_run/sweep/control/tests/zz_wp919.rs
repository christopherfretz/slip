//! WP-919 review probes: the pass for units outside an opening.
use super::*;

/// WP-636 item 5 says that the step answers only a reader that has no error and
/// no row of its own with a site. The pass for units outside an opening answers
/// every rejected reader.
#[test]
fn zz_wp919_a_reader_with_rows_of_its_own_is_not_answered() {
    let own = Digest([7; 32]);
    let mut p = projection();
    let survey = blame::Survey::default().and_outside(b"/src/m.cpp", own);
    let (stays, _) = written_after(&mut p, &[ENTITY, own], survey, false);
    assert!(!stays, "a reader with rows of its own got a stay: {:?}", p.trace.stays);
}

/// WP-636 says that a stay of item 5 has the reason `written`.
#[test]
fn zz_wp919_a_stay_for_a_unit_outside_an_opening_has_the_reason_written() {
    let own = Digest([7; 32]);
    let mut p = projection();
    let survey = blame::Survey::default().and_outside(b"/src/m.cpp", own);
    assert!(written_after(&mut p, &[ENTITY, own], survey, true).0);
    assert_eq!(latest(&p).0, ["written"]);
}

/// A write that was taken back was a site alone. A plan in which the site is
/// one of a group has another write, and keeps it.
#[test]
fn zz_wp919_a_kept_site_does_not_undo_a_group_formed_after_it() {
    let advance = |p: &mut Projection| {
        for at in p.ladders.sites.keys().cloned().collect::<Vec<_>>() {
            if p.ladders.sites[&at].number() == 0 {
                assert!(p.ladders.advance(&at));
            }
        }
    };
    let mut p = projection();
    advance(&mut p);
    assert!(written_after(&mut p, &[], blame::Survey::default(), true).0);
    assert_eq!(latest(&p).1, [10]);
    let trace = std::mem::take(&mut p.trace);
    let mut pass = Sweep::default();
    for lo in [10, 30] {
        pass.proposals.add(Proposal {
            site: at(lo),
            rungs: vec![(0, write(b"acme"))],
            subjects: vec![],
            unit: vec![at(10), at(30)],
        });
    }
    p.ladders = pass.finish(&Offers::default(), &ContestTally::default()).ladders;
    advance(&mut p);
    p.resume(trace);
    assert!(p.ladders.sites.values().all(|l| l.number() == 1), "a newly formed group was undone");
}

/// The reader reads one half of an atomic group, which is for no mover. The
/// other half, in a file that it does not read, is for a mover: that stays.
#[test]
fn zz_wp919_the_mover_of_a_site_in_an_unread_file_of_the_group_stays() {
    let other = site(b"/src/o.h", 30, 36);
    let group = vec![at(10), other.clone()];
    let mut pass = Sweep::default();
    for (site, subjects) in [(at(10), vec![]), (other, vec![ENTITY])] {
        let unit = group.clone();
        pass.proposals.add(Proposal { site, rungs: vec![(0, write(b"acme"))], subjects, unit });
    }
    let mut p = projection();
    p.ladders = pass.finish(&Offers::default(), &ContestTally::default()).ladders;
    for at in p.ladders.sites.keys().cloned().collect::<Vec<_>>() {
        if p.ladders.sites[&at].number() == 0 {
            assert!(p.ladders.advance(&at));
        }
    }
    let (stays, ended) = written_after(&mut p, &[ENTITY], blame::Survey::default(), true);
    assert!(stays, "{ended:?}");
    assert_eq!(p.pins, BTreeSet::from([ENTITY]));
}

/// The pass also reads the files that a reader includes, with the reason of
/// tier 4.
#[test]
fn zz_wp919_the_outside_pass_reads_included_files_for_any_reader() {
    let read = Digest([8; 32]);
    let mut p = projection();
    let survey = blame::Survey::default().and_outside(b"/src/h.h", read);
    let (stays, ended) = written_after(&mut p, &[ENTITY, read], survey, false);
    assert!(stays, "{ended:?}");
    assert_eq!(latest(&p).0, ["inputs"]);
}

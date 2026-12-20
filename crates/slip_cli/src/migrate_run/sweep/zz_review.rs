//! Review probe for WP-468 (round 2): a refutation at another member of a
//! definition's unit is repaired at the definition (`body_repair` target).
//! Not for landing as-is.
use super::*;
use slip_reduce::ladder::{Piece, Proposal, Rung};
use slip_refactor::relocate::requalify::ContestTally;

fn at(path: &[u8], lo: u64, hi: u64) -> Site {
    Site::Range(Range { path: path.to_vec(), lo, hi })
}

#[test]
fn zz_wp468_member_refutation_repairs_at_the_definition_with_context() {
    let primary = Digest([3; 32]);
    let member = Digest([4; 32]);
    let path = b"/defs.h";
    let root = Range { path: path.to_vec(), lo: 2, hi: 8 };
    let definition = Range { path: path.to_vec(), lo: 22, hi: 28 };
    let def = Site::Range(definition.clone());
    let opening = Site::Range(root.clone());
    let qualifier = at(path, 45, 51);
    for refuted in [&opening, &qualifier] {
        let mut pass = Sweep::default();
        for target in [&opening, &qualifier] {
            pass.proposals.add(Proposal {
                site: target.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                subjects: vec![primary],
                unit: vec![],
            });
        }
        let mut table = slip_reduce::fold::Physical::default();
        table.root_names.insert(root.clone());
        let mut body = slip_reduce::fold::Body::default();
        body.subjects.extend([primary, member]);
        body.owned_entities.insert(member);
        table.bodies.sites.insert(definition.clone(), body);
        pass.readers.insert(path.to_vec(), member);
        pass.replacements.insert((def.clone(), Range { path: path.to_vec(), lo: 15, hi: 60 }));
        pass.bodies(&table, b"acme", |_| false).unwrap();
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let rule = slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap();
        let movers = BTreeSet::from([primary, member]);
        assert!(p.step(
            &BTreeMap::from([(refuted.clone(), "diagnostic")]),
            8,
            false,
            &movers,
            Some(Context { table: &table, rule: &rule })
        ));
        // The repair is chosen for the definition: kind macro_body, recorded
        // at the definition's coordinates, and the whole unit is at rung 0.
        let record = format!("{:?}", p.trials.records);
        assert!(record.contains("Str(\"macro_body\")"), "{refuted:?}: {record}");
        assert!(record.contains("(\"lo\", Int(22))"), "{refuted:?}: {record}");
        assert!(p.evidence.iter().all(|e| format!("{e:?}").contains("Str(\"macro_body\")")));
        assert_eq!(p.history[&def], [(8, 1, "diagnostic")]);
        let id = p.ladders.sites[&def].unit.unwrap();
        assert!(p.ladders.units[&id].iter().all(|m| p.ladders.sites[m].number() == 0));
    }
}

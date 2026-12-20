//! WP-482. A friend first declared by its class occupies that class's
//! opening, even when this observer sees no later declaration.
use slip_kiln::{ParseOptions, tree::Tree};
use slip_model::migrate::{FACT_KIND_MEMBERS, FACT_KIND_OWNERSHIP, MembersFact, OwnershipFact};

use super::*;
use crate::case_scratch::Scratch;

fn check(friend: &str, use_site: &str, name: &str) {
    let scratch = Scratch::in_test_root_or_temp("wp482-friend").unwrap();
    let header = format!("namespace legacy {{ struct H {{ {friend} }}; }}\n");
    let source = format!("#include \"h.h\"\n{use_site}\n");
    let tree =
        Tree::new(&scratch, "case", &[("h.h", header.as_bytes()), ("a.cpp", source.as_bytes())])
            .unwrap();
    let observer = tree.observer("a.cpp", "c++20", &[]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let own = Ownership {
        owned: vec![tree.root().as_os_str().as_encoded_bytes().to_vec()],
        readonly: vec![],
        rebuilt: vec![],
    };
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    options.odr_uses = true;
    let (_, result) = tree
        .parse(&observer, &options, |unit| {
            assert_eq!(unit.errors(), 0);
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            let full = extract_facts(unit, &rule, &own, &path).unwrap();
            let census = discover_members(unit, &rule, &own, &path).unwrap();
            let mut expected = BTreeMap::new();
            let mut target = None;
            for (blob, _) in full.blobs.values() {
                if let Some(row) = blob.row(FACT_KIND_MEMBERS) {
                    expected.insert(blob.file.clone(), MembersFact::from_bytes(row).unwrap());
                }
                if let Some(row) = blob.row(FACT_KIND_OWNERSHIP) {
                    for ent in OwnershipFact::from_bytes(row).unwrap().entities {
                        if ent.name.split('(').next() == Some(name) {
                            target = Some(ent.key);
                        }
                    }
                }
            }
            assert_eq!(census, expected);
            let target = target.expect("friend has its own entity");
            let facts = &census[tree.root().join("h.h").as_os_str().as_encoded_bytes()];
            let [opening] = facts.openings.as_slice() else { panic!("{facts:?}") };
            let member =
                opening.members.iter().find(|m| m.key == target).expect("friend is a member");
            let at = header.find(friend).unwrap() as u64;
            assert!((member.lo..member.hi).contains(&at));
        })
        .unwrap();
    result.expect("parsed");
}

#[test]
fn wp482_discover_places_inline_friend_operator() {
    check(
        "friend bool operator==(const H&,const H&) {return true;}",
        "int f(legacy::H h){return h==h;}",
        "legacy::operator==",
    );
}

#[test]
fn wp482_discover_places_friend_class() {
    check("friend class K;", "legacy::H h;", "legacy::K");
}

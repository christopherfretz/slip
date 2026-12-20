//! WP-482. Survey discovery shares `decl_only_ties` (friends, block-scope
//! declarations, and keyless specialisations / deduction guides) with full
//! extraction, and runs under the reduced `decl_extents_only` parse options.
use slip_kiln::{ParseOptions, tree::Tree};
use slip_model::migrate::{FACT_KIND_MEMBERS, FACT_KIND_OWNERSHIP, MembersFact, OwnershipFact};

use super::*;
use crate::case_scratch::Scratch;

fn check_census(header: &str, source: &str, needle: &str, entity_name: &str) {
    let scratch = Scratch::in_test_root_or_temp("wp482-discover-ties").unwrap();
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

    // Full survey options (matching `survey_plan_parse_options`).
    let mut full_options = ParseOptions::default();
    full_options.pp_record = true;
    full_options.written = true;
    full_options.odr_uses = true;
    full_options.lookups = true;
    let (_, full_result) = tree
        .parse(&observer, &full_options, |unit| {
            assert_eq!(unit.errors(), 0);
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            let full = extract_facts(unit, &rule, &own, &path).unwrap();
            let mut expected = BTreeMap::new();
            let mut target = None;
            let mut seen_names = Vec::new();
            for (blob, _) in full.blobs.values() {
                if let Some(row) = blob.row(FACT_KIND_MEMBERS) {
                    expected.insert(blob.file.clone(), MembersFact::from_bytes(row).unwrap());
                }
                if let Some(row) = blob.row(FACT_KIND_OWNERSHIP) {
                    let own = OwnershipFact::from_bytes(row).unwrap();
                    for ent in own.entities.iter().chain(own.local.iter()) {
                        seen_names.push(ent.name.clone());
                        if ent.name.split('(').next() == Some(entity_name) {
                            target = Some(ent.key);
                        }
                    }
                }
            }
            (expected, target, seen_names)
        })
        .unwrap();
    let (expected, target, seen_names) = full_result.expect("full parse");

    // Reduced survey-discover options (matching `survey_discover_parse_options`).
    let mut discover_options = ParseOptions::default();
    discover_options.pp_record = true;
    discover_options.decl_extents_only = true;
    let (_, discover_result) = tree
        .parse(&observer, &discover_options, |unit| {
            assert_eq!(unit.errors(), 0);
            assert!(!unit.ast().written_refs.is_on());
            assert!(!unit.ast().odr_uses.is_on());
            assert!(!unit.ast().lookup.journal.is_on());
            assert!(unit.ast().decl_extents.is_on());
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            discover_members(unit, &rule, &own, &path).unwrap()
        })
        .unwrap();
    let census = discover_result.expect("discover parse");

    assert_eq!(census, expected, "discovery census must match full extract under reduced options");
    let target = target.unwrap_or_else(|| {
        panic!("target entity {entity_name} not in ownership; saw {seen_names:?}")
    });
    let facts = &census[tree.root().join("h.h").as_os_str().as_encoded_bytes()];
    let [opening] = facts.openings.as_slice() else { panic!("{facts:?}") };
    let at = header.find(needle).unwrap() as u64;
    assert!(
        opening.members.iter().any(|m| m.key == target && (m.lo..m.hi).contains(&at)),
        "expected {entity_name} at span containing {at} in {:?}",
        opening.members
    );
}

fn check_friend(friend: &str, use_site: &str, name: &str) {
    let header = format!("namespace legacy {{ struct H {{ {friend} }}; }}\n");
    let source = format!("#include \"h.h\"\n{use_site}\n");
    check_census(&header, &source, friend, name);
}

#[test]
fn wp482_discover_places_inline_friend_operator() {
    check_friend(
        "friend bool operator==(const H&,const H&) {return true;}",
        "int f(legacy::H h){return h==h;}",
        "legacy::operator==",
    );
}

#[test]
fn wp482_discover_places_friend_class() {
    check_friend("friend class K;", "legacy::H h;", "legacy::K");
}

#[test]
fn wp482_discover_places_block_scope_entity() {
    let decl = "extern int bx;";
    let header = format!("namespace legacy {{ int f() {{ {decl} return bx; }} }}\n");
    let source = "#include \"h.h\"\nint caller() { return legacy::f(); }\n";
    check_census(&header, source, decl, "bx");
}

#[test]
fn wp482_discover_places_keyless_partial_specialisation() {
    let spec = "template <class T> requires ([] { return true; }()) struct C<T *> { int m() { return 3; } };";
    let header = format!(
        "namespace legacy {{\ntemplate <class T> struct C {{ int m() {{ return 1; }} }};\n{spec}\n}}\n"
    );
    let source = "#include \"h.h\"\nint use() { return legacy::C<int *>{}.m(); }\n";
    check_census(&header, source, spec, "legacy::C");
}

#[test]
fn wp482_discover_places_keyless_deduction_guide() {
    let guide = "template <class T> requires ([] { return true; }()) Box(T) -> Box<T>;";
    let header =
        format!("namespace legacy {{\ntemplate <class T> struct Box {{ T v; }};\n{guide}\n}}\n");
    let source = "#include \"h.h\"\nauto use() { return legacy::Box(1); }\n";
    check_census(&header, source, guide, "legacy::Box");
}

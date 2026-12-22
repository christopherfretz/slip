//! Review probe (WP-557): a keyless class template found through a written
//! using-directive (a Kiln WP-4536 route, present before WP-5497) by an
//! unqualified type use. Pins that WJ2 ties the user to the keyless unit and
//! that kind-7 holds skip the row.
use super::*;
use slip_model::migrate::{FACT_KIND_LOOKUP_HOLDS, MigrateRule};
use slip_model::transform::Ownership;
use std::collections::BTreeSet;

fn probe(name: &str, src: &str) -> (usize, usize, usize) {
    let exe = std::env::current_exe().unwrap();
    let tree = Tree::new(exe.parent().unwrap(), name, &[("main.cpp", src.as_bytes())]).unwrap();
    let obs = tree.observer("main.cpp", "c++20", &[]);
    let mut o = ParseOptions::default();
    o.written = true;
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let (_, res) = tree
        .parse(&obs, &o, |unit| {
            assert_eq!(unit.errors(), 0);
            let ast = unit.ast();
            let refs = &ast.written_refs;
            let mut routed = 0usize;
            for (id, e) in refs.iter() {
                if e.qualifier == RefQualifier::NONE
                    && e.role == RefRole::Template
                    && refs.route_set_id(id).is_some()
                {
                    routed += 1;
                }
            }
            let sp = |f: slip_kiln::kiln::source::FileId| unit.real_path(f).unwrap_or_default().to_vec();
            let inp = slip_digest::Input { ast, sm: unit.sm(), subject_path: &sp, inclusions: None };
            let mut keys = Keys::new(&inp);
            let mut ns_cache = NsCache::new(&rule);
            let owned: Vec<Vec<u8>> = vec![tree.root().as_os_str().as_encoded_bytes().to_vec()];
            let ownership = Ownership { owned, readonly: vec![], rebuilt: vec![] };
            let mut file_cache = FileCache::new(&ownership, &sp);
            let mut hold_ties = FriendTies::default();
            let facts = super::super::super::holds::collect(
                unit, &rule, &mut keys, &mut ns_cache, &mut file_cache, &mut hold_ties,
            )
            .unwrap();
            let holds = facts.into_rows().filter(|(_, r)| r.kind == FACT_KIND_LOOKUP_HOLDS).count();
            let mut wj2 = FriendTies::default();
            use_ties(unit, &mut keys, &mut ns_cache, &mut file_cache, &mut wj2).unwrap();
            let tied: usize = wj2.by_keyless_unit.values().map(BTreeSet::len).sum();
            eprintln!("{name}: routed_template_rows={routed} holds={holds} wj2_tied={tied} {:?}", wj2.by_keyless_unit);
            (routed, holds, tied)
        })
        .unwrap();
    res.unwrap()
}

#[test]
fn zz_wp557_udir_found_keyless_type_keeps_wj2_tie() {
    let src = r"
namespace legacy {
namespace in {
template <class T> requires ([] { return true; }()) struct C { int v = 0; };
}
using namespace in;
struct TypeUser { C<int> c; };
}
";
    let (routed, holds, tied) = probe("zz557-udir", src);
    assert!(routed > 0, "the using-directive-found row must carry a route set");
    assert_eq!(holds, 0);
    assert_eq!(tied, 1, "TypeUser must be WJ2-tied to keyless C");
}

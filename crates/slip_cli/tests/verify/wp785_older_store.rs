//! WP-785: a store that an older binary wrote has no unit for what a
//! block-scope using-directive or alias names (`spec/digest.md` §3.4 and §11).
use std::collections::BTreeSet;

use super::*;
use slip_model::digests::{Digests, SCHEME, group_digest, tu_digest};
use slip_model::keys::Key;

const PROGRAM: &str = "namespace x { inline int f() { return 7; } }\n\
                       int g() { using namespace x; namespace A = x; return f() + A::f(); }\n";

/// `digests` without the units of the two declarations of `g()`, as an older
/// scheme has them.
fn without_nominees(mut digests: Digests) -> Digests {
    let mut left_out = 0;
    for group in &mut digests.groups {
        let units = group.units.as_mut().unwrap();
        let of = |k: u64| units.iter().map(move |u| Key::nominee_of(u.key, k).id());
        let nominees: BTreeSet<Digest> = of(0).chain(of(1)).collect();
        let all = units.len();
        units.retain(|u| !nominees.contains(&u.key));
        if units.len() < all {
            left_out += all - units.len();
            group.count = units.len() as u64;
            group.digest = group_digest(units);
        }
    }
    assert_eq!(left_out, 2);
    digests.tu = tu_digest(&digests.groups);
    digests
}

/// The verdict on the unchanged program at `standard`, over the map shard of
/// this binary (`None`), or over one without those units under `scheme`.
fn over(standard: &str, scheme: Option<u64>) -> Out {
    let f = Fixture::new(&format!("wp785-older-{}-{}", &standard[3..], scheme.unwrap_or(0)));
    f.both("a.cpp", PROGRAM);
    f.db(&["a.cpp"]);
    let db = std::fs::read_to_string(f.path("cdb.json")).unwrap();
    assert!(db.contains("-std=c++17"), "{db}");
    f.write("cdb.json", &db.replace("-std=c++17", &format!("-std={standard}")));
    let plan = f.parse();
    if let Some(scheme) = scheme {
        let (observer, _) = f.observers(&plan)[0].clone();
        let digests = f.shard(&plan, "map", 0, &observer).0.digests.unwrap();
        wp611_older_store::put(&f, &plan, without_nominees(digests), scheme);
    }
    // Another text, so that the image after is digested.
    f.write("post/a.cpp", &format!("{PROGRAM}// after\n"));
    let mut s = Vec::new();
    let args = image(&f, &mut s);
    f.verify(&plan, &args)
}

#[test]
fn wp785_an_older_store_is_refused() {
    for standard in ["c++17", "c++20", "c++23"] {
        let own = over(standard, None);
        assert_eq!(own.last_line(), "verdict verified", "{standard}: {own:?}");
        let older = over(standard, Some(8));
        assert_ne!(older.code(), Some(0), "{standard}: {older:?}");
        assert_eq!(older.last_line(), "verdict incomplete", "{standard}: {older:?}");
        assert!(older.stderr.contains("unknown digest scheme"), "{standard}: {older:?}");
        // Why the number is needed: read as one of this scheme, the older
        // store makes an unchanged program a changed one.
        let mixed = over(standard, Some(SCHEME));
        assert_eq!(mixed.last_line(), "verdict not verified", "{standard}: {mixed:?}");
    }
}

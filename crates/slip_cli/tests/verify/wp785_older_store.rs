//! WP-785: a store that an older binary wrote has no unit for what a
//! block-scope using-directive or alias names (`spec/digest.md` §3.4 and §11).
use super::*;
use slip_model::digests::{Digests, GroupClass, SCHEME, group_digest, tu_digest};

const PROGRAM: &str = "namespace x { inline int f() { return 7; } }\n\
                       int g() { using namespace x; namespace A = x; return f() + A::f(); }\n";

/// `digests` as an older scheme has them: without the units of the two
/// declarations of `g()`, the group of the file has another sum. A map shard
/// has the sums alone.
fn without_nominees(mut digests: Digests) -> Digests {
    let group = digests.groups.iter_mut().find(|g| g.class == GroupClass::Declared).unwrap();
    assert_eq!(group.count, 4, "f(), g() and what its declarations name: {group:?}");
    group.count = 2;
    group.digest = group_digest(&[]);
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
        // The scheme before, and the last that a landed binary wrote.
        for scheme in [SCHEME - 1, 8] {
            let older = over(standard, Some(scheme));
            assert_ne!(older.code(), Some(0), "{standard}: {older:?}");
            assert_eq!(older.last_line(), "verdict incomplete", "{standard}: {older:?}");
            assert!(older.stderr.contains("unknown digest scheme"), "{standard}: {older:?}");
        }
        // Under this scheme's number the older sums are compared, and the
        // refusal does not say that the store is older.
        let mixed = over(standard, Some(SCHEME));
        assert_eq!(mixed.last_line(), "verdict incomplete", "{standard}: {mixed:?}");
        let why = "its digests are not those of the map shard";
        assert!(mixed.stderr.contains(why), "{standard}: {mixed:?}");
    }
}

//! A store that an older binary wrote is refused (`spec/digest.md` §11). It
//! does not say that a body of its image is in no unit (WP-611), and it has no
//! digest for a reflection (WP-772). One of before WP-1144 has an outcome digest
//! that says where an `asm` statement is, and one of before WP-1151 can have an older
//! value of an initializer that reads through a constant array of pointers. One of before
//! WP-1153 is of a front end that evaluated some initializers earlier.
use super::*;
use slip_model::digests::{Digests, SCHEME};

/// `c` is one function; `g()` gives 7, by the default argument of `y`, which
/// is in no unit.
const UNHELD: &str = "namespace x { extern \"C\" int c(int = 5); }\n\
                      namespace y { extern \"C\" int c(int = 7); }\n\
                      extern \"C\" int c(int v) { return v; }\n\
                      int g() { using y::c; return c(); }\n";
/// `g()` gives 5, and every body is in a unit.
const HELD: &str = "namespace x { extern \"C\" int c(int = 5); }\n\
                    namespace y { extern \"C\" int c(int); }\n\
                    extern \"C\" int c(int v) { return v; }\n\
                    int g() { using x::c; return c(); }\n";

/// The digests of `text` as the image before, without the mark of a body in
/// no unit: those of `HELD`. An older binary gives both images these.
fn unmarked(f: &Fixture) -> Digests {
    f.write("s/a.cpp", HELD);
    let plan = f.parse();
    let (observer, _) = f.observers(&plan)[0].clone();
    f.shard(&plan, "map", 0, &observer).0.digests.unwrap()
}

/// The first bytes of `digests` under `scheme`, a number below 128.
fn number(scheme: u64, digests: &Digests) -> Vec<u8> {
    [&[u8::try_from(scheme).unwrap()][..], &digests.tu.0].concat()
}

/// Rewrites the map shard of `f`'s one observer with `digests` under `scheme`.
fn rewritten(f: &Fixture, plan: &str, scheme: u64, digests: Digests) {
    let (observer, _) = f.observers(plan)[0].clone();
    let (mut shard, _) = f.shard(plan, "map", 0, &observer);
    // The format writes no other scheme: the number is the byte in front of
    // the `tu` digest.
    let (old, new) = (number(SCHEME, &digests), number(scheme, &digests));
    shard.digests = Some(digests);
    let mut bytes = shard.to_bytes();
    let at: Vec<usize> = (0..bytes.len()).filter(|&at| bytes[at..].starts_with(&old)).collect();
    assert_eq!(at.len(), 1);
    bytes[at[0]..][..new.len()].copy_from_slice(&new);
    // The last 32 bytes are the digest of the ones before.
    let end = bytes.len() - 32;
    let trailer = slip_model::hash::content_digest(&bytes[..end]);
    bytes[end..].copy_from_slice(&trailer.0);
    std::fs::write(f.shard_path(plan, "map", 0, &observer), bytes).unwrap();
}

/// The two images of `before` and `after`, over the map shard that this binary
/// wrote (`None`), or with the digests of an older one under `scheme`.
fn over(name: &str, (before, after): (&str, &str), scheme: Option<u64>) -> Out {
    let f = Fixture::new(&format!("wp611-older-{name}-{}", scheme.unwrap_or(0)));
    f.both("a.cpp", HELD);
    f.db(&["a.cpp"]);
    let older = unmarked(&f);
    f.write("s/a.cpp", before);
    f.write("post/a.cpp", after);
    let plan = f.parse();
    if let Some(scheme) = scheme {
        rewritten(&f, &plan, scheme, older);
    }
    let mut s = Vec::new();
    let args = image(&f, &mut s);
    f.verify(&plan, &args)
}

/// Nothing is compared with a store of scheme 4, whichever image has the
/// body in no unit, and none is accepted that a store of this scheme refuses.
#[test]
fn wp611_an_older_store_is_refused() {
    for (name, images) in
        [("before", (UNHELD, HELD)), ("after", (HELD, UNHELD)), ("neither", (HELD, HELD))]
    {
        let own = over(name, images, None);
        let verdict = if name == "neither" { "verdict verified" } else { "verdict not verified" };
        assert_eq!(own.last_line(), verdict, "{name}: {own:?}");
        let older = over(name, images, Some(4));
        assert_ne!(older.code(), Some(0), "{name}: {older:?}");
        assert_eq!(older.last_line(), "verdict incomplete", "{name}: {older:?}");
        assert!(older.stderr.contains("unknown digest scheme"), "{name}: {older:?}");
    }
    // Why the number is needed: with the older digests under this scheme the
    // change from 7 to 5 is not seen.
    let unseen = over("before", (UNHELD, HELD), Some(SCHEME));
    assert_eq!(unseen.last_line(), "verdict verified", "{unseen:?}");
}

/// A store of scheme 8 has no digest for a unit whose key or body has a
/// reflection, and one of this scheme has (WP-772). Nothing is compared with
/// the older one, although both images are one text.
#[test]
fn an_older_store_of_a_reflection_is_refused() {
    for scheme in [None, Some(8)] {
        let f = Fixture::new(&format!("older-reflection-{}", scheme.unwrap_or(0)));
        let text = "template <auto V> int q = 0;\nstruct T {};\nint f() { return q<^^T>; }\n";
        f.both("a.cpp", text);
        f.db(&["a.cpp"]);
        let db = std::fs::read_to_string(f.path("cdb.json")).unwrap();
        f.write("cdb.json", &db.replace("-std=c++17", "-std=c++26"));
        let plan = f.parse();
        let (observer, _) = f.observers(&plan)[0].clone();
        let digests = f.shard(&plan, "map", 0, &observer).0.digests.unwrap();
        assert!(digests.groups.iter().all(|group| group.indeterminate == 0), "{digests:?}");
        if let Some(scheme) = scheme {
            rewritten(&f, &plan, scheme, digests);
        }
        let mut s = Vec::new();
        let out = f.verify(&plan, &image(&f, &mut s));
        if scheme.is_none() {
            assert_eq!(out.last_line(), "verdict verified", "{out:?}");
        } else {
            assert_eq!(out.last_line(), "verdict incomplete", "{out:?}");
            assert!(out.stderr.contains("unknown digest scheme"), "{out:?}");
        }
    }
}

/// A store of scheme 35 is of a front end whose outcome digest says where an `asm`
/// statement is (WP-1144). Nothing is compared with it, although both images are one
/// text and its strict digests are those of this scheme.
#[test]
fn wp1144_an_older_store_of_an_asm_statement_is_refused() {
    for scheme in [None, Some(35)] {
        let f = Fixture::new(&format!("wp1144-older-asm-{}", scheme.unwrap_or(0)));
        f.both("a.cpp", "int f(int v) { __asm__ __volatile__(\"nop\"); return v; }\n");
        f.db(&["a.cpp"]);
        let plan = f.parse();
        let (observer, _) = f.observers(&plan)[0].clone();
        let digests = f.shard(&plan, "map", 0, &observer).0.digests.unwrap();
        if let Some(scheme) = scheme {
            rewritten(&f, &plan, scheme, digests);
        }
        let mut s = Vec::new();
        let out = f.verify(&plan, &image(&f, &mut s));
        if scheme.is_none() {
            assert_eq!(out.last_line(), "verdict verified", "{out:?}");
        } else {
            assert_eq!(out.last_line(), "verdict incomplete", "{out:?}");
            assert!(out.stderr.contains("unknown digest scheme"), "{out:?}");
        }
    }
}

/// A store of scheme 36 is of a front end that could give another value to an initializer
/// that reads a later object through a constant array of pointers (WP-1151). Nothing is
/// compared with it, although both images are one text.
#[test]
fn wp1151_an_older_store_of_a_read_through_an_array_is_refused() {
    let text = "struct S { const S *const *tab; int v; };\n\
                inline extern const S a, b;\n\
                static constexpr const S *tab[] = {&a, &b};\n\
                inline const S a = {tab, 1 + (tab[0] == &a) * 10};\n\
                inline const S b = {tab, 1 + tab[0]->v * 1000};\n\
                int f() { return b.v; }\n";
    for scheme in [None, Some(36)] {
        let f = Fixture::new(&format!("wp1151-older-array-{}", scheme.unwrap_or(0)));
        f.both("a.cpp", text);
        f.db(&["a.cpp"]);
        let plan = f.parse();
        let (observer, _) = f.observers(&plan)[0].clone();
        let digests = f.shard(&plan, "map", 0, &observer).0.digests.unwrap();
        if let Some(scheme) = scheme {
            rewritten(&f, &plan, scheme, digests);
        }
        let mut s = Vec::new();
        let out = f.verify(&plan, &image(&f, &mut s));
        if scheme.is_none() {
            assert_eq!(out.last_line(), "verdict verified", "{out:?}");
        } else {
            assert_eq!(out.last_line(), "verdict incomplete", "{out:?}");
            assert!(out.stderr.contains("unknown digest scheme"), "{out:?}");
        }
    }
}

/// A store of scheme 37 is of a front end that read an object when its address was stored in
/// another one, and this one reads it when its value is needed (WP-1153). Nothing is compared
/// with it, although both images are one text.
#[test]
fn wp1153_an_older_store_of_objects_that_hold_addresses_is_refused() {
    let text = "namespace x {\n\
                const double d = 1;\n\
                struct N { const N *a; int v; };\n\
                extern const N n0, n1;\n\
                const N n0 = {&n1, int(d)};\n\
                const N n1 = {&n0, int(d) + 1};\n\
                int f() { return n0.a->v; }\n\
                }\n";
    for scheme in [None, Some(37)] {
        let f = Fixture::new(&format!("wp1153-older-addresses-{}", scheme.unwrap_or(0)));
        f.both("a.cpp", text);
        f.db(&["a.cpp"]);
        let plan = f.parse();
        let (observer, _) = f.observers(&plan)[0].clone();
        let digests = f.shard(&plan, "map", 0, &observer).0.digests.unwrap();
        if let Some(scheme) = scheme {
            rewritten(&f, &plan, scheme, digests);
        }
        let mut s = Vec::new();
        let out = f.verify(&plan, &image(&f, &mut s));
        if scheme.is_none() {
            assert_eq!(out.last_line(), "verdict verified", "{out:?}");
        } else {
            assert_eq!(out.last_line(), "verdict incomplete", "{out:?}");
            assert!(out.stderr.contains("unknown digest scheme"), "{out:?}");
        }
    }
}

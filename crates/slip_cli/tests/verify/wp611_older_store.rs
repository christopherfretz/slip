//! WP-611: a store that an older binary wrote does not say that a body of its
//! image is in no unit (`spec/digest.md` §2.2 and §11).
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

/// The two images of `before` and `after`, over the map shard that this binary
/// wrote (`None`), or with the digests of an older one under `scheme`.
fn over(name: &str, images: (&str, &str), scheme: Option<u64>) -> Out {
    over_in(name, images, scheme, &[])
}

/// [`over`], with a plan that `world` declares.
fn over_in(name: &str, (before, after): (&str, &str), scheme: Option<u64>, world: &[&str]) -> Out {
    let f = Fixture::new(&format!("wp611-older-{name}-{}-{}", scheme.unwrap_or(0), world.len()));
    f.both("a.cpp", HELD);
    f.db(&["a.cpp"]);
    let older = unmarked(&f);
    f.write("s/a.cpp", before);
    f.write("post/a.cpp", after);
    let plan = f.parse_with(world);
    if let Some(scheme) = scheme {
        let (observer, _) = f.observers(&plan)[0].clone();
        let (mut shard, _) = f.shard(&plan, "map", 0, &observer);
        // The format writes no other scheme: the number is the byte in front
        // of the `tu` digest.
        let (old, new) = (number(SCHEME, &older), number(scheme, &older));
        shard.digests = Some(older);
        let mut bytes = shard.to_bytes();
        let at: Vec<usize> = (0..bytes.len()).filter(|&at| bytes[at..].starts_with(&old)).collect();
        assert_eq!(at.len(), 1, "{name}");
        bytes[at[0]..][..new.len()].copy_from_slice(&new);
        // The last 32 bytes are the digest of the ones before.
        let end = bytes.len() - 32;
        let trailer = slip_model::hash::content_digest(&bytes[..end]);
        bytes[end..].copy_from_slice(&trailer.0);
        std::fs::write(f.shard_path(&plan, "map", 0, &observer), bytes).unwrap();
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
        for (world, code, verdict) in
            [(&[][..], 1, "verdict not verified"), (&["--open-world"], 4, "verdict incomplete")]
        {
            let older = over_in(name, images, Some(4), world);
            assert_eq!(older.code(), Some(code), "{name}: {older:?}");
            assert_eq!(older.last_line(), verdict, "{name}: {older:?}");
            assert!(older.stderr.contains("unknown digest scheme"), "{name}: {older:?}");
        }
    }
    // Why the number is needed: with the older digests under this scheme the
    // change from 7 to 5 is not seen.
    let unseen = over("before", (UNHELD, HELD), Some(SCHEME));
    assert_eq!(unseen.last_line(), "verdict verified", "{unseen:?}");
}

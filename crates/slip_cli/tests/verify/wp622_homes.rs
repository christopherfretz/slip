//! WP-622: the namespaces that declare an entity with C language linkage
//! (`spec/digest-kinds.md` §5.6), over a store of this scheme and of an
//! older one (`spec/digest.md` §11).
use super::*;
use slip_model::digests::SCHEME;
use slip_model::hash::content_digest;

const APART: &str = "namespace acme { extern \"C\" int c(int); int f() { return acme::c(1); } }\n\
                     namespace legacy { extern \"C\" int c(int a) { return a; } }\n";

/// `APART` in both trees, mapped, with the declaration `legacy => acme`.
fn apart(name: &str) -> (Fixture, String) {
    let f = Fixture::new(name);
    f.both("a.cpp", APART);
    f.db(&["a.cpp"]);
    let plan = f.parse();
    f.write("rule.txt", "relocate legacy => :: acme\n");
    (f, plan)
}

/// `slip verify` of the image in `post/`, with its declaration.
fn verified(f: &Fixture, plan: &str) -> Out {
    let mut s = Vec::new();
    let args = image(f, &mut s);
    let mut owned = args.clone();
    owned.extend(["--owned", "s"]);
    let out = declare(f, plan, "rule.txt", &owned);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let mut args = args;
    args.extend(["--declared", "d.decl"]);
    f.verify(plan, &args)
}

/// The two declarations of `c` are in two namespaces before and in one
/// after.
fn join(f: &Fixture) {
    f.write("post/a.cpp", &APART.replace("namespace legacy", "namespace acme"));
}

/// spec/digest-kinds.md §5.6: namespaces that were apart and are one after
/// is a definite difference of the entity.
#[test]
fn wp622_joined_namespaces_are_refused() {
    let (f, plan) = apart("wp622-join");
    join(&f);
    let out = verified(&f, &plan);
    assert_eq!((out.code(), out.last_line()), (Some(1), "verdict not verified"), "{out:?}");
    let changed = |l: &str| l.starts_with("finding changed ") && l.ends_with(" acme::c(int)");
    assert!(out.stdout.lines().any(changed), "{out:?}");
}

/// spec/digest.md §11: a store of an older scheme does not say that the
/// namespaces are not written in it, so nothing is compared with it. The
/// joined image was accepted over a store of scheme 4. The unedited image
/// would be accepted here if the number were not looked at.
#[test]
fn wp622_an_older_store_is_refused() {
    for (name, joined) in [("joined", true), ("same", false)] {
        let (f, plan) = apart(&format!("wp622-older-{name}"));
        if joined {
            join(&f);
        } else {
            f.write("rule.txt", "");
        }
        let (observer, _) = f.observers(&plan)[0].clone();
        let path = f.shard_path(&plan, "map", 0, &observer);
        let written = std::fs::read(&path).unwrap();
        // `to_bytes` writes this version's number only: patched in the bytes,
        // in front of the section's next row.
        let digests = f.shard(&plan, "map", 0, &observer).0.digests.unwrap();
        let mut head = vec![u8::try_from(SCHEME).unwrap()];
        head.extend(digests.tu.0);
        let at = written.windows(head.len()).position(|w| w == head).unwrap();
        for scheme in [SCHEME, 4] {
            let mut bytes = written.clone();
            bytes[at] = u8::try_from(scheme).unwrap();
            // The last 32 bytes are the digest of the others.
            let end = bytes.len() - 32;
            let trailer = content_digest(&bytes[..end]);
            bytes[end..].copy_from_slice(trailer.as_bytes());
            std::fs::write(&path, bytes).unwrap();
            let out = verified(&f, &plan);
            if scheme == SCHEME && !joined {
                assert_eq!((out.code(), out.last_line()), (Some(0), "verdict verified"), "{out:?}");
                continue;
            }
            assert_ne!(out.code(), Some(0), "{name} {scheme}: {out:?}");
            assert_ne!(out.last_line(), "verdict verified", "{name} {scheme}: {out:?}");
            if scheme != SCHEME {
                assert_eq!(out.last_line(), "verdict incomplete", "{name}: {out:?}");
                assert!(out.stderr.contains("unknown digest scheme"), "{name}: {out:?}");
            }
        }
    }
}

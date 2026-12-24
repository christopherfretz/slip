//! WP-622: the namespaces that declare an entity with C language linkage
//! (`spec/digest-kinds.md` §5.6), over a store of this scheme and of an
//! older one (`spec/digest.md` §11).
use super::*;
use slip_model::digests::SCHEME;
use slip_model::hash::content_digest;
use std::collections::HashMap;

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

/// Which namespaces declare a C-linkage entity, before and after an edit, and
/// what `slip verify` must say of it under C++17, C++20 and C++23:
/// `verified`; `changed <entity>`, a finding of that entity; `refused`, by
/// `slip declare`, which cannot take the rule; or `incomplete`, no verdict
/// because a group has no unit list.
///
/// ```text
/// === <name>
/// want <answer>
/// --- rule | pre | post | dep | own   (dep: a read-only header, dep/d.h;
///                                      own: an owned one, own.h)
/// ```
fn cases(text: &'static str) {
    let mut wrong = Vec::new();
    for case in text.split("=== ").skip(1) {
        let mut parts = case.split("--- ");
        let (name, want) = parts.next().unwrap().trim().split_once("\nwant ").unwrap();
        let written = match want.strip_prefix("changed ") {
            Some(entity) => entity.contains(char::is_alphabetic),
            None => ["verified", "refused", "incomplete"].contains(&want),
        };
        assert!(written, "{name}: `want {want}` is no answer");
        let mut files: HashMap<&str, &str> = parts.map(|p| p.split_once('\n').unwrap()).collect();
        let f =
            Fixture::new(&format!("wp622-{}", name.replace(|c: char| !c.is_alphanumeric(), "-")));
        if let Some(dep) = files.remove("dep") {
            f.both("dep/d.h", dep);
        }
        if let Some(own) = files.remove("own") {
            f.both("own.h", own);
        }
        f.write("s/a.cpp", files["pre"]);
        f.write("post/a.cpp", files["post"]);
        f.write("rule.txt", files["rule"]);
        let dir = Fixture::text(&f.path("s"));
        let unit = |std| {
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \"clang++ \
                 -std={std} -c a.cpp\"}}"
            )
        };
        f.write("cdb.json", &format!("[{}]", ["c++17", "c++20", "c++23"].map(unit).join(",")));
        let plan = f.parse();
        let mut s = Vec::new();
        let args = image(&f, &mut s);
        let mut declared = args.clone();
        declared.extend(["--owned", "s"]);
        if f.path("s/dep").exists() {
            declared.extend(["--readonly", "s/dep"]);
        }
        let out = declare(&f, &plan, "rule.txt", &declared);
        let got = if out.code() == Some(0) {
            let mut args = args;
            args.extend(["--declared", "d.decl"]);
            let out = f.verify(&plan, &args);
            let changed = out.stdout.lines().find_map(|l| {
                let (head, name) =
                    l.strip_prefix("finding changed ")?.split_once(" observers 3 ")?;
                (!head.contains(' ')).then(|| format!("changed {name}"))
            });
            match (out.last_line(), changed) {
                ("verdict verified", None) => "verified".to_owned(),
                ("verdict not verified", Some(changed)) => changed,
                ("verdict incomplete", None) if out.stderr.contains("has no unit list") => {
                    "incomplete".to_owned()
                }
                _ => format!("{out:?}"),
            }
        } else if out.stderr.contains(": refused: ") {
            "refused".to_owned()
        } else {
            format!("{out:?}")
        };
        if got != want {
            wrong.push(format!("{name}: want {want}, got {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// spec/verify.md §4.6: an entity a `stayer` line keeps stays in the
/// namespaces that declared it, and only there.
#[test]
fn wp622_homes_of_stayers() {
    cases(include_str!("wp622_cases/stayers.txt"));
}

/// spec/verify.md §4.6: every other one moves with each namespace a rule
/// moves, and its declarations elsewhere stay where they are.
#[test]
fn wp622_homes_of_movers() {
    cases(include_str!("wp622_cases/movers.txt"));
}

/// spec/verify.md §4.6 and spec/digest-kinds.md §10.1: two declarations change
/// places. g++ looks a definition or an attribute up in the namespace that is
/// named, so `two::e(7)` is a constant in one image and none in the other.
#[test]
fn wp622_homes_that_change_places() {
    cases(include_str!("wp622_cases/places.txt"));
}

/// digest-kinds §5.6 and §7: a C function of the moved namespace moves with its
/// default argument, 5, and another namespace declares it with 7. The program
/// returns 57. An image that returns 57 for another reason (the argument is
/// written at the call, the declaration stays behind) is refused as well.
#[test]
fn wp738_defaults_of_a_moved_function() {
    cases(include_str!("wp622_cases/moved_defaults.txt"));
}

/// spec/verify.md §4.6: rules for single entities, none for a namespace. The
/// one namespace that declares a C-linkage entity may be another one after;
/// where two declare it, or the entity has a line, nothing has changed.
#[test]
fn wp622_homes_under_rules_for_entities_only() {
    cases(include_str!("wp622_cases/entity_lines.txt"));
}

/// spec/verify.md §8: KNOWN WRONG images that are accepted.
///
/// - Owned by Kiln WP-5811. `two::v[]` behind `one::v[3]` becomes `two::v[3]`,
///   and `s<decltype(two::v)>` changes from 2 to 1 with g++ and clang++. Kiln
///   gives the second declaration the bound of the first although they are in
///   two namespaces ([dcl.array]), so both images read alike. To be
///   `changed one::v` when Kiln keeps them apart.
/// - Owned by WP-742, two images. The rules take members out of a namespace
///   and put others into it, and a read-only header declares `w` there. The
///   definition joins that declaration and the owned declaration leaves it.
///   `p<int>(0)` stays 1 with clang++ 19 and changes from 2 to 1 with g++ 13
///   and 14, at `-O0` and `-O2` in the three standards. To be
///   `changed legacy::w(int)` and `changed legacy::v2::v2::w(int)`, as the
///   image between them is, whose rule does not reach the namespace.
#[test]
fn wp622_known_wrong_images_are_accepted() {
    cases(include_str!("wp622_cases/known_wrong.txt"));
}

/// spec/verify.md §8: a KNOWN LIMIT, owned by WP-742. The file of the moved
/// declaration equals the pre-image by the other reading of its
/// using-directive only, so verify has no unit list of it to compare: the run
/// ends `incomplete` where `changed w(int)` is due, as the second image has it.
/// Both programs return 3 before and after with clang++ 19 and g++ 13 and 14.
#[test]
fn wp622_limit_a_finding_is_due_where_a_group_has_no_unit_list() {
    cases(include_str!("wp622_cases/no_unit_list.txt"));
}

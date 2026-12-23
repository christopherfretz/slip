//! WP-620: a moved template whose `using enum` finds another enumeration in
//! the destination. Ordinary mode published each of these images with a
//! wrong value, since the reader's row was only indeterminate.
use super::wp438_judge::run_with_standard;
use super::*;

const MAIN: &str = "int main() { return legacy::k<int>(); }\n";

/// What stays at its place, the moved template, and the operand it names.
/// `main` returns 7, and 50 when the operand is the destination's.
fn programs() -> [(&'static str, String, String, &'static str); 5] {
    let user = |operand: &str| {
        format!(
            "namespace legacy {{ template <class T> int k() {{ using enum {operand}; \
             return int(a); }} }}\n{MAIN}"
        )
    };
    let alias = |first: &str, second: &str| {
        format!(
            "enum class E1 {{ {first} = 7 }}; enum class E2 {{ {second} }};\nusing A = E1; \
             namespace acme {{ using A = E2; }}\n"
        )
    };
    [
        (
            "enumeration",
            "enum class E { a = 7 }; namespace acme { enum class E { a = 50 }; }\n".to_owned(),
            user("E"),
            "E",
        ),
        ("alias", alias("a", "a = 50"), user("A"), "A"),
        // The alias's other enumeration has no `a`: the global is found.
        ("hidden", format!("inline int a = 50;\n{}", alias("a", "z")), user("A"), "A"),
        // The enumerator suppressed the argument-dependent lookup.
        (
            "argument-dependent",
            format!("struct G {{ }};\ninline int hit(G) {{ return 50; }}\n{}", alias("hit", "z")),
            "namespace legacy { template <class T> int k() { using enum A; \
             if constexpr (requires (T t) { hit(t); }) return 50; else return 7; } }\n\
             int main() { return legacy::k<G>(); }\n"
                .to_owned(),
            "A",
        ),
        (
            "class",
            "struct W { enum class X { a = 7 }; };\n\
             namespace acme { struct W { enum class X { a = 50 }; }; }\n"
                .to_owned(),
            user("W::X"),
            "W::X",
        ),
    ]
}

/// The value the program returns, before or through the overlay.
fn value(root: &Path, standard: &str, name: &str, vfs: bool) -> i32 {
    let src = root.join("src");
    let program = root.join(name);
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={standard}")).arg("-I").arg(&src);
    if vfs {
        clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
    }
    let out = clang.arg(src.join("m.cpp")).arg("-o").arg(&program).output().unwrap();
    assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
    proc::program(program).status().unwrap().code().unwrap()
}

/// Whether the run publishes an edit; the program returns 7 either way.
fn publishes(
    tag: &str,
    stays: &str,
    user: &str,
    dependency: bool,
    ladders: bool,
    standard: &str,
) -> bool {
    let (dep, lad) = (u8::from(dependency), u8::from(ladders));
    let root = test_root(&format!("using-enum-{tag}-{dep}{lad}-{standard}"));
    let (limit, options): (_, &[&str]) =
        if ladders { ("20", &["--site-ladders"]) } else { ("", &[]) };
    let (source, dep) = if dependency {
        (format!("#include \"dep/d.h\"\n{user}"), Some(("dep/d.h", stays)))
    } else {
        (format!("{stays}{user}"), None)
    };
    let additional: Vec<_> = dep.into_iter().collect();
    let summary = run_with_standard(&root, limit, &source, "", &additional, options, standard);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(value(&root, standard, "pre", false), 7, "{tag}");
    assert_eq!(value(&root, standard, "post", true), 7, "{tag} {standard}: {summary:?}\n{patch}");
    !patch.trim().is_empty()
}

/// Program `tag`, the destination opened by the file and by a read-only
/// dependency, at both standards: nothing is published, and the twin moves.
fn check(tag: &str) {
    let all = programs();
    let (_, stays, user, operand) = all.iter().find(|p| p.0 == tag).unwrap();
    // The rooted operand names one enumeration on both sides.
    let rooted = user.replace(&format!("using enum {operand}"), &format!("using enum ::{operand}"));
    let twin = format!("{tag}-rooted");
    for dependency in [false, true] {
        for standard in ["c++20", "c++23"] {
            assert!(!publishes(tag, stays, user, dependency, false, standard), "{tag} {standard}");
            assert!(
                publishes(&twin, stays, &rooted, dependency, false, standard),
                "{twin} {standard}"
            );
        }
    }
}

#[test]
fn a_using_enum_that_finds_the_destinations_enumeration_is_not_published() {
    check("enumeration");
}

#[test]
fn a_using_enum_through_the_destinations_alias_is_not_published() {
    check("alias");
}

#[test]
fn a_using_enum_that_no_longer_hides_a_name_is_not_published() {
    check("hidden");
}

#[test]
fn a_using_enum_that_no_longer_suppresses_argument_lookup_is_not_published() {
    check("argument-dependent");
}

#[test]
fn a_using_enum_through_the_destinations_class_is_not_published() {
    check("class");
}

/// A named loss, WP-620: `user`, whose `using enum` names the enumeration
/// through an alias that is moved too, stays, although an image that leaves
/// only the alias is right and verifies (`verify`'s
/// `using_enum::an_image_that_leaves_only_the_alias_verifies`). In the image
/// that moves both, each has a definite row, so both are pinned. The cure is
/// WP-626: a user is pinned together with the alias that caused its row.
fn stays_with_its_alias(tag: &str, dep: &str, user: &str, ladders: &[bool]) {
    let user = format!("{user}{MAIN}");
    for &ladders in ladders {
        for standard in ["c++20", "c++23"] {
            assert!(!publishes(tag, dep, &user, true, ladders, standard), "{tag} {standard}");
        }
    }
}

#[test]
fn a_using_enum_through_a_moved_namespace_alias_stays_with_it() {
    stays_with_its_alias(
        "namespace-alias",
        "namespace acme { namespace q { enum class E { a = 50 }; } }\n",
        "namespace q { enum class E { a = 7 }; }\n\
         namespace legacy { namespace al = q; \
         template <class T> int k() { using enum al::E; return int(a); } }\n",
        &[false, true],
    );
}

#[test]
fn a_using_enum_through_a_moved_member_alias_stays_with_it() {
    stays_with_its_alias(
        "member-alias",
        "namespace acme { enum class E { a = 50 }; }\n",
        "enum class E { a = 7 };\n\
         namespace legacy { struct H { using A = E; }; \
         template <class T> int k() { using enum H::A; return int(a); } }\n",
        &[true],
    );
}

#[test]
fn a_using_enum_through_a_moved_alias_or_class_stays_with_it() {
    let dep = "namespace acme { enum class E { a = 50 }; struct B { enum class E { a = 50 }; }; \
               namespace q { enum class E { a = 50 }; } }\n";
    let outside = "enum class E { a = 7 };\nstruct B { enum class E { a = 7 }; };\n\
                   namespace q { enum class E { a = 7 }; }\n";
    for (tag, stays, name) in [
        ("type-alias", "using A = E;", "A"),
        ("typedef", "typedef E A;", "A"),
        ("alias-of-alias", "using A = E; using A2 = A;", "A2"),
        ("derived-class", "struct W : B {};", "W::E"),
        ("using-declaration", "using q::E;", "E"),
    ] {
        let user = format!(
            "{outside}namespace legacy {{ {stays} \
             template <class T> int k() {{ using enum {name}; return int(a); }} }}\n"
        );
        stays_with_its_alias(tag, dep, &user, &[false, true]);
    }
}

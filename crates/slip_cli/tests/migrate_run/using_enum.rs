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
fn publishes(tag: &str, stays: &str, user: &str, dependency: bool, standard: &str) -> bool {
    let root = test_root(&format!("using-enum-{tag}-{}-{standard}", u8::from(dependency)));
    let (source, dep) = if dependency {
        (format!("#include \"dep/d.h\"\n{user}"), Some(("dep/d.h", stays)))
    } else {
        (format!("{stays}{user}"), None)
    };
    let additional: Vec<_> = dep.into_iter().collect();
    let summary = run_with_standard(&root, "", &source, "", &additional, &[], standard);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(value(&root, standard, "pre", false), 7, "{tag}");
    assert_eq!(value(&root, standard, "post", true), 7, "{tag} {standard}: {summary:?}\n{patch}");
    !patch.trim().is_empty()
}

#[test]
fn a_using_enum_that_finds_the_destinations_enumeration_is_not_published() {
    for (tag, stays, user, operand) in programs() {
        for dependency in [false, true] {
            for standard in ["c++20", "c++23"] {
                assert!(!publishes(tag, &stays, &user, dependency, standard), "{tag} {standard}");
                // The rooted operand names one enumeration on both sides.
                let rooted = user
                    .replace(&format!("using enum {operand}"), &format!("using enum ::{operand}"));
                let tag = format!("{tag}-rooted");
                assert!(publishes(&tag, &stays, &rooted, dependency, standard), "{tag} {standard}");
            }
        }
    }
}

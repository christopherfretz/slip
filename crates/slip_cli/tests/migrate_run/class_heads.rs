//! The qualifier Slip writes in the head of a class or enum definition.
use super::wp571_split::migrate_values;
use super::wp584_compilers::{built, gcc, gcc_of, published, with_linker};
use super::*;

/// A read-only header which brings the names of `legacy` to file scope.
const DIRECTIVE: &str = "namespace legacy { int only(); }\nusing namespace legacy;\n";
/// A read-only header with another name for `legacy`.
const ALIAS: &str = "namespace legacy { int only(); }\nnamespace L = legacy;\n";
const CLASS: &str = "error: global qualification of class name is invalid before ";
const ENUM: &str = "error: unnamed scoped enum is not allowed";

struct Head {
    name: &'static str,
    dep: &'static str,
    /// The definition in the sources, and as the patch writes it.
    source: &'static str,
    written: &'static str,
    /// The declaration before it, and the value the program returns.
    declared: &'static str,
    value: &'static str,
    gcc: &'static str,
}

const HEADS: &[Head] = &[
    Head {
        name: "class",
        dep: DIRECTIVE,
        declared: "struct X { struct Inner; };",
        source: "struct X::Inner { int value = 7; };",
        written: "struct ::acme::X::Inner { int value = 7; };",
        value: "X::Inner{}.value",
        gcc: CLASS,
    },
    Head {
        name: "union",
        dep: DIRECTIVE,
        declared: "struct X { union Inner; };",
        source: "union X::Inner { int value = 7; };",
        written: "union ::acme::X::Inner { int value = 7; };",
        value: "X::Inner{}.value",
        gcc: CLASS,
    },
    Head {
        name: "enum",
        dep: DIRECTIVE,
        declared: "struct X { enum class Inner : int; };",
        source: "enum class X::Inner : int { seven = 7 };",
        written: "enum class ::acme::X::Inner : int { seven = 7 };",
        value: "int(X::Inner::seven)",
        gcc: ENUM,
    },
    Head {
        name: "nested-namespace",
        dep: DIRECTIVE,
        declared: "namespace d { struct Inner; }",
        source: "struct d::Inner { int value = 7; };",
        written: "struct ::acme::d::Inner { int value = 7; };",
        value: "d::Inner{}.value",
        gcc: CLASS,
    },
    Head {
        name: "class-template",
        dep: DIRECTIVE,
        declared: "template <class T> struct X { struct Inner; };",
        source: "template <class T> struct X<T>::Inner { int value = 7; };",
        written: "template <class T> struct ::acme::X<T>::Inner { int value = 7; };",
        value: "X<int>::Inner{}.value",
        gcc: CLASS,
    },
    Head {
        name: "alias",
        dep: ALIAS,
        declared: "struct X { struct Inner; };",
        source: "struct L::X::Inner { int value = 7; };",
        written: "struct ::acme::X::Inner { int value = 7; };",
        value: "legacy::X::Inner{}.value",
        gcc: CLASS,
    },
    Head {
        name: "alias-enum",
        dep: ALIAS,
        declared: "struct X { enum class Inner : int; };",
        source: "enum class L::X::Inner : int { seven = 7 };",
        written: "enum class ::acme::X::Inner : int { seven = 7 };",
        value: "int(legacy::X::Inner::seven)",
        gcc: ENUM,
    },
];

/// KNOWN WRONG RESULT in every mode: the published head starts with `::`.
/// The front end and clang accept that, and GCC rejects it (14, and 13 where the
/// host has it, with one text), so the image does not build there. The original
/// does.
///
/// The right end: no head gets a leading `::`, and the image returns 7 with
/// every compiler. WP-677 turns this pin.
#[test]
fn known_wrong_result_a_class_or_enum_head_gets_a_leading_global_qualifier() {
    let compilers: Vec<_> =
        gcc("leading qualifier of a class head").into_iter().chain(gcc_of("13")).collect();
    for head in HEADS {
        let main = format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{ {} }}\n{}\nint main() {{ return {}; }}\n",
            head.declared, head.source, head.value
        );
        let standards = if ["class", "alias"].contains(&head.name) {
            &["c++17", "c++20", "c++23"][..]
        } else {
            &["c++23"]
        };
        for standard in standards {
            for mode in [&[][..], &["--site-ladders"], &["--judged-control"]] {
                let tag = format!("class-head-{}-{standard}{}", head.name, mode.concat());
                let extra = [("dep/dep.h", head.dep)];
                let (run, values) = migrate_values(standard, &tag, &main, &extra, "", mode, None);
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                assert_eq!(values.map(|(code, _)| code), [7, 7], "{tag}: {}", run.patch);
                let written =
                    run.patch.lines().any(|line| line.strip_prefix('+') == Some(head.written));
                assert!(written, "{tag}: WP-677 turns this pin: {}", run.patch);
                let image = published(&run.root);
                for gcc in &compilers {
                    let build = |main: &Path| built(&run.root, with_linker(gcc), standard, main);
                    let at = format!("{tag} {}", gcc.path().display());
                    assert_eq!(build(&run.root.join("src/m.cpp")), Ok(7), "{at}");
                    let said = build(&image).expect_err(&at);
                    assert!(said.contains(head.gcc), "{at}: {said}");
                }
            }
        }
    }
}

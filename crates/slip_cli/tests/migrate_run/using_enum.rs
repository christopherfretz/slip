//! WP-620: a moved template whose `using enum` finds another enumeration in
//! the destination. Ordinary mode published each of these images with a
//! wrong value, since the reader's row was only indeterminate.
use super::wp438_judge::run_with_standard;
use super::wp567_member_qualifier::refused_whole;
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

/// Whether the run under `policy` publishes an edit; the program returns 7
/// either way.
fn publishes(
    tag: &str,
    policy: &str,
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
    let summary = run_with_standard(&root, limit, &source, policy, &additional, options, standard);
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
            assert!(
                !publishes(tag, "", stays, user, dependency, false, standard),
                "{tag} {standard}"
            );
            assert!(
                publishes(&twin, "", stays, &rooted, dependency, false, standard),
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

/// A named loss, WP-620: `user` stays with the declaration `keeps`, through
/// which it names the enumeration or calls. An image that leaves only that
/// declaration is right and verifies (`verify`'s
/// `using_enum::an_image_that_leaves_only_the_alias_verifies`). In the image
/// that moves both, each has a definite row, so both are pinned; main did not
/// read the `using enum` and pinned the declaration alone. With `keeps` in the
/// policy the user moves here too: the pin of the user is all that is lost.
/// The cure is WP-626: a user is not pinned together with the declaration that
/// caused its row.
///
/// With site ladders.
fn stays_with(tag: &str, dep: &str, user: &str, keeps: &[&str]) {
    let user = format!("{user}{MAIN}");
    let policy = format!("stay legacy::{}\n", keeps.join("\nstay legacy::"));
    for standard in ["c++20", "c++23"] {
        assert!(!publishes(tag, "", dep, &user, true, true, standard), "{tag} {standard}");
        let twin = format!("{tag}-kept");
        assert!(publishes(&twin, &policy, dep, &user, true, true, standard), "{twin} {standard}");
    }
}

/// `legacy` holds `declaration` and a template whose `using enum` names the
/// enumeration as `name`, through it.
fn through(declaration: &str, name: &str) -> String {
    format!(
        "enum class E {{ a = 7 }};\nstruct B {{ enum class E {{ a = 7 }}; }};\n\
         namespace legacy {{ {declaration} \
         template <class T> int k() {{ using enum {name}; return int(a); }} }}\n"
    )
}

/// The destination has each enumeration of [`through`].
const TAKEN: &str =
    "namespace acme { enum class E { a = 50 }; struct B { enum class E { a = 50 }; }; }\n";

#[test]
fn a_using_enum_through_a_moved_alias_stays_with_it() {
    for (tag, declaration, name, keeps) in [
        ("alias", "using A = E;", "A", &["A"][..]),
        ("typedef", "typedef E A;", "A", &["A"]),
        ("alias-of-alias", "using A = E; using A2 = A;", "A2", &["A", "A2"]),
    ] {
        stays_with(tag, TAKEN, &through(declaration, name), keeps);
    }
}

#[test]
fn a_using_enum_through_a_moved_derived_class_stays_with_it() {
    let user = through("struct W : B {};", "W::E");
    stays_with("derived-class", TAKEN, &user, &["W"]);
}

#[test]
fn a_using_enum_through_a_moved_using_declaration_stays_with_it() {
    stays_with(
        "using-declaration",
        "namespace acme { namespace q { enum class E { a = 50 }; } }\n",
        "namespace q { enum class E { a = 7 }; }\n\
         namespace legacy { using q::E; \
         template <class T> int k() { using enum E; return int(a); } }\n",
        &["E"],
    );
}

#[test]
fn a_using_enum_through_a_moved_namespace_alias_stays_with_it() {
    stays_with(
        "namespace-alias",
        "namespace acme { namespace q { enum class E { a = 50 }; } }\n",
        "namespace q { enum class E { a = 7 }; }\n\
         namespace legacy { namespace al = q; \
         template <class T> int k() { using enum al::E; return int(a); } }\n",
        &["al"],
    );
}

#[test]
fn a_using_enum_through_a_moved_member_alias_stays_with_it() {
    for (tag, declaration, name) in [
        ("member-alias", "struct H { using A = E; };", "H::A"),
        ("template-member-alias", "template <class T> struct H { using A = E; };", "H<int>::A"),
    ] {
        stays_with(tag, TAKEN, &through(declaration, name), &["H"]);
    }
}

/// The call finds the destination's `pick` when both `pick` and the user
/// move. No alias: the enumeration moves too. Without the `using enum` main
/// publishes nothing, as here.
#[test]
fn a_user_whose_call_takes_an_enumerator_stays_with_the_function() {
    let dep = "namespace acme { template <class T> int pick(T, int) { return 50; } }\n";
    let user = |call: &str| {
        format!(
            "namespace legacy {{ enum class E {{ a = 7 }}; \
             template <class T> int pick(T, long) {{ return 7; }} \
             template <class T> int k() {{ {call} }} }}\n"
        )
    };
    stays_with("call", dep, &user("using enum E; return pick(a, 0);"), &["pick"]);
    stays_with("call-named", dep, &user("return pick(E::a, 0);"), &["pick"]);
}

/// The one pass over `source` with `dep` as the read-only `dep/d.h`. The program returns 7
/// before and after. The stop reason and the patch.
fn one_pass_moves(tag: &str, source: &str, dep: &str, standard: &str) -> (String, String) {
    let root = test_root(tag);
    let files = [("dep/d.h", dep)];
    let summary = run_with_standard(&root, "", source, "", &files, &ONE_PASS, standard);
    let values = [("pre", false), ("post", true)].map(|(n, v)| value(&root, standard, n, v));
    assert_eq!(values, [7, 7], "{tag}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (get_str(&summary, "stop_reason").unwrap().to_owned(), patch)
}

/// The causes for which the one pass refuses `source` with `dep` as the read-only `dep/d.h`
/// and writes nothing. The program returns 7.
fn one_pass_refuses(tag: &str, source: &str, dep: &str, standard: &str) -> Vec<String> {
    let files = [("m.cpp", source), ("dep/d.h", dep)];
    refused_whole(tag, standard, &files, &[], Some(7))
}

/// The lambda is in an alias template, so it has no row that says it changed
/// (`local/closure-owner`, `operands/dependent-body`): it has no number, and so
/// no unit (WP-643). The part of the alias template that is recorded differs (WP-609): the
/// image finds the destination's enumeration, 50 for 7. The one pass ends `conflicts`, for
/// the `using enum` and for `return int(E::a);` in its place. The programs return 7 with
/// g++-14 and with clang++-19.
#[test]
fn a_using_enum_in_a_lambda_of_an_alias_template_is_refused() {
    let dep = "namespace acme { enum class E { a = 50 }; }\n";
    for (tag, body) in [("using", "using enum E; return int(a);"), ("named", "return int(E::a);")] {
        let source = format!(
            "#include \"dep/d.h\"\nenum class E {{ a = 7 }};\n\
             namespace legacy {{ template <class T> using X = decltype([] {{ {body} }}); \
             template <class T> int k() {{ return X<T>()(); }} }}\n{MAIN}"
        );
        for standard in ["c++20", "c++23"] {
            let at = format!("using-enum-lambda-alias-{tag}-{standard}");
            assert_eq!(one_pass_refuses(&at, &source, dep, standard), unread(3), "{at}");
        }
    }
}

/// The causes of a lambda of an alias template on `line` of `m.cpp`: no row of it can be
/// read.
fn unread(line: u32) -> Vec<String> {
    let at = |kind: &str| format!("{kind} m.cpp:{line}");
    let (derived, own) = (at("DerivedIndeterminate"), at("Indeterminate"));
    vec![derived.clone(), derived, "Indeterminate".to_owned(), own.clone(), own]
}

/// A lambda in the type of a namespace-scope function's parameter, or in a
/// function template's return type: the function has no key, so the run plans no edit of it
/// and its user. In a member function's parameter and in the return type
/// of a plain function an ordinary run published the image, 50 for 7, until the
/// publication gate rejected it (WP-609, WP-611). The one pass ends `conflicts` there: the
/// outcome digest of the unit is unknown. Each program returns 7
/// with g++-14 and with clang++-19.
#[test]
fn a_lambda_in_a_functions_signature_is_refused() {
    let dep = "namespace acme { enum class E { a = 50 }; }\n";
    let lambda = "decltype([] { using enum E; return int(a); })";
    for (tag, declaration, call, planned) in [
        (
            "parameter",
            format!("inline int g({lambda} f) {{ return f(); }}"),
            "legacy::g({})",
            false,
        ),
        (
            "template-parameter",
            format!("template <class U> int g({lambda} f) {{ return f(); }}"),
            "legacy::g<T>({})",
            false,
        ),
        (
            "template-return",
            format!("template <class U> {lambda} g() {{ return {{}}; }}"),
            "legacy::g<T>()()",
            false,
        ),
        (
            "member-parameter",
            format!("struct X {{ int g({lambda} f) {{ return f(); }} }};"),
            "X().g({})",
            true,
        ),
        ("return", format!("inline {lambda} g() {{ return {{}}; }}"), "legacy::g()()", true),
    ] {
        let source = format!(
            "#include \"dep/d.h\"\nenum class E {{ a = 7 }};\n\
             namespace legacy {{ {declaration} \
             template <class T> int k() {{ return {call}; }} }}\n{MAIN}"
        );
        for standard in ["c++20", "c++23"] {
            let at = format!("using-enum-lambda-signature-{tag}-{standard}");
            if planned {
                let causes = one_pass_refuses(&at, &source, dep, standard);
                assert_eq!(causes, ["digest_unknown m.cpp:3"], "{at}");
            } else {
                let given = one_pass_moves(&at, &source, dep, standard);
                assert_eq!(given, ("base_verified".to_owned(), String::new()), "{at}");
            }
        }
    }
}

/// A lambda in a template argument that is a value. When the lambda itself is the argument,
/// an ordinary run published the image, 50 for 7, until the gate counted the row of the
/// template's instantiation (WP-609). The one pass ends `conflicts`: the outcome digest of
/// the unit is unknown. Called there, its result is the argument. The enumeration is
/// written from the root, and the image is right. Each program
/// returns 7 with g++-14 and with clang++-19.
#[test]
fn a_lambda_in_a_value_argument_is_refused_and_its_result_moves() {
    let dep = "namespace acme { enum class E { a = 50 }; }\n";
    let function = "template <auto F> int q() { return F(); }";
    let class = "template <auto F> struct Q { static int q() { return F(); } };";
    let variable = "template <auto F> int q = F();";
    let result = "template <int N> int q() { return N; }";
    for (tag, template, call) in [
        ("function", function, "q<@>()"),
        ("class", class, "Q<@>::q()"),
        ("variable", variable, "q<@>"),
        ("called", result, "q<@()>()"),
    ] {
        for (body, operand, moved) in [
            ("using enum E; return int(a);", "using", "using enum ::E; return int(a);"),
            ("return int(E::a);", "named", "return int(::E::a);"),
        ] {
            let call = call.replace('@', &format!("[] {{ {body} }}"));
            let source = format!(
                "#include \"dep/d.h\"\nenum class E {{ a = 7 }};\n\
                 namespace legacy {{ {template} inline int g() {{ return {call}; }}\n\
                 template <class T> int k() {{ return g(); }} }}\n{MAIN}"
            );
            for standard in ["c++20", "c++23"] {
                let at = format!("using-enum-lambda-value-{tag}-{operand}-{standard}");
                if tag != "called" {
                    let causes = one_pass_refuses(&at, &source, dep, standard);
                    assert_eq!(causes, ["digest_unknown m.cpp:3"], "{at}");
                    continue;
                }
                let (stop, patch) = one_pass_moves(&at, &source, dep, standard);
                assert_eq!(stop, "refusal_free", "{at}: {patch}");
                let line = format!(
                    "+namespace acme {{ {template} inline int g() {{ return q<[] {{ {moved} }}()>(); }}"
                );
                assert!(patch.contains(&line), "{at}: {patch}");
                assert!(patch.contains("+int main() { return acme::k<int>(); }"), "{at}: {patch}");
            }
        }
    }
}

/// A lambda in a type or a template argument is in no stream that decides. In these six
/// places the one pass ends `conflicts`, for the operand that finds the destination's
/// enumeration, 50 for 7, and for the rooted one, whose image is right: a known limit.
#[test]
fn a_using_enum_in_a_lambda_of_a_type_is_refused() {
    let k = "template <class T> int k()";
    for (tag, holder) in [
        (
            "alias-template",
            format!("template <class T> using X = decltype(@); {k} {{ return X<T>()(); }}"),
        ),
        (
            "base",
            format!(
                "template <class T> struct X : decltype(@) {{ }}; {k} {{ return X<T>{{}}(); }}"
            ),
        ),
        (
            "field",
            format!(
                "template <class T> struct X {{ decltype(@) f; }}; {k} {{ return X<T>{{}}.f(); }}"
            ),
        ),
        (
            "parameter",
            format!(
                "struct X {{ int g(decltype(@) f) {{ return f(); }} }}; {k} {{ return X().g({{}}); }}"
            ),
        ),
        ("return", format!("inline decltype(@) g() {{ return {{}}; }} {k} {{ return g()(); }}")),
        (
            "argument",
            format!(
                "template <auto U> struct X {{ static int r() {{ return U(); }} }}; {k} {{ return X<@>::r(); }}"
            ),
        ),
    ] {
        for (side, operand) in [("found", "E"), ("rooted", "::E")] {
            let lambda = format!("[] {{ using enum {operand}; return int(a); }}");
            let user = holder.replace('@', &lambda);
            let user = format!("namespace legacy {{ {user} }}\n{MAIN}");
            let source = format!("#include \"dep/d.h\"\n{user}");
            let digest = || vec!["digest_unknown m.cpp:2".to_owned()];
            let causes = if tag == "alias-template" { unread(2) } else { digest() };
            for standard in ["c++20", "c++23"] {
                let at = format!("using-enum-lambda-{tag}-{side}-{standard}");
                assert_eq!(one_pass_refuses(&at, &source, IN_FRONT, standard), causes, "{at}");
            }
        }
    }
}

/// A lambda in an enumerator is in no stream that decides either. Its `using enum` has a
/// unit of its own beside the holder's (`digest-kinds.md` §11.12), and that is a finding.
#[test]
fn a_using_enum_in_a_lambda_of_an_enumerator_is_not_published() {
    for (side, operand) in [("found", "E"), ("rooted", "::E")] {
        let user = format!(
            "namespace legacy {{ template <class T> int k() \
             {{ enum Q {{ q = [] {{ using enum {operand}; return int(a); }}() }}; return q; }} }}\n\
             {MAIN}"
        );
        for standard in ["c++20", "c++23"] {
            let tag = format!("lambda-enumerator-{side}");
            let moves = publishes(&tag, "", IN_FRONT, &user, true, false, standard);
            assert_eq!(moves, side == "rooted", "{tag} {standard}");
        }
    }
}

/// What a dependency holds of `E` at the root and in the destination.
const IN_FRONT: &str = "enum class E { a = 7 };\nnamespace acme { enum class E { a = 50 }; }\n";

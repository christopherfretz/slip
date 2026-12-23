//! `using enum` compares by the enumeration it names and by what its
//! written qualifier holds (`spec/digest-kinds.md` §4.4 "Spellings", rule
//! 11): in templated and plain code, at namespace, class and block scope.

use super::{assert_verdict, groups, wp261_run};

const STDS: [&str; 2] = ["-std=c++20", "-std=c++23"];
const RULE: &str = "relocate legacy => :: acme";

/// The groups of `pre` against `post`, the same at both standards.
fn findings(name: &str, pre: &str, post: &str, dep: Option<&str>) -> Vec<(String, String)> {
    findings_under(RULE, name, pre, post, dep)
}

/// [`findings`] with a declaration of its own.
fn findings_under(
    declared: &str,
    name: &str,
    pre: &str,
    post: &str,
    dep: Option<&str>,
) -> Vec<(String, String)> {
    let include = if dep.is_some() { "#include \"d.h\"\n" } else { "" };
    let (pre, post) = (format!("{include}{pre}"), format!("{include}{post}"));
    let [a, b] = STDS.map(|std| {
        let at = format!("using-enum-{name}-{}", &std[8..]);
        let (out, report) =
            wp261_run(&at, &[("m.cpp", &pre, &post)], &[("m.cpp", std)], declared, dep);
        let found = groups(&report);
        assert_verdict(&out, &report, if found.is_empty() { "verified" } else { "not_verified" });
        found
    });
    assert_eq!(a, b, "{name}: C++20 and C++23 disagree");
    a
}

/// `pre` moved from `legacy` to `acme` by name alone verifies.
fn right(name: &str, pre: &str, dep: Option<&str>) {
    let found = findings(name, pre, &pre.replace("legacy", "acme"), dep);
    assert!(found.is_empty(), "{name}: {found:?}");
}

/// The image is refused by a definite row of the declaration that holds the
/// `using enum` (`f`, `S`, or the declaration itself), never by an
/// indeterminate one.
fn wrong(name: &str, pre: &str, post: &str, dep: Option<&str>) {
    let found = findings(name, pre, post, dep);
    let user = |at: &str| ["::f", "::S", "using_enum"].iter().any(|n| at.contains(n));
    // At namespace scope the declaration is a unit keyed by its enumeration:
    // another one is another unit.
    let rows: &[&str] =
        if name == "taken-namespace" { &["removed", "added"] } else { &["changed"] };
    for row in rows {
        assert!(found.iter().any(|(k, at)| k == row && user(at)), "{name}: {row}: {found:?}");
    }
    assert!(found.iter().all(|(kind, _)| !kind.contains("indeterminate")), "{name}: {found:?}");
}

/// The enumeration, reached by each written form.
const DECLS: &str = "namespace legacy { enum class E { a, b }; using A = E;\n\
    struct W { enum class M { a, b }; using A = M; }; template <int N> struct Q { enum class M { a, b }; };\n\
    inline namespace v { enum class I { a, b }; } namespace al = legacy; }\n";
const NAMES: [(&str, &str); 9] = [
    ("unqualified", "E"),
    ("alias", "A"),
    ("namespace", "legacy::E"),
    ("rooted", "::legacy::E"),
    ("inline", "legacy::I"),
    ("inline-named", "legacy::v::I"),
    ("class", "W::M"),
    ("class-alias", "::legacy::W::A"),
    ("specialisation", "Q<sizeof(int)>::M"),
];

#[test]
fn every_written_form_verifies_at_every_scope() {
    for (form, name) in NAMES {
        let ue = format!("using enum {name};");
        let body = format!(
            "{DECLS}namespace legacy {{\n\
             int plain() {{ {ue} return int(b); }}\n\
             template <class T> int templated() {{ {ue} return int(b); }}\n\
             template <class T> int lambda() {{ return [](auto) {{ {ue} return int(b); }}(1); }}\n\
             struct Cls {{ {ue} int f() {{ return int(b); }} }};\n\
             template <class T> struct Tpl {{ {ue} int f() {{ return int(b); }}\n\
             template <class U> int g() {{ {ue} return int(b); }} }};\n\
             template <class T> struct Out {{ template <class U> struct In {{\n\
             {ue} int h() {{ return int(b); }} }}; }};\n\
             namespace scope {{ {ue} inline int k() {{ return int(b); }} }}\n\
             inline int use() {{ return plain() + templated<int>() + lambda<int>() + Cls().f() +\n\
             Tpl<int>().f() + Tpl<int>().g<int>() + Out<int>::In<char>().h() + scope::k(); }}\n}}\n"
        );
        right(form, &body, None);
    }
}

/// A read-only dependency opens the destination with the same name.
const TAKEN: &str = "namespace acme { enum class E { b, a }; }\n";

#[test]
fn an_enumeration_of_the_destination_changes_every_scope() {
    // The moved user names the enumeration that stays in `legacy` before,
    // and the dependency's after.
    for (scope, open, close) in [
        ("block", "inline int f() { using enum E; return 0; }", ""),
        ("templated-block", "template <class T> int f() { using enum E; return 0; }", ""),
        ("generic-lambda", "inline auto f = [](auto) { using enum E; return 0; };", ""),
        ("class", "struct S { using enum E; };", ""),
        ("class-template", "template <class T> struct S { using enum E; };", ""),
        ("namespace", "using enum E;", ""),
    ] {
        let base = "enum class E { a, b };\n";
        let pre = format!("{base}namespace legacy {{ {open}{close} }}\n");
        let post = format!("{base}namespace acme {{ {open}{close} }}\n");
        wrong(&format!("taken-{scope}"), &pre, &post, Some(TAKEN));
        // The twin names the same enumeration on both sides.
        let twin = pre.replace("using enum E", "using enum ::E");
        right(&format!("taken-{scope}-twin"), &twin, Some(TAKEN));
    }
}

#[test]
fn a_qualifier_that_reaches_another_enumeration_changes() {
    let user = "template <class T> int f() { using enum q::E; return 0; }";
    // Through a namespace of the destination.
    let dep = "namespace acme { namespace q { enum class E { b, a }; } }\n";
    let base = "namespace q { enum class E { a, b }; }\n";
    let at = |ns: &str| format!("{base}namespace {ns} {{ {user} }}\n");
    wrong("qualifier-namespace", &at("legacy"), &at("acme"), Some(dep));
    // Through a using-directive of the qualifier's namespace.
    let through = "namespace x { enum class E { a, b }; } namespace y { enum class E { a, b }; }\n";
    let at = |ns: &str, to: &str| {
        format!("{through}namespace q {{ using namespace {to}; }}\nnamespace {ns} {{ {user} }}\n")
    };
    wrong("qualifier-directive", &at("legacy", "x"), &at("acme", "y"), None);
    right("qualifier-directive-twin", &at("legacy", "x"), None);
    // Through an inline namespace.
    let at = |ns: &str, a: &str, b: &str| {
        format!(
            "namespace q {{ {a}namespace v1 {{ enum class E {{ a, b }}; }}\n\
             {b}namespace v2 {{ enum class E {{ a, b }}; }} }}\nnamespace {ns} {{ {user} }}\n"
        )
    };
    wrong("qualifier-inline", &at("legacy", "inline ", ""), &at("acme", "", "inline "), None);
    right("qualifier-inline-twin", &at("legacy", "inline ", ""), None);
}

#[test]
fn a_retargeted_alias_changes_and_an_alias_of_the_same_enumeration_does_not() {
    let user = "template <class T> int f() { using enum A; return 0; }";
    let enums = "enum class E { a, b }; enum class F { a, b }; using A = E;\n";
    let at = |ns: &str| format!("{enums}namespace {ns} {{ {user} }}\n");
    wrong(
        "alias-retargeted",
        &at("legacy"),
        &at("acme"),
        Some("enum class F;\nnamespace acme { using A = F; }\n"),
    );
    right("alias-same", &at("legacy"), Some("enum class E;\nnamespace acme { using A = E; }\n"));
}

#[test]
fn an_enumerator_that_hides_a_name_changes_the_use() {
    // `c` is the global before and the destination's enumerator after.
    let base = "enum class E { a }; inline int c = 1;\n";
    let dep = "namespace acme { enum class E { c }; }\n";
    let user = "template <class T> int f() { using enum E; return int(c); }";
    let at = |ns: &str| format!("{base}namespace {ns} {{ {user} }}\n");
    wrong("hides", &at("legacy"), &at("acme"), Some(dep));
    // `a` is the enumerator before and hidden by nothing after: gone.
    let user = "template <class T> int f() { using enum E; return int(a); }";
    let base = "enum class E { a }; inline int a = 1;\n";
    let at = |ns: &str| format!("{base}namespace {ns} {{ {user} }}\n");
    wrong("hidden", &at("legacy"), &at("acme"), Some(dep));
}

/// The enumeration stays `Q<8>::E`; the operand of its qualifier finds
/// another function. Compared when the template is instantiated, as every
/// dependent lookup is.
#[test]
fn an_operand_of_the_qualifier_that_finds_another_function_changes() {
    let q = "template <unsigned long N> struct Q { enum class E { a }; };\nint hit(int);\n";
    let user =
        "template <class T> int f(T t) { using enum Q<sizeof(sizeof(hit(t)))>::E; return 0; }";
    let at =
        |ns: &str| format!("{q}namespace {ns} {{ {user} }}\nint u() {{ return {ns}::f(1); }}\n");
    wrong("operand", &at("legacy"), &at("acme"), Some("namespace acme { int hit(long); }\n"));
    right("operand-twin", &at("legacy"), None);
}

/// The user's `using enum` names the enumeration through an alias that would
/// name the destination's if it moved. An image that leaves the alias (declared
/// `kept`), and roots the name in the moved user, verifies: `migrate run` publishes
/// nothing for these programs because it pins the user with its alias
/// (`migrate_run`'s `using_enum::*_stays_with_it`), not because of the
/// comparison. The cure is WP-626. Without the rooted name the user has a
/// definite row.
#[test]
fn an_image_that_leaves_only_the_alias_verifies() {
    for (tag, dep, outside, alias, kept, name, rooted, lost) in [
        (
            "namespace-alias",
            "namespace acme { namespace q { enum class E { a = 50 }; } }\n",
            "namespace q { enum class E { a = 7 }; }\n",
            "namespace al = q;",
            "legacy::al",
            "al::E",
            "::q::E",
            "q::E",
        ),
        (
            "member-alias",
            "namespace acme { enum class E { a = 50 }; }\n",
            "enum class E { a = 7 };\n",
            "struct H { using A = E; };",
            "legacy::H",
            "H::A",
            "::legacy::H::A",
            "E",
        ),
        (
            "alias",
            "namespace acme { enum class E { a = 50 }; }\n",
            "enum class E { a = 7 };\n",
            "using A = E;",
            "legacy::A",
            "A",
            "::legacy::A",
            "E",
        ),
        (
            "derived-class",
            "namespace acme { struct B { enum class E { a = 50 }; }; }\n",
            "struct B { enum class E { a = 7 }; };\n",
            "struct W : B {};",
            "legacy::W",
            "W::E",
            "::legacy::W::E",
            "B::E",
        ),
        (
            "using-declaration",
            "namespace acme { namespace q { enum class E { a = 50 }; } }\n",
            "namespace q { enum class E { a = 7 }; }\n",
            "using q::E;",
            "legacy::<using q::E>\nkept legacy::<shadow q::E>",
            "E",
            "::legacy::E",
            "q::E",
        ),
    ] {
        let user = |name: &str| {
            format!("template <class T> int f() {{ using enum {name}; return int(a); }}")
        };
        let pre = format!(
            "{outside}namespace legacy {{ {alias} {} }}\nint u() {{ return legacy::f<int>(); }}\n",
            user(name)
        );
        let post = |name: &str| {
            format!(
                "{outside}namespace legacy {{ {alias} }}\nnamespace acme {{ {} }}\n\
                 int u() {{ return acme::f<int>(); }}\n",
                user(name)
            )
        };
        let declared = format!("{RULE}\nkept {kept}");
        let under = |at: &str, name| {
            findings_under(&declared, &format!("{at}-{tag}"), &pre, &post(name), Some(dep))
        };
        let found = under("left", rooted);
        assert!(found.is_empty(), "{tag}: {found:?}");
        let found = under("lost", lost);
        assert!(
            found.iter().any(|(k, at)| k == "changed" && at.contains("::f")),
            "{tag}: {found:?}"
        );
        assert!(found.iter().all(|(k, _)| !k.contains("indeterminate")), "{tag}: {found:?}");
    }
}

/// The same for a call that takes an enumerator: the image that leaves
/// `pick`, and roots it in the moved call, verifies. `migrate run` pins the
/// caller with it
/// (`using_enum::a_user_whose_call_takes_an_enumerator_stays_with_the_function`).
#[test]
fn an_image_that_leaves_only_the_called_function_verifies() {
    let dep = "namespace acme { template <class T> int pick(T, int) { return 50; } }\n";
    let pick = "template <class T> int pick(T, long) { return 7; }";
    let user = |callee: &str| {
        format!(
            "enum class E {{ a = 7 }}; \
             template <class T> int f() {{ using enum E; return {callee}(a, 0); }}"
        )
    };
    let pre = format!(
        "namespace legacy {{ {pick} {} }}\nint u() {{ return legacy::f<int>(); }}\n",
        user("pick")
    );
    let under = |at: &str, callee| {
        let post = format!(
            "namespace legacy {{ {pick} }}\nnamespace acme {{ {} }}\n\
             int u() {{ return acme::f<int>(); }}\n",
            user(callee)
        );
        findings_under(
            &format!("{RULE}\nkept template <class> int legacy::pick(type-parameter-0-0, long)"),
            at,
            &pre,
            &post,
            Some(dep),
        )
    };
    let found = under("call-left", "::legacy::pick");
    assert!(found.is_empty(), "{found:?}");
    let found = under("call-lost", "pick");
    assert!(found.iter().any(|(k, at)| k == "changed" && at.contains("::f")), "{found:?}");
    assert!(found.iter().all(|(k, _)| !k.contains("indeterminate")), "{found:?}");
}

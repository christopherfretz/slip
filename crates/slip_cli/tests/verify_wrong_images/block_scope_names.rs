//! A block-scope declaration that only makes names visible names an entity,
//! and its function's digest holds it (`spec/digest-kinds.md` §2.4,
//! `spec/verify.md` §4; WP-602). Where something is found through one, no
//! other finding reports it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;

use slip_model::json::{self, Value};

use super::{Run, case_scratch::Scratch, common, oracle, path_str, proc, run};

const MOVES: &str = "relocate llvm::sys => llvm :: msys\n";

/// Kinds of declaration: `@` is the namespace as written. The second text is
/// what a finding says the declaration refers to, after the namespace.
const KINDS: [(&str, &str, &str); 7] = [
    ("directive", "using namespace @;", ""),
    ("alias", "namespace A = @;", ""),
    ("function", "using @::f;", ""),
    ("variable", "using @::v;", "::v"),
    ("type", "using @::T;", "::T"),
    ("enumerator", "using @::E::a;", "::E::a"),
    ("enumeration", "using enum @::E;", "::E"),
];

/// Where the declaration stands: `$` is the function's name, `#` it.
const PLACES: [(&str, &str); 8] = [
    ("plain", "void $() { # }"),
    ("pattern", "template<class T> void $() { # }"),
    ("instantiated", "template<class T> void $() { # } template void $<int>();"),
    ("lambda", "void $() { auto l = [] { # }; l(); }"),
    ("generic", "void $() { auto l = [](auto) { # }; (void)l; }"),
    ("called", "void $() { auto l = [](auto) { # }; l(1); }"),
    ("discarded", "void $() { if constexpr (false) { # } }"),
    (
        "dropped",
        "template<class T> void $() { if constexpr (sizeof(T) == 1) { # } } template void $<int>();",
    ),
];

/// What `sys` declares, and beside the functions a `msys` of the same names.
const MEMBERS: &str = "int f(); int f(int); extern int v; struct T; enum class E { a };";

/// One function per kind and place, one per line: the functions' names and
/// the program, with the moved namespace `at` and written `spelled`.
///
/// `using enum` in a templated function is indeterminate for its qualifier
/// (§4.4 "Spellings", rule 11), whatever it names, so it is left out there.
fn program(at: &str, spelled: &str) -> (Vec<String>, String) {
    let mut names = Vec::new();
    let mut text = format!(
        "namespace llvm {{ namespace {at} {{ {MEMBERS} }} namespace w {{ namespace msys {{ {MEMBERS} }}\n"
    );
    for (kind, declaration, _) in KINDS {
        for (place, function) in PLACES {
            if kind == "enumeration" && !matches!(place, "plain" | "lambda" | "discarded") {
                continue;
            }
            let name = format!("{kind}_{place}");
            let declaration = declaration.replace('@', spelled);
            writeln!(text, "{}", function.replace('#', &declaration).replace('$', &name)).unwrap();
            names.push(name);
        }
    }
    text.push_str("} }\n");
    (names, text)
}

/// Both images compile, then `slip` judges the second.
pub(super) fn image(tag: &str, rule: &str, pre: &str, post: &str) -> (Run, Value) {
    let work = Scratch::from_root(common::work_root, &format!("block-scope-names-{tag}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    for (side, text) in [("pre", pre), ("post", post)] {
        fs::create_dir(work.join(side)).unwrap();
        let file = work.join(side).join("a.cpp");
        fs::write(&file, text).unwrap();
        let clang =
            oracle::oracle().compile().args(["-std=c++20", "-fsyntax-only"]).arg(&file).output();
        let clang = clang.unwrap();
        assert!(clang.status.success(), "{tag}: {}", String::from_utf8_lossy(&clang.stderr));
    }
    fs::write(work.join("rule"), rule).unwrap();
    let result = run(path_str(&work), &work);
    assert!(result.refused.is_empty() && result.declare_error.is_none(), "{tag}: {result:?}");
    let report = json::parse(&fs::read(work.join("rep.json")).unwrap()).unwrap();
    (result, report)
}

pub(super) fn accepted(tag: &str, rule: &str, pre: &str, post: &str) {
    let (result, _) = image(tag, rule, pre, post);
    assert!(result.accepted() && result.findings.is_empty(), "{tag}: {result:?}");
}

/// Rejected in both tiers, by exactly these findings.
fn rejected(tag: &str, rule: &str, pre: &str, post: &str, findings: &[(&str, &str)]) -> Value {
    let (result, report) = image(tag, rule, pre, post);
    assert_eq!(result.states, ["mismatch"], "{tag}: {result:?}");
    only(tag, &result, findings);
    report
}

fn only(tag: &str, result: &Run, findings: &[(&str, &str)]) {
    assert_eq!(result.tier, (0, 0), "{tag}: {result:?}");
    let seen: Vec<_> = result.findings.iter().map(|(k, n)| (k.as_str(), n.as_str())).collect();
    assert_eq!(seen, findings, "{tag}");
}

fn around(body: &str) -> String {
    format!(
        "namespace llvm {{ namespace sys {{ int f(); }} namespace w {{ int k();\nvoid g() {{ {body} }}\n}} }}\n"
    )
}

fn moved(body: &str) -> String {
    around(body).replacen("namespace sys", "namespace msys", 1)
}

#[test]
fn a_block_scope_declaration_that_names_another_entity_is_rejected() {
    let (names, pre) = program("sys", "sys");
    let (_, post) = program("msys", "msys");
    let (result, report) = image("wrong", MOVES, &pre, &post);
    assert_eq!(result.states, ["mismatch"], "{result:?}");
    assert_eq!(result.tier, (0, 0), "{result:?}");
    let mut changed = BTreeSet::new();
    let mut instances = BTreeSet::new();
    let mut sites = BTreeMap::new();
    for group in report.get("findings").unwrap().get("groups").unwrap().as_array().unwrap() {
        let text = |v: &Value, key: &str| v.get(key).unwrap().as_str().unwrap().to_owned();
        let (kind, full) = (text(group, "kind"), text(group, "name"));
        assert!(matches!(kind.as_str(), "changed" | "derived_changed"), "{group:?}");
        let name =
            names.iter().find(|n| full.contains(n.as_str())).unwrap_or_else(|| panic!("{full}"));
        if full.contains("<int>") {
            // An instantiation, beside the pattern it is made from.
            instances.insert(name.as_str());
            continue;
        }
        changed.insert(name.as_str());
        let ends = ["pre", "post"].map(|side| {
            let end = group.get("where").unwrap().get(side).unwrap();
            (end.get("line").unwrap().as_u64().unwrap(), text(end, "what"))
        });
        sites.insert(name.clone(), ends);
    }
    assert_eq!(changed, names.iter().map(String::as_str).collect());
    let made = |n: &&str| n.ends_with("_instantiated") || n.ends_with("_called");
    assert_eq!(instances, changed.iter().copied().filter(made).collect());
    // The finding stands at the declaration and says what it names.
    for (kind, _, member) in KINDS {
        let name = format!("{kind}_plain");
        let line = 2 + names.iter().position(|n| *n == name).unwrap() as u64;
        let what = |namespace: &str| match kind {
            // A set of overloads: no one entity to name.
            "function" => String::new(),
            _ => format!("refers to {namespace}{member}"),
        };
        assert_eq!(
            sites[&name],
            [(line, what("llvm::sys")), (line, what("llvm::w::msys"))],
            "{name}"
        );
    }
}

#[test]
fn a_block_scope_declaration_that_names_the_moved_entity_is_accepted() {
    let (_, pre) = program("sys", "sys");
    let (_, post) = program("msys", "llvm::msys");
    accepted("right", MOVES, &pre, &post);
}

#[test]
fn the_order_of_block_scope_directives_and_an_inline_child_are_compared() {
    let pre = around("using namespace llvm::sys; using namespace llvm::w;");
    let changed = [("changed", "llvm::w::g()")];
    let post = moved("using namespace llvm::w; using namespace llvm::msys;");
    rejected("swapped", MOVES, &pre, &post, &changed);
    accepted(
        "in-order",
        MOVES,
        &pre,
        &moved("using namespace llvm::msys; using namespace llvm::w;"),
    );

    let inline =
        |text: String| text.replacen("int f();", "int f(); inline namespace v1 { int i(); }", 1);
    let pre = inline(around("using namespace llvm::sys;"));
    let post = inline(moved("using namespace llvm::msys::v1;"));
    rejected("inline-child", MOVES, &pre, &post, &changed);
    let pre = inline(around("using namespace llvm::sys::v1;"));
    accepted("inline-same", MOVES, &pre, &post);
}

/// The entity counts, not the alias it is written through.
#[test]
fn a_block_scope_directive_through_an_alias_names_the_namespace() {
    let program = |at: &str, body: &str| {
        format!(
            "namespace llvm {{ namespace {at} {{ int f(); }} }}\nnamespace A = llvm::{at};\n\
             namespace llvm {{ namespace w {{\nvoid g() {{ {body} }}\n}} }}\n"
        )
    };
    let pre = program("sys", "using namespace A; namespace B = A;");
    let post = program("msys", "using namespace llvm::msys; namespace B = llvm::msys;");
    accepted("through-alias", MOVES, &pre, &post);
}

/// A using-declaration names a set: a new order of the overloads is the same
/// set, another overload is not.
#[test]
fn a_block_scope_using_declaration_names_a_set() {
    let of = |overloads: &str| around("using llvm::sys::f;").replacen("int f();", overloads, 1);
    let pre = of("int f(); int f(int);");
    accepted("set-order", "", &pre, &of("int f(int); int f();"));
    // `f(long)` is declared in both images, before or after the function.
    let late = "namespace llvm { namespace sys { int f(long); } }\n";
    let pre = format!("{}{late}", of("int f(); int f(int);"));
    let post = format!("{late}{}", of("int f(); int f(int);"));
    rejected("set-grows", "", &pre, &post, &[("changed", "llvm::w::g()")]);
}

/// A member using-declaration of a local class has shadow units, which
/// compare what it names; the function does not repeat it.
#[test]
fn a_using_declaration_in_a_local_class_is_compared() {
    let program = |at: &str, spelled: &str| {
        let base = "struct B { void m(); };";
        format!(
            "namespace llvm {{ namespace {at} {{ {base} }} namespace w {{ namespace msys {{ {base} }}\n\
             void g() {{ struct L : llvm::{at}::B, llvm::w::msys::B {{ using {spelled}::B::m; }}; }}\n}} }}\n"
        )
    };
    let pre = program("sys", "sys");
    let shadows = [
        ("removed", "llvm::w::g::L::<shadow llvm::sys::B::m()>"),
        ("added", "llvm::w::g::L::<shadow llvm::w::msys::B::m()>"),
    ];
    rejected("local-class", MOVES, &pre, &program("msys", "msys"), &shadows);
    accepted("local-class-right", MOVES, &pre, &program("msys", "llvm::msys"));
}

/// The limit of `spec/verify.md` §4: one namespace split in two is one entity
/// for a block-scope declaration, so either half is accepted when nothing is
/// found through it. A namespace-scope directive must name both.
#[test]
fn a_block_scope_directive_may_name_either_half_of_a_split_namespace() {
    let rule = "relocate llvm::sys => llvm :: msys\nkept llvm::sys::s()\n";
    let program = |split: bool, function: &str| {
        let sys = if split {
            "namespace msys { int f(); } namespace sys { int s(); }"
        } else {
            "namespace sys { int f(); int s(); }"
        };
        format!("namespace other {{ }}\nnamespace llvm {{ {sys} }}\n{function}\n")
    };
    for (kind, declaration) in [("directive", "using namespace @;"), ("alias", "namespace A = @;")]
    {
        let function =
            |namespace: &str| format!("void g() {{ {} }}", declaration.replace('@', namespace));
        let pre = program(false, &function("llvm::sys"));
        for half in ["llvm::sys", "llvm::msys"] {
            let tag = format!("split-{kind}-{}", half.rsplit(':').next().unwrap());
            accepted(&tag, rule, &pre, &program(true, &function(half)));
        }
        let tag = format!("split-{kind}-other");
        rejected(&tag, rule, &pre, &program(true, &function("other")), &[("changed", "g()")]);
    }
}

/// Clang's value of a program.
pub(super) fn value(tag: &str, text: &str) -> i32 {
    let dir = Scratch::from_root(common::work_root, &format!("block-scope-value-{tag}")).unwrap();
    let (file, program) = (dir.join("a.cpp"), dir.join("a"));
    fs::write(&file, text).unwrap();
    let clang =
        oracle::oracle().link().arg("-std=c++20").arg(&file).arg("-o").arg(&program).output();
    let clang = clang.unwrap();
    assert!(clang.status.success(), "{tag}: {}", String::from_utf8_lossy(&clang.stderr));
    proc::program(&program).status().unwrap().code().unwrap()
}

/// One program with its wrong and its right image. `sys` is found through a
/// directive or lexically (`lexical`); `#` is the namespace the directive names.
fn images(lexical: bool, head: &str, inner: &str, call: &str) -> [String; 3] {
    [("sys", "sys"), ("msys", "msys"), ("msys", "llvm::msys")].map(|(at, named)| {
        let inner = inner.replace('#', named).replace('@', at);
        let head = head.replace('@', at);
        if lexical {
            format!(
                "{head}\nnamespace llvm {{ namespace w {{\n{inner}\n}} }}\nint main() {{ return llvm::w::{call}; }}\n"
            )
        } else {
            format!(
                "{head} using namespace llvm;\nnamespace w {{\n{inner}\n}}\nint main() {{ return w::{call}; }}\n"
            )
        }
    })
}

/// `operator==` of a defaulted comparison is found through the directive
/// alone, and no other finding reports that it changed. The wrong image
/// returns 50, the right one 7.
#[test]
fn a_directive_that_rebinds_a_defaulted_comparison_is_rejected() {
    let head = "struct E { int v; }; namespace llvm { namespace @ { \
                inline bool operator==(E, E) { return true; } inline int f() { return 7; } } }";
    let other = "namespace msys { inline bool operator==(E, E) { return false; } }";
    let body = "using namespace #; struct L { E e; bool operator==(const L&) const = default; }; \
                return L{} == L{} ? 7 : 50;";
    for (tag, function, call, unit) in [
        ("function", "int g() { ! }", "g()", "g()"),
        ("member", "struct S { int g() { ! } int k = 0; };", "S{}.g()", "S::g()"),
        ("lambda", "int g() { return [] { ! }(); }", "g()", "g()"),
        ("qualified", "int g() { (void)llvm::@::f(); ! }", "g()", "g()"),
    ] {
        for lexical in [false, true] {
            let tag = format!("eq-{tag}-{lexical}");
            let inner = format!("{other}\n{}", function.replace('!', body));
            let [pre, wrong, right] = images(lexical, head, &inner, call);
            assert_eq!([&pre, &wrong, &right].map(|t| value(&tag, t)), [7, 50, 7], "{tag}");
            let w = if lexical { "llvm::w" } else { "w" };
            let unit = format!("{w}::{unit}");
            let report = rejected(&tag, MOVES, &pre, &wrong, &[("changed", &unit)]);
            names(&report, &tag, ["llvm::sys", &format!("{w}::msys")]);
            accepted(&format!("{tag}-right"), MOVES, &pre, &right);
        }
    }
}

/// What the only finding says the directive refers to, before and after.
fn names(report: &Value, tag: &str, namespaces: [&str; 2]) {
    let groups = report.get("findings").unwrap().get("groups").unwrap().as_array().unwrap();
    for (side, namespace) in ["pre", "post"].into_iter().zip(namespaces) {
        let end = groups[0].get("where").unwrap().get(side).unwrap();
        let what = end.get("what").unwrap().as_str().unwrap();
        assert_eq!(what, format!("refers to {namespace}"), "{tag} {side}");
    }
}

/// The same directive with nothing found through it.
#[test]
fn a_directive_that_names_another_namespace_is_rejected_with_nothing_found_through_it() {
    let head = "namespace llvm { namespace @ { inline int f() { return 7; } } }";
    let inner = "namespace msys { } int g() { using namespace #; return llvm::@::f(); }";
    for lexical in [false, true] {
        let tag = format!("nominee-{lexical}");
        let [pre, wrong, right] = images(lexical, head, inner, "g()");
        let w = if lexical { "llvm::w" } else { "w" };
        let report = rejected(&tag, MOVES, &pre, &wrong, &[("changed", &format!("{w}::g()"))]);
        names(&report, &tag, ["llvm::sys", &format!("{w}::msys")]);
        accepted(&format!("{tag}-right"), MOVES, &pre, &right);
    }
}

/// A KNOWN WRONG RESULT, not wanted behaviour (`spec/verify.md` §8, WP-602;
/// WP-607 is to cure it). Either half of a split namespace is accepted, and
/// no finding says which operator a local class's defaulted comparison picks.
/// So the image that names the wrong half and returns 50 verifies. The
/// control writes the comparison by hand.
#[test]
fn known_wrong_a_split_namespace_can_rebind_a_defaulted_comparison() {
    let rule = "relocate llvm::sys => llvm :: msys\nkept llvm::sys::s()\n";
    let program = |sys: &str, half: &str, comparison: &str| {
        format!(
            "struct E {{ int v; }};\n\
             namespace fb {{ template<class T> bool operator==(const T&, const T&) {{ return false; }} }}\n\
             namespace llvm {{ {sys} }}\n\
             int g() {{ using namespace fb; using namespace llvm::{half};\n\
             struct L {{ E e; {comparison} }}; return L{{}} == L{{}} ? 7 : 50; }}\n\
             int main() {{ return g(); }}\n"
        )
    };
    let whole = "namespace sys { inline bool operator==(E, E) { return true; } int s(); }";
    let split = "namespace msys { inline bool operator==(E, E) { return true; } } \
                 namespace sys { int s(); }";
    let defaulted = "bool operator==(const L&) const = default;";
    let by_hand = "bool operator==(const L& o) const { return e == o.e; }";
    for (tag, comparison) in [("defaulted", defaulted), ("by-hand", by_hand)] {
        let tag = format!("split-eq-{tag}");
        let pre = program(whole, "sys", comparison);
        let (wrong, right) =
            (program(split, "sys", comparison), program(split, "msys", comparison));
        assert_eq!([&pre, &wrong, &right].map(|t| value(&tag, t)), [7, 50, 7], "{tag}");
        accepted(&format!("{tag}-right"), rule, &pre, &right);
        if comparison == defaulted {
            accepted(&format!("{tag}-wrong"), rule, &pre, &wrong);
        } else {
            rejected(&format!("{tag}-wrong"), rule, &pre, &wrong, &[("changed", "g()")]);
        }
    }
}

/// An array bound that is no constant expression makes its function
/// indeterminate (`digest-kinds.md`, `VariableArray`). Verify accepts neither
/// the image that rebinds `operator+` nor the right one: it cannot tell them
/// apart, with or without the directive's nominee.
#[test]
fn a_directive_that_rebinds_an_array_bound_is_not_accepted() {
    let head = "enum U { u0, u1 }; namespace llvm { namespace @ { \
                inline int operator+(U, U) { return 7; } } }";
    let inner = "namespace msys { }\n\
                 int g() { using namespace #; return sizeof(char[u0 + u0 + 1]) == 8 ? 7 : 50; }";
    for lexical in [false, true] {
        let tag = format!("bound-{lexical}");
        let [pre, wrong, right] = images(lexical, head, inner, "g()");
        assert_eq!([&pre, &wrong, &right].map(|t| value(&tag, t)), [7, 50, 7], "{tag}");
        let g = if lexical { "llvm::w::g()" } else { "w::g()" };
        let operands = format!("{g}::<operands>");
        let findings = [("indeterminate", g), ("derived_indeterminate", operands.as_str())];
        for (side, post) in [("wrong", &wrong), ("right", &right)] {
            let tag = format!("{tag}-{side}");
            let (result, _) = image(&tag, MOVES, &pre, post);
            assert_eq!(result.states, ["indeterminate_only", "mismatch"], "{tag}: {result:?}");
            only(&tag, &result, &findings);
        }
    }
}

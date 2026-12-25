//! A block-scope declaration that only makes names visible names an entity,
//! and its function's digest holds it (`spec/digest-kinds.md` §2.4,
//! `spec/verify.md` §4; WP-602). Where something is found through one, no
//! other finding reports it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;

use slip_model::json::{self, Value};

use super::{Run, case_scratch::Scratch, common, oracle, path_str, proc, run};

#[path = "../common/block_scope_closures.rs"]
mod closures;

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
fn program(at: &str, spelled: &str) -> (Vec<String>, String) {
    let mut names = Vec::new();
    let mut text = format!(
        "namespace llvm {{ namespace {at} {{ {MEMBERS} }} namespace w {{ namespace msys {{ {MEMBERS} }}\n"
    );
    for (kind, declaration, _) in KINDS {
        for (place, function) in PLACES {
            let name = format!("{kind}_{place}");
            let declaration = declaration.replace('@', spelled);
            writeln!(text, "{}", function.replace('#', &declaration).replace('$', &name)).unwrap();
            names.push(name);
        }
    }
    text.push_str("} }\n");
    (names, text)
}

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// The standards of program `i` of a test with many programs: C++23 is for the
/// first one alone.
fn first_at_23<'a>(i: usize, standards: &'a [&'a str]) -> impl Iterator<Item = &'a str> {
    standards.iter().copied().filter(move |standard| i == 0 || *standard != "c++23")
}

/// How a program is compiled: its standard, and what the read-only header
/// `dep.h` of a dependency holds, if there is one.
#[derive(Clone, Copy)]
struct In<'a> {
    standard: &'a str,
    dep: &'a str,
}

const CXX20: In<'static> = In { standard: "c++20", dep: "" };

impl In<'_> {
    /// Both images compile, then `slip` judges the second.
    fn image(self, tag: &str, rule: &str, pre: &str, post: &str) -> (Run, Value) {
        let tag = &format!("{tag}-{}", self.standard);
        let work = Scratch::from_root(common::work_root, &format!("block-scope-names-{tag}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        for (side, text) in [("pre", pre), ("post", post)] {
            fs::create_dir(work.join(side)).unwrap();
            let file = work.join(side).join("a.cpp");
            fs::write(&file, text).unwrap();
            let mut clang = oracle::oracle().compile();
            clang.arg(format!("-std={}", self.standard)).arg("-fsyntax-only").arg(&file);
            if !self.dep.is_empty() {
                let dep = work.join(side).join("dep");
                fs::create_dir(&dep).unwrap();
                fs::write(dep.join("dep.h"), format!("#pragma once\n{}\n", self.dep)).unwrap();
                clang.arg("-I").arg(&dep);
            }
            let clang = clang.output().unwrap();
            assert!(clang.status.success(), "{tag}: {}", String::from_utf8_lossy(&clang.stderr));
        }
        fs::write(work.join("rule"), rule).unwrap();
        fs::write(work.join("std"), self.standard).unwrap();
        let result = run(path_str(&work), &work);
        assert!(result.refused.is_empty() && result.declare_error.is_none(), "{tag}: {result:?}");
        let report = json::parse(&fs::read(work.join("rep.json")).unwrap()).unwrap();
        (result, report)
    }

    fn accepted(self, tag: &str, rule: &str, pre: &str, post: &str) {
        let (result, _) = self.image(tag, rule, pre, post);
        assert!(
            result.accepted() && result.findings.is_empty(),
            "{tag} {}: {result:?}",
            self.standard
        );
    }

    /// Rejected in both tiers, by exactly these findings.
    fn rejected(
        self,
        tag: &str,
        rule: &str,
        pre: &str,
        post: &str,
        findings: &[(&str, &str)],
    ) -> Value {
        let (result, report) = self.image(tag, rule, pre, post);
        assert_eq!(result.states, ["mismatch"], "{tag} {}: {result:?}", self.standard);
        only(tag, &result, findings);
        report
    }

    /// Clang's value of a program.
    fn value(self, tag: &str, text: &str) -> i32 {
        let dir =
            Scratch::from_root(common::work_root, &format!("block-scope-value-{tag}")).unwrap();
        let (file, program) = (dir.join("a.cpp"), dir.join("a"));
        fs::write(&file, text).unwrap();
        fs::write(dir.join("dep.h"), format!("#pragma once\n{}\n", self.dep)).unwrap();
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={}", self.standard)).arg("-I").arg(&*dir).arg(&file);
        let clang = clang.arg("-o").arg(&program).output().unwrap();
        assert!(clang.status.success(), "{tag}: {}", String::from_utf8_lossy(&clang.stderr));
        proc::program(&program).status().unwrap().code().unwrap()
    }
}

fn image(tag: &str, rule: &str, pre: &str, post: &str) -> (Run, Value) {
    CXX20.image(tag, rule, pre, post)
}

fn accepted(tag: &str, rule: &str, pre: &str, post: &str) {
    CXX20.accepted(tag, rule, pre, post);
}

fn rejected(tag: &str, rule: &str, pre: &str, post: &str, findings: &[(&str, &str)]) -> Value {
    CXX20.rejected(tag, rule, pre, post, findings)
}

fn value(tag: &str, text: &str) -> i32 {
    CXX20.value(tag, text)
}

/// The findings that say something is another, in place or gone.
fn definite(result: &Run) -> Vec<(&str, &str)> {
    let of = |k: &str| matches!(k, "changed" | "removed" | "added");
    result.findings.iter().filter(|(k, _)| of(k)).map(|(k, n)| (k.as_str(), n.as_str())).collect()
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
    // A directive and an alias have a unit beside the pattern alone (WP-613).
    let made = |n: &&str| {
        (n.ends_with("_instantiated") || n.ends_with("_called"))
            && !n.starts_with("directive_")
            && !n.starts_with("alias_")
    };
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
    let changed = [
        ("changed", "llvm::w::g()::<using_directive 0>"),
        ("changed", "llvm::w::g()::<using_directive 1>"),
    ];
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
    rejected("inline-child", MOVES, &pre, &post, &changed[..1]);
    let pre = inline(around("using namespace llvm::sys::v1;"));
    accepted("inline-same", MOVES, &pre, &post);
}

/// A `using enum` does not make a templated function indeterminate, so what the
/// directive beside it names is the one finding.
#[test]
fn a_block_scope_declaration_beside_a_using_enum_in_a_template_is_the_one_finding() {
    let program = |at: &str, named: &str| {
        format!(
            "namespace llvm {{ namespace {at} {{ {MEMBERS} }} namespace w {{ \
             namespace msys {{ {MEMBERS} }} enum class Z {{ z }};\n\
             template<class T> void g() {{ using enum Z; using namespace {named}; }}\n}} }}\n"
        )
    };
    let pre = program("sys", "sys");
    for standard in ["c++20", "c++23"] {
        let of = In { standard, ..CXX20 };
        let changed = [("changed", "template <class> void llvm::w::g()::<using_directive 0>")];
        of.rejected("beside-enum", MOVES, &pre, &program("msys", "msys"), &changed);
        of.accepted("beside-enum-right", MOVES, &pre, &program("msys", "llvm::msys"));
    }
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
    // An alias of an alias: only `A` is written anew.
    let same = |at| program(at, "using namespace A; namespace B = A; namespace C = B;");
    for standard in STANDARDS {
        let of = In { standard, ..CXX20 };
        of.accepted("alias-of-alias", MOVES, &same("sys"), &same("msys"));
        // The same text, and `A` is an alias of another namespace.
        let wrong = same("msys").replace("A = llvm::msys;", "A = other;");
        let pre = format!("namespace other {{ }}\n{}", same("sys"));
        let wrong = format!("namespace other {{ }}\n{wrong}");
        for (kind, text) in [("directive", "using namespace A;"), ("alias", "namespace B = A;")] {
            let only =
                |t: &str| t.replace("using namespace A; namespace B = A; namespace C = B;", text);
            let unit = format!(
                "llvm::w::g()::<{}>",
                if kind == "alias" { "namespace_alias 0" } else { "using_directive 0" }
            );
            let changed = [("changed", "A"), ("changed", unit.as_str())];
            of.rejected(
                &format!("alias-retargeted-{kind}"),
                MOVES,
                &only(&pre),
                &only(&wrong),
                &changed,
            );
        }
    }
}

/// An alias left at the old namespace names either half of a split one. What
/// is found through it is compared where it is used.
#[test]
fn a_use_of_an_alias_left_at_a_split_namespace_is_compared() {
    let program = |llvm: &str, named: &str| {
        format!(
            "namespace llvm {{ {llvm} }}\n\
             int g() {{ namespace A = llvm::{named}; return A::f(1); }}\nint main() {{ return g(); }}\n"
        )
    };
    let rule = "relocate llvm::sys => llvm :: msys\nkept llvm::sys::s(int)\n";
    let (f, s) = ("inline int f(int) { return 7; }", "inline int s(int) { return 1; }");
    let pre = program(&format!("namespace sys {{ {f} {s} }}"), "sys");
    let halves = |more: &str| format!("namespace msys {{ {f} }} namespace sys {{ {s} {more} }}");
    let wrong = program(&halves("inline int f(long) { return 50; }"), "sys");
    let right = program(&halves(""), "msys");
    for standard in STANDARDS {
        let of = In { standard, ..CXX20 };
        assert_eq!([&pre, &wrong, &right].map(|t| of.value("alias-use", t)), [7, 50, 7]);
        of.accepted("alias-use-right", rule, &pre, &right);
        let (result, _) = of.image("alias-use", rule, &pre, &wrong);
        assert_eq!(definite(&result), [("changed", "g()"), ("added", "llvm::sys::f(long)")]);
    }
}

/// `E`, and a template `operator==` that is picked when no other is found.
const FALLBACK: &str = "struct E { int v; }; namespace fb { \
                        template<class T> bool operator==(const T&, const T&) { return false; } }";
const EQUAL: &str = "inline bool operator==(E, E) { return true; }";

/// `g` returns 7 where the comparison of `L` finds [`EQUAL`] through
/// `declaration`, else 50.
fn compares(namespaces: &str, declaration: &str, comparison: &str) -> String {
    format!(
        "{namespaces}\nint g() {{ using namespace fb; {declaration}\n\
         struct L {{ E e; {comparison} }}; return L{{}} == L{{}} ? 7 : 50; }}\n\
         int main() {{ return g(); }}\n"
    )
}

const DEFAULTED: &str = "bool operator==(const L&) const = default;";

/// The unit of that comparison's body, which has the operator that it picks
/// (WP-611).
const PICKED: (&str, &str) =
    ("derived_changed", "g()::local(0)::operator==(const L &) const::<definition>");

/// The kind of the declaration counts: an alias makes nothing visible.
#[test]
fn a_directive_that_becomes_an_alias_is_rejected() {
    let program = |at: &str, declaration: &str| {
        let namespaces = format!("{FALLBACK} namespace llvm {{ namespace {at} {{ {EQUAL} }} }}");
        compares(&namespaces, declaration, DEFAULTED)
    };
    let pre = program("sys", "using namespace llvm::sys;");
    let post = program("msys", "namespace A = llvm::msys;");
    for standard in ["c++20", "c++23"] {
        let of = In { standard, ..CXX20 };
        assert_eq!([&pre, &post].map(|t| of.value("kind", t)), [7, 50]);
        let nominee = ("changed", "g()::<using_directive 1>");
        of.rejected("kind", MOVES, &pre, &post, &[nominee, PICKED]);
    }
    // In either direction and without a rule, with nothing found through it.
    for (tag, function, name) in [
        ("plain", "void g() { # }", "g()"),
        ("pattern", "template<class T> void g() { # }", "template <class> void g()"),
    ] {
        let [directive, alias] =
            ["using namespace llvm::sys;", "namespace A = llvm::sys;"].map(|d| {
                format!(
                    "namespace llvm {{ namespace sys {{ int f(); }} }}\n{}\n",
                    function.replace('#', d)
                )
            });
        for standard in STANDARDS {
            let of = In { standard, ..CXX20 };
            let tag = format!("kind-{tag}");
            let [directive_at, alias_at] =
                ["using_directive", "namespace_alias"].map(|kind| format!("{name}::<{kind} 0>"));
            of.rejected(&tag, "", &directive, &alias, &[("changed", &directive_at)]);
            of.rejected(&format!("{tag}-back"), "", &alias, &directive, &[("changed", &alias_at)]);
        }
    }
}

/// A using-declaration with a dependent qualifier brings in nothing until it
/// is instantiated; its qualifier and name are compared as written.
#[test]
fn a_dependent_using_declaration_that_names_another_template_is_rejected() {
    let members = "template<class U> struct X { enum class E { a, b }; }; \
                   template<class U> struct B { void m(); };";
    let enumerator = "using #::X<T>::E::a;";
    for (tag, first, function) in [
        // `using` of an enumerator is C++20's.
        ("pattern", 1, format!("template<class T> void g() {{ {enumerator} }}")),
        ("generic", 1, format!("template<class T> void g() {{ [](auto) {{ {enumerator} }}; }}")),
        (
            "discarded",
            1,
            format!(
                "template<class T> void g() {{ if constexpr (sizeof(T) == 1) {{ {enumerator} }} }} \
                 template void g<int>();"
            ),
        ),
        (
            "local-class",
            0,
            "template<class T> void g() { struct L : llvm::@::B<T>, llvm::w::msys::B<T> { \
             using #::B<T>::m; }; }"
                .to_owned(),
        ),
    ] {
        let program = |at: &str, named: &str| {
            format!(
                "namespace llvm {{ namespace {at} {{ {members} }} namespace w {{ \
                 namespace msys {{ {members} }}\n{}\n}} }}\n",
                function.replace('@', at).replace('#', named)
            )
        };
        let tag = format!("dependent-{tag}");
        let (pre, right) = (program("sys", "sys"), program("msys", "llvm::msys"));
        let changed = [("changed", "template <class> void llvm::w::g()")];
        for standard in &STANDARDS[first..] {
            let of = In { standard, ..CXX20 };
            of.accepted(&format!("{tag}-right"), MOVES, &pre, &right);
            of.rejected(&tag, MOVES, &pre, &program("msys", "msys"), &changed);
            if first == 1 {
                let other = right.replace("::E::a;", "::E::b;");
                of.rejected(&format!("{tag}-name"), MOVES, &pre, &other, &changed);
            }
        }
    }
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

/// A member using-declaration of a local class that stands in a function has
/// shadow units, which compare what it names; the function does not repeat it.
/// In a lambda it has none: only what a defaulted comparison finds is compared
/// (`a_member_using_declaration_in_a_lambda_that_changes_a_defaulted_comparison_is_rejected`).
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

/// KNOWN WRONG RESULTS of verify, not wanted behaviour (`spec/verify.md` §8,
/// WP-602). The directive stands in a closure that only a type at namespace
/// scope holds, or the base or a member of a local class, or in one of two
/// assertions that have one key. The wrong image has no finding on the
/// directive, and none that is `changed`. It is not verified, but neither is
/// the right one, and the `indeterminate` findings of both are the same.
/// Whether a run publishes it is a question of its gates and no finding of the
/// change. The first program runs at C++23 too.
#[test]
fn known_wrong_a_directive_in_some_closures_is_not_told_from_the_right_one() {
    let [equal, other_lambda, other_text] = closures::assertions();
    let mut programs = closures::of_a_type();
    programs.extend(closures::measured());
    programs.extend([closures::of_a_parameter(), equal, other_lambda]);
    assert_eq!(programs.len(), 18);
    let judged = |of: In<'_>, program: &closures::Program, side: &str, named: &str, value: i32| {
        let tag = format!("{}-{side}", program.tag);
        let post = program.directive(named).replacen("namespace sys {", "namespace msys {", 1);
        assert_eq!([&program.text, &post].map(|t| of.value(&tag, t)), [7, value], "{tag}");
        let (result, _) = of.image(&tag, MOVES, &program.text, &post);
        assert_eq!(result.verdict, "not_verified", "{tag}: {result:?}");
        assert_eq!(result.tier, (0, 0), "{tag}: {result:?}");
        result
    };
    for (i, program) in programs.iter().enumerate() {
        for standard in first_at_23(i, program.standards) {
            let of = In { standard, ..CXX20 };
            let right = judged(of, program, "right", "llvm::msys", 7);
            let mut wrong = judged(of, program, "wrong", "msys", program.wrong);
            let operands = ("derived_changed".to_owned(), "llvm::w::<operands>".to_owned());
            let before = wrong.findings.len();
            wrong.findings.retain(|f| *f != operands);
            assert_eq!(before - wrong.findings.len(), usize::from(program.operands), "{wrong:?}");
            assert_eq!(wrong.findings, right.findings, "{}", program.tag);
            assert!(!right.findings.is_empty(), "{}", program.tag);
            let open = |k: &str| matches!(k, "indeterminate" | "derived_indeterminate");
            assert!(right.findings.iter().all(|(k, _)| open(k)), "{right:?}");
        }
    }
    // An assertion whose text differs outside the lambda has its own key.
    for standard in first_at_23(1, other_text.standards) {
        let of = In { standard, ..CXX20 };
        assert!(definite(&judged(of, &other_text, "right", "llvm::msys", 7)).is_empty());
        let wrong = judged(of, &other_text, "wrong", "msys", 7);
        let nominee = ("changed", "llvm::w::<static_assert>::<using_directive 0>");
        assert_eq!(definite(&wrong), [nominee, nominee], "{wrong:?}");
    }
}

/// In a lambda the shadows of a local class's member using-declaration are no
/// units, and nothing else writes what the declaration names (`spec/verify.md`
/// §8, WP-602). An image where it names the other base is `verified` while
/// nothing uses it, and does the same. Where a defaulted comparison uses it,
/// the image returns 50, and the unit of the comparison's body says so
/// (WP-611). No namespace is split here. The values are Clang's: GCC finds the
/// comparison ambiguous, and refuses a class in a `decltype`.
#[test]
fn a_member_using_declaration_in_a_lambda_that_changes_a_defaulted_comparison_is_rejected() {
    let program = |at: &str, named: &str, place: &str, compares: bool| {
        let base = |equal: &str| {
            format!("struct B {{ bool operator==(const B&) const {{ return {equal}; }} }};")
        };
        let body = if compares {
            "struct M { L l; bool operator==(const M&) const = default; }; \
             M m{}; return m == m ? 7 : 50;"
        } else {
            "return 7;"
        };
        let lambda = format!(
            "[] {{ struct L : llvm::{at}::B, llvm::w::msys::B {{ using {named}::B::operator==; }}; \
             {body} }}"
        );
        format!(
            "namespace llvm {{ namespace {at} {{ {} }} namespace w {{ namespace msys {{ {} }}\n\
             {} }} }}\nint main() {{ return llvm::w::g(); }}\n",
            base("true"),
            base("false"),
            place.replace('#', &lambda)
        )
    };
    let member = "struct S { int m() { return #(); } }; inline int g() { return S{}.m(); }";
    for (tag, first, unit, place) in [
        ("function", 0, "g()", "inline int g() { return #(); }"),
        ("member", 0, "S::m()", member),
        ("variable", 0, "v", "inline int v = #(); inline int g() { return v; }"),
        // A lambda in an unevaluated operand is C++20's.
        ("alias", 1, "A", "using A = decltype(#); inline int g() { return A{}(); }"),
    ] {
        let lambda = format!("llvm::w::{unit}::local(0)::operator()()");
        let class = lambda.strip_suffix("()").unwrap();
        let picked =
            format!("{lambda} const::local(1)::operator==(const {class}::M &) const::<definition>");
        for (compares, after) in [(true, 50), (false, 7)] {
            let pre = program("sys", "sys", place, compares);
            let right = program("msys", "llvm::msys", place, compares);
            let wrong = program("msys", "msys", place, compares);
            let tag = format!("member-in-lambda-{tag}-{compares}");
            // A defaulted comparison is C++20's too.
            for standard in &STANDARDS[if compares { 1 } else { first }..] {
                let of = In { standard, ..CXX20 };
                let values = [&pre, &right, &wrong].map(|t| of.value(&tag, t));
                assert_eq!(values, [7, 7, after], "{tag}");
                of.accepted(&format!("{tag}-right"), MOVES, &pre, &right);
                if compares {
                    let row = ("derived_changed", picked.as_str());
                    of.rejected(&tag, MOVES, &pre, &wrong, &[row]);
                } else {
                    of.accepted(&tag, MOVES, &pre, &wrong);
                }
            }
        }
    }
}

/// What a dependent qualifier holds beyond its entity, here an alias
/// template, is not written a second time with the nominee. It has no record
/// there: a right image would be indeterminate, and a wrong one would lose its
/// finding.
#[test]
fn an_alias_in_a_dependent_qualifier_leaves_the_nominee_determinate() {
    let program = |at: &str, named: &str, bound: &str| {
        let members = "template<class T> struct Y { }; template<class T> using Z = Y<T>; \
                       template<class T, int> struct V { static constexpr int m = 1; };";
        format!(
            "namespace llvm {{ namespace {at} {{ {members} }}\n\
             namespace w {{ namespace msys {{ {members} }}\n\
             template<class T> void g(int n) {{ {bound} using {named}::V<T, sizeof({named}::Z<int>)>::m; }}\n\
             }} }}\n"
        )
    };
    let g = "template <class> void llvm::w::g(int)";
    let nominee = format!("{g}::<using_declaration 0>");
    for standard in STANDARDS {
        let of = In { standard, ..CXX20 };
        for (tag, bound, finding) in
            [("alone", "", g), ("beside-array", "int a[n];", nominee.as_str())]
        {
            let tag = format!("dependent-alias-{tag}");
            let pre = program("sys", "sys", bound);
            for (side, named, want) in
                [("right", "llvm::msys", None), ("wrong", "msys", Some(("changed", finding)))]
            {
                let post = program("msys", named, bound);
                let (result, _) = of.image(&format!("{tag}-{side}"), MOVES, &pre, &post);
                assert_eq!(definite(&result), Vec::from_iter(want), "{tag} {side}: {result:?}");
                // Beside the array the function is indeterminate on its own.
                let open = result.findings.iter().any(|(_, name)| *name == nominee);
                assert_eq!(open, side == "wrong" && !bound.is_empty(), "{tag} {side}: {result:?}");
                if bound.is_empty() {
                    assert_eq!(result.accepted(), side == "right", "{tag} {side}: {result:?}");
                }
            }
        }
    }
}

/// A function declared in a block can have a default argument with a closure.
/// The closure belongs to that function, and the numbering of the enclosing one
/// does not have it, so the enclosing function is indeterminate, also in the
/// right image. The directive has a finding in the units of both.
#[test]
fn a_directive_in_a_default_argument_of_a_block_scope_function_is_compared() {
    let program = |at: &str, named: &str| {
        format!(
            "namespace llvm {{ namespace {at} {{ int f(); }}\nnamespace w {{ namespace msys {{ int f(); }}\n\
             void g() {{ void t(int a = [] {{ using namespace {named}; return 1; }}()); t(); }}\n}} }}\n"
        )
    };
    let pre = program("sys", "sys");
    for standard in STANDARDS {
        let of = In { standard, ..CXX20 };
        let tag = "block-default-argument";
        let (right, _) =
            of.image(&format!("{tag}-right"), MOVES, &pre, &program("msys", "llvm::msys"));
        only(tag, &right, &[("indeterminate", "llvm::w::g()")]);
        let (wrong, _) = of.image(tag, MOVES, &pre, &program("msys", "msys"));
        let rows = [
            ("changed", "llvm::w::g()::<using_directive 0>"),
            ("changed", "t(int)::<using_directive 0>"),
            ("indeterminate", "llvm::w::g()"),
        ];
        only(tag, &wrong, &rows);
    }
}

/// A loss (`spec/verify.md` §8, WP-602): a dependent qualifier is written, and
/// the function's numbering does not find a closure in it. So the function is
/// indeterminate and the right image is not verified. Before WP-602 the right
/// image was verified, and so was the wrong one.
#[test]
fn a_lambda_in_a_dependent_qualifier_leaves_the_function_indeterminate() {
    const MEMBERS: &str = "template<class T, int> struct V { static constexpr int m = 1; };";
    let program = |at: &str, named: &str| {
        format!(
            "namespace llvm {{ namespace {at} {{ {MEMBERS} }}\n\
             namespace w {{ namespace msys {{ {MEMBERS} }}\n\
             template<class T> void g() {{ using {named}::V<T, [] {{ return 1; }}()>::m; }}\n}} }}\n"
        )
    };
    let g = "template <class> void llvm::w::g()";
    let nominee = format!("{g}::<using_declaration 0>");
    let rows = [("indeterminate", g), ("indeterminate", nominee.as_str())];
    let pre = program("sys", "sys");
    // A lambda in a template argument is C++20's.
    for standard in ["c++20", "c++23"] {
        let of = In { standard, ..CXX20 };
        for (side, named) in [("right", "llvm::msys"), ("wrong", "msys")] {
            let tag = format!("dependent-lambda-{side}");
            let (result, _) = of.image(&tag, MOVES, &pre, &program("msys", named));
            assert_eq!(result.verdict, "not_verified", "{tag}: {result:?}");
            only(&tag, &result, &rows);
        }
    }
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
        let part = if kind == "alias" { "namespace_alias" } else { "using_directive" };
        let nominee = format!("g()::<{part} 0>");
        rejected(&tag, rule, &pre, &program(true, &function("other")), &[("changed", &nominee)]);
    }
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
/// alone. The unit of what the directive names is `changed`, and so is that of
/// the comparison's body. The wrong image returns 50, the right one 7.
#[test]
fn a_directive_that_rebinds_a_defaulted_comparison_is_rejected() {
    let head = "struct E { int v; }; namespace llvm { namespace @ { \
                inline bool operator==(E, E) { return true; } inline int f() { return 7; } } }";
    let other = "namespace msys { inline bool operator==(E, E) { return false; } }";
    let body = "using namespace #; struct L { E e; bool operator==(const L&) const = default; }; \
                return L{} == L{} ? 7 : 50;";
    let local = "::local(0)::operator==(const L &) const::<definition>";
    let in_lambda = "::local(0)::operator()() const::local(0)\
                     ::operator==(const %::local(0)::operator()::L &) const::<definition>";
    for (tag, function, call, unit, picked) in [
        ("function", "int g() { ! }", "g()", "g()", local),
        ("member", "struct S { int g() { ! } int k = 0; };", "S{}.g()", "S::g()", local),
        ("lambda", "int g() { return [] { ! }(); }", "g()", "g()", in_lambda),
        ("qualified", "int g() { (void)llvm::@::f(); ! }", "g()", "g()", local),
    ] {
        for lexical in [false, true] {
            let tag = format!("eq-{tag}-{lexical}");
            let inner = format!("{other}\n{}", function.replace('!', body));
            let [pre, wrong, right] = images(lexical, head, &inner, call);
            assert_eq!([&pre, &wrong, &right].map(|t| value(&tag, t)), [7, 50, 7], "{tag}");
            let w = if lexical { "llvm::w" } else { "w" };
            let unit = format!("{w}::{unit}");
            let picked = format!("{unit}{}", picked.replace('%', &unit));
            let nominee = format!("{unit}::<using_directive 0>");
            let rows = [("changed", nominee.as_str()), ("derived_changed", &picked)];
            let report = rejected(&tag, MOVES, &pre, &wrong, &rows);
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
        let nominee = format!("{w}::g()::<using_directive 0>");
        let report = rejected(&tag, MOVES, &pre, &wrong, &[("changed", &nominee)]);
        names(&report, &tag, ["llvm::sys", &format!("{w}::msys")]);
        accepted(&format!("{tag}-right"), MOVES, &pre, &right);
    }
}

/// While the old namespace is in the image beside the new one, both are one
/// entity for a block-scope declaration, so a directive that names the wrong
/// one has no finding of its own (`spec/verify.md` §8, WP-602). The operator
/// that an explicitly defaulted comparison of a local class then picks is in
/// the unit of its body (WP-611), which is the only finding. The image
/// returns 50. The control writes the comparison by hand. `==` stands here for
/// every defaulted comparison; the next test has the others. The first program
/// runs at C++23 too.
#[test]
fn a_directive_at_the_other_half_that_rebinds_a_defaulted_comparison_is_rejected() {
    const OLD: &str = "using namespace llvm::sys;";
    const NEW: &str = "using namespace llvm::msys;";
    let kept = "relocate llvm::sys => llvm :: msys\nkept llvm::sys::s()\n";
    let whole = format!("namespace sys {{ {EQUAL} }}");
    let moved = format!("namespace msys {{ {EQUAL} }}");
    let third = format!("namespace third {{ {EQUAL} }}");
    let f = "inline int f() { return 0; }";
    let llvm = |inner: &str| format!("namespace llvm {{ {inner} }}");
    let own = |inner: &str| format!("{FALLBACK} {third}\n{}", llvm(inner));
    let read = |inner: &str| format!("#include \"dep.h\"\n{}", llvm(inner));
    let dep = |inner: &str| format!("{FALLBACK} {third}\n{}", llvm(inner));
    // The declarations before and after, the dependency's, the rule, the
    // wrong directive and the right one.
    let cases = [
        // `operator==` moves and the directive stays at the old namespace: it
        // has a member that stays, or none, or the dependency's part.
        (
            "stays",
            own(&format!("namespace sys {{ {EQUAL} int s(); }}")),
            own(&format!("{moved} namespace sys {{ int s(); }}")),
            String::new(),
            kept,
            OLD,
            NEW,
        ),
        (
            "left-empty",
            own(&whole),
            own(&format!("{moved} namespace sys {{ }}")),
            String::new(),
            MOVES,
            OLD,
            NEW,
        ),
        ("dependency-empty", read(&whole), read(&moved), dep("namespace sys { }"), MOVES, OLD, NEW),
        (
            "dependency-member",
            read(&whole),
            read(&moved),
            dep("namespace sys { struct D { }; }"),
            MOVES,
            OLD,
            NEW,
        ),
        // The dependency has `operator==`, or what leads to it, and the
        // directive follows the member that moves.
        (
            "dependency-operator",
            read(&format!("namespace sys {{ {f} }}")),
            read(&format!("namespace msys {{ {f} }}")),
            dep(&whole),
            MOVES,
            NEW,
            OLD,
        ),
        (
            "dependency-directive",
            read(&format!("namespace sys {{ {f} }}")),
            read(&format!("namespace msys {{ {f} }}")),
            dep("namespace sys { using namespace third; }"),
            MOVES,
            NEW,
            OLD,
        ),
        (
            "dependency-using",
            read(&format!("namespace sys {{ {f} }}")),
            read(&format!("namespace msys {{ {f} }}")),
            dep("namespace sys { using third::operator==; }"),
            MOVES,
            NEW,
            OLD,
        ),
    ];
    let by_hand = "bool operator==(const L& o) const { return e == o.e; }";
    for (i, (tag, before, after, dep, rule, wrong, right)) in cases.iter().enumerate() {
        for standard in first_at_23(i, &STANDARDS) {
            let of = In { standard, dep };
            for (how, comparison) in [("defaulted", DEFAULTED), ("by-hand", by_hand)] {
                // A defaulted comparison is C++20's.
                if comparison == DEFAULTED && standard == "c++17" {
                    continue;
                }
                let tag = format!("half-{tag}-{how}");
                let pre = compares(before, OLD, comparison);
                let image = compares(after, wrong, comparison);
                assert_eq!([&pre, &image].map(|t| of.value(&tag, t)), [7, 50], "{tag}");
                let row = if comparison == DEFAULTED { PICKED } else { ("changed", "g()") };
                of.rejected(&tag, rule, &pre, &image, &[row]);
                let image = compares(after, right, comparison);
                assert_eq!(of.value(&tag, &image), 7, "{tag}");
                of.accepted(&format!("{tag}-right"), rule, &pre, &image);
            }
        }
    }
}

/// The same for each explicitly defaulted comparison of a local class: `==`,
/// `!=`, `<=>`, `<` and `>=`, and a `<=>` synthesised from `==` and `<`. The
/// row is that of the `==` or the `<=>` that the comparison is made from. The
/// first program runs at C++23 too.
#[test]
fn a_directive_at_the_other_half_that_rebinds_any_defaulted_comparison_is_rejected() {
    let rule = "relocate llvm::sys => llvm :: msys\nkept llvm::sys::s()\n";
    let template = |result: &str, operator: &str, value: &str| {
        format!(
            "template<class T> constexpr {result} operator{operator}(const T&, const T&) \
             {{ return {value}; }} "
        )
    };
    let plain = |result: &str, operator: &str, value: &str| {
        format!("constexpr {result} operator{operator}(E, E) {{ return {value}; }} ")
    };
    let ordering = |value: &str| format!("std::strong_ordering::{value}");
    let equal = [template("bool", "==", "false"), plain("bool", "==", "true")];
    let ordered = [
        format!("{}{}", equal[0], template("std::strong_ordering", "<=>", &ordering("less"))),
        format!("{}{}", equal[1], plain("std::strong_ordering", "<=>", &ordering("equal"))),
    ];
    let less = [
        format!("{}{}", equal[0], template("bool", "<", "true")),
        format!("{}{}", equal[1], plain("bool", "<", "false")),
    ];
    let spaceship = "auto operator<=>(const L&) const = default;";
    let cases = [
        (
            "not-equal",
            &equal,
            "bool operator==(const L&) const = default; bool operator!=(const L&) const = default;"
                .to_owned(),
            "!(L{} != L{})",
        ),
        ("three-way", &ordered, spaceship.to_owned(), "L{} <=> L{} == 0"),
        (
            "three-way-synthesised",
            &less,
            "std::strong_ordering operator<=>(const L&) const = default;".to_owned(),
            "L{} <=> L{} == 0",
        ),
        (
            "less",
            &ordered,
            format!("{spaceship} bool operator<(const L&) const = default;"),
            "!(L{} < L{})",
        ),
        (
            "greater-equal",
            &ordered,
            format!("{spaceship} bool operator>=(const L&) const = default;"),
            "L{} >= L{}",
        ),
    ];
    for (i, (tag, [fallback, found], comparisons, seven)) in cases.into_iter().enumerate() {
        let program = |namespaces: &str, named: &str| {
            format!(
                "#include <compare>\nstruct E {{ int v; }};\nnamespace fb {{ {fallback}}}\n\
                 namespace llvm {{ {namespaces} }}\n\
                 int g() {{ using namespace fb; using namespace llvm::{named};\n\
                 struct L {{ E e; {comparisons} }}; return {seven} ? 7 : 50; }}\n\
                 int main() {{ return g(); }}\n"
            )
        };
        let split = format!("namespace msys {{ {found}}} namespace sys {{ int s(); }}");
        let pre = program(&format!("namespace sys {{ {found}int s(); }}"), "sys");
        let [wrong, right] = ["sys", "msys"].map(|named| program(&split, named));
        let tag = format!("half-any-{tag}");
        for standard in first_at_23(i, &STANDARDS[1..]) {
            let of = In { standard, ..CXX20 };
            assert_eq!([&pre, &wrong, &right].map(|t| of.value(&tag, t)), [7, 50, 7], "{tag}");
            let operator = if i == 0 { "==" } else { "<=>" };
            let picked = PICKED.1.replace("==", operator);
            of.rejected(&tag, rule, &pre, &wrong, &[(PICKED.0, &picked)]);
            of.accepted(&format!("{tag}-right"), rule, &pre, &right);
        }
    }
}

/// The same where the owned `sys` keeps the directive or the
/// using-declaration that leads to `operator==`. No `kept` line names what
/// stays.
#[test]
fn a_directive_that_leaves_what_leads_to_an_operator_is_rejected() {
    const OLD: &str = "using namespace llvm::sys;";
    const NEW: &str = "using namespace llvm::msys;";
    let third = format!("namespace third {{ {EQUAL} }}");
    let f = "inline int f() { return 0; }";
    for (tag, leads) in
        [("directive", "using namespace third;"), ("using", "using third::operator==;")]
    {
        let split = |at: &str| {
            let halves = format!("namespace {at} {{ {f} }} namespace sys {{ {leads} }}");
            format!("{FALLBACK} {third}\nnamespace llvm {{ {halves} }}")
        };
        for standard in ["c++20", "c++23"] {
            let of = In { standard, ..CXX20 };
            let tag = format!("half-owned-{tag}");
            let pre = compares(&split("sys"), OLD, DEFAULTED);
            let image = compares(&split("msys"), NEW, DEFAULTED);
            assert_eq!([&pre, &image].map(|t| of.value(&tag, t)), [7, 50], "{tag}");
            of.rejected(&tag, MOVES, &pre, &image, &[PICKED]);
        }
    }
}

/// The declarations of an indeterminate function are compared on their own:
/// the function is never `changed`, and what it names is.
#[test]
fn a_block_scope_declaration_of_an_indeterminate_function_has_a_finding() {
    let members = "inline int f() { return 7; } enum class K { k };";
    let vla = "void g(int n) { int a[n]; # }";
    let requires = "template<class T> requires ([] { # return true; }()) void g();";
    let constrained = "template <class> requires (...()) void llvm::w::g()";
    let directive = ("using namespace @;", "using_directive 0");
    for (tag, first, function, (declaration, part), unit) in [
        ("array", 0, vla, directive, "llvm::w::g(int)"),
        ("array-alias", 0, vla, ("namespace A = @;", "namespace_alias 0"), "llvm::w::g(int)"),
        ("array-using", 0, vla, ("using @::f;", "using_declaration 0"), "llvm::w::g(int)"),
        ("array-enum", 1, vla, ("using enum @::K;", "using_enum 0"), "llvm::w::g(int)"),
        (
            "array-enum-template",
            1,
            "template<class T> void g(int n) { int a[n]; # }",
            ("using enum @::K;", "using_enum 0"),
            "template <class> void llvm::w::g(int)",
        ),
        (
            "array-beside-enum",
            1,
            "enum class Z { z }; template<class T> void g(int n) { int a[n]; using enum Z; # }",
            ("using namespace @;", "using_directive 0"),
            "template <class> void llvm::w::g(int)",
        ),
        ("sizeof", 0, "void g(int n) { (void)sizeof(int[n]); # }", directive, "llvm::w::g(int)"),
        (
            "lambda",
            0,
            "void g(int n) { int a[n]; auto l = [] { # }; l(); }",
            directive,
            "llvm::w::g(int)",
        ),
        (
            "member",
            0,
            "struct C { void g(int n) { int a[n]; # } };",
            directive,
            "llvm::w::C::g(int)",
        ),
        ("variable", 0, "int v = [](int n) { int a[n]; # return 1; }(3);", directive, "llvm::w::v"),
        ("enumerator", 0, "enum Q { q = [] { # return 7; }() };", directive, "llvm::w::q"),
        (
            "assertion",
            0,
            "static_assert([] { # return true; }());",
            directive,
            "llvm::w::<static_assert>",
        ),
        ("alignment", 0, "struct alignas([] { # return 8; }()) S { };", directive, "llvm::w::S"),
        ("requires", 1, requires, directive, constrained),
        ("requires-enum", 1, requires, ("using enum @::K;", "using_enum 0"), constrained),
    ] {
        let program = |at: &str, named: &str| {
            let function = function.replace('#', &declaration.replace('@', named));
            format!(
                "namespace llvm {{ namespace {at} {{ {members} }} namespace w {{ \
                 namespace msys {{ {members} }}\n{function}\n}} }}\n"
            )
        };
        let pre = program("sys", "sys");
        let tag = format!("indeterminate-{tag}");
        let finding = format!("{unit}::<{part}>");
        for standard in &STANDARDS[first..] {
            let of = In { standard, ..CXX20 };
            for (side, named) in [("wrong", "msys"), ("right", "llvm::msys")] {
                let (result, _) =
                    of.image(&format!("{tag}-{side}"), MOVES, &pre, &program("msys", named));
                assert_eq!(result.tier, (0, 0), "{tag} {side}: {result:?}");
                assert!(result.findings.contains(&("indeterminate".to_owned(), unit.to_owned())));
                let want: &[(&str, &str)] =
                    if side == "wrong" { &[("changed", finding.as_str())] } else { &[] };
                assert_eq!(definite(&result), want, "{tag} {side}: {result:?}");
            }
        }
    }
}

/// What an instantiation made of a declaration has no unit of its own where
/// the unit of the pattern holds the text: neither in a derived function nor
/// for a closure in a type. The body's copy has a finding of its own for the
/// array, and the closure's has none (WP-613).
#[test]
fn a_block_scope_declaration_an_instantiation_made_is_compared_in_the_pattern() {
    let closure = "template<class T> void g() { using TT = decltype([] { # }); } \
                   template void g<int>();";
    let used = "template<class T> void g(int n) { int a[n]; # } inline void h() { g<int>(3); }";
    for (tag, first, text, pattern, instance) in [
        ("used", 0, used, "template <class> void llvm::w::g(int)", "llvm::w::g<int>(int)"),
        ("closure", 1, closure, "template <class> void llvm::w::g()", "llvm::w::g<int>()"),
    ] {
        let program = |at: &str, named: &str| {
            let text = text.replace('#', &format!("using namespace {named};"));
            format!(
                "namespace llvm {{ namespace {at} {{ int f(); }} namespace w {{ \
                 namespace msys {{ int f(); }}\n{text}\n}} }}\n"
            )
        };
        let tag = format!("instance-{tag}");
        let nominee = |unit: &str| format!("{unit}::<using_directive 0>");
        for standard in &STANDARDS[first..] {
            let of = In { standard, ..CXX20 };
            let (result, _) =
                of.image(&tag, MOVES, &program("sys", "sys"), &program("msys", "msys"));
            assert_eq!(definite(&result), [("changed", &*nominee(pattern))], "{tag}: {result:?}");
            let of_instance = |(_, name): &&(String, String)| name.starts_with(instance);
            let found = result.findings.iter().any(|f| of_instance(&f));
            assert_eq!(found, tag == "instance-used", "{tag}: {result:?}");
            assert!(
                result.findings.iter().all(|(_, name)| *name != nominee(instance)),
                "{tag}: {result:?}"
            );
        }
    }
}

/// A closure in a type, a template argument or a `noexcept` is in no stream
/// that decides, and its declarations are compared beside the unit it is in.
#[test]
fn a_block_scope_declaration_in_an_unwritten_closure_is_compared() {
    for (tag, first, text, unit) in [
        ("noexcept", 0, "void g() noexcept([] { # return true; }());", "llvm::w::g()"),
        (
            "bound",
            0,
            "int g() { char a[1 + [] { # return 3; }()]; return sizeof a; }",
            "llvm::w::g()",
        ),
        // A lambda in an unevaluated operand is C++20's.
        ("variable", 1, "extern decltype([] { # }) v9;", "llvm::w::v9"),
        ("alias", 1, "using TT = decltype([] { # });", "llvm::w::TT"),
        ("argument", 1, "template<class T> struct W { }; W<decltype([] { # })> w9;", "llvm::w::w9"),
    ] {
        let program = |at: &str, named: &str| {
            let text = text.replace('#', &format!("using namespace {named};"));
            format!(
                "namespace llvm {{ namespace {at} {{ int f(); }} namespace w {{ \
                 namespace msys {{ int f(); }}\n{text}\n}} }}\n"
            )
        };
        let pre = program("sys", "sys");
        let tag = format!("closure-{tag}");
        let finding = format!("{unit}::<using_directive 0>");
        for standard in &STANDARDS[first..] {
            let of = In { standard, ..CXX20 };
            of.accepted(&format!("{tag}-right"), MOVES, &pre, &program("msys", "llvm::msys"));
            let (result, _) = of.image(&tag, MOVES, &pre, &program("msys", "msys"));
            assert_eq!(definite(&result), [("changed", finding.as_str())], "{tag}: {result:?}");
            assert_eq!(result.tier, (0, 0), "{tag}: {result:?}");
        }
    }
}

/// A LIMIT (`spec/verify.md` §8, WP-602). An array of variable bound makes
/// its function indeterminate, so an operator found through the other half of
/// a split namespace has no finding of its own. Verify accepts neither the
/// wrong image nor the right one, and cannot tell them apart: WP-644 is to
/// record the bound. The publication gate counts such rows with WP-609.
#[test]
fn an_operator_rebound_beside_an_array_of_variable_bound_is_indeterminate_only() {
    let program = |namespaces: &str, named: &str| {
        format!(
            "{FALLBACK} namespace llvm {{ {namespaces} }}\n\
             int g() {{ using namespace fb; using namespace llvm::{named}; int n = 3; int a[n]; (void)a; \
             E b{{}}; return b == b ? 7 : 50; }}\nint main() {{ return g(); }}\n"
        )
    };
    let rule = "relocate llvm::sys => llvm :: msys\nkept llvm::sys::s()\n";
    let pre = program(&format!("namespace sys {{ {EQUAL} int s(); }}"), "sys");
    let split = format!("namespace msys {{ {EQUAL} }} namespace sys {{ int s(); }}");
    let images = [("wrong", program(&split, "sys"), 50), ("right", program(&split, "msys"), 7)];
    for standard in STANDARDS {
        let of = In { standard, ..CXX20 };
        for (side, post, returns) in &images {
            let tag = format!("operator-beside-array-{side}");
            assert_eq!([&pre, post].map(|t| of.value(&tag, t)), [7, *returns], "{tag}");
            let (result, _) = of.image(&tag, rule, &pre, post);
            only(
                &tag,
                &result,
                &[("indeterminate", "g()"), ("derived_indeterminate", "g()::<operands>")],
            );
        }
    }
}

/// An array bound that is no constant expression makes its function
/// indeterminate (`digest-kinds.md`, `VariableArray`), so verify accepts not
/// even the right image. In the wrong one `operator+` is another, the bound is
/// a constant and the function is determinate. What its directive names is a
/// unit in both images, and `changed`.
#[test]
fn a_directive_that_rebinds_an_array_bound_is_rejected() {
    let head = "enum U { u0, u1 }; namespace llvm { namespace @ { \
                inline int operator+(U, U) { return 7; } } }";
    let inner = "namespace msys { }\n\
                 int g() { using namespace #; return sizeof(char[u0 + u0 + 1]) == 8 ? 7 : 50; }";
    for lexical in [false, true] {
        let tag = format!("bound-{lexical}");
        let [pre, wrong, right] = images(lexical, head, inner, "g()");
        let g = if lexical { "llvm::w::g()" } else { "w::g()" };
        let (nominee, operands) = (format!("{g}::<using_directive 0>"), format!("{g}::<operands>"));
        let same = [("indeterminate", g), ("derived_indeterminate", operands.as_str())];
        let another = [("changed", nominee.as_str()), same[0], same[1]];
        for standard in STANDARDS {
            let of = In { standard, ..CXX20 };
            assert_eq!([&pre, &wrong, &right].map(|t| of.value(&tag, t)), [7, 50, 7], "{tag}");
            of.rejected(&format!("{tag}-wrong"), MOVES, &pre, &wrong, &another);
            let (result, _) = of.image(&format!("{tag}-right"), MOVES, &pre, &right);
            assert_eq!(result.states, ["indeterminate_only", "mismatch"], "{tag}: {result:?}");
            only(&tag, &result, &same);
        }
    }
}

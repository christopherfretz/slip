//! A read-only template stays and its lookup gains an operator: one that moves
//! into its namespace, one that was there and that a rewritten directive now
//! shows, or one of its own old namespace that the owned one had hidden.
use super::programs::main;
use super::programs::*;
use super::*;

impl Form<'_> {
    /// `lost` is owned and moves to the template, which has nothing else.
    fn gained(&self) -> Program {
        let t = format!("{HEAD}namespace acme {{\n{}}}\n", self.template);
        self.read_only()
            .with("m.cpp", main(&format!("return {};", self.call.replace("$DEP", "acme::"))).1)
            .with("dep/t.h", t)
    }

    /// `lost` stays and is hidden until the owned operator of `sub` leaves.
    fn uncovered(&self) -> Program {
        let own = format!(
            "{HEAD}#include \"dep/other.h\"\nnamespace $NS {{ namespace sub {{
struct No {{}}; inline int operator%(No, int) {{ return 0; }}
}} }}\n#include \"dep/t.h\"\n"
        );
        let t = format!(
            "{HEAD}namespace legacy {{\n{}\nnamespace sub {{\n{}}} }}\nnamespace inner = legacy::sub;\n",
            self.lost, self.template
        );
        let call = format!("int main() {{ return {}; }}\n", self.call.replace("$DEP", "inner::"));
        self.read_only()
            .with("m.cpp", format!("#include \"own.h\"\n{call}"))
            .with("own.h", own)
            .with("dep/t.h", t)
    }
}

/// Two read-only templates compare values with `op`. The owned header has its
/// operator for a type and, as a template, for a wrapper: both arrive.
fn compares(op: &str) -> Program {
    program([
        main(
            "acme::Pair<int> p{1, 0}, q{2, 0}; $NS::K k; k.k = 3;
return 10 + p.test(q) + 2 * acme::Info<int>::is(4, 3) + k.k + 4 * acme::Info<$NS::K>::is(k, k);",
        ),
        (
            "own.h",
            format!(
                "{HEAD}namespace $NS {{
struct K {{ int k = 0; }};
inline bool operator{op}(K a, K b) {{ return a.k {op} b.k; }}
template <class T> struct V {{ T t; }};
template <class T> bool operator{op}(V<T> a, V<T> b) {{ return a.t {op} b.t; }}
}}\n#include \"dep/t.h\"\n"
            ),
        ),
        (
            "dep/t.h",
            format!(
                "{HEAD}namespace acme {{
template <class T> struct Pair {{ T a; int b; bool test(const Pair &r) const {{ return a {op} r.a; }} }};
template <class T> struct Info {{ static bool is(const T &l, const T &r) {{ return l {op} r; }} }};
}}\n"
            ),
        ),
    ])
}

/// What `acme` had before is shown to the template by the owned directive,
/// which names `acme` after the change. No operator of it moves.
fn shown(body: &str) -> Program {
    let other = "namespace other { struct W { int w = 1; }; struct Q { int q = 1; }; }
namespace acme { inline int operator%(other::W, int) { return 11; } }
template <class T> int operator%(T, int) { return 5; }";
    program([
        ("m.cpp", format!("#include \"own.h\"\nint main() {{ {body} }}\n")),
        (
            "own.h",
            format!(
                "{HEAD}#include \"dep/other.h\"\nnamespace $NS {{ struct K {{ int k = 3; }}; }}
using namespace $NS;\n#include \"dep/t.h\"\n"
            ),
        ),
        ("dep/other.h", format!("{HEAD}{other}\n")),
        ("dep/t.h", format!("{HEAD}template <class T> int pick(T t) {{ return t % 1; }}\n")),
    ])
}

const HIDDEN: &str = "inline int operator%(other::W, int) { return 11; }";
/// The template sees no operator that takes a `W` until one arrives.
const ALONE: &str = "template <class T> int pick(T t) { return t % 1; }\n";

/// Right programs and what each returns.
fn right() -> Vec<(&'static str, i32, Program)> {
    let uncovered = |other, call| Form { other, lost: HIDDEN, template: ALONE, call }.uncovered();
    vec![
        ("gains-equal", 17, compares("==")),
        ("gains-less", 14, compares("<")),
        ("gains-greater", 15, compares(">")),
        ("gains-equal-unused", 3, compares("==").with("m.cpp", main(THREE).1)),
        ("gains-less-unused", 3, compares("<").with("m.cpp", main(THREE).1)),
        ("gains-greater-unused", 3, compares(">").with("m.cpp", main(THREE).1)),
        ("shown", 8, shown("return pick(other::Q()) + K().k;")),
        ("shown-unused", 3, shown("return K().k;")),
        ("uncovered", 5, uncovered(FIVE, "$DEPpick(5) + 5")),
        (
            "uncovered-by-argument",
            7,
            uncovered(
                "struct Q {}; inline int operator%(Q, int) { return 7; }",
                "$DEPpick(other::Q())",
            ),
        ),
    ]
}

/// The ordinary mode publishes beside readers that verify cannot decide, so no
/// definition rests on its instantiations there: it refuses the programs in
/// which an operator arrives with the move, for the lookup alone. In
/// `uncovered` it leaves the owned operator, and nothing arrives.
#[test]
fn wp730_a_template_that_gains_operators_stays_right_when_its_instantiations_keep_theirs() {
    for (name, value, program) in right() {
        for standard in STANDARDS {
            for mode in [ENGINE, LADDERS] {
                program.ran_in(name, standard, mode).publishes(value);
            }
            let ran = program.ran_in(name, standard, &[]);
            if name.starts_with("uncovered") {
                ran.publishes(value);
            } else {
                ran.refused_by_the_lookup(value);
            }
            // The lookup itself is the reason where other units may exist.
            let ran = program.ran(name, standard, &["--open-world"]);
            ran.rejects();
            let rows = BTreeSet::from(["finding/Changed".to_owned()]);
            assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{name} {standard}");
        }
    }
}

/// Its name, its oldest standard, what it returns before and after, the
/// program, and the rows of the refusal.
type Twin = (String, &'static str, (i32, i32), Program, &'static [&'static str]);

/// Wrong twins, and what each returns before and after. In the first the
/// operator that arrives is called, and in the others it decides something.
fn wrong() -> Vec<Twin> {
    let call = &["finding/Changed", "finding/DerivedChanged"][..];
    let overload = &["binding/", "finding/Changed", "finding/DerivedChanged"][..];
    let mut twins = vec![
        ("gained".to_owned(), "c++17", (5, 11), CALLS.gained(), call),
        ("uncovered".to_owned(), "c++17", (5, 11), CALLS.uncovered(), call),
        ("shown".to_owned(), "c++17", (8, 14), shown("return pick(other::W()) + K().k;"), call),
    ];
    for (name, first, form) in &DECIDES {
        let rows = match *name {
            "specialization" => &["finding/DerivedChanged"][..],
            "overload" => overload,
            _ => call,
        };
        twins.push((format!("gained-{name}"), first, (5, 11), form.gained(), rows));
        twins.push((format!("uncovered-{name}"), first, (5, 11), form.uncovered(), rows));
    }
    let converts = "struct M { int m; M(int i) : m(i) {} }; inline int size(M) { return 11; }";
    for (name, lost, template, call_) in [
        (
            "conversion",
            converts,
            "inline int size(...) { return 5; }
template <class T> int pick(T t) { return size(t); }\n",
            "$DEPpick(1)",
        ),
        (
            "conversion-sfinae",
            converts,
            "inline void size(void *, int) {}
template <class T> auto pick(T t, int) -> decltype(size(t), 11) { return 11; }
template <class T> int pick(T, long) { return 5; }\n",
            "$DEPpick(1, 0)",
        ),
        (
            "function",
            "inline int size(int) { return 11; }",
            "inline int size(long) { return 5; }
template <class T> int pick(T t) { return size(t); }\n",
            "$DEPpick(1)",
        ),
    ] {
        let form = Form { other: "", lost, template, call: call_ };
        let rows = if name == "conversion-sfinae" { overload } else { call };
        twins.push((format!("gained-{name}"), "c++17", (5, 11), form.gained(), rows));
    }
    twins
}

#[test]
fn wp730_an_instantiation_that_selects_a_gained_operator_is_refused() {
    for (name, first, (before, after), program, rows) in &wrong() {
        for standard in STANDARDS.into_iter().filter(|s| s >= first) {
            let ran = program.ran(name, standard, &[]);
            ran.rejects();
            assert!(ran.before.iter().all(|v| v == before), "{name}: {:?}", ran.before);
            let moved = program.moved(name, standard);
            assert!(moved.iter().all(|v| v == after), "{name}: {moved:?}");
            let rows = rows.iter().map(ToString::to_string).collect();
            assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{name} {standard}");
        }
        // The other modes may leave the operator where it is.
        for mode in [LADDERS, &[]] {
            program.ran_in(name, "c++20", mode).never_changes(*before);
        }
    }
}

/// The operator turns a partial specialization on or off, and no selection in
/// the text differs. The comparison finds the other specialization itself.
#[test]
fn wp730_a_specialization_that_an_operator_decides_changes_in_no_mode() {
    let (_, _, form) = DECIDES.iter().find(|(name, ..)| *name == "specialization").unwrap();
    for (name, before, after, program) in [
        ("gained", 5, 11, form.gained()),
        ("uncovered", 5, 11, form.uncovered()),
        ("lost", 11, 5, form.read_only()),
        ("lost-owned", 11, 5, form.owned()),
    ] {
        for standard in STANDARDS {
            let name = format!("every-mode-{name}");
            let moved = program.moved(&name, standard);
            assert_eq!(moved, vec![after; moved.len()], "{name} {standard}");
            for mode in MODES {
                let ran = program.ran_in(&name, standard, mode);
                ran.never_changes(before);
                match mode {
                    ENGINE if name.ends_with("owned") => ran.goes_on(&[("legacy::has", "finding")]),
                    ENGINE => ran.rejects(),
                    _ => (),
                }
            }
        }
    }
}

/// A unit reads `t.h`, a template beside a generic operator, and another reads
/// the owned header alone.
fn beside(ns: &str, template: &str, call: &str) -> Program {
    let own = format!(
        "{HEAD}#include \"dep/w.h\"\nnamespace $NS {{\nstruct K {{ int k = 0; }};
inline int operator%(other::W, int) {{ return 11; }}\n}}\n#include \"dep/t.h\"\n"
    );
    program([
        ("uses.cpp", format!("#include \"own.h\"\nint uses() {{ return {ns}::{call}; }}\n")),
        (
            "plain.cpp",
            "#include \"own.h\"\nint uses();\nint main() { return uses() + $NS::K().k; }\n"
                .to_owned(),
        ),
        ("own.h", own),
        ("dep/w.h", format!("{HEAD}namespace other {{ struct W {{}}; }}\n")),
        ("dep/t.h", format!("{HEAD}#include \"w.h\"\nnamespace {ns} {{\n{template}}}\n")),
    ])
}

/// The operator that arrives in `acme` turns on a specialization of a
/// read-only trait there. No selection in the text shows it: in the judged
/// modes the changed row of the instantiation is the only thing that refuses
/// the reader, and a judge that set such rows aside would publish 5 as 11. The
/// ordinary mode refuses both readers for the lookup too.
#[test]
fn wp730_a_trait_of_the_destination_that_gains_an_operator_is_refused_by_its_instantiation() {
    let has = DECIDES.iter().find(|(name, ..)| *name == "specialization").unwrap().2.template;
    let trait_ = beside("acme", has, "has<other::W>::v");
    for standard in STANDARDS {
        let moved = trait_.moved("trait", standard);
        assert_eq!(moved, vec![11; moved.len()], "{standard}");
        for mode in MODES {
            let ran = trait_.ran_in("trait", standard, mode);
            ran.never_changes(5);
            ran.has_no_patch("base_verified");
            if mode.is_empty() {
                let first = rows(&ran.summary, "rounds")[0].get("publication").unwrap();
                let both = [
                    ("plain.cpp", vec!["changed"]),
                    ("uses.cpp", vec!["changed", "derived_changed"]),
                ];
                assert_eq!(rejected(first), both.map(|(f, k)| (f.to_owned(), k)), "{standard}");
                continue;
            }
            // The rejected verify, then the one after everything stayed.
            let blame = rows(report(&ran.summary), "blame").iter();
            let rows: Vec<_> = blame.flat_map(|verify| rows(verify, "refutations")).collect();
            assert!(!rows.is_empty(), "{standard} {mode:?}");
            for row in rows {
                let kind = get_str(row.get("evidence").unwrap(), "kind");
                assert_eq!(kind, Some("DerivedChanged"), "{standard} {mode:?}: {row:?}");
            }
        }
    }
}

/// The same for a function that calls the operator, in the namespace that the
/// operator leaves and in the one where it arrives, and a right twin.
#[test]
fn wp730_a_template_beside_a_generic_operator_is_judged_by_what_it_selects() {
    let pick = "template <class T> int operator%(T, int) { return 5; }
template <class T> int pick(T t) { return t % 1; }\n";
    for (name, ns, call, before, after) in [
        ("beside-lost", "legacy", "pick(other::W())", 11, 5),
        ("beside-gained", "acme", "pick(other::W())", 5, 11),
        ("beside-right", "acme", "pick(3) + 5", 5, 5),
    ] {
        let program = beside(ns, pick, call);
        for standard in STANDARDS {
            let moved = program.moved(name, standard);
            assert_eq!(moved, vec![after; moved.len()], "{name} {standard}");
            for mode in MODES {
                let ran = program.ran_in(name, standard, mode);
                if before == after {
                    match mode {
                        [] => ran.refused_by_the_lookup(before),
                        _ => ran.publishes(before),
                    }
                    continue;
                }
                ran.never_changes(before);
                if mode == ENGINE {
                    ran.rejects();
                    let rows = ["finding/Changed", "finding/DerivedChanged"];
                    let rows = rows.map(ToOwned::to_owned).into();
                    assert_eq!(ran.refusing(), [("uses.cpp".to_owned(), rows)], "{name}");
                }
            }
        }
    }
}

/// The gained operator makes the call AMBIGUOUS: it is better for the second
/// argument, and the other for the first, which it takes by a conversion. The
/// image does not compile, and the reader is refused for that. The operator
/// then stays, and the engine publishes the rest.
#[test]
fn wp730_a_gained_operator_that_makes_a_call_ambiguous_is_refused() {
    let program = Form {
        other: "",
        lost: "struct M { int m; M(other::W) : m(1) {} }; inline int operator%(M, int) { return 11; }",
        template: "inline int operator%(other::W, long) { return 5; }
template <class T> int pick(T t) { return t % 1; }\n",
        call: "$DEPpick(other::W())",
    }
    .gained();
    for standard in STANDARDS {
        let ran = program.ran("ambiguous", standard, &[]);
        ran.never_changes(5);
        ran.goes_on(&[("legacy::operator%(legacy::M, int)", "diagnostic")]);
        assert_eq!(ran.refused(), [("m.cpp".to_owned(), BTreeSet::from(["diagnostic"]))]);
        for mode in [LADDERS, &[]] {
            program.ran_in("ambiguous", standard, mode).never_changes(5);
        }
    }
}

/// The operators of an iterator that a program does not replace are members.
const ITERATOR: [(&str, &str); 3] = [
    ("!=", "bool operator!=(It b) const { return p != b.p; }"),
    ("++", "It &operator++() { ++p; return *this; }"),
    ("*", "const int &operator*() const { return *p; }"),
];

/// The operator that arrives and is the better match for `other::It`, the
/// generic one that is called before, and the sum of 1, 2 and 4 after: 3 where
/// the last is not reached, or three times the value.
const ARRIVES: [(&str, &str, &str, &str, i32); 4] = [
    (
        "!=",
        "c++17",
        "template <class T> bool operator!=(T a, It b) { return a.p != b.p; }",
        "inline bool operator!=(other::It a, other::It b) { return a.p + 1 != b.p; }",
        3,
    ),
    (
        "==",
        "c++20",
        "template <class T> bool operator==(T a, It b) { return a.p == b.p; }",
        "inline bool operator==(other::It a, other::It b) { return a.p + 1 == b.p; }",
        3,
    ),
    (
        "++",
        "c++17",
        "template <class T> auto operator++(T &a) -> decltype(++a.p, a) { ++a.p; return a; }",
        "inline other::It &operator++(other::It &a) { a.p += a.p[0]; return a; }",
        3,
    ),
    (
        "*",
        "c++17",
        "template <class T> const int &operator*(const T &a) { return *a.p; }",
        "inline const int &operator*(const other::It &a) {
  static int v; v = 3 * *a.p; return v; }",
        21,
    ),
];

/// A range-for in a function template and in a member of a class template.
const SUMS: [(&str, &str, &str); 2] = [
    (
        "function",
        "template <class T> int sum(const T &r) { int s = 0; for (auto &v : r) s += v; return s; }",
        "acme::sum(other::R())",
    ),
    (
        "member",
        "template <class T> struct Map {
  T t; auto begin() const { return t.begin(); } auto end() const { return t.end(); }
  int sum() const { int s = 0; for (const auto &v : *this) s += v; return s; } };",
        "acme::Map<other::R>().sum()",
    ),
];

/// A read-only template of `acme` with a range-for over `other::R`, after the
/// owned operators `arrives`. `generic` replaces the member `operator_`.
fn sums(arrives: &str, operator_: &str, generic: &str, template: &str, call: &str) -> Program {
    let member = if operator_ == "==" { "!=" } else { operator_ };
    let members: String =
        ITERATOR.iter().filter(|(o, _)| *o != member).map(|(_, text)| *text).collect();
    program([
        ("m.cpp", format!("#include \"own.h\"\nint main() {{ return {call}; }}\n")),
        (
            "own.h",
            format!(
                "{HEAD}#include \"dep/other.h\"\nnamespace $NS {{\n{arrives}\n}}\n#include \"dep/t.h\"\n"
            ),
        ),
        (
            "dep/other.h",
            format!(
                "{HEAD}#include <initializer_list>\nnamespace other {{
struct It {{ const int *p; {members} }};
struct R {{ int a[3] = {{1, 2, 4}};
  It begin() const {{ return {{a}}; }} It end() const {{ return {{a + 3}}; }} }};
{generic}
}}\n"
            ),
        ),
        ("dep/t.h", format!("{HEAD}namespace acme {{\n{template}\n}}\n")),
    ])
}

/// The operators of owned types that arrive: for a class, and for any `V<T>`.
const UNRELATED: &str = "struct K { int k = 0; };
inline bool operator!=(K a, K b) { return a.k != b.k; }
inline bool operator==(K a, K b) { return a.k == b.k; }
inline K &operator++(K &a) { ++a.k; return a; }
inline int operator*(K a) { return a.k; }
template <class T> struct V { T t; };
template <class T> bool operator==(const V<T> &a, const V<T> &b) { return a.t == b.t; }
template <class T> bool operator!=(const V<T> &a, const V<T> &b) { return !(a.t == b.t); }";

const CONTAINED: &str = "template <class T, class E>
constexpr bool is_contained(std::initializer_list<T> s, const E &e) {
  for (const T &v : s) if (v == e) return true;
  return false; }";

/// No token names the operators of a range-for. The found set of each only
/// grows here, and its instantiations keep theirs. The ordinary mode refuses
/// the programs for that set.
#[test]
fn wp730_a_range_for_that_gains_operators_stays_right_when_its_instantiations_keep_theirs() {
    let not_equal = ITERATOR[0].1.replace("(It b) const", "(It a, It b)").replace("p !=", "a.p !=");
    let program = |template, call| sums(UNRELATED, "!=", &not_equal, template, call);
    let owned = "2 * acme::is_contained({$NS::K(), $NS::K{3}}, $NS::K{3}) + 5";
    let mut programs = vec![
        ("sums-contained", program(CONTAINED, "acme::is_contained({1, 2, 4}, 4) + 6")),
        ("sums-contained-owned", program(CONTAINED, owned)),
        ("sums-unused", program(SUMS[0].1, "7")),
    ];
    programs.extend(SUMS.map(|(name, template, call)| (name, program(template, call))));
    for (name, program) in &programs {
        for standard in STANDARDS {
            for mode in [ENGINE, LADDERS] {
                program.ran_in(&format!("gains-{name}"), standard, mode).publishes(7);
            }
            program.ran_in(&format!("gains-{name}"), standard, &[]).refused_by_the_lookup(7);
        }
    }
}

/// g++ calls the operator that arrives, and clang does not: it looks from the
/// caller, which sees none (it gives 7 in both images).
#[test]
fn wp730_a_range_for_that_selects_a_gained_operator_is_refused() {
    for (operator_, first, generic, arrives, after) in ARRIVES {
        for (form, template, call) in SUMS {
            let program = sums(arrives, operator_, generic, template, call);
            let name = format!("arrives-{form}-{}", operator_.replace('*', "star"));
            for standard in STANDARDS.into_iter().filter(|s| *s >= first) {
                let moved = program.moved(&name, standard);
                assert_eq!(moved, [7, after][..moved.len()], "{name} {standard}");
                let ran = program.ran(&name, standard, &[]);
                ran.rejects();
                ran.never_changes(7);
                let rows = ["finding/Changed", "finding/DerivedChanged"];
                let rows = rows.map(ToOwned::to_owned).into();
                assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{name} {standard}");
                for mode in [LADDERS, &[]] {
                    program.ran_in(&name, standard, mode).never_changes(7);
                }
            }
        }
    }
}

/// The operator that arrives is selected nowhere, but its declaration is
/// tried, and that instantiates a class with a friend that a later lookup
/// finds (clang gives 11, g++ keeps 5). Equal selections do not show it; that
/// the friend has no place in the image before does.
#[test]
fn wp730_a_gained_operator_that_defines_a_friend_without_being_selected_is_refused() {
    let program = program([
        (
            "m.cpp",
            "#include \"own.h\"\nint main() {
  constexpr int zero = acme::S<other::W>::v;
  return zero + other::seen<other::Tag>(0) + $NS::none();
}\n"
            .to_owned(),
        ),
        (
            "own.h",
            format!(
                "{HEAD}#include \"dep/other.h\"\nnamespace $NS {{
template <class T> constexpr typename other::Inject<T>::type operator<(T, long) {{ return 1; }}
inline int none() {{ return 0; }}
}}\n#include \"dep/t.h\"\n"
            ),
        ),
        (
            "dep/other.h",
            format!(
                "{HEAD}namespace other {{
struct W {{}}; struct Tag {{}};
constexpr auto flag(Tag);
template <class T> struct Inject {{ friend constexpr auto flag(Tag) {{ return 11; }} using type = int; }};
constexpr bool operator<(W, int) {{ return true; }}
template <class T> constexpr int seen(int, char (*)[sizeof(flag(T()))] = nullptr) {{ return 11; }}
template <class T> constexpr int seen(...) {{ return 5; }}
}}\n"
            ),
        ),
        (
            "dep/t.h",
            format!(
                "{HEAD}namespace acme {{ template <class T> struct S {{
  static constexpr int go() {{ return (T{{}} < 1) ? 0 : 1; }}
  static constexpr int v = go();
}}; }}\n"
            ),
        ),
    ]);
    for standard in STANDARDS {
        let moved = program.moved("gained-friend", standard);
        assert_eq!(moved, [11, 5][..moved.len()], "{standard}");
        let ran = program.ran_in("gained-friend", standard, ENGINE);
        ran.rejects();
        let rows = [
            "binding/",
            "finding/Changed",
            "finding/DerivedChanged",
            "finding/DerivedOnlyPost",
            "finding/SideEffectUnplaced",
        ];
        let rows = rows.map(ToOwned::to_owned).into();
        assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{standard}");
        for mode in [LADDERS, &[]] {
            let ran = program.ran_in("gained-friend", standard, mode);
            assert_eq!(ran.stop(), "base_verified", "{standard} {mode:?}");
            assert!(ran.patch.is_empty(), "{standard} {mode:?}: {}", ran.patch);
        }
    }
}

/// A run in a store that another run left writes its judgments where the
/// earlier ones are: the plan holds the commands and the main files, not the
/// headers. It reads none of them, whichever program or build wrote them, and
/// compares again.
#[test]
fn wp730_a_run_in_a_kept_store_reads_no_earlier_judgment() {
    let (operator_, _, generic, arrives, _) = ARRIVES[0];
    let (_, template, call) = SUMS[0];
    let wrong = sums(arrives, operator_, generic, template, call);
    // The same main file: the runs then share their addresses.
    let steady = "template <class T> int sum(const T &) { return 7; }";
    let right = sums(arrives, operator_, generic, steady, call);
    let judged = |root: &Path| {
        let mut found = vec![];
        for plan in fs::read_dir(root.join("store/shards")).unwrap() {
            for round in fs::read_dir(plan.unwrap().path()).unwrap() {
                let round = round.unwrap().path();
                if round.file_name().unwrap().to_str().unwrap().starts_with("verify.") {
                    found.extend(fs::read_dir(round).unwrap().map(|shard| {
                        let shard = shard.unwrap().path();
                        (shard.clone(), fs::read(shard).unwrap())
                    }));
                }
            }
        }
        found.sort();
        found
    };
    let changed = |ran: &Ran| -> Vec<String> {
        let lines = ran.patch.lines().filter(|line| !line.starts_with("+++"));
        lines.filter(|line| line.starts_with('+')).map(ToOwned::to_owned).collect()
    };
    for mode in [ENGINE, LADDERS] {
        for (name, first, second) in
            [("kept-store-right", &right, &wrong), ("kept-store-wrong", &wrong, &right)]
        {
            let root = test_root(&format!("template-lookups-{name}{}", mode.concat()));
            let (code, stderr, _) = first.run_at(&root, "c++20", mode);
            assert_eq!(code, 0, "{stderr}");
            let earlier = judged(&root);
            for file in ["final.patch", "vfs.json"] {
                let _ = fs::remove_file(root.join(file));
            }
            let _ = fs::remove_dir_all(root.join("image"));
            let (code, stderr, kept) = second.run_at(&root, "c++20", mode);
            assert_eq!(code, 0, "{stderr}");
            let (kept, fresh) = (kept.unwrap(), second.ran_in(name, "c++20", mode));
            // The first judgment is where the earlier one was.
            let (path, before) = &earlier[0];
            assert_ne!(&fs::read(path).unwrap(), before, "{name}: {}", path.display());
            assert_eq!(kept.stop(), fresh.stop(), "{name}");
            assert_eq!(changed(&kept), changed(&fresh), "{name}");
            if name == "kept-store-right" {
                kept.never_changes(7);
            } else {
                kept.publishes(7);
            }
        }
    }
}

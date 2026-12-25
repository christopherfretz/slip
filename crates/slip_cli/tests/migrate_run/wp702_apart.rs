//! WP-702 (`spec/landed/migrate/WP-702.md`). A rejected image has a function and
//! the class through which it is found on different sides of the move. The
//! judged control lets one of the two stay, and all others move. Every run is
//! one in a closed world.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::rows;
use super::wp636_library::{INFO_H, KIT_H, STREAM_H};
use super::wp636_stays::{answered, causes, control, outcome_of_verify, same_value};
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const JUDGED: [&str; 2] = ["--judged-control", "--closed-world"];

/// `m.cpp`, its policy, and the other files.
pub(super) struct Program<'a> {
    pub(super) name: &'a str,
    pub(super) policy: &'a str,
    pub(super) main: &'a str,
    pub(super) files: &'a [(&'a str, &'a str)],
}

/// The run publishes if anything moves. Both programs return `value`.
pub(super) fn check(program: &Program, stays: &[&str], movers: u64, value: i32) {
    for standard in STANDARDS {
        let tag = format!("wp702-{}-{standard}", program.name);
        let root = test_root(&tag);
        let Program { policy, main, files, .. } = program;
        let declared = root.join("declared.decl");
        let options = [JUDGED[0], JUDGED[1], "--declared", declared.to_str().unwrap()];
        let summary = run_with_standard(&root, "", main, policy, files, &options, standard);
        assert_eq!(causes(&root, &summary), stays, "{tag}");
        let stop = if movers == 0 { "base_verified" } else { "refusal_free" };
        assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}");
        let census = get_field(&summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(movers), "{tag}");
        same_value(standard, &root, &summary, value);
        if movers != 0 {
            let outcome = outcome_of_verify(&root, &summary);
            assert!(["verified", "verified_by_outcome"].contains(&&*outcome), "{tag}: {outcome}");
        }
    }
}

/// `t.h`, `m.cpp`, a policy, what stays then, how many units move, and the
/// value of the program.
type Case =
    (&'static str, &'static str, &'static str, &'static str, &'static [&'static str], u64, i32);

const CASES: [Case; 16] = [
    // An operator call.
    (
        "operator",
        "namespace legacy {
struct Arg { int v; };
inline int operator+(const Arg &a, const Arg &b) { return a.v + b.v; }
inline int beside() { return 3; }
}
",
        "int main() { return (legacy::Arg{2} + legacy::Arg{4}) * 10 + legacy::beside(); }
",
        "stay legacy::Arg\n",
        &["lookup_apart: legacy::operator+(const legacy::Arg &, const legacy::Arg &)"],
        1,
        63,
    ),
    // The two functions of a range-`for`, which has no token for them.
    (
        "range-for",
        "namespace legacy {
struct Arg { int v[3]; };
inline const int *begin(const Arg &a) { return a.v; }
inline const int *end(const Arg &a) { return a.v + 3; }
inline int beside() { return 3; }
}
",
        "int main() { int n = 0; for (int i : legacy::Arg{{1, 2, 3}}) n += i; return n * 10 + legacy::beside(); }
",
        "stay legacy::Arg\n",
        &["lookup_apart: legacy::begin(const legacy::Arg &); lookup_apart: legacy::end(const legacy::Arg &)"],
        1,
        63,
    ),
    // A macro of a read-only header writes the call.
    (
        "macro-readonly",
        "#include \"dep/k.h\"
namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
inline int beside() { return 3; }
}
",
        "int main() { return TAKE(legacy::Arg{2}) * 10 + legacy::beside(); }
",
        "stay legacy::Arg\n",
        &["lookup_apart: legacy::take(const legacy::Arg &)"],
        1,
        23,
    ),
    // `using std::swap` finds a template that is worse.
    (
        "swap-two-step",
        "#include <utility>
namespace legacy {
struct Arg { int v; };
inline int swaps = 0;
inline void swap(Arg &a, Arg &b) { int t = a.v; a.v = b.v; b.v = t; ++swaps; }
inline int beside() { return 3; }
}
",
        "int main() { legacy::Arg a{1}, b{2}; using std::swap; swap(a, b); return legacy::swaps * 10 + a.v + legacy::beside(); }
",
        "stay legacy::Arg\n",
        &["lookup_apart: legacy::swap(legacy::Arg &, legacy::Arg &)"],
        2,
        15,
    ),
    // A customization point calls it, with a template of its own that is worse.
    (
        "customization",
        "namespace pub { template <class T> int describe(const T &) { return 1; } struct Cpo { template <class T> int operator()(const T &t) const { return describe(t); } }; inline constexpr Cpo call{}; }
namespace legacy {
struct Arg { int v; };
inline int describe(const Arg &a) { return a.v; }
inline int beside() { return 3; }
}
",
        "int main() { return pub::call(legacy::Arg{2}) * 10 + legacy::beside(); }
",
        "stay legacy::Arg\n",
        &["lookup_apart: legacy::describe(const legacy::Arg &)"],
        1,
        23,
    ),
    // One call in a template that finds another function for another class.
    (
        "dependent",
        "namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
}
namespace other { struct Else {}; inline int take(const Else &) { return 5; } }
template <class T> int call(const T &t) { return take(t); }
",
        "int main() { return call(legacy::Arg{2}) * 10 + call(other::Else{}); }
",
        "stay legacy::Arg\n",
        &["lookup_apart: legacy::take(const legacy::Arg &)"],
        0,
        25,
    ),
    // The same with one instantiation.
    (
        "dependent-one",
        "namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
}
template <class T> int call(const T &t) { return take(t); }
",
        "int main() { return call(legacy::Arg{2}); }
",
        "stay legacy::Arg\n",
        &["lookup_apart: legacy::take(const legacy::Arg &)"],
        0,
        2,
    ),
    // One token of a macro stands for two calls.
    (
        "macro-two",
        "namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
}
namespace other { struct Else { int v; }; inline int take(const Else &e) { return e.v; } }
#define TAKE(E) take(E)
",
        "int main() { return TAKE(legacy::Arg{2}) * 10 + TAKE(other::Else{5}); }
",
        "stay legacy::Arg\n",
        &["lookup_apart: legacy::take(const legacy::Arg &)"],
        0,
        25,
    ),
    // The destination has a better function.
    (
        "dest-better",
        "namespace legacy {
struct Base { int v; };
struct Arg : Base {};
inline int take(const Base &) { return 1; }
}
namespace acme { inline int take(const legacy::Arg &) { return 2; } }
",
        "int main() { legacy::Arg a{}; return take(a); }
",
        "stay legacy::Arg\nstay legacy::Base\n",
        &["lookup_apart: legacy::take(const legacy::Base &)"],
        0,
        1,
    ),
    // One token of a macro stands for a call of a hidden friend too.
    (
        "macro-friend",
        "namespace legacy {
struct Base { int v; };
struct Arg : Base {};
struct Own : Base { friend int take(const Own &) { return 5; } };
inline int take(const Base &) { return 1; }
}
#define TAKE(E) take(E)
",
        "int main() { legacy::Arg a{}; legacy::Own o{}; return TAKE(a) * 10 + TAKE(o); }
",
        "stay legacy::Arg\nstay legacy::Own\nstay legacy::Base\n",
        &["lookup_apart: legacy::take(const legacy::Base &)"],
        0,
        15,
    ),
    // The better overload stays with the class, and the other one moves.
    (
        "better-stays",
        "namespace legacy {
struct Base { int v; };
struct Arg : Base {};
inline int take(const Base &) { return 1; }
inline int take(const Arg &) { return 2; }
}
",
        "int main() { legacy::Arg a{}; return take(a); }
",
        "stay legacy::Arg\nstay legacy::take(const legacy::Arg &)\n",
        &[],
        2,
        2,
    ),
    // A hidden friend stays with its class and is better than what moves.
    (
        "hidden-friend",
        "namespace legacy {
struct Base { int v; };
struct Arg : Base { friend int take(const Arg &) { return 2; } };
inline int take(const Base &) { return 1; }
}
",
        "int main() { legacy::Arg a{}; return take(a); }
",
        "stay legacy::Arg\n",
        &[],
        2,
        2,
    ),
    // The hidden friend is all that is found.
    (
        "friend-of-stayer",
        "namespace legacy {
struct Arg { int v; friend int take(const Arg &a) { return a.v; } };
inline int beside() { return 3; }
}
",
        "int main() { return take(legacy::Arg{2}) * 10 + legacy::beside(); }
",
        "stay legacy::Arg\n",
        &[],
        1,
        23,
    ),
    // Ordinary lookup finds it as well.
    (
        "both",
        "namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
inline int inside() { return take(Arg{2}); }
}
using legacy::take;
",
        "int main() { return take(legacy::Arg{2}) * 10 + legacy::inside(); }
",
        "stay legacy::Arg\n",
        &[],
        2,
        22,
    ),
    // Another argument moves together with the operator.
    (
        "stream",
        "namespace legacy {
struct Out { int n = 0; };
struct Arg { int v; };
inline Out &operator<<(Out &o, const Arg &a) { o.n += a.v; return o; }
inline int beside() { return 3; }
}
",
        "int main() { legacy::Out o; o << legacy::Arg{2} << legacy::Arg{4}; return o.n * 10 + legacy::beside(); }
",
        "stay legacy::Arg\n",
        &[],
        3,
        63,
    ),
    // The lookup of a function that stays is broken as well, and a qualified
    // name in the macro cures it. That image is accepted, so `take` moves.
    (
        "accepted",
        "#define SEND(E) take(E)
namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
inline int beside() { return 3; }
}
",
        "namespace legacy { inline int inside() { return SEND(Arg{2}); } }
int main() { return legacy::inside() * 10 + legacy::beside(); }
",
        "stay legacy::inside\nstay legacy::Arg\n",
        &[],
        2,
        23,
    ),
];

/// A policy line keeps the class. What only its lookup finds stays with it if
/// the image is rejected without that, and moves if it is not.
#[test]
fn wp702_what_a_staying_class_finds_stays_after_a_rejection_only() {
    let dep = "#pragma once\n#define TAKE(E) take(E)\n";
    for (name, header, main, policy, stays, movers, value) in CASES {
        let header = format!("#pragma once\n{header}");
        let main = &format!("#include \"t.h\"\n{main}");
        let files = &[("dep/k.h", dep), ("t.h", &*header)];
        check(&Program { name, policy, main, files }, stays, movers, value);
    }
}

const SHOW: &str = "#include \"dep/d.h\"\n#include \"dep/kit.h\"\n#include \"a.h\"\n";
const OTHER_H: &str = "#pragma once\nnamespace legacy {\nstruct Other {\n  int w;\n};\n}\n";
const THIRD_H: &str = "#pragma once\nnamespace legacy {\nstruct Third {\n  int t;\n};\n}\n";

/// A printer of another library tries an operator that is not viable, and
/// takes the other branch. No function is chosen, so the only record is that
/// of an unresolved lookup (kind 39). The class that brings the namespace in
/// stays, and those beside it move: in its opening, in another header of the
/// same file, and in one that only another file reads.
#[test]
fn wp702_only_the_class_of_an_unresolved_lookup_stays() {
    let base = [("dep/d.h", STREAM_H), ("dep/kit.h", KIT_H)];
    let stays = ["lookup_apart: legacy::Info"];
    let both = "int main() { return kit::show(legacy::Info{3}) + legacy::Other{2}.w; }\n";
    let block = INFO_H.replace("};\n}\n", "};\nstruct Other {\n  int w;\n};\n}\n");
    let main = &format!("{SHOW}{both}");
    let files = &[base[0], base[1], ("a.h", &*block)];
    check(&Program { name: "one-block", policy: "", main, files }, &stays, 1, 42);

    let main = &format!("{SHOW}#include \"b.h\"\n{both}");
    let files = &[base[0], base[1], ("a.h", INFO_H), ("b.h", OTHER_H)];
    check(&Program { name: "two-headers", policy: "", main, files }, &stays, 1, 42);

    let user = "#include \"b.h\"\nint other() { return legacy::Other{2}.w; }\n";
    let files = &[base[0], base[1], ("a.h", INFO_H), ("b.h", OTHER_H), ("b.cpp", user)];
    check(&Program { name: "two-files", policy: "", main, files }, &stays, 1, 42);

    let user = "#include \"c.h\"\nint other() { return legacy::Third{2}.t; }\n";
    let files =
        &[base[0], base[1], ("a.h", INFO_H), ("b.h", OTHER_H), ("c.h", THIRD_H), ("b.cpp", user)];
    check(&Program { name: "unread-class", policy: "", main, files }, &stays, 2, 42);
}

const SCORE_H: &str =
    "#pragma once\nnamespace kit { template <class T> int use(const T &t) { return score(t); } }\n";

/// The first stay lets `Other` convert to the class that stays, and the
/// judgment refuses that image. The lookup of `Other` is broken now, and the
/// second stay gives the value of the sources.
#[test]
fn wp702_a_stay_that_changes_a_value_is_refused_and_the_next_one_is_judged() {
    let header = "#pragma once\n#include \"dep/kit.h\"\nnamespace legacy {
struct Arg { int v; };
struct Other { int v; operator Arg() const { return Arg{v}; } };
inline int score(const Arg &a) { return a.v; }
inline int score(...) { return 9; }
inline int beside() { return 3; }
}\n";
    let main = "#include \"t.h\"\nint main() {
return kit::use(legacy::Arg{1}) * 10 + kit::use(legacy::Other{1}) + legacy::beside(); }\n";
    let files = &[("dep/kit.h", SCORE_H), ("t.h", header)];
    let policy = "stay legacy::Arg\n";
    let stays = ["lookup_apart: legacy::score(const legacy::Arg &)", "lookup_apart: legacy::Other"];
    check(&Program { name: "stay-changes", policy, main, files }, &stays, 2, 14);
}

/// One token of a library's template finds 40 functions for 40 classes. All
/// 40 stay in one plan, so the run has two judgments. The report has the place
/// of the lookup for each of them. The third judgment of the budget is spare:
/// the last one is never for a stay of this kind.
#[test]
fn wp702_every_lookup_of_one_place_stays_in_one_plan() {
    let all = |text: &dyn Fn(usize) -> String| (0..40).map(text).collect::<String>();
    let classes = all(&|i| {
        format!(
            "struct Arg{i} {{ int v; }};\ninline int score(const Arg{i} &a) {{ return a.v; }}\n"
        )
    });
    let policy = all(&|i| format!("stay legacy::Arg{i}\n"));
    let sum = all(&|i| format!("kit::use(legacy::Arg{i}{{1}}) + "));
    let header = format!(
        "#pragma once\n#include \"dep/kit.h\"\nnamespace legacy {{\n{classes}\
         inline int beside() {{ return 3; }}\n}}\n"
    );
    let main = &format!("#include \"t.h\"\nint main() {{ return {sum}legacy::beside(); }}\n");
    let files = [("dep/kit.h", SCORE_H), ("t.h", &*header)];
    for standard in STANDARDS {
        let root = test_root(&format!("wp702-forty-{standard}"));
        let summary = run_with_standard(&root, "3", main, &policy, &files, &JUDGED, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        assert_eq!(rows(&summary, "judge_passes").len(), 2);
        let [stay] = rows(control(&summary), "stays") else { panic!("{summary:?}") };
        let units = rows(stay, "units");
        assert_eq!(units.len(), 40);
        let offset = SCORE_H.find("score(").unwrap() as u64;
        for unit in units {
            assert_eq!(get_str(unit, "reason"), Some("lookup_apart"));
            let [lookup] = rows(unit, "lookups") else { panic!("{unit:?}") };
            assert!(get_str(lookup, "path").unwrap().ends_with("/dep/kit.h"));
            assert!(get_str(lookup, "reader").unwrap().ends_with("/m.cpp"));
            assert_eq!(get_u64(lookup, "offset"), Some(offset));
            assert_eq!(get_u64(lookup, "readers"), Some(1));
        }
        let census = get_field(&summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(1));
        same_value(standard, &root, &summary, 43);
    }
}

/// A printer of a library, with a printer of its own for what has none.
const PRINT_H: &str = "#pragma once
namespace gt {
template <class T> int PrintTo(const T &) { return 1; }
template <class T> struct Printer { static int go(const T &t) { return PrintTo(t); } };
template <class T> int print(const T &t) { return Printer<T>::go(t); }
}
";

/// A policy line holds one of a class and the printer that the library finds
/// through it. The image in which the other moves builds, and the library's
/// own printer takes over there: it is rejected, and with one judgment nothing
/// is published. With a second one the other stays, the program has its value,
/// and all else moves. The held printer has an owned declaration in a header
/// and its body in another file, or it is a template.
#[test]
fn wp702_a_held_printer_does_not_give_way_to_that_of_the_library() {
    let header = "#pragma once
#include \"dep/c.h\"
namespace legacy { namespace detail {
struct Holder { int n; };
template <class T> struct Exp { T n; };
int PrintTo(const Holder &);
template <class T> int PrintTo(const Exp<T> &e) { return 20 + e.n; }
int other(int v);
} }
";
    let bodies = "#include \"j.h\"
namespace legacy { namespace detail {
int PrintTo(const Holder &h) { return 10 + h.n; }
int other(int v) { return v; }
} }
";
    let main = "#include \"j.h\"
int main() {
  legacy::detail::Holder h{2};
  legacy::detail::Exp<int> e{3};
  return gt::print(h) + gt::print(e) + legacy::detail::other(1);
}
";
    let files = [("dep/c.h", PRINT_H), ("j.h", header), ("j.cpp", bodies)];
    let holder = "legacy::detail::PrintTo(const legacy::detail::Holder &)";
    for (name, held, kept) in [
        ("class", "legacy::detail::Holder", holder),
        ("function", holder, "legacy::detail::Holder"),
        ("template", "legacy::detail::Exp", "legacy::detail::PrintTo"),
    ] {
        let policy = &format!("stay {held}\n");
        for standard in STANDARDS {
            let run_within = |rounds| {
                let root = test_root(&format!("wp702-held-{name}-{standard}-{rounds}"));
                let run = run_with_standard(&root, rounds, main, policy, &files, &JUDGED, standard);
                (root, run)
            };
            let (root, summary) = run_within("40");
            let stay = format!("lookup_apart: {kept}");
            let first = ["m.cpp: finding: DerivedChanged"];
            answered(&root, &summary, &first, "refusal_free", &[&stay]);
            let census = get_field(&summary, "stayer_census").unwrap();
            assert_eq!(get_u64(census, "movers"), Some(3), "{name} {standard}");
            same_value(standard, &root, &summary, 36);

            let (_, summary) = run_within("1");
            assert_eq!(get_str(&summary, "stop_reason"), Some("budget_exhausted"), "{name}");
            assert!(rows(control(&summary), "stays").is_empty(), "{name} {standard}: {summary:?}");
        }
    }
}

/// The destination has a printer already that is better for `Holder`, and that
/// of `legacy` is found through the base.
const BETTER_H: &str = "#pragma once
#include \"dep/c.h\"
namespace legacy { namespace detail {
struct Base { int n; };
struct Holder : Base {};
inline int PrintTo(const Base &b) { return 10 + b.n; }
inline int other(int v) { return v; }
} }
namespace acme { namespace detail {
inline int PrintTo(const legacy::detail::Holder &) { return 40; }
} }
";
const BETTER: &str = "#include \"j.h\"
int main() {
  legacy::detail::Holder h{{2}};
  return gt::print(h) + legacy::detail::other(1);
}
";

/// The library of [`BETTER_H`]. Its own printer takes what has no other.
fn takes_the_rest() -> String {
    PRINT_H.replace("template <class T> int PrintTo(const T &)", "inline int PrintTo(...)")
}

/// If the class moves away from the printer that stays, or the printer from the
/// class, then the call selects another one: that of the destination, or that
/// of the library. Neither image is published. Then both stay, and the rest
/// moves. The next test has a program for which that is not enough.
#[test]
fn wp702_a_held_printer_does_not_give_way_to_a_better_one_of_the_destination() {
    let library = takes_the_rest();
    let files = &[("dep/c.h", &*library), ("j.h", BETTER_H)];
    let printer = "lookup_apart: legacy::detail::PrintTo(const legacy::detail::Base &)";
    let policy = "stay legacy::detail::Holder\nstay legacy::detail::Base\n";
    check(&Program { name: "full-class", policy, main: BETTER, files }, &[printer], 1, 13);

    let library = format!("{library}namespace lib {{ struct Base {{ int n; }}; }}\n");
    let header = BETTER_H.replace("struct Base { int n; };\n", "").replace("Base", "lib::Base");
    let files = &[("dep/c.h", &*library), ("j.h", &*header)];
    let policy = "stay legacy::detail::PrintTo\n";
    let stays = ["lookup_apart: legacy::detail::Holder"];
    check(&Program { name: "full-base", policy, main: BETTER, files }, &stays, 1, 13);
}

/// KNOWN LOSS, not wanted behaviour. The printer stays by the policy and is
/// found through the base, so only the base stays for it. `Holder` still moves
/// to the better printer of the destination, and that image is refused too.
/// Then everything stays, `other` as well, which has no part in it. If the
/// policy names the two classes, `other` moves: see the test above.
#[test]
fn wp636_known_loss_a_function_and_its_class_apart_hold_back_a_whole_file() {
    let library = takes_the_rest();
    let files = &[("dep/c.h", &*library), ("j.h", BETTER_H)];
    let policy = "stay legacy::detail::PrintTo(const legacy::detail::Base &)\n";
    let stays = [
        "lookup_apart: legacy::detail::Base",
        "finding: DerivedChanged: all that m.cpp reads: \
         legacy::detail::Holder; legacy::detail::other(int)",
    ];
    check(&Program { name: "full-function", policy, main: BETTER, files }, &stays, 0, 13);
}

/// Each stay takes the next one away from its lookup: `A` stays by the policy,
/// so `rate` has to, then `B`, which `rate` is found through as well, and then
/// `tag`. No unit that stays moves again, so the run ends. What is in no such
/// lookup is published.
#[test]
fn wp702_a_chain_of_classes_and_functions_that_strand_each_other_ends() {
    let library = "#pragma once
namespace kit {
template <class T> int first(const T &t) { return rate(t, 1); }
template <class T> int second(const T &t) { return rate(1, t); }
template <class T> int third(const T &t) { return tag(t); }
}
";
    let header = "#pragma once
#include \"dep/k.h\"
namespace legacy {
struct A { int n; A(int v) : n(v) {} };
struct B { int n; B(int v) : n(v) {} };
inline int rate(const A &a, const B &b) { return a.n + 2 * b.n; }
inline int tag(const B &b) { return 3 * b.n; }
inline int beside() { return 4; }
}
";
    let main = "#include \"t.h\"
int main() {
  legacy::A a{5};
  legacy::B b{6};
  return kit::first(a) + kit::second(b) + kit::third(b) + legacy::beside();
}
";
    let files = &[("dep/k.h", library), ("t.h", header)];
    let stays = [
        "lookup_apart: legacy::rate(const legacy::A &, const legacy::B &)",
        "lookup_apart: legacy::B",
        "lookup_apart: legacy::tag(const legacy::B &)",
    ];
    check(&Program { name: "strand", policy: "stay legacy::A\n", main, files }, &stays, 1, 42);
}

/// The fold cannot keep a class with a friend of the global namespace
/// (WP-686). So the stay of the class is dropped, and those of WP-636 follow in
/// their order: the file's own units first, and all that it reads last.
#[test]
fn wp702_a_stay_that_the_fold_refuses_gives_way_to_the_wider_ones() {
    let header = "#pragma once\nstruct Gl {};\nnamespace legacy {
struct Info {\n  friend Gl;\n  int v;\n};\n}\n";
    let main = &format!(
        "{SHOW}namespace legacy {{ static int q() {{ return kit::show(Info{{3}}); }} }}
int main() {{ return legacy::q(); }}\n"
    );
    let other = "namespace legacy { int z() { return 1; } }\n";
    let files = [("dep/d.h", STREAM_H), ("dep/kit.h", KIT_H), ("a.h", header), ("z.cpp", other)];
    for standard in STANDARDS {
        let root = test_root(&format!("wp702-no-plan-{standard}"));
        let summary = run_with_standard(&root, "", main, "", &files, &JUDGED, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("rejected"), "{summary:?}");
        let own = "finding: DerivedChanged: all of m.cpp: legacy::q()";
        assert_eq!(causes(&root, &summary), [own]);
        let refused = control(&summary).get("refused_stay").unwrap();
        let [unit] = rows(refused, "units") else { panic!("{refused:?}") };
        assert_eq!(get_str(unit, "name"), Some("legacy::Info"));
        let [file] = rows(refused, "files") else { panic!("{refused:?}") };
        assert_eq!(get_str(file, "reason"), Some("inputs"));
        same_value(standard, &root, &summary, 40);
    }
}

/// A STATED LIMIT, not wanted behaviour. The report names the template that
/// stays `legacy::f`, which does not say which overload that is. As a line of
/// the policy the same text is every overload: `f(A)` stays by it as well, `A`
/// cannot move away from that, and nothing is published. The run without the
/// line moves both.
#[test]
fn wp702_limit_a_reported_name_in_the_policy_keeps_every_overload() {
    let main = "namespace legacy { struct A {}; }
namespace legacy { template <class T> int f(T) { return 4; } }
namespace legacy { template <class T> int call(T x) { return f(x); } }
namespace legacy { inline int f(A) { return 9; } }
int main() { return legacy::call(legacy::A{}); }\n";
    let program = |name, policy| Program { name, policy, main, files: &[] };
    let alone = program("limit-alone", "stay legacy::call\n");
    check(&alone, &["lookup_apart: legacy::f"], 2, 9);
    let copied = program("limit-copied", "stay legacy::call\nstay legacy::f\n");
    check(&copied, &["lookup_apart: legacy::A"], 0, 9);
}

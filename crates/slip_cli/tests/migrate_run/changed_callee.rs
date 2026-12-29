//! A decided record of an instantiation that differs, beside equal code that a
//! moved name is in (WP-908, `spec/landed/migrate/WP-908.md`).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::verdict::FindingKind::{self, DerivedChanged, DerivedIndeterminate, Indeterminate};

use super::could_find_rows::{first_shard, judged};
use super::emitted_images::{Compiler, Ran};
use super::equal_undecided::{Case, ENGINE, LADDERS, compilers, decided_in, moved, value};
use super::wp463_ladders::rows;
use super::*;

const CLOSED: &str = "--closed-world";
const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// `acme` has an operator that takes `X` after a conversion of the first operand.
const LIB: &str = "#pragma once
namespace acme { struct X { constexpr explicit X(unsigned) {} };
constexpr bool operator<=(long, X) { return true; } }
";
/// Once it has moved, the lookup by the argument finds it, and it is the better
/// match. Both say `true`.
const BETTER: &str = "namespace legacy { template<class T> constexpr bool operator<=(unsigned, T) { return true; } }\n";
/// Code that a moved name is in, and that is equal.
const EMITTED: &str = "namespace legacy { int emitted() { return 0; } }
int main() { return legacy::emitted(); }
";
const S: &str = "namespace legacy { template<unsigned N, class T> struct S {
  static_assert(N <= T(~0U), \"small\"); enum { size = N }; }; }
";

/// `template` is what stays in `legacy`, and `uses` names a specialization of it.
fn better(tag: &str, template: &str, uses: &str) -> Case {
    let main = format!("#include \"dep/lib.h\"\n{template}{BETTER}{uses}\n{EMITTED}");
    Case::with_policy(tag, "stay legacy::S\n", &[("dep/lib.h", LIB), ("m.cpp", &main)])
}

/// Runs `check` for each of `standards` and both modes with each compiler.
fn each(standards: &[&str], mut check: impl FnMut(&Compiler, &str, &str)) {
    for compiler in compilers() {
        for standard in standards {
            for mode in [ENGINE, LADDERS] {
                check(&compiler, standard, mode);
            }
        }
    }
}

/// The `derived_changed` pairs of the first judgment of the reader `file`: the
/// name, and the sections of its record that differ (`spec/verify.md` §6.1).
fn differing_sections(ran: &Ran, file: &str) -> Vec<(String, BTreeSet<String>)> {
    let round = get_u64(&rows(&ran.summary, "judge_passes")[0], "verify_round").unwrap();
    let findings = first_shard(ran, file).verdict.unwrap().findings;
    let pairs = findings
        .into_iter()
        .filter(|f| f.kind == DerivedChanged && f.pre.is_some() && f.post.is_some());
    let of = |key: &Digest| {
        let mut units = proc::program(env!("CARGO_BIN_EXE_slip"));
        units.args(["units", "--plan", get_str(&ran.summary, "plan").unwrap(), "--fields"]);
        units.args(["--diff", &key.to_string(), "--round", &round.to_string(), "--only", file]);
        let out = units.arg("--store").arg(ran.root.join("store")).output().unwrap();
        assert!(out.status.success(), "{}: {}", ran.at, String::from_utf8_lossy(&out.stderr));
        let out = String::from_utf8(out.stdout).unwrap();
        // side, number, offset, section, kind, shown, bytes
        let fields = |side: &str| {
            let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for line in out.lines() {
                let words: Vec<_> = line.split('\t').collect();
                if words[0] == side && words.len() > 4 {
                    let bytes = format!("{} {}", words[4], words[words.len() - 1]);
                    sections.entry(words[3].to_owned()).or_default().push(bytes);
                }
            }
            sections
        };
        let (pre, post) = (fields("pre"), fields("post"));
        let all: BTreeSet<_> = pre.keys().chain(post.keys()).cloned().collect();
        all.into_iter().filter(|name| pre.get(name) != post.get(name)).collect()
    };
    pairs.map(|f| (f.name, of(&f.key.unwrap()))).collect()
}

/// Why equal code does not accept a reader (`WP-908.md` §1).
pub(super) const FOUND: &str = "a template may have found something else in ";

/// The reader `file` of the first image has rows of which something that was found
/// may differ, and the comparison accepts it neither in that image nor, if another
/// one is published, in that. Its reason, and by row the sections that differ.
fn not_accepted(ran: &Ran, file: &str) -> (String, Vec<(String, BTreeSet<String>)>) {
    let (counters, findings) = judged(ran, file);
    let found = counters.get("found_differs").copied().unwrap_or(0);
    assert!(found > 0, "{}: {counters:?} {findings:?}", ran.at);
    // The judged control lists each reader that it could not accept.
    let mut why = String::new();
    if ran.at.contains(ENGINE) {
        let list = rows(&ran.summary, "unconfirmed");
        let reader = list.iter().find(|r| get_str(r, "main").unwrap().ends_with(file));
        let reader = reader.unwrap_or_else(|| panic!("{}: {file}: {}", ran.at, ran.said));
        assert_eq!(get_field(reader, "release"), Some(&Value::Null), "{}", ran.at);
        // `equal`: verify has no such row in the image that is published.
        let now = if ran.patch.is_empty() { "unchanged" } else { "equal" };
        assert_eq!(get_str(reader, "now"), Some(now), "{}: {}", ran.at, ran.said);
        get_str(reader, "reason").unwrap().clone_into(&mut why);
    } else {
        assert_eq!(ran.patch, "", "{}", ran.at);
    }
    (why, differing_sections(ran, file))
}

/// A LOSS: the image is right and refused. Beside the dropped substitution, all
/// that verify recorded is bindings with equal slots and equal rows, so the match
/// or the deduction found what it did. Only their `edges` differ: one more
/// delegation, to that substitution. Bindings have no relaxed digest, so no
/// record that verify compares says so (`WP-908.md` §3).
pub(super) fn edges_only_loss(ran: &Ran, file: &str) {
    let (why, pairs) = not_accepted(ran, file);
    assert_eq!(ran.patch, "", "{}", ran.at);
    // The code does not differ. Other reasons are of a row or a run that the
    // comparison does not decide in any case.
    let other = ["have no known place", "not of a closed world", "is not on this machine"];
    let other = other.into_iter().chain(["out of luck", "only the compiler of the command"]);
    let known = why.is_empty() || why.contains(FOUND) || other.into_iter().any(|o| why.contains(o));
    assert!(known, "{}: {why}", ran.at);
    let edges = BTreeSet::from(["edges".to_owned()]);
    let lost = |(name, of): &(String, _)| name.starts_with("bindings in ") && *of == edges;
    assert!(!pairs.is_empty() && pairs.iter().all(lost), "{}: {pairs:?}", ran.at);
    let (counters, _) = judged(ran, file);
    for name in ["found_differs", "refused.no_unit"] {
        assert_eq!(counters.get(name), Some(&(pairs.len() as u64)), "{}: {counters:?}", ran.at);
    }
}

/// The image is wrong in a decided record: a callee, a type, a value or a match.
/// The reason why it is not accepted names `why`: equal code is not enough, or
/// the code differs too.
pub(super) fn found_another(ran: &Ran, file: &str, why: &str) {
    let (said, pairs) = not_accepted(ran, file);
    assert!(said.is_empty() || said.contains(why), "{}: {said}", ran.at);
    let edges = BTreeSet::from(["edges".to_owned()]);
    assert!(pairs.iter().any(|(_, of)| !of.is_empty() && *of != edges), "{}: {pairs:?}", ran.at);
}

/// The first image has `derived_changed` rows of the units `names`, the comparison
/// does not accept it, for `why`, and nothing moves.
fn refused(ran: &Ran, compiler: &Compiler, standard: &str, names: &[&str], why: &str) {
    assert_eq!(ran.patch, "", "{}", ran.at);
    let (counters, findings) = judged(ran, "/m.cpp");
    let mut found: Vec<_> = findings.iter().map(|(kind, name)| (*kind, name.as_str())).collect();
    found.sort_unstable_by_key(|row| row.1);
    let want: Vec<_> = names.iter().map(|name| (DerivedChanged, *name)).collect();
    assert_eq!(found, want, "{}", ran.at);
    // The operand units and the bindings have no relaxed digest, and what is an attempt
    // in one image is not asked for one.
    let count = |name: &str| counters.get(name).copied().unwrap_or(0);
    let compared = count("refused.no_unit") + count("attempts_unproven");
    let rows = names.len() as u64;
    assert_eq!(compared, rows, "{}: {counters:?}", ran.at);
    // What the operands of the class are of is its assertion, and that is a member
    // with another key in each image.
    let keys =
        if names.contains(&"legacy::S<1, acme::X>::<definition>::<operands>") { 2 } else { 0 };
    assert_eq!(count("found_differs"), rows + keys, "{}: {counters:?}", ran.at);
    let (said, _) = not_accepted(ran, "/m.cpp");
    assert!(said.is_empty() || said.contains(why), "{}: {said}", ran.at);
    assert_eq!(value(compiler, standard, &ran.root.join("src"), "-O0"), 0, "{}", ran.at);
}

/// §1: the assertion calls `bool(unsigned, acme::X)` after the move and
/// `bool(long, acme::X)` before it. No code shows that.
#[test]
fn wp908_another_callee_in_an_assertion_is_refused_beside_a_moved_name() {
    let case = better("callee", S, "static_assert(legacy::S<1, acme::X>::size == 1);");
    let names = ["legacy::S<1, acme::X>::<definition>::<operands>"];
    each(&STANDARDS, |compiler, standard, mode| {
        let ran = case.run(compiler, standard, &[mode, CLOSED]);
        refused(&ran, compiler, standard, &names, FOUND);
        // The finding is of what stays by the policy and names no edit, so the
        // engine holds the file of the reader.
        if mode == ENGINE {
            assert_eq!(rows(&ran.summary, "judge_passes").len(), 2, "{}", ran.at);
            let stay = rows(get_field(&ran.summary, "stayer_census").unwrap(), "rows");
            let held_by = |row| (get_str(row, "name").unwrap(), get_str(row, "cause"));
            let held = stay.iter().map(held_by).filter(|(_, cause)| cause.is_some());
            let mut held: Vec<_> = held.collect();
            held.sort_unstable();
            let file = Some("hold:file");
            let want = [("legacy::emitted()", file), ("legacy::operator<=", file)];
            assert_eq!(held, want, "{}", ran.at);
        }
    });
}

/// §1: the same call wherever else a template evaluates it without code, or
/// names it in an operand that is not evaluated.
#[test]
fn wp908_another_callee_that_leaves_no_code_is_refused() {
    const IS: &str = "template<bool B> struct Is { enum { size = B }; };\n";
    const SIZE: &str = "static_assert(legacy::S<1, acme::X>::size == 1);";
    const HEAD: &str = "namespace legacy { template<unsigned N, class T>";
    // A row without a known place is refused for that, as before the rule.
    const PLACE: &str = "have no known place";
    let forms: [(&str, String, &str, &[&str], &str); 9] = [
        (
            "enumerator",
            format!("{HEAD} struct S {{ enum {{ size = N <= T(~0U) }}; }}; }}\n"),
            SIZE,
            &["legacy::S<1, acme::X>::size"],
            PLACE,
        ),
        (
            "bound",
            format!("{HEAD} struct S {{ char size[N <= T(~0U) ? 1 : 2]; }}; }}\n"),
            "static_assert(sizeof(legacy::S<1, acme::X>) == 1);",
            &["legacy::S<1, acme::X>::size::<operands>"],
            PLACE,
        ),
        (
            "member",
            format!("{HEAD} struct S {{ bool size = N <= T(~0U); }}; }}\n"),
            "static_assert(legacy::S<1, acme::X>().size);",
            &["legacy::S<1, acme::X>::size::<default_argument 0>"],
            PLACE,
        ),
        (
            "noexcept",
            format!(
                "{HEAD} struct S {{ static constexpr int size() noexcept(N <= T(~0U)) {{ return 1; }} }}; }}\n"
            ),
            "static_assert(noexcept(legacy::S<1, acme::X>::size()));",
            &["legacy::S<1, acme::X>::size()::<exception_spec>::<operands>"],
            FOUND,
        ),
        (
            "argument",
            format!("{IS}{HEAD} struct S {{ enum {{ size = Is<(N <= T(~0U))>::size }}; }}; }}\n"),
            SIZE,
            &["legacy::S<1, acme::X>::size::<operands>"],
            PLACE,
        ),
        (
            "alias",
            format!("{IS}{HEAD} using S = Is<(N <= T(~0U))>; }}\n"),
            SIZE,
            &["bindings in alias legacy::S<1, acme::X>", "legacy::S::<operands>"],
            PLACE,
        ),
        (
            "variable",
            format!("{HEAD} constexpr bool S = N <= T(~0U); }}\n"),
            "static_assert(legacy::S<1, acme::X>);",
            &["legacy::S<1, acme::X>::<definition>"],
            PLACE,
        ),
        (
            "decltype",
            S.to_owned(),
            "using Size = decltype(legacy::S<1, acme::X>::size);",
            &["legacy::S<1, acme::X>::<definition>::<operands>"],
            FOUND,
        ),
        (
            "sizeof",
            S.to_owned(),
            "static_assert(sizeof(legacy::S<1, acme::X>) > 0);",
            &["legacy::S<1, acme::X>::<definition>::<operands>"],
            FOUND,
        ),
    ];
    for (tag, template, uses, names, why) in &forms {
        let case = better(tag, template, uses);
        each(&STANDARDS, |compiler, standard, mode| {
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            refused(&ran, compiler, standard, names, why);
        });
    }
}

/// §1: the call chooses a partial specialization, or satisfies a constraint.
#[test]
fn wp908_another_callee_in_a_selection_is_refused() {
    const SIZE: &str = "static_assert(legacy::S<1, acme::X>::size == 1);";
    let partial = "template<bool B> struct If { }; template<> struct If<true> { using type = void; };
namespace legacy { template<unsigned N, class T, class = void> struct S { enum { size = 2 }; };
template<unsigned N, class T> struct S<N, T, typename If<(N <= T(~0U))>::type> { enum { size = 1 }; }; }
";
    let requires = "namespace legacy { template<unsigned N, class T> requires (N <= T(~0U))
struct S { enum { size = N }; }; }
";
    let forms: [(&str, &str, &[&str], &[&str]); 2] = [
        (
            "partial",
            partial,
            &STANDARDS,
            &["bindings in the match of legacy::S<N, type-parameter-0-1, typename \
               If<(N <= T(~0U))>::type> for <1, acme::X, void>"],
        ),
        (
            "requires",
            requires,
            &["c++20", "c++23"],
            &["bindings in the satisfaction of legacy::S<1, acme::X>", "legacy::S::<operands>"],
        ),
    ];
    let why = "have no known place";
    for (tag, template, standards, names) in forms {
        let case = better(tag, template, SIZE);
        each(standards, |compiler, standard, mode| {
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            refused(&ran, compiler, standard, names, why);
        });
    }
}

/// §1: every instantiation is what it was; only what the assertion could find
/// has grown. The comparison releases it as before.
#[test]
fn wp908_could_find_rows_beside_a_moved_name_are_still_released() {
    let lib = "#pragma once\nnamespace legacy { struct Y {}; bool operator<=(Y,Y); }\n";
    let main = format!(
        "#include \"dep/lib.h\"
namespace legacy {{ struct X {{}}; bool operator<=(X, X); }}
{S}static_assert(legacy::S<1, unsigned>::size == 1);
{EMITTED}"
    );
    let case = Case::new("could-find", &[("dep/lib.h", lib), ("m.cpp", &main)]);
    each(&STANDARDS, |compiler, standard, mode| {
        let ran = case.run(compiler, standard, &[mode, CLOSED]);
        moved(&ran, compiler, standard, [0, 0]);
        decided_in(&ran, "/m.cpp");
        assert_eq!(judged(&ran, "/m.cpp").0.get("found_differs"), Some(&0), "{}", ran.at);
    });
}

/// §1: a match that is dropped in one image and holds in the other found something
/// there, so its row is one of the three. Both classes have the same value.
#[test]
fn wp908_a_match_that_holds_in_one_image_only_is_refused() {
    const CAN: &str = "namespace legacy { struct K { int k = 0; }; }
template <class T, class = void> struct can { static constexpr int v = 11; };
template <class T> struct can<T, decltype(void(put(other::Os(), T())))> { static constexpr int v = 11; };
static_assert(can<legacy::K>::v == 11);
";
    const NAMES: &[&str] = &[
        "bindings in the match of can<type-parameter-0-0, decltype(void(put(other::Os(), T())))> \
         for <legacy::K, void>",
        "can<legacy::K, void>::<definition>",
        "can<legacy::K, void>::v",
    ];
    // With a function in `other` too, the call is ambiguous after the move.
    let any = "template <class T> int put(Os, const T &) { return 7; }\n";
    let main = format!("#include \"dep/lib.h\"\n{CAN}{EMITTED}");
    for (tag, own) in [("holds-after", ""), ("holds-before", any)] {
        let lib = format!(
            "#pragma once\nnamespace other {{ struct Os {{ }};\n{own}}}
namespace acme {{ template <class T> int put(other::Os, const T &) {{ return 3; }} }}\n"
        );
        let case = Case::new(tag, &[("dep/lib.h", &lib), ("m.cpp", &main)]);
        each(&STANDARDS, |compiler, standard, mode| {
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            refused(&ran, compiler, standard, NAMES, "have no known place");
        });
    }
}

/// §1: the wrong program stays refused in a plan without a closed world, in one
/// that leaves a command out, and in a run that selects a part of the commands,
/// which publishes nothing at all. In the second the plan still declares a closed
/// world, and the walks of verify do not take it for one: a program of which only a
/// set has grown is published there, so nothing but the rule refuses the wrong one.
#[test]
fn wp908_another_callee_is_refused_without_a_whole_closed_world() {
    const NAMES: &[&str] = &["legacy::S<1, acme::X>::<definition>::<operands>"];
    let uses = "static_assert(legacy::S<1, acme::X>::size == 1);";
    let main = |rest: &str| format!("#include \"dep/lib.h\"\n{rest}\n{EMITTED}");
    let low = ("low.S", "  .section .note.GNU-stack,\"\",@progbits\n");
    let beside = ("../b.cpp", "int other() { return 0; }\n");
    let wrong = main(&format!("{S}{BETTER}{uses}"));
    let files = [("dep/lib.h", LIB), ("m.cpp", &*wrong), low, beside];
    let wrong = Case::with_policy("callee-part", "stay legacy::S\n", &files);
    let grows = "namespace legacy { struct X {}; bool operator<=(X, X); }\n";
    let right = main(&format!("{grows}{S}static_assert(legacy::S<1, unsigned>::size == 1);"));
    let lib = "#pragma once\nnamespace legacy { struct Y {}; bool operator<=(Y,Y); }\n";
    let right = Case::new("could-find-part", &[("dep/lib.h", lib), ("m.cpp", &right), low]);
    each(&STANDARDS[..1], |compiler, standard, mode| {
        let path = compiler.path.to_str().unwrap();
        let ran = wrong.run(compiler, standard, &[mode]);
        refused(&ran, compiler, standard, NAMES, "not of a closed world");

        let left_out: &[&[&str]] = &[&[path, "-c", "low.S"]];
        let options = [mode, CLOSED, "--publish-unconfirmed=LOW"];
        let run = |case: &Case| case.run_beside(compiler, standard, &options, "\"-c\"", left_out);
        let (_, _, ran) = run(&wrong);
        refused(&ran, compiler, standard, NAMES, FOUND);
        let (code, said, ran) = run(&right);
        assert_eq!(code, 0, "{}: {said}", ran.at);
        let assumed = get_field(&ran.summary, "assumptions").unwrap();
        assert_eq!(rows(assumed, "excluded").len(), 1, "{}: {}", ran.at, ran.said);
        moved(&ran, compiler, standard, [0, 0]);
        decided_in(&ran, "/m.cpp");

        let not_selected: &[&[&str]] = &[&[path, "-std=c++17", "-c", "../b.cpp"]];
        let options = [mode, CLOSED, "--only", "src/m.cpp"];
        let (_, _, ran) = wrong.run_beside(compiler, standard, &options, "\"-c\"", not_selected);
        assert_eq!(ran.patch, "", "{}", ran.at);
        assert_eq!(rows(&ran.summary, "units").len(), 1, "{}: {}", ran.at, ran.said);
    });
}

/// The first image has `found` keys of which something found differs, and all its
/// findings are of `kinds`; equal code does not accept it, and nothing moves.
fn refused_with(ran: &Ran, found: u64, kinds: &[FindingKind]) {
    assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
    let (counters, findings) = judged(ran, "/m.cpp");
    assert_eq!(counters.get("found_differs"), Some(&found), "{}: {counters:?}", ran.at);
    let all: BTreeSet<_> = findings.iter().map(|(kind, _)| *kind).collect();
    let want: BTreeSet<_> = kinds.iter().copied().collect();
    assert_eq!(all, want, "{}: {findings:?}", ran.at);
    let (said, _) = not_accepted(ran, "/m.cpp");
    assert!(said.is_empty() || said.contains(FOUND), "{}: {said}", ran.at);
}

/// The compared code is equal, and verify says that nothing found differs.
fn released_with(ran: &Ran, compiler: &Compiler, standard: &str, unproven: u64) {
    moved(ran, compiler, standard, [0, 0]);
    decided_in(ran, "/m.cpp");
    let (counters, _) = judged(ran, "/m.cpp");
    let count = |name: &str| counters.get(name).copied();
    assert_eq!(count("found_differs"), Some(0), "{}: {counters:?}", ran.at);
    assert_eq!(count("attempts_unproven").unwrap_or(0), unproven, "{}: {counters:?}", ran.at);
}

/// §1: the program of §2 with a member in the class that verify cannot decide. The
/// closure of a lambda in an assertion leaves the row of the class's operands
/// undecided too, and in both images that row has the callee that was found.
#[test]
fn wp908_another_callee_beside_an_undecided_member_is_refused() {
    const LAMBDA: &[FindingKind] = &[Indeterminate, DerivedIndeterminate];
    const LOOKUP: &[FindingKind] = &[DerivedChanged, DerivedIndeterminate];
    let forms: [(&str, &str, &[FindingKind]); 5] = [
        ("lambda", "static_assert([] { return true; }(), \"other\");", LAMBDA),
        ("generic", "static_assert([](auto t) { return t; }(true), \"other\");", LAMBDA),
        // The closure is of the namespace: the class is decided.
        ("namespace", "static_assert(yes(), \"other\");", &[DerivedChanged]),
        (
            "match",
            "template<class Q, class = void> struct D { enum { v = 1 }; };
  template<class Q> struct D<Q, decltype(void(nope(Q())))> { enum { v = 1 }; };
  static_assert(D<T>::v == 1, \"other\");",
            LOOKUP,
        ),
        (
            "deduction",
            "template<class Q> static auto t(int) -> decltype(nope(Q()), 1);
  template<class Q> static char t(...); static_assert(sizeof(t<T>(0)) == 1, \"other\");",
            LOOKUP,
        ),
    ];
    for (tag, member, kinds) in forms {
        let class = S.replace("enum {", &format!("{member} enum {{"));
        let class =
            format!("namespace legacy {{ constexpr auto yes = [] {{ return true; }}; }}\n{class}");
        let tag = format!("undecided-{tag}");
        let case = better(&tag, &class, "static_assert(legacy::S<1, acme::X>::size == 1);");
        each(&STANDARDS, |compiler, standard, mode| {
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            // The operands, and the assertion under its two keys.
            refused_with(&ran, 3, kinds);
        });
    }
}

/// §1: what verify cannot decide is written the same in both images, with nothing
/// else that differs, and also where the lambda itself finds one function more and
/// selects what it did.
#[test]
fn wp908_an_undecided_member_alone_is_still_released() {
    for (tag, lambda) in
        [("lambda", "[] { return true; }()"), ("generic", "[](auto t) { return t; }(true)")]
    {
        let class = S.replace("N <= T(~0U)", lambda);
        let tag = format!("undecided-only-{tag}");
        let case = better(&tag, &class, "static_assert(legacy::S<1, acme::X>::size == 1);");
        each(&STANDARDS, |compiler, standard, mode| {
            released_with(&case.run(compiler, standard, &[mode, CLOSED]), compiler, standard, 0);
        });
    }
    let lib = "#pragma once\nnamespace legacy { struct Y {}; bool operator<=(Y,Y); }\n";
    for (tag, lambda) in [
        ("lambda", "[] { return T(1) <= T(2); }()"),
        ("generic", "[](auto t) { return t <= t; }(T(1))"),
    ] {
        let main = format!(
            "#include \"dep/lib.h\"
namespace legacy {{ struct X {{}}; bool operator<=(X, X); }}
namespace legacy {{ template<class T> struct S {{ static_assert({lambda}); }}; }}
static_assert(sizeof(legacy::S<int>) > 0);
{EMITTED}"
        );
        let tag = format!("undecided-grows-{tag}");
        let case = Case::new(&tag, &[("dep/lib.h", lib), ("m.cpp", &main)]);
        each(&STANDARDS, |compiler, standard, mode| {
            released_with(&case.run(compiler, standard, &[mode, CLOSED]), compiler, standard, 0);
        });
    }
}

/// `acme` before the move, without and with a function that the failing deduction
/// finds before it and that is ambiguous with the one that moves in.
const HOLDS_AFTER: &str =
    "#pragma once\nnamespace acme { struct X { constexpr explicit X(unsigned = 0) {} }; }\n";
const HOLDS_BEFORE: &str = "#pragma once
namespace acme { struct X { constexpr explicit X(unsigned = 0) {} };
template<class T> constexpr int pick(T, X) { return 1; } }
";
/// The deduction of the first constructor needs `pick`.
const W: &str = "struct W { int v;
  template<class U, class = decltype(pick(0u, U()))> constexpr W(U, int) : v(2) {}
  template<class U> constexpr W(U, long) : v(1) {} };
";
const PICK: &str = "constexpr int pick(unsigned, T) { return 2; }";

/// What `before` declares and the class template `S` with `member` stay, and `pick`
/// moves.
fn picked(tag: &str, lib: &str, before: &str, member: &str, pick: &str) -> Case {
    let main = format!(
        "#include \"dep/lib.h\"
namespace legacy {{ {before}template<class T> struct S {{ {member} }}; }}
namespace legacy {{ template<class T> {pick} }}
static_assert(sizeof(legacy::S<acme::X>) > 0);
{EMITTED}"
    );
    // Each names an entity of the program, or the run ends.
    let policy = match before {
        _ if before.contains("int make(") => "stay legacy::S\nstay legacy::make\n",
        _ if before.contains("int take(") => "stay legacy::S\nstay legacy::W\nstay legacy::take\n",
        _ if before.contains("struct I ") => "stay legacy::S\nstay legacy::W\nstay legacy::I\n",
        _ => "stay legacy::S\nstay legacy::W\n",
    };
    Case::with_policy(tag, policy, &[("dep/lib.h", lib), ("m.cpp", &main)])
}

/// §1: the deduction of a constructor holds in one image only, and it is selected
/// there. A deduction that holds has no record, so all that is left of it is the
/// failed one, which equal code may release. But the members of the instance that
/// are keyed by their content name the constructor.
#[test]
fn wp908_another_constructor_in_a_member_of_an_instance_is_refused() {
    let list = "struct W { int v;
  template<class U, class = decltype(pick(0u, U()))> constexpr W(U, int) : v(2) {}
  template<class U> constexpr W(U, long) : v(1) {} };
constexpr int take(W w) { return w.v; }
";
    let friend = format!("template<int N> struct I {{ }};\n{W}");
    let forms = [
        ("value", W, "static_assert(W(T(), 0).v > 0);"),
        ("sizeof", W, "static_assert(sizeof(W(T(), 0)) > 0);"),
        // The function is called too: the program of the review.
        ("emitted", W, "static_assert(W(T(), 0).v > 0); static int get() { return W(T(), 0).v; }"),
        ("nested", W, "struct In { static_assert(W(T(), 0).v > 0); }; In in;"),
        ("member", W, "template<class Q> struct M { static_assert(W(T(), 0).v > 0); }; M<int> m;"),
        ("converted", list, "static_assert(take({T(), 0}) > 0);"),
        ("friend", &friend, "friend struct I<(W(T(), 0).v > 0 ? 1 : 2)>;"),
    ];
    for (tag, before, member) in forms {
        for (when, lib) in [("after", HOLDS_AFTER), ("before", HOLDS_BEFORE)] {
            let case = picked(&format!("holds-{when}-{tag}"), lib, before, member, PICK);
            each(&STANDARDS, |compiler, standard, mode| {
                let ran = case.run(compiler, standard, &[mode, CLOSED]);
                // The member under its two keys.
                refused_with(&ran, 2, &[DerivedChanged]);
            });
        }
    }
}

/// A form's name, what is declared before the class, the member, the standards, and
/// the count and the kinds of the findings.
type Form = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
    u64,
    &'static [FindingKind],
);

/// The same selection of a function, whose row the operands of the class have too,
/// and of a constructor by a constraint.
#[test]
fn wp908_another_candidate_that_holds_in_one_image_only_is_refused() {
    let make = "template<class U, class = decltype(pick(0u, U()))> constexpr int make(U, int) { return 2; }
template<class U> constexpr int make(U, long) { return 1; }
";
    let requires = "struct W { int v;
  template<class U> requires requires(U u) { pick(0u, u); } constexpr W(U, int) : v(2) {}
  template<class U> constexpr W(U, long) : v(1) {} };
";
    let forms: [Form; 2] = [
        ("function", make, "static_assert(make(T(), 0) > 0);", &STANDARDS, 3, &[DerivedChanged]),
        (
            "requires",
            requires,
            "static_assert(W(T(), 0).v > 0);",
            &["c++20", "c++23"],
            4,
            &[DerivedChanged, DerivedIndeterminate],
        ),
    ];
    for (tag, before, member, standards, found, kinds) in forms {
        for (when, lib) in [("after", HOLDS_AFTER), ("before", HOLDS_BEFORE)] {
            let case = picked(&format!("candidate-{when}-{tag}"), lib, before, member, PICK);
            each(standards, |compiler, standard, mode| {
                refused_with(&case.run(compiler, standard, &[mode, CLOSED]), found, kinds);
            });
        }
    }
}

/// §1 item 1: a substitution that is dropped in both images, for another set, or that
/// holds in one of them and is not selected, or whose failure is undecided. Each image is right, verify has a
/// derived row for it that no place accepts, and nothing but the item
/// releases it.
#[test]
fn wp908_a_dropped_substitution_is_still_released() {
    let fails = "constexpr int pick(unsigned (&)[2], T) { return 2; }";
    let before = format!("template<int N> struct I {{ }};\n{W}");
    // The front end's account of this failure has a gap, so the row is undecided.
    let open = before.replace("decltype(pick(0u, U()))", "decltype(none(pick(0u, U())))");
    for (what, before, pick, rank, unproven) in [
        ("dropped", &before, fails, "0", 1),
        ("unselected", &before, PICK, "0L", 1),
        ("undecided", &open, fails, "0", 0),
        ("undecided-found", &open, PICK, "0", 0),
    ] {
        let call = format!("W(T(), {rank})");
        for (tag, member) in [
            ("value", format!("static_assert({call}.v == 1);")),
            ("sizeof", format!("static_assert(sizeof({call}) > 0);")),
            ("friend", format!("friend struct I<{call}.v>;")),
        ] {
            let case = picked(&format!("{what}-{tag}"), HOLDS_AFTER, before, &member, pick);
            each(&STANDARDS, |compiler, standard, mode| {
                let ran = case.run(compiler, standard, &[mode, CLOSED]);
                released_with(&ran, compiler, standard, unproven);
            });
        }
    }
}

/// KNOWN WRONG, not a wanted result: in an array bound the front end keeps the
/// expression with the constructor, and the digest writes the bound's value alone
/// (`spec/digest.md` §2.4, site 3). So no record has the other constructor, and the
/// image is published. An operator or a function called there is a row and refused.
#[test]
fn known_wrong_wp908_another_constructor_in_an_array_bound_is_published() {
    for (tag, member) in [
        ("field", "char a[W(T(), 0).v > 0 ? 1 : 2];"),
        ("asserted", "static_assert(sizeof(char[W(T(), 0).v > 0 ? 1 : 2]) == 1);"),
        ("lambda", "static_assert([] { return W(T(), 0).v; }() > 0);"),
        ("lambda-local", "static_assert([] { constexpr int k = W(T(), 0).v; return k > 0; }());"),
        ("lambda-enum", "enum { e = [] { return W(T(), 0).v; }() > 0 };"),
        ("vector", "typedef int V __attribute__((vector_size(W(T(), 0).v > 0 ? 8 : 16))); V v;"),
    ] {
        for (when, lib) in [("after", HOLDS_AFTER), ("before", HOLDS_BEFORE)] {
            let case = picked(&format!("bound-{when}-{tag}"), lib, W, member, PICK);
            each(&STANDARDS[..1], |compiler, standard, mode| {
                released_with(
                    &case.run(compiler, standard, &[mode, CLOSED]),
                    compiler,
                    standard,
                    1,
                );
            });
        }
    }
}

//! A decided record of an instantiation that differs, beside equal code that a
//! moved name is in (WP-908, `spec/landed/migrate/WP-908.md`).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::verdict::FindingKind::DerivedChanged;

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

/// Verify refuses the first image of the reader `file` for rows of which
/// something that was found may differ. No compiler is asked, and nothing moves.
fn refused_unasked(ran: &Ran, file: &str) -> Vec<(String, BTreeSet<String>)> {
    assert_eq!(ran.patch, "", "{}", ran.at);
    let (counters, findings) = judged(ran, file);
    let found = counters.get("found_differs").copied().unwrap_or(0);
    assert!(found > 0, "{}: {counters:?} {findings:?}", ran.at);
    for list in ["emitted", "unconfirmed"] {
        assert!(rows(&ran.summary, list).is_empty(), "{}: {}", ran.at, ran.said);
    }
    differing_sections(ran, file)
}

/// A LOSS: the image is right and refused. Beside the dropped substitution, all
/// that verify recorded is bindings with equal slots and equal rows, so the match
/// or the deduction found what it did. Only their `edges` differ: one more
/// delegation, to that substitution. Bindings have no relaxed digest, so no
/// record that verify compares says so (`WP-908.md` §3).
pub(super) fn edges_only_loss(ran: &Ran, file: &str) {
    let pairs = refused_unasked(ran, file);
    let edges = BTreeSet::from(["edges".to_owned()]);
    let lost = |(name, of): &(String, _)| name.starts_with("bindings in ") && *of == edges;
    assert!(!pairs.is_empty() && pairs.iter().all(lost), "{}: {pairs:?}", ran.at);
    let (counters, _) = judged(ran, file);
    for name in ["found_differs", "refused.no_unit"] {
        assert_eq!(counters.get(name), Some(&(pairs.len() as u64)), "{}: {counters:?}", ran.at);
    }
}

/// The image is wrong in a decided record: a callee, a type, a value or a match.
pub(super) fn found_another(ran: &Ran, file: &str) {
    let pairs = refused_unasked(ran, file);
    let edges = BTreeSet::from(["edges".to_owned()]);
    assert!(pairs.iter().any(|(_, of)| !of.is_empty() && *of != edges), "{}: {pairs:?}", ran.at);
}

/// Verify refuses the image for `derived_changed` rows of the units `names`, no
/// compiler is asked, and nothing moves.
fn refused(ran: &Ran, compiler: &Compiler, standard: &str, names: &[&str]) {
    assert_eq!(ran.patch, "", "{}", ran.at);
    let (counters, findings) = judged(ran, "/m.cpp");
    let mut found: Vec<_> = findings.iter().map(|(kind, name)| (*kind, name.as_str())).collect();
    found.sort_unstable_by_key(|row| row.1);
    let want: Vec<_> = names.iter().map(|name| (DerivedChanged, *name)).collect();
    assert_eq!(found, want, "{}", ran.at);
    // The operand units and the bindings have no relaxed digest.
    for name in ["found_differs", "refused.no_unit"] {
        assert_eq!(counters.get(name), Some(&(names.len() as u64)), "{}: {counters:?}", ran.at);
    }
    // Asked, the reader would be listed in one of the two.
    for list in ["emitted", "unconfirmed"] {
        assert!(rows(&ran.summary, list).is_empty(), "{}: {}", ran.at, ran.said);
    }
    assert_eq!(value(compiler, standard, &ran.root.join("src"), "-O0"), 0, "{}", ran.at);
}

/// §1: the assertion calls `bool(unsigned, acme::X)` after the move and
/// `bool(long, acme::X)` before it. No code shows that.
#[test]
fn wp908_another_callee_in_an_assertion_is_refused_beside_a_moved_name() {
    let case = better("callee", S, "static_assert(legacy::S<1, acme::X>::size == 1);");
    each(&STANDARDS, |compiler, standard, mode| {
        let ran = case.run(compiler, standard, &[mode, CLOSED]);
        refused(&ran, compiler, standard, &["legacy::S<1, acme::X>::<definition>::<operands>"]);
    });
}

/// §1: the same call wherever else a template evaluates it without code, or
/// names it in an operand that is not evaluated.
#[test]
fn wp908_another_callee_that_leaves_no_code_is_refused() {
    const IS: &str = "template<bool B> struct Is { enum { size = B }; };\n";
    const SIZE: &str = "static_assert(legacy::S<1, acme::X>::size == 1);";
    const HEAD: &str = "namespace legacy { template<unsigned N, class T>";
    let forms: [(&str, String, &str, &[&str]); 9] = [
        (
            "enumerator",
            format!("{HEAD} struct S {{ enum {{ size = N <= T(~0U) }}; }}; }}\n"),
            SIZE,
            &["legacy::S<1, acme::X>::size"],
        ),
        (
            "bound",
            format!("{HEAD} struct S {{ char size[N <= T(~0U) ? 1 : 2]; }}; }}\n"),
            "static_assert(sizeof(legacy::S<1, acme::X>) == 1);",
            &["legacy::S<1, acme::X>::size::<operands>"],
        ),
        (
            "member",
            format!("{HEAD} struct S {{ bool size = N <= T(~0U); }}; }}\n"),
            "static_assert(legacy::S<1, acme::X>().size);",
            &["legacy::S<1, acme::X>::size::<default_argument 0>"],
        ),
        (
            "noexcept",
            format!(
                "{HEAD} struct S {{ static constexpr int size() noexcept(N <= T(~0U)) {{ return 1; }} }}; }}\n"
            ),
            "static_assert(noexcept(legacy::S<1, acme::X>::size()));",
            &["legacy::S<1, acme::X>::size()::<exception_spec>::<operands>"],
        ),
        (
            "argument",
            format!("{IS}{HEAD} struct S {{ enum {{ size = Is<(N <= T(~0U))>::size }}; }}; }}\n"),
            SIZE,
            &["legacy::S<1, acme::X>::size::<operands>"],
        ),
        (
            "alias",
            format!("{IS}{HEAD} using S = Is<(N <= T(~0U))>; }}\n"),
            SIZE,
            &["bindings in alias legacy::S<1, acme::X>", "legacy::S::<operands>"],
        ),
        (
            "variable",
            format!("{HEAD} constexpr bool S = N <= T(~0U); }}\n"),
            "static_assert(legacy::S<1, acme::X>);",
            &["legacy::S<1, acme::X>::<definition>"],
        ),
        (
            "decltype",
            S.to_owned(),
            "using Size = decltype(legacy::S<1, acme::X>::size);",
            &["legacy::S<1, acme::X>::<definition>::<operands>"],
        ),
        (
            "sizeof",
            S.to_owned(),
            "static_assert(sizeof(legacy::S<1, acme::X>) > 0);",
            &["legacy::S<1, acme::X>::<definition>::<operands>"],
        ),
    ];
    for (tag, template, uses, names) in &forms {
        let case = better(tag, template, uses);
        each(&STANDARDS, |compiler, standard, mode| {
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            refused(&ran, compiler, standard, names);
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
    for (tag, template, standards, names) in forms {
        let case = better(tag, template, SIZE);
        each(standards, |compiler, standard, mode| {
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            refused(&ran, compiler, standard, names);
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
        assert_eq!(judged(&ran, "/m.cpp").0.get("found_differs"), None, "{}", ran.at);
    });
}

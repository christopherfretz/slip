//! The namespace split drops a candidate that failed substitution.
//! The written built-in shift remains; a viable winner is observable.

use core::fmt::Write as _;

use super::{Fixture, assert_verdict, declare, groups, image, oracle, proc, run_bounded, u64_at};

const CANDIDATE: &str = r"
namespace traits {
template <bool B, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T> using enable_if_t = typename enable_if<B, T>::type;
template <class T> constexpr bool is_reference_v = false;
template <class T> constexpr bool is_reference_v<T&> = true;
template <class T> constexpr bool is_reference_v<T&&> = true;
template <class A, class B> constexpr bool is_base_of_v = __is_base_of(A, B);
template <class T> T &&move(T &x) { return static_cast<T &&>(x); }
}
namespace legacy {
struct raw_ostream {};
template <typename OStream, typename T>
traits::enable_if_t<!traits::is_reference_v<OStream> &&
                     traits::is_base_of_v<raw_ostream, OStream>,
                 OStream &&>
operator<<(OStream &&OS, const T &Value) {
  OS << Value;
  return traits::move(OS);
}
}
";

const DWARF: &str = r"
namespace SPACE::dwarf {
enum Kind { None, Other };
struct Descriptor {
  Kind K;
  static constexpr unsigned Offset = 2;
  unsigned bits() const { return K << Offset; }
};
}
";

const SOURCE: &str = r#"
#include "candidate.h"
#include "dwarf.h"
int main() { return SPACE::dwarf::Descriptor{SPACE::dwarf::Other}.bits(); }
"#;

fn oracle_exit(f: &Fixture, tree: &str) -> i32 {
    let exe = f.path(&format!("{tree}-result"));
    let mut clang = oracle::oracle().link();
    clang.args(["-std=c++17", "-o"]).arg(&exe).arg(f.path(&format!("{tree}/a.cpp")));
    let output = run_bounded(clang);
    assert_eq!(output.code(), Some(0), "{output:?}");
    run_bounded(proc::built(&exe)).code().unwrap()
}

fn verify_split(
    name: &str,
    candidate: &str,
    dwarf: &str,
    pre_exit: i32,
) -> (super::Out, slip_model::json::Value) {
    let f = Fixture::new(name);
    f.both("candidate.h", candidate);
    for (tree, ns) in [("s", "legacy"), ("post", "acme")] {
        f.write(&format!("{tree}/dwarf.h"), &dwarf.replace("SPACE", ns));
        f.write(&format!("{tree}/a.cpp"), &SOURCE.replace("SPACE", ns));
    }
    f.db(&["a.cpp"]);
    let plan = f.parse();
    assert_eq!(oracle_exit(&f, "s"), pre_exit);
    assert_eq!(oracle_exit(&f, "post"), 4);

    f.write("rules.txt", "relocate legacy => :: acme\n");
    let mut roots = Vec::new();
    let mut args = image(&f, &mut roots);
    let mut declaration = args.clone();
    declaration.extend(["--owned", "s", "--readonly", "s/candidate.h"]);
    let decl = declare(&f, &plan, "rules.txt", &declaration);
    assert_eq!(decl.code(), Some(0), "{decl:?}");
    args.extend(["--declared", "d.decl"]);
    f.verify_report(&plan, &args)
}

#[test]
fn wp424_discarded_shift_candidate_keeps_the_builtin_selection() {
    let (out, report) = verify_split("wp424-builtin-shift", CANDIDATE, DWARF, 4);
    assert_verdict(&out, &report, "verified");
    assert_eq!(u64_at(&report, "findings.total"), 0);
}

#[test]
fn wp424_discarded_shift_candidate_keeps_the_specialized_builtin_selection() {
    let pattern = "template <class E> unsigned shift(E e) { return e << 2U; }";
    let dwarf = DWARF.replace("K << Offset", "::shift(K)");
    let candidate = CANDIDATE.replace("namespace legacy {", "namespace legacy::dwarf {");
    let (out, report) =
        verify_split("wp424-specialized-shift", &candidate, &format!("{pattern}\n{dwarf}"), 4);
    assert_verdict(&out, &report, "verified");
    assert_eq!(u64_at(&report, "findings.total"), 0);
}

#[test]
fn wp424_changed_shift_selection_does_not_prove_a_discarded_trial() {
    let candidate = CANDIDATE.replace(
        "struct raw_ostream {};",
        "struct raw_ostream {};\ntemplate <class L> unsigned operator<<(L, unsigned) { return 9; }",
    );
    let (out, report) = verify_split("wp424-viable-shift", &candidate, DWARF, 9);
    assert_verdict(&out, &report, "not_verified");
    assert_failed_attempts(&report);
}

#[test]
fn wp424_discarded_trial_with_an_unnamed_root_stays_gated() {
    let mut additional = String::new();
    // The raw key reaches 17 distinct roots. Kiln names at most 16 of them.
    for i in 0..16 {
        writeln!(additional, "unsigned bits{i}() const {{ return K << Offset; }}").unwrap();
    }
    let dwarf = DWARF.replace("\n};", &format!("\n{additional}}};"));
    let (out, report) = verify_split("wp424-capped-roots", CANDIDATE, &dwarf, 4);
    assert_verdict(&out, &report, "not_verified");
    assert_failed_attempts(&report);
}

fn assert_failed_attempts(report: &slip_model::json::Value) {
    let findings = groups(report);
    for name in ["bindings in alias traits::enable_if_t", "bindings in deduction of template"] {
        assert!(
            findings.iter().any(|(kind, n)| kind == "derived_changed" && n.starts_with(name)),
            "missing {name}: {findings:?}"
        );
    }
}

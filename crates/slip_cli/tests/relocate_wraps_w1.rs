//! W1, the plain wrap (design `docs/design/notes/194r-plain-wrap.md` §2.4 to §2.6
//! and §6; WP-300): exact wrap images, each checked by Clang (pre, post) and by the
//! `slip verify` Cargo built for this target, and the one refusal with its cause
//! note, its pins from the basis and a cure in one round.

#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;

use slip_model::migrate::MigrateRule;
use wraps_driver::{Checked, Files, Variant, Views, clang_check, rule, run_checked};

/// A variant with no named checks.
fn case<'a>(
    name: &'a str,
    policy: &'a str,
    files: Files<'a>,
    views: Option<Views<'a>>,
) -> Variant<'a> {
    Variant {
        class: "w1",
        name,
        policy,
        files,
        views,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }
}

/// The cause notes of round `i`'s wrap refusals.
fn causes(c: &Checked<'_>, i: usize) -> Vec<String> {
    let set = c.rounds[i].edit_set.as_ref().expect("an edit set");
    let mut out: Vec<String> = set
        .reports
        .iter()
        .filter_map(|r| {
            r.report
                .message
                .strip_prefix(b"stay_not_honoured: ")
                .map(|m| String::from_utf8_lossy(m).into_owned())
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A case that wraps in round 1: one round, no refusal, the exact image, Clang
/// and verify pass.
fn assert_wraps(c: &Checked<'_>, file: &str, want: &str) {
    assert_eq!(
        c.rounds.len(),
        1,
        "{:?}",
        c.rounds.iter().map(common::migrate_driver::CaseResult::summary).collect::<Vec<_>>()
    );
    assert!(c.refusals(0).is_empty(), "{:?}", c.refusals(0));
    assert!(!c.rounds[0].edit_set.as_ref().unwrap().insertions.edits.is_empty(), "no wrap");
    assert_eq!(c.post_of(file), want);
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

/// A case whose round 1 refuses the root `stay_not_honoured` with `want` cause
/// notes and the non-empty `pins`, and whose round 2 converges (one-round cure),
/// Clang and verify passing on the final image.
fn assert_refuses_once(c: &Checked<'_>, want: &[&str], pins: &str) {
    assert_eq!(c.rounds.len(), 2, "not a one-round cure: {:?}", c.refusals(0));
    let refusals = c.refusals(0);
    assert_eq!(causes(c, 0), want, "{refusals:?}");
    assert!(
        refusals
            .iter()
            .any(|r| r.starts_with("refuse(stay_not_honoured) ")
                && r.ends_with(&format!(" pin {pins}"))),
        "{refusals:?}"
    );
    assert!(c.refusals(1).is_empty(), "{:?}", c.refusals(1));
    assert!(causes(c, 1).is_empty());
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

const BASIC: &str = "namespace legacy {\nint m1() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\n}\n";

/// The halves (§2.4): `<from>` before the run, `<to>` after it (M18).
#[test]
fn wrap_basic_exact_bytes() {
    let c =
        run_checked(&case("w1-basic", "stay legacy::s()\n", &[("a.cpp", BASIC)], None), &rule());
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme {\nint m1() { return 1; }\n} namespace legacy { int s() { return 2; } } namespace acme {\nint m2() { return 3; }\n}\n",
    );
}

/// WP-329: a nested cut would reopen the attributed ancestor.
#[test]
fn wp329_wrap_refuses_an_attributed_reopen_ancestor() {
    let source = "namespace legacy {
namespace [[deprecated]] outer {
namespace inner {
int m() { return 1; }
int s() { return 2; }
}
}
}
";
    let files = [("a.cpp", source)];
    let c = run_checked(
        &case("wp329-attributed-reopen-ancestor", "stay legacy::outer::inner::s\n", &files, None),
        &rule(),
    );
    assert_refuses_once(&c, &["not_plain:attrs"], "legacy::outer::inner::m()");
    assert_eq!(c.post_of("a.cpp"), source);
}

/// One brace per opening of the chain, outermost first.
#[test]
fn wrap_nested_chain() {
    let c = run_checked(
        &case(
            "w1-nested-chain",
            "stay legacy::a::s()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nnamespace a {\nint m() { return 1; }\nint s() { return 2; }\n}\n}\n",
            )],
            None,
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme {\nnamespace a {\nint m() { return 1; }\n}} namespace legacy { namespace a { int s() { return 2; } }} namespace acme { namespace a {\n}\n}\n",
    );
}

/// A nested-name opening is one brace for all its components (M19).
#[test]
fn wrap_nested_name_opening() {
    let c = run_checked(
        &case(
            "w1-nested-name",
            "stay legacy::a::s()\n",
            &[(
                "a.cpp",
                "namespace legacy::a {\nint m() { return 1; }\nint s() { return 2; }\n}\n",
            )],
            None,
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme::a {\nint m() { return 1; }\n} namespace legacy::a { int s() { return 2; } } namespace acme::a {\n}\n",
    );
}

/// Two runs of one opening, split by a mover: two wraps.
#[test]
fn wrap_two_runs_one_opening() {
    let c = run_checked(
        &case(
            "w1-two-runs",
            "stay legacy::s1()\nstay legacy::s2()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nint s1() { return 1; }\nint m() { return 2; }\nint s2() { return 3; }\n}\n",
            )],
            None,
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme {\n} namespace legacy { int s1() { return 1; } } namespace acme {\nint m() { return 2; }\n} namespace legacy { int s2() { return 3; } } namespace acme {\n}\n",
    );
}

/// A `#define` between two stayers lies inside their run (§2.3).
#[test]
fn wrap_define_inside_run() {
    let c = run_checked(
        &case(
            "w1-define-in-run",
            "stay legacy::s1()\nstay legacy::s2()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nint m() { return 1; }\nint s1() { return 2; }\n#define TWO 2\nint s2() { return TWO; }\n}\n",
            )],
            None,
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme {\nint m() { return 1; }\n} namespace legacy { int s1() { return 2; }\n#define TWO 2\nint s2() { return TWO; } } namespace acme {\n}\n",
    );
}

/// A digraph brace in the opening does not make it non-plain: the halves are
/// synthesized with `{` and `}` (N-E3).
#[test]
fn digraph_opening_wraps() {
    let c = run_checked(
        &case(
            "w1-digraph",
            "stay legacy::s()\n",
            &[("a.cpp", "namespace legacy <%\nint m() { return 1; }\nint s() { return 2; }\n%>\n")],
            None,
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme <%\nint m() { return 1; }\n} namespace legacy { int s() { return 2; } } namespace acme {\n%>\n",
    );
}

/// Two observers with different member sets (a mover under `#ifdef A`) read one
/// run from the basis and write byte-equal halves: one wrap (F2, WB2; M12's wrap
/// side).
#[test]
fn wrap_pins_equal_across_observers() {
    let c = run_checked(
        &case(
            "w1-two-observers",
            "stay legacy::s1()\nstay legacy::s2()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nint s1() { return 1; }\nint s2() { return 2; }\n#ifdef A\nint ma() { return 3; }\n#endif\nint m() { return 4; }\n}\n",
            )],
            Some(&[("a.cpp", &["-DA"]), ("a.cpp", &[])]),
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme {\n} namespace legacy { int s1() { return 1; }\nint s2() { return 2; } } namespace acme {\n#ifdef A\nint ma() { return 3; }\n#endif\nint m() { return 4; }\n}\n",
    );
}

const COND: &str = "namespace legacy {\nint s1() { return 1; }\n#ifdef X\nint s2() { return 2; }\n#endif\nint m() { return 3; }\n}\n";

/// A stayer run ending inside an `#ifdef` splits at its branch boundary.
#[test]
fn conditional_run_splits_at_branch_boundary() {
    let c = run_checked(
        &case(
            "w1-cond",
            "stay legacy::s1()\nstay legacy::s2()\n",
            &[("a.cpp", COND)],
            Some(&[("a.cpp", &["-DX"])]),
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme {\n} namespace legacy { int s1() { return 1; } } namespace acme {\n#ifdef X\n} namespace legacy { int s2() { return 2; } } namespace acme {\n#endif\nint m() { return 3; }\n}\n",
    );
}

/// The reader where the branch is inactive sees neither half of its wrap.
#[test]
fn conditional_run_skips_inactive_branch_in_one_observer() {
    let c = run_checked(
        &case(
            "w1-skipped-stayer",
            "stay legacy::s1()\nstay legacy::s2()\n",
            &[("a.cpp", COND)],
            Some(&[("a.cpp", &["-DX"]), ("a.cpp", &[])]),
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme {\n} namespace legacy { int s1() { return 1; } } namespace acme {\n#ifdef X\n} namespace legacy { int s2() { return 2; } } namespace acme {\n#endif\nint m() { return 3; }\n}\n",
    );
}

/// The q1 reproducer needs both alternatives observed before the forward
/// declaration and definition can move together.
#[test]
fn wp436_conditional_wrap_moves_forward_class_declaration() {
    let fwd = "#pragma once
namespace legacy {
struct Sem;
inline int keep1() { return 1; }
#ifndef ALT
inline int keep2() { return 2; }
#else
inline int keep2() { return 3; }
#endif
inline int other() { return 0; }
}
";
    let main = "#include \"fwd.h\"
namespace legacy {
struct Sem { int v = 1; };
inline int use(const Sem &s) { return s.v; }
}
int main() { return legacy::use(legacy::Sem()) + legacy::keep1() + legacy::keep2() + legacy::other() - 4; }
";
    let files = [("fwd.h", fwd), ("a.cpp", main)];
    let one = run_checked(
        &case(
            "wp436-q1-forward-class-unread",
            "stay legacy::keep1\nstay legacy::keep2\n",
            &files,
            Some(&[("a.cpp", &[])]),
        ),
        &rule(),
    );
    assert_refuses_once(&one, &[], "legacy::Sem, legacy::other()");
    assert_eq!(one.post_of("fwd.h"), fwd);
    check_configuration("wp436-forward-unread-alt", &one, &["-DALT"]);

    let c = run_checked(
        &case(
            "wp436-q1-forward-class",
            "stay legacy::keep1\nstay legacy::keep2\n",
            &files,
            Some(&[("a.cpp", &[]), ("a.cpp", &["-DALT"])]),
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "fwd.h",
        "#pragma once
namespace acme {
struct Sem;
} namespace legacy { inline int keep1() { return 1; } } namespace acme {
#ifndef ALT
} namespace legacy { inline int keep2() { return 2; } } namespace acme {
#else
} namespace legacy { inline int keep2() { return 3; } } namespace acme {
#endif
inline int other() { return 0; }
}
",
    );
    assert!(c.post_of("a.cpp").contains("namespace acme {\nstruct Sem {"));
    assert!(c.post_of("a.cpp").contains("acme::use("));
    assert!(c.post_of("a.cpp").contains("acme::Sem()"));
    check_configuration("wp436-forward-alt", &c, &["-DALT"]);
}

fn check_configuration(tag: &str, c: &Checked<'_>, flags: &[&str]) {
    assert_eq!(clang_check(tag, &c.post, flags, "#include \"a.cpp\"\n"), "ok", "{flags:?}");
}

/// The only observer can take either side of the conditional.
/// The unread twin must have the same namespace as the observed stayer.
#[test]
fn wp436_unread_first_or_last_branch_refuses() {
    for (name, opener) in
        [("wp436-unread-last", "#ifndef ALT"), ("wp436-unread-first", "#ifdef ALT")]
    {
        let chain = format!(
            "{opener}\ninline int keep2() {{ return 2; }}\n#else\ninline int keep2() {{ return 3; }}\n#endif\n"
        );
        let source = format!(
            "namespace legacy {{\ninline int keep1() {{ return 1; }}\n{chain}inline int other() {{ return 0; }}\n}}\nint use() {{ return legacy::keep1() + legacy::keep2() + legacy::other(); }}\n"
        );
        let files = [("a.cpp", source.as_str())];
        let c = run_checked(
            &case(
                name,
                "stay legacy::keep1\nstay legacy::keep2\n",
                &files,
                Some(&[("a.cpp", &[])]),
            ),
            &rule(),
        );
        assert_refuses_once(&c, &[], "legacy::other()");
        assert_eq!(c.post_of("a.cpp"), source);
        check_configuration(name, &c, &["-DALT"]);
    }
}

/// A skipped `#elif` is still a sibling when a branch on either side is
/// taken. Exercise every choice of the sole planning observer.
#[test]
fn wp436_unread_elif_arms_refuse() {
    let chain = "#if defined(FIRST)
int keep() { return 1; }
#elif defined(ALT)
int keep() { return 2; }
#else
int keep() { return 3; }
#endif
";
    let source = format!(
        "namespace legacy {{\nint lead() {{ return 0; }}\n{chain}int tail() {{ return 4; }}\n}}\nint use() {{ return legacy::lead() + legacy::keep() + legacy::tail(); }}\n"
    );
    let files = [("a.cpp", source.as_str())];
    let views: [(&str, &[&str]); 3] = [
        ("wp436-elif-first", &["-DFIRST"]),
        ("wp436-elif-middle", &["-DALT"]),
        ("wp436-elif-last", &[]),
    ];
    for (name, flags) in views {
        let observed = [("a.cpp", flags)];
        let c = run_checked(&case(name, "stay legacy::keep\n", &files, Some(&observed)), &rule());
        assert_refuses_once(&c, &[], "legacy::lead(), legacy::tail()");
        assert_eq!(c.post_of("a.cpp"), source);
        for (_, flags) in views {
            check_configuration(name, &c, flags);
        }
    }
}

/// The unread outer arm includes a dead nested chain with a macro condition.
#[test]
fn wp436_unread_nested_macro_guard_refuses() {
    let source = "#define FEATURE(x) (x)
namespace legacy {
int lead() { return 0; }
#if FEATURE(ALT)
#if FEATURE(INNER)
int keep() { return 1; }
#else
int keep() { return 2; }
#endif
#else
int keep() { return 3; }
#endif
int tail() { return 4; }
}
int use() { return legacy::lead() + legacy::keep() + legacy::tail(); }
";
    let files = [("a.cpp", source)];
    let name = "wp436-unread-nested-macro";
    let c =
        run_checked(&case(name, "stay legacy::keep\n", &files, Some(&[("a.cpp", &[])])), &rule());
    assert_refuses_once(&c, &[], "legacy::lead(), legacy::tail()");
    assert_eq!(c.post_of("a.cpp"), source);
    check_configuration(name, &c, &["-DALT"]);
    check_configuration(name, &c, &["-DALT", "-DINNER"]);
}

/// The active arm contains a mover and a stayer. Refuse the wrap before
/// writing an image that moves the unread twin of the stayer.
#[test]
fn wp436_unread_sibling_with_mover_inside_refuses() {
    let source = "namespace legacy {
#ifndef ALT
int keep() { return 1; }
int inner_mover() { return 2; }
#else
int keep() { return 3; }
#endif
int other() { return 4; }
}
int use() { return legacy::keep() + legacy::other(); }
";
    let files = [("a.cpp", source)];
    let name = "wp436-unread-and-mover";
    let c =
        run_checked(&case(name, "stay legacy::keep\n", &files, Some(&[("a.cpp", &[])])), &rule());
    assert_refuses_once(&c, &[], "legacy::inner_mover(), legacy::other()");
    assert_eq!(c.post_of("a.cpp"), source);
    check_configuration(name, &c, &["-DALT"]);
}

/// Matching directive lines alone cannot prove the C++ scope at a cut.
/// The unread arm opens a namespace whose close lies outside the chain.
#[test]
fn wp436_unread_namespace_crosses_chain_end() {
    let source = "namespace legacy {
inline int keep1() { return 1; }
#ifndef ALT
inline int keep2() { return 2; }
#else
inline int keep2() { return 3; }
namespace shifted {
#endif
inline int other() { return 0; }
#ifdef ALT
}
#endif
}
#ifndef ALT
int use() { return legacy::keep1() + legacy::keep2() + legacy::other(); }
#else
int use() { return legacy::keep1() + legacy::keep2() + legacy::shifted::other(); }
#endif
";
    let files = [("a.cpp", source)];
    let name = "wp436-unread-namespace-crosses-chain";
    let c = run_checked(
        &case(name, "stay legacy::keep1\nstay legacy::keep2\n", &files, Some(&[("a.cpp", &[])])),
        &rule(),
    );
    assert_refuses_once(&c, &[], "legacy::other()");
    assert_eq!(c.post_of("a.cpp"), source);
    check_configuration(name, &c, &["-DALT"]);
}

/// Both macro-guarded arms have distinct stayers. The single emitted header
/// must preserve both arms and put the opaque enum beside its definition.
#[test]
fn wp436_macro_guarded_branches_move_opaque_enum() {
    let fwd = "#ifndef WP436_FWD_H
#define WP436_FWD_H
#define WP436_FEATURE(x) (x)
namespace legacy::detail {
enum OpenFlags : unsigned;
inline int keep() { return 1; }
#if WP436_FEATURE(SELECT)
inline int left() { return 2; }
inline int left_next() { return 3; }
inline int left_mover() { return 4; }
#else
inline int right() { return 3; }
#endif
inline int mover() { return 4; }
}
#endif
";
    let main = "#include \"fwd.h\"
namespace legacy::detail {
enum OpenFlags : unsigned { Flag = 1 };
}
static_assert(sizeof(legacy::detail::OpenFlags) == sizeof(unsigned));
#if WP436_FEATURE(SELECT)
int use() {
    return legacy::detail::left() + legacy::detail::left_next() + legacy::detail::left_mover();
}
#else
int use() { return legacy::detail::right(); }
#endif
";
    let files = [("fwd.h", fwd), ("a.cpp", main)];
    let c = run_checked(
        &case(
            "wp436-opaque-enum-branches",
            "stay legacy::detail::keep\nstay legacy::detail::left\nstay legacy::detail::left_next\nstay legacy::detail::right\n",
            &files,
            Some(&[("a.cpp", &["-DSELECT=1"]), ("a.cpp", &["-DSELECT=0"])]),
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "fwd.h",
        "#ifndef WP436_FWD_H
#define WP436_FWD_H
#define WP436_FEATURE(x) (x)
namespace acme::detail {
enum OpenFlags : unsigned;
} namespace legacy::detail { inline int keep() { return 1; } } namespace acme::detail {
#if WP436_FEATURE(SELECT)
} namespace legacy::detail { inline int left() { return 2; }
inline int left_next() { return 3; } } namespace acme::detail {
inline int left_mover() { return 4; }
#else
} namespace legacy::detail { inline int right() { return 3; } } namespace acme::detail {
#endif
inline int mover() { return 4; }
}
#endif
",
    );
    assert_eq!(c.clang.len(), 2);
    assert!(c.post_of("a.cpp").contains("namespace acme::detail {\nenum OpenFlags"));
    assert!(c.post_of("a.cpp").contains("sizeof(acme::detail::OpenFlags)"));
    assert!(c.post_of("a.cpp").contains("acme::detail::left_mover()"));
}

/// A skipped span can be inside a nested chain, with a different active arm
/// across three observers of the same source.
#[test]
fn wp436_nested_conditional_wraps_stayers_in_each_branch() {
    let src = "namespace legacy {
int keep() { return 1; }
#ifdef OUTER
#ifdef INNER
int inner() { return 2; }
#else
int middle() { return 3; }
#endif
#else
int outer() { return 4; }
#endif
int mover() { return 5; }
}
";
    let files = [("a.cpp", src)];
    let c = run_checked(
        &case(
            "wp436-nested-branches",
            "stay legacy::keep\nstay legacy::inner\nstay legacy::middle\nstay legacy::outer\n",
            &files,
            Some(&[("a.cpp", &["-DOUTER", "-DINNER"]), ("a.cpp", &["-DOUTER"]), ("a.cpp", &[])]),
        ),
        &rule(),
    );
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme {
} namespace legacy { int keep() { return 1; } } namespace acme {
#ifdef OUTER
#ifdef INNER
} namespace legacy { int inner() { return 2; } } namespace acme {
#else
} namespace legacy { int middle() { return 3; } } namespace acme {
#endif
#else
} namespace legacy { int outer() { return 4; } } namespace acme {
#endif
int mover() { return 5; }
}
",
    );
    assert_eq!(c.clang.len(), 3);
}

/// A single declaration crosses a branch boundary. There is no member cut
/// before the common closing text, so the root remains under its old name.
#[test]
fn wp436_conditional_crossing_one_member_refuses() {
    let src = "namespace legacy {
#ifdef SELECT
int keep(
#else
int other(
#endif
) { return 1; }
int mover() { return 2; }
}
";
    let files = [("a.cpp", src)];
    let c = run_checked(
        &case(
            "wp436-cond-in-one-member",
            "stay legacy::keep\n",
            &files,
            Some(&[("a.cpp", &["-DSELECT"])]),
        ),
        &rule(),
    );
    assert_refuses_once(&c, &["cond_imbalance"], "legacy::mover()");
    assert_eq!(c.post_of("a.cpp"), src);
}

/// The inactive observer enters the same physical file twice. Its branch
/// certificate covers one entry only, so it cannot abstain from the wrap.
#[test]
fn wp436_inactive_branch_with_other_file_entry_refuses() {
    let header = "#ifdef OPENS_NAMESPACE
namespace legacy {
#ifdef SELECT
inline int keep() { return 1; }
#endif
inline int mover() { return 2; }
}
#endif
";
    let main = "#define OPENS_NAMESPACE
#include \"fwd.h\"
#undef OPENS_NAMESPACE
#ifndef SELECT
#include \"fwd.h\"
#endif
";
    let files = [("fwd.h", header), ("a.cpp", main)];
    let c = run_checked(
        &case(
            "wp436-inactive-branch-reentry",
            "stay legacy::keep\n",
            &files,
            Some(&[("a.cpp", &["-DSELECT"]), ("a.cpp", &[])]),
        ),
        &rule(),
    );
    assert_refuses_once(&c, &[], "legacy::mover()");
    assert_eq!(c.post_of("fwd.h"), header);
}

/// P-place (M9): a run in a nested opening that one observer skips whole. That
/// observer reads the root, not the run's opening, and refuses `SkippedGroup`;
/// the pins are the basis root movers, the other observer's mover among them.
#[test]
fn skipped_group_observer_refuses() {
    let c = run_checked(
        &case(
            "w1-skipped-opening",
            "stay legacy::a::s()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nint m() { return 1; }\n#ifdef A\nnamespace a {\nint s() { return 2; }\nint n() { return 3; }\n}\n#endif\n}\n",
            )],
            Some(&[("a.cpp", &["-DA"]), ("a.cpp", &[])]),
        ),
        &rule(),
    );
    assert_refuses_once(&c, &["placement:skipped_group"], "legacy::m(), legacy::a::n()");
}

/// P-name over the `namespace` keyword.
#[test]
fn macro_named_namespace_refuses() {
    let src = format!("{BASIC}#define namespace namespace\n");
    let files = [("a.cpp", src.as_str())];
    let c = run_checked(&case("w1-macro-namespace", "stay legacy::s()\n", &files, None), &rule());
    assert_refuses_once(&c, &["macro_name:namespace"], "legacy::m1(), legacy::m2()");
}

/// A macro named the `--to` component, defined anywhere in the unit (here
/// defined and undefined before the opening), is the fold's destination refusal
/// `to_ambiguous` (§4.6) before any map runs: P-name over `--to` (M7) is defence
/// in depth behind it, and the root refuses with the fold's two refusals and no
/// cause note.
#[test]
fn macro_named_to_component_refuses_at_fold() {
    let src = format!("#define acme 1\n#undef acme\n{BASIC}");
    let files = [("a.cpp", src.as_str())];
    let c = run_checked(&case("w1-macro-to", "stay legacy::s()\n", &files, None), &rule());
    assert_eq!(c.rounds.len(), 2, "{:?}", c.refusals(0));
    assert!(causes(&c, 0).is_empty(), "{:?}", causes(&c, 0));
    assert_eq!(
        c.refusals(0),
        [
            "refuse(stay_not_honoured) a.cpp:3:1 pin legacy::m1(), legacy::m2()",
            "refuse(to_ambiguous) a.cpp:3:1 pin legacy::m1(), legacy::m2()",
        ]
    );
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

/// P-name over a chain name (M8; WA-C1 d1): a macro named like the inner opening,
/// defined after it.
#[test]
fn c1_d1() {
    let c = run_checked(
        &case(
            "w1-c1-d1",
            "stay legacy::a::s()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nnamespace a {\nint m() { return 1; }\nint s() { return 2; }\n}\n}\n#define a a\n",
            )],
            None,
        ),
        &rule(),
    );
    assert_refuses_once(&c, &["macro_name:a"], "legacy::a::m()");
}

/// P-open: a root opening whose parent is a linkage specification is not plain.
#[test]
fn linkage_parent_refuses() {
    let src = format!("extern \"C++\" {{\n{BASIC}}}\n");
    let files = [("a.cpp", src.as_str())];
    let c = run_checked(&case("w1-linkage-parent", "stay legacy::s()\n", &files, None), &rule());
    assert_refuses_once(&c, &["not_plain:parent"], "legacy::m1(), legacy::m2()");
}

/// The parent premise reads only the immediate parent (supervisor's question to
/// WP-300): a linkage block further out (`extern "C++" { namespace outer {
/// namespace legacy {`) is refused by P-place, `InsideLinkageOrExport`, at the run.
#[test]
fn linkage_ancestor_refuses_by_placement() {
    let rule = MigrateRule::parse("outer::legacy", "outer::acme").unwrap();
    let c = run_checked(
        &case(
            "w1-linkage-ancestor",
            "stay outer::legacy::s()\n",
            &[(
                "a.cpp",
                "extern \"C++\" {\nnamespace outer {\nnamespace legacy {\nint m() { return 1; }\nint s() { return 2; }\n}\n}\n}\n",
            )],
            None,
        ),
        &rule,
    );
    assert_refuses_once(&c, &["placement:inside_linkage_or_export"], "outer::legacy::m()");
}

/// A chain across files (the root opening in `a.cpp`, the run's opening in an
/// included header) never reaches the map: the stayer lies in the root's
/// `Include` barrier, so no run covers it and the fold refuses the root (H-F),
/// pinning its movers; the cure takes one round.
#[test]
fn cross_file_chain_refuses_at_fold() {
    let c = run_checked(
        &case(
            "w1-cross-file",
            "stay legacy::a::s()\n",
            &[
                ("inner.h", "namespace a {\nint m() { return 1; }\nint s() { return 2; }\n}\n"),
                ("a.cpp", "namespace legacy {\n#include \"inner.h\"\n}\n"),
            ],
            None,
        ),
        &rule(),
    );
    assert_eq!(c.rounds.len(), 2, "{:?}", c.refusals(0));
    assert!(causes(&c, 0).is_empty(), "the map never saw it: {:?}", causes(&c, 0));
    let refusals = c.refusals(0);
    assert_eq!(refusals, ["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::a::m()"]);
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

/// One header read twice in one unit (no guard): P-place answers
/// `MultipleInstances` (WA-E1 i1h).
#[test]
fn e1_i1h() {
    let c = run_checked(
        &case(
            "w1-e1-i1h",
            "stay legacy::s()\n",
            &[
                ("x.h", "namespace legacy {\nint m();\nint s();\n}\n"),
                (
                    "a.cpp",
                    "#include \"x.h\"\n#include \"x.h\"\nint legacy::m() { return 1; }\nint legacy::s() { return 2; }\n",
                ),
            ],
            None,
        ),
        &rule(),
    );
    assert_refuses_once(&c, &["placement:multiple_instances"], "legacy::m()");
}

/// No second reader (194r §2.3, §6): the wrap path reads no source bytes. Its
/// premises are Kiln records; its offsets are Kiln extents and `Unit::token_end`.
/// A source test over `wrap.rs` and the fold's run code (`compute_stayer_runs`
/// through `merge_spans`).
#[test]
fn no_byte_readers_in_wrap_path() {
    const READERS: [&str; 6] =
        ["file_bytes", "as_bytes", "lex_slice", "lex_starts", "is_token_start", ".text("];
    let wrap = include_str!("../../slip_refactor/src/relocate/wrap.rs");
    let fold = include_str!("../../slip_reduce/src/fold.rs");
    let lo = fold.find("\nfn compute_stayer_runs(").expect("the fold's run code");
    let merge = lo + fold[lo..].find("\nfn merge_spans(").expect("merge_spans after the runs");
    let hi = merge + fold[merge..].find("\n}\n").expect("the end of merge_spans") + 3;
    for (name, text) in [("wrap.rs", wrap), ("fold.rs runs", &fold[lo..hi])] {
        for reader in READERS {
            assert!(!text.contains(reader), "{name} reads bytes: `{reader}`");
        }
    }
}

/// A use that finds a using-declaration's shadow in a run: π places the shadow
/// with its using-declaration (Kiln's `shadow_using`), so `legacy::g` is kept and
/// only `h` is rerooted. Before the fix the shadow, which has no extent of its
/// own, read `M` and `legacy::g()` became `acme::g()`, which Clang rejects.
#[test]
fn wrap_using_shadow_found_stays() {
    let dep = "#pragma once\nnamespace dep_ns { inline int g() { return 0; } }\n";
    let x = "#pragma once\n#include \"d.h\"\nnamespace legacy {\nusing ::dep_ns::g;\ninline int h() { return 1; }\n}\n";
    let m = "#include \"x.h\"\nint main() { return legacy::g() + legacy::h() - 1; }\n";
    let files = [("d.h", dep), ("x.h", x), ("m.cpp", m)];
    let c = run_checked(&case("w1-shadow", "stay legacy::g\n", &files, None), &rule());
    assert_wraps(
        &c,
        "x.h",
        "#pragma once\n#include \"d.h\"\nnamespace acme {\n} namespace legacy { using ::dep_ns::g; } namespace acme {\ninline int h() { return 1; }\n}\n",
    );
    assert_eq!(
        c.post_of("m.cpp"),
        "#include \"x.h\"\nint main() { return legacy::g() + acme::h() - 1; }\n"
    );
}

/// The run's rows read in a nested opening by one observer and in the root by the
/// other (M10's shape: P-place's `opening == o` would fail in the first observer).
/// The fold refuses the root first, `include_split` and `stay_not_honoured`, with no
/// cause note, so no map compares the openings; the refusal cures in one round.
#[test]
fn view_dependent_nesting_refuses_at_fold() {
    let c = run_checked(
        &case(
            "w1-view-nesting",
            "stay legacy::s()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nint m0() { return 0; }\n#ifdef A\nnamespace v1 {\n#endif\nint s() { return 1; }\nint m() { return 2; }\n#ifdef A\n}\n#endif\n}\n",
            )],
            Some(&[("a.cpp", &["-DA"]), ("a.cpp", &[])]),
        ),
        &rule(),
    );
    assert_eq!(c.rounds.len(), 2, "{:?}", c.refusals(0));
    assert!(causes(&c, 0).is_empty(), "{:?}", causes(&c, 0));
    let pins = "pin legacy::m0(), legacy::v1::s(), legacy::m(), legacy::v1::m()";
    assert_eq!(
        c.refusals(0),
        [
            format!("refuse(include_split) a.cpp:1:1 {pins}"),
            format!("refuse(stay_not_honoured) a.cpp:1:1 {pins}"),
        ]
    );
    assert!(c.refusals(1).is_empty(), "{:?}", c.refusals(1));
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

/// P-open over the chain (194r §6 `anonymous_chain_refuses`): a run in an unnamed
/// opening of the root has no name to reopen, so the root refuses
/// `not_plain:anonymous`, pins the basis root movers and cures in one round.
#[test]
fn anonymous_chain_refuses() {
    let c = run_checked(
        &case(
            "w1-anonymous-chain",
            "stay legacy::(anonymous namespace)::s()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nint m() { return 1; }\nnamespace {\nint s() { return 2; }\nint n() { return 3; }\n}\n}\nint main() { return legacy::m() + legacy::s() + legacy::n(); }\n",
            )],
            None,
        ),
        &rule(),
    );
    assert_refuses_once(
        &c,
        &["not_plain:anonymous"],
        "legacy::m(), legacy::(anonymous namespace)::n()",
    );
}

/// Comments around a run (194r §6 `wrap_trailing_comment_and_block_comment`): the
/// halves sit at the run's bound tokens (Kiln extents), never inside a comment: the
/// line comment after `m1` stays before the leading half, and the block comment
/// after `s` follows the trailing half.
#[test]
fn wrap_trailing_comment_and_block_comment() {
    let src = "namespace legacy {\nint m1() { return 1; } // one\nint s() { return 2; } /* two */\nint m2() { return 3; }\n}\n";
    let files = [("a.cpp", src)];
    let c = run_checked(&case("w1-comments", "stay legacy::s()\n", &files, None), &rule());
    assert_wraps(
        &c,
        "a.cpp",
        "namespace acme {\nint m1() { return 1; } // one\n} namespace legacy { int s() { return 2; } } namespace acme { /* two */\nint m2() { return 3; }\n}\n",
    );
}

/// `b.inc` of the two-directive cases with its directive paired (WP-343): the
/// nominee `legacy` keeps a part on each side.
const PAIRED_INC: &str =
    "using namespace legacy; using namespace ::acme;\nint g() { return sys::m2(); }\n";

/// The W1 shape of a world-split namespace: `legacy::sys` holds the stayer `s` and
/// the mover `m2`, so the wrap splits its opening.
const SPLIT_SYS: &str = "#pragma once\nnamespace legacy {\nint m() { return 1; }\nnamespace sys {\ninline int s() { return 2; }\ninline int m2() { return 3; }\n}\n}\n";

/// The wrap image of [`SPLIT_SYS`] under `stay legacy::sys::s()`.
const SPLIT_SYS_POST: &str = "#pragma once\nnamespace acme {\nint m() { return 1; }\nnamespace sys {\n}} namespace legacy { namespace sys { inline int s() { return 2; } }} namespace acme { namespace sys {\ninline int m2() { return 3; }\n}\n}\n";

/// WP-300 fix 2 (`step_disagree`): `sys` in `b.inc` is found through two
/// directives (`a.cpp`'s, paired by U1, and `b.inc`'s, kept), each reaching the
/// one namespace `legacy::sys` (Kiln's route records, the found declarations
/// canonical). The kept route leaves `S`, where the image declares no
/// `legacy::sys`: that route is left out, and the step does not disagree. Before
/// the fix: `refuse(route_unseen) b.inc:2:18 pin legacy::sys::m2(), legacy,
/// legacy::sys` (the namespaces pinned too, fix 3). Clang accepts both images.
/// WP-343 (`spec/landed/migrate/WP-343.md`): `b.inc`'s directive is paired too,
/// so no nomination is dropped, `m()` after it is found through its image
/// directive and kept, and verify accepts the image.
#[test]
fn two_directives_one_namespace_absent_side() {
    let t = "#pragma once\nnamespace legacy {\ninline int s() { return 2; }\n}\n";
    let a = "#pragma once\n#include \"t.h\"\nnamespace legacy {\nint m() { return 1; }\nnamespace sys {\ninline int m2() { return 3; }\n}\n}\n";
    let inc = "using namespace legacy;\nint g() { return sys::m2(); }\n";
    let cpp = "#include \"a.h\"\nusing namespace legacy;\nint f() { return sys::m2(); }\n#include \"b.inc\"\nint main() { return f() + g() + m() + s() - 9; }\n";
    let files = [("t.h", t), ("a.h", a), ("b.inc", inc), ("a.cpp", cpp)];
    let c = run_checked(&case("w1-two-dir-absent", "stay legacy::s()\n", &files, None), &rule());
    assert_eq!(c.rounds.len(), 1, "{:?}", c.refusals(0));
    assert!(c.refusals(0).is_empty(), "{:?}", c.refusals(0));
    assert_eq!(c.post_of("b.inc"), PAIRED_INC);
    assert_eq!(
        c.post_of("a.cpp"),
        "#include \"a.h\"\nusing namespace legacy; using namespace ::acme;\nint f() { return sys::m2(); }\n#include \"b.inc\"\nint main() { return f() + g() + m() + s() - 9; }\n"
    );
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

/// WP-300 fix 1 (the opening's sides): the same two directives over a wrapped
/// `legacy::sys`. The world query reads the split opening on both sides, so both
/// routes are dead at the directive and `sys` is respelled `::acme::sys`; before
/// the fix the opening read `M` only and the step disagreed (`route_unseen`).
/// WP-343: both directives are paired, `m()` after `b.inc` is kept, and verify
/// accepts the image.
#[test]
fn w1_two_directives_split_opening() {
    let inc = "using namespace legacy;\nint g() { return sys::m2(); }\n";
    let cpp = "#include \"a.h\"\nusing namespace legacy;\nint f() { return sys::m2(); }\n#include \"b.inc\"\nint main() { return f() + g() + m() + sys::s() - 9; }\n";
    let files = [("a.h", SPLIT_SYS), ("b.inc", inc), ("a.cpp", cpp)];
    let c =
        run_checked(&case("w1-two-dir-split", "stay legacy::sys::s()\n", &files, None), &rule());
    assert_eq!(c.rounds.len(), 1, "{:?}", c.refusals(0));
    assert!(c.refusals(0).is_empty(), "{:?}", c.refusals(0));
    assert_eq!(c.post_of("a.h"), SPLIT_SYS_POST);
    assert_eq!(
        c.post_of("b.inc"),
        "using namespace legacy; using namespace ::acme;\nint g() { return ::acme::sys::m2(); }\n"
    );
    assert_eq!(
        c.post_of("a.cpp"),
        "#include \"a.h\"\nusing namespace legacy; using namespace ::acme;\nint f() { return ::acme::sys::m2(); }\n#include \"b.inc\"\nint main() { return f() + g() + m() + ::legacy::sys::s() - 9; }\n"
    );
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

/// WP-300 fix 1, the one-directive ambiguity: before the fix the paired route read
/// the split opening as `M` only, kept `sys::m2()` behind `using namespace legacy;
/// using namespace ::acme;`, and Clang rejected the image ("reference to 'sys' is
/// ambiguous"; verify `not_verified`). With the opening on both sides the route is
/// dead at the directive and `sys` is respelled: Clang and verify accept the image.
#[test]
fn w1_one_directive_split_opening_respells() {
    let cpp = "#include \"a.h\"\nusing namespace legacy;\nint f() { return sys::m2(); }\nint main() { return f() + m() + sys::s() - 6; }\n";
    let files = [("a.h", SPLIT_SYS), ("a.cpp", cpp)];
    let c =
        run_checked(&case("w1-one-dir-split", "stay legacy::sys::s()\n", &files, None), &rule());
    assert_eq!(c.rounds.len(), 1, "{:?}", c.refusals(0));
    assert!(c.refusals(0).is_empty(), "{:?}", c.refusals(0));
    assert_eq!(c.post_of("a.h"), SPLIT_SYS_POST);
    assert_eq!(
        c.post_of("a.cpp"),
        "#include \"a.h\"\nusing namespace legacy; using namespace ::acme;\nint f() { return ::acme::sys::m2(); }\nint main() { return f() + m() + ::legacy::sys::s() - 6; }\n"
    );
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

/// WP-300 fix 3 (`route_pins`): `relocate_requalify.rs`'s H1 (a `step_disagree`
/// between the namespace `legacy::a` and its alias in the inline `v1`). Only units
/// are pins: the namespaces on the routes are left out, so the alias and the
/// functions are pinned and the cure converges. Before the fix the namespace
/// `legacy` was pinned and round 2's policy failed (`stay legacy names no entity`);
/// in the corpus, the fold's `unit_unknown`.
#[test]
fn route_pins_hold_units_only() {
    let h1 = "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } inline namespace v1 { namespace a = ::legacy::a; } inline int h() { return a::gm(); } }\nint u() { return legacy::a::gm(); }\nint main() { return legacy::h() + u() + legacy::a::ga(); }\n";
    let files = [("a.cpp", h1)];
    let c = run_checked(&case("w1-route-pins", "stay legacy::a::ga\n", &files, None), &rule());
    assert_eq!(
        c.refusals(0),
        [
            "refuse(route_unseen) a.cpp:2:141 pin legacy::a::gm(), legacy::a, legacy::h()",
            "refuse(route_unseen) a.cpp:3:18 pin legacy::a::gm(), legacy::a",
            "refuse(route_unseen) a.cpp:4:41 pin legacy::a",
        ]
    );
    assert_eq!(c.rounds.len(), 2);
    assert!(c.refusals(1).is_empty(), "{:?}", c.refusals(1));
    assert_eq!(c.post_of("a.cpp"), h1);
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

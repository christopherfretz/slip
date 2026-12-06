//! Cause census of LLVM `lib/Support` on main 03a33ebb7 (probes, not for landing
//! as-is). Each case reduces one verify_rejected cause of the corpus run to the
//! harness: it is converged, planned by the engine, built by Clang 19 pre and post,
//! and (verify target) checked by `slip verify`. Each prints its image and verdict
//! (`ZZ03A` lines) and asserts the shape the census claims.

use super::*;

fn zz_show(tag: &str, done: &Done, files: &[(&str, &str)], names: &[&str]) -> Option<Vec<String>> {
    let e = engine(done);
    let rendered: Vec<String> = files
        .iter()
        .map(|(rel, _)| format!("--- {rel}\n{}", engine_text(done, rel)))
        .collect();
    let stays: Vec<String> = names
        .iter()
        .map(|n| format!("{n}={}{:?}", if done.stays(n) { "STAY" } else { "move" }, done.reasons(n)))
        .collect();
    let lines = e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| match o {
        verify_cli::Outcome::Rejected(r) => r.lines.clone(),
        other => vec![format!("{other:?}")],
    });
    eprintln!(
        "ZZ03A {tag}: accepted={} edited={} clang_ok={} verified={:?}\n  stays={stays:?}\n  refusals={:?}\n  verify={lines:#?}\n{}\n{}\n---",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.verified,
        e.refusals,
        done.summary(),
        rendered.join("\n"),
    );
    lines
}

// ----- C1: dependent operator expressions whose definition-time set the split changes

/// `ArrayRef.h`: `ArrayRef` and `DenseMapInfo<ArrayRef<T>>` stay, the free
/// `operator==(ArrayRef<T>, ArrayRef<T>)` moves. `isEqual`'s `LHS == RHS` found
/// that operator at its definition; after the edit neither its definition-time
/// lookup (in `legacy`) nor ADL (associated namespace `legacy`) finds it. No
/// observer instantiates `isEqual`, so every observer builds; `client.cpp`
/// (not an observer) instantiates it and does not compile on the post image.
const C1_ARRAYREF_H: &str = "#pragma once
namespace legacy {
template<class T> struct Ref {
    const T *p;
    bool equals(Ref o) const { return p == o.p; }
};
template<class T> inline bool operator==(Ref<T> a, Ref<T> b) { return a.equals(b); }
template<class T> struct Info;
template<class T> struct Info<Ref<T>> {
    static bool isEqual(Ref<T> a, Ref<T> b) { return a == b; }
};
inline int unrelated() { return 0; }
}
";

#[test]
fn zz03a_c1_staying_holder_loses_its_moving_operator() {
    let files = [
        ("h.h", C1_ARRAYREF_H),
        ("m.cpp", "#include \"h.h\"\nint main() { return legacy::unrelated(); }\n"),
        (
            "client.cpp",
            "#include \"h.h\"\nint main() { int x = 0; legacy::Ref<int> r{&x};\n  return legacy::Info<legacy::Ref<int>>::isEqual(r, r) ? 0 : 1; }\n",
        ),
    ];
    let done = converge(
        "zz03a_c1_arrayref",
        &files,
        &one("m.cpp"),
        "stay legacy::Ref\nstay legacy::Info",
    );
    let lines = zz_show(
        "zz03a_c1_arrayref",
        &done,
        &files,
        &["legacy::Ref", "legacy::Info", "legacy::operator==", "legacy::unrelated()"],
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    assert!(!done.stays("legacy::operator=="), "{}", done.summary());
    // The client that instantiates the staying `isEqual` builds before and not after.
    assert_eq!(case_exits(&done, &["client.cpp"]), (Some(0), None));
    if verify_target() {
        let lines = lines.expect("verify ran");
        assert!(
            lines.iter().any(|l| l.starts_with("finding changed 1 legacy::Info<legacy::Ref<type-parameter-0-0>>::isEqual")),
            "{lines:#?}"
        );
    }
}

/// `operator!=(ArrayRef, ArrayRef)` in `ArrayRef.h`: the holder moves, its
/// dependent `LHS == RHS` found at its definition a `legacy::operator==` that
/// stays. The post-image set (in `acme`) lacks it. Each instantiation still
/// finds the staying operator by ADL when an argument is of a `legacy` class,
/// so the program means the same; verify cannot tell from the pattern (a lost
/// source member, `scoped` 3, passes only in the main file).
const C1_MOVED_H: &str = "#pragma once
namespace legacy {
struct Pinned { int v; };
inline bool operator==(Pinned a, Pinned b) { return a.v == b.v; }
template<class T> inline bool differ(T a, T b) { return !(a == b); }
inline int unrelated() { return 0; }
}
";

#[test]
fn zz03a_c1_moving_holder_loses_a_staying_operator() {
    let files = [
        ("h.h", C1_MOVED_H),
        (
            "m.cpp",
            "#include \"h.h\"\nint main() { legacy::Pinned a{1}, b{1};\n  return legacy::differ(a, b) ? 1 : legacy::unrelated(); }\n",
        ),
    ];
    let done = converge(
        "zz03a_c1_moved_holder",
        &files,
        &one("m.cpp"),
        "stay legacy::Pinned\nstay legacy::operator==",
    );
    let lines = zz_show(
        "zz03a_c1_moved_holder",
        &done,
        &files,
        &["legacy::Pinned", "legacy::operator==", "legacy::differ", "legacy::unrelated()"],
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        let lines = lines.expect("verify ran");
        assert!(lines.iter().any(|l| l.contains("legacy::differ")), "{lines:#?}");
    }
}

/// `StringRef::getAsInteger`'s `static_cast<T>(LLVal) != LLVal` (and
/// `DenseMapInfo<enum>::isEqual`'s `LHS == RHS`, `SmallVector`'s `this->size() + 1`):
/// a staying holder whose dependent operator found, at its definition, operators of
/// moving classes only. Every instantiation that could select one of them has the
/// moving class as an argument, whose associated namespace is now `acme`: ADL finds
/// it. The program means the same; the pattern's set differs.
const C1_STAYING_H: &str = "#pragma once
namespace legacy {
struct Moving { int v; };
inline bool operator!=(Moving a, Moving b) { return a.v != b.v; }
struct Stays {
    template<class T> bool narrows(long long v) const { return static_cast<T>(v) != v; }
};
inline int unrelated() { return 0; }
}
";

#[test]
fn zz03a_c1_staying_holder_loses_an_operator_adl_still_finds() {
    let files = [
        ("h.h", C1_STAYING_H),
        (
            "m.cpp",
            "#include \"h.h\"\nint main() { legacy::Stays s; legacy::Moving a{1}, b{1};\n  return s.narrows<int>(5) || (a != b) ? 1 : legacy::unrelated(); }\n",
        ),
    ];
    let done = converge("zz03a_c1_staying_holder", &files, &one("m.cpp"), "stay legacy::Stays");
    let lines = zz_show(
        "zz03a_c1_staying_holder",
        &done,
        &files,
        &["legacy::Stays", "legacy::Moving", "legacy::operator!=", "legacy::unrelated()"],
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        let lines = lines.expect("verify ran");
        assert!(lines.iter().any(|l| l.contains("narrows")), "{lines:#?}");
    }
}

/// Runs `files` with policy `policy` and observer `m.cpp`, prints the image and
/// verdict, and returns the verify lines (exploratory probes).
fn zz_probe(tag: &str, files: &[(&str, &str)], policy: &str, names: &[&str]) -> (Done, Option<Vec<String>>) {
    let done = converge(tag, files, &one("m.cpp"), policy);
    let lines = zz_show(tag, &done, files, names);
    (done, lines)
}

// ----- R1: kept keys that are not namespace members (`unfit`): run-wide failure

/// `DenseMapInfo<int>` / hidden `operator==` friends: a staying primary whose explicit
/// specialisation and a staying class whose hidden friend the fold exports in
/// `StaySetPart.kept` as their own keys. `slip declare` maps a stayer to its cover
/// (`declare.rs::cover`); the planner's export (`migrate_run.rs::build_declared`,
/// the harness's `planner_kept_for`) does not, and verify counts each `unfit`.
const R1_H: &str = "#pragma once
namespace legacy {
template<class T> struct Info { static int v() { return 0; } };
template<> struct Info<int> { static int v() { return 1; } };
struct S { int x; friend bool operator==(S a, S b) { return a.x == b.x; } };
inline int mv() { return 2; }
}
";

#[test]
fn zz03a_r1_kept_specialisation_and_hidden_friend_are_unfit() {
    let files = [
        ("h.h", R1_H),
        (
            "m.cpp",
            "#include \"h.h\"\nint main() { legacy::S a{1}, b{1};\n  return legacy::Info<int>::v() + legacy::Info<char>::v() + (a == b) + legacy::mv() - 4; }\n",
        ),
    ];
    let (done, lines) = zz_probe(
        "zz03a_r1_kept",
        &files,
        "stay legacy::Info\nstay legacy::S",
        &["legacy::Info", "legacy::Info<int>", "legacy::S", "legacy::mv()"],
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    if verify_target() {
        // Not reduced: the harness path (`kept @<id>` through `slip declare`) verifies.
        assert_eq!(lines.expect("verify ran"), ["Verified"]);
    }
}

// ----- C2: `using namespace legacy;` in a main file, every mover's use requalified

/// `StringRef.cpp`, `DJB.cpp`: the main file's `using namespace llvm;` stays as it
/// is; the planner respells each use of a mover (`::mason::toLower`) instead of
/// pairing the directive. Verify reports the directive (removed `<using_directive
/// legacy>`, added `… (the part the rule moves)`), a nomination the post-image drops.
#[test]
fn zz03a_c2_main_file_directive_unpaired_uses_requalified() {
    let h = "#pragma once
namespace legacy {
inline int toLower(int c) { return c + 1; }
struct Ref { int f() const; };
inline int keep() { return 0; }
}
";
    let m = "#include \"h.h\"\nusing namespace legacy;\nint Ref::f() const { return toLower(1); }\nint main() { Ref r; return r.f() - 2 + keep(); }\n";
    let files = [("h.h", h), ("m.cpp", m)];
    let (done, lines) = zz_probe(
        "zz03a_c2_udir",
        &files,
        "stay legacy::Ref\nstay legacy::keep",
        &["legacy::Ref", "legacy::keep()", "legacy::toLower(int)"],
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    if verify_target() {
        let lines = lines.expect("verify ran");
        assert!(lines.iter().any(|l| l == "finding added 1 <using_directive legacy (the part the rule moves)>"), "{lines:#?}");
        assert!(lines.iter().any(|l| l == "finding removed 1 <using_directive legacy>"), "{lines:#?}");
    }
}

// ----- C3: a content-keyed `static_assert` whose call the planner requalifies

/// `SmallDenseMap`'s `static_assert(isPowerOf2_64(InlineBuckets), …)`: the class stays,
/// `isPowerOf2_64` moves and is respelled `::mason::isPowerOf2_64`. A `static_assert`
/// is keyed by content (digest §3.3: its own digest), so the respelling gives it a
/// new key: removed + added, though it asserts the same thing.
#[test]
fn zz03a_c3_static_assert_respelled_changes_its_content_key() {
    let h = "#pragma once
namespace legacy {
constexpr bool isPow2(unsigned long long v) { return v && !(v & (v - 1)); }
template<unsigned N> struct Small {
    static_assert(isPow2(N), \"N must be a power of two\");
    int a[N];
};
}
";
    let m = "#include \"h.h\"\nint main() { legacy::Small<4> s{}; return s.a[0]; }\n";
    let files = [("h.h", h), ("m.cpp", m)];
    let (done, lines) =
        zz_probe("zz03a_c3_sassert", &files, "stay legacy::Small", &["legacy::Small", "legacy::isPow2"]);
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    if verify_target() {
        let lines = lines.expect("verify ran");
        for want in ["finding added 1 legacy::Small::<static_assert>", "finding removed 1 legacy::Small::<static_assert>", "finding changed 1 legacy::Small"] {
            assert!(lines.iter().any(|l| l == want), "{want}: {lines:#?}");
        }
    }
}

// ----- I-COL: the namespace's `<operands>` part under two namespaces of one key

/// 108 observers: `llvm::<operands>` derived_indeterminate, post only
/// (`digest.indeterminate.collision`). Namespaces merged under one mapped key are no
/// collision (`units.rs::collides`), but their operand parts are (`mark_part_collisions`:
/// the owners are not marked). Candidates for namespace-level operand entries on both
/// sides of the split.
#[test]
fn zz03a_col_namespace_operands_collide_under_the_split() {
    let h = "#pragma once
namespace legacy {
template<class T> struct Box { T v; Box(T x) : v(x) {} };
template<class T> Box(T) -> Box<T>;
extern template struct Box<int>;
static_assert(sizeof(Box<int>) == sizeof(int));
using Alias = Box<decltype(sizeof(int))>;
template<int N> inline int tf() { return N; }
template<> inline int tf<4>() { return 40; }
struct Stay { int x; };
template<class T> struct SBox { T v; SBox(T x) : v(x) {} };
template<class T> SBox(T) -> SBox<T>;
extern template struct SBox<long>;
static_assert(sizeof(SBox<long>) == sizeof(long));
using SAlias = SBox<decltype(sizeof(long))>;
template<int N> inline int sf() { return N; }
template<> inline int sf<4>() { return 41; }
}
";
    let m = "#include \"h.h\"\nint main() { legacy::Box b(1); legacy::SBox s(2L); legacy::Alias a(3); legacy::SAlias c(4);\n  return b.v + (int)s.v + (int)a.v + (int)c.v + legacy::tf<4>() + legacy::sf<4>() - 91; }\n";
    let files = [("h.h", h), ("m.cpp", m)];
    let (done, lines) = zz_probe(
        "zz03a_col",
        &files,
        "stay legacy::Stay\nstay legacy::SBox\nstay legacy::SAlias\nstay legacy::sf",
        &["legacy::Box", "legacy::SBox", "legacy::Stay"],
    );
    let e = engine(&done);
    assert!(e.accepted, "{}", done.summary());
    if verify_target() {
        // Not reduced: these namespace-level declarations give no `<operands>` collision.
        assert_eq!(lines.expect("verify ran"), ["Verified"]);
    }
}

/// R1 variants: the corpus's `unfit` kept keys are `llvm::Expected` (with
/// `~Expected<T>()`), `DenseMapInfo<short, void>` (a primary with a defaulted
/// `Enable`), hidden friends of class templates (`enumerator_result`'s `operator==`,
/// `get`) and CTAD deduction-guide specialisations (`<deduction guide for ArrayRef><char>`).
const R1V_H: &str = "#pragma once
namespace legacy {
template<class T> struct Exp { T v; Exp(T x) : v(x) {} ~Exp<T>() {} };
template<class T, class E = void> struct Info { static int v() { return 0; } };
template<> struct Info<short> { static int v() { return 1; } };
template<class T> struct R { T x; friend bool operator==(R a, R b) { return a.x == b.x; } friend int get(R a) { return 2; } };
template<class T> struct Ref { const T *p; Ref(const T &o) : p(&o) {} };
template<class T> Ref(const T &) -> Ref<T>;
inline int mv() { return 3; }
}
";

#[test]
fn zz03a_r1_variants_unfit_kept_keys() {
    let m = "#include \"h.h\"\nint main() { legacy::Exp<int> e(1); legacy::R<int> a{1}, b{1}; char c = 'c'; legacy::Ref r(c);\n  return e.v + legacy::Info<short>::v() + legacy::Info<int>::v() + (a == b) + get(a) + (*r.p == 'c') + legacy::mv() - 9; }\n";
    let files = [("h.h", R1V_H), ("m.cpp", m)];
    let (done, lines) = zz_probe(
        "zz03a_r1v",
        &files,
        "stay legacy::Exp\nstay legacy::Info\nstay legacy::R\nstay legacy::Ref",
        &["legacy::Exp", "legacy::Info", "legacy::R", "legacy::Ref", "legacy::mv()"],
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    if verify_target() {
        // Not reduced: the same shapes as the corpus's `unfit` keys verify here.
        assert_eq!(lines.expect("verify ran"), ["Verified"]);
    }
}

//! WP-365 (macro-site design, package V1): G-str holds on forwarded macro
//! arguments, with gtest's real assertion chains.
//!
//! Verify-level pairs with hand-written pre and post images and no
//! requalifier: the `OVLY` v2 overlay is built from explicit edits. The
//! fixture header `gstr/gtest_llvm19.h` holds Google Test's own macro
//! definitions, copied verbatim from LLVM 19.1.7's vendored copy, and
//! LLVM's `LLVM_LIKELY`.
//!
//! What the tests pin (`spec/digest.md` §9 G-str, `spec/verify.md` §4.4,
//! `spec/landed/verify/WP-365.md`):
//!
//! - `verified`, with exactly one `strings_changed` note: a respelled name
//!   in an argument that gtest forwards before it stringises it (`#v1`
//!   three hops in, `#condition` one hop in), and a name inside a macro
//!   invocation nested in the argument (`EXPECT_TRUE(LLVM_LIKELY(..))`).
//!   Each test reads Kiln's record to show the stringised tokens are the
//!   forwarded copies it names. Also a paste beside the name, not on it.
//! - `mismatch`, finding `changed`: a stringised copy read at compile time
//!   (`sizeof`, `static_assert`, a template argument), an observer in which
//!   the argument is only stringised, a name whose edge token is pasted
//!   before the argument is stringised, a stringised text that changes by
//!   more than the respelled name, a respelling that binds the forwarded
//!   code copy to another entity, and (a known limit) a name that is the
//!   whole expansion of an invocation nested in the argument.

use super::*;

/// Google Test's assertion macros as LLVM 19.1.7 vendors them (verbatim).
pub(super) const GTEST_LLVM19: &str = include_str!("gtest_llvm19.h");

/// One edit of a pair: `(file, needle, occurrence, replacement, key)`. A
/// `key` names the pre-image entity of a spelled piece; `None` is a literal.
pub(super) type V1Edit<'a> = (&'a str, &'a str, usize, &'a str, Option<&'a str>);

/// A verified or refused pair, folded into a one-round report.
pub(super) struct V1Run {
    pub(super) fx: Fx,
    pub(super) observers: Vec<Observer>,
    pub(super) shards: Vec<Shard>,
    pub(super) rep: Report,
}

impl V1Run {
    pub(super) fn shard(&self, main: &str) -> &Shard {
        let p = self.fx.path(main);
        let i = self.observers.iter().position(|o| o.main.path == p).unwrap();
        &self.shards[i]
    }
}

/// Builds the fixture (`gtest_llvm19.h` plus `files`), maps every observer
/// in `mains` (`(main file, extra flags)`), builds the overlay of `edits`
/// with `slip_apply::build`, verifies each observer and folds the report.
/// Keys are looked up in the first observer's pre-image.
pub(super) fn run_v1(
    name: &str,
    files: &[(&str, &str)],
    mains: &[(&str, &[&str])],
    edits: &[V1Edit<'_>],
) -> V1Run {
    run_v1_with(name, files, mains, edits, &ns_declared("acme", "legacy", vec![]))
}

/// [`run_v1`] under the declared set `declared`.
pub(super) fn run_v1_with(
    name: &str,
    files: &[(&str, &str)],
    mains: &[(&str, &[&str])],
    edits: &[V1Edit<'_>],
    declared: &Declared,
) -> V1Run {
    let mut all: Vec<(&str, &str)> = vec![("gtest_llvm19.h", GTEST_LLVM19)];
    all.extend_from_slice(files);
    let fx = Fx::new(&format!("wp365-{name}"), &all);
    let observers: Vec<Observer> =
        mains.iter().enumerate().map(|(i, (m, flags))| fx.observer(m, flags, i as u64)).collect();
    let pre_ids: Vec<Digest> = observers.iter().map(|o| fx.map_and_publish(o).1).collect();

    let mut keys: Vec<Digest> = Vec::new();
    let mut by_file: Vec<FileEditSpec<'_>> = Vec::new();
    for &(file, needle, occ, repl, key) in edits {
        let piece = if let Some(k) = key {
            keys.push(fx.pre_key(&observers[0], k));
            spelled(keys.len() - 1, repl)
        } else {
            lit(repl)
        };
        match by_file.iter_mut().find(|(f, _)| *f == file) {
            Some((_, v)) => v.push((needle, occ, piece)),
            None => by_file.push((file, vec![(needle, occ, piece)])),
        }
    }
    let (overlay, ovly_id) = fx.build_overlay(&by_file, keys);
    let mut shards = Vec::new();
    let mut decl_id = None;
    for o in &observers {
        let (s, d) = fx.verify_overlay(o, ovly_id, &overlay, declared.clone());
        shards.push(s);
        decl_id = Some(d);
    }
    let folded: Vec<(&Observer, &Shard, Digest)> =
        observers.iter().zip(&shards).zip(&pre_ids).map(|((o, s), id)| (o, s, *id)).collect();
    let rep = fx.fold_overlay(ovly_id, &overlay, declared, decl_id.unwrap(), false, &folded);
    V1Run { fx, observers, shards, rep }
}

/// A one-file pair on `a.cpp` (which includes the gtest fixture).
pub(super) fn run_v1_one(
    name: &str,
    src: &str,
    edits: &[(&str, usize, &str, Option<&str>)],
) -> V1Run {
    let edits: Vec<V1Edit<'_>> =
        edits.iter().map(|&(n, occ, r, k)| ("a.cpp", n, occ, r, k)).collect();
    run_v1(name, &[("a.cpp", src)], &[("a.cpp", &[])], &edits)
}

/// The note lines of §7.1 `strings_changed` in the report's text.
pub(super) fn string_note_lines(rep: &Report) -> Vec<String> {
    rep.to_text()
        .lines()
        .filter(|l| l.starts_with("note: stringised argument changed"))
        .map(str::to_owned)
        .collect()
}

/// `verified` in the observer and the run, with exactly one
/// `strings_changed` note (one key, one string site).
pub(super) fn assert_verified_one_note(tag: &str, run: &V1Run, main: &str) {
    let s = run.shard(main);
    let v = s.verdict.as_ref().unwrap_or_else(|| panic!("{tag}: no verdict: {:?}", s.outcome));
    assert_eq!(v.kind, VerdictKind::Verified, "{tag}: {v:?}");
    assert_eq!(
        run.rep.verdict(),
        RunVerdict::Verified,
        "{tag}: run verdict\n{}",
        run.rep.to_text()
    );
    assert_eq!(run.rep.strings_changed(), 1, "{tag}: strings.changed");
    assert_eq!(run.rep.string_markers(), 1, "{tag}: strings.markers");
    let notes = string_note_lines(&run.rep);
    assert_eq!(notes.len(), 1, "{tag}: one strings_changed note: {notes:?}");
}

/// `mismatch` in the observer with a `changed` finding on the unit named
/// `unit` (and no other), no string note, and a run that is not verified.
pub(super) fn assert_mismatch_changed_on(tag: &str, run: &V1Run, main: &str, unit: &str) {
    let s = run.shard(main);
    let v = s.verdict.as_ref().unwrap_or_else(|| panic!("{tag}: no verdict: {:?}", s.outcome));
    assert_eq!(v.kind, VerdictKind::Mismatch, "{tag}: {v:?}");
    let changed: Vec<&str> = v
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Changed)
        .map(|f| f.name.as_str())
        .collect();
    assert!(changed.iter().any(|n| n.contains(unit)), "{tag}: `{unit}` changed: {:?}", v.findings);
    assert!(changed.iter().all(|n| n.contains(unit)), "{tag}: only `{unit}`: {:?}", v.findings);
    assert_ne!(run.rep.verdict(), RunVerdict::Verified, "{tag}: run verdict");
    let strings: u64 = s.relaxed.as_ref().map_or(0, |r| r.iter().map(|a| a.strings).sum());
    assert_eq!(strings, 0, "{tag}: no string site may be accepted in this observer");
}

/// For the stringised literal of `text` in observer `o`'s pre-image, the
/// macros Kiln's record says the argument token spelled `tok` went through:
/// the macro whose `#` made the literal, then each argument hop from that
/// invocation's argument back to the file, innermost first. Read from
/// Kiln's `PpRecord` by `slip_digest`'s diagnostic, which finds the `#`
/// through condition 2's own path; nothing is derived here.
fn stringised_from(o: &Observer, text: &str, tok: &str) -> Vec<String> {
    let found = Fx::parse_pre(o, |unit, _| {
        slip_digest::relax_str::stringised_arg_hops(unit, text.as_bytes())
    });
    assert_eq!(found.len(), 1, "one stringised literal `{text}`: {found:?}");
    let (hash_macro, toks) = &found[0];
    let t = toks
        .iter()
        .find(|t| t.spelling == tok.as_bytes())
        .unwrap_or_else(|| panic!("no token `{tok}` in `{text}`: {toks:?}"));
    assert!(t.from_file, "`{tok}` in `{text}` is written in a file: {t:?}");
    let mut chain = vec![hash_macro.clone()];
    chain.extend(t.hops.iter().cloned());
    chain
}

// ---------------------------------------------------------------------------
// Verified, one note each
// ---------------------------------------------------------------------------

const EQ_SRC: &str = "\
#include \"gtest_llvm19.h\"
namespace legacy { namespace fs { int current_path(int x); int other_path(int x); } }
void check(int x) {
  EXPECT_EQ(legacy::fs::current_path(x), 0);
}
";

/// Macro-site design V1, `EXPECT_EQ` -> `EXPECT_PRED_FORMAT2` ->
/// `GTEST_PRED_FORMAT2_`: `#v1` stringises a copy of the written argument
/// forwarded through two invocations; the code copy lands in the call
/// three invocations in. `verified`, one note. The same through
/// `ASSERT_EQ` (four invocations). `spec/digest.md` §9 condition 2 and 4,
/// `spec/verify.md` §4.4.
#[test]
fn vr_gstr_gtest_eq_three_hops() {
    let edits = [
        ("legacy", 0, "acme", None),
        (
            "legacy::fs::current_path",
            0,
            "acme::fs::current_path",
            Some("legacy::fs::current_path(int)"),
        ),
    ];
    let run = run_v1_one("eq-three-hops", EQ_SRC, &edits);
    assert_eq!(
        stringised_from(&run.observers[0], "legacy::fs::current_path(x)", "legacy"),
        ["GTEST_PRED_FORMAT2_", "EXPECT_PRED_FORMAT2", "EXPECT_EQ"],
    );
    assert_verified_one_note("eq", &run, "a.cpp");

    let assert_src = EQ_SRC.replace("EXPECT_EQ", "ASSERT_EQ");
    let run = run_v1_one("assert-eq-four-hops", &assert_src, &edits);
    assert_eq!(
        stringised_from(&run.observers[0], "legacy::fs::current_path(x)", "legacy"),
        ["GTEST_PRED_FORMAT2_", "ASSERT_PRED_FORMAT2", "GTEST_ASSERT_EQ", "ASSERT_EQ"],
    );
    assert_verified_one_note("assert-eq", &run, "a.cpp");

    // The forwarded code copy is compared: a respelling that names another
    // entity (with the obligation's key) is `changed`, never noted.
    let run = run_v1_one(
        "eq-three-hops-binding",
        EQ_SRC,
        &[
            ("legacy", 0, "acme", None),
            (
                "legacy::fs::current_path",
                0,
                "acme::fs::other_path",
                Some("legacy::fs::current_path(int)"),
            ),
        ],
    );
    assert_mismatch_changed_on("eq-binding", &run, "a.cpp", "check");

    // The stringised text changes by more than the respelled name (`#v2`'s
    // `0` becomes `00`, the same value in code): strict.
    let run = run_v1_one(
        "eq-three-hops-more-text",
        EQ_SRC,
        &[
            ("legacy", 0, "acme", None),
            (
                "legacy::fs::current_path",
                0,
                "acme::fs::current_path",
                Some("legacy::fs::current_path(int)"),
            ),
            ("0);", 0, "00);", None),
        ],
    );
    assert_mismatch_changed_on("eq-more-text", &run, "a.cpp", "check");
}

const TRUE_SRC: &str = "\
#include \"gtest_llvm19.h\"
namespace legacy { namespace fs { bool exists(int x); } }
void check(int x) {
  EXPECT_TRUE(legacy::fs::exists(x));
}
";

/// Macro-site design V1, `EXPECT_TRUE` -> `GTEST_EXPECT_TRUE`'s
/// `#condition`: the stringised copy is one invocation in, the code copy
/// two (`GTEST_TEST_BOOLEAN_`). `verified`, one note; the same through
/// `ASSERT_TRUE`. `spec/digest.md` §9, `spec/verify.md` §4.4.
#[test]
fn vr_gstr_gtest_true_stringize_one_hop_in() {
    let edits = [
        ("legacy", 0, "acme", None),
        ("legacy::fs::exists", 0, "acme::fs::exists", Some("legacy::fs::exists(int)")),
    ];
    let run = run_v1_one("true-one-hop", TRUE_SRC, &edits);
    assert_eq!(
        stringised_from(&run.observers[0], "legacy::fs::exists(x)", "legacy"),
        ["GTEST_EXPECT_TRUE", "EXPECT_TRUE"],
    );
    assert_verified_one_note("true", &run, "a.cpp");

    let assert_src = TRUE_SRC.replace("EXPECT_TRUE", "ASSERT_TRUE");
    let run = run_v1_one("assert-true-one-hop", &assert_src, &edits);
    assert_eq!(
        stringised_from(&run.observers[0], "legacy::fs::exists(x)", "legacy"),
        ["GTEST_ASSERT_TRUE", "ASSERT_TRUE"],
    );
    assert_verified_one_note("assert-true", &run, "a.cpp");

    // A space added inside the argument changes `#condition` by more than
    // the name: strict.
    let run = run_v1_one(
        "true-one-hop-more-text",
        TRUE_SRC,
        &[
            ("legacy", 0, "acme", None),
            ("legacy::fs::exists", 0, "acme::fs::exists", Some("legacy::fs::exists(int)")),
            ("(x));", 0, "( x));", None),
        ],
    );
    assert_mismatch_changed_on("true-more-text", &run, "a.cpp", "check");
}

const NESTED_SRC: &str = "\
#include \"gtest_llvm19.h\"
namespace legacy { extern bool x; }
void check() {
  EXPECT_TRUE(LLVM_LIKELY(legacy::x));
}
";

/// Macro-site design V1, a name inside an invocation nested in the
/// argument: `EXPECT_TRUE(LLVM_LIKELY(legacy::x))`. `EXPECT_TRUE` expands
/// its argument before it forwards it, so `#condition` stringises
/// `LLVM_LIKELY`'s expansion, which holds the copy of `legacy::x`:
/// `"__builtin_expect((bool)(legacy::x), true)"`. `verified`, one note.
#[test]
fn vr_gstr_invocation_nested_in_arg() {
    let edits = [("legacy", 0, "acme", None), ("legacy::x", 0, "acme::x", Some("legacy::x"))];
    let run = run_v1_one("nested-in-arg", NESTED_SRC, &edits);
    assert_eq!(
        stringised_from(&run.observers[0], "__builtin_expect((bool)(legacy::x), true)", "legacy"),
        ["GTEST_EXPECT_TRUE", "EXPECT_TRUE", "LLVM_LIKELY"],
    );
    assert_verified_one_note("nested", &run, "a.cpp");

    // The nested copy is compared: another entity is `changed`.
    let src = NESTED_SRC.replace("extern bool x;", "extern bool x; extern bool y;");
    let run = run_v1_one(
        "nested-in-arg-binding",
        &src,
        &[("legacy", 0, "acme", None), ("legacy::x", 0, "acme::y", Some("legacy::x"))],
    );
    assert_mismatch_changed_on("nested-binding", &run, "a.cpp", "check");
}

// ---------------------------------------------------------------------------
// Strict: mismatch changed
// ---------------------------------------------------------------------------

/// Macro-site design proof `a2`: a stringised copy whose size is read at
/// compile time is compared by value (`spec/digest.md` §9 condition 1),
/// whatever reads it: an array bound, a `static_assert` condition, a
/// template argument. The argument also has a code copy (`sizeof(x)`), so
/// the obligation holds and only the read makes the unit differ. The
/// `EXPECT_EQ` in another function of the same file stays a note.
#[test]
fn vr_gstr_sized_literal_strict() {
    let head = "\
#include \"gtest_llvm19.h\"
namespace legacy { namespace fs { int cur(); } }
#define TEXT_SIZE(x) (sizeof(x) + sizeof(#x))
template <unsigned long N> struct Len {};
void eq() { EXPECT_EQ(legacy::fs::cur(), 7); }
";
    for (case, body) in [
        ("bound", "void sized() { char b[TEXT_SIZE(legacy::fs::cur())]; (void)b; }\n"),
        ("static-assert", "void sized() { static_assert(TEXT_SIZE(legacy::fs::cur()) > 4); }\n"),
        ("template-arg", "void sized() { Len<TEXT_SIZE(legacy::fs::cur())> l; (void)l; }\n"),
    ] {
        let src = format!("{head}{body}");
        let run = run_v1_one(
            &format!("sized-{case}"),
            &src,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::fs::cur", 0, "acme::fs::cur", Some("legacy::fs::cur()")),
                ("legacy::fs::cur", 1, "acme::fs::cur", Some("legacy::fs::cur()")),
            ],
        );
        let s = run.shard("a.cpp");
        let v = s.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "{case}: {v:?}");
        let changed: Vec<&str> = v
            .findings
            .iter()
            .filter(|f| f.kind == FindingKind::Changed)
            .map(|f| f.name.as_str())
            .collect();
        assert!(
            !changed.is_empty() && changed.iter().all(|n| n.contains("sized")),
            "{case}: only the sized unit changes: {:?}",
            v.findings
        );
        assert_ne!(run.rep.verdict(), RunVerdict::Verified, "{case}");
        // `eq`'s `#v1` is still a note: the sized read is what is strict.
        assert_eq!(run.rep.strings_changed(), 1, "{case}: eq() noted");
    }
}

/// Macro-site design proof `a4`: an observer in which the argument is only
/// stringised. No code names anything there, so on the post side the
/// obligation is not held in this observer, which keeps the literal strict.
/// On the pre side the claim check (`spec/verify.md` §4.4) would refuse it
/// too; that check is pinned on its own by
/// `vr_gstr_whole_expansion_name_in_nested_arg_strict`. Alone
/// (the obligation is then unseen) and beside another observer that does
/// compile a code copy of the same bytes (which verifies, with its note).
#[test]
fn vr_gstr_stringize_only_observer_changed() {
    let a4 = "\
namespace legacy { struct T {}; }
#define NAME_OF(x) #x
const char *name_of() { return NAME_OF(legacy::T); }
";
    let run = run_v1(
        "stringize-only",
        &[("a.cpp", a4)],
        &[("a.cpp", &[])],
        &[
            ("a.cpp", "legacy", 0, "acme", None),
            ("a.cpp", "legacy::T", 0, "acme::T", Some("legacy::T")),
        ],
    );
    assert_mismatch_changed_on("a4", &run, "a.cpp", "name_of");

    // Two observers of one header; only `code.cpp` has a code copy.
    let h = "\
namespace legacy { struct T {}; }
#ifdef WITH_CODE
#define NAME_OF(x) (sizeof(x) ? #x : \"\")
#else
#define NAME_OF(x) #x
#endif
inline const char *name_of() { return NAME_OF(legacy::T); }
";
    let run = run_v1(
        "stringize-only-two-observers",
        &[
            ("h.h", h),
            (
                "code.cpp",
                "#define WITH_CODE\n#include \"h.h\"\nconst char *c() { return name_of(); }\n",
            ),
            ("text.cpp", "#include \"h.h\"\nconst char *t() { return name_of(); }\n"),
        ],
        &[("code.cpp", &[]), ("text.cpp", &[])],
        &[
            ("h.h", "legacy", 0, "acme", None),
            ("h.h", "legacy::T", 0, "acme::T", Some("legacy::T")),
        ],
    );
    let code = run.shard("code.cpp").verdict.as_ref().unwrap();
    assert_eq!(code.kind, VerdictKind::Verified, "code observer: {code:?}");
    assert_mismatch_changed_on("a4-two-observers", &run, "text.cpp", "name_of");
}

/// A name whose edge token is pasted (`x ## _n`, `k_ ## x`) before the
/// pasted argument is stringised: the made token holds part of the name, so
/// no run of edited tokens covers the whole respelled name
/// (`spec/digest.md` §9 condition 5) and the literal stays strict. The
/// argument also has a plain code copy, so the obligation holds.
#[test]
fn vr_gstr_pasted_then_stringized_strict() {
    for (case, def) in [
        // "legacy::v_n"
        ("last-token", "#define CHECK_N(x) ((x) ? (void)0 : fail(STR(x ## _n)))"),
        // "k_legacy::v"
        ("first-token", "#define CHECK_N(x) ((x) ? (void)0 : fail(STR(k_ ## x)))"),
    ] {
        let src = format!(
            "\
namespace legacy {{ int v = 1; }}
void fail(const char *);
#define STR_(s) #s
#define STR(s) STR_(s)
{def}
void check() {{ CHECK_N(legacy::v); }}
"
        );
        let run = run_v1(
            &format!("pasted-{case}"),
            &[("a.cpp", &src)],
            &[("a.cpp", &[])],
            &[
                ("a.cpp", "legacy", 0, "acme", None),
                ("a.cpp", "legacy::v", 0, "acme::v", Some("legacy::v")),
            ],
        );
        assert_mismatch_changed_on(case, &run, "a.cpp", "check");
    }
}

/// The control for `vr_gstr_pasted_then_stringized_strict`: a paste beside
/// the name, not on it (`k_ ## x` with the argument `0 + legacy::v`; proof
/// `a3` interior). The name's tokens pass through the paste unjoined and
/// are stringised from the file, so the text changes by exactly the
/// respelled name and the code copy (`k_0 + acme::v`) is compared:
/// `verified`, one note. The requalifier refuses this shape until Kiln
/// records each token's fate (macro-site design A1, A3); verify accepts it.
#[test]
fn vr_gstr_pasted_interior_then_stringized_verified() {
    let src = "\
namespace legacy { int v = 1; }
int k_0 = 0;
void fail(const char *);
#define STR_(s) #s
#define STR(s) STR_(s)
#define CHECK_TAIL(x) ((k_ ## x) ? (void)0 : fail(STR(k_ ## x)))
void check() { CHECK_TAIL(0 + legacy::v); }
";
    let run = run_v1(
        "pasted-interior",
        &[("a.cpp", src)],
        &[("a.cpp", &[])],
        &[
            ("a.cpp", "legacy", 0, "acme", None),
            ("a.cpp", "legacy::v", 0, "acme::v", Some("legacy::v")),
        ],
    );
    assert_eq!(
        stringised_from(&run.observers[0], "k_0 + legacy::v", "legacy"),
        ["STR_", "STR", "CHECK_TAIL"]
    );
    assert_verified_one_note("pasted-interior", &run, "a.cpp");
}

/// Beside `vr_gstr_invocation_nested_in_arg`: a name that is the whole
/// expansion of a nested invocation, `ASSERT(F(legacy::f)())` with
/// `#define F(x) x`. Kiln's range for the name's tokens (KM-2, WP-369) is
/// the argument's bytes `legacy::f`, the edit's, so the pre-image claim
/// (an exact written range, `spec/verify.md` §4.4) holds and the
/// stringised literal `"F(legacy::f)()"` is one `strings_changed` note.
/// (Before KM-2 the range was the invocation `F(legacy::f)`: the claim
/// did not hold and the literal stayed strict, `changed`.)
#[test]
fn vr_gstr_whole_expansion_name_in_nested_arg() {
    let src = "\
namespace legacy { int f(); }
void fail(const char *);
#define F(x) x
#define ASSERT(e) ((e) ? (void)0 : fail(#e))
void check() { ASSERT(F(legacy::f)()); }
";
    let run = run_v1(
        "whole-expansion-nested",
        &[("a.cpp", src)],
        &[("a.cpp", &[])],
        &[
            ("a.cpp", "legacy", 0, "acme", None),
            ("a.cpp", "legacy::f", 0, "acme::f", Some("legacy::f()")),
        ],
    );
    assert_verified_one_note("whole-expansion", &run, "a.cpp");
}

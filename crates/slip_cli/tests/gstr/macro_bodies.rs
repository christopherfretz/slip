//! WP-369 (macro-site design, package V2): spelled obligations and G-str
//! on names spelled in a replacement list (tier 2, Kiln's `written_range`
//! `Place::Body`).
//!
//! Verify-level pairs with hand-written edits and no requalifier, as in
//! `macro_args.rs`: the `OVLY` v2 overlay is built with `slip_apply::build`
//! from explicit edits, here edits inside a `#define`'s replacement list.
//!
//! What the tests pin (`spec/verify.md` §10.2, `spec/digest.md` §9
//! condition 5, `docs/wp/WP-369.md`):
//!
//! - an obligation on a name in a replacement list is answered by the
//!   reference of every expansion of the definition. Each resolved answer
//!   must have the key and each dependent comparison must hold. A definition
//!   never expanded gives no answer;
//! - a name in a replacement list that gtest stringises (`F` shape) is a
//!   note, and one that only `XSTR` stringises is strict;
//! - a redefinition left unedited beside an edited one is not verified;
//! - a verify job whose declared set has no rule still asks Kiln for the
//!   preprocessing record when the overlay carries a spelled obligation,
//!   so a body range is seen (WP-369 review round 1, F4);
//! - a post-image whose `#define` an edit broke with a line break is not
//!   verified (apply refuses to write one, `spec/edits.md` §7.1; this pins
//!   that verify does not accept it either);
//! - (WP-373) an observer whose only use of the body is a stringisation or
//!   a directive rejects the edit that the requalifier refuses there
//!   (`stringized_only`, `directive_use`).

use super::macro_args::{
    V1Run, assert_mismatch_changed_on, run_v1, run_v1_one, run_v1_with, string_note_lines,
};
use super::*;

/// The shard's section 26 as `(seen, held, failed)` counts.
fn spellings(run: &V1Run, main: &str) -> (u64, u64, u64) {
    let s = run.shard(main);
    let sp = s.spellings.as_ref().unwrap_or_else(|| panic!("no spellings: {:?}", s.outcome));
    (sp.seen, sp.held.iter().map(|h| h.count).sum(), sp.failed.len() as u64)
}

/// The shard's verdict kind.
fn verdict(run: &V1Run, main: &str) -> VerdictKind {
    let s = run.shard(main);
    s.verdict.as_ref().unwrap_or_else(|| panic!("no verdict: {:?}", s.outcome)).kind
}

// ---------------------------------------------------------------------------
// §10.2: obligations on a body range
// ---------------------------------------------------------------------------

const EVERY_SRC: &str = "\
namespace legacy { int f(int x); }
#define CALL_F(x) legacy::f(x)
int a(int x) { return CALL_F(x); }
int b(int x) { return CALL_F(x + 1); }
int c(int x) { return CALL_F(2 * x); }
";

/// §10.2: the obligation on `legacy::f` in `CALL_F`'s replacement list is
/// answered by the reference of each of its three expansions, all at the
/// one body range; each has the key, so it holds and the pair verifies.
#[test]
fn vr_oblig_t2_every_expansion_answers() {
    let run = run_v1_one(
        "t2-every-expansion",
        EVERY_SRC,
        &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f(int)"))],
    );
    assert_eq!(spellings(&run, "a.cpp"), (1, 1, 0));
    assert_eq!(verdict(&run, "a.cpp"), VerdictKind::Verified);
    assert_eq!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
}

/// WP-369 review round 1 (F4): a verify job whose declared set has no rule
/// and whose overlay carries one spelled obligation on a name in a
/// replacement list (a spelled no-op of `legacy::f` in `CALL`'s body). The
/// body range is Kiln's `PpRecord::written_range`, so the job must ask for
/// the record although no rule does (`verify_job.rs`: `pp_record` under any
/// spelled obligation): the obligation is seen and holds, and the run
/// verifies.
#[test]
fn vr_oblig_t2_no_rules_spelled_body_obligation_verifies() {
    let src = "namespace legacy { int f(int x); }\n#define CALL(x) legacy::f(x)\n\
               int a() { return CALL(1); }\n";
    let declared = Declared::new(vec![], vec![], vec![], vec![]).unwrap();
    let edits = [("a.cpp", "legacy::f", 0, "legacy::f", Some("legacy::f(int)"))];
    let run = run_v1_with("t2-no-rules", &[("a.cpp", src)], &[("a.cpp", &[])], &edits, &declared);
    assert_eq!(spellings(&run, "a.cpp"), (1, 1, 0));
    assert_eq!(verdict(&run, "a.cpp"), VerdictKind::Verified);
    assert_eq!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
}

/// §10.2: one expansion's reference with another key fails the obligation
/// (`HANDLE` expanded in `legacy` and in `other`, where `handle_it` is
/// `other::handle_it`). The edit is a spelled no-op, so nothing else differs.
#[test]
fn vr_oblig_t2_one_expansion_other_key_fails() {
    let src = "\
namespace legacy { int handle_it(int x); }
namespace other { int handle_it(int x); }
#define HANDLE(x) handle_it(x)
namespace legacy { int a(int x) { return HANDLE(x); } }
namespace other { int b(int x) { return HANDLE(x); } }
";
    let edits = [
        ("legacy", 0, "acme", None),
        ("legacy", 1, "acme", None),
        ("handle_it", 2, "handle_it", Some("legacy::handle_it(int)")),
    ];
    let run = run_v1_one("t2-other-key", src, &edits);
    assert_eq!(spellings(&run, "a.cpp"), (1, 0, 1));
    let failed = &run.shard("a.cpp").spellings.as_ref().unwrap().failed[0];
    assert!(failed.name.contains("other::handle_it"), "found: {failed:?}");
    // The digests agree (the edit is a no-op): the failed obligation alone
    // keeps the run from verifying.
    assert_eq!(verdict(&run, "a.cpp"), VerdictKind::Verified);
    assert_ne!(run.rep.verdict(), RunVerdict::Verified);
}

/// The second expansion is an uninstantiated dependent call. The bare
/// name has a recorded empty lookup with ADL pending in both images.
#[test]
fn wp536_one_concrete_and_one_uninstantiated_expansion() {
    let src = "\
namespace legacy { int handle_it(int x); }
#define HANDLE(x) handle_it(x)
namespace legacy { int a(int x) { return HANDLE(x); } }
template <class T> int t(T x) { return HANDLE(x); }
";
    let edits = [
        ("legacy", 0, "acme", None),
        ("legacy", 1, "acme", None),
        ("handle_it", 1, "handle_it", Some("legacy::handle_it(int)")),
    ];
    let run = run_v1_one("t2-unresolved", src, &edits);
    assert_eq!(spellings(&run, "a.cpp"), (1, 1, 0));
    assert!(run.rep.to_text().contains("spelling never_instantiated"));
    assert_eq!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());

    // A single qualified function resolves directly in both post-image
    // expansions. Its matching key cannot erase the pre-image pattern.
    let mut direct = edits;
    direct[2].2 = "acme::handle_it";
    let run = run_v1_one("t2-dependent-to-direct", src, &direct);
    assert_eq!(spellings(&run, "a.cpp"), (1, 0, 1));
    let failed = &run.shard("a.cpp").spellings.as_ref().unwrap().failed[0];
    assert_eq!(failed.found, None);
    assert!(failed.name.contains("missing post-image dependent reference"), "{failed:?}");
    assert_ne!(run.rep.verdict(), RunVerdict::Verified);

    // Keep the call dependent after qualification with an overload
    // set. The concrete selection stays the same. The pattern now has
    // two definition-time candidates where it previously had none.
    let overloaded =
        src.replace("int handle_it(int x);", "int handle_it(int x); int handle_it(long);");
    let mut qualified = edits;
    qualified[2] = ("handle_it", 2, "acme::handle_it", Some("legacy::handle_it(int)"));
    let run = run_v1_one("t2-qualified-dependent", &overloaded, &qualified);
    assert_eq!(spellings(&run, "a.cpp"), (1, 0, 1));
    let failed = &run.shard("a.cpp").spellings.as_ref().unwrap().failed[0];
    assert_eq!(failed.found, None);
    assert!(failed.name.contains("definition-time found set"), "{failed:?}");
    assert_ne!(run.rep.verdict(), RunVerdict::Verified);
}

/// §10.2: an obligation in a replacement list that is never expanded is
/// answered by no reference: seen in the observer, neither held nor
/// failed there, and unseen in the run, which is not verified.
#[test]
fn vr_oblig_t2_unexpanded_is_unseen() {
    let src = "\
namespace legacy { int f(int x); }
#define CALL_F(x) legacy::f(x)
int a(int x) { return legacy::f(x); }
";
    let run = run_v1_one(
        "t2-unexpanded",
        src,
        &[
            ("legacy", 0, "acme", None),
            ("legacy::f", 0, "acme::f", Some("legacy::f(int)")),
            ("legacy::f", 1, "acme::f", Some("legacy::f(int)")),
        ],
    );
    assert_eq!(spellings(&run, "a.cpp"), (2, 1, 0));
    assert_ne!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
}

/// A name that is the whole expansion of a function-like macro (`N()`
/// expands to `fetch_it` alone). Kiln's `written_range` gives the body
/// bytes of `fetch_it` (`Place::Body`: both ends in the one replacement-list
/// entry), so the obligation there is answered and holds. Before ranges
/// took the place from Kiln alone, the range was the invocation `N()`
/// (Kiln's `editable_file_range`) and the obligation was unseen; this pins
/// the answer from Kiln's place.
#[test]
fn vr_oblig_t2_whole_expansion_is_body() {
    let src = "\
namespace legacy { int fetch_it(int x); }
#define N() fetch_it
namespace legacy { int a(int x) { return N()(x); } }
";
    let edits = [
        ("legacy", 0, "acme", None),
        ("legacy", 1, "acme", None),
        ("fetch_it", 1, "fetch_it", Some("legacy::fetch_it(int)")),
    ];
    let run = run_v1_one("t2-whole-expansion", src, &edits);
    assert_eq!(spellings(&run, "a.cpp"), (1, 1, 0));
    assert_eq!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
}

// ---------------------------------------------------------------------------
// G-str condition 5 on a body range
// ---------------------------------------------------------------------------

/// Condition 5, the `F` shape (xxhashTest): a name in `F`'s replacement
/// list that `EXPECT_EQ` forwards and stringises. Every expansion's
/// reference has the key, so the claim holds; the stringised text changes
/// by the respelled name alone: `verified`, with one note for the unit
/// that marks both expansions.
#[test]
fn vr_gstr_t2_body_token_stringized_by_gtest() {
    let src = "\
#include \"gtest_llvm19.h\"
namespace legacy { namespace fs { int current_path(int x); } }
#define F(v) EXPECT_EQ(legacy::fs::current_path(v), 0)
void check(int x) {
  F(x);
  F(x + 1);
}
";
    let run = run_v1_one(
        "t2-f-shape",
        src,
        &[
            ("legacy", 0, "acme", None),
            (
                "legacy::fs::current_path",
                0,
                "acme::fs::current_path",
                Some("legacy::fs::current_path(int)"),
            ),
        ],
    );
    assert_eq!(spellings(&run, "a.cpp"), (1, 1, 0));
    assert_eq!(verdict(&run, "a.cpp"), VerdictKind::Verified);
    assert_eq!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
    // One key at one string site, marked in both expansions.
    assert_eq!(run.rep.strings_changed(), 1, "strings.changed");
    assert_eq!(run.rep.string_markers(), 2, "strings.markers");
    let notes = string_note_lines(&run.rep);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].ends_with("check(int) (2)"), "{notes:?}");
}

/// Condition 5, proof `mb3`: `CALL()`'s body is expanded as code in `a`
/// and only stringised in `b` (`XSTR(CALL())`). `b`'s literal is not a
/// markable copy of an edited name in code, so it is strict: `changed` on
/// `b`.
#[test]
fn vr_gstr_t2_xstr_only_strict() {
    let src = "\
namespace legacy { int f(); }
#define STR(x) #x
#define XSTR(x) STR(x)
#define CALL() legacy::f()
int a() { return CALL(); }
const char *b() { return XSTR(CALL()); }
";
    let run = run_v1_one(
        "t2-xstr-only",
        src,
        &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
    );
    assert_mismatch_changed_on("mb3", &run, "a.cpp", "b");
}

// ---------------------------------------------------------------------------
// Definitions and line structure
// ---------------------------------------------------------------------------

/// An identical redefinition of `CALL_F`, of which only the first is
/// edited: the post-image redefines the macro differently, and `b`'s
/// expansion (of the second, unedited, definition) still names
/// `legacy::f`: the post-image does not compile there. Not verified.
#[test]
fn vr_t2_identical_redefinition_unedited_rejected() {
    let src = "\
namespace legacy { int f(int x); }
#define CALL_F(x) legacy::f(x)
int a(int x) { return CALL_F(x); }
#define CALL_F(x) legacy::f(x)
int b(int x) { return CALL_F(x); }
";
    let run = run_v1_one(
        "t2-redefinition",
        src,
        &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f(int)"))],
    );
    // The post-image's `b` names `legacy::f`, which is gone.
    let s = run.shard("a.cpp");
    assert_eq!(s.outcome.status, Status::Diagnosed, "{:?}", s.outcome);
    assert!(s.outcome.message.contains("undeclared identifier 'legacy'"), "{:?}", s.outcome);
    assert!(s.verdict.is_none());
    assert_ne!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
}

/// A post-image whose `#define` a line break split (the tree form: apply
/// refuses to write such an image, `spec/edits.md` §7.1): the rest of the
/// replacement list is file text. Not verified.
#[test]
fn vr_t2_line_break_in_define_not_verified() {
    let pre = "\
namespace legacy { int f(int x); }
#define CALL_F(x) legacy::f(x)
int a(int x) { return CALL_F(x); }
";
    let post = "\
namespace acme { int f(int x); }
#define CALL_F(x) acme::f
(x)
int a(int x) { return CALL_F(x); }
";
    let fx = Fx::new("wp369-line-break", &[("a.cpp", pre)]);
    std::fs::write(fx.post.join("a.cpp"), post).unwrap();
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let (shard, _) = fx.verify_tree(&o, ns_declared("acme", "legacy", vec![]));
    assert_eq!(shard.outcome.status, Status::Diagnosed, "{:?}", shard.outcome);
    assert!(shard.outcome.message.contains("expected unqualified-id"), "{:?}", shard.outcome);
    assert!(shard.verdict.is_none());
}

// ---------------------------------------------------------------------------
// An observer whose every landing of the body is not code (WP-373)
// ---------------------------------------------------------------------------

/// The requalifier refuses a body site with a landing that only stringises
/// the body (`stringized_only`, `rq_t2_stringized_only_refuses`). This pins
/// that verify rejects the edit too, when one observer only stringises it:
/// the header's `CALL()` is code in `code.cpp` (verified there) and only
/// `XSTR(CALL())` in `text.cpp`, whose literal is strict: `changed` on `b`.
#[test]
fn vr_gstr_t2_stringize_only_observer_changed() {
    let h = "\
namespace legacy { int f(); }
#define STR(x) #x
#define XSTR(x) STR(x)
#define CALL() legacy::f()
";
    let run = run_v1(
        "t2-stringize-only-observer",
        &[
            ("h.h", h),
            ("code.cpp", "#include \"h.h\"\nint a() { return CALL(); }\n"),
            ("text.cpp", "#include \"h.h\"\nconst char *b() { return XSTR(CALL()); }\n"),
        ],
        &[("code.cpp", &[]), ("text.cpp", &[])],
        &[
            ("h.h", "legacy", 0, "acme", None),
            ("h.h", "legacy::f", 0, "::acme::f", Some("legacy::f()")),
        ],
    );
    assert_eq!(verdict(&run, "code.cpp"), VerdictKind::Verified);
    assert_mismatch_changed_on("t2-stringize-only-observer", &run, "text.cpp", "b");
}

/// The requalifier refuses a body site with a landing that a directive
/// consumes (`directive_use`, `rq_t2_used_in_if_refuses`). This pins that
/// verify rejects the edit too, when one observer only reads the body in
/// `#if`: `F` is code in `code.cpp` (verified there) and only the argument
/// of `__has_cpp_attribute` in `dir.cpp`. The rooted spelling a tier-2 edit
/// always writes (`::acme::f`) is no attribute name there: `dir.cpp` is not
/// parsed, and the run is not verified.
#[test]
fn vr_t2_directive_only_observer_rejected() {
    let h = "\
namespace legacy { int f(); }
#define F legacy::f
";
    let dir = "\
#include \"h.h\"
#if __has_cpp_attribute(F)
int flag() { return 1; }
#else
int flag() { return 0; }
#endif
";
    let run = run_v1(
        "t2-directive-only-observer",
        &[
            ("h.h", h),
            ("code.cpp", "#include \"h.h\"\nint a() { return F(); }\n"),
            ("dir.cpp", dir),
        ],
        &[("code.cpp", &[]), ("dir.cpp", &[])],
        &[
            ("h.h", "legacy", 0, "acme", None),
            ("h.h", "legacy::f", 0, "::acme::f", Some("legacy::f()")),
        ],
    );
    assert_eq!(verdict(&run, "code.cpp"), VerdictKind::Verified);
    let s = run.shard("dir.cpp");
    assert_eq!(s.outcome.status, Status::Diagnosed, "{:?}", s.outcome);
    assert!(
        s.outcome
            .message
            .contains("builtin feature check macro requires a parenthesized identifier"),
        "{:?}",
        s.outcome
    );
    assert!(s.verdict.is_none());
    assert_ne!(run.rep.verdict(), RunVerdict::Verified, "{}", run.rep.to_text());
}

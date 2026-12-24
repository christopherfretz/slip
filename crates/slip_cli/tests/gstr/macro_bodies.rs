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
//!   reference of every expansion of the definition: it holds when each has
//!   the obligation's key, fails when one has another key or is
//!   unresolved, and is unseen when the definition is never expanded;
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
/// `other::handle_it`), and so does an unresolved one (a dependent call in
/// a template). The edit is a spelled no-op, so nothing else differs.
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

    // Unresolved: the second expansion is a dependent call.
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
    assert_eq!(spellings(&run, "a.cpp"), (1, 0, 1));
    assert_eq!(run.shard("a.cpp").spellings.as_ref().unwrap().failed[0].found, None);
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

// ---------------------------------------------------------------------------
// §10.2 rule 6: the calls of the expansions, in whole verify jobs
// ---------------------------------------------------------------------------

const OVERLOADS: &str = "\
namespace legacy { int f(int x); int f(long x); }
#define CALL(x) legacy::f(x)
int a() { return CALL(1); }
int b() { return CALL(1L); }
";

/// The one failure of the observer's obligation.
fn failed(shard: &Shard) -> &slip_model::spellings::Failed {
    let sp = shard.spellings.as_ref().unwrap_or_else(|| panic!("{:?}", shard.outcome));
    let [failed] = &sp.failed[..] else { panic!("{sp:?}") };
    failed
}

/// The invoked macro name is made by `##` and is in no file, so nothing says
/// which expansion of the image it is (rule 6 (b)). The other one alone holds.
#[test]
fn wp709_a_macro_name_made_by_pasting_has_no_place() {
    for (std, b, holds) in [
        ("-std=c++17", "CALL(1L)", true),
        ("-std=c++17", "PASTE(CA, LL, 1L)", false),
        ("-std=c++20", "PASTE(CA, LL, 1L)", false),
        ("-std=c++23", "PASTE(CA, LL, 1L)", false),
    ] {
        let src = "#define PASTE(a, b, x) a##b(x)\n".to_owned() + &OVERLOADS.replace("CALL(1L)", b);
        let run = run_v1(
            "t2-pasted-name",
            &[("a.cpp", &src)],
            &[("a.cpp", &[std])],
            &[
                ("a.cpp", "legacy", 0, "acme", None),
                ("a.cpp", "legacy::f", 0, "acme::f", Some("legacy::f(int)")),
            ],
        );
        assert_eq!(run.rep.verdict() == RunVerdict::Verified, holds, "{std} {b}");
        if holds {
            assert_eq!(spellings(&run, "a.cpp"), (1, 1, 0));
        } else {
            let failed = failed(run.shard("a.cpp"));
            assert!(failed.name.contains("unaligned invocation"), "{std}: {failed:?}");
        }
    }
}

/// Rule 6 (e). Only the original includes `h.h`, which changes between the map
/// phase and the verify job. The observer is unverifiable and keeps the answer
/// of rule 5: the key of the first expansion that has another than `K`. The
/// changed file is found by a guard before any parse of the original. In the
/// rows with `known` the map names the new file, so only that parse can fail:
/// guard R1, guard R2, and the parse for equal sums. The next test has G2.
#[test]
fn wp709_without_a_parse_of_the_original_rule_5_stays() {
    const CHANGED: &str = "struct New;\n";
    const BROKEN: &str = "int broken = ;\n";
    let src = "\
#include \"h.h\"
int other() { return 5; }
"
    .to_owned()
        + OVERLOADS;
    let run = |std: &str, header: &str, known: bool, other: &str| {
        let fx = Fx::new("wp709-original", &[("a.cpp", &src), ("h.h", "")]);
        let o = fx.observer("a.cpp", &[std], 0);
        let mut map = MapTask::new().run(&fx.job(&o, Phase::Map, None)).unwrap();
        let names = ["legacy::f(int)", "legacy::f(long)"];
        let [key, sibling] = names.map(|name| fx.pre_key(&o, name));
        std::fs::write(fx.subject.join("h.h"), header).unwrap();
        if known {
            let path = fx.path("h.h");
            let input = map.inputs.iter_mut().flatten().find(|f| f.path == path).unwrap();
            input.size = header.len() as u64;
            input.content = content_digest(header.as_bytes());
        }
        fx.store.publish_shard(&fx.plan_id, Phase::Map, ROUND, &o.id, &map.to_bytes()).unwrap();
        let edits = vec![
            ("#include \"h.h\"", 0, lit("// none")),
            ("return 5", 0, lit(&format!("return {other}"))),
            ("legacy", 0, lit("acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ];
        let (overlay, id) = fx.build_overlay(&[("a.cpp", edits)], vec![key]);
        let declared = ns_declared("acme", "legacy", vec![]);
        (fx.verify_overlay(&o, id, &overlay, declared).0, sibling)
    };
    for std in ["-std=c++17", "-std=c++20", "-std=c++23"] {
        for (other, kind) in [("5", VerdictKind::Verified), ("6", VerdictKind::Mismatch)] {
            let (shard, _) = run(std, "", false, other);
            assert_eq!(shard.verdict.as_ref().unwrap().kind, kind, "{std} {other}");
            assert!(shard.spellings.as_ref().unwrap().failed.is_empty(), "{std} {other}");
        }
        for (header, known, other, parses, reason) in [
            (CHANGED, false, "6", 0, "changed since the map phase"),
            (BROKEN, true, "6", 1, "no longer parses"),
            (CHANGED, true, "6", 1, "its digests are not those of the map shard"),
            // The sums are equal, and rule 6 alone asks for the original.
            (BROKEN, true, "5", 1, "macro expansion inputs no longer match the map"),
        ] {
            let (shard, sibling) = run(std, header, known, other);
            let verdict = shard.verdict.as_ref().unwrap();
            assert_eq!(verdict.kind, VerdictKind::Unverifiable, "{std}: {verdict:?}");
            assert!(verdict.reason.contains(reason), "{std}: {verdict:?}");
            let count = shard.counters.iter().find(|c| c.name == "verify.reparsed").unwrap();
            assert_eq!(count.value, parses, "{std}: {verdict:?}");
            let failed = failed(&shard);
            assert_eq!(failed.found, Some(sibling), "{std}: {failed:?}");
            assert!(!failed.name.contains("expansion"), "{std}: {failed:?}");
        }
    }
}

/// An edited `#define` turns an owned `#if` around an `#include`, so that the
/// image reads one header less or more. The header is empty and no digest
/// differs: the outcome of the directive refuses the reader (`spec/verify.md`
/// §2.1 rule (2)). In the last row the value is written in another way.
#[test]
fn an_edited_define_that_turns_an_owned_if_around_an_include_is_refused() {
    for std in ["-std=c++17", "-std=c++20", "-std=c++23"] {
        for (before, after, headers, turns) in
            [("0", "1", [1, 0], true), ("1", "0", [0, 1], true), ("0", "0x0", [1, 1], false)]
        {
            let src = format!("#define IMAGE {before}\n#if !IMAGE\n#include \"h.h\"\n#endif\n");
            let src = src + OVERLOADS;
            let fx = Fx::new("wp710-owned-if", &[("a.cpp", &src), ("h.h", "")]);
            let o = fx.observer("a.cpp", &[std], 0);
            let map = MapTask::new().run(&fx.job(&o, Phase::Map, None)).unwrap();
            fx.store.publish_shard(&fx.plan_id, Phase::Map, ROUND, &o.id, &map.to_bytes()).unwrap();
            let value = format!("IMAGE {before}");
            let edits = vec![
                (&*value, 0, lit(&format!("IMAGE {after}"))),
                ("legacy", 0, lit("acme")),
                ("legacy", 1, lit("acme")),
            ];
            let (overlay, id) = fx.build_overlay(&[("a.cpp", edits)], vec![]);
            let declared = ns_declared("acme", "legacy", vec![]);
            let shard = fx.verify_overlay(&o, id, &overlay, declared).0;
            let read = [&map, &shard].map(|shard| {
                shard.inputs.iter().flatten().filter(|f| f.path == fx.path("h.h")).count()
            });
            assert_eq!(read, headers, "{std}: {before} to {after}");
            let kind = if turns { VerdictKind::Mismatch } else { VerdictKind::Verified };
            assert_eq!(shard.verdict.as_ref().unwrap().kind, kind, "{std}: {before} to {after}");
            let causes = shard.causes.as_ref().map_or(&[][..], |causes| &causes.names);
            let refused = ["unsupported ownership/skipped-group-reads-owned-macro"];
            let refused = if turns { &refused[..] } else { &[] };
            assert_eq!(causes, refused, "{std}: {before} to {after}");
        }
    }
}

/// Rule 6 (e), guard G2: the map shard lists `z.h`, which the parse of the
/// original does not read.
#[test]
fn wp709_an_original_with_other_inputs_keeps_rule_5() {
    let src = "int other() { return 5; }\n".to_owned() + OVERLOADS;
    for std in ["-std=c++17", "-std=c++20", "-std=c++23"] {
        let fx = Fx::new("wp709-inputs", &[("a.cpp", &src), ("z.h", "")]);
        let o = fx.observer("a.cpp", &[std], 0);
        let mut map = MapTask::new().run(&fx.job(&o, Phase::Map, None)).unwrap();
        let names = ["legacy::f(int)", "legacy::f(long)"];
        let [key, sibling] = names.map(|name| fx.pre_key(&o, name));
        let extra = FileRef { path: fx.path("z.h"), size: 0, content: content_digest(b"") };
        map.inputs.as_mut().unwrap().push(extra);
        fx.store.publish_shard(&fx.plan_id, Phase::Map, ROUND, &o.id, &map.to_bytes()).unwrap();
        let edits = vec![
            ("return 5", 0, lit("return 6")),
            ("legacy", 0, lit("acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ];
        let (overlay, id) = fx.build_overlay(&[("a.cpp", edits)], vec![key]);
        let declared = ns_declared("acme", "legacy", vec![]);
        let shard = fx.verify_overlay(&o, id, &overlay, declared).0;
        let verdict = shard.verdict.as_ref().unwrap();
        assert_eq!(verdict.kind, VerdictKind::Unverifiable, "{std}: {verdict:?}");
        assert!(verdict.reason.contains("z.h changed since the map phase"), "{std}: {verdict:?}");
        let count = shard.counters.iter().find(|c| c.name == "verify.reparsed").unwrap();
        assert_eq!(count.value, 1, "{std}");
        assert_eq!(failed(&shard).found, Some(sibling), "{std}");
    }
}

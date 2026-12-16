//! WP-455. Delaying a pin must never answer the lookup.
use super::*;

const SOURCE: &str = r"#define FIXED namespace legacy { int shared(); }
FIXED
namespace legacy { int shared() { return 1; } }
namespace legacy {
template<class T> int countl_zero(T x) { return x == 0; }
template<class T> int countl_one(T x) { return legacy::countl_zero<T>(~x); }
int extra() { return 2; }
}
int main() { return legacy::countl_one(0); }
";

fn checked(tag: &str, source: &str, policy: &str) -> (String, Value) {
    let (summary, posts, _, report) =
        wp387_head_sites::run_and_verify(tag, &[("main.cpp", source)], policy);
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{tag}: {report:?}");
    let root = test_root(tag);
    for (image, text) in [("pre", source), ("post", posts[0].as_str())] {
        let main = root.join(format!("{image}.cpp"));
        fs::write(&main, text).unwrap();
        assert_eq!(clang_runs_fixture(&main, &root.join(image), None), 0, "{tag}: {text}");
    }
    (posts.into_iter().next().unwrap(), summary)
}

fn recovered(tag: &str, source: &str, call: &str) {
    let (post, summary) = checked(tag, source, "");
    assert!(post.contains("namespace legacy { int shared() { return 1; } }"), "{post}");
    assert!(post.contains("return acme::countl_one(0);"), "{post}");
    assert!(post.contains(call), "{post}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(1), "{post}");
    let census = get_field(&summary, "stayer_census").unwrap();
    assert_eq!(get_u64(census, "stayers"), Some(1), "{post}");
    assert_eq!(get_u64(get_field(census, "pinned_by_class").unwrap(), "macro_body"), Some(1));
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 2);
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(1));
    assert_eq!(get_u64(&rounds[0], "dependent_retries"), Some(1));
    assert_eq!(get_u64(&rounds[0], "m4.rq.cert.post"), Some(0));
    assert_eq!(get_u64(&rounds[1], "dependent_retries"), Some(0));
    assert_eq!(get_u64(&rounds[1], "m4.rq.cert.post"), Some(1));
}

#[test]
fn wp455_independent_macro_pin_recovers_definition_candidates() {
    recovered("wp455-plain", SOURCE, "return acme::countl_zero<T>(~x);");
}

fn nested(import: &str) -> String {
    let target = "template<class T> int countl_zero(T x) { return x == 0; }";
    SOURCE.replace(target, &format!("namespace impl {{ {target} }}\n{import}"))
}

#[test]
fn wp455_alias_preserves_the_target() {
    let alias = nested("namespace inner = impl;")
        .replace("legacy::countl_zero", "legacy::inner::countl_zero");
    recovered("wp455-alias", &alias, "return acme::impl::countl_zero<T>(~x);");
}

#[test]
fn wp455_using_preserves_the_shadow_and_its_target() {
    recovered(
        "wp455-using",
        &nested("using impl::countl_zero;"),
        "return acme::countl_zero<T>(~x);",
    );
}

fn stays(tag: &str, source: &str) {
    let (post, summary) = checked(tag, source, "");
    assert!(post.contains("return legacy::countl_one(0)"), "{post}");
    assert!(post.contains("return legacy::countl_zero"), "{post}");
    assert!(post.contains("namespace acme"), "{post}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 2);
    assert!(rounds.iter().all(|r| get_u64(r, "dependent_retries") == Some(0)));
}

#[test]
fn wp455_staying_overload_still_wins() {
    // The ordinary overload in the fixed opening wins over the template.
    // Silently dropping it changes the executable's exit code.
    let mixed = SOURCE
        .replace("int shared();", "int shared(); int countl_zero(int) { return 7; }")
        .replace("countl_zero<T>", "countl_zero")
        .replace("countl_one(0);", "countl_one(0) - 7;");
    stays("wp455-split", &mixed);
}

#[test]
fn wp455_no_retry_when_the_callee_itself_is_the_conflict() {
    let same = SOURCE
        .replace("int shared();", "template<class T> int countl_zero(T);")
        .replace("namespace legacy { int shared() { return 1; } }\n", "");
    stays("wp455-same", &same);
}

#[test]
fn wp455_split_using_qualifier_needs_the_ordinary_pins_after_one_retry() {
    let source = nested("using impl::countl_zero;")
        .replace("namespace impl {", "namespace impl { int held() { return 99; }");
    let (post, summary) = checked("wp455-using-split", &source, "stay legacy::impl::held\n");
    assert!(post.contains("return legacy::countl_one(0);"), "{post}");
    assert!(post.contains("using ::acme::impl::countl_zero;"), "{post}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 3);
    assert_eq!(get_u64(&rounds[0], "dependent_retries"), Some(1));
    assert_eq!(get_u64(&rounds[1], "dependent_retries"), Some(0));
    assert_eq!(get_u64(&rounds[1], "pins_added"), Some(2));
    assert_eq!(get_u64(&rounds[1], "m4.rq.cert.post"), Some(0));
}

#[test]
fn wp455_disabled_judge_and_last_round_keep_ordinary_pins() {
    for (tag, limit, options, reason, adopted) in [
        ("wp455-disabled", "0", &[][..], "refusal_free", 3),
        ("wp455-last", "4", &["--max-rounds", "1"][..], "max_rounds", 0),
        ("wp455-cap", "4", &["--max-pins", "0"][..], "max_pins", 0),
    ] {
        let root = test_root(tag);
        let summary = wp438_judge::run_with_options(&root, limit, SOURCE, "", &[], options);
        assert_eq!(get_str(&summary, "stop_reason"), Some(reason), "{tag}");
        assert_eq!(get_u64(&summary, "pins_added"), Some(adopted), "{tag}");
        let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
        assert!(rounds.iter().all(|r| get_u64(r, "dependent_retries") == Some(0)));
        if adopted == 0 {
            assert!(get_str(&summary, "overlay").is_none(), "{tag}");
        }
    }
}

#[test]
fn wp455_multi_observer_header_retries_only_when_all_readers_agree() {
    let header = r"namespace legacy {
template<class T> int countl_zero(T x) { return x == 0; }
template<class T> int countl_one(T x) { return legacy::countl_zero<T>(~x); }
int extra() { return 2; }
}
";
    let agree_a = r#"#define FIXED namespace legacy { int shared(); }
FIXED
namespace legacy { int shared() { return 1; } }
#include "h.h"
int call_a() { return legacy::countl_one(0); }
"#;
    let agree_b = r#"#define FIXED namespace legacy { int shared(); }
FIXED
namespace legacy { int shared(); }
#include "h.h"
int call_b() { return legacy::countl_one(1); }
"#;
    let (patch, report, summary) = wp343_run_summary(
        "wp455-multi-agree",
        &[("h.h", header), ("a.cpp", agree_a), ("b.cpp", agree_b)],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}");
    assert!(patch.contains("return acme::countl_zero<T>(~x);"), "{patch}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 2, "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "dependent_retries"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "dependent_retries"), Some(0), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "m4.rq.cert.post"), Some(1), "{summary:?}");

    // When the second observer's conflict is the callee itself, the union of
    // conflicts intersects the call's subjects, so no retry is granted.
    let disagree_b = r#"#define FIXED_C namespace legacy { template<class T> int countl_zero(T); }
FIXED_C
#include "h.h"
int call_b() { return legacy::countl_one(1); }
"#;
    let (patch, report, summary) = wp343_run_summary(
        "wp455-multi-disagree",
        &[("h.h", header), ("a.cpp", agree_a), ("b.cpp", disagree_b)],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}");
    assert!(!patch.contains("return acme::countl_zero<T>(~x);"), "{patch}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert!(rounds.iter().all(|r| get_u64(r, "dependent_retries") == Some(0)), "{summary:?}");
}

#[test]
fn wp455_unqualified_adl_dependent_call_is_not_retried() {
    let source = r"#define FIXED namespace legacy { int shared(); }
FIXED
namespace legacy { int shared() { return 1; } }
namespace legacy {
struct Tag {};
template<class T> int pick(T x, Tag) { return x != 0; }
template<class T> int call(T x) { return pick(x, Tag{}); }
}
template<class T> int adl_call(T x) { return pick(x, legacy::Tag{}); }
int main() { return legacy::call(0) + adl_call(0); }
";
    let (post, summary) = checked("wp455-adl", source, "");
    assert!(post.contains("return acme::call(0) + adl_call(0);"), "{post}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert!(rounds.iter().all(|r| get_u64(r, "dependent_retries") == Some(0)), "{summary:?}");
}

fn verify_multi_tu_overlay(tag: &str, root: &Path, src: &Path, cdb: &Path, summary: &Value) {
    let verify_store = root.join("verify-store");
    let mut pargs = os(&["parse", "-j", "1"]);
    for (flag, path) in [("--db", cdb), ("--owned", src), ("--store", &verify_store)] {
        pargs.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&pargs, None);
    assert_eq!(code, 0, "{tag} parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let id = Digest::from_hex(get_str(summary, "overlay").unwrap()).unwrap();
    {
        let from = Store::open(&root.join("store"), Access::Shared).unwrap();
        let to = Store::open(&verify_store, Access::Exclusive).unwrap();
        let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        for f in &overlay.files {
            to.publish_blob(&from.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
        }
        to.publish_object(Object::Overlay, &bytes).unwrap();
    }
    let report_path = root.join("report.json");
    let declared_path = root.join("declared.decl");
    let mut vargs = os(&["verify", "--plan", &plan, "--overlay", &id.to_string(), "-j", "1"]);
    for (flag, path) in
        [("--declared", &declared_path), ("--store", &verify_store), ("--report", &report_path)]
    {
        vargs.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&vargs, None);
    assert_eq!(code, 0, "{tag} verify: {out}\n{err}");
    let report = json::parse(&fs::read(&report_path).unwrap()).unwrap();
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{tag}: {report:?}");
}

const BIT_H: &str = r"#pragma once
namespace legacy {
template <typename T> int countl_zero(T Val) { return Val == 0; }
template <typename T> int countl_one(T Val) { return legacy::countl_zero<T>(~Val); }
template <typename T> int bit_width(T Val) { return 32 - legacy::countl_zero<T>(Val); }
template <typename T> T bit_floor(T Val) { return Val ? T(1) << (legacy::bit_width(Val) - 1) : 0; }
}
";
const BITMASK_H: &str = r"#pragma once
#define ENABLE_IN_NS() int stayer_in_macro(); int mover_in_macro();
namespace legacy {
template <typename E, typename Enable = void> struct is_bitmask_enum { static constexpr bool value = false; };
ENABLE_IN_NS()
}
";
const OTHER_ENUM_H: &str = r#"#pragma once
#include "BitmaskEnum.h"
namespace legacy {
enum OtherFlags : unsigned { ofA = 1 };
template <> struct is_bitmask_enum<OtherFlags> { static constexpr bool value = true; };
}
"#;
const TU_BM: &str = r#"#include "bit.h"
#include "OtherEnum.h"
int use_bm() {
  return legacy::countl_one(1u) + legacy::bit_floor(4u)
       + (int)legacy::is_bitmask_enum<legacy::OtherFlags>::value;
}
"#;
const TU_CLEAN: &str = r#"#include "bit.h"
int main() { return legacy::countl_one(1u) + legacy::bit_floor(4u); }
"#;

/// A shared header (`bit.h`) observed by both a clean TU (which already
/// produces a valid `DefinitionCandidates` offer) and a TU whose
/// `DeclIdentityMove` fails with `SpecializationWithoutTemplate` because an
/// unrelated opening hit `stay_not_honoured` (holding a primary template while
/// a specialization moves in another opening). Both the single-TU and
/// mixed-reader shapes must delay the call's pin for one round and certify on
/// the fresh basis once the refused opening's independent pin lands.
#[test]
fn wp455_stay_not_honoured_specialization_and_mixed_readers_recover() {
    let policy = "stay legacy::bit_floor\nstay legacy::stayer_in_macro\n";

    for (tag, files, tus, expect_r1_offered) in [
        (
            "wp455-snh-spec-1tu",
            vec![
                ("bit.h", BIT_H),
                ("BitmaskEnum.h", BITMASK_H),
                ("OtherEnum.h", OTHER_ENUM_H),
                ("bm.cpp", TU_BM),
            ],
            vec!["bm.cpp"],
            0u64,
        ),
        (
            "wp455-snh-spec-2tu",
            vec![
                ("bit.h", BIT_H),
                ("BitmaskEnum.h", BITMASK_H),
                ("OtherEnum.h", OTHER_ENUM_H),
                ("bm.cpp", TU_BM),
                ("clean.cpp", TU_CLEAN),
            ],
            vec!["bm.cpp", "clean.cpp"],
            3u64,
        ),
    ] {
        let root = test_root(tag);
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        for (rel, text) in &files {
            fs::write(src.join(rel), text).unwrap();
        }
        let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &tus);
        let policy_path = root.join("policy");
        fs::write(&policy_path, policy).unwrap();
        let patch_path = root.join("final.patch");
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        for (flag, path) in [
            ("--policy", &policy_path),
            ("--db", &cdb),
            ("--owned", &src),
            ("--store", &root.join("store")),
            ("--declared", &root.join("declared.decl")),
            ("--vfs", &root.join("vfs.json")),
            ("--summary", &root.join("summary.json")),
            ("--patch", &patch_path),
        ] {
            args.extend([OsString::from(flag), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 0, "{tag}: {out}\n{err}");
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
        let patch = fs::read_to_string(&patch_path).unwrap();
        assert!(patch.contains("return acme::countl_zero<T>(~Val);"), "{tag}: {patch}");
        assert!(patch.contains("return 32 - acme::countl_zero<T>(Val);"), "{tag}: {patch}");
        assert!(patch.contains("acme::bit_width(Val)"), "{tag}: {patch}");
        let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
        assert_eq!(rounds.len(), 2, "{tag}: {summary:?}");
        assert_eq!(
            get_u64(&rounds[0], "m4.rq.judge.offered_refusals"),
            Some(expect_r1_offered),
            "{tag}: {summary:?}",
        );
        assert_eq!(get_u64(&rounds[0], "m4.rq.judge.joined"), Some(0), "{tag}: {summary:?}");
        assert_eq!(get_u64(&rounds[0], "dependent_retries"), Some(3), "{tag}: {summary:?}");
        assert_eq!(get_u64(&rounds[0], "pins_added"), Some(1), "{tag}: {summary:?}");
        assert_eq!(get_u64(&rounds[1], "dependent_retries"), Some(0), "{tag}: {summary:?}");
        assert_eq!(get_u64(&rounds[1], "m4.rq.cert.post"), Some(3), "{tag}: {summary:?}");
        verify_multi_tu_overlay(tag, &root, &src, &cdb, &summary);
    }
}

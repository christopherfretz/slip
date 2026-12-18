//! Review probes for WP-262: the assertions the PR relaxed, at their
//! pre-PR strength, plus what each run actually stops with.
use super::wp438_judge::run_with_options;
use super::*;

const WP259_SOURCE: &str = "#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy { namespace sys { namespace fs { int h() { return 0; } } int g() { return 0; } } }
namespace legacy { namespace sys { int keep() { return 0; } } }
namespace legacy { struct Base { int v = 1; }; }
namespace legacy { int stay() { Base b; return b.v - 1; } }
using namespace legacy;
int use() { using namespace sys::fs; return h(); }
int CAT(marker_,__LINE__);
int main() { return stay() + sys::g() + sys::keep() + use() + marker_9; }
";
const WP259_POLICY: &str = "stay legacy::stay()\nstay legacy::sys::keep()\n";
const CLASS: &str = "spell_rejected:admit_image_lookup_failed";

fn pinned(summary: &Value, class: &str) -> Option<u64> {
    let census = get_field(summary, "stayer_census")?;
    get_u64(get_field(census, "pinned_by_class")?, class)
}

fn report(tag: &str, root: &Path, summary: &Value) {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    let retries: Vec<_> = rounds.iter().map(|r| get_u64(r, "lookup_retries")).collect();
    let pins: Vec<_> = rounds.iter().map(|r| get_u64(r, "pins_added")).collect();
    let offers: Vec<_> =
        rounds.iter().map(|r| get_u64(r, "m4.rq.judge.offered_refusals")).collect();
    let patch = fs::read_to_string(root.join("final.patch"));
    eprintln!(
        "ZZ {tag}: stop={:?} plan_state={:?} rounds={} retries={retries:?} pins={pins:?} \
         offers={offers:?} pinned_class={:?} patch_exists={} patch_len={}",
        get_str(summary, "stop_reason"),
        get_str(summary, "plan_state"),
        rounds.len(),
        pinned(summary, CLASS),
        patch.is_ok(),
        patch.as_ref().map_or(0, String::len),
    );
    if let Ok(p) = patch {
        eprintln!("ZZ {tag} patch:\n{p}");
    }
    eprintln!("ZZ {tag} census: {:?}", get_field(summary, "stayer_census"));
}

/// The no-judge test before WP-262 also asserted `refusal_free` and exactly
/// one `admit_image_lookup_failed` pin.
#[test]
fn zz_review262_wp259_no_judge_original_strength() {
    let root = test_root("zz262-wp259-no-judge");
    let summary = run_with_options(&root, "0", WP259_SOURCE, WP259_POLICY, &[], &[]);
    report("wp259-no-judge", &root, &summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(pinned(&summary, CLASS), Some(1), "{summary:?}");
}

/// The judge test before WP-262 asserted exactly one round-1 offer.
#[test]
fn zz_review262_wp259_judge_original_strength() {
    let root = test_root("zz262-wp259-judge");
    let summary = run_with_options(&root, "4", WP259_SOURCE, WP259_POLICY, &[], &[]);
    report("wp259-judge", &root, &summary);
    let rounds = get_field(&summary, "rounds").and_then(Value::as_array).unwrap();
    assert_eq!(get_u64(&rounds[0], "m4.rq.judge.offered_refusals"), Some(1), "{summary:?}");
}

const LOOKUP: &str = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";
const MOVE: &str = "#include \"dep/lookup.h\"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
";
const RETRY_HEADER: &str = "#pragma once\n\
namespace legacy {\n\
#if 1\n\
struct Tag {};\n\
int hold() { return 7; }\n\
#endif\n\
int later_hold() { return 1; }\n\
#if 1\n\
int adl_on_tag(Tag) { return 2; }\n\
int move_me() { return 3; }\n\
#endif\n\
}\n";

/// The rewritten retry-cap test reads `final.patch` with `unwrap_or_default`:
/// does the run write one, and is anything moved at all?
#[test]
fn zz_review262_wp218_retry_cap_patch() {
    let root = test_root("zz262-wp218-retry");
    let main_src = format!(
        "#include \"memory.h\"\n{MOVE}\
namespace legacy {{ namespace sys {{ namespace fs {{ int h() {{ return 0; }} }} int g() {{ return 0; }} }} }}\n\
namespace legacy {{ namespace sys {{ int keep() {{ return 0; }} }} }}\n\
int use() {{ using namespace sys::fs; return h(); }}\n\
int main() {{ return detail::f(S{{}}) - 1 + marker_9 + sys::g() + sys::keep() + use(); }}\n"
    );
    let summary = run_with_options(
        &root,
        "0",
        &main_src,
        "stay legacy::hold()\nstay legacy::later_hold()\nstay legacy::sys::keep()\n",
        &[("dep/lookup.h", LOOKUP), ("memory.h", RETRY_HEADER)],
        &[],
    );
    report("wp218-retry", &root, &summary);
    let rounds = get_field(&summary, "rounds").and_then(Value::as_array).unwrap();
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(2), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("acme"), "{patch}");
}

//! A moved view's admitting lookup refused with a position-dependent builtin
//! (`spec/migrate.md` §11.4 C-post, §11.5, §11.9).
use super::wp438_judge::run_with_options;
use super::*;

// Round 1 refuses this header's opening at its first mixed `#if 1`
// envelope. That leaves no exact projection for the reference in `m.cpp`.
pub(super) const MIXED: &str = "#pragma once
namespace legacy {
#if 1
struct Tag {};
int hold() { return 7; }
#endif
int later_hold() { return 1; }
#if 1
int adl_on_tag(Tag) { return 2; }
int move_me() { return 3; }
#endif
}
";

// `stay()` stays while `Base` moves, so `Base` needs the image path
// `acme`. The admitting lookup pastes a new `acme` opening somewhere at
// file scope, which would shift the line-number paste. The plan renames
// `Base`'s opening at its written token.
pub(super) const SOURCE: &str = "#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
#include \"memory.h\"
namespace legacy { struct Base { int v = 1; }; }
namespace legacy { int stay() { Base b; return b.v - 1; } }
int CAT(marker_,__LINE__);
int main() { return legacy::stay() + legacy::hold() - 7 + marker_6; }
";

pub(super) const POLICY: &str =
    "stay legacy::stay()\nstay legacy::hold()\nstay legacy::later_hold()\n";

pub(super) const CLASS: &str = "spell_rejected:admit_image_lookup_failed";

fn pinned(summary: &Value, class: &str) -> Option<u64> {
    let census = get_field(summary, "stayer_census")?;
    get_u64(get_field(census, "pinned_by_class")?, class)
}

fn first_round_offers(summary: &Value) -> u64 {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    get_u64(&rounds[0], "m4.rq.judge.offered_refusals").unwrap()
}

/// Without a judge the refused lookup pins the moving `Base`.
#[test]
fn wp259_position_builtin_admission_pins_without_a_judge() {
    let root = test_root("wp259-position-builtin-no-judge");
    let summary = run_with_options(&root, "0", SOURCE, POLICY, &[("memory.h", MIXED)], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(pinned(&summary, CLASS), Some(1), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert!(!patch.contains("acme::Base"), "{patch}");
}

/// With a judge the same site is offered in round 1 instead of pinned. It
/// moves once a later round certifies it, and the image compiles.
#[test]
fn wp259_position_builtin_admission_is_offered_to_the_judge() {
    let root = test_root("wp259-position-builtin-judge");
    let summary = run_with_options(&root, "4", SOURCE, POLICY, &[("memory.h", MIXED)], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(first_round_offers(&summary), 1, "{summary:?}");
    assert_eq!(pinned(&summary, CLASS), None, "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { struct Base"), "{patch}");
    assert!(patch.contains("::acme::Base b;"), "{patch}");
    wp343_compile_image(
        "wp259-position-builtin",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

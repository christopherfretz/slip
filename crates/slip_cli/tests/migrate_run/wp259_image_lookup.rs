//! A moved view's admitting lookup refused with a position-dependent builtin
//! (`spec/migrate.md` §11.4 C-post, §11.5, §11.9).
use super::wp438_judge::run_with_options;
use super::*;

// `stay()` stays while `Base` moves, so `Base` needs the image path
// `acme`. The admitting lookup pastes a new `acme` opening somewhere at
// file scope, which would shift the line-number paste. The plan renames
// `Base`'s opening at its written token. `legacy::sys` splits (`g()` moves,
// `keep()` and `fs` stay), and Kiln refuses the in-place session for the
// relative directive `using namespace sys::fs;` (`DirectiveNomination`), so no
// exact projection answers for the reference in `stay()`. (A refused opening
// no longer removes the projection, `spec/migrate.md` §11.13.) The split of
// `sys` publishes either way.
const SOURCE: &str = "#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy { namespace sys { namespace fs { int h() { return 0; } } int g() { return 0; } } }
namespace legacy { namespace sys { int keep() { return 0; } } }
namespace legacy { struct Base { int v = 1; }; }
namespace legacy { int stay() { Base b; return b.v - 1; } }
using namespace legacy;
int use() { using namespace sys::fs; return h(); }
int CAT(marker_,__LINE__);
int main() { return stay() + legacy::sys::g() + sys::keep() + use() + marker_9; }
";

const POLICY: &str = "stay legacy::stay()\nstay legacy::sys::keep()\nstay legacy::sys::fs::h()\n";

const CLASS: &str = "spell_rejected:admit_image_lookup_failed";

fn pinned(summary: &Value, class: &str) -> Option<u64> {
    let census = get_field(summary, "stayer_census")?;
    get_u64(get_field(census, "pinned_by_class")?, class)
}

fn first_round_offers(summary: &Value) -> u64 {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    get_u64(&rounds[0], "m4.rq.judge.offered_refusals").unwrap()
}

/// Without a judge the refused lookup pins the moving `Base`. The rest of
/// the plan (`sys::g()`) still moves, and the image compiles.
#[test]
fn wp259_position_builtin_admission_pins_without_a_judge() {
    let root = test_root("wp259-position-builtin-no-judge");
    let summary = run_with_options(&root, "0", SOURCE, POLICY, &[], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(pinned(&summary, CLASS), Some(1), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("acme::Base"), "{patch}");
    assert!(patch.contains(" namespace legacy { int stay() { Base b;"), "{patch}");
    assert!(patch.contains("stay() + acme::sys::g() +"), "{patch}");
    wp343_compile_image(
        "wp259-position-builtin-no-judge",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// With a judge the same site is offered in round 1 instead of pinned. It
/// moves once the judge certifies it, and the image compiles.
#[test]
fn wp259_position_builtin_admission_is_offered_to_the_judge() {
    let root = test_root("wp259-position-builtin-judge");
    let summary = run_with_options(&root, "4", SOURCE, POLICY, &[], &[]);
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

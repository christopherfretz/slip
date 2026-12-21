//! A moved view's admitting lookup refused with a position-dependent builtin
//! (`spec/migrate.md` §11.4 C-post, §11.5, §11.9).
use super::wp438_judge::run_with_options;
use super::*;

// Round 1 refuses this header's opening at its first mixed `#if 1`
// envelope. That leaves no exact projection for the reference in `m.cpp`.
const MIXED: &str = "#pragma once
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
const SOURCE: &str = "#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
#include \"memory.h\"
namespace legacy { struct Base { int v = 1; }; }
namespace legacy { int stay() { Base b; return b.v - 1; } }
int CAT(marker_,__LINE__);
int main() { return legacy::stay() + legacy::hold() - 7 + marker_6; }
";

const POLICY: &str = "stay legacy::stay()\nstay legacy::hold()\nstay legacy::later_hold()\n";

const CLASS: &str = "spell_rejected:admit_image_lookup_failed";

fn pinned(summary: &Value, class: &str) -> Option<u64> {
    let census = fold_census(summary)?;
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

// A directive inside the child prevents the counterfactual from cutting
// its whole opening. The qualifier is the macro body's exact claim site.
#[test]
fn wp520_map_shard_records_the_admit_cause_only_with_ladders() {
    let source = r#"#include "dep/a.h"
namespace legacy { namespace detail {
#if 1
enum ID { first, second };
#endif
} }
using namespace legacy;
#define CASE(ID) case detail::ID:
int f(int x) { switch (x) { CASE(first) return 1; } return 0; }
"#;
    let header = "namespace legacy { namespace detail { int keep(); } }\n";
    let lo = source.find("detail::ID").unwrap() as u64;
    let hi = lo + "detail".len() as u64;
    for ladders in [false, true] {
        let root = test_root(&format!("wp520-admit-cause-{ladders}"));
        let options: &[&str] = if ladders { &["--site-ladders"] } else { &[] };
        let summary = run_with_options(&root, "3", source, "", &[("dep/a.h", header)], options);
        let plan = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
        let store_path = root.join("store");
        let basis = BasisRoot::from_bytes(&fs::read(store_path.join("basis.1")).unwrap()).unwrap();
        let [observer] = basis.observers.as_slice() else { panic!("expected one reader") };
        let store = Store::open(&store_path, Access::Shared).unwrap();
        let bytes = store.read_shard(&plan, Phase::Map, 1, observer).unwrap().unwrap();
        let edits = slip_model::Shard::from_bytes(&bytes).unwrap().edits.unwrap();
        let notes: Vec<_> = edits
            .reports
            .iter()
            .filter_map(|report| {
                let at = report.place?;
                ((at.lo, at.hi) == (lo, hi)
                    && edits.files[at.file as usize].path.ends_with(b"/m.cpp"))
                .then(|| std::str::from_utf8(&report.message).unwrap())
            })
            .collect();
        if !ladders {
            assert!(notes.contains(&"spell_rejected: admit_image_lookup_failed"), "{notes:?}");
        }
        let causes: Vec<_> =
            notes.iter().filter_map(|n| n.strip_prefix("admit_image_lookup_failed: ")).collect();
        assert_eq!(causes, if ladders { vec!["non_plain_child_opening"] } else { vec![] });
    }
}

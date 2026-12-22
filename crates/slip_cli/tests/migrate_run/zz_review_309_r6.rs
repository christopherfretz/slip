//! Review probe (round 6): an assertion from the layer below (#332 at
//! 410a79afa, wp463_rejected_reader_vetoes_an_image_with_all_slots_confirmed)
//! that the earlier merge into WP-471 removed. It still holds at this head.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const SHADOW: &str = "namespace a { inline int f(int) { return 2; } }
namespace legacy { inline namespace v1 { namespace a { inline int f(int) { return 1; } } } }
namespace legacy { using a::f; inline int g() { return f(1); } }
int main() { return legacy::g()-1; }";
const KEEP_SHADOW: &str = "stay legacy::g\nstay legacy::f\n";

#[test]
fn zz_review_rejected_reader_has_no_unattributed_observer() {
    let root = test_root("zz-review-reader-veto");
    let summary =
        run_with_options(&root, "3", &format!("{SHADOW}\n"), KEEP_SHADOW, &[], &["--site-ladders"]);
    let _ = report(&summary);
    let round = &rows(&summary, "rounds")[0];
    let [pass, _retry] = rows(round, "judge_passes") else { panic!("{round:?}") };
    assert!(rows(pass, "judge_unattributed_observers").is_empty(), "{pass:?}");
}

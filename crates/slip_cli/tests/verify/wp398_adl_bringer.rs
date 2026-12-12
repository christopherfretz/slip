//! WP-398 argument-dependent routes read from their bringers' view.

use super::wp327_namespace_operands::verify_files;
use super::{assert_verdict, groups, states, u64_at};

// The image keeps `f(r, 0)`, found only by argument-dependent lookup, while its
// bringer `R` moves to `acme` and the selected template stays in `legacy`. The
// image compiles and selects `R`'s hidden friend instead: verify compares the
// callee per call and must reject it.
#[test]
fn wp398_kept_adl_call_resolving_elsewhere_is_seen() {
    let dep = "namespace legacy { template <class T> int f(T &, int) { return 1; } }";
    let pre = "#include \"dep.h\"
namespace legacy { struct R { friend int f(R &, long) { return 2; } }; }
int main() { legacy::R r; return f(r, 0) == 0; }
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::R", "acme::R");
    let (out, report) = verify_files("wp398-adl-elsewhere", dep, &[("main.cpp", pre, &post)]);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    assert_eq!(groups(&report), [("changed".into(), "main()".into())]);
    assert_eq!(u64_at(&report, "findings.total"), 1);
}

//! Review probe: an error at a kept name whose cause is a declaration that moves. With
//! `--back-out` the mover is to be held alone, and the rest of the file moves.
use super::wp438_judge::run_to_end;
use super::wp1088_directive_under_the_judge::OPTIONS;
use super::*;

#[test]
fn zz_wp1126_back_out_holds_the_mover_of_an_ambiguous_kept_call() {
    let _back_out = super::back_out::back_out();
    let dep = "#pragma once\nnamespace neu { inline int h(long) { return 1; } }\n";
    let res = "#pragma once
namespace legacy { inline int h(unsigned long long) { return 2; } struct Keep { int k = 0; }; inline int other() { return 3; } }
";
    let main = "#include \"dep/dep.h\"
#include \"res.h\"
using namespace neu;
int f() { legacy::Keep k; return h(0) + legacy::other() + k.k; }
int main() { return f() - 4; }
";
    let root = test_root("zz-wp1126-back-out");
    let out = root.join("rounds");
    let own = ["--from", "legacy", "--to", "neu", "--rounds-dir", out.to_str().unwrap()];
    let options = [&OPTIONS[..], &own].concat();
    let files = [("dep/dep.h", dep), ("res.h", res)];
    let parse = (&options[..], "c++20");
    let (_, said, summary) = run_to_end(&root, "5", main, "", &files, parse, |_| {});
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert!(patch.contains("neu::other()"), "nothing of the file moved: {said}\n{summary:?}");
}

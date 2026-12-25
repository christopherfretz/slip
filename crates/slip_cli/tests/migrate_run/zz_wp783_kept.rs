//! Probes for WP-783, form 3: a `using namespace legacy;` that stays in the image
//! because the dependency holds a part of `legacy`.
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;

const MODES: [(&str, &str, &[&str]); 3] = [
    ("engine", "40", &["--closed-world", "--judged-control"]),
    ("ladders", "20", &["--closed-world", "--site-ladders"]),
    ("ordinary", "", &["--closed-world"]),
];
const DEP: &str = "#pragma once
namespace legacy { inline int old() { return 4; } }\nnamespace acme { struct Z {}; }\n";
const MAIN: &str =
    "#include \"l.h\"\nusing namespace legacy;\nint main() { return old() + mv(); }\n";

fn runs(tag: &str, std_headers: &str) -> Vec<(String, Run)> {
    let header = format!(
        "#pragma once\n{std_headers}#include \"dep/d.h\"\n\
         namespace legacy {{ inline int mv() {{ return 1; }} }}\n"
    );
    let mut all = Vec::new();
    for standard in ["c++17", "c++23"] {
        for (name, rounds, options) in MODES {
            let id = format!("{tag}-{name}-{standard}");
            let std = format!("-std={standard}");
            let extra = [("dep/d.h", DEP), ("l.h", &*header)];
            let run = migrate_limited(rounds, &[&std], &id, MAIN, &extra, "", options);
            same_value(standard, &run.root, &run.summary, 5);
            all.push((id, run));
        }
    }
    all
}

/// The names found through the directive are the same entities after the move,
/// so the image that keeps it is published.
fn all_published(runs: &[(String, Run)]) {
    let empty: Vec<_> = runs
        .iter()
        .filter(|(_, run)| !run.patch.contains("+using namespace legacy; using namespace ::acme;"))
        .map(|(id, run)| format!("{id}: {}", run.stop()))
        .collect();
    assert!(empty.is_empty(), "no image published: {empty:#?}");
}

#[test]
fn zz_wp783_a_kept_directive_is_published() {
    all_published(&runs("zz-kept", ""));
}

/// The same program with two standard headers before it. At C++23 they bring
/// undecided rows that are equal in both images.
#[test]
fn zz_wp783_a_kept_directive_beside_equal_undecided_rows_is_published() {
    all_published(&runs("zz-kept-std", "#include <string>\n#include <vector>\n"));
}

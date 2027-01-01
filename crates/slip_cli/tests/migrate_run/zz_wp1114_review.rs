//! Probes: programs that main publishes and this change refuses. Default compiled judge.
use super::wp571_split::migrate_limited;
use super::wp636_stays::same_value;

const DEP: (&str, &str) =
    ("dep/dep.h", "#pragma once\nnamespace acme { struct Ref { int n; }; }\n");
const RES: (&str, &str) = ("res.h", "#pragma once\nnamespace neu { struct Resident {}; }\n");

fn published(tag: &str, main: &str, files: &[(&str, &str)]) {
    let files = [&[DEP, RES], files].concat();
    let options = ["--judged-control", "--from", "legacy", "--to", "neu"];
    let tag = format!("zz-{tag}");
    let run = migrate_limited("8", &["-std=c++20"], &tag, main, &files, "", &options);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    same_value("c++20", &run.root, &run.summary, 0);
}

/// A directive in a block; a read-only header opens the old namespace with nothing in it.
#[test]
fn zz_a_block_directive_beside_an_empty_read_only_opening() {
    let old = "#pragma once\nnamespace legacy {}\n";
    let base = "#pragma once
#include \"dep/dep.h\"
#include \"dep/old.h\"
namespace legacy { using acme::Ref; struct Node { int v = 2; }; }
";
    let main = "#include \"res.h\"
#include \"base.h\"
int main() { using namespace legacy; Ref r{1}; Node n; return r.n + n.v - 3; }
";
    published("block-empty", main, &[("dep/old.h", old), ("base.h", base)]);
}

/// The same where a read-only stayer comes after ten names, so no sample has it.
#[test]
fn zz_a_block_directive_beside_a_stayer_that_no_sample_has() {
    let old = "#pragma once\nnamespace legacy { inline int old() { return 0; } }\n";
    let base = "#pragma once
#include \"dep/dep.h\"
namespace legacy { struct N1 {}; struct N2 {}; struct N3 {}; struct N4 {}; struct N5 {};
struct N6 {}; struct N7 {}; struct N8 {}; struct N9 {}; struct N10 {}; }
#include \"dep/old.h\"
namespace legacy { using acme::Ref; struct Node { int v = 2; }; }
";
    let main = "#include \"res.h\"
#include \"base.h\"
int main() { using namespace legacy; Ref r{1}; Node n; return r.n + n.v - 3; }
";
    published("block-cut", main, &[("dep/old.h", old), ("base.h", base)]);
}

/// A literal operator found through a read-only using-directive of the old namespace.
#[test]
fn zz_a_literal_operator_through_a_read_only_directive() {
    let old = "#pragma once
namespace other { inline int operator\"\"_q(unsigned long long) { return 1; } }
namespace legacy { using namespace other; }
";
    let base = "#pragma once
#include \"dep/old.h\"
namespace legacy { struct Node { int v = 2; }; }
";
    let main = "#include \"res.h\"
#include \"base.h\"
using namespace legacy;
int main() { Node n; return n.v + 1_q - 3; }
";
    published("literal", main, &[("dep/old.h", old), ("base.h", base)]);
}

//! Probes of WP-1145 §3 as it is worded: a reader's own file, not the shared header, looks a
//! name up through the directive.
use super::wp571_split::migrate_limited;
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::{Item, OPTIONS, judgments, refused};

const OWN: &str =
    "#pragma once\nnamespace legacy { namespace vend { inline int mine() { return 1; } } }\n";
const USER: &str = "#pragma once
namespace legacy { namespace proj {
using namespace vend;
inline int one() { return 1; }
} }\n";
const B: &str = "#include \"own.h\"
#include \"u.h\"
int b() { return legacy::proj::one() - 1; }\n";
const MAIN: &str = "#include \"dep/vend.h\"
#include \"dep/res.h\"
#include \"u.h\"
namespace legacy { namespace proj {
inline int use() { return USE; }
} }
int b();
int main() { return legacy::proj::use() - 1 + b(); }\n";

/// "Where the resident takes a call of one reader, a run of one judgment and a run of three
/// end with a list." Here it takes a call of `m.cpp`, and three judgments publish.
#[test]
fn zz_wp1149_a_resident_that_takes_a_call_of_a_reader_file_is_published_at_the_second_judgment() {
    let vend = (
        "dep/vend.h",
        "#pragma once\nnamespace legacy { namespace vend { inline int pick(long) { return 1; } } }\n",
    );
    let res = (
        "dep/res.h",
        "#pragma once\nnamespace acme { namespace vend { inline int pick(int) { return 2; } } }\n",
    );
    let own = "#pragma once\nnamespace legacy { namespace vend { inline int pick(short) { return 1; } } }\n";
    let main = MAIN.replace("USE", "pick(1)");
    let files = [vend, res, ("own.h", own), ("u.h", USER), ("b.cpp", B)];
    let reader: [Item; 1] = [(["spelling", "sema_no_member", "gap"], "u.h", 3)];
    refused("zz1149-call", &files, &main, ("1", 1), &reader);
    let (tag, flags) = ("zz1149-call-3", ["-std=c++23"]);
    let run = migrate_limited("3", &flags, tag, &main, &files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 2), "{:?}", run.summary);
    same_value("c++23", &run.root, &run.summary, 0);
}

/// "Where the header looks nothing up through the directive and a resident namespace of that
/// name lets it parse as written, the program is published at the second judgment." Here a
/// literal suffix of `m.cpp` is taken by the resident: a list at one judgment and at three.
#[test]
fn zz_wp1149_a_suffix_of_a_reader_file_ends_with_a_list_beside_a_header_that_looks_nothing_up() {
    let vend = (
        "dep/vend.h",
        "#pragma once\nnamespace legacy { namespace vend { inline int operator\"\"_v(unsigned long long) { return 1; } } }\n",
    );
    let res = (
        "dep/res.h",
        "#pragma once\nnamespace acme { namespace vend { inline int operator\"\"_v(unsigned long long) { return 2; } } }\n",
    );
    let main = MAIN.replace("USE", "1_v");
    let files = [vend, res, ("own.h", OWN), ("u.h", USER), ("b.cpp", B)];
    let reader: [Item; 1] = [(["spelling", "sema_no_member", "gap"], "u.h", 3)];
    refused("zz1149-suffix", &files, &main, ("1", 1), &reader);
    refused("zz1149-suffix", &files, &main, ("3", 2), &reader);
}

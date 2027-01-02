//! WP-1145 §3. Two readers of one header, each part of `legacy::vend` with a `pick` of its own,
//! and a resident that only `m.cpp` reads. The header parses as written in both readers, and
//! nothing is published at any number of judgments: in `m.cpp` the resident takes the call.
use super::wp1088_directive_under_the_judge::{Item, refused};

#[test]
fn zz_limit_wp1145_a_resident_that_takes_a_call_of_one_reader_ends_with_a_list() {
    let vend = (
        "dep/vend.h",
        "#pragma once\nnamespace legacy { namespace vend { inline int pick(long) { return 1; } } }\n",
    );
    let res = (
        "dep/res.h",
        "#pragma once\nnamespace acme { namespace vend { inline int pick(int) { return 2; } } }\n",
    );
    let own = "#pragma once\nnamespace legacy { namespace vend { inline int pick(short) { return 1; } } }\n";
    let user = "#pragma once
namespace legacy { namespace proj {
using namespace vend;
inline int use() { return pick(1); }
} }\n";
    let b = "#include \"own.h\"
#include \"u.h\"
int b() { return legacy::proj::use() - 1; }\n";
    let main = "#include \"dep/vend.h\"
#include \"dep/res.h\"
#include \"u.h\"
int b();
int main() { return legacy::proj::use() - 1 + b(); }\n";
    let files = [vend, res, ("own.h", own), ("u.h", user), ("b.cpp", b)];
    let both: [Item; 2] = [
        (["spelling", "sema_no_member", "gap"], "u.h", 3),
        (["spelling", "sema_no_member", "gap"], "u.h", 4),
    ];
    refused("zz1145-own-calls", &files, main, ("1", 1), &both);
    let call: [Item; 1] = [(["spelling", "sema_no_member", "gap"], "u.h", 4)];
    refused("zz1145-own-calls", &files, main, ("3", 2), &call);
}

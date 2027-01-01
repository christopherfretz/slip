//! Review probe: a read-only header declares something of `legacy` that has no member row,
//! a resident competes, and one judgment is allowed. The merge base publishes each.
use super::wp571_split::migrate_limited;
use super::wp636_stays::same_value;

#[test]
fn zz_review_1088_a_read_only_declaration_of_the_old_root_keeps_the_directive() {
    let main = "#include \"dep/x.h\"
#include \"lib.h\"
#include \"res.h\"
int pick(long) { return 1; }
using namespace legacy;
template<class T> int call(T t) { return pick(t); }
int main() { Widget w{0}; return w.n + call(1) - 1; }
";
    let kinds = [
        ("using-declaration", "namespace real { struct Old {}; }\nnamespace legacy { using real::Old; }"),
        ("namespace-alias", "namespace outer {}\nnamespace legacy { namespace fs = ::outer; }"),
        ("using-directive", "namespace real {}\nnamespace legacy { using namespace real; }"),
        ("static-assert", "namespace legacy { static_assert(true); }"),
    ];
    for (tag, body) in kinds {
        let dep = format!("#pragma once\n{body}\n");
        let files = [
            ("lib.h", "#pragma once\nnamespace legacy { struct Widget { int n; }; }\n"),
            ("dep/x.h", dep.as_str()),
            ("res.h", "#pragma once\nnamespace acme { inline int pick(int) { return 2; } }\n"),
        ];
        let options = ["--judged-control", "--outcome-digest", "only"];
        let tag = format!("zz-1088-{tag}");
        let run = migrate_limited("1", &["-std=c++23"], &tag, main, &files, "", &options);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        same_value("c++23", &run.root, &run.summary, 0);
    }
}

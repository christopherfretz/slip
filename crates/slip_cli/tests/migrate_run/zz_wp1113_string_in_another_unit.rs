//! A macro body's name that is made a string in one unit only, where the macro
//! is used inside the moving namespace. `main` publishes nothing. The image
//! must not change the value of the program.
use super::wp438_judge::run_to_end;
use super::*;

const HEADER: &str = "#pragma once
namespace legacy { namespace app { namespace trace { inline void put(int &n, const char *s) { n = s[0] == ':'; } } } }
#ifdef K
#define BOTH(f) f(n, #f)
#else
#define BOTH(f) f(n, \"-\")
#endif
#define TRACE(v) if (true) BOTH(legacy::app::trace::put)
";
const MAIN: &str = "#include \"trace.h\"
namespace legacy { namespace app { inline int run() { int n = 1; TRACE(3); return n; } } }
namespace legacy { namespace app { int other(); } }
int main() { return legacy::app::run() + legacy::app::other(); }
";
const OTHER: &str = "#define K
#include \"trace.h\"
namespace legacy { namespace app { int other() { int n = 1; TRACE(3); return n; } } }
";

#[test]
fn zz_wp1113_a_name_made_a_string_in_another_unit_is_not_published() {
    for standard in ["c++20", "c++23"] {
        for options in [&["--judged-control", "--outcome-digest", "only"][..], &["--judged-control"]]
        {
            let root = test_root(&format!("zz-wp1113-string-{standard}-{}", options.len()));
            let files = [("trace.h", HEADER), ("k.cpp", OTHER)];
            let (_, said, _) =
                run_to_end(&root, "3", MAIN, "", &files, (options, standard), |_| {});
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert!(patch.is_empty(), "{patch}\n{said}");
        }
    }
}

//! WP-619: a call resolves to `touch(...)` before and after the move. The moved
//! image also looks at `acme::touch(const K<int>&)` and rejects it, and that
//! defines the friend `flag` before the constant that asks for it: 7 becomes
//! 50 with clang++ and g++. The unit records the constant, so neither the
//! ordinary run nor the ladders publish the image. The ordinary run published
//! it when only the refused sites decided. The judged engine is not run here: its
//! tests of injected friends cover that mode.
use super::wp438_judge::run_with_standard;
use super::*;

const DEP: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int touch(...);
namespace acme { int touch(const K<int>&); }
";
const MOVED: &str = "#include \"dep/friend.h\"
namespace legacy { struct E { int v; }; }
static_assert(sizeof(touch(legacy::E{})) == 4);
";
const LATER: &str = "int z = sizeof(K<int>);\n";

#[test]
fn wp619_ordinary_and_ladders_refuse_a_constant_that_an_earlier_friend_changes() {
    let forms = [
        (
            "array-bound",
            "int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];\n",
            "int main() { return sizeof(seen) / sizeof(int); }\n",
        ),
        (
            "enumerator",
            "enum { seen = __builtin_constant_p(flag(Tag{})) ? 50 : 7 };\n",
            "int main() { return seen; }\n",
        ),
        (
            "constexpr-variable",
            "constexpr int seen = __builtin_constant_p(flag(Tag{})) ? 50 : 7;\n",
            "int main() { return seen; }\n",
        ),
    ];
    for (form, constant, main) in forms {
        for std in ["c++20", "c++23"] {
            for (mode, options) in [("ordinary", &[][..]), ("ladders", &["--site-ladders"][..])] {
                let root = test_root(&format!("wp619-early-{form}-{mode}-{}", &std[3..]));
                let source = format!("{MOVED}{constant}{LATER}{main}");
                let dep = &[("dep/friend.h", DEP)];
                let summary = run_with_standard(&root, "", &source, "", dep, options, std);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap();
                assert!(patch.is_empty(), "{form} {mode} {std}: {summary:?}\n{patch}");
            }
        }
    }
}

//! A probe. One reader has a byte in a comment that is no UTF-8, so its call
//! has no place and the macro stays. Without the byte it moves.
use super::wp438_judge::run_configured;
use super::*;

const HEADER: &str = "#pragma once
int check(const char *text, int value);
#define EXPECT(V) check(#V, V)
namespace legacy { namespace detail {
inline int Take(int) { return 3; }
inline int Take(long) { return 4; }
} }
#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))
";
const LIB: &str = "#include \"t.h\"
int check(const char *text, int value) { return text[0] ? value : -1; }
";
const MAIN: &str = "#include \"t.h\"\nint b(); int main() { return EXPECT_TAKE(1) * 10 + b(); }\n";

#[test]
fn zz_a_reader_that_was_decoded_again_has_no_place_for_its_call() {
    for (name, first, moves) in [("latin1", &b"// \xE9 \n"[..], false), ("ascii", b"// e \n", true)]
    {
        for mode in ["--judged-control", "--site-ladders"] {
            let root = test_root(&format!("zz-recoded-{name}{mode}"));
            let b = "#include \"t.h\"\nint b() { return EXPECT_TAKE(1L); }\n";
            let extra = [("t.h", HEADER), ("lib.cpp", LIB), ("b.cpp", b)];
            run_configured(&root, "5", MAIN, "", &extra, &[mode], |_| {
                fs::write(root.join("src/b.cpp"), [first, b.as_bytes()].concat()).unwrap();
            });
            let patch = fs::read(root.join("final.patch")).unwrap_or_default();
            let patch = String::from_utf8_lossy(&patch);
            assert_eq!(patch.contains("+#define EXPECT_TAKE"), moves, "{name} {mode}: {patch}");
        }
    }
}

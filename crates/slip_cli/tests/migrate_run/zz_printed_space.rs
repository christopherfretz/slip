//! A qualified name with white space before its `::`, printed by a macro (WP-904 with
//! WP-893). The program keeps what follows the last `:`, which no rename touches.
use super::equal_undecided::{Case, ENGINE, LADDERS, compilers};
use super::*;

const CLOSED: &str = "--closed-world";

#[test]
fn zz_white_space_before_colons_in_a_printed_name_does_not_move() {
    for (tag, body) in [
        ("zz-before", "int main() { return SAID(legacy ::one()); }\n"),
        ("zz-break", "int main() { return SAID(legacy\n::one()); }\n"),
        ("zz-body", "#define ONE legacy ::one()\n#define PRINT(x) SAID(x)\nint main() { return PRINT(ONE); }\n"),
        ("zz-two", "int main() { return SAID(legacy ::in::one()); }\n"),
    ] {
        let main = format!(
            "#define SAID(x) said(#x, (x))
inline int said(const char *t, int v) {{
  const char *n = t;
  for (; *t; ++t) if (*t == ':') n = t + 1;
  return n[0] == 'o' ? 6 + v : 50;
}}
namespace legacy {{ inline int one() {{ return 1; }} namespace in {{ inline int one() {{ return 1; }} }} }}
{body}"
        );
        let case = Case::with_policy(tag, "", &[("m.cpp", &main)]);
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                let ran = case.run(&compiler, "c++17", &[mode, CLOSED]);
                if ran.patch.is_empty() {
                    continue;
                }
                let tree = ran.root.join("image");
                fs::create_dir_all(&tree).unwrap();
                fs::copy(ran.root.join("src/m.cpp"), tree.join("m.cpp")).unwrap();
                let mut patch = proc::tool("patch");
                patch.args(["-s", "-p0", "-d"]).arg(&tree).arg("-i");
                assert!(patch.arg(ran.root.join("final.patch")).status().unwrap().success());
                let mut build = (compiler.build)();
                build.args(["-std=c++17", "-O0", "-w"]).arg(tree.join("m.cpp"));
                assert!(build.arg("-o").arg(tree.join("prog")).status().unwrap().success());
                let code = proc::program(&tree.join("prog")).status().unwrap().code();
                assert_eq!(code, Some(7), "{}: {}", ran.at, ran.patch);
            }
        }
    }
}

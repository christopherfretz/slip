//! Migration tests for expressions with braced temporaries (protecting that
//! migration never slices operand ranges) and known-loss engine pins for
//! explicit qualified operator calls (`legacy::operator+(...)`).

use super::wp571_split::{LADDERS, Run, migrate_at};
use super::*;
use std::process::Command;

const ENGINE: &[&str] = &["--judged-control"];
const MODES: [(&str, &[&str]); 3] = [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", &[])];

/// `C` gives `C{C{}}` a distinct runtime value (`v = 40`, via
/// `std::initializer_list<C>`) from `C{}` (`v = 1`), so dropping the outer
/// braces of a braced temporary would change the exit code.
const HEADER: &str = "\
#include <initializer_list>
namespace legacy {
struct C {
  int v;
  C() : v(1) {}
  C(int x) : v(x) {}
  C(const C&) = default;
  C(std::initializer_list<C>) : v(40) {}
};
inline int operator+(C a, C b) { return a.v * 2 + b.v; }
inline int operator-(C a) { return a.v + 13; }
}
";

fn published_image(run: &Run) -> PathBuf {
    let image = run.root.join("image.cpp");
    let vfs = fs::read_to_string(run.root.join("vfs.json")).unwrap();
    let [_, contents] = vfs.split("\"external-contents\": \"").collect::<Vec<_>>()[..] else {
        panic!("expected one changed file in vfs: {vfs}")
    };
    fs::copy(contents.split('"').next().unwrap(), &image).unwrap();
    image
}

fn compile_and_exit_code(compiler: &mut Command, src_dir: &Path, main: &Path, out: &Path) -> i32 {
    let build = compiler
        .args(["-std=c++20", "-w", "-I"])
        .arg(src_dir)
        .arg(main)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile failed for {}: {}",
        main.display(),
        String::from_utf8_lossy(&build.stderr)
    );
    proc::program(out).status().unwrap().code().unwrap()
}

fn assert_values_with_clang_and_gcc13(
    run: &Run,
    expected_clang: i32,
    expected_gcc: i32,
    tag: &str,
) {
    assert_eq!(run.code, expected_clang, "{tag}: clang++ post-image exit code mismatch");
    let src_dir = run.root.join("src");
    let pre = src_dir.join("m.cpp");
    let post = published_image(run);

    let mut clang = oracle::oracle().compile();
    clang.env("PATH", std::env::var_os("PATH").unwrap());
    let pre_clang = compile_and_exit_code(&mut clang, &src_dir, &pre, &run.root.join("pre-clang"));
    assert_eq!(pre_clang, expected_clang, "{tag}: clang++ pre-image exit code");

    if let Some(gcc) = oracle::find_subject(&["g++-13"]) {
        let mut g_pre = gcc.command();
        g_pre.env("PATH", std::env::var_os("PATH").unwrap());
        let pre_gcc =
            compile_and_exit_code(&mut g_pre, &src_dir, &pre, &run.root.join("pre-gcc13"));
        assert_eq!(pre_gcc, expected_gcc, "{tag}: g++-13 pre-image exit code");

        let mut g_post = gcc.command();
        g_post.env("PATH", std::env::var_os("PATH").unwrap());
        let post_gcc =
            compile_and_exit_code(&mut g_post, &src_dir, &post, &run.root.join("post-gcc13"));
        assert_eq!(post_gcc, expected_gcc, "{tag}: g++-13 post-image exit code");
    } else if std::env::var_os("SLIP_REQUIRE_GCC").is_some() {
        panic!("{tag}: g++-13 is required when SLIP_REQUIRE_GCC is set");
    }
}

/// Migration never slices expression operand ranges (operators are not
/// respelled into qualified calls): braced temporaries as operands of moved
/// operators publish in all three modes (engine, ladders, ordinary) and
/// preserve runtime values on both `clang++-19` and `g++-13`.
#[test]
fn operator_operands_with_braced_temporaries_publish_and_preserve_values() {
    let main = format!(
        "{HEADER}\nint main() {{\n  legacy::C a(3);\n  \
         return (legacy::C{{legacy::C{{}}}} + a) + (a + legacy::C{{(legacy::C{{}})}}) + (-legacy::C{{legacy::C{{}}}});\n}}\n"
    );
    // Clang 19 binds `C{C{}}` to the copy constructor (`v = 1`: 5 + 7 + 14 = 26);
    // GCC 13 binds it to `initializer_list<C>` (`v = 40`: 83 + 46 + 53 = 182).
    // Both compilers preserve their exact pre-image value after migration.
    let (expected_clang, expected_gcc) = (26, 182);

    for (mode_name, opts) in MODES {
        let tag = format!("ser-mig-op-{mode_name}");
        let run = migrate_at("c++20", &tag, &main, &[], "", opts, None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert!(!run.patch.is_empty(), "{tag}: expected published patch");
        assert!(run.patch.contains("acme::C{acme::C{}}"), "{tag}: {}", run.patch);
        assert!(run.patch.contains("acme::C{(acme::C{})}"), "{tag}: {}", run.patch);
        assert_values_with_clang_and_gcc13(&run, expected_clang, expected_gcc, &tag);
    }
}

/// Known loss (owner: explicit qualified operator engine unit): explicit
/// qualified operator calls (`legacy::operator+(a, b)` and
/// `legacy::operator+(legacy::C{legacy::C{}}, a)`) end `rejected` with nothing
/// published in the engine (`--judged-control`), while ladders and ordinary
/// mode publish with preserved values on `clang++-19` and `g++-13`.
#[test]
fn known_loss_explicit_qualified_operator_call_rejected_in_engine_published_in_ladders_and_ordinary()
 {
    let cases = [
        (
            "expl-op-plain",
            format!(
                "{HEADER}\nint main() {{\n  legacy::C a(3), b(5);\n  \
                 return legacy::operator+(a, b);\n}}\n"
            ),
            // 3*2 + 5 = 11 on both compilers.
            11,
            11,
        ),
        (
            "expl-op-cc",
            format!(
                "{HEADER}\nint main() {{\n  legacy::C a(3);\n  \
                 return legacy::operator+(legacy::C{{legacy::C{{}}}}, a) + legacy::operator+(a, legacy::C{{(legacy::C{{}})}});\n}}\n"
            ),
            // Clang 19: (1*2 + 3) + (3*2 + 1) = 12; GCC 13: (40*2 + 3) + (3*2 + 40) = 129.
            12,
            129,
        ),
    ];

    for (case_name, main, expected_clang, expected_gcc) in cases {
        for (mode_name, opts) in MODES {
            let tag = format!("ser-mig-{case_name}-{mode_name}");
            let run = migrate_at("c++20", &tag, &main, &[], "", opts, None);
            if mode_name == "engine" {
                assert_eq!(run.stop(), "rejected", "{tag}: {:?}", run.summary);
                assert!(
                    run.patch.is_empty(),
                    "{tag}: engine known loss must publish nothing, got:\n{}",
                    run.patch
                );
            } else {
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                assert!(!run.patch.is_empty(), "{tag}: expected published patch");
                assert!(run.patch.contains("acme::C"), "{tag}: {}", run.patch);
                assert_values_with_clang_and_gcc13(&run, expected_clang, expected_gcc, &tag);
            }
        }
    }
}

#[path = "zz_short_range_forms.rs"]
mod zz_short_range_forms;

//! Probes for WP-571, round 4. The first fails at c0df2d503.
use super::wp571_split::{LADDERS, OPEN, migrate_at};
use super::*;

/// Builds `src` with GCC and returns what the program returns.
fn gcc(standard: &str, src: &Path) -> i32 {
    let prog = src.join("gcc-prog");
    let mut cc = proc::program("g++");
    cc.arg(format!("-std={standard}")).arg("-w").arg(src.join("m.cpp")).arg("-o").arg(&prog);
    let out = cc.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    proc::program(prog).status().unwrap().code().unwrap()
}

/// The two halves of a `constexpr` function with C language linkage end in
/// two namespaces. GCC then has no definition for the call in a constant
/// expression. Where that is a substitution failure, the image compiles and
/// links and the program returns another value: 1 before, 2 after. A run may
/// publish nothing, but not this image.
#[test]
fn zz_wp571_a_constexpr_c_linkage_split_must_not_change_an_overload() {
    let main = format!(
        "{OPEN}namespace legacy {{ struct N {{ int n; }}; \
         template<class T> constexpr int hv(T) {{ return 9; }} \
         template<class T> constexpr int look(T t) {{ return hv(t); }} }}\n\
         #define BOTH(M) OPEN {{ extern \"C\" constexpr int hv(N); }} \
         namespace M {{ extern \"C\" constexpr int hv(N a) {{ return a.n; }} }}\n\
         BOTH(legacy)\n\
         template<class T, int V = legacy::look(T{{3}})> int pick(int) {{ return 1; }}\n\
         template<class T> int pick(...) {{ return 2; }}\n\
         int main() {{ return pick<legacy::N>(0); }}\n"
    );
    for standard in ["c++17", "c++20"] {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS)] {
            let tag = format!("zz-wp571-constexpr-{standard}-{mode}");
            let run = migrate_at(standard, &tag, &main, &[], "", options, None);
            let src = run.root.join("src");
            let before = gcc(standard, &src);
            if !run.patch.is_empty() {
                let mut patch = proc::program("patch");
                patch
                    .args(["-s", "-p0", "-d"])
                    .arg(&src)
                    .arg("-i")
                    .arg(run.root.join("final.patch"));
                assert!(patch.status().unwrap().success(), "{tag}");
            }
            assert_eq!((before, gcc(standard, &src)), (1, 1), "{tag}: {}", run.patch);
        }
    }
}

/// `state` of a row is verify's state of the reader (`spec/verify.md` §7),
/// not its tier. Passes at the head; no other test reads the field.
#[test]
fn zz_wp571_a_listed_reader_has_its_state() {
    let main = "namespace legacy { int moves() { return 5; } }\n\
                int main() { return legacy::moves(); }\n";
    let held = "enum class E { a, b };\n\
                template <class T> int item(T) { using enum E; return int(a); }\n";
    let run = migrate_at("c++20", "zz-wp571-state", main, &[("b.cpp", held)], "", LADDERS, None);
    let list = get_field(&run.summary, "not_accepted").unwrap();
    let rows = get_field(list, "readers").unwrap().as_array().unwrap();
    assert_eq!(get_str(&rows[0], "state"), Some("mismatch"), "{list:?}");
}

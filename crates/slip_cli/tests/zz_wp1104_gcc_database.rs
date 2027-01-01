//! Review probes of WP-1104. With a database that names g++ 14, `--outcome-digest only`
//! publishes an image that g++ compiles to another program. Both tests assert what should
//! hold: no image, or one that returns what the source returns.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const GXX: &str = "/usr/bin/g++-14";

fn value(dir: &Path) -> i32 {
    let out = dir.join("a.out");
    let built = Command::new(GXX)
        .args(["-std=c++20", "-w", "-I"])
        .arg(dir)
        .arg(dir.join("m.cpp"))
        .arg("-o")
        .arg(&out)
        .status()
        .unwrap();
    assert!(built.success());
    Command::new(out).status().unwrap().code().unwrap()
}

fn check(tag: &str, dep: &str, main: &str) {
    let root: PathBuf = std::env::temp_dir().join(format!("zz-wp1104-{tag}-{}", std::process::id()));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(src.join("dep/t.h"), dep).unwrap();
    fs::write(src.join("m.cpp"), main).unwrap();
    let (s, m) = (src.display(), src.join("m.cpp"));
    let cdb = src.join("compile_commands.json");
    let entry = format!(
        "[{{\"directory\":\"{s}\",\"file\":\"{m}\",\"arguments\":[\"{GXX}\",\"-std=c++20\",\"-I{s}\",\"-c\",\"{m}\"]}}]",
        m = m.display()
    );
    fs::write(&cdb, entry).unwrap();
    fs::write(root.join("policy"), "").unwrap();
    let before = value(&src);
    let patch = root.join("final.patch");
    let mut run = Command::new(env!("CARGO_BIN_EXE_slip"));
    run.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    run.args(["--judged-control", "--outcome-digest", "only"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
        ("--patch", patch.clone()),
    ] {
        run.arg(flag).arg(path);
    }
    let said = run.env("SLIP_HARNESS", "1").output().unwrap();
    if fs::read_to_string(&patch).unwrap_or_default().is_empty() {
        return;
    }
    let applied = Command::new("patch").args(["-p0", "-s", "-d"]).arg(&src).arg("-i").arg(&patch).status();
    assert!(applied.unwrap().success());
    assert_eq!(value(&src), before, "{}", String::from_utf8_lossy(&said.stdout));
}

#[test]
fn zz_an_operator_that_only_gcc_looks_up() {
    let dep = "#pragma once
template <int N> struct Tag { };
constexpr int flag(Tag<0>);
template <int N> struct Kk { friend constexpr int flag(Tag<N>) { return 1; } };
template <class T> struct Box { };
template <class T> T &lv();
namespace acme { bool operator<(const Kk<0> &, const Kk<0> &); }
template <class... T> struct V { using type = void; };
template <class T, class U = void> struct X0 { static constexpr int v = 7; };
template <class T> struct X0<T, typename V<decltype(lv<T>() < lv<T>()), typename Box<T>::nope>::type> { static constexpr int v = 9; };
";
    let main = "#include \"dep/t.h\"
namespace legacy { enum E { a }; }
constexpr int sum = 0 + X0<legacy::E>::v;
constexpr int seen = 0 + __builtin_constant_p(flag(Tag<0>{}));
constexpr int value = sum != 7 ? 1 : seen == 0 ? 7 : seen == 1 ? 50 : 2;
int main() { return value; }
";
    check("operator", dep, main);
}

#[test]
fn zz_a_dependent_alignment_on_a_typedef_that_gcc_honours() {
    let dep = "#pragma once
namespace acme {
template <class T> int *rbegin(T &);
}
namespace dep {
template <class T> concept has = requires(T &t) { rbegin(t); };
template <class T> inline constexpr bool hv = has<T>;
template <class T> int f() { typedef char A __attribute__((aligned(hv<T> ? 64 : 1))); A a; return __alignof__(a); }
}
";
    let main = "#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
void named(legacy::K) { }
int main() { return dep::f<legacy::K>(); }
";
    check("typedef", dep, main);
}

//! Review probes (WP-264): a call kept because a selected argument-dependent
//! route died only at its bringer, where the candidate the moved bringer's
//! namespace adds changes the program in a place `slip verify` must still see:
//! an unevaluated operand (`sizeof`, `decltype`, `noexcept`) and a non-dependent
//! call in a function template. Each must end with verify rejecting the round
//! (frozen observer, nothing written) or with an image that runs as before.
use super::*;

struct Run {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
}

fn run_case(tag: &str, source: &str, policy: &str) -> Run {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("m.cpp"), source).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp"]);
    let policy_path = root.join("policy");
    fs::write(&policy_path, policy).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--policy", &policy_path),
        ("--store", &root.join("store")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
        ("--patch", &root.join("final.patch")),
        ("--relative-to", &src),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Run { root, summary, patch }
}

/// Either verify froze the observer and nothing was written, or the written
/// image runs with the pre-image's exit code (0).
fn holds(tag: &str, source: &str) {
    let r = run_case(tag, source, "stay legacy::f\n");
    if r.patch.is_empty() {
        return;
    }
    let src = r.root.join("src");
    let program = r.root.join("post.out");
    let vfs = r.root.join("vfs.json");
    let code = clang_runs_fixture(&src.join("m.cpp"), &program, Some(&vfs));
    assert_eq!(code, 0, "{tag}: the written image changed behaviour (WA)\n{}\n{:?}", r.patch, r.summary);
}

#[test]
fn zz_wp264_resident_in_sizeof() {
    holds(
        "zz-wp264-sizeof",
        "namespace legacy { template <class T> int f(T &, int) { return 1; } }
namespace legacy { struct R {}; }
namespace acme { long long f(legacy::R &, int) { return 5; } }
using namespace legacy;
int g() { R r; return int(sizeof(f(r, 0))); }
int main() { return g() - int(sizeof(int)); }
",
    );
}

#[test]
fn zz_wp264_resident_in_decltype() {
    holds(
        "zz-wp264-decltype",
        "namespace legacy { template <class T> int f(T &, int) { return 1; } }
namespace legacy { struct R {}; }
namespace acme { char f(legacy::R &, int) { return 5; } }
using namespace legacy;
int g() { R r; using T = decltype(f(r, 0)); return int(sizeof(T)); }
int main() { return g() - int(sizeof(int)); }
",
    );
}

#[test]
fn zz_wp264_resident_in_noexcept() {
    holds(
        "zz-wp264-noexcept",
        "namespace legacy { template <class T> int f(T &, int) { return 1; } }
namespace legacy { struct R {}; }
namespace acme { int f(legacy::R &, int) noexcept { return 5; } }
using namespace legacy;
int g() { R r; return noexcept(f(r, 0)) ? 1 : 0; }
int main() { return g(); }
",
    );
}

#[test]
fn zz_wp264_resident_nondependent_call_in_template() {
    holds(
        "zz-wp264-template",
        "namespace legacy { template <class T> int f(T &, int) { return 1; } }
namespace legacy { struct R {}; }
namespace acme { int f(legacy::R &, int) { return 5; } }
using namespace legacy;
template <class U> int g(U) { R r; return f(r, 0); }
int main() { return g(0) - 1; }
",
    );
}

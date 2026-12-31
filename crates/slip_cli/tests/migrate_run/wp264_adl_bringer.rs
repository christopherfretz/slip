//! WP-264 (`spec/migrate.md` §11.3, RQ-26): an anchor some route holds is not
//! killed by a selected argument-dependent route that died at a bringer. The
//! whole run, with its verify, on LLVM's pass-registration shape and
//! on a candidate the moved bringer's namespace adds.
use super::*;

use wp276_reader_veto::{Published, published_under, refused_under};

/// `SafepointIRVerifier.cpp`'s `INITIALIZE_PASS_DEPENDENCY(DominatorTreeWrapperPass)`,
/// reduced: the pasted `initializeDomPass(Registry)` in the file-scope static
/// `initializeFooOnce`, under `using namespace legacy;`. Both initializers stay;
/// `PassRegistry` moves, and with it the route through it dies at its bringer,
/// while the ordinary route holds. The call is kept and verify accepts the image
/// (before WP-264 `PassRegistry` stayed).
#[test]
fn wp264_pass_dependency_kept_while_registry_moves_e2e() {
    let src = "namespace legacy {
class PassRegistry { public: int n = 0; };
void initializeDomPass(PassRegistry &);
void initializeFooPass(PassRegistry &);
}
using namespace legacy;
#define INIT_BEGIN(passName) static void initialize##passName##Once(PassRegistry &Registry) {
#define INIT_DEP(depName) initialize##depName##Pass(Registry);
#define INIT_END(passName) \\
  } \\
  void legacy::initialize##passName##Pass(PassRegistry &Registry) { \\
    initialize##passName##Once(Registry); \\
  }
void legacy::initializeDomPass(PassRegistry &R) { R.n++; }
INIT_BEGIN(Foo)
INIT_DEP(Dom)
INIT_END(Foo)
int main() { PassRegistry r; initializeFooPass(r); return r.n - 1; }
";
    let o = published_under(
        "wp264-pass-dependency",
        &[("m.cpp", src)],
        &["m.cpp"],
        "stay legacy::initializeDomPass\nstay legacy::initializeFooPass\n",
    );
    assert!(
        o.patch.contains("-namespace legacy {\n+namespace acme {\n class PassRegistry"),
        "{}",
        o.patch
    );
    assert!(!o.patch.contains("-INIT_DEP(Dom)"), "{}", o.patch);
}

/// The program the run leaves, built by clang (through the run's VFS overlay
/// when it wrote one) and run: its exit code.
fn image_exit(o: &Published) -> i32 {
    let vfs = o.root.join("vfs.json");
    let main = o.root.join("src").join("m.cpp");
    clang_runs_fixture(&main, &o.root.join("m"), vfs.exists().then_some(vfs.as_path()))
}

/// A candidate the moved bringer's namespace adds (`spec/migrate.md` §11.3,
/// WP-264): `acme` already holds `f(R &, int)`, an exact match the call cannot
/// see before. `R` moves, and the call kept as written would find the resident by
/// argument-dependent lookup through `R` and select it. The call is written
/// qualified, so the program still calls `legacy::f`. Since WP-1088 the directive names
/// both parts beside a resident too, so the records of the reader are equal.
#[test]
fn wp264_resident_candidate_is_spelled() {
    let src = "namespace legacy { template <class T> int f(T &, int) { return 1; } }
namespace legacy { struct R {}; }
namespace acme { int f(legacy::R &, int) { return 5; } }
using namespace legacy;
int g() { R r; return f(r, 0); }
int main() { return g() - 1; }
";
    let files = [("m.cpp", src)];
    let o = published_under("wp264-resident", &files, &["m.cpp"], "stay legacy::f\n");
    assert!(o.patch.contains("+namespace acme { struct R {}; }"), "{}", o.patch);
    assert!(o.patch.contains("+using namespace legacy; using namespace ::acme;\n"), "{}", o.patch);
    assert!(o.patch.contains("return legacy::f(r, 0);"), "{}", o.patch);
    assert_eq!(image_exit(&o), 0, "{}", o.patch);
}

/// As above, but the call's name is pasted (`p##_f`), so no qualified spelling of
/// it can be written. Kept, it would call the resident `acme::do_f` (`main` would
/// return 4): nothing is written.
#[test]
fn wp264_resident_pasted_call_is_refused() {
    let src = "namespace legacy { template <class T> int do_f(T &, int) { return 1; } }
namespace legacy { struct R {}; }
namespace acme { int do_f(legacy::R &, int) { return 5; } }
using namespace legacy;
#define CALL(p) p##_f(r, 0)
int g() { R r; return CALL(do); }
int main() { return g() - 1; }
";
    let files = [("m.cpp", src)];
    let causes = refused_under("wp264-resident-pasted", &files, &["m.cpp"], "stay legacy::do_f\n");
    assert_eq!(causes, ["Changed m.cpp:6"]);
}

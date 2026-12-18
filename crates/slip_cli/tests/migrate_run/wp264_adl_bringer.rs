//! WP-264 (`spec/migrate.md` §11.3, RQ-26): an anchor some route holds is not
//! killed by a selected argument-dependent route that died at a bringer. The
//! whole run, with its per-round verify, on LLVM's pass-registration shape and
//! on a candidate the moved bringer's namespace adds.
use super::*;

struct Outcome {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
}

fn run_case(tag: &str, source: &str, policy: &str) -> Outcome {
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
    Outcome { root, summary, patch }
}

fn frozen(summary: &Value) -> Vec<String> {
    let Some(Value::Array(rows)) = get_field(summary, "frozen_observers") else {
        panic!("frozen_observers: {summary:?}");
    };
    rows.iter().map(|r| get_str(r, "cause").unwrap_or_default().to_owned()).collect()
}

/// `SafepointIRVerifier.cpp`'s `INITIALIZE_PASS_DEPENDENCY(DominatorTreeWrapperPass)`,
/// reduced: the pasted `initializeDomPass(Registry)` in the file-scope static
/// `initializeFooOnce`, under `using namespace legacy;`. Both initializers stay;
/// `PassRegistry` moves, and with it the route through it dies at its bringer,
/// while the ordinary route holds. The call is kept, the plan completes with no
/// refusal, and verify accepts every round (before WP-264: `crossing`, and the
/// pin kept `PassRegistry`).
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
    let o = run_case(
        "wp264-pass-dependency",
        src,
        "stay legacy::initializeDomPass\nstay legacy::initializeFooPass\n",
    );
    assert_eq!(get_str(&o.summary, "stop_reason"), Some("refusal_free"), "{:?}", o.summary);
    assert_eq!(get_str(&o.summary, "plan_state"), Some("complete"), "{:?}", o.summary);
    assert!(frozen(&o.summary).is_empty(), "{:?}", o.summary);
    assert!(
        o.patch.contains("-namespace legacy {\n+namespace acme {\n class PassRegistry"),
        "{}",
        o.patch
    );
    assert!(!o.patch.contains("-INIT_DEP(Dom)"), "{}", o.patch);
}

/// The last round's stay explanation: one line per staying unit, its rule
/// first.
fn last_stay_explain(root: &Path) -> String {
    let mut rounds: Vec<(u64, PathBuf)> = fs::read_dir(root.join("store"))
        .unwrap()
        .filter_map(|e| {
            let path = e.ok()?.path();
            let round = path.file_name()?.to_str()?.strip_prefix("stay-explain.")?.parse().ok()?;
            Some((round, path))
        })
        .collect();
    rounds.sort();
    fs::read_to_string(&rounds.last().expect("a stay explanation").1).unwrap()
}

/// Each round's publication gate `holders_added` (WP-264), in round order.
fn holders_added(summary: &Value) -> Vec<u64> {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else {
        panic!("rounds: {summary:?}");
    };
    rounds
        .iter()
        .filter_map(|r| get_field(r, "publication"))
        .filter_map(|p| get_u64(p, "holders_added"))
        .collect()
}

/// The program the run leaves, built by clang (through the run's VFS overlay
/// when it wrote one) and run: its exit code.
fn image_exit(o: &Outcome) -> i32 {
    let vfs = o.root.join("vfs.json");
    let main = o.root.join("src").join("m.cpp");
    clang_runs_fixture(&main, &o.root.join("m"), vfs.exists().then_some(vfs.as_path()))
}

/// A candidate the moved bringer's namespace adds (`spec/migrate.md` §11.3,
/// WP-264): `acme` already holds `f(R &, int)`, an exact match the call cannot
/// see before. `R` moves; the route through it dies at its bringer and the
/// directive's route to the staying template holds, so P0 keeps the call. In
/// the image, argument-dependent lookup through `R` finds the resident and
/// selects it, and verify rejects the reader for a finding on `g`, the unit
/// holding the kept call. The gate makes `g` a bringer holder instead of
/// freezing the reader: the next round walks `g` as WP-398 did, spells the
/// call `::legacy::f(r, 0)` and moves `R`, which is main's result before
/// WP-264. The program still calls `legacy::f`.
#[test]
fn wp264_resident_candidate_spelled_after_verify() {
    let src = "namespace legacy { template <class T> int f(T &, int) { return 1; } }
namespace legacy { struct R {}; }
namespace acme { int f(legacy::R &, int) { return 5; } }
using namespace legacy;
int g() { R r; return f(r, 0); }
int main() { return g() - 1; }
";
    let o = run_case("wp264-resident", src, "stay legacy::f\n");
    assert!(frozen(&o.summary).is_empty(), "{:?}", o.summary);
    assert_eq!(get_str(&o.summary, "stop_reason"), Some("refusal_free"), "{:?}", o.summary);
    assert_eq!(get_str(&o.summary, "plan_state"), Some("complete"), "{:?}", o.summary);
    assert_eq!(holders_added(&o.summary).first(), Some(&1), "{:?}", o.summary);
    assert!(o.patch.contains("+namespace acme { struct R {}; }"), "{}", o.patch);
    assert!(o.patch.contains("return ::legacy::f(r, 0);"), "{}", o.patch);
    assert_eq!(image_exit(&o), 0, "{}", o.patch);
}

/// As above, but the call's name is pasted (`p##_f`), so the WP-398 walk's
/// spelling of it is refused (`crossing`), and that refusal pins the bringer:
/// `R` stays and the call is kept, nothing frozen. The pin comes only after
/// the gate made `g` a bringer holder, never before the spelling was tried.
#[test]
fn wp264_resident_pasted_call_pins_its_bringer() {
    let src = "namespace legacy { template <class T> int do_f(T &, int) { return 1; } }
namespace legacy { struct R {}; }
namespace acme { int do_f(legacy::R &, int) { return 5; } }
using namespace legacy;
#define CALL(p) p##_f(r, 0)
int g() { R r; return CALL(do); }
int main() { return g() - 1; }
";
    let o = run_case("wp264-resident-pasted", src, "stay legacy::do_f\n");
    assert!(frozen(&o.summary).is_empty(), "{:?}", o.summary);
    assert_eq!(get_str(&o.summary, "stop_reason"), Some("refusal_free"), "{:?}", o.summary);
    assert_eq!(holders_added(&o.summary).first(), Some(&1), "{:?}", o.summary);
    let stays = last_stay_explain(&o.root);
    assert!(stays.lines().any(|l| l.starts_with("S6\tpin\tlegacy::R\t")), "{stays}");
    assert!(o.patch.is_empty(), "{}", o.patch);
    assert_eq!(image_exit(&o), 0);
}

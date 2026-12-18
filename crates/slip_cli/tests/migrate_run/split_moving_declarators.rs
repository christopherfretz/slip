//! Out-of-line moving declarators across refused openings and split/wrapped
//! headers: deferral behind refused openings and split-session certification
//! under real Clang and strict `slip verify`.
use super::wp438_judge::run_with_options;
use super::*;

const BASE_RO: &str = "#pragma once
namespace legacy {
int dep_anchor();
}
";

pub(super) fn run_with_policy_and_verify(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy_text: &str,
) -> (String, Value, Value) {
    let root = test_root(&format!("split-moving-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let policy = root.join("policy.txt");
    fs::write(&policy, policy_text).unwrap();
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let (patch, vfs, decl, summary, report) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("verify-report.json"),
    );
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--policy", &policy),
        ("--store", &migrate_store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    wp343_compile_image(tag, &src, &vfs, tus, &patch_text);
    // Link and run the main TU on both pre and post images when it is a single TU.
    if let [main_tu] = tus {
        let pre_rc = clang_runs_fixture(&src.join(main_tu), &root.join("pre_bin"), None);
        let post_rc = clang_runs_fixture(&src.join(main_tu), &root.join("post_bin"), Some(&vfs));
        assert_eq!(pre_rc, 0, "{tag}: pre binary failed");
        assert_eq!(post_rc, 0, "{tag}: post binary failed\n{patch_text}");
    }
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--store", &verify_store),
        ("--owned", &src),
        ("--readonly", &dep),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let ov_hex = get_str(&summary, "overlay").expect("overlay produced");
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&migrate_store, &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&summary, "units") else {
        panic!("{tag}: units");
    };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    assert_eq!(ids.len(), tus.len(), "{tag}: every TU edited: {summary:?}");
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store.as_path()),
        ("--declared", &decl),
        ("--harness-selection", &selection),
        ("--report", &report),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    (patch_text, json::parse(&fs::read(&report).unwrap()).unwrap(), summary)
}

#[test]
fn yaml_traits_refused_macro_openings_defer_and_move_io_declarators() {
    const HEADER: &str = "#pragma once
#include \"dep/base.h\"
namespace legacy {
namespace yaml {
struct Node { int v; };
struct IO {
  int v;
  IO(int x);
  ~IO();
  void set(int x);
  Node *get();
  Node val();
  static int count;
};
template <class T> struct Seq {};
}
}
#define REOPEN_SEQ(T) \\
  namespace legacy { namespace yaml { \\
    template <> struct Seq<T> { static int tag() { return 1; } }; \\
  } }
REOPEN_SEQ(int)
REOPEN_SEQ(long)
";
    const CPP: &str = "#include \"yaml_traits.h\"
using namespace legacy;
yaml::IO::IO(int x) : v(x) { ++count; }
yaml::IO::~IO() { --count; }
void yaml::IO::set(int x) { v = x; }
yaml::Node *yaml::IO::get() { return nullptr; }
yaml::Node yaml::IO::val() { return yaml::Node{v}; }
int yaml::IO::count = 0;
int main() {
  yaml::IO io(4);
  io.set(7);
  yaml::Node n = io.val();
  int ok = (io.get() == nullptr) && (n.v == 7) && (yaml::IO::count == 1)
      && (yaml::Seq<int>::tag() == 1) && (yaml::Seq<long>::tag() == 1);
  return ok ? 0 : 1;
}
";
    let (patch, report, summary) = run_with_policy_and_verify(
        "yaml-macro-defer",
        &[("dep/base.h", BASE_RO), ("yaml_traits.h", HEADER), ("yaml_traits.cpp", CPP)],
        &["yaml_traits.cpp"],
        "",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert!(rounds.len() >= 2, "expected multi-round deferral: {summary:?}");
    assert!(
        get_u64(&rounds[0], "lookup_retries").is_some_and(|n| n >= 6),
        "all 6 IO declarators defer in round 1: {summary:?}"
    );
    assert_eq!(get_u64(&rounds[1], "lookup_retries"), Some(0), "{summary:?}");
    // Every IO declarator moved to acme::yaml::IO (value-return uses unrooted).
    assert!(patch.contains("+namespace acme {"), "{patch}");
    assert!(patch.contains("+::acme::yaml::IO::IO(int x)"), "{patch}");
    assert!(patch.contains("+::acme::yaml::IO::~IO()"), "{patch}");
    assert!(patch.contains("+void ::acme::yaml::IO::set(int x)"), "{patch}");
    assert!(patch.contains("+::acme::yaml::Node *::acme::yaml::IO::get()"), "{patch}");
    assert!(patch.contains("+::acme::yaml::Node acme::yaml::IO::val()"), "{patch}");
    assert!(patch.contains("+int ::acme::yaml::IO::count = 0;"), "{patch}");
    wp343_verified("yaml-macro-defer", &report, &patch);
}

#[test]
fn wrapped_split_header_moves_member_and_namespace_declarators() {
    const HEADER: &str = "#pragma once
namespace legacy {
namespace yaml {
struct Stayer {
  int k;
  Stayer();
  int stay();
};
struct Node { int v; };
struct IO {
  int v;
  IO(int x);
  ~IO();
  void set(int x);
  Node *get();
  Node val();
  static int count;
};
}
namespace cl {
int stayer();
int mover();
extern int flag;
}
}
";
    const CPP: &str = "#include \"split.h\"
using namespace legacy;
yaml::Stayer::Stayer() : k(3) {}
int yaml::Stayer::stay() { return k; }
yaml::IO::IO(int x) : v(x) { ++count; }
yaml::IO::~IO() { --count; }
void yaml::IO::set(int x) { v = x; }
yaml::Node *yaml::IO::get() { return nullptr; }
yaml::Node yaml::IO::val() { return yaml::Node{v}; }
int yaml::IO::count = 0;
int cl::stayer() { return 2; }
int cl::mover() { return flag + 5; }
int cl::flag = 10;
int main() {
  yaml::Stayer s;
  yaml::IO io(4);
  io.set(9);
  int sum = s.stay() + io.val().v + yaml::IO::count + cl::stayer() + cl::mover();
  return (io.get() == nullptr && sum == 3 + 9 + 1 + 2 + 15) ? 0 : 1;
}
";
    let (patch, report, summary) = run_with_policy_and_verify(
        "wrapped-split",
        &[("split.h", HEADER), ("split.cpp", CPP)],
        &["split.cpp"],
        "stay legacy::yaml::Stayer\nstay legacy::cl::stayer\n",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    // Moving declarators move to acme::...
    assert!(patch.contains("+::acme::yaml::IO::IO(int x)"), "{patch}");
    assert!(patch.contains("+::acme::yaml::IO::~IO()"), "{patch}");
    assert!(patch.contains("+void ::acme::yaml::IO::set(int x)"), "{patch}");
    assert!(patch.contains("+::acme::yaml::Node *::acme::yaml::IO::get()"), "{patch}");
    assert!(patch.contains("+::acme::yaml::Node acme::yaml::IO::val()"), "{patch}");
    assert!(patch.contains("+int ::acme::yaml::IO::count = 0;"), "{patch}");
    assert!(patch.contains("+int ::acme::cl::mover()"), "{patch}");
    assert!(patch.contains("+int ::acme::cl::flag = 10;"), "{patch}");
    // Staying declarators remain in legacy::...
    assert!(patch.contains("+::legacy::yaml::Stayer::Stayer()"), "{patch}");
    assert!(patch.contains("+int ::legacy::yaml::Stayer::stay()"), "{patch}");
    assert!(patch.contains("+int ::legacy::cl::stayer()"), "{patch}");
    wp343_verified("wrapped-split", &report, &patch);
}

#[test]
fn readonly_opening_control_keeps_declarator_in_legacy() {
    const RO: &str = "#pragma once
namespace legacy {
namespace yaml {
struct Fixed {
  int k;
  Fixed();
  int run();
};
}
}
";
    const OWN: &str = "#pragma once
#include \"dep/ro.h\"
namespace legacy {
namespace yaml {
struct IO {
  int set(int x);
};
template <class T> struct Seq {};
}
}
#define REOPEN_SEQ(T) \\
  namespace legacy { namespace yaml { \\
    template <> struct Seq<T> { static int tag() { return 1; } }; \\
  } }
REOPEN_SEQ(int)
";
    const CPP: &str = "#include \"own.h\"
using namespace legacy;
yaml::Fixed::Fixed() : k(5) {}
int yaml::Fixed::run() { return k; }
int yaml::IO::set(int x) { return x + 1; }
int main() {
  yaml::Fixed f;
  yaml::IO io;
  return (f.run() == 5 && io.set(2) == 3 && yaml::Seq<int>::tag() == 1) ? 0 : 1;
}
";
    let (patch, report, summary) = run_with_policy_and_verify(
        "ro-control",
        &[("dep/ro.h", RO), ("own.h", OWN), ("main.cpp", CPP)],
        &["main.cpp"],
        "",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    // Moving IO moves; read-only Fixed stays in legacy.
    assert!(patch.contains("+int ::acme::yaml::IO::set(int x)"), "{patch}");
    assert!(patch.contains("+::legacy::yaml::Fixed::Fixed()"), "{patch}");
    assert!(patch.contains("+int ::legacy::yaml::Fixed::run()"), "{patch}");
    assert!(!patch.contains("acme::yaml::Fixed"), "{patch}");
    wp343_verified("ro-control", &report, &patch);
}

#[test]
fn repeated_opening_refusal_retries_declarator_again() {
    const PERSISTENT: &str = "#pragma once
#define namespace namespace
#undef namespace
struct Opaque;
#define CONVERSIONS(T) \\
  inline T *unwrap(Opaque *p) { return reinterpret_cast<T *>(p); } \\
  inline Opaque *wrap(const T *p) { return reinterpret_cast<Opaque *>(const_cast<T *>(p)); }
namespace legacy {
struct Buffer {};
CONVERSIONS(Buffer)
int unrelated();
namespace yaml {
struct Other {};
}
}
";
    const IO_H: &str = "#pragma once
#include \"dep/base.h\"
namespace legacy {
namespace yaml {
struct IO { void set(int x); };
}
}
";
    const CPP: &str = "#include \"persistent.h\"
#include \"io.h\"
using namespace legacy;
void yaml::IO::set(int x) { (void)x; }
int main() { yaml::IO io; io.set(1); return 0; }
";
    let root = test_root("split-moving-retry-again");
    let summary = run_with_options(
        &root,
        "0",
        CPP,
        "stay legacy::Buffer\n",
        &[("dep/base.h", BASE_RO), ("persistent.h", PERSISTENT), ("io.h", IO_H)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert!(rounds.len() >= 2, "{summary:?}");
    assert!(
        get_u64(&rounds[0], "lookup_retries").is_some_and(|n| n >= 1),
        "declarator defers in round 1: {summary:?}"
    );
    assert!(
        get_u64(&rounds[1], "lookup_retries").is_some_and(|n| n >= 1),
        "the opening refuses again with a fresh pin, so the declarator waits again: {summary:?}"
    );
    // A macro named `namespace` leaves no inserted cut safe in this unit,
    // so once the opening stops refusing, the declarator refuses itself and
    // pins `IO`.
    assert!(
        rounds.iter().any(|r| get_u64(
            get_field(r, "sites_by_reason").unwrap(),
            "declarator_placement_unknown"
        )
        .is_some()),
        "{summary:?}"
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("acme::yaml::IO"), "never publishes uncertified edit:\n{patch}");
    // Diagnostic only: the refused declarator's note names the step and
    // the split session's state.
    let notes: Vec<String> = fs::read_dir(root.join("store").join("edits"))
        .unwrap()
        .map(|e| {
            let (code, out, err) =
                run_slip_env(&[OsString::from("dump"), e.unwrap().path().into()], None);
            assert_eq!(code, 0, "{err}");
            out
        })
        .flat_map(|out| out.lines().map(str::to_owned).collect::<Vec<_>>())
        .filter(|l| l.contains("declarator_refusal: "))
        .collect();
    assert!(
        notes.iter().any(|n| n.contains("first=split_session") && n.contains("session=refused")),
        "{notes:#?}"
    );
    // The member declarator behind the refused opening: no split session, so
    // the in-place member query refuses for want of certified openings, and
    // no retry runs.
    assert!(
        notes.iter().any(|n| n.contains("first=member_in_place_no_openings retried=not_run")),
        "{notes:#?}"
    );
}

#[test]
fn member_specialization_fails_closed_without_blocking_unrelated_io_movers() {
    const HEADER: &str = "#pragma once
#include \"dep/base.h\"
namespace legacy {
namespace yaml {
struct IO { int set(int x); };
template <class T> struct Seq {};
}
}
namespace legacy {
namespace traits {
struct Fixed { int k; };
template <class T> struct ScalarTraits {};
template <> struct ScalarTraits<int> { static int output(int x); };
}
}
#define REOPEN_SEQ(T) \\
  namespace legacy { namespace yaml { \\
    template <> struct Seq<T> { static int tag() { return 1; } }; \\
  } }
REOPEN_SEQ(int)
";
    const CPP: &str = "#include \"spec.h\"
using namespace legacy;
int yaml::IO::set(int x) { return x + 2; }
int traits::ScalarTraits<int>::output(int x) { return x * 3; }
int main() {
  yaml::IO io;
  traits::Fixed f{1};
  return (io.set(4) == 6 && traits::ScalarTraits<int>::output(5) == 15 && yaml::Seq<int>::tag() == f.k) ? 0 : 1;
}
";
    let (patch, report, summary) = run_with_policy_and_verify(
        "member-spec-fail-closed",
        &[("dep/base.h", BASE_RO), ("spec.h", HEADER), ("spec.cpp", CPP)],
        &["spec.cpp"],
        "stay legacy::traits::Fixed\n",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    // Kiln WP-5273 certifies out-of-line member spellings of explicit
    // specializations, so both IO::set and ScalarTraits<int>::output move cleanly.
    assert!(patch.contains("+int ::acme::yaml::IO::set(int x)"), "{patch}");
    assert!(patch.contains("+int ::acme::traits::ScalarTraits<int>::output(int x)"), "{patch}");
    wp343_verified("member-spec-fail-closed", &report, &patch);
}

#[test]
fn retained_declarator_behind_refused_opening_certifies_cleanly() {
    // A retained (Side::S) declarator behind a refused macro opening has no
    // exact-site proof in the first round, and a new leading `::` before its
    // declarator-id could continue the type's nested-name (WP-252: on both
    // sides). It is deferred as `DeclaratorPlacementUnknown`, then certified
    // by Kiln once the opening settles, cleanly under Clang and strict Verify.
    const RO: &str = "#pragma once
namespace legacy {
namespace yaml {
struct Fixed { int run(); };
}
}
";
    const MACRO_H: &str = "#pragma once
#include \"dep/ro.h\"
namespace legacy {
namespace yaml {
template <class T> struct Seq {};
int ok() { return 1; }
}
}
#define REOPEN_SEQ(T) \\
  namespace legacy { namespace yaml { \\
    template <> struct Seq<T> { static int tag() { return 1; } }; \\
  } }
REOPEN_SEQ(int)
";
    const CPP: &str = "#include \"macro.h\"
using namespace legacy;
int yaml::Fixed::run() { return 5; }
int main() { ::legacy::yaml::Fixed f; return (f.run() == 5 && ::legacy::yaml::ok() == 1 && ::legacy::yaml::Seq<int>::tag() == 1) ? 0 : 1; }
";
    let (patch, report, summary) = run_with_policy_and_verify(
        "retained-behind-refused-opening",
        &[("dep/ro.h", RO), ("macro.h", MACRO_H), ("main.cpp", CPP)],
        &["main.cpp"],
        "",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(1), "{summary:?}");
    let deferred = get_field(&rounds[0], "block_refusals").unwrap();
    assert_eq!(get_u64(deferred, "declarator_placement_unknown"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "lookup_retries"), Some(0), "{summary:?}");
    assert!(patch.contains("+int ::legacy::yaml::Fixed::run()"), "{patch}");
    assert!(!patch.contains("acme::yaml::Fixed"), "{patch}");
    wp343_verified("retained-behind-refused-opening", &report, &patch);
}

#[test]
fn paired_using_directive_certifies_moving_declarators_via_split_session() {
    // `dep/ro.h` keeps a read-only `legacy::yaml::stay_yaml()`, so:
    //  - `using namespace legacy;` is paired with `using namespace ::acme;`;
    //  - `yaml::` becomes ambiguous under the paired directives and MUST be
    //    requalified;
    //  - `api.h` has no wrapped or refused openings (`world.in_place_openings`
    //    is `Some`), so only `|| !after_image.is_empty()` in `claims.rs`
    //    builds the split session carrying the paired directives;
    //  - `split_declarator` certifies rooted `::acme::yaml::IO::set` (and
    //    `::acme::yaml::free_fn`), whereas `in_place_member_path` would emit
    //    unrooted `acme::yaml::IO::set`.
    const RO_H: &str = "#pragma once
namespace legacy {
namespace yaml {
int stay_yaml();
}
}
";
    const API_H: &str = "#pragma once
#include \"dep/ro.h\"
namespace legacy {
namespace yaml {
struct IO { void set(int x); };
int free_fn();
}
}
";
    const CPP: &str = "#include \"api.h\"
using namespace legacy;
void yaml::IO::set(int x) { (void)x; }
int yaml::free_fn() { return 7; }
int main() {
  yaml::IO io;
  io.set(1);
  return yaml::free_fn() == 7 ? 0 : 1;
}
";
    let (patch, report, summary) = run_with_policy_and_verify(
        "paired-directive-moving-decl",
        &[("dep/ro.h", RO_H), ("api.h", API_H), ("main.cpp", CPP)],
        &["main.cpp"],
        "",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(patch.contains("+void ::acme::yaml::IO::set(int x)"), "{patch}");
    assert!(patch.contains("+int ::acme::yaml::free_fn()"), "{patch}");
    assert!(!patch.contains("+void acme::yaml::IO::set"), "{patch}");
    wp343_verified("paired-directive-moving-decl", &report, &patch);
}

#[test]
fn wrapped_extern_c_declarators_certify_and_verify() {
    // A wrapped header with a sibling stayer and an `extern "C"` function
    // defined out-of-line with a named return type that glues with a leading
    // `::` (so `Unrooted` / `ParenthesizedRooted` are exercised).
    const HEADER: &str = "#pragma once
#include \"dep/base.h\"
struct Ret { int v; };
namespace legacy {
namespace yaml {
struct StaySibling { int k; };
extern \"C\" Ret c_fn();
int other_mover();
}
}
";
    const CPP: &str = "#include \"c_api.h\"
using namespace legacy;
Ret yaml::c_fn() { return Ret{3}; }
int yaml::other_mover() { return 4; }
int main() {
  yaml::StaySibling s{1};
  return (yaml::c_fn().v == 3 && yaml::other_mover() == 4 && s.k == 1) ? 0 : 1;
}
";
    let (patch, report, summary) = run_with_policy_and_verify(
        "wrapped-extern-c-gluing",
        &[("dep/base.h", BASE_RO), ("c_api.h", HEADER), ("main.cpp", CPP)],
        &["main.cpp"],
        "stay legacy::yaml::StaySibling\n",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(patch.contains("+int ::acme::yaml::other_mover()"), "{patch}");
    assert!(!patch.contains("(::c_fn)"), "must never emit corrupt parenthesized root:\n{patch}");
    wp343_verified("wrapped-extern-c-gluing", &report, &patch);
}

#[test]
fn split_session_projection_refusal_pins_moving_declarator_dpu() {
    // Paired `using namespace legacy;` plus a follower `using namespace sys;`
    // whose nominee exists on both sides causes `retained::session` to return
    // `Some(Err(DirectiveNomination))` even though `api.h`'s opening of
    // `legacy::yaml` is unwrapped (`in_place_openings` is `Some`).
    // `exact_declarator_spelling` must fail closed with
    // `declarator_placement_unknown` rather than falling through to Kiln's
    // in-place query (which ignores the paired directives).
    const RO_H: &str = "#pragma once
namespace legacy {
namespace sys { namespace inner { inline int stays() { return 2; } } }
namespace yaml { inline int stay_yaml() { return 1; } }
}
";
    const API_H: &str = "#pragma once
#include \"dep/ro.h\"
namespace legacy {
namespace sys { namespace inner {} }
namespace yaml {
struct IO { void set(int x); };
}
}
";
    const CPP: &str = "#include \"api.h\"
using namespace legacy;
using namespace sys::inner;
void yaml::IO::set(int x) { (void)x; }
int main() {
  yaml::IO io;
  io.set(1);
  return (stays() == 2 && yaml::stay_yaml() == 1) ? 0 : 1;
}
";
    const OTHER_CPP: &str = "#include \"dep/ro.h\"
namespace legacy { int unrelated_mover() { return 9; } }
int use_unrelated() { return legacy::unrelated_mover(); }
";
    let (patch, report, summary) = run_with_policy_and_verify(
        "split-projection-refusal-dpu",
        &[("dep/ro.h", RO_H), ("api.h", API_H), ("main.cpp", CPP), ("other.cpp", OTHER_CPP)],
        &["main.cpp", "other.cpp"],
        "",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert!(rounds.len() >= 2, "round 1 must pin IO via DPU: {summary:?}");
    let r1_sites = get_field(&rounds[0], "sites_by_reason").unwrap();
    assert!(
        get_u64(r1_sites, "declarator_placement_unknown").is_some_and(|n| n >= 1),
        "expected round-1 declarator_placement_unknown refusal: {summary:?}"
    );
    assert!(patch.contains("acme::unrelated_mover()"), "unrelated TU still moves:\n{patch}");
    wp343_verified("split-projection-refusal-dpu", &report, &patch);
}

//! Review probe (WP-484 r2): partial moves over the coordinator's attack shapes
//! (overloads, a lambda parameter, a typedef'd / aliased function pointer used as a
//! parameter type, a block-scope function declaration, a default template argument,
//! a member template). The writer and the named type land on different sides, so
//! every prototype site must be requalified from its WRITER's side. Each requalified
//! token is then swapped for a same-shaped wrong entity (`other::`): verify must
//! refuse every compilable wrong twin.
use super::*;

fn run_partial(name: &str, source: &str, policy: &str, moved_spelling: &[&str]) {
    let f = Fixture::new(name);
    f.write("s/main.cpp", source);
    f.write("policy.txt", policy);
    f.db(&["main.cpp"]);
    let mut cmd = proc::program(SLIP);
    cmd.current_dir(&f.root).env("SLIP_HARNESS", "1").args([
        "migrate", "run", "--db", "cdb.json", "--owned", "s", "--policy", "policy.txt",
        "--from", "legacy", "--to", "acme", "--store", "run", "--vfs", "vfs.json",
        "--summary", "summary.json", "--declared", "d.decl", "--placement-assumptions",
        "--closed-world", "-j", "1",
    ]);
    let ran = run_bounded(cmd);
    assert_eq!(ran.code(), Some(0), "{name}: {ran:?}");
    let read = |p| json::parse(&std::fs::read(f.path(p)).unwrap()).unwrap();
    let summary = read("summary.json");
    eprintln!("{name}: summary {summary:?}");
    assert_eq!(str_at(&summary, "stop_reason"), "refusal_free", "{name}: {summary:?}");
    let vfs = read("vfs.json");
    let [root] = get(&vfs, "roots").as_array().unwrap() else { panic!("{name}: {vfs:?}") };
    let [file] = get(root, "contents").as_array().unwrap() else { panic!("{name}: {root:?}") };
    let right = std::fs::read_to_string(f.path(str_at(file, "external-contents"))).unwrap();
    eprintln!("{name}: right image\n{right}");
    let plan = f.parse();
    let mut paths = Vec::new();
    let mut args = image(&f, &mut paths);
    args.extend(["--declared", "d.decl"]);
    let compiles = |src: &str| {
        let path = f.write("post/main.cpp", src);
        let mut clang = oracle::oracle().compile();
        clang.args(["-std=c++17", "-fsyntax-only"]).arg(path);
        run_bounded(clang).code() == Some(0)
    };
    assert!(compiles(&right), "{name}: right image failed to compile:\n{right}");
    let (out, report) = f.verify_report(&plan, &args);
    assert_verdict(&out, &report, "verified");
    for needle in moved_spelling {
        assert!(right.contains(needle), "{name}: expected `{needle}` in\n{right}");
    }
    let mut twins = 0usize;
    for spelled in ["acme::MoveTag", "legacy::StayTag"] {
        let wrong_to = if spelled.starts_with("acme") { "other::MoveTag" } else { "other::StayTag" };
        for (lo, token) in right.match_indices(spelled) {
            let mut wrong = right.clone();
            wrong.replace_range(lo..lo + token.len(), wrong_to);
            if !compiles(&wrong) {
                continue;
            }
            twins += 1;
            let (out, report) = f.verify_report(&plan, &args);
            assert_verdict(&out, &report, "not_verified");
            eprintln!("{name}: twin at {lo} ({spelled}) refused: {:?}", states(&report));
        }
    }
    eprintln!("{name}: {twins} compilable wrong twins, all refused");
    assert!(twins > 0, "{name}: no compilable wrong twin");
}

/// Writers stay, the named type moves: each staying writer's prototype must
/// spell the moved type in `acme`.
#[test]
fn zz484_partial_writers_stay_type_moves() {
    let source = "\
namespace other { struct MoveTag {}; struct StayTag {}; }
namespace legacy {
struct MoveTag {};
struct StayTag {};
template<class T> void ov(void (*)(MoveTag, T));
template<class T> void ov(int, void (*)(MoveTag, T));
inline auto lam = [](void (*)(MoveTag)) {};
typedef void (*CbT)(MoveTag);
using CbA = void (*)(MoveTag);
inline void useT(CbT) {}
inline void useA(CbA) {}
inline void outer() { void inner(void (*)(MoveTag)); }
template<class T, class P = void (*)(MoveTag, T)> struct DefS {};
}
";
    let policy = "stay legacy::StayTag\nstay legacy::ov\nstay legacy::lam\nstay legacy::CbT\n\
stay legacy::CbA\nstay legacy::useT\nstay legacy::useA\nstay legacy::outer\nstay legacy::DefS\n";
    run_partial("zz484-partial-stay", source, policy, &["acme::MoveTag"]);
}

/// Writers move, the named type stays: each moving writer's prototype must
/// spell the staying type in `legacy`.
#[test]
fn zz484_partial_writers_move_type_stays() {
    let source = "\
namespace other { struct MoveTag {}; struct StayTag {}; }
namespace legacy {
struct MoveTag {};
struct StayTag {};
template<class T> void ov(void (*)(StayTag, T));
template<class T> void ov(int, void (*)(StayTag, T));
inline auto lam = [](void (*)(StayTag)) {};
typedef void (*CbT)(StayTag);
using CbA = void (*)(StayTag);
inline void useT(CbT) {}
inline void useA(CbA) {}
inline void outer() { void inner(void (*)(StayTag)); }
template<class T, class P = void (*)(StayTag, T)> struct DefS {};
struct Mover { template<class T> void m(void (*)(StayTag, T)); };
}
";
    let policy = "stay legacy::StayTag\n";
    run_partial("zz484-partial-move", source, policy, &["legacy::StayTag"]);
}

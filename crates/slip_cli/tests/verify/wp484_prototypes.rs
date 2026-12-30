//! The same ten prototypes as the relocation holder test. The right
//! image must come from the planner. Each wrong twin changes just one
//! owned name to another complete type, so every twin still parses.
use super::*;

const SOURCE: &str = include_str!("../../../../tests/common/wp484_prototypes.cpp");

#[test]
fn wp484_nested_prototypes_move_and_reject_each_wrong_target() {
    let f = Fixture::new("wp484-prototypes");
    f.write("s/main.cpp", SOURCE);
    f.db(&["main.cpp"]);
    let mut cmd = proc::program(SLIP);
    cmd.current_dir(&f.root).env("SLIP_HARNESS", "1").args([
        "migrate",
        "run",
        "--judged-control",
        "--records-only",
        "--db",
        "cdb.json",
        "--owned",
        "s",
        "--from",
        "legacy",
        "--to",
        "acme",
        "--store",
        "run",
        "--vfs",
        "vfs.json",
        "--summary",
        "summary.json",
        "--declared",
        "d.decl",
        "--placement-assumptions",
        "--closed-world",
        "-j",
        "1",
    ]);
    let ran = run_bounded(cmd);
    assert_eq!(ran.code(), Some(0), "{ran:?}");
    let read = |name| json::parse(&std::fs::read(f.path(name)).unwrap()).unwrap();
    let summary = read("summary.json");
    assert_eq!(str_at(&summary, "stop_reason"), "refusal_free");
    assert_eq!(str_at(&summary, "plan_state"), "complete");
    let vfs = read("vfs.json");
    let [root] = get(&vfs, "roots").as_array().unwrap() else { panic!("{vfs:?}") };
    let [file] = get(root, "contents").as_array().unwrap() else { panic!("{root:?}") };
    let right = std::fs::read_to_string(f.path(str_at(file, "external-contents"))).unwrap();
    assert_eq!(right, SOURCE.replace("legacy", "acme"));
    let plan = f.parse();
    let mut paths = Vec::new();
    let mut args = image(&f, &mut paths);
    args.extend(["--declared", "d.decl"]);
    let check = |source: &str| {
        let path = f.write("post/main.cpp", source);
        let mut clang = oracle::oracle().compile();
        clang.args(["-std=c++17", "-fsyntax-only"]).arg(path);
        let built = run_bounded(clang);
        assert_eq!(built.code(), Some(0), "{built:?}");
        f.verify_report(&plan, &args)
    };
    let (out, report) = check(&right);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    let sites: Vec<_> = right.match_indices("acme::Tag").collect();
    let writers = [
        "by_ptr",
        "by_ref",
        "by_member",
        "nested",
        "Class",
        "fun",
        "Alias",
        "var",
        "Member",
        "Host",
    ];
    assert_eq!(sites.len(), writers.len());
    for ((lo, token), writer) in sites.into_iter().zip(writers) {
        let mut wrong = right.clone();
        wrong.replace_range(lo..lo + token.len(), "other::Tag");
        let (out, report) = check(&wrong);
        let name = format!("legacy::{writer}");
        assert!(
            groups(&report).iter().any(|(kind, decl)| {
                matches!(kind.as_str(), "changed" | "removed") && decl.contains(&name)
            }),
            "{name}: {out:?}"
        );
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0], "{wrong}");
    }
}

/// Every spelling moves. `left` are the movers which the report counts as stayers.
fn check_closed_world_shapes(name: &str, source: &str, left: &[&str]) {
    let f = Fixture::new(name);
    f.write("s/main.cpp", source);
    f.db(&["main.cpp"]);
    let mut cmd = proc::program(SLIP);
    cmd.current_dir(&f.root).env("SLIP_HARNESS", "1").args([
        "migrate",
        "run",
        "--judged-control",
        "--records-only",
        "--db",
        "cdb.json",
        "--owned",
        "s",
        "--from",
        "legacy",
        "--to",
        "acme",
        "--store",
        "run",
        "--vfs",
        "vfs.json",
        "--summary",
        "summary.json",
        "--declared",
        "d.decl",
        "--placement-assumptions",
        "--closed-world",
        "-j",
        "1",
    ]);
    let ran = run_bounded(cmd);
    assert_eq!(ran.code(), Some(0), "{name}: {ran:?}");
    let read = |p| json::parse(&std::fs::read(f.path(p)).unwrap()).unwrap();
    let summary = read("summary.json");
    assert_eq!(str_at(&summary, "stop_reason"), "refusal_free", "{name}: {summary:?}");
    let state = if left.is_empty() { "complete" } else { "partial" };
    assert_eq!(str_at(&summary, "plan_state"), state, "{name}: {summary:?}");
    let rows = get(get(&summary, "stayer_census"), "rows").as_array().unwrap();
    let rows: Vec<_> = rows.iter().map(|row| str_at(row, "name")).collect();
    assert_eq!(rows, left, "{name}");
    let vfs = read("vfs.json");
    let [root] = get(&vfs, "roots").as_array().unwrap() else { panic!("{name}: {vfs:?}") };
    let [file] = get(root, "contents").as_array().unwrap() else { panic!("{name}: {root:?}") };
    let right = std::fs::read_to_string(f.path(str_at(file, "external-contents"))).unwrap();
    assert_eq!(right, source.replace("legacy", "acme"), "{name}");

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
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0], "{name}");

    let mut checked_twins = 0usize;
    for (lo, token) in right.match_indices("acme::Tag") {
        let mut wrong = right.clone();
        wrong.replace_range(lo..lo + token.len(), "other::Tag");
        if !compiles(&wrong) {
            continue;
        }
        checked_twins += 1;
        let (out, report) = f.verify_report(&plan, &args);
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0], "{name}: {wrong}");
    }
    assert!(checked_twins > 0, "{name}: expected at least one compilable wrong twin");
}

#[test]
fn wp484_additional_prototype_shapes_verify_and_reject_wrong_twins() {
    let combined = "\
namespace other { struct Tag {}; }
namespace legacy {
struct Tag {};
int choose(int);
template<class T> void ov(void (*)(legacy::Tag, decltype(choose(T{}))));
template<class T> void ov(int, void (*)(legacy::Tag, decltype(choose(T{}))));
inline void ov2(void (*)(legacy::Tag));
inline void ov2(int, void (*)(legacy::Tag));
inline auto lam = [](void (*)(legacy::Tag)) {};
template<class T> void withlam() { auto l = [](void (*)(legacy::Tag, decltype(choose(T{})))) {}; (void)l; }
template<class T, class P = void (*)(void (*)(legacy::Tag, decltype(choose(T{}))))> struct DefNest {};
inline auto glam = [] { return [](void (*)(legacy::Tag)) {}; };
typedef void (*CbT)(legacy::Tag);
using CbA = void (*)(legacy::Tag);
inline void useT(CbT) {}
inline void useA(CbA) {}
template<class T> using CbD = void (*)(legacy::Tag, decltype(choose(T{})));
template<class T> void useD(CbD<T>);
inline void outer() { void inner(void (*)(legacy::Tag)); }
template<class T> void touter() { void tinner(void (*)(legacy::Tag, decltype(choose(T{})))); }
struct Field { void (*cb)(legacy::Tag); };
inline void h() { try {} catch (void (*)(legacy::Tag)) {} }
template<class F> struct traits;
template<class R> struct traits<R (*)(legacy::Tag)> {};
}
";
    // The one pass moves `tinner` and still reports that it stays.
    let left = ["tinner(void (*)(legacy::Tag, decltype(choose(T{}))))"];
    check_closed_world_shapes("wp484-extra-shapes", combined, &left);

    let explicit_inst = "\
namespace other { struct Tag {}; }
namespace legacy {
struct Tag {};
template<class T> void hi(void (*)(T)) {}
template<class T> struct Box { void put(void (*)(legacy::Tag)) {} };
}
template void legacy::hi<void (*)(legacy::Tag)>(void (*)(void (*)(legacy::Tag)));
template struct legacy::Box<void (*)(legacy::Tag)>;
";
    check_closed_world_shapes("wp484-explicit-inst-outside", explicit_inst, &[]);
}

#[test]
fn wp484_partial_move_requalifies_nested_prototype_by_writer_side() {
    let f = Fixture::new("wp484-partial-move");
    let main_src = "\
namespace legacy {
struct MoveTag {};
struct StayTag {};
void stays_fn(void (*)(MoveTag)) {}
struct MovesHolder { void m(void (*)(StayTag)) {} };
}
";
    f.write("s/main.cpp", main_src);
    f.write("policy.txt", "stay legacy::StayTag\nstay legacy::stays_fn\n");
    f.db(&["main.cpp"]);
    let mut cmd = proc::program(SLIP);
    cmd.current_dir(&f.root).env("SLIP_HARNESS", "1").args([
        "migrate",
        "run",
        "--judged-control",
        "--records-only",
        "--db",
        "cdb.json",
        "--owned",
        "s",
        "--policy",
        "policy.txt",
        "--from",
        "legacy",
        "--to",
        "acme",
        "--store",
        "run",
        "--vfs",
        "vfs.json",
        "--summary",
        "summary.json",
        "--declared",
        "d.decl",
        "--placement-assumptions",
        "--closed-world",
        "-j",
        "1",
    ]);
    let ran = run_bounded(cmd);
    assert_eq!(ran.code(), Some(0), "{ran:?}");
    let read = |p| json::parse(&std::fs::read(f.path(p)).unwrap()).unwrap();
    let summary = read("summary.json");
    assert_eq!(str_at(&summary, "stop_reason"), "refusal_free", "{summary:?}");
    let vfs = read("vfs.json");
    let [root] = get(&vfs, "roots").as_array().unwrap() else { panic!("{vfs:?}") };
    let [file] = get(root, "contents").as_array().unwrap() else { panic!("{root:?}") };
    let right = std::fs::read_to_string(f.path(str_at(file, "external-contents"))).unwrap();
    assert!(
        right.contains("acme::MoveTag"),
        "staying stays_fn must requalify MoveTag in its nested prototype:\n{right}"
    );
    assert!(
        right.contains("legacy::StayTag"),
        "moving MovesHolder::m must requalify StayTag in its nested prototype:\n{right}"
    );

    let plan = f.parse();
    let mut paths = Vec::new();
    let mut args = image(&f, &mut paths);
    args.extend(["--declared", "d.decl"]);
    let post = f.write("post/main.cpp", &right);
    let mut clang = oracle::oracle().compile();
    clang.args(["-std=c++17", "-fsyntax-only"]).arg(post);
    let built = run_bounded(clang);
    assert_eq!(built.code(), Some(0), "post image must compile:\n{right}\n{built:?}");
    let (out, report) = f.verify_report(&plan, &args);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
}

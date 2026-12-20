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

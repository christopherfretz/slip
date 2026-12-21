//! Review probes for the resident enumeration (attack list: blindness and
//! neighbouring residents). Helpers copied from wp532.rs.
use super::wp438_judge::run_with_options;
use super::*;
use slip_model::Shard;
use slip_model::verdict::{Finding, FindingKind, VerdictKind};

const IMPORT: &str = "namespace acme { using ::acme::pick; }\n";
const MOVE: &str = "namespace legacy { int g(){return 0;} }\n";
const LONG: &str = "namespace acme { inline int pick(long){return 1;} }\n";
const ARRIVAL: &str = "namespace legacy { inline int pick(int){return 2;} }\n";

fn judge(tag: &str, source: &str) -> (Value, Vec<Finding>) {
    let root = test_root(tag);
    let declared = root.join("declared");
    let summary = run_with_options(
        &root,
        "3",
        source,
        "",
        &[],
        &["--site-ladders", "--declared", declared.to_str().unwrap()],
    );
    let id = |v: &Value, field| Digest::from_hex(get_str(v, field).unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let ladder = rounds_of(&summary)[0].get("site_ladders").unwrap();
    let trial = &ladder.get("blame").unwrap().as_array().unwrap()[0];
    let reader = id(unit(&summary, "m.cpp"), "observer");
    let round = get_u64(trial, "verify_round").unwrap();
    let raw =
        store.read_shard(&id(&summary, "plan"), Phase::Verify, round, &reader).unwrap().unwrap();
    let shard = Shard::from_bytes(&raw).unwrap();
    let binding = shard.binding.unwrap();
    assert_eq!(binding.overlay, Some(id(trial, "overlay")));
    let decl =
        Declared::from_bytes(&store.read_declared(&binding.declared).unwrap().unwrap()).unwrap();
    assert!(decl.created().is_empty() && decl.changed().is_empty() && decl.removed().is_empty());
    let verdict = shard.verdict.unwrap();
    assert_eq!(verdict.total, verdict.findings.len() as u64);
    if verdict.total == 0 {
        assert_eq!(verdict.kind, VerdictKind::Verified);
        let bytes = fs::read(&declared).unwrap();
        let published = Declared::from_bytes(&bytes).unwrap();
        assert_eq!(published.existing_local().len(), 2);
        assert!(published.existing_local().iter().all(|e| e.file.ends_with(b"/m.cpp")));
    } else {
        assert_eq!(verdict.kind, VerdictKind::Mismatch);
        assert!(
            !fs::read_to_string(root.join("final.patch"))
                .unwrap()
                .contains("+namespace acme { inline int pick(int)")
        );
    }
    (summary, verdict.findings)
}

// Compare deliberately altered source with the original migration's
// actual resident lists. A fresh parse supplies an ordinary verify map.
fn changed_resident(tag: &str, before: &str, after: &str) -> Vec<Value> {
    let root = test_root(tag);
    let declared = root.join("declared");
    // Include namespace-scope consteval blocks, which require C++26.
    let summary = wp438_judge::run_with_standard(
        &root,
        "3",
        before,
        "",
        &[],
        &["--declared", declared.to_str().unwrap()],
        "c++2c",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(get_str(&summary, "overlay").is_some());
    let src = root.join("src");
    let post = root.join("post");
    let store = root.join("strict");
    let report = root.join("report.json");
    fs::create_dir_all(post.join("dep")).unwrap();
    fs::write(post.join("m.cpp"), after.replace("namespace legacy", "namespace acme")).unwrap();
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--store", store.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, stdout, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{stdout}\n{err}");
    let plan = stdout.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let mut args = os(&["verify", "--plan", plan, "-j", "1"]);
    for (flag, path) in [
        ("--store", store),
        ("--root", src),
        ("--post", post),
        ("--declared", declared),
        ("--report", report.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, stdout, err) = run_slip_env(&args, None);
    assert_eq!(code, 1, "{stdout}\n{err}");
    let result = json::parse(&fs::read(report).unwrap()).unwrap();
    assert_eq!(get_u64(result.get("observers").unwrap(), "mismatch"), Some(1));
    result.get("findings").unwrap().get("groups").unwrap().as_array().unwrap().to_vec()
}


fn reported(rows: &[Value], kind: &str, needle: &str) -> bool {
    rows.iter().any(|row| {
        get_str(row, "kind") == Some(kind) && get_str(row, "name").unwrap_or("").contains(needle)
    })
}

// Two identical using-declarations in two blocks of the destination; the
// arrival between them changes only the later one.
#[test]
fn zz_wp532_two_destination_blocks_only_the_later_using_gains_a_shadow() {
    let (_, findings) = judge("zz532-blocks", &format!("{LONG}{IMPORT}{ARRIVAL}{IMPORT}"));
    eprintln!("FINDINGS {findings:?}");
    let extra = findings
        .iter()
        .find(|f| f.kind == FindingKind::Added && f.name.contains("<shadow acme::pick(int)>"))
        .unwrap_or_else(|| panic!("{findings:?}"));
    assert_eq!(extra.location.as_ref().unwrap().post.line, 4);
    assert!(
        !findings.iter().any(|f| f.location.as_ref().is_some_and(|l| l.post.line == 2)),
        "{findings:?}"
    );
}

const NEIGHBOURS: &str = "namespace lib { int pick(); } namespace lib2 { int pick(); }\n\
                    namespace acme { namespace dep = ::lib; typedef int I; using U = I;\n\
                    struct A { friend int pick(A){return 0;} };\n\
                    template<class T> int f(T){return 0;} template<> int f(int){return 1;} }\n\
                    acme::U read(){return acme::dep::pick()+pick(acme::A{})+acme::f(4);}\n";

// Real changes to neighbouring residents the sweep lists stay reported.
#[test]
fn zz_wp532_neighbour_changes_are_reported() {
    let before = format!("{NEIGHBOURS}{MOVE}");
    for (tag, from, to, needle) in [
        ("alias", "namespace dep = ::lib;", "namespace dep = ::lib2;", "dep"),
        ("typedef", "typedef int I;", "typedef long I;", "I"),
        ("usingalias", "using U = I;", "using U = long;", "U"),
        ("friend", "friend int pick(A){return 0;}", "friend int pick(A){return 3;}", "pick"),
        ("spec", "template<> int f(int){return 1;}", "template<> int f(int){return 2;}", "f"),
    ] {
        let after = before.replace(from, to);
        assert_ne!(after, before);
        let rows = changed_resident(&format!("zz532-n-{tag}"), &before, &after);
        eprintln!("ROWS {tag}: {rows:?}");
        assert!(rows.iter().any(|r| get_str(r, "name").unwrap_or("").contains(needle)), "{tag}: {rows:?}");
    }
}

// An overload set gaining a member at its source (not by the move).
#[test]
fn zz_wp532_overload_set_gaining_a_member_adds_its_shadow() {
    let set = "namespace source { int pick(int); long pick(long); }\n\
               namespace acme { using ::source::pick; }\n";
    let before = format!("{set}{MOVE}");
    let after = before.replace(" long pick(long);", " long pick(long); short pick(short);");
    let rows = changed_resident("zz532-gain", &before, &after);
    eprintln!("ROWS gain: {rows:?}");
    assert!(reported(&rows, "added", "<shadow source::pick(short)>"), "{rows:?}");
    assert!(!rows.iter().any(|r| get_str(r, "name").unwrap_or("").contains("pick(int)")));
}

// A using-declaration moved to another block of the destination with a
// reader between the blocks whose lookup changes.
#[test]
fn zz_wp532_using_moved_after_a_reader_is_reported() {
    let before = "namespace source { int pick(int); }\n\
                  namespace acme { using ::source::pick; int call(){return pick(1);} }\n\
                  namespace acme { int z(); }\n"
        .to_string()
        + MOVE;
    let after = "namespace source { int pick(int); }\n\
                 namespace acme { int pick(long); int call(){return pick(1);} }\n\
                 namespace acme { using ::source::pick; int z(); }\n"
        .to_string()
        + MOVE;
    let rows = changed_resident("zz532-relocated", &before, &after);
    eprintln!("ROWS relocated: {rows:?}");
    assert!(rows.iter().any(|r| get_str(r, "name").unwrap_or("").contains("call")), "{rows:?}");
}

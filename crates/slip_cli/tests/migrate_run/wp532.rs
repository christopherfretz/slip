//! Resident declarations keep their destination parent when a neighbour
//! moves. Verify still compares every introducer, target and caller.
use super::wp438_judge::run_with_options;
use super::*;
use slip_model::Shard;
use slip_model::verdict::{Finding, FindingKind, VerdictKind};

const PICK: &str = "namespace acme { inline int* pick(int*){return nullptr;} }\n";
const IMPORT: &str = "namespace acme { using ::acme::pick; }\n";
const MOVE: &str = "namespace legacy { int g(){return 0;} }\n";

fn accepted(tag: &str, files: &[(&str, &str)], readers: &[&str]) -> String {
    let (patch, report, summary) = wp343_run_summary(tag, files, readers);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(patch.contains("+namespace acme { int g()"), "{patch}");
    wp343_verified(tag, &report, &patch);
    assert_eq!(get_u64(report.get("findings").unwrap(), "total"), Some(0));
    patch
}

#[test]
fn wp532_ordinary_move_preserves_the_resident_shadow() {
    accepted("wp532-ordinary", &[("m.cpp", &format!("{PICK}{IMPORT}{MOVE}"))], &["m.cpp"]);
}

#[test]
fn wp532_two_readers_share_the_resident_import_in_a_header() {
    let reader = "#include \"defs.h\"\n";
    accepted(
        "wp532-shared",
        &[("defs.h", &format!("{PICK}{IMPORT}{MOVE}")), ("m.cpp", reader), ("b.cpp", reader)],
        &["m.cpp", "b.cpp"],
    );
}

#[test]
fn wp532_disjoint_reader_publishes_alongside_the_resident_import() {
    let patch = accepted(
        "wp532-disjoint",
        &[
            ("m.cpp", &format!("{PICK}{IMPORT}{MOVE}")),
            ("b.cpp", "namespace legacy { int extra(){return 4;} }\n"),
        ],
        &["m.cpp", "b.cpp"],
    );
    assert!(patch.contains("+namespace acme { int extra()"), "{patch}");
}

#[test]
fn wp532_resident_forwarder_keeps_every_overload() {
    let resident = format!("{OVERLOADS}int call(){{return acme::pick(1);}}\n");
    accepted("wp532-forward", &[("m.cpp", &format!("{resident}{MOVE}"))], &["m.cpp"]);
}

#[test]
fn wp532_content_units_remain_resident() {
    for (tag, resident) in [
        (
            "enum",
            "namespace lib { enum class E { A, B }; } namespace acme { using enum ::lib::E; }",
        ),
        ("directive", "namespace lib { int pick(); } namespace acme { using namespace ::lib; }"),
        ("assert", "namespace acme { static_assert(true); }"),
        ("asm", "namespace acme { asm(\"\"); }"),
    ] {
        accepted(&format!("wp532-{tag}"), &[("m.cpp", &format!("{resident}\n{MOVE}"))], &["m.cpp"]);
    }
}

/// A lost move: the union stays where it is.
#[test]
fn wp532_a_move_beside_an_anonymous_union_is_refused() {
    let resident =
        "namespace acme { static union { int i; long l; }; } int read(){return acme::i;}";
    let causes =
        wp343_refused("wp532-union", &[("m.cpp", &format!("{resident}\n{MOVE}"))], &["m.cpp"]);
    assert_eq!(causes, ["digest_unknown m.cpp:1"]);
}

#[test]
fn wp532_aliases_friends_and_explicit_specializations_remain_resident() {
    let resident = "namespace lib { int pick(); }\n\
                    namespace acme { namespace dep = ::lib; typedef int I; using U = I;\n\
                    struct A { friend int pick(A){return 0;} };\n\
                    template<class T> int f(T){return 0;} template<> int f(int){return 1;} }\n\
                    acme::U read(){return acme::dep::pick()+pick(acme::A{})+acme::f(4);}\n";
    accepted("wp532-neighbours", &[("m.cpp", &format!("{resident}{MOVE}"))], &["m.cpp"]);
}

#[test]
fn wp532_class_and_template_members_follow_their_resident_owner() {
    let resident = "namespace acme { struct B { B(int); int pick(); };\n\
                    struct D : B { using B::B; using B::pick; D* p; };\n\
                    template<class T> struct Box { Box(T); }; }\n\
                    acme::D d(3), copy(d); acme::Box box(1); int read(){return copy.pick();}\n";
    accepted("wp532-class", &[("m.cpp", &format!("{resident}{MOVE}"))], &["m.cpp"]);
}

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

#[test]
fn wp532_ladder_keeps_the_introducer_and_its_shadow_local_to_the_reader() {
    let (summary, findings) = judge("wp532-ladder", &format!("{PICK}{IMPORT}{MOVE}"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(findings.is_empty(), "{findings:?}");
}

const LONG: &str = "namespace acme { inline int pick(long){return 1;} }\n";
const ARRIVAL: &str = "namespace legacy { inline int pick(int){return 2;} }\n";

#[test]
fn wp532_arrival_adds_one_shadow_only_to_the_later_using() {
    let first = "namespace early { using ::acme::pick; }\n";
    let (_, findings) = judge("wp532-arrival", &format!("{LONG}{first}{ARRIVAL}{IMPORT}"));
    let extra = findings
        .iter()
        .find(|f| f.kind == FindingKind::Added && f.name.contains("<shadow acme::pick(int)>"))
        .unwrap_or_else(|| panic!("{findings:?}"));
    assert_eq!(extra.location.as_ref().unwrap().post.line, 4);
    assert!(!findings.iter().any(|f| f.name.contains("early::")), "{findings:?}");
}

#[test]
fn wp532_reader_resolving_to_the_new_overload_is_reported() {
    let reader = "namespace reader { using ::acme::pick; int call(){ return pick(1); } }\n";
    let (_, findings) = judge("wp532-call", &format!("{LONG}{IMPORT}{ARRIVAL}{reader}"));
    assert!(
        findings.iter().any(|f| f.kind == FindingKind::Changed && f.name == "reader::call()"),
        "{findings:?}"
    );
}

// Compare deliberately altered source with the original migration's
// actual resident lists. A fresh parse supplies an ordinary verify map.
fn changed_resident(tag: &str, before: &str, after: &str) -> Vec<Value> {
    changed_resident_of(tag, before, after, &ONE_PASS)
}

fn changed_resident_of(tag: &str, before: &str, after: &str, options: &[&str]) -> Vec<Value> {
    let root = test_root(tag);
    let declared = root.join("declared");
    // Include namespace-scope consteval blocks, which require C++26.
    let options = [options, &["--declared", declared.to_str().unwrap()]].concat();
    let summary = wp438_judge::run_with_standard(&root, "", before, "", &[], &options, "c++2c");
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

#[test]
fn wp532_adding_or_removing_an_import_changes_both_units() {
    let bare = format!("{PICK}{MOVE}");
    let imported = format!("{PICK}{IMPORT}{MOVE}");
    for (kind, side, before, after) in
        [("added", "post", &bare, &imported), ("removed", "pre", &imported, &bare)]
    {
        let findings = changed_resident(&format!("wp532-{kind}"), before, after);
        for node in ["using_declaration", "using_shadow"] {
            assert!(
                findings.iter().any(|row| {
                    let loc = row.get("where").unwrap().get(side).unwrap();
                    get_str(row, "kind") == Some(kind)
                        && get_str(loc, "node") == Some(node)
                        && get_u64(loc, "line") == Some(2)
                }),
                "{findings:?}"
            );
        }
    }
}

#[test]
fn wp532_retargeting_the_using_changes_its_shadow() {
    let prefix = "namespace one { int pick(int); } namespace two { int pick(int); }\n";
    let before = format!("{prefix}namespace acme {{ using ::one::pick; }}\n{MOVE}");
    let after = before.replace("::one::pick", "::two::pick");
    let findings = changed_resident("wp532-retarget", &before, &after);
    for (kind, target) in [("removed", "<shadow one::pick"), ("added", "<shadow two::pick")] {
        assert!(
            findings.iter().any(|row| get_str(row, "kind") == Some(kind)
                && get_str(row, "name").unwrap().contains(target)),
            "{findings:?}"
        );
    }
}

#[test]
fn wp532_real_changes_to_content_residents_are_reported_on_both_sides() {
    let prefix =
        "namespace one { enum class E { A, B }; } namespace two { enum class F { C, D }; }\n";
    let before = format!(
        "{prefix}namespace acme {{ using enum ::one::E; using namespace ::one;\n\
                          static_assert(true); asm(\"\"); consteval {{ int a=1; }} }}\n{MOVE}"
    );
    let after = format!(
        "{prefix}namespace acme {{ using enum ::two::F; using namespace ::two;\n\
                         static_assert(1); asm(\"nop\"); consteval {{ int a=2; }} }}\n{MOVE}"
    );
    let findings = changed_resident("wp532-change-content", &before, &after);
    for (kind, side) in [("removed", "pre"), ("added", "post")] {
        for node in [
            "using_enum",
            "using_directive",
            "static_assert",
            "file_scope_asm",
            "consteval_block",
            "using_shadow",
        ] {
            let count = findings
                .iter()
                .filter(|row| {
                    get_str(row, "kind") == Some(kind)
                        && get_str(row.get("where").unwrap().get(side).unwrap(), "node")
                            == Some(node)
                })
                .count();
            assert_eq!(
                count,
                if node == "using_shadow" { 2 } else { 1 },
                "{node} {kind}: {findings:?}"
            );
        }
    }
}

fn reported(rows: &[Value], kind: &str, name: &str) -> bool {
    rows.iter().any(|row| get_str(row, "kind") == Some(kind) && get_str(row, "name") == Some(name))
}

#[test]
fn wp532_anonymous_union_field_rename_changes_the_indirect_field() {
    let before = format!(
        "namespace acme {{ static union {{ int i; long l; }}; }}\n\
                          int read(){{return acme::i;}}\n{MOVE}"
    );
    // The one pass publishes nothing here
    // (`wp532_a_move_beside_an_anonymous_union_is_refused`).
    let old = [ORDINARY, "--judge-rounds", "3"];
    let after = before.replace("long l", "long k");
    let rows = changed_resident_of("wp532-field", &before, &after, &old);
    assert!(reported(&rows, "removed", "acme::l"));
    assert!(reported(&rows, "added", "acme::k"));
    assert!(!rows.iter().any(|row| get_str(row, "name") == Some("acme::i")));
}

#[test]
fn wp532_removing_class_usings_loses_method_and_constructor_shadows() {
    let imports = "using B::B; using B::pick;";
    let before = format!(
        "namespace acme {{ struct B {{ B(int); int pick(); }};\n\
                          struct D : B {{ {imports} }}; }}\n{MOVE}"
    );
    let rows = changed_resident("wp532-ctor", &before, &before.replace(imports, ""));
    for target in ["B(int)", "pick()"] {
        assert!(reported(&rows, "removed", &format!("acme::D::<shadow acme::B::{target}>")));
    }
}

const OVERLOADS: &str = "namespace source { int pick(int); long pick(long); }\n\
                         namespace acme { using ::source::pick; }\n";

#[test]
fn wp532_losing_one_overload_removes_only_its_shadow() {
    let before = format!("{OVERLOADS}{MOVE}");
    let after = before.replace(" long pick(long);", "");
    let rows = changed_resident("wp532-loss", &before, &after);
    assert!(reported(&rows, "removed", "acme::<shadow source::pick(long)>"));
    assert!(!rows.iter().any(|r| get_str(r, "name").unwrap().contains("pick(int)")));
}

#[test]
fn wp532_import_moved_to_another_namespace_keeps_neither_old_shadow() {
    let before = format!("{OVERLOADS}{MOVE}");
    let after = before.replace("namespace acme", "namespace elsewhere");
    let rows = changed_resident("wp532-transfer", &before, &after);
    for tail in
        ["<using ::source::pick>", "<shadow source::pick(int)>", "<shadow source::pick(long)>"]
    {
        assert!(reported(&rows, "removed", &format!("acme::{tail}")));
        assert!(reported(&rows, "added", &format!("elsewhere::{tail}")));
    }
}

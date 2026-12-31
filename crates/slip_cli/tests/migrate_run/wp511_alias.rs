//! A qualified reference in unrewritable text needs one judged import,
//! even when independent readers and distinct physical sites request it.
use super::built::same_value;
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use slip_model::Shard;
use slip_model::verdict::VerdictKind;
use std::collections::BTreeSet;

/// No edit can write the new name in this body: the macro's parameter would capture
/// it. So the call keeps the old spelling, and the run has to give that a meaning.
const CALL: &str = "#define KEEP(acme) legacy::Name(42)\nint value = KEEP(0);";
const FN: &str = "namespace legacy { inline int Name(int){return 1;} }\n";
const RESIDENT: &str = "namespace acme { int Name(double); }\n";

pub(super) fn run(
    root: &Path,
    definitions: &str,
    generated: &str,
    policy: &str,
    files: &[(&str, &str)],
    off: bool,
) -> Value {
    let result = run_until(root, definitions, generated, policy, files, off, "refusal_free");
    let last = rows(report(&result), "blame").last().unwrap();
    assert_eq!(result.get("overlay"), last.get("overlay"));
    result
}

fn run_until(
    root: &Path,
    definitions: &str,
    generated: &str,
    policy: &str,
    files: &[(&str, &str)],
    off: bool,
    stop: &str,
) -> Value {
    let header = format!("{definitions}namespace legacy {{ inline int other(){{return 4;}} }}\n");
    let mut inputs = vec![("def.h", header.as_str()), ("gen.inc", generated)];
    inputs.extend_from_slice(files);
    let declared = root.join("declared");
    let mut options = vec!["--site-ladders", "--declared", declared.to_str().unwrap()];
    if off {
        options.push("--no-old-spelling-aliases");
    }
    let result = run_with_options(
        root,
        "10",
        "#include \"def.h\"\n#include \"gen.inc\"\n",
        policy,
        &inputs,
        &options,
    );
    assert_eq!(get_str(&result, "stop_reason"), Some(stop), "{result:?}");
    assert_eq!(result.get("old_spelling_aliases"), Some(&Value::Bool(!off)));
    let gate = rows(&result, "rounds")[0].get("publication").unwrap();
    let last = rows(report(&result), "blame").last().unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(gate.get("verify_round"), last.get("verify_round"));
    for key in ["rejected", "missing", "no_pre_image"] {
        assert!(rows(gate, key).is_empty());
    }
    assert!(rows(last, "no_verdict").is_empty());
    assert!(rows(last, "refutations").is_empty());
    result
}

pub(super) fn declared_keys(root: &Path) -> BTreeSet<String> {
    Declared::from_bytes(&fs::read(root.join("declared")).unwrap())
        .unwrap()
        .created()
        .iter()
        .map(ToString::to_string)
        .collect()
}

// Read both comparison shards bound to the published image.
pub(super) fn verified_readers(root: &Path, result: &Value) {
    let id = |row: &Value, key: &str| Digest::from_hex(get_str(row, key).unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = id(result, "plan");
    let gate = rows(result, "rounds").last().unwrap().get("publication").unwrap();
    let round = get_u64(gate, "verify_round").unwrap();
    assert_eq!(rows(result, "units").len(), 2);
    for reader in rows(result, "units") {
        let observer = id(reader, "observer");
        let raw = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
        let shard = Shard::from_bytes(&raw).unwrap();
        assert_eq!(shard.binding.unwrap().overlay, Some(id(result, "overlay")));
        assert_eq!(shard.verdict.unwrap().kind, VerdictKind::Verified);
    }
}

#[test]
fn wp511_two_readers_share_one_named_import_and_both_declared_keys() {
    for (tag, declaration, use_site) in [
        ("class", "struct Name {};", "@ value;"),
        ("function", "inline int Name(){return 42;}", "int value = @();"),
        ("function-template", "template<class T> T Name(T t){return t;}", "int value = @(42);"),
        ("class-template", "template<class T> struct Name {};", "@<int> value;"),
        ("variable", "inline int Name = 42;", "int value = @;"),
        ("enumerator", "enum Color { Name };", "int value = @;"),
        ("nested", "namespace inner { struct Name {}; }", "@ value;"),
    ] {
        let root = test_root(&format!("wp511-{tag}"));
        let header = format!("namespace legacy {{ {declaration} }}\n");
        let inner = if tag == "nested" { "::inner" } else { "" };
        let qualified = format!("legacy{inner}::Name");
        // Replacing the root in this body would capture the macro parameter.
        let body = format!(
            "#include \"def.h\"\n#define USE(acme) {qualified}\n{}\n",
            use_site.replace('@', "USE(arg)").replace("value", "item")
        );
        let generated =
            format!("#define KEEP(acme) {qualified}\n{}", use_site.replace('@', "KEEP(0)"));
        let result = run(&root, &header, &generated, "", &[("b.cpp", &body)], false);
        let ladder = report(&result);
        assert_eq!(get_u64(&result, "alias_count"), Some(1), "{tag}: {ladder:?}");
        assert!(rows(ladder, "pins").is_empty());
        let [alias] = rows(ladder, "aliases") else { panic!("{tag}: {ladder:?}") };
        let text = format!(" namespace legacy{inner} {{ using ::acme{inner}::Name; }} ");
        assert_eq!(get_str(alias, "text"), Some(text.as_str()));
        let slot = alias.get("insertion").unwrap();
        assert!(get_str(slot, "path").unwrap().ends_with("/def.h"));
        assert_eq!(get_u64(slot, "lo"), Some(header.trim_end().len() as u64));
        assert_eq!(get_str(slot, "slot"), Some("After/2"));
        let keys: BTreeSet<_> =
            rows(alias, "created").iter().map(|v| v.as_str().unwrap().to_owned()).collect();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys, declared_keys(&root));
        verified_readers(&root, &result);
        assert_eq!(rows(alias, "sites").len(), 2);
        for suffix in ["/b.cpp", "/gen.inc"] {
            let matches = |v: &&Value| get_str(v, "path").unwrap().ends_with(suffix);
            let origin = rows(alias, "sites").iter().find(matches).unwrap();
            let repair = rows(ladder, "repairs").iter().find(matches).unwrap();
            assert_eq!(get_str(repair, "kind"), Some("old_spelling_alias"));
            assert_eq!(origin.get("lo"), repair.get("lo"));
            for field in ["entity", "insertion", "created"] {
                assert_eq!(repair.get(field), alias.get(field));
            }
        }
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert_eq!(patch.matches("using ").count(), 1, "{patch}");
        assert!(patch.contains(&format!("+namespace acme {{ {declaration} }} {text}")), "{patch}");
        wp343_compile_image(
            tag,
            &root.join("src"),
            &root.join("vfs.json"),
            &["m.cpp", "b.cpp"],
            &patch,
        );
    }
}

fn stayed(root: &Path, result: &Value) {
    assert_eq!(get_u64(result, "alias_count"), Some(0));
    assert!(rows(report(result), "aliases").is_empty());
    assert!(declared_keys(root).is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { inline int other"), "{patch}");
    assert!(!patch.lines().any(|s| s.starts_with('+') && s.contains("Name")), "{patch}");
}

#[test]
fn wp511_off_falls_through_to_the_existing_pin() {
    let root = test_root("wp511-off");
    let result = run(&root, FN, CALL, "", &[], true);
    stayed(&root, &result);
    let ladder = report(&result);
    assert_eq!(rows(ladder, "pins").len(), 1);
    assert_eq!(get_str(&rows(ladder, "repairs")[0], "kind"), Some("hard_pin"));
}

#[test]
fn wp511_full_judge_rejects_overload_adl_hiding_ambiguity_and_conflicts() {
    for (tag, pre, post, policy, reader, expected) in [
        (
            "overload",
            "namespace acme { int Name(bool); }\n",
            "namespace legacy { int Name(double); }\n",
            "stay legacy::Name(double)\n",
            "",
            "Changed",
        ),
        (
            "adl",
            "namespace legacy { struct Arg {}; }\nnamespace acme { int Name(legacy::Arg); }\n",
            "",
            "stay legacy::Arg\n",
            "int Name(...); int test(legacy::Arg a){return Name(a);}",
            "binding",
        ),
        (
            "hidden",
            RESIDENT,
            "",
            "",
            "namespace outer { int Name(double); namespace inner { using namespace legacy; int value=Name(2.5); } }",
            "Removed",
        ),
        (
            "ambiguous",
            RESIDENT,
            "",
            "",
            "int Name(double); using namespace legacy; int result=Name(0.4);",
            "ambiguous",
        ),
        (
            "later",
            RESIDENT,
            "namespace legacy { inline int Name(double){return 2;} }\n",
            "stay legacy::Name(double)\n",
            "",
            "conflicts",
        ),
        (
            "dependency",
            RESIDENT,
            "",
            "",
            "#include \"dep/d.h\"\nint result=legacy::Name(0.4);",
            "conflicts",
        ),
    ] {
        let root = test_root(&format!("wp511-{tag}"));
        let source = format!("#include \"def.h\"\n{reader}\n");
        let mut extra = Vec::new();
        if !reader.is_empty() {
            extra.push(("third.cpp", source.as_str()));
        }
        if tag == "dependency" {
            extra.push(("dep/d.h", "namespace legacy { int Name(double); }\n"));
        }
        // In two programs the call itself changes. The judge has to find it, so it is
        // not in a macro body there: the new root is a macro where the call stands.
        let use_site = match tag {
            "overload" => "#define acme\nint value=legacy::Name(true);\n#undef acme\n",
            "later" => "#define acme\nint value=legacy::Name(42);\n#undef acme\n",
            _ => CALL,
        };
        let result = run(&root, &format!("{pre}{FN}{post}"), use_site, policy, &extra, false);
        stayed(&root, &result);
        let ladder = report(&result);
        assert_eq!(rows(ladder, "pins").len(), 1, "{tag}");
        let first = &rows(ladder, "repairs")[0];
        assert_eq!(get_str(first, "kind"), Some("old_spelling_alias"), "{tag}");
        // The alias answers one rejection, and the next round judges it.
        let blame = rows(ladder, "blame");
        let answered = first.get("verify_round");
        let at = blame.iter().position(|pass| pass.get("verify_round") == answered).unwrap();
        let rejected = &blame[at + 1];
        assert!(
            rows(rejected, "refutations").iter().any(|row| {
                let evidence = row.get("evidence").unwrap();
                get_str(evidence, "kind") == Some(expected)
                    || get_str(evidence, "message").is_some_and(|s| s.contains(expected))
                    || (get_str(row, "reason") == Some(expected)
                        && get_str(row.get("target").unwrap(), "path")
                            .unwrap()
                            .ends_with("/third.cpp"))
            }),
            "{tag}: {rejected:?}"
        );
    }
}

#[test]
fn wp511_existing_stays_prevent_specialization_friend_and_redeclaration_through_an_alias() {
    for (tag, dependency) in [
        ("friend", "struct S { friend int legacy::Name(int); };"),
        ("redeclaration", "int legacy::Name(int);"),
        ("specialization", ""),
    ] {
        let root = test_root(&format!("wp511-{tag}"));
        let (result, reason) = if dependency.is_empty() {
            let files = [
                ("dep/d.h", "namespace legacy { template<> struct Name<char> {}; }\n"),
                ("third.cpp", "#include \"def.h\"\n#include \"dep/d.h\"\n"),
            ];
            (
                run(
                    &root,
                    "namespace legacy { template<class T> struct Name {}; }\n",
                    "legacy::Name<int> value;",
                    "",
                    &files,
                    false,
                ),
                "S7\tdependent_to_primary\tlegacy::Name\t",
            )
        } else {
            let files = [
                ("dep/d.h", dependency),
                ("third.cpp", "#include \"def.h\"\n#include \"dep/d.h\"\n"),
            ];
            (run(&root, FN, CALL, "", &files, false), "S1\tdependency\tlegacy::Name(int)\t")
        };
        stayed(&root, &result);
        assert!(rows(report(&result), "repairs").is_empty());
        let stays = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
        assert!(stays.contains(reason), "{stays}");
    }
}

#[test]
fn wp511_relative_qualification_inside_the_old_root_cannot_request_an_import() {
    let root = test_root("wp511-relative");
    // `acme` is a macro here, so the block cannot be reopened under the new root.
    let relative = "#define acme\nnamespace legacy { inner::Name value; }\n#undef acme\n";
    let result = run(
        &root,
        "namespace legacy { namespace inner { struct Name {}; } }\n",
        relative,
        "",
        &[],
        false,
    );
    let ladder = report(&result);
    // The second pin is of `value`, which the same block declares.
    let [repair, value] = rows(ladder, "repairs") else { panic!("{ladder:?}") };
    assert_eq!(get_str(repair, "kind"), Some("hard_pin"));
    assert_eq!(get_str(value, "kind"), Some("hard_pin"));
    assert!(value.get("target").is_some(), "{value:?}");
    assert!(get_str(repair, "path").unwrap().ends_with("/gen.inc"));
    assert_eq!(get_u64(repair, "lo"), relative.find("inner").map(|at| at as u64));
    stayed(&root, &result);
}

/// WP-553 beside an import. a.cpp reads the import and defers a skipped
/// include whose macro stays as it was. c.cpp defers the same include on
/// a macro whose definition names a moving function. The rewrite of that
/// definition changes the deferred condition and has to be undone.
///
/// The image the judge ends with is right: it compiles and means the same.
/// It is not published. The carried group leaves an indeterminate finding
/// (`unsupported ownership/skipped-group-reads-owned-macro`, in a read-only
/// header), verify does not accept a reader with one, and with ladders every
/// reader has to be accepted (WP-571).
#[test]
fn wp511_alias_trials_are_judged_with_the_deferred_groups_of_their_readers() {
    for changed in [false, true] {
        let root = test_root(&format!("wp511-pending-{changed}"));
        let definitions = format!("{FN}namespace legacy {{ inline int target(){{return 1;}} }}\n");
        let mut files = vec![
            (
                "a.cpp",
                "#include \"def.h\"\n#define OWN_FLAG 1\n#include \"dep/observe.h\"\nint observe();\n",
            ),
            ("dep/observe.h", "#ifndef OWN_FLAG\n#include \"missing.h\"\n#endif\n"),
        ];
        if changed {
            files.push(("hook.h", "#define OWN_FLAG legacy::target()\n"));
            files.push((
                "c.cpp",
                "#include \"def.h\"\n#include \"hook.h\"\n#include \"dep/observe.h\"\nint use(){return OWN_FLAG;}\n",
            ));
        }
        let result = run_until(&root, &definitions, CALL, "", &files, false, "reader_not_accepted");
        let ladder = report(&result);
        let readers: &[&str] = if changed { &["/a.cpp", "/c.cpp"] } else { &["/a.cpp"] };
        let carried = rows(&result, "carried_pending");
        assert_eq!(carried.len(), readers.len(), "{carried:?}");
        for reader in readers {
            let id = unit(&result, reader).get("observer");
            assert!(carried.iter().any(|row| row.get("observer") == id), "{reader}: {carried:?}");
        }
        assert_eq!(get_u64(&result, "alias_count"), Some(0), "{ladder:?}");
        assert!(rows(ladder, "pins").is_empty());
        let passes = rows(ladder, "blame");
        assert!(rows(passes.last().unwrap(), "refutations").is_empty());
        let issues = rows(&result, "refutations");
        assert_eq!(issues.len(), usize::from(changed), "{issues:?}");
        if let [issue] = issues {
            assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
            assert_eq!(issue.get("observer"), unit(&result, "/c.cpp").get("observer"));
            let site = issue.get("site").unwrap();
            assert!(get_str(site, "path").unwrap().ends_with("/hook.h"));
            // The definition keeps its text. An import carries the call.
            let repair = rows(ladder, "repairs")
                .iter()
                .find(|r| get_str(r, "path").unwrap().ends_with("/hook.h"))
                .unwrap();
            assert_eq!(get_str(repair, "kind"), Some("old_spelling_alias"));
            assert_eq!(repair.get("lo"), site.get("lo"));
        }
        assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "");
    }
}

/// The second pass reconsiders the wrap around S. Its input also
/// contains an import that did not exist in the original source tree.
#[test]
fn wp511_banked_alias_survives_a_second_pass() {
    let root = test_root("wp511-banked-alias");
    let declared = root.join("declared");
    let source = "namespace acme { using S=int; }\n\
                  namespace legacy { struct S; int other(){return 0;} }\n\
                  int main(){return legacy::other();}\n";
    let result = run_with_options(
        &root,
        "3",
        source,
        "",
        &[
            ("b.cpp", "namespace legacy { struct Name {}; }\n#include \"gen.inc\"\n"),
            ("gen.inc", "#define KEEP(acme) legacy::Name\nKEEP(0) x;\n"),
        ],
        &["--site-ladders", "--passes", "2", "--declared", declared.to_str().unwrap()],
    );
    let [first, _] = rows(&result, "passes") else { panic!("{result:?}") };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&result, "alias_count"), Some(1));
    let initial = rows(&result, "rounds")[0].get("site_ladders").unwrap();
    let [alias] = rows(initial, "aliases") else { panic!("{initial:?}") };
    let keys: BTreeSet<_> =
        rows(alias, "created").iter().map(|v| v.as_str().unwrap().to_owned()).collect();
    assert_eq!(keys.len(), 2);
    let units = rows(&result, "created_units");
    assert_eq!(units.len(), 2);
    for unit in units {
        assert_eq!(get_u64(unit, "pass"), Some(1));
        assert_eq!(get_str(unit, "repair"), Some("old_spelling_alias"));
        assert!(keys.contains(get_str(unit, "key").unwrap()));
    }
    assert_eq!(declared_keys(&root), keys);
    verified_readers(&root, &result);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches("namespace legacy { using ::acme::Name; }").count(), 1, "{patch}");
    wp343_compile_image(
        "wp511-banked-alias",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}

/// Pass 2 moves `f`, and one call keeps its old spelling. With `keyed`
/// a type in the key of `f` has moved in pass 1, and the last gate refuses the
/// created names of pass 2 (a limit of WP-610). Else `wrap.cpp` has a call that
/// pass 2 writes for a function of pass 1.
/// `other` is the namespace in which the second reader includes the header with the
/// directive. Where it is not `sub`, the readers give the directive two keys, and this
/// search has no text for it (WP-1076).
fn run_second_pass_alias(
    tag: &str,
    keyed: bool,
    other: &str,
) -> (case_scratch::Scratch, PathBuf, Value) {
    let root = test_root(tag);
    let declared = root.join("declared");
    let wrap = "namespace acme { using S=int; }\n\
                namespace legacy { struct S; int other(){return 0;} }\n\
                int main(){return legacy::other();}\n";
    let reader = |around: &str, shadow: &str, with_gen: bool| {
        let inc = if with_gen { "#include \"gen.inc\"\n" } else { "" };
        format!(
            "#include \"defs.h\"\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\n\
             namespace {around} {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n{inc}"
        )
    };
    let defs = if keyed {
        "namespace legacy { struct Key { int v; }; \
         template<class T> int f(T*, Key* k = nullptr){return k ? k->v : 2;} }\n"
    } else {
        "namespace legacy { template<class T> int f(T*){return 2;} }\n"
    };
    let last = if keyed { "int main(){return 0;}\n" } else { wrap };
    let result = run_with_options(
        &root,
        "5",
        &reader("sub", "", true),
        "",
        &[
            ("b.cpp", &reader(other, "int h();", false)),
            ("defs.h", defs),
            (
                "shared.h",
                "#define FUN f\nstatic int use(){using namespace legacy; return FUN(legacy::h());}\n",
            ),
            ("gen.inc", "#define KEEP(acme) legacy::f((int*)0)\nint gen_use(){return KEEP(0);}\n"),
            ("wrap.cpp", last),
        ],
        &["--site-ladders", "--passes", "2", "--declared", declared.to_str().unwrap()],
    );
    same_value(
        &root,
        get_str(&result, "overlay").unwrap(),
        &["m.cpp", "b.cpp", "wrap.cpp"],
        "gen_use()",
        2,
    );
    (root, declared, result)
}

/// The program of this test was replayed too before WP-610: pass 2 asked for
/// `acme::other`, which pass 1 moved, by a key of its own.
#[test]
fn wp511_an_alias_of_the_second_pass_is_published() {
    let (root, declared, result) = run_second_pass_alias("wp511-second-alias", false, "sub");
    let states: Vec<_> = rows(&result, "passes").iter().map(|p| get_str(p, "state")).collect();
    assert_eq!(states, [Some("banked"); 2]);
    assert!(rows(&result, "replays").is_empty());
    assert_eq!(get_u64(&result, "alias_count"), Some(1));
    let decl = Declared::from_bytes(&fs::read(&declared).unwrap()).unwrap();
    assert_eq!(decl.created().len(), 2);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches("namespace legacy { using ::acme::f; }").count(), 1, "{patch}");
}

/// WP-511 (F5): `--site-ladders --passes 2` where pass 2 banks an
/// `old_spelling_alias` that replay (`step_back`) subsequently discards.
/// At publication, `rounds.last().site_ladders.aliases` must retain only
/// published insertions (empty here), the discarded alias must be listed apart
/// under `site_ladders.dropped_aliases` with its pass and replay, `passes[1]`
/// must report `state: "stepped_back"`, and `alias_count` must equal the
/// published `DECL` import pair count (0). Kills the call-site mutants on
/// `retain_published_aliases` and the publication reconciliation mutant
/// (`reconcile_published_aliases`).
#[test]
fn wp511_replay_discarded_alias_is_excluded_from_alias_count() {
    let (root, declared, result) = run_second_pass_alias("wp511-replay-drop-alias", true, "per");
    let rounds = rounds_of(&result);
    assert_eq!(rounds.len(), 2, "expected two passes: {result:?}");
    assert!(
        rows(rounds[0].get("site_ladders").unwrap(), "aliases").is_empty(),
        "pass 1 (the surviving frame) must have no alias in its report: {rounds:?}"
    );
    let publishing = rounds[1].get("site_ladders").unwrap();
    assert!(rounds[1].get("publication").is_some(), "round 2 carries publication: {rounds:?}");
    assert!(
        rows(publishing, "aliases").is_empty(),
        "publishing round must not list replay-discarded alias in site_ladders.aliases: {publishing:?}"
    );
    let [dropped_alias] = rows(publishing, "dropped_aliases") else {
        panic!("discarded alias must be listed apart in dropped_aliases: {publishing:?}");
    };
    assert_eq!(
        get_str(dropped_alias, "text").map(str::trim),
        Some("namespace legacy { using ::acme::f; }")
    );
    assert_eq!(get_u64(dropped_alias, "pass"), Some(2));
    assert_eq!(get_u64(dropped_alias, "replay"), Some(1));
    assert_eq!(get_str(dropped_alias, "action"), Some("step_back"));
    let ins = dropped_alias.get("insertion").unwrap();
    assert_eq!(get_str(ins, "slot"), Some("After/2"));
    assert!(get_str(ins, "path").unwrap().ends_with("/defs.h"));
    assert_eq!(rows(dropped_alias, "created").len(), 2);

    let [pass1, pass2] = rows(&result, "passes") else {
        panic!("expected two pass records: {result:?}");
    };
    assert_eq!(get_str(pass1, "state"), Some("banked"));
    assert_eq!(get_str(pass2, "state"), Some("stepped_back"));

    let [step] = rows(&result, "replays") else {
        panic!("expected a single replay discarding pass 2 edits: {result:?}");
    };
    assert_eq!(get_str(step, "action"), Some("step_back"));
    assert!(
        rows(step, "dropped").iter().any(|row| {
            let at = row.get("site").unwrap();
            get_u64(row, "pass") == Some(2)
                && get_str(at, "slot") == Some("After/2")
                && get_str(at, "path").unwrap().ends_with("/defs.h")
        }),
        "replay must drop pass 2's defs.h alias insertion: {step:?}"
    );
    let decl_bytes = fs::read(&declared).unwrap();
    let decl = Declared::from_bytes(&decl_bytes).unwrap();
    let published_import_pairs = (decl.created().len() / 2) as u64;
    assert_eq!(
        published_import_pairs,
        0,
        "dropped alias keys must be absent from published DECL: {:?}",
        decl.created()
    );
    assert_eq!(
        get_u64(&result, "alias_count"),
        Some(published_import_pairs),
        "alias_count must match published DECL import pairs (0 for dropped alias): {result:?}"
    );
    assert!(
        result.get("created_units").is_none_or(|v| v.as_array().unwrap().is_empty()),
        "dropped alias must not appear in published created_units: {result:?}"
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        !patch.contains("using ::acme::f;"),
        "dropped alias must not appear in final.patch:\n{patch}"
    );
}

#[test]
fn wp511_publishing_round_omits_replay_discarded_alias() {
    let (_root, _declared, result) =
        run_second_pass_alias("wp511-pub-omits-dropped-alias", true, "per");
    let rounds = rows(&result, "rounds");
    let last = rounds.last().unwrap();
    assert!(last.get("publication").is_some());
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
    let ladders = last.get("site_ladders").unwrap();
    let listed = rows(ladders, "aliases");
    assert!(
        listed.is_empty(),
        "the publishing round lists an alias the replay dropped: {listed:?}"
    );
    let [dropped] = rows(ladders, "dropped_aliases") else {
        panic!("expected one dropped_aliases entry: {ladders:?}");
    };
    assert_eq!(get_u64(dropped, "pass"), Some(2));
    assert_eq!(get_u64(dropped, "replay"), Some(1));
    assert_eq!(get_str(dropped, "action"), Some("step_back"));
    let [_, pass2] = rows(&result, "passes") else { panic!("{result:?}") };
    assert_eq!(get_str(pass2, "state"), Some("stepped_back"));
}

/// Where the readers agree on the directive, the second pass steps its name, and ends
/// without an advance. Nothing is replayed, and what the first pass moved is published.
#[test]
fn wp1076_a_directive_with_one_key_leaves_the_second_pass_nothing_to_step_back() {
    let (root, _declared, result) = run_second_pass_alias("wp1076-second-pass", true, "sub");
    let states: Vec<_> = rows(&result, "passes").iter().map(|p| get_str(p, "state")).collect();
    assert_eq!(states, [Some("banked"), Some("no_advance")]);
    assert!(rows(&result, "replays").is_empty());
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { struct Key { int v; }; }"), "{patch}");
    assert_eq!(patch.matches("+namespace acme { inline int* h()").count(), 2, "{patch}");
}

// The map's record of written declarations, friends and old spellings has no
// version of its own. It must stay inside the run that wrote it: neither a
// store made by another build nor the scratch files of a dead run can reach
// the fold of a later run.
#[test]
fn wp511_written_records_of_another_build_are_never_read() {
    let root = test_root("wp511-other-build");
    let definitions = format!(
        "{FN}namespace legacy {{ struct A {{ friend int f(A); }}; inline int f(A) {{ return 2; }} }}\n"
    );
    let outcome = |result: &Value| {
        let files =
            ["final.patch", "vfs.json", "declared"].map(|f| fs::read(root.join(f)).unwrap());
        (files, report(result).clone(), get_u64(result, "alias_count"))
    };
    let first = run(&root, &definitions, CALL, "", &[], false);
    let expected = outcome(&first);
    assert_eq!(expected.2, Some(1));
    let plan = Digest::from_hex(get_str(&first, "plan").unwrap()).unwrap();
    let [unit] = rows(&first, "units") else { panic!("{first:?}") };
    let observer = Digest::from_hex(get_str(unit, "observer").unwrap()).unwrap();

    // Both map shards now name another build as their maker.
    let store = root.join("store");
    let other = content_digest(b"another slip binary");
    let tool = |round| {
        let store = Store::open(&store, Access::Shared).unwrap();
        let raw = store.read_shard(&plan, Phase::Map, round, &observer).unwrap().unwrap();
        Shard::from_bytes(&raw).unwrap().made_by.unwrap().tool
    };
    let own = [tool(0), tool(1)];
    for round in [0, 1] {
        let store = Store::open(&store, Access::Exclusive).unwrap();
        let path = store.shard_path(&plan, Phase::Map, round, &observer);
        let mut shard = Shard::from_bytes(&fs::read(&path).unwrap()).unwrap();
        shard.made_by.as_mut().unwrap().tool = other;
        fs::write(path, shard.to_bytes()).unwrap();
    }
    assert_eq!([tool(0), tool(1)], [other; 2]);

    // A dead run left a record with old spellings where friends now stand.
    let mut record = slip_model::wire::Encoder::new();
    record.count(0).count(0).count(1).bytes(b"def.h").uv(1).uv(2);
    record.digest(&other).digest(&other).count(0).bool(false);
    // The number is above every process id, so it never names a live one.
    let left = store.join(format!("tmp/{}.d/migrate-sites-r1", u32::MAX));
    fs::create_dir_all(&left).unwrap();
    let name = format!("{observer}.written");
    fs::write(left.join(&name), record.as_bytes()).unwrap();
    let second = run(&root, &definitions, CALL, "", &[], false);
    assert_eq!(outcome(&second), expected);
    assert_eq!([tool(0), tool(1)], own, "both rounds are mapped again");
    assert!(!left.exists(), "the dead run's records are removed");

    // A later process can have the dead run's id, so its files are not stale.
    // The run stops before its map instead of writing beside them. `exec` keeps
    // the id of the shell that made the files.
    fs::write(root.join("record"), record.as_bytes()).unwrap();
    let src = root.join("src");
    let script = "d=$1/tmp/$$.d/migrate-sites-r1; mkdir -p $d; cp $2 $d/$3; shift 3; exec \"$@\"";
    let mut command = proc::tool("sh");
    command.args(["-c", script, "sh"]).args([&store, &root.join("record")]).arg(&name);
    command.arg(slip_bin()).args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    command.args(["--judge-rounds", "10", "--site-ladders"]);
    for (flag, path) in [
        ("--policy", root.join("policy")),
        ("--db", src.join("compile_commands.json")),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--store", store),
        ("--summary", root.join("refused.json")),
        ("--patch", root.join("refused.patch")),
    ] {
        command.arg(flag).arg(path);
    }
    let output = command.env("SLIP_HARNESS", "1").output().unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "{text}");
    assert!(text.contains("migrate-sites-r1: File exists"), "{text}");
    for file in ["refused.json", "refused.patch"] {
        assert!(!root.join(file).exists(), "{file}");
    }
}

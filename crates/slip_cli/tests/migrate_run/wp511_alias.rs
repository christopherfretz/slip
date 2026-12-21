//! A qualified reference in unrewritable text needs one judged import,
//! even when independent readers and distinct physical sites request it.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use slip_model::Shard;
use slip_model::verdict::VerdictKind;
use std::collections::BTreeSet;

const CALL: &str = "int value = legacy::Name(42);";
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
    let header = format!("{definitions}namespace legacy {{ inline int other(){{return 4;}} }}\n");
    let mut inputs = vec![("def.h", header.as_str()), ("gen.inc", generated)];
    inputs.extend_from_slice(files);
    let rebuilt = root.join("src/gen.inc");
    let declared = root.join("declared");
    let mut options = vec![
        "--site-ladders",
        "--rebuilt",
        rebuilt.to_str().unwrap(),
        "--declared",
        declared.to_str().unwrap(),
    ];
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
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"), "{result:?}");
    assert_eq!(result.get("old_spelling_aliases"), Some(&Value::Bool(!off)));
    let gate = rows(&result, "rounds")[0].get("publication").unwrap();
    let last = rows(report(&result), "blame").last().unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(gate.get("verify_round"), last.get("verify_round"));
    assert_eq!(result.get("overlay"), last.get("overlay"));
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
        let result =
            run(&root, &header, &use_site.replace('@', &qualified), "", &[("b.cpp", &body)], false);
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
        assert_eq!(get_u64(alias, "editable_requesters"), Some(1));
        assert_eq!(get_u64(&result, "alias_served_site_count"), Some(2));
        let served = rows(&result, "alias_served_sites");
        assert_eq!(served.len(), 2);
        for (suffix, reason) in [("/b.cpp", "verified_with_alias"), ("/gen.inc", "rebuilt")] {
            let matches = |v: &&Value| get_str(v, "path").unwrap().ends_with(suffix);
            let origin = rows(alias, "sites").iter().find(matches).unwrap();
            let site = served.iter().find(|s| s.get("site") == Some(origin)).unwrap();
            assert_eq!(get_u64(site, "alias"), Some(0));
            assert_eq!(get_str(site, "reason"), Some(reason));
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

fn stayed(root: &Path, result: &Value, anchored: bool) {
    assert_eq!(get_u64(result, "alias_count"), Some(0));
    assert!(rows(report(result), "aliases").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { inline int other"), "{patch}");
    if anchored {
        // WP-533 keeps the directive valid. The sole created key is its
        // empty namespace, never a using-declaration or a shadow of Name.
        let [anchor] = rows(result, "namespace_anchor_residue") else { panic!("{patch}") };
        assert_eq!(get_str(anchor, "text"), Some("namespace legacy {}"));
        let [key] = rows(anchor, "created") else { panic!("{anchor:?}") };
        assert_eq!(declared_keys(root), BTreeSet::from([key.as_str().unwrap().to_owned()]));
        let ladder = report(result);
        let [pin] = rows(ladder, "pins") else { panic!("{patch}") };
        assert_eq!(get_str(pin, "repair"), Some("hard_pin"));
        let alias = &rows(ladder, "repairs")[0];
        assert_eq!(alias.get("entity"), pin.get("key"));
        assert!(!rows(alias, "created").contains(key));
        assert!(rows(ladder, "elements").iter().any(|element| {
            get_str(element, "kind") == Some("old_spelling_alias")
                && get_str(element, "state") == Some("refuted")
        }));
        let sides = result.get("sides").unwrap();
        assert_eq!(rows(sides, "stayers"), std::slice::from_ref(pin.get("key").unwrap()));
        assert_eq!(rows(sides, "movers").len(), 1);
        assert!(patch.contains(&format!(" {FN}")), "{patch}");
        let additions: Vec<_> =
            patch.lines().filter(|s| s.starts_with('+') && s.contains("Name")).collect();
        assert_eq!(
            additions,
            [
                "+int Name(double); namespace legacy {} using namespace legacy; int result=Name(0.4);"
            ]
        );
    } else {
        assert!(declared_keys(root).is_empty());
        assert!(!patch.lines().any(|s| s.starts_with('+') && s.contains("Name")), "{patch}");
    }
}

#[test]
fn wp511_off_falls_through_to_the_existing_pin() {
    let root = test_root("wp511-off");
    let result = run(&root, FN, CALL, "", &[], true);
    stayed(&root, &result, false);
    let ladder = report(&result);
    assert_eq!(rows(ladder, "pins").len(), 1);
    let repair = &rows(ladder, "repairs")[0];
    assert_eq!(get_str(repair, "kind"), Some("hard_pin"));
    assert!(rows(repair, "skipped").iter().any(|s| {
        get_str(s, "kind") == Some("old_spelling_alias") && get_str(s, "reason") == Some("disabled")
    }));
}

#[test]
fn wp516_outer_declaration_still_hides_both_imported_overloads() {
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

    let root = test_root("wp516-hidden");
    let reader = "#include \"def.h\"\n\
                  namespace outer { int Name(double); namespace inner { using namespace legacy; int value=Name(2.5); } }\n";
    let result = run(&root, &format!("{RESIDENT}{FN}"), CALL, "", &[("third.cpp", reader)], false);
    let ladder = report(&result);
    assert!(rows(&result, "frozen_observers").is_empty());
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    let [alias] = rows(ladder, "aliases") else { panic!("{ladder:?}") };
    assert_eq!(rows(alias, "shadows").len(), 2);
    assert_eq!(declared_keys(&root).len(), 3);
    assert_eq!(get_u64(&result, "widening_count"), Some(1));
    assert!(rows(ladder, "pins").is_empty());
    let gate = rows(&result, "rounds")[0].get("publication").unwrap();
    let shards = wp515::shards(&root, &result, get_u64(gate, "verify_round").unwrap());
    assert_eq!(shards.len(), 2);
    for (unit, shard) in rows(&result, "units").iter().zip(shards) {
        let verdict = shard.verdict.unwrap();
        if get_str(unit, "main_path").unwrap().ends_with("/m.cpp") {
            assert_eq!(verdict.kind, VerdictKind::Verified);
            continue;
        }
        assert_eq!(verdict.kind, VerdictKind::Mismatch);
        assert_eq!(verdict.total, 2);
        let tier = shard.by_outcome.unwrap();
        let [waiver] = tier.waived.as_slice() else { panic!("{tier:?}") };
        assert_eq!(waiver.cause, "nomination/clear");
        assert_eq!(waiver.kind, "using_directive");
        assert_eq!(waiver.keys, 2);
        assert_eq!(tier.nominations[0].sites[0].witnesses, 0);
    }

    // Only the header changed. In both images the inner call must select
    // outer::Name(double) directly, before lookup reaches the directive.
    let vfs = json::parse(&fs::read(root.join("vfs.json")).unwrap()).unwrap();
    let [dir] = rows(&vfs, "roots") else { panic!("{vfs:?}") };
    let [file] = rows(dir, "contents") else { panic!("{dir:?}") };
    assert_eq!(get_str(file, "name"), Some("def.h"));
    let pre = fs::read_to_string(root.join("src/def.h")).unwrap();
    let post = fs::read_to_string(get_str(file, "external-contents").unwrap()).unwrap();
    assert!(post.contains("using ::acme::Name;"));
    for header in [&pre, &post] {
        let files = [("third.cpp", reader), ("def.h", header.as_str())];
        let snippet = Snippet { files: &files, main: "third.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let refs = &p.ast.written_refs;
            let position = |loc| p.sm.offset_of(loc).map(|(f, n)| (p.path(f), n as usize));
            let at = |pattern| Some((Some("third.cpp"), reader.find(pattern).unwrap()));
            let (id, call) =
                refs.iter().find(|(_, r)| position(r.range.lo) == at("Name(2.5)")).unwrap();
            assert!(refs.routes_complete(id));
            let [route] = refs.routes(id) else { panic!("{call:?}") };
            assert!(refs.route_selected(id, route));
            assert_eq!(Some(route.found), call.entity);
            assert!(refs.route_udirs(route).is_empty());
            assert_eq!(position(p.ast.decls.get(route.found).loc()), at("Name(double)"));
        })
        .unwrap();
    }
}

#[test]
fn wp511_full_judge_rejects_overload_adl_ambiguity_and_conflicts() {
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
        let use_site = if tag == "overload" { "int value=legacy::Name(true);" } else { CALL };
        let result = run(&root, &format!("{pre}{FN}{post}"), use_site, policy, &extra, false);
        stayed(&root, &result, tag == "ambiguous");
        let ladder = report(&result);
        assert_eq!(rows(ladder, "pins").len(), 1, "{tag}");
        let first = &rows(ladder, "repairs")[0];
        if matches!(tag, "overload" | "later" | "dependency") {
            // WP-514 excludes a second declaration in the old view before
            // any trial, including one known only from another reader.
            assert!(
                rows(ladder, "repairs").iter().all(|r| {
                    get_str(r, "kind") != Some("old_spelling_alias")
                        && rows(r, "skipped").iter().any(|s| {
                            get_str(s, "kind") == Some("old_spelling_alias")
                                && get_str(s, "reason") == Some("same_name_stays")
                        })
                }),
                "{tag}: {first:?}"
            );
            continue;
        }
        assert_eq!(get_str(first, "kind"), Some("old_spelling_alias"), "{tag}");
        let rejected = &rows(ladder, "blame")[1];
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
    for (tag, generated) in [
        ("friend", "struct S { friend int legacy::Name(int); };"),
        ("redeclaration", "int legacy::Name(int);"),
        ("specialization", ""),
    ] {
        let root = test_root(&format!("wp511-{tag}"));
        let (result, reason) = if generated.is_empty() {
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
            (
                run(&root, FN, &format!("{CALL}\n{generated}"), "", &[], false),
                "S1g\trebuilt_opening\tlegacy::Name(int)\t",
            )
        };
        stayed(&root, &result, false);
        assert!(rows(report(&result), "repairs").is_empty());
        let stays = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
        assert!(stays.contains(reason), "{stays}");
    }
}

#[test]
fn wp518_reverted_directive_uses_the_view_restored_by_the_alias() {
    let root = test_root("wp518-live");
    let reader = "#include \"def.h\"\n\
        namespace outer { int Name(double); namespace inner { using namespace legacy; int value=Name(2.5); } }\n";
    let header = format!("namespace acme {{ int exists; }}\n{FN}");
    let result = run(&root, &header, CALL, "", &[("third.cpp", reader)], false);
    let ladder = report(&result);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(get_u64(&result, "alias_count"), Some(1));
    assert_eq!(get_u64(&result, "pins_added"), Some(0));
    assert!(rows(&result, "frozen_observers").is_empty());
    assert!(
        rows(ladder, "elements").iter().any(|e| get_str(e, "kind") == Some("directive_retarget")
            && get_str(e, "state") == Some("reverted"))
    );
    assert!(
        patch.contains("+namespace acme { inline int Name(")
            && patch.contains("+namespace acme { inline int other(")
    );
    assert!(!patch.contains("+++ third.cpp"));
    wp343_compile_image(
        "wp518-live",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "third.cpp"],
        &patch,
    );
}

#[test]
fn wp514_relative_qualification_inside_the_old_root_reaches_the_nested_mover() {
    let root = test_root("wp511-relative");
    let result = run(
        &root,
        "namespace legacy { namespace inner { struct Name {}; } }\n",
        "namespace legacy { inner::Name value; }",
        "",
        &[],
        false,
    );
    let ladder = report(&result);
    let [repair] = rows(ladder, "repairs") else { panic!("{ladder:?}") };
    assert_eq!(get_str(repair, "kind"), Some("old_spelling_alias"));
    assert!(get_str(repair, "path").unwrap().ends_with("/gen.inc"));
    assert_eq!(get_u64(repair, "lo"), Some("namespace legacy { ".len() as u64));
    let text = " namespace legacy::inner { using ::acme::inner::Name; } ";
    assert_eq!(get_str(repair, "text"), Some(text));
    assert_eq!(get_u64(&result, "alias_count"), Some(1));
    assert!(rows(ladder, "pins").is_empty());
    assert_eq!(declared_keys(&root).len(), 2);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches(text).count(), 1);
    wp343_compile_image(
        "wp514-relative",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// The second pass reconsiders the wrap around S. Its input also
/// contains an import that did not exist in the original source tree.
#[test]
fn wp511_banked_alias_survives_a_second_pass() {
    let root = test_root("wp511-banked-alias");
    let rebuilt = root.join("src/gen.inc");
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
            ("gen.inc", "legacy::Name x;\n"),
        ],
        &[
            "--site-ladders",
            "--passes",
            "2",
            "--rebuilt",
            rebuilt.to_str().unwrap(),
            "--declared",
            declared.to_str().unwrap(),
        ],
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

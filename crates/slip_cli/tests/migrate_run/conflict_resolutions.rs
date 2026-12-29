//! WP-951, `spec/landed/migrate/WP-951.md`: what the list of causes says can be
//! done about each of them.
use super::conflict_list::{
    PICK, T_H, TAKEN, at, entities, id, items, judged, judged_with, run_with, strings, what,
};
use super::wp463_ladders::rows;
use super::*;

const MAIN: &str = "#include \"dep/neu.h\"\nnamespace old { inline int pick(unsigned char) { return 2; } }\n\
                    int main() { char c = 0; return old::pick(c) - 2; }\n";
const RENAME: &str = "rename old::pick pick_old function";
const STAY: &str = "stay old::pick(unsigned char)";
/// A policy that names nothing of the program's cause, and has no line's end.
const POLICY: &str = "# what is known\nmoves old::pick";
const FRESH: &str = "rename-fresh-name";

/// Step, line, and what it needs.
fn steps(item: &Value) -> Vec<[Option<&str>; 3]> {
    let all = rows(item, "resolutions").iter();
    all.map(|r| ["step", "line", "needs"].map(|key| get_str(r, key))).collect()
}

fn file(root: &Path, name: &str) -> String {
    fs::read_to_string(root.join("rounds").join(name)).unwrap()
}

/// The program of `main` as the sources have it now.
fn source(root: &Path) -> String {
    fs::read_to_string(root.join("src/m.cpp")).unwrap()
}

/// Run a command line as a person does who copied it.
fn shell(root: &Path, line: &str) -> (i32, String) {
    let slip = slip_bin();
    assert_eq!(slip.file_stem().unwrap(), "slip");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = std::iter::once(slip.parent().unwrap().to_path_buf());
    let path = std::env::join_paths(dirs.chain(std::env::split_paths(&path))).unwrap();
    let mut sh = proc::program(Path::new("sh"));
    let out = sh.args(["-c", line]).env("PATH", path).current_dir(root).output().unwrap();
    let said = [out.stdout, out.stderr].concat();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&said).into_owned())
}

#[test]
fn wp951_a_collision_is_resolved_by_a_rename_or_a_stay() {
    // The shell gives back a path with a blank and a quote in it.
    let root = test_root("wp951 it's");
    let files = [("dep/neu.h", PICK)];
    let (list, _) = judged_with(&root, MAIN, POLICY, &files, ("c++17", "1"));
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(item)[0], "collision/binding");
    let expected = [[Some("rename"), Some(RENAME), None], [Some("stay"), Some(STAY), None]];
    assert_eq!(steps(item), expected);
    assert!(rows(item, "resolutions").iter().all(|r| r.get("workaround").is_none()));
    assert!(rows(&list, "tool_gaps").is_empty() && item.get("report").is_none());
    // The two steps of the ladder, and what refuted each.
    let tried = rows(item, "tried");
    let spellings: Vec<_> = tried.iter().map(|t| get_str(t, "spelling").unwrap()).collect();
    assert_eq!(spellings, ["neu::pick", "::neu::pick"]);
    assert!(tried.iter().all(|t| strings(t, "refuted_by").contains(&"denotes_other")), "{tried:?}");
    assert_eq!(file(&root, "steps.proposed"), format!("{RENAME}\n"));
    assert_eq!(file(&root, "steps.next"), format!("{POLICY}\n{RENAME}\n"));
    let text = file(&root, "conflicts.txt");
    assert!(text.contains(&format!("\n  > {RENAME}\n  > {STAY}\n")), "{text}");

    // The command as it is printed, then the same move.
    let command = get_str(&rows(item, "resolutions")[0], "command").unwrap();
    let (code, said) = shell(&root, command);
    assert_eq!(code, 0, "{command}\n{said}");
    let renamed = source(&root);
    assert_eq!(renamed, MAIN.replace("pick", "pick_old"));
    let (code, summary, out) = run_with(&root, &renamed, "", &files, ("c++17", "1"));
    assert_eq!((code, get_str(&summary, "stop_reason")), (0, Some("refusal_free")), "{out}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("\n+int main() { char c = 0; return neu::pick_old(c) - 2; }"),
        "{patch}"
    );
    assert!(!root.join("rounds/steps.next").exists());
}

/// The other step of the same item, in the policy file.
#[test]
fn wp951_the_stay_line_of_a_collision_ends_it() {
    let files = [("dep/neu.h", PICK)];
    let main = MAIN.replace("namespace old { ", "namespace old { struct Rest {}; ");
    for standard in ["c++17", "c++23"] {
        let root = test_root(&format!("wp951-stay-{standard}"));
        let (list, _) = judged(&root, &main, &files, (standard, "1"));
        let [item] = items(&list) else { panic!("{list:?}") };
        let all = steps(item);
        let stay = all.iter().find(|step| step[0] == Some("stay")).unwrap()[1].unwrap();
        let (code, summary, out) = run_with(&root, &main, stay, &files, (standard, "1"));
        assert_eq!((code, get_str(&summary, "stop_reason")), (0, Some("refusal_free")), "{out}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("struct Rest") && !patch.contains("neu::pick"), "{patch}");
        assert!(!root.join("rounds/conflicts.json").exists());
    }
}

/// `slip rename` does not verify a fresh name there yet.
#[test]
fn wp951_a_rename_comes_after_stay_where_a_reader_is_later_than_cxx17() {
    let root = test_root("wp951-fresh");
    let (list, _) = judged(&root, MAIN, &[("dep/neu.h", PICK)], ("c++23", "1"));
    let [item] = items(&list) else { panic!("{list:?}") };
    let expected = [[Some("stay"), Some(STAY), None], [Some("rename"), Some(RENAME), Some(FRESH)]];
    assert_eq!(steps(item), expected);
    let [gap] = rows(&list, "tool_gaps") else { panic!("{list:?}") };
    assert_eq!(get_str(gap, "id"), Some(FRESH));
    assert!(get_str(gap, "what").unwrap().contains("C++20 or later"), "{gap:?}");
    assert_eq!(file(&root, "steps.proposed"), format!("{STAY}\n"));
    let text = file(&root, "conflicts.txt");
    assert!(text.contains(&format!("\n  > {RENAME} (needs {FRESH})\n")), "{text}");
}

/// An error has no true resolution. What stays is a way around it, and the text
/// for the owner of the tool says what was tried.
#[test]
fn wp951_an_error_has_a_workaround_and_a_report() {
    let main = "#include \"t.h\"\nnamespace old { struct Rest {}; }\n\
                int main() { old::T t; (void)t; }\n";
    let files = [("dep/neu.h", TAKEN), ("t.h", T_H)];
    for standard in ["c++17", "c++23"] {
        let root = test_root(&format!("wp951-spelling-{standard}"));
        let (list, _) = judged(&root, main, &files, (standard, "1"));
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!((what(item)[0], what(item)[2]), ("spelling", "gap"));
        assert_eq!(steps(item), [[Some("stay"), Some("stay old::T"), None]]);
        let [stay] = rows(item, "resolutions") else { panic!("{item:?}") };
        assert_eq!(get_field(stay, "workaround"), Some(&Value::Bool(true)));
        assert_eq!(get_field(stay, "command"), Some(&Value::Null));
        let report = get_str(item, "report").unwrap();
        let lines: Vec<_> = report.lines().collect();
        assert_eq!(lines[..2], ["class: spelling", "kind: sema_redefinition"]);
        assert!(lines[2].starts_with("place: ") && lines[2].ends_with("/t.h:3:24"), "{report}");
        assert!(lines[3].starts_with("witness: ") && lines[3].ends_with("/m.cpp"), "{report}");
        assert!(lines[4].starts_with("said: ") && lines[5].starts_with("tried: "), "{report}");
        let next = file(&root, "steps.next");
        assert_eq!(next, "stay old::T\n");
        let (code, summary, out) = run_with(&root, main, &next, &files, (standard, "1"));
        assert_eq!((code, get_str(&summary, "stop_reason")), (0, Some("refusal_free")), "{out}");
    }
}

/// The later error of a reader can be a consequence, so no line is proposed.
#[test]
fn wp951_an_item_after_another_proposes_no_line() {
    let main = "#include \"dep/neu.h\"\nnamespace old { struct T {}; }\n\
                namespace old { struct U {}; }\nint main() { old::T t; old::U u; (void)t; (void)u; }\n";
    let root = test_root("wp951-after");
    let (list, _) = judged(&root, main, &[("dep/neu.h", TAKEN)], ("c++17", "1"));
    let [first, second] = items(&list) else { panic!("{list:?}") };
    assert_eq!(get_str(second, "after"), Some(id(first)));
    assert_eq!(steps(second), [[Some("stay"), Some("stay old::U"), None]]);
    assert_eq!(file(&root, "steps.proposed"), "stay old::T\n");
}

#[test]
fn wp951_a_proposed_name_is_free_in_both_namespaces() {
    let more = |names: &[String]| {
        let one = |n: &String| ["inline int ", n, "() { return 0; } "].concat();
        let all: String = names.iter().map(one).collect();
        format!("#pragma once\nnamespace neu {{ inline int pick(char) {{ return 1; }} {all}}}\n")
    };
    let numbered: Vec<_> = (2..=9).map(|n| format!("pick_old_{n}")).collect();
    let all: Vec<_> = numbered.iter().cloned().chain(["pick_old".into()]).collect();
    // One name in the destination and one beside the function that moves.
    let beside = MAIN.replace("namespace old { ", "namespace old { struct pick_old_2 {}; ");
    for (tag, dep, main, name) in [
        ("one", more(&all[8..]), MAIN, Some("pick_old_2")),
        ("both", more(&all[8..]), &beside, Some("pick_old_3")),
        ("none", more(&all), MAIN, None),
    ] {
        let root = test_root(&format!("wp951-free-{tag}"));
        let (list, _) = judged(&root, main, &[("dep/neu.h", &dep)], ("c++17", "1"));
        let [item] = items(&list) else { panic!("{list:?}") };
        let line = name.map(|name| format!("rename old::pick {name} function"));
        let rename = line.as_deref().map(|line| [Some("rename"), Some(line), None]);
        let expected: Vec<_> =
            rename.into_iter().chain([[Some("stay"), Some(STAY), None]]).collect();
        assert_eq!(steps(item), expected, "{tag}");
    }
}

/// Only the item of a declaration names both classes.
#[test]
#[ignore = "needs WP-950"]
fn wp951_two_classes_of_one_name_have_a_rename_of_a_class() {
    let main = "#include \"t.h\"\nint main() { old::T t; (void)t; }\n";
    let root = test_root("wp951-class");
    let files = [("dep/neu.h", TAKEN), ("t.h", T_H)];
    let (list, _) = judged(&root, main, &files, ("c++17", "1"));
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!((what(item)[0], at(item)), ("collision/declaration", ("t.h", 3, 24)));
    let sides: Vec<_> = entities(item).into_iter().filter(|e| e[1] != "enclosing").collect();
    assert_eq!(sides, [["old::T", "subject", "moves"], ["neu::T", "other", "read_only"]]);
    let rename = rows(item, "resolutions").iter().find(|r| get_str(r, "step") == Some("rename"));
    let rename = rename.unwrap();
    assert_eq!(get_str(rename, "line"), Some("rename old::T T_old class"));
    assert!(get_str(rename, "command").unwrap().contains(" --kind class "));
    assert!(steps(item).iter().any(|step| step[1] == Some("stay old::T")));
}

/// Other shapes of a collision, each with both of its steps: the run after a step
/// publishes.
#[test]
fn wp951_each_step_of_a_collision_removes_it() {
    let end = "int main() { char c = 0; return old::use(c) - 2; }\n";
    let near = "inline int use(char c) { return pick(c); }";
    let far = "}\nint main() { char c = 0; return";
    let nested = "#pragma once\nnamespace neu::in { inline int pick(char) { return 1; } }\n";
    let value = "#pragma once\nnamespace neu { struct S { int pick = 1; }; inline S s; \
                 inline int pick(char) { return 1; } }\n";
    for (tag, dep, old, from) in [
        (
            "near",
            PICK,
            format!(
                "namespace old {{ inline int pick(unsigned char) {{ return 2; }}\n{near} }}\n{end}"
            ),
            "old::pick",
        ),
        (
            "overloads",
            PICK,
            format!(
                "namespace old {{ inline int pick(unsigned char) {{ return 2; }}\n\
                 inline int pick(int *) {{ return 0; }} {far} old::pick(c) - 2 + old::pick(nullptr); }}\n"
            ),
            "old::pick",
        ),
        (
            "template",
            PICK,
            format!(
                "namespace old {{ template <class T> int pick(T) {{ return 2; }} {far} old::pick(c) - 2; }}\n"
            ),
            "old::pick",
        ),
        (
            "nested",
            nested,
            format!(
                "namespace old::in {{ inline int pick(unsigned char) {{ return 2; }} {far} old::in::pick(c) - 2; }}\n"
            ),
            "old::in::pick",
        ),
        (
            "used",
            value,
            "namespace old { inline int pick(unsigned char) { return 2; } }\n\
                 using old::pick;\nint main() { char c = 0; return pick(c) - 2; }\n"
                .to_owned(),
            "old::pick",
        ),
    ] {
        let main = format!("#include \"dep/neu.h\"\nnamespace old {{ struct Rest {{}}; }}\n{old}");
        let files = [("dep/neu.h", dep)];
        let root = test_root(&format!("wp951-shape-{tag}"));
        let (list, _) = judged(&root, &main, &files, ("c++17", "1"));
        // A using-declaration has an item of its own, with the same entity.
        let count = if tag == "used" { 3 } else { 1 };
        assert_eq!(items(&list).len(), count, "{tag}: {list:?}");
        let item = &items(&list)[0];
        assert_eq!(what(item)[0], "collision/binding", "{tag}: {item:?}");
        let all = steps(item);
        assert_eq!(file(&root, "steps.proposed").lines().count(), 1, "{tag}");
        assert_eq!(all[0][1], Some(&*format!("rename {from} pick_old function")), "{tag}");
        let stay = all[1][1].unwrap();
        let (code, _, out) = run_with(&root, &main, stay, &files, ("c++17", "1"));
        assert_eq!(code, 0, "{tag}: {stay}: {out}");
        let command = get_str(&rows(item, "resolutions")[0], "command").unwrap();
        let (code, said) = shell(&root, command);
        assert_eq!(code, 0, "{tag}: {command}\n{said}");
        let (code, _, out) = run_with(&root, &source(&root), "", &files, ("c++17", "1"));
        assert_eq!(code, 0, "{tag}: {out}");
    }
}

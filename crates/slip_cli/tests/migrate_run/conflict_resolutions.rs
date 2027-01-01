//! WP-951, `spec/landed/migrate/WP-951.md`: what the list of causes says can be
//! done about each of them.
use super::conflict_list::{
    PICK, T_H, TAKEN, alone_with_reason, at, entities, id, is_reason_beside, items, judged,
    judged_with, record_kinds, run_with, strings, what,
};
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::*;

const MAIN: &str = "#include \"dep/neu.h\"\nnamespace old { inline int pick(unsigned char) { return 2; } }\n\
                    int main() { char c = 0; return old::pick(c) - 2; }\n";
const RENAME: &str = "rename old::pick pick_old function";
const STAY: &str = "stay old::pick(unsigned char)";
/// A policy that names nothing of the program's cause, and has no line's end.
const POLICY: &str = "# what is known\nmoves old::pick";

/// Step, line, and what it needs.
pub(super) fn steps(item: &Value) -> Vec<[Option<&str>; 3]> {
    let all = rows(item, "resolutions").iter();
    all.map(|r| ["step", "line", "needs"].map(|key| get_str(r, key))).collect()
}

pub(super) fn file(root: &Path, name: &str) -> String {
    fs::read_to_string(root.join("rounds").join(name)).unwrap()
}

/// The program of `main` as the sources have it now.
fn source(root: &Path) -> String {
    fs::read_to_string(root.join("src/m.cpp")).unwrap()
}

/// Run a command line as a person does who copied it.
pub(super) fn shell(root: &Path, line: &str) -> (i32, String) {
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
    let item = alone_with_reason(&list);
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
        let item = alone_with_reason(&list);
        let all = steps(item);
        let stay = all.iter().find(|step| step[0] == Some("stay")).unwrap()[1].unwrap();
        let (code, summary, out) = run_with(&root, &main, stay, &files, (standard, "1"));
        assert_eq!((code, get_str(&summary, "stop_reason")), (0, Some("refusal_free")), "{out}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("struct Rest") && !patch.contains("neu::pick"), "{patch}");
        assert!(!root.join("rounds/conflicts.json").exists());
    }
}

/// `slip rename` verifies a fresh name there too (WP-948).
#[test]
fn wp951_a_rename_comes_first_where_a_reader_is_later_than_cxx17() {
    let root = test_root("wp951-fresh");
    let (list, _) = judged(&root, MAIN, &[("dep/neu.h", PICK)], ("c++23", "1"));
    let item = alone_with_reason(&list);
    let expected = [[Some("rename"), Some(RENAME), None], [Some("stay"), Some(STAY), None]];
    assert_eq!(steps(item), expected);
    assert!(rows(&list, "tool_gaps").is_empty());
    assert_eq!(file(&root, "steps.proposed"), format!("{RENAME}\n"));
    let text = file(&root, "conflicts.txt");
    assert!(text.contains(&format!("\n  > {RENAME}\n")), "{text}");
    let command = get_str(&rows(item, "resolutions")[0], "command").unwrap();
    let (code, said) = shell(&root, command);
    assert_eq!(code, 0, "{command}\n{said}");
    assert_eq!(source(&root), MAIN.replace("pick", "pick_old"));
}

/// An error has no true resolution. What stays is a way around it, and the text
/// for the owner of the tool says what was tried.
#[test]
fn wp951_an_error_has_a_workaround_and_a_report() {
    let main = "#include \"t.h\"\nnamespace old { struct Rest {}; }\n\
                int main() { old::T1 t; (void)t; }\n";
    // No record has the key of a name that a macro pastes.
    let dep = "#pragma once\nnamespace neu { struct T1 { int v; }; }\n";
    let paste = "#pragma once\n#include \"dep/neu.h\"\n#define CAT(a, b) a##b\n\
                 namespace old { struct CAT(T, 1) {}; }\n";
    let files = [("dep/neu.h", dep), ("t.h", paste)];
    for standard in ["c++17", "c++23"] {
        let root = test_root(&format!("wp951-spelling-{standard}"));
        let (list, _) = judged(&root, main, &files, (standard, "1"));
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!((what(item)[0], what(item)[2]), ("spelling", "gap"));
        assert_eq!(steps(item), [[Some("stay"), Some("stay old::T1"), None]]);
        let [stay] = rows(item, "resolutions") else { panic!("{item:?}") };
        assert_eq!(get_field(stay, "workaround"), Some(&Value::Bool(true)));
        assert_eq!(get_field(stay, "command"), Some(&Value::Null));
        let report = get_str(item, "report").unwrap();
        let lines: Vec<_> = report.lines().collect();
        assert_eq!(lines[..2], ["class: spelling", "kind: sema_redefinition"]);
        assert!(lines[2].starts_with("place: ") && lines[2].ends_with("/t.h:4:24"), "{report}");
        assert!(lines[3].starts_with("witness: ") && lines[3].ends_with("/m.cpp"), "{report}");
        assert!(lines[4].starts_with("said: ") && lines[5].starts_with("tried: "), "{report}");
        let next = file(&root, "steps.next");
        assert_eq!(next, "stay old::T1\n");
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
    let rename = Some("rename old::U U_old class");
    let expected = [[Some("rename"), rename, None], [Some("stay"), Some("stay old::U"), None]];
    assert_eq!(steps(second), expected);
    assert_eq!(file(&root, "steps.proposed"), "rename old::T T_old class\n");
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
        let item = alone_with_reason(&list);
        let line = name.map(|name| format!("rename old::pick {name} function"));
        let rename = line.as_deref().map(|line| [Some("rename"), Some(line), None]);
        let expected: Vec<_> =
            rename.into_iter().chain([[Some("stay"), Some(STAY), None]]).collect();
        assert_eq!(steps(item), expected, "{tag}");
    }
}

/// Only the item of a declaration names both classes.
#[test]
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
        // What the records say of a using-declaration, with the same entity, is in the item
        // of the digest (WP-1084).
        // That a function is live in one image alone is one of the others (WP-1092).
        assert_eq!(items(&list).len(), 2, "{tag}: {list:?}");
        match tag {
            "used" => {}
            // The item of the reason has no step here.
            "template" => {
                let [item, beside] = items(&list) else { panic!("{list:?}") };
                is_reason_beside(beside, item);
                assert!(steps(beside).is_empty(), "{beside:?}");
                assert_eq!(get_str(beside, "step"), Some("none, a gap of the tool (digest)"));
            }
            _ => assert_eq!(id(alone_with_reason(&list)), id(&items(&list)[0])),
        }
        let used: Vec<_> = items(&list).iter().skip(1).flat_map(record_kinds).collect();
        assert_eq!(used, ["Added", "Added", "Removed"][..if tag == "used" { 3 } else { 0 }]);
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

/// A run on the sources as they are, with a policy file by any name.
fn again(root: &Path, policy: &Path) -> (i32, String) {
    let (code, out, err) = run_slip_env(&again_args(root, policy), Some("1"));
    (code, format!("{out}\n{err}"))
}

fn again_args(root: &Path, policy: &Path) -> Vec<OsString> {
    let mut args = os(&["migrate", "run"]);
    args.extend(os(ONE_PASS));
    args.extend(os(&["--judge-rounds", "40", "-j", "1", "--from", "old", "--to", "neu"]));
    let src = root.join("src");
    for (option, path) in [
        ("--policy", policy.to_path_buf()),
        ("--db", src.join("compile_commands.json")),
        ("--readonly", src.join("dep")),
        ("--owned", src),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--patch", root.join("final.patch")),
        ("--rounds-dir", root.join("rounds")),
    ] {
        args.extend([option.into(), path.into()]);
    }
    args
}

/// Two names that the destination has, of which one run sees the first alone, and
/// a class that can move. No command renames an enumeration, so the one step is to stay.
const TWO: &str = "#include \"dep/neu.h\"\nnamespace old { struct Rest {}; enum class T { a }; }\n\
                   namespace old { enum class U { a }; }\n\
                   int main() { old::T t{}; old::U u{}; (void)t; (void)u; }\n";
const ENUMS: &str = "#pragma once\nnamespace neu { enum class T { b }; enum class U { b }; }\n";

/// Run, take the steps, run again: the file that a run writes is the policy of the
/// next one, with the same directory.
#[test]
fn wp951_the_next_file_is_a_policy_of_the_next_run() {
    let root = test_root("wp951-loop");
    judged(&root, TWO, &[("dep/neu.h", ENUMS)], ("c++17", "1"));
    let next = root.join("rounds/steps.next");
    assert_eq!(file(&root, "steps.next"), "stay old::T\n");
    let (code, out) = again(&root, &next);
    assert_eq!(code, 1, "{out}");
    assert_eq!(file(&root, "steps.next"), "stay old::T\nstay old::U\n");
    assert_eq!(file(&root, "steps.proposed"), "stay old::U\n");
    assert!(root.join("rounds/conflicts.json").exists());
    // This run publishes, and once more: what was given stays.
    for _ in 0..2 {
        let (code, out) = again(&root, &next);
        assert_eq!(code, 0, "{out}");
        assert_eq!(file(&root, "steps.next"), "stay old::T\nstay old::U\n");
        for gone in ["steps.proposed", "conflicts.json", "conflicts.txt"] {
            assert!(!root.join("rounds").join(gone).exists(), "{gone}");
        }
    }
}

/// The file and not its name decides, for a run that publishes and for one that
/// does not.
#[test]
fn wp951_a_given_policy_file_is_never_removed() {
    let root = test_root("wp951-given");
    judged(&root, TWO, &[("dep/neu.h", ENUMS)], ("c++17", "1"));
    let rounds = root.join("rounds");
    let all = "# mine\nstay old::T\nstay old::U\n";
    let link = root.join("link");
    std::os::unix::fs::symlink(rounds.join("steps.next"), &link).unwrap();
    for (name, given) in [
        ("steps.next", rounds.join("steps.next")),
        ("steps.next", rounds.join("../rounds/steps.next")),
        ("steps.next", link),
        ("steps.proposed", rounds.join("steps.proposed")),
    ] {
        fs::write(rounds.join("steps.next"), "stale\n").unwrap();
        fs::write(rounds.join("steps.proposed"), "stale\n").unwrap();
        fs::write(rounds.join(name), all).unwrap();
        let (code, out) = again(&root, &given);
        assert_eq!(code, 0, "{out}");
        let left = ["steps.next", "steps.proposed"].map(|n| rounds.join(n).exists());
        assert_eq!(left, [name == "steps.next", name == "steps.proposed"], "{given:?}");
        assert_eq!(file(&root, name), all, "{given:?}");
        // One line less: the new list goes behind what is given.
        fs::write(rounds.join(name), "# mine\nstay old::T").unwrap();
        let (code, out) = again(&root, &given);
        assert_eq!(code, 1, "{out}");
        assert_eq!(file(&root, name), all, "{given:?}");
        assert_eq!(file(&root, "steps.next"), all, "{given:?}");
    }
}

/// What can be read only once is read once.
#[test]
fn wp951_a_policy_from_a_pipe_keeps_its_lines() {
    let root = test_root("wp951-pipe");
    judged(&root, TWO, &[("dep/neu.h", ENUMS)], ("c++17", "1"));
    let args = again_args(&root, Path::new("/dev/stdin"));
    let words: Vec<_> = args.iter().map(|word| word.to_str().unwrap()).collect();
    let line = format!("echo 'stay old::T' | SLIP_HARNESS=1 slip {}", words.join(" "));
    let (code, out) = shell(&root, &line);
    assert_eq!(code, 1, "{out}");
    assert_eq!(file(&root, "steps.next"), "stay old::T\nstay old::U\n");
}

/// Each command of an item runs as it is printed. The sources are put back after
/// each.
fn each_command_runs(root: &Path, item: &Value, files: &[&str]) {
    let text = || files.iter().map(|f| fs::read(root.join("src").join(f)).unwrap());
    let before: Vec<_> = text().collect();
    for command in rows(item, "resolutions").iter().filter_map(|r| get_str(r, "command")) {
        let (code, said) = shell(root, command);
        assert_eq!(code, 0, "{command}\n{said}");
        assert!(text().ne(before.iter().cloned()), "{command}");
        for (name, text) in files.iter().zip(&before) {
            fs::write(root.join("src").join(name), text).unwrap();
        }
    }
}

/// The moved function calls one of an unnamed namespace, and a name of the destination
/// would hide that. `::pick` is another function (WP-964), so the call has no spelling. A
/// rename of the function around the call changes nothing there. No record
/// has the unit of a `pick` that stays, and a key without one "is no evidence of a
/// conflict" (WP-945): the item is a gap, with the same step.
#[test]
fn wp951_a_rename_never_names_the_function_around_the_collision() {
    let global = "namespace { inline int pick(unsigned char) { return 2; } }\n\
                  inline int pick(int) { return 5; }\n";
    let there = "namespace neu { inline int pick(char) { return 1; } }\n";
    let main = "namespace old { struct Rest {}; inline int f() { unsigned char c = 0; return pick(c); } }\n\
                int main() { return old::f() - 2; }\n";
    let both = format!("#pragma once\n{global}{there}");
    let (there, owned) = (format!("#pragma once\n{there}"), format!("#pragma once\n{global}"));
    let read_only = [("dep/neu.h", &*both)];
    let in_owned = [("dep/neu.h", &*there), ("g.h", &*owned)];
    for (tag, files, include) in
        [("read-only", &read_only[..], ""), ("owned", &in_owned[..], "#include \"g.h\"\n")]
    {
        let root = test_root(&format!("wp951-around-{tag}"));
        let main = format!("#include \"dep/neu.h\"\n{include}{main}");
        let (list, _) = judged(&root, &main, files, ("c++17", "1"));
        let [item] = items(&list) else { panic!("{tag}: {list:?}") };
        assert_eq!(what(item)[0], "proof", "{tag}");
        assert_eq!(steps(item), [[Some("stay"), Some("stay old::f()"), None]], "{tag}: {item:?}");
        assert_eq!(file(&root, "steps.proposed"), "stay old::f()\n", "{tag}");
        let (code, _, out) = run_with(&root, &main, "stay old::f()", files, ("c++17", "1"));
        assert_eq!(code, 0, "{tag}: {out}");
    }
}

/// `slip rename` is of every function of the name, and refuses where one of them
/// is only read.
#[test]
fn wp951_no_rename_where_an_overload_of_the_name_is_read_only() {
    let more = "#pragma once\nnamespace old { inline int pick(int *) { return 0; } }\n";
    let main = format!("#include \"dep/old.h\"\n{MAIN}");
    let root = test_root("wp951-foreign-old");
    let files = [("dep/neu.h", PICK), ("dep/old.h", more)];
    let (list, _) = judged(&root, &main, &files, ("c++17", "1"));
    let item = alone_with_reason(&list);
    assert_eq!(steps(item), [[Some("stay"), Some(STAY), None]]);
    assert_eq!(file(&root, "steps.proposed"), format!("{STAY}\n"));

    let more = "#pragma once\nnamespace neu { inline int pick(int *) { return 0; } }\n";
    let main = MAIN.replace("dep/neu.h", "neu.h");
    let main = format!("#include \"dep/neu2.h\"\n{main}");
    let root = test_root("wp951-foreign-neu");
    let files = [("neu.h", PICK), ("dep/neu2.h", more)];
    let (list, _) = judged(&root, &main, &files, ("c++17", "1"));
    let item = alone_with_reason(&list);
    let expected = [[Some("rename"), Some(RENAME), None], [Some("stay"), Some(STAY), None]];
    assert_eq!(steps(item), expected);
    each_command_runs(&root, item, &["m.cpp", "neu.h"]);
}

#[test]
fn wp951_both_owned_sides_have_a_rename_the_movers_first() {
    let root = test_root("wp951-both");
    let main = MAIN.replace("dep/neu.h", "neu.h");
    let (list, _) = judged(&root, &main, &[("neu.h", PICK)], ("c++17", "1"));
    let item = alone_with_reason(&list);
    let there = Some("rename neu::pick pick_old function");
    let expected = [
        [Some("rename"), Some(RENAME), None],
        [Some("rename"), there, None],
        [Some("stay"), Some(STAY), None],
    ];
    assert_eq!(steps(item), expected);
    each_command_runs(&root, item, &["m.cpp", "neu.h"]);
}

/// The rename comes first whatever each reader is compiled as.
#[test]
fn wp951_a_rename_comes_first_beside_one_cxx20_reader() {
    let root = test_root("wp951-mixed");
    let rounds = root.join("rounds");
    let own = ["--from", "old", "--to", "neu", "--rounds-dir", rounds.to_str().unwrap()];
    let options = [ONE_PASS, &own].concat();
    let files = [("dep/neu.h", PICK), ("n.cpp", "#include \"dep/neu.h\"\n")];
    let later = |cdb: &Path| {
        let text = fs::read_to_string(cdb).unwrap();
        let line = |line: &str| {
            let standard = if line.contains("/n.cpp\"") { "-std=c++20" } else { "-std=c++17" };
            line.replace("-std=c++17", standard)
        };
        let lines: Vec<_> = text.lines().map(line).collect();
        assert_eq!(lines.iter().filter(|line| line.contains("-std=c++20")).count(), 1);
        assert_eq!(lines.iter().filter(|line| line.contains("-std=c++17")).count(), 1);
        fs::write(cdb, lines.join("\n")).unwrap();
    };
    let parse = (&options[..], "c++17");
    let (code, said, _) = run_to_end(&root, "40", MAIN, "", &files, parse, later);
    assert_eq!(code, 1, "{said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    let item = alone_with_reason(&list);
    let expected = [[Some("rename"), Some(RENAME), None], [Some("stay"), Some(STAY), None]];
    assert_eq!(steps(item), expected);
    assert!(rows(&list, "tool_gaps").is_empty());
}

/// The first step of a program's one item. The command of each rename runs.
fn first_step(tag: &str, main: &str, dep: &[(&str, &str)]) -> String {
    let root = test_root(&format!("wp951-name-{tag}"));
    let (list, _) = judged(&root, main, dep, ("c++17", "1"));
    let item = alone_with_reason(&list);
    each_command_runs(&root, item, &["m.cpp"]);
    steps(item)[0][1].unwrap().to_owned()
}

/// Every kind of declaration that takes the first name in one of the two
/// namespaces.
#[test]
fn wp951_a_proposed_name_skips_enumerators_and_empty_namespaces() {
    let second = "rename old::pick pick_old_2 function";
    for (tag, more) in [
        ("enumerator", "enum { pick_old = 1 };"),
        ("named", "enum E : int { pick_old = 1 };"),
        ("extern", "extern \"C++\" { enum E { pick_old = 1 }; }"),
        ("empty", "namespace pick_old {}"),
        ("alias", "namespace pick_old = ::neu;"),
        ("typedef", "typedef int pick_old;"),
    ] {
        let there = format!("{PICK}namespace neu {{ {more} }}\n");
        assert_eq!(first_step(&format!("{tag}-neu"), MAIN, &[("dep/neu.h", &there)]), second);
        let more = more.replace("::neu", "::old");
        let main = MAIN.replace("namespace old { ", &format!("namespace old {{ {more} "));
        assert_eq!(first_step(&format!("{tag}-old"), &main, &[("dep/neu.h", PICK)]), second);
    }
    // An enumerator with a scope of its own takes no name of the namespace.
    for more in ["enum class E { pick_old };", "struct S { enum { pick_old }; };"] {
        let there = format!("{PICK}namespace neu {{ {more} }}\n");
        assert_eq!(first_step("scoped", MAIN, &[("dep/neu.h", &there)]), RENAME, "{more}");
    }
}

#[test]
fn wp951_a_namespace_under_the_old_root_takes_its_name() {
    let main = MAIN
        .replace("namespace old {", "namespace old::pick_old { struct Q {}; }\nnamespace old {");
    let step = first_step("nested", &main, &[("dep/neu.h", PICK)]);
    assert_eq!(step, "rename old::pick pick_old_2 function");
}

#[test]
fn wp951_a_name_that_ends_in_an_underscore_gets_one_underscore() {
    let there = PICK.replace("pick", "pick_");
    let step = first_step("underscore", &MAIN.replace("pick", "pick_"), &[("dep/neu.h", &there)]);
    assert_eq!(step, "rename old::pick_ pick_old function");
}

/// The survey records no macro that does not name the old root, and no namespace
/// that only a read-only file opens and leaves empty. The printed rename refuses
/// such a name and writes nothing.
#[test]
fn limit_wp951_a_proposed_name_can_be_a_macro_or_an_empty_read_only_namespace() {
    for (tag, more) in [
        ("macro", "#define pick_old(x) pick_old_macro(x)\n"),
        ("empty", "namespace old { namespace pick_old {} }\n"),
    ] {
        let root = test_root(&format!("wp951-limit-{tag}"));
        let there = format!("{PICK}{more}");
        let (list, _) = judged(&root, MAIN, &[("dep/neu.h", &there)], ("c++17", "1"));
        let item = alone_with_reason(&list);
        assert_eq!(steps(item)[0][1], Some(RENAME), "{tag}");
        let command = get_str(&rows(item, "resolutions")[0], "command").unwrap();
        let (code, said) = shell(&root, command);
        assert_eq!(code, 1, "{tag}: {said}");
        assert!(said.contains("name_taken"), "{tag}: {said}");
        assert_eq!(source(&root), MAIN, "{tag}");
    }
}

/// Known loss: what `slip rename` asks of the uses of a name is no rule of the
/// list. A use in a file that is only read and a name written in a macro's body
/// each make it refuse, and nothing is written. A mention in text that no command
/// compiles does not: the rename is written, and it says what it left.
#[test]
fn limit_wp951_a_printed_rename_can_be_refused_for_a_use_of_the_name() {
    let main = MAIN.replace("dep/neu.h", "neu.h");
    let there = "rename neu::pick pick_old function";
    let r#use = "#pragma once\nnamespace ext { inline int g() { return neu::pick('a'); } }\n";
    let used = main.replace("namespace old", "#include \"dep/use.h\"\nnamespace old");
    let written = MAIN
        .replace("namespace old", "#define NAME pick\nnamespace old")
        .replace("int pick", "int NAME");
    let mention = format!("{MAIN}#if 0\nint pick;\n#endif\n");
    let read_only = [("neu.h", PICK), ("dep/use.h", r#use)];
    let alone = [("dep/neu.h", PICK)];
    let renamed =
        mention.replacen("int pick", "int pick_old", 1).replace("old::pick", "old::pick_old");
    for (tag, main, files, line, says, status, after) in [
        ("read-only", &used, &read_only[..], there, "site_refused not_owned", 1, &used),
        ("macro", &written, &alone[..], RENAME, "site_refused macro_body", 1, &written),
        ("mention", &mention, &alone[..], RENAME, "0 written unjudged; 1 left", 0, &renamed),
    ] {
        let root = test_root(&format!("wp951-limit-use-{tag}"));
        let (list, _) = judged(&root, main, files, ("c++17", "1"));
        let item = alone_with_reason(&list);
        let step = rows(item, "resolutions").iter().find(|r| get_str(r, "line") == Some(line));
        let command = step.and_then(|r| get_str(r, "command")).unwrap();
        let (code, said) = shell(&root, command);
        assert_eq!(code, status, "{tag}: {said}");
        assert!(said.contains(says), "{tag}: {said}");
        assert_eq!(source(&root), *after, "{tag}");
        assert_eq!(fs::read_to_string(root.join("src").join(files[0].0)).unwrap(), PICK, "{tag}");
    }
}

//! Probes of the list of causes (`spec/landed/migrate/WP-945.md`). Each asserts
//! what should hold; each is red at the reviewed head.
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::*;

const PASTE: &str = "#define CAT(a, b) a##b\n";

/// The list and the text of a run that publishes nothing.
fn listed(name: &str, main: &str, files: &[(&str, &str)], extra: &[String]) -> (Value, String) {
    let root = test_root(name);
    let rounds = root.join("rounds");
    let mut options = vec![
        "--judged-control",
        "--closed-world",
        "--from",
        "old",
        "--to",
        "neu",
        "--rounds-dir",
        rounds.to_str().unwrap(),
    ];
    options.extend(extra.iter().map(String::as_str));
    let parse = (&options[..], "c++17");
    let (code, out, _) = run_to_end(&root, "40", main, "", files, parse, |_| {});
    assert_eq!(code, 1, "{out}");
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    let text = fs::read_to_string(rounds.join("conflicts.txt")).unwrap();
    (list, text)
}

/// Twenty entities collide, each named by a pasted token: twenty causes. At the
/// head: one item, `unattributed`, without a place, that names one of them.
#[test]
fn zz_errors_without_a_caret_are_not_one_cause() {
    let neu: String = (0..20).map(|i| format!("struct T{i} {{}}; ")).collect();
    let neu = format!("#pragma once\nnamespace neu {{ {neu}}}\n");
    let old: String = (0..20).map(|i| format!("struct CAT(T, {i}) {{}};\n")).collect();
    let t = format!("#pragma once\n#include \"dep/neu.h\"\n{PASTE}namespace old {{\n{old}}}\n");
    let files = [("dep/neu.h", &*neu), ("t.h", &*t)];
    let main = "#include \"t.h\"\nint m() { return 1; }\n";
    let (list, text) = listed("zz-785-pasted", main, &files, &[]);
    assert_eq!(rows(&list, "items").len(), 20, "{text}");
}

/// Two readers that the compiler rejects for two reasons in two files. At the
/// head: one item, with the reason of one of them alone.
#[test]
fn zz_two_refusals_of_the_compiler_are_two_causes() {
    use std::os::unix::fs::PermissionsExt;
    let dir = test_root("zz-785-compiler-own");
    let wrapper = dir.join("clang++");
    let real = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\ncase \"$PWD\" in */emitted/image/*)\n  case \"$*\" in\n  \
             *a.cpp*) echo 't.h:3: error: cause one' >&2; exit 1;;\n  \
             *m.cpp*) echo 'u.h:3: error: cause two' >&2; exit 1;;\n  esac;;\nesac\n\
             exec {real} \"$@\"\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let neu = "#pragma once\nnamespace neu { inline int z() { return 0; } }\n";
    let t =
        "#pragma once\n#include \"dep/neu.h\"\nnamespace old { inline int f() { return 2; } }\n";
    let u =
        "#pragma once\n#include \"dep/neu.h\"\nnamespace old { inline int g() { return 2; } }\n";
    let a = "#include \"t.h\"\nint a() { return old::f(); }\n";
    let files = [("dep/neu.h", neu), ("t.h", t), ("u.h", u), ("a.cpp", a)];
    let main = "#include \"u.h\"\nint m() { return old::g(); }\n";
    let extra = [format!("--compiler={real}={}", wrapper.display())];
    let (list, text) = listed("zz-785-compiler", main, &files, &extra);
    assert_eq!(rows(&list, "items").len(), 2, "{text}");
}

/// Every owned unit moves. The finding of an instance of a moving template
/// names the instance as an entity that stays.
#[test]
fn zz_an_instance_of_a_moving_template_does_not_stay() {
    let neu = "#pragma once\nnamespace neu { inline int pick(char) { return 1; } }\n";
    let t = "#pragma once\n#include \"dep/neu.h\"\nnamespace old { inline int pick(unsigned char) \
             { return 2; } template<class T> int call(T t) { return old::pick(t); } }\n";
    let files = [("dep/neu.h", neu), ("t.h", t)];
    let main = "#include \"t.h\"\nint m() { return old::call((char)1); }\n";
    let (list, text) = listed("zz-785-instance", main, &files, &[]);
    assert_eq!(get_u64(&list, "owned"), get_u64(&list, "proposed"), "{text}");
    for item in rows(&list, "items") {
        for entity in rows(item, "entities") {
            assert_ne!(get_str(entity, "side"), Some("stays"), "{text}");
        }
    }
}

/// The brief asks for the header in the text: the items by class and the four
/// counts of who decided are not there.
#[test]
fn zz_the_text_has_the_header_of_the_list() {
    let neu = "#pragma once\nnamespace neu { struct T {}; }\n";
    let t = "#pragma once\n#include \"dep/neu.h\"\nnamespace old { struct T {}; }\n";
    let files = [("dep/neu.h", neu), ("t.h", t)];
    let main = "#include \"t.h\"\nint m() { return 1; }\n";
    let (_, text) = listed("zz-785-header", main, &files, &[]);
    let header = text.split("\n\n").next().unwrap();
    for word in ["spelling", "proof", "not_decided", "decided_by_records"] {
        assert!(header.contains(word) || header.contains(&word.replace('_', " ")), "{header}");
    }
}

/// A later run that ends early leaves the list of the run before it, although
/// each run with `--rounds-dir` is to remove it first.
#[test]
fn zz_a_run_that_fails_early_leaves_no_list() {
    let neu = "#pragma once\nnamespace neu { struct T {}; }\n";
    let t = "#pragma once\n#include \"dep/neu.h\"\nnamespace old { struct T {}; }\n";
    let root = test_root("zz-785-stale");
    let rounds = root.join("rounds");
    let options = [
        "--judged-control",
        "--closed-world",
        "--from",
        "old",
        "--to",
        "neu",
        "--rounds-dir",
        rounds.to_str().unwrap(),
    ];
    let files = [("dep/neu.h", neu), ("t.h", t)];
    let main = "#include \"t.h\"\nint m() { return 1; }\n";
    let parse = (&options[..], "c++17");
    run_to_end(&root, "40", main, "", &files, parse, |_| {});
    assert!(rounds.join("conflicts.json").exists());
    let (code, out) =
        super::wp438_judge::run_text(&root, "40", main, "no such line\n", &files, parse, |_| {});
    assert_ne!(code, 0, "{out}");
    assert!(!rounds.join("conflicts.json").exists(), "{out}");
}

/// Twenty readers, each with its own colliding entity behind one pasted name:
/// twenty causes in one item, and the text counts 4 hidden entities where the
/// list has 12 (4 listed and `entities_omitted` 8).
#[test]
fn zz_the_text_counts_all_that_it_does_not_show() {
    let neu: String = (0..20).map(|i| format!("struct T{i} {{}}; ")).collect();
    let neu = format!("#pragma once\nnamespace neu {{ {neu}}}\n");
    let t = "#pragma once\n#include \"dep/neu.h\"\n#define CAT2(a, b) a##b\n\
             #define CAT(a, b) CAT2(a, b)\nnamespace old { struct CAT(T, SUF) {}; }\n";
    let users: Vec<_> = (1..20)
        .map(|i| (format!("a{i:02}.cpp"), format!("#define SUF {i}\n#include \"t.h\"\n")))
        .collect();
    let mut files = vec![("dep/neu.h", &*neu), ("t.h", t)];
    files.extend(users.iter().map(|(name, text)| (&**name, &**text)));
    let main = "#define SUF 0\n#include \"t.h\"\nint main() {}\n";
    let (list, text) = listed("zz-785-more", main, &files, &[]);
    let item = &rows(&list, "items")[0];
    let listed = rows(item, "entities").len() as u64;
    let all = listed + get_u64(item, "entities_omitted").unwrap();
    let shown = text.matches(": moves").count() as u64;
    let more = text.lines().find_map(|line| line.trim().strip_prefix("and "));
    let more: u64 = more.unwrap().trim_end_matches(" more").parse().unwrap();
    assert_eq!(shown + more, all, "{text}");
}

/// Green at the head, and the test that holds "one of the two is not a mover".
/// The call of `g` goes from one mover to the other, because the type of its
/// argument changes with the capture of `pick`: a gap, not a conflict.
#[test]
fn zz_a_name_that_goes_from_one_mover_to_another_is_a_gap() {
    let neu = "#pragma once\nnamespace neu { inline long pick(char) { return 1; } }\n";
    let t = "#pragma once\n#include \"dep/neu.h\"\n\
             namespace old { inline int pick(unsigned char) { return 2; }\n\
             inline int g(int) { return 3; } inline int g(long) { return 4; } }\n";
    let files = [("dep/neu.h", neu), ("t.h", t)];
    let main = "#include \"t.h\"\nint a() { char c = 0; return old::g(old::pick(c)); }\n";
    let (list, text) = listed("zz-785-movers", main, &files, &[]);
    let mut labels: Vec<_> =
        rows(&list, "items").iter().filter_map(|item| get_str(item, "label")).collect();
    labels.sort_unstable();
    assert_eq!(labels, ["conflict", "gap"], "{text}");
}

/// Green at the head, and the test that holds "a reader that did not parse has
/// only its errors".
#[test]
fn zz_what_an_unparsed_reader_finds_behind_its_error_is_no_item() {
    let neu = "#pragma once\nnamespace neu { inline int pick(char) { return 1; } struct T {}; }\n";
    let t = "#pragma once\n#include \"dep/neu.h\"\n\
             namespace old { inline int pick(unsigned char) { return 2; } }\n";
    let files = [("dep/neu.h", neu), ("t.h", t)];
    let main = "#include \"t.h\"\nint a() { char c = 0; return old::pick(c); }\n\
                namespace old { struct T {}; }\n";
    let (list, text) = listed("zz-785-unparsed", main, &files, &[]);
    let classes: Vec<_> =
        rows(&list, "items").iter().filter_map(|item| get_str(item, "class")).collect();
    assert_eq!(classes, ["spelling"], "{text}");
}

/// Green at the head, and the test that holds the two bounds of an item: five
/// readers by name, and twelve entities that are not subjects.
#[test]
fn zz_an_item_names_five_readers_and_twelve_entities_around() {
    let neu: String = (0..20).map(|i| format!("struct T{i} {{}}; ")).collect();
    let neu = format!("#pragma once\nnamespace neu {{ {neu}}}\n");
    let t = "#pragma once\n#include \"dep/neu.h\"\n#define CAT2(a, b) a##b\n\
             #define CAT(a, b) CAT2(a, b)\nnamespace old { struct CAT(T, SUF) {}; }\n";
    let users: Vec<_> = (1..20)
        .map(|i| (format!("a{i:02}.cpp"), format!("#define SUF {i}\n#include \"t.h\"\n")))
        .collect();
    let mut files = vec![("dep/neu.h", &*neu), ("t.h", t)];
    files.extend(users.iter().map(|(name, text)| (&**name, &**text)));
    let main = "#define SUF 0\n#include \"t.h\"\nint main() {}\n";
    let (list, text) = listed("zz-785-bounds", main, &files, &[]);
    let item = &rows(&list, "items")[0];
    let readers = get_field(item, "readers").unwrap();
    assert_eq!((get_u64(readers, "count"), rows(readers, "first").len()), (Some(20), 5), "{text}");
    let around = |e: &&Value| get_str(e, "role") != Some("subject");
    assert_eq!(rows(item, "entities").iter().filter(around).count(), 12, "{text}");
}

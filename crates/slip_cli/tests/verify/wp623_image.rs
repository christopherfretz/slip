//! WP-623, `spec/verify.md` §5.5. A unit whose post-image is its pre-image
//! is `unchanged`, whatever the digests can decide of it. For a tree and for
//! the identity image, both parses must have read and missed the same.

use super::*;

/// A unit that no digest decides: each comparison of it is a mismatch.
const UNDECIDED: &str = "static_assert([] { return 4; }() == 4);\n";
const NEW: &str = "inline int from() { return 50; }\n";

/// Units `a.cpp` and `b.cpp`, which begin with `a` and `b`. Each has an
/// undecided part. The post tree is a copy of these files and of `rest`.
fn image(name: &str, a: &str, b: &str, rest: &[(&str, &str)]) -> Fixture {
    let f = Fixture::new(&format!("wp623-{name}"));
    f.both("a.cpp", &format!("{a}{UNDECIDED}int a() {{ return 1; }}\n"));
    f.both("b.cpp", &format!("{b}{UNDECIDED}int b() {{ return 2; }}\n"));
    for (path, text) in rest {
        f.both(path, text);
    }
    f.db(&["a.cpp", "b.cpp"]);
    f
}

/// How many units are `unchanged`, and the main files of those that verify
/// does not accept, after `slip parse`, `edit` and `slip verify`.
fn judged(f: &Fixture, edit: impl FnOnce(&Fixture), extra: &[&str]) -> (u64, Vec<String>) {
    let plan = f.parse();
    edit(f);
    let (s, post) = (Fixture::text(&f.path("s")), Fixture::text(&f.path("post")));
    let mut args = vec!["--root", &s, "--post", &post];
    args.extend(extra);
    counted(f, &plan, &args)
}

fn counted(f: &Fixture, plan: &str, args: &[&str]) -> (u64, Vec<String>) {
    let (_, report) = f.verify_report(plan, args);
    let main = |r: &Value| str_at(r, "main").rsplit('/').next().unwrap().to_owned();
    let refused = get(&report, "not_verified").as_array().unwrap().iter().map(main).collect();
    (get(&report, "observers.unchanged").as_u64().unwrap(), refused)
}

const H: &str = "#pragma once\ninline int from() { return 1; }\n";

#[test]
fn wp623_every_unit_of_an_identical_image_is_unchanged() {
    let f = image("same", "#include \"h.h\"\n", "", &[("h.h", H)]);
    assert_eq!(judged(&f, |_| (), &[]), (2, vec![]));
    // The identity image: no tree is given.
    let plan = f.parse();
    assert_eq!(counted(&f, &plan, &["--round", "1"]), (2, vec![]));
    // The switch compares all of them.
    let both = vec!["a.cpp".to_owned(), "b.cpp".to_owned()];
    assert_eq!(counted(&f, &plan, &["--round", "2", "--compare-unchanged"]), (0, both));
}

#[test]
fn wp623_the_readers_of_an_edited_file_are_compared() {
    let f = image("edited", "#include \"h.h\"\n", "", &[("h.h", H)]);
    let edit = |f: &Fixture| drop(f.write("post/h.h", &H.replace("return 1", "return 2")));
    assert_eq!(judged(&f, edit, &[]), (1, vec!["a.cpp".to_owned()]));
}

/// `a.cpp` finds `h.h` in `two/`. The image adds one in `one/`, where the
/// search looks first. No file that `a.cpp` read is edited or removed.
#[test]
fn wp623_a_file_that_wins_an_include_is_an_edit() {
    let first = "#if __has_include(\"one/h.h\")\n#include \"one/h.h\"\n#else\n#include \"two/h.h\"\n#endif\n";
    for (name, a) in [("shadow", "#include \"h.h\"\n"), ("has-include", first)] {
        let f = image(name, a, "", &[("two/h.h", H), ("one/other.h", "")]);
        let dir = Fixture::text(&f.path("s"));
        let entry = |u: &str| {
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \
                 \"command\": \"clang++ -std=c++17 -Ione -Itwo -c {u}\"}}"
            )
        };
        f.write("cdb.json", &format!("[{}, {}]", entry("a.cpp"), entry("b.cpp")));
        let add = |f: &Fixture| drop(f.write("post/one/h.h", NEW));
        assert_eq!(judged(&f, add, &[]), (1, vec!["a.cpp".to_owned()]), "{name}");
    }
}

/// Only the answer of `__has_include` changes. The image adds a file that no
/// parse reads.
#[test]
fn wp623_an_answer_of_has_include_that_turns_is_an_edit() {
    let a = "#if __has_include(\"flag.h\")\nint from() { return 50; }\n#else\n\
             int from() { return 7; }\n#endif\n";
    let f = image("probe", a, "", &[]);
    let add = |f: &Fixture| drop(f.write("post/flag.h", ""));
    assert_eq!(judged(&f, add, &[]), (1, vec!["a.cpp".to_owned()]));
}

/// The same for a file that no unit looks for.
#[test]
fn wp623_a_file_that_nobody_looks_for_is_no_edit() {
    let f = image("apart", "#include \"h.h\"\n", "", &[("h.h", H)]);
    let add = |f: &Fixture| drop(f.write("post/new.h", NEW));
    assert_eq!(judged(&f, add, &[]), (2, vec![]));
}

/// `a.cpp` reads `h.h` through a link, and the image edits `h.h`.
#[test]
fn wp623_a_file_edited_under_another_name_is_an_edit() {
    for (name, hard) in [("symbolic", false), ("hard", true)] {
        let f = image(name, "#include \"link.h\"\n", "", &[("h.h", H)]);
        for tree in ["s", "post"] {
            let (file, link) = (f.path(&format!("{tree}/h.h")), f.path(&format!("{tree}/link.h")));
            if hard {
                std::fs::hard_link(file, link).unwrap();
            } else {
                std::os::unix::fs::symlink("h.h", link).unwrap();
            }
        }
        // Written in place, so the link leads to the new bytes.
        let edit = |f: &Fixture| drop(f.write("post/h.h", &H.replace("return 1", "return 2")));
        assert_eq!(judged(&f, edit, &[]), (1, vec!["a.cpp".to_owned()]), "{name}");
    }
}

/// Every file has its bytes, but the link leads to another one, which
/// `a.cpp` reads too.
#[test]
fn wp623_a_link_that_leads_to_another_file_is_an_edit() {
    let a = "#include \"one.h\"\n#include \"two.h\"\n#include \"link.h\"\n";
    let text = |n: u32| format!("#ifdef TWICE\nconst int again = {n};\n#endif\n");
    let two = format!("{}#define TWICE\n", text(2));
    let f = image("retarget", a, "", &[("one.h", &text(1)), ("two.h", &two)]);
    for (tree, to) in [("s", "one.h"), ("post", "two.h")] {
        std::os::unix::fs::symlink(to, f.path(&format!("{tree}/link.h"))).unwrap();
    }
    assert_eq!(judged(&f, |_| (), &[]), (1, vec!["a.cpp".to_owned()]));
}

/// The map shard is of other bytes than the pre-image has now.
#[test]
fn wp623_a_map_shard_of_other_bytes_makes_nothing_unchanged() {
    let f = image("stale", "#include \"h.h\"\n", "", &[("h.h", H)]);
    let edit = |f: &Fixture| f.both("h.h", &H.replace("return 1", "return 2"));
    assert_eq!(judged(&f, edit, &[]), (1, vec!["a.cpp".to_owned()]));
}

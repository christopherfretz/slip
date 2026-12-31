//! The target of a namespace alias (WP-1036) or of a using-directive (WP-1045) that is written
//! relative to its block, in one pass that the digest judges. `spec/migrate.md` has the rules, in
//! the U3 and the U1 decision. Where no text is right for every reader of a directive, the run
//! publishes nothing and the list has each text with the readers that refused it.
use super::conflict_list::{at, items, readers, strings, what};
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_at};
use super::*;

/// Read-only, and stays.
const VEND: &str =
    "#pragma once\nnamespace legacy::vend { enum Id { real_id = 1, other_id = 2 }; }\n";
/// The same, with an alias of it that stays too.
const OTHER: &str = "#pragma once\nnamespace legacy::vend { enum Id { real_id = 1 }; }\n\
    namespace legacy { namespace other = vend; }\n";
/// Owned, and moves.
const INST: &str =
    "#pragma once\nnamespace legacy::proj::inst { enum Id { real_id = 1, other_id = 2 }; }\n";
const MAIN: &str = "#include \"u.h\"\nint b();\n\
    int main() { return legacy::proj::unit::h() == 1 && b() == 1 ? 0 : 1; }\n";
const B: &str = "#include \"u.h\"\nint b() { return legacy::proj::unit::h(); }\n";

/// The alias moves with its block and its namespace stays, so the target is written from the
/// root. Both readers are published, and the program returns what it did. A target that is
/// itself an alias which stays keeps its name: the judge is given the path of what holds it.
#[test]
fn wp1036_an_alias_of_a_relative_name_is_published() {
    for (standard, dep, target, written) in [
        ("c++20", VEND, "vend", "::legacy::vend"),
        ("c++23", VEND, "vend", "::legacy::vend"),
        ("c++23", OTHER, "other", "legacy::other"),
    ] {
        let header = format!(
            "#pragma once\n#include \"dep/vend.h\"\nnamespace legacy::proj::unit {{\n\
             namespace V = {target};\ninline int h() {{ return V::real_id; }}\n}}\n"
        );
        let files = [("dep/vend.h", dep), ("u.h", &*header), ("b.cpp", B)];
        let tag = format!("wp1036-alias-{target}-{standard}");
        let run = migrate_at(standard, &tag, MAIN, &files, "", ONE_PASS, None);
        assert_eq!((run.stop(), run.code), ("refusal_free", 0), "{tag}: {:?}", run.summary);
        let new = format!(
            "\n+namespace acme::proj::unit {{\n+namespace V = {written};\n inline int h() \
             {{ return V::real_id; }}\n"
        );
        assert!(run.patch.contains(&new), "{tag}: {}", run.patch);
        let image = moved(&header).replace(&format!("V = {target}"), &format!("V = {written}"));
        applied(&run, &tag, &[("u.h", image), ("b.cpp", moved(B)), ("m.cpp", moved(MAIN))]);
    }
}

/// The alias's target is itself an alias, read-only, of a namespace that moves. The target is
/// the new path of the namespace that it names, not of the one that holds that. The image is
/// published, and the program returns 0 before and after (`migrate_at` runs both).
#[test]
fn wp1036_an_alias_of_a_read_only_alias_names_the_moved_namespace() {
    let part = "#pragma once\nnamespace legacy::proj::inst { inline int part() { return 6; } }\n";
    let alias =
        "#pragma once\n#include \"part.h\"\nnamespace legacy::proj { namespace L = inst; }\n";
    let own = "#pragma once\n#include \"dep/al.h\"\n\
        namespace legacy::proj::inst { enum Id { real_id = 1 }; }\n";
    let unit = "#pragma once\n#include \"own.h\"\nnamespace legacy::proj::unit {\n\
        namespace V = L;\ninline int h() { return V::real_id; }\n}\n";
    let main = "#include \"u.h\"\nint main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }\n";
    let files = [("dep/part.h", part), ("dep/al.h", alias), ("own.h", own), ("u.h", unit)];
    let run = migrate_at("gnu++23", "wp1036-alias-of-alias", main, &files, "", ONE_PASS, None);
    assert_eq!((run.stop(), run.code), ("refusal_free", 0), "{:?}", run.summary);
    let new = "\n+namespace acme::proj::unit {\n+namespace V = ::acme::proj::inst;\n \
        inline int h() { return V::real_id; }\n";
    assert!(run.patch.contains(new), "{}", run.patch);
}

fn moved(text: &str) -> String {
    text.replace("legacy::proj::unit", "acme::proj::unit")
}

/// The patch applies to the sources, and gives the image that was built and run.
#[track_caller]
fn applied(run: &Run, tag: &str, files: &[(&str, String)]) {
    let src = run.root.join("src");
    let mut git = proc::tool("git");
    git.args(["apply", "-p0", "../final.patch"]).current_dir(&src);
    let out = git.env("GIT_CEILING_DIRECTORIES", &*run.root).output().unwrap();
    assert!(out.status.success(), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
    for (file, text) in files {
        assert_eq!(&fs::read_to_string(src.join(file)).unwrap(), text, "{tag}: {file}");
    }
}

/// A part of the namespace that moves, read-only.
const PART: &str =
    "#pragma once\nnamespace legacy::proj::inst { inline int part() { return 6; } }\n";
/// At file scope, the second found through the first.
const BOTH: &str = "using namespace legacy;\nusing namespace proj::inst;\n";

/// `u.h`, with `dep` before the directives of the file and those of the block.
fn header(dep: &str, before: &str, inside: &str) -> String {
    format!(
        "#pragma once\n#include \"{dep}\"\n{before}namespace legacy::proj::unit {{\n{inside}\
         inline int h() {{ return real_id; }}\n}}\n"
    )
}

/// The run publishes, and the directives of `u.h` are these. `h` returns `value`.
#[track_caller]
fn published(
    name: &str,
    dep: (&str, &str),
    (before, inside): (&str, &str),
    new: (&str, &str),
    value: &str,
) -> Run {
    let tag = format!("wp1045-{name}");
    let source = header("inst.h", before, inside);
    let b = format!("#include \"{}\"\n{B}", dep.0);
    let files = [("inst.h", INST), dep, ("u.h", &*source), ("b.cpp", &*b)];
    let run = migrate_at("c++23", &tag, MAIN, &files, "", ONE_PASS, None);
    assert_eq!((run.stop(), run.code), ("refusal_free", 0), "{tag}: {:?}", run.summary);
    let image = moved(&header("inst.h", new.0, new.1)).replace("real_id", value);
    applied(&run, &tag, &[("u.h", image), ("b.cpp", moved(&b)), ("m.cpp", moved(MAIN))]);
    run
}

/// Only `b.cpp` has the read-only part, so `m.cpp` cannot read the old name, and nothing of the
/// part is found through the directives. The new name alone is right for both.
#[test]
fn wp1036_a_directive_is_published_where_one_reader_has_a_part_that_stays() {
    let part = ("dep/part.h", PART);
    let new = "using namespace ::acme;\nusing namespace ::acme::proj::inst;\n";
    published("part-file", part, (BOTH, ""), (new, ""), "::acme::proj::inst::real_id");
    let inside = ("", "using namespace inst;\n");
    published("part-block", part, inside, ("", "using namespace ::acme::proj::inst;\n"), "real_id");
}

/// Only `b.cpp` has a part of the namespace under the new root already. No component of the name
/// is written twice, so the first image is right, and which of its parts the name finds is no
/// reason against it.
#[test]
fn wp1045_a_directive_is_published_where_one_reader_has_the_new_namespace() {
    let there = "#pragma once\nnamespace acme::proj::inst { inline int there() { return 6; } }\n";
    let new = "using namespace acme;\nusing namespace proj::inst;\n";
    let run = published("there", ("dep/there.h", there), (BOTH, ""), (new, ""), "real_id");
    let control = report(&run.summary).get("judged_control").unwrap();
    assert_eq!(get_u64(control, "judgments"), Some(1), "{control:?}");
}

/// Nothing is published, and one cause is at the directive in line 4 of `u.h`, for this reader.
/// Each text with what refused it, and the readers.
#[track_caller]
fn left(
    name: &str,
    dep: &[(&str, &str)],
    (before, inside): (&str, &str),
    b: &str,
    (class, kind, reader): (&str, &str, &str),
    forms: &[(&str, &[&str], &[&str])],
) {
    let source = header(dep[0].0, before, inside);
    let files = [dep, &[("u.h", &*source), ("b.cpp", b)]].concat();
    left_of(name, &files, (class, kind, reader), forms);
}

/// [`left`] of these files.
#[track_caller]
fn left_of(
    name: &str,
    files: &[(&str, &str)],
    (class, kind, reader): (&str, &str, &str),
    forms: &[(&str, &[&str], &[&str])],
) -> Value {
    let root = test_root(&format!("wp1045-{name}"));
    let rounds = root.join("rounds");
    let options = [ONE_PASS, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, "40", MAIN, "", files, (&options, "c++23"), |_| ());
    let stop = get_str(&summary, "stop_reason");
    assert_eq!((code, stop), (1, Some("conflicts")), "{name}: {said}");
    assert!(!root.join("final.patch").exists(), "{name}: {said}");
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    // What is not the directive is only what follows from it.
    let of = |item: &&Value| get_str(item, "after").is_none();
    let first: Vec<_> = items(&list).iter().filter(of).collect();
    let [item] = first[..] else { panic!("{name}: {list:?}") };
    assert_eq!(what(item)[..2], [class, kind], "{name}: {item:?}");
    assert_eq!(at(item), ("u.h", 4, 17), "{name}: {item:?}");
    let short = |of: &Value| -> Vec<String> {
        strings(of, "first").iter().map(|r| r.rsplit('/').next().unwrap().to_string()).collect()
    };
    assert_eq!(short(readers(item)), [reader], "{name}: {item:?}");
    let tried: Vec<_> = rows(item, "tried")
        .iter()
        .map(|t| (get_str(t, "spelling").unwrap(), strings(t, "refuted_by"), short(readers(t))))
        .collect();
    let forms: Vec<_> = forms
        .iter()
        .map(|(text, by, of)| (*text, by.to_vec(), of.iter().map(ToString::to_string).collect()))
        .collect();
    assert_eq!(tried, forms, "{name}");
    // What a person files with the owner of the tool names them too.
    let letter = get_str(item, "report");
    assert_eq!(letter.is_some(), class == "spelling", "{name}: {item:?}");
    let Some(letter) = letter else { return list };
    for (form, by, of) in &forms {
        let said = format!("\ntried: `{form}`, refuted by {} in ", by.join(", "));
        let line = letter.split_once(&said).unwrap_or_else(|| panic!("{name}: {letter}")).1;
        let line = line.lines().next().unwrap();
        let named: Vec<_> = line.split(", ").map(|r| r.rsplit('/').next().unwrap()).collect();
        assert_eq!(named, *of, "{name}: {letter}");
    }
    list
}

/// WP-1045: a use in the block of the directive is written from the root, so `b.cpp` accepts the
/// new name alone, and `m.cpp` refuses only the use. The directive is the cause all the same, and
/// the use comes after it. In the second program the part that stays hides a global function,
/// which `m.cpp` calls.
#[test]
fn wp1045_a_directive_in_a_block_is_an_item_where_its_use_is_refused() {
    let part = |name: &str, of: &str| {
        format!(
            "#pragma once\nnamespace legacy::proj::inst {{ inline int {name}({of}) {{ return 6; }} }}\n"
        )
    };
    let user = |name: &str| {
        format!(
            "#pragma once\n#include \"inst.h\"\nnamespace legacy::proj::unit {{\n\
             using namespace inst;\ninline int h() {{ return {name}(5L); }}\n}}\n"
        )
    };
    let own = "#pragma once\nnamespace legacy::proj::inst { inline int f(int) { return 1; } }\n";
    let global = "#pragma once\ninline int g(long) { return 1; }\n\
                  namespace legacy::proj::inst { inline int f(int) { return 1; } }\n";
    let b =
        "#include \"dep/part.h\"\n#include \"u.h\"\nint b() { return legacy::proj::unit::h(); }\n";
    let undeclared: &[_] = &["sema_no_member"];
    let forms: &[(_, &[_], &[_])] = &[
        ("::legacy::proj::inst; using namespace ::acme::proj::inst", undeclared, &["m.cpp"]),
        ("::acme::proj::inst", undeclared, &["m.cpp"]),
    ];
    for (name, inst, of) in [("f", own, "long"), ("g", global, "int")] {
        let (part, u) = (part(name, of), user(name));
        let files = [("inst.h", inst), ("dep/part.h", &*part), ("u.h", &*u), ("b.cpp", b)];
        let tag = format!("block-use-{name}");
        let list = left_of(&tag, &files, ("spelling", "sema_no_member", "m.cpp"), forms);
        let [directive, follower] = items(&list) else { panic!("{tag}: {list:?}") };
        let said = get_str(directive, "message").unwrap();
        let (_, by_digest) = said.split_once("the outcome digest alone accepts it, in ").unwrap();
        assert!(by_digest.ends_with("/b.cpp") && !by_digest.contains(", "), "{tag}: {said}");
        assert_eq!(at(follower).1, 5, "{tag}: {follower:?}");
        assert_eq!(get_str(follower, "after"), get_str(directive, "id"), "{tag}: {list:?}");
    }
}

/// `b.cpp` finds a name of the part that stays through the directive, so the new name alone is
/// wrong there, and the old one is wrong in `m.cpp`, which has no such part.
#[test]
fn wp1045_a_directive_is_an_item_where_a_reader_uses_the_part_that_stays() {
    let b = "#include \"dep/part.h\"\n#include \"u.h\"\n\
             int b() { return legacy::proj::unit::h() + part() - 6; }\n";
    let undeclared: &[_] = &["sema_undeclared_var_use"];
    left(
        "used",
        &[("inst.h", INST), ("dep/part.h", PART)],
        (BOTH, ""),
        b,
        ("spelling", "sema_no_member", "m.cpp"),
        &[
            (
                "::legacy::proj::inst; using namespace ::acme::proj::inst",
                &["sema_no_member"],
                &["m.cpp"],
            ),
            ("::acme::proj::inst", undeclared, &["b.cpp"]),
            ("proj::inst; using namespace ::acme::proj::inst", undeclared, &["b.cpp"]),
        ],
    );
}

/// The relative name is another namespace in each reader, so no one text is right for both: each
/// reader's own is refused by the other one. The nearer namespace is read-only, or owned and
/// moves with the block, where the text as written is right for `b.cpp`.
#[test]
fn wp1036_a_directive_is_left_where_two_readers_find_two_namespaces() {
    let near = "#pragma once\nnamespace legacy::proj::vend { enum N { real_id = 1 }; }\n";
    let unread: &[_] = &["parse_expected_namespace_name"];
    let far: (_, &[_], &[_]) = ("::legacy::vend", &["Added", "Removed"], &["b.cpp"]);
    let stays: &[(_, &[_], &[_])] = &[
        ("vend", unread, &["b.cpp", "m.cpp"]),
        ("::legacy::proj::vend", &["sema_no_member"], &["m.cpp"]),
        far,
    ];
    let moves = &[("vend", unread, &["m.cpp"][..]), far];
    for (name, file, forms) in
        [("near-read-only", "dep/near.h", stays), ("near-owned", "near.h", moves)]
    {
        left(
            name,
            &[("dep/vend.h", VEND), (file, near)],
            ("", "using namespace vend;\n"),
            &format!("#include \"{file}\"\n{B}"),
            ("proof", "using_directive", "b.cpp"),
            forms,
        );
    }
}

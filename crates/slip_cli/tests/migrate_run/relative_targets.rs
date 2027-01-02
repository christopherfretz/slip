//! The target of a namespace alias (WP-1036) or of a using-directive (WP-1045) that is written
//! relative to its block, in one pass that the digest judges. `spec/migrate.md` has the rules, in
//! the U3 and the U1 decision. Where no text is right for every reader of a directive, the run
//! publishes nothing and the list has each text with the readers that refused it.
use super::conflict_list::{at, items, readers, records, strings, what};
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

/// Nothing is published. The list of a run with these files.
#[track_caller]
fn list_of(name: &str, files: &[(&str, &str)]) -> Value {
    list_by(ONE_PASS, name, files)
}

/// [`list_of`] with another judge.
#[track_caller]
fn list_by(judge: &[&str], name: &str, files: &[(&str, &str)]) -> Value {
    let root = test_root(&format!("wp1045-{name}"));
    let rounds = root.join("rounds");
    let options = [judge, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, "40", MAIN, "", files, (&options, "c++23"), |_| ());
    let stop = get_str(&summary, "stop_reason");
    assert_eq!((code, stop), (1, Some("conflicts")), "{name}: {said}");
    assert!(!root.join("final.patch").exists(), "{name}: {said}");
    json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap()
}

/// The last file name of each of the first readers.
fn short(of: &Value) -> Vec<String> {
    strings(of, "first").iter().map(|r| r.rsplit('/').next().unwrap().to_string()).collect()
}

/// [`left`] of these files.
#[track_caller]
fn left_of(
    name: &str,
    files: &[(&str, &str)],
    (class, kind, reader): (&str, &str, &str),
    forms: &[(&str, &[&str], &[&str])],
) {
    let list = list_of(name, files);
    // What is not the directive is only what follows from it.
    let of = |item: &&Value| get_str(item, "after").is_none();
    let first: Vec<_> = items(&list).iter().filter(of).collect();
    let [item] = first[..] else { panic!("{name}: {list:?}") };
    // Where the digest refuses the reader, the finding is in its item (WP-1084).
    let of_digest = what(item)[1] == "digest_different";
    let named = |r: &&Value| get_str(r, "entity").unwrap().contains(&format!("<{kind} "));
    let of_records = records(item).iter().find(named);
    let found = if of_digest { of_records } else { Some(item) };
    let found = found.unwrap_or_else(|| panic!("{name}: {item:?}"));
    let found_kind = if of_digest { kind } else { what(item)[1] };
    assert_eq!([what(item)[0], found_kind], [class, kind], "{name}: {item:?}");
    assert_eq!(at(found), ("u.h", 4, 17), "{name}: {item:?}");
    assert_eq!(short(readers(item)), [reader], "{name}: {item:?}");
    let mut tried: Vec<_> = rows(item, "tried")
        .iter()
        .map(|t| (get_str(t, "spelling").unwrap(), strings(t, "refuted_by"), short(readers(t))))
        .collect();
    let forms: Vec<_> = forms
        .iter()
        .map(|(text, by, of)| (*text, by.to_vec(), of.iter().map(ToString::to_string).collect()))
        .collect();
    // An item of the digest also has those of the name that the directive brings, where another
    // of its records is.
    let others = tried.split_off(forms.len().min(tried.len()));
    let of_name = |(form, ..): &(&str, _, _)| of_digest && form.ends_with("::real_id");
    assert!(others.iter().all(of_name), "{name}: {others:?}");
    assert_eq!(tried, forms, "{name}");
    // What a person files with the owner of the tool names them too.
    let letter = get_str(item, "report");
    assert_eq!(letter.is_some(), class == "spelling", "{name}: {item:?}");
    let Some(letter) = letter else { return };
    for (form, by, of) in &forms {
        let said = format!("\ntried: `{form}`, refuted by {} in ", by.join(", "));
        let line = letter.split_once(&said).unwrap_or_else(|| panic!("{name}: {letter}")).1;
        let line = line.lines().next().unwrap();
        let named: Vec<_> = line.split(", ").map(|r| r.rsplit('/').next().unwrap()).collect();
        assert_eq!(named, *of, "{name}: {letter}");
    }
}

/// `inst` moves but for the read-only `part`, which only `b.cpp` has. `u.h` uses a function of
/// that part. The list has one item, at this line of `u.h`, and it is of `m.cpp` alone.
#[track_caller]
fn named_at_the_use(tag: &str, (inst, part): (&str, &str), u: &str, line: u64) {
    let b = format!("#include \"dep/part.h\"\n{B}");
    let list = list_of(tag, &[("inst.h", inst), ("dep/part.h", part), ("u.h", u), ("b.cpp", &b)]);
    let [item] = items(&list) else { panic!("{tag}: {list:?}") };
    assert_eq!((at(item).0, at(item).1), ("u.h", line), "{tag}: {item:?}");
    assert_eq!(what(item)[..2], ["spelling", "sema_no_member"], "{tag}: {item:?}");
    assert_eq!(short(readers(item)), ["m.cpp"], "{tag}: {item:?}");
    assert_eq!(get_str(item, "after"), None, "{tag}: {item:?}");
}

const OWN: &str =
    "#pragma once\nnamespace legacy::proj::inst { inline int f(int) { return 1; } }\n";
const LONG: &str =
    "#pragma once\nnamespace legacy::proj::inst { inline int f(long) { return 6; } }\n";

/// A stated limit (WP-1045, section 4 of the spec): a use in the block of the directive is
/// written from the root, so `b.cpp` accepts the new name alone, and `m.cpp` does not parse at
/// the use. The use was found through the directive, but no record of the front end says so.
/// Without that evidence the list names the use and claims nothing of the directive. In the
/// second program the part that stays hides a global function, which `m.cpp` calls.
#[test]
fn limit_wp1045_a_block_scope_directive_whose_reader_does_not_parse_is_named_at_the_use() {
    let user = |name: &str| {
        format!(
            "#pragma once\n#include \"inst.h\"\nnamespace legacy::proj::unit {{\n\
             using namespace inst;\ninline int h() {{ return {name}(5L); }}\n}}\n"
        )
    };
    let global = "#pragma once\ninline int g(long) { return 1; }\n\
                  namespace legacy::proj::inst { inline int f(int) { return 1; } }\n";
    let hides = "#pragma once\nnamespace legacy::proj::inst { inline int g(int) { return 6; } }\n";
    named_at_the_use("block-use-f", (OWN, LONG), &user("f"), 5);
    named_at_the_use("block-use-g", (global, hides), &user("g"), 5);
}

/// `u.h` with a directive that `h1` needs, and then `later`.
fn unrelated(later: &str) -> String {
    format!(
        "#pragma once\n#include \"inst.h\"\nnamespace legacy::proj::unit {{\nusing namespace inst;\n\
         inline int h1() {{ return f(1); }}\n{later}}}\n"
    )
}

/// WP-1045: the refused name is written through its namespace, in the block of the directive.
/// It is not found through the directive, so the directive has no item.
#[test]
fn wp1045_a_qualified_use_in_the_block_is_no_item_of_the_directive() {
    let u = unrelated(
        "inline int k() { return inst::f(5L); }\ninline int h() { return h1() + k() - 1; }\n",
    );
    named_at_the_use("qualified", (OWN, LONG), &u, 6);
}

/// WP-1045: the same with the use in another namespace, after the block of the directive.
#[test]
fn wp1045_a_use_behind_the_block_is_no_item_of_the_directive() {
    let u = unrelated(
        "}\nnamespace legacy::proj::other {\ninline int k() { return inst::f(5L); }\n}\n\
         namespace legacy::proj::unit {\n\
         inline int h() { return h1() + legacy::proj::other::k() - 1; }\n",
    );
    named_at_the_use("behind", (OWN, LONG), &u, 8);
}

/// WP-1045: with the directives at file scope the use stays `f`, so `b.cpp` refuses the new name
/// alone, and the last image does not parse at the second directive. That refusal makes its item.
/// `b.cpp` refuses the first directive for its records alone: a directive has no binding answer
/// (section 2 of the spec), so nothing says `not_confirmed` of it.
/// Where the digest alone judges, the use in `b.cpp` finds `f(long)` in that image as it did. Its
/// digest is equal, so neither the name nor the rows of its directives are an item (WP-1128).
#[test]
fn wp1045_a_directive_at_file_scope_is_an_item_by_its_own_refusal() {
    let u = format!(
        "#pragma once\n#include \"inst.h\"\n{BOTH}namespace legacy::proj::unit {{\n\
         inline int h() {{ return f(5L); }}\n}}\n"
    );
    let b = format!("#include \"dep/part.h\"\n{B}");
    let files = [("inst.h", OWN), ("dep/part.h", LONG), ("u.h", &*u), ("b.cpp", &*b)];
    let found = |list: &Value| -> Vec<_> {
        let of = |item| {
            let readers = short(readers(item)).join(" ");
            (at(item).1, what(item)[1].to_owned(), readers, rows(item, "tried").len())
        };
        items(list).iter().map(of).collect()
    };
    let row = |line, kind: &str, reader: &str, tried| (line, kind.into(), reader.into(), tried);
    let expected = [
        row(4, "sema_no_member", "m.cpp", 3),
        row(6, "denotes_other", "b.cpp", 1),
        row(3, "using_directive", "b.cpp", 1),
    ];
    let first = ["--judged-control", "--outcome-digest", "first"];
    let list = list_by(&first, "file-use-first", &files);
    assert_eq!(found(&list), expected, "{list:?}");
    let first = &rows(&items(&list)[2], "tried")[0];
    assert_eq!(strings(first, "refuted_by"), ["Added", "Removed"], "{first:?}");

    let list = list_of("file-use", &files);
    assert_eq!(found(&list), expected[..1], "{list:?}");
    assert_eq!(get_u64(&list, "decided_by_digest_over_records"), Some(1), "{list:?}");
    // The reader is accepted, so no row of it is under something else.
    let under = get_field(&list, "rows_under_an_equal_digest").unwrap();
    assert_eq!(["readers", "rows"].map(|key| get_u64(under, key)), [Some(0), Some(0)]);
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
/// moves with the block, where the text as written is right for `b.cpp`. The
/// first image has the full name that a reader's plan writes (WP-1145). Beside the read-only one
/// both plans write one, so the text as written is not tried, and the list is of the image with
/// the first of the two.
#[test]
fn wp1036_a_directive_is_left_where_two_readers_find_two_namespaces() {
    let near = "#pragma once\nnamespace legacy::proj::vend { enum N { real_id = 1 }; }\n";
    let far: (_, &[_], &[_]) = ("::legacy::vend", &["Added", "Removed"], &["b.cpp"]);
    let stays: &[(_, &[_], &[_])] =
        &[("::legacy::proj::vend", &["sema_no_member"], &["m.cpp"]), far];
    let moves: &[(_, &[_], &[_])] =
        &[far, ("vend", &["parse_expected_namespace_name"], &["m.cpp"])];
    for (name, file, found, forms) in [
        ("near-read-only", "dep/near.h", ("spelling", "sema_no_member", "m.cpp"), stays),
        ("near-owned", "near.h", ("proof", "using_directive", "b.cpp"), moves),
    ] {
        left(
            name,
            &[("dep/vend.h", VEND), (file, near)],
            ("", "using namespace vend;\n"),
            &format!("#include \"{file}\"\n{B}"),
            found,
            forms,
        );
    }
}

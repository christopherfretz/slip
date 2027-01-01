//! WP-1076 (`spec/landed/migrate/WP-1076.md`). `using namespace OLD;` in a block, where all of
//! OLD that the reader sees moves. The directive has a row like one at file scope, so the forms
//! of WP-1045 go to the judge: the new name alone is right. One that a macro writes has none.
use super::conflict_list::{at, items, readers, strings, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::*;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];
const KIT: &str = "#pragma once
namespace legacy { namespace tools { namespace kit { inline int grade() { return 4; } } } }
";
/// What the block of each program does. It is 0.
const BLOCK: &str = "  using namespace legacy;
  namespace K = tools::kit;
  return K::grade() - 4;
";

/// [`published_within`] the limit of three judgments.
#[track_caller]
fn published(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    policy: &str,
    ends: (u64, usize),
    new: &[&str],
) -> Run {
    published_within("3", tag, main, files, policy, ends, new)
}

/// Published after so many judgments, with so many stayers. The program returns 0 from the
/// sources and from the image, and these are all the new lines of the files but `kit.h`.
#[track_caller]
fn published_within(
    limit: &str,
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    policy: &str,
    (judgments, stayers): (u64, usize),
    new: &[&str],
) -> Run {
    let tag = format!("wp1076-{tag}");
    let files = [&[("kit.h", KIT)], files].concat();
    let run = migrate_limited(limit, &["-std=c++23"], &tag, main, &files, policy, &OPTIONS);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    assert_eq!(run.side("stayers").len(), stayers, "{tag}: {:?}", run.summary);
    let control = report(&run.summary).get("judged_control").unwrap();
    assert_eq!(get_u64(control, "judgments"), Some(judgments), "{tag}: {control:?}");
    same_value("c++23", &run.root, &run.summary, 0);
    let added = run.patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++"));
    let added: Vec<_> = added.map(|l| &l[1..]).filter(|l| !l.contains("grade() {")).collect();
    assert_eq!(added, new, "{tag}: {}", run.patch);
    run
}

/// [`refused_within`] the limit of three judgments.
#[track_caller]
fn refused(tag: &str, main: &str, files: &[(&str, &str)], ends: [u64; 2]) -> Value {
    refused_within("3", tag, main, files, ends)
}

/// Nothing is published. The list, after so many judgments. In the last image so many readers that
/// parse have another outcome digest.
#[track_caller]
fn refused_within(
    limit: &str,
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    ends: [u64; 2],
) -> Value {
    let root = test_root(&format!("wp1076-{tag}"));
    let rounds = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let files = [&[("kit.h", KIT)], files].concat();
    let (code, said, summary) =
        run_to_end(&root, limit, main, "", &files, (&options, "c++23"), |_| ());
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    same_value("c++23", &root, &summary, 0);
    let control = report(&summary).get("judged_control").unwrap();
    let table = get_field(&summary, "digest_table").unwrap();
    let different = get_u64(table.get("refused").unwrap(), "different");
    let ended = [get_u64(control, "judgments"), different];
    assert_eq!(ended, ends.map(Some), "{tag}: {control:?} {table:?}");
    json::parse(file(&root, "conflicts.json").as_bytes()).unwrap()
}

/// `main` with this block, which includes `header`.
fn main_of(header: &str, block: &str) -> String {
    format!("#include \"{header}\"\nint main() {{\n{block}}}\n")
}

/// The new lines of [`BLOCK`].
const NEW: [&str; 2] = ["  using namespace ::acme;", "  namespace K = ::acme::tools::kit;"];

/// The program: no part of `legacy` is left in the image. The first image keeps the directive,
/// which is an error there, and the second has the new name.
#[test]
fn wp1076_a_block_directive_of_a_root_that_moves_whole_has_the_new_name() {
    published("whole", &main_of("kit.h", BLOCK), &[], "", (2, 0), &NEW);
}

/// A part of `legacy` that stays is declared before the block, so the directive can stay too.
#[test]
fn wp1076_a_block_directive_is_kept_where_a_part_of_the_root_stays() {
    let vend = "#pragma once\nnamespace legacy { inline int vend() { return 5; } }\n";
    let main = "#include \"kit.h\"\n#include \"dep/vend.h\"\nint main() {\n  \
                using namespace legacy;\n  namespace K = tools::kit;\n  \
                return K::grade() + legacy::vend() - 9;\n}\n";
    let kept = published("kept", main, &[("dep/vend.h", vend)], "", (1, 1), &NEW[1..]);
    assert!(!kept.patch.contains("-  using namespace"), "{}", kept.patch);
}

/// At file scope the plan itself writes the new name.
#[test]
fn wp1076_a_file_scope_directive_is_written_by_the_plan() {
    let main = "#include \"kit.h\"\nusing namespace legacy;\nint main() {\n  \
                namespace K = tools::kit;\n  return K::grade() - 4;\n}\n";
    published("file-scope", main, &[], "", (1, 0), &["using namespace acme;"]);
}

/// The directive names a namespace inside the root. A mover is found through it, so the plan
/// writes it.
#[test]
fn wp1076_a_block_directive_of_a_nested_namespace_is_written_by_the_plan() {
    let block = "  using namespace legacy::tools;\n  return kit::grade() - 4;\n";
    let new = ["  using namespace acme::tools;"];
    published("nested", &main_of("kit.h", block), &[], "", (1, 0), &new);
}

/// The same block in each of the other bodies.
#[test]
fn wp1076_a_block_directive_in_a_member_function_has_the_new_name() {
    let main = format!(
        "#include \"kit.h\"\nstruct Desk {{ int mark() {{\n{BLOCK}}} }};\n\
         int main() {{ return Desk().mark(); }}\n"
    );
    published("member", &main, &[], "", (2, 0), &NEW);
}

#[test]
fn wp1076_a_block_directive_in_a_lambda_has_the_new_name() {
    let main = format!(
        "#include \"kit.h\"\nint main() {{\n  auto mark = [] {{\n{BLOCK}  }};\n  \
         return mark();\n}}\n"
    );
    published("lambda", &main, &[], "", (2, 0), &NEW);
}

#[test]
fn wp1076_a_block_directive_in_a_function_template_has_the_new_name() {
    let block = BLOCK.replace("- 4", "- by");
    let main = format!(
        "#include \"kit.h\"\ntemplate <class T> int mark(T by) {{\n{block}}}\n\
         int main() {{ return mark(4); }}\n"
    );
    published("template", &main, &[], "", (2, 0), &NEW);
}

/// The holders have no linkage: a function of an unnamed namespace, and a variable whose type is a
/// closure. The file is in the key of each.
#[test]
fn wp1076_a_block_directive_of_a_holder_without_linkage_has_the_new_name() {
    let main = format!(
        "#include \"kit.h\"\nnamespace {{ int mark() {{\n{BLOCK}}} }}\nauto also = [] {{\n{BLOCK}}};\n\
         int main() {{ return mark() + also(); }}\n"
    );
    published("no-linkage", &main, &[], "", (2, 0), &[NEW, NEW].concat());
}

/// Two directives of one block. The plan writes the second, the judge finds the first.
#[test]
fn wp1076_two_directives_of_one_block_have_the_new_names() {
    let block = "  using namespace legacy;\n  using namespace legacy::tools;\n  \
                 namespace K = kit;\n  return K::grade() - 4;\n";
    let new = ["  using namespace ::acme;", "  using namespace acme::tools;"];
    published("two", &main_of("kit.h", block), &[], "", (2, 0), &new);
}

/// Equal directives of two blocks of one function have one key and two places.
#[test]
fn wp1076_equal_directives_of_two_blocks_are_two_places() {
    let main = "#include \"kit.h\"\nint main() {\n  int n = 0;\n  \
                { using namespace legacy; n += tools::kit::grade(); }\n  \
                { using namespace legacy; n -= tools::kit::grade(); }\n  return n;\n}\n";
    let new = [
        "  { using namespace ::acme; n += ::acme::tools::kit::grade(); }",
        "  { using namespace ::acme; n -= ::acme::tools::kit::grade(); }",
    ];
    published("two-blocks", main, &[], "", (2, 0), &new);
}

const USE: &str = "#include \"use.h\"\nint other();\nint main() { return mark() + other(); }\n";

/// The function is in a header that two sources read: one place, and both readers accept it.
#[test]
fn wp1076_a_block_directive_in_a_header_has_one_text_for_its_readers() {
    let used = format!("#pragma once\n#include \"kit.h\"\ninline int mark() {{\n{BLOCK}}}\n");
    let other = "#include \"use.h\"\nint other() { return mark(); }\n";
    let files = [("use.h", &*used), ("other.cpp", other)];
    let run = published("header", USE, &files, "", (2, 0), &NEW);
    assert!(run.held_back_by().is_empty(), "{:?}", run.summary);
}

/// One item of the list: its class and kind, its file, line and column, and for each text that was
/// tried there what refuted it and in how many readers.
type Found<'a> = ([&'a str; 2], (&'a str, u64, u64), Vec<(&'a str, Vec<&'a str>, u64)>);

fn found(list: &Value) -> Vec<Found<'_>> {
    let tried = |t| {
        let count = get_u64(readers(t), "count").unwrap();
        (get_str(t, "spelling").unwrap(), strings(t, "refuted_by"), count)
    };
    let of = |item| {
        let [class, kind, ..] = what(item);
        ([class, kind], at(item), rows(item, "tried").iter().map(tried).collect())
    };
    items(list).iter().map(of).collect()
}

const NO_NAMESPACE: [&str; 2] = ["spelling", "parse_expected_namespace_name"];

/// Through the new name the call finds `acme::pick(int)`, a better match than `pick(long)`, so the
/// program would return another value. The digest refuses the image. Its item is at the function,
/// and has what the records find: the body that differs, and the call.
#[test]
fn wp1076_a_new_name_through_which_a_call_finds_another_function_is_refused() {
    let there = "#pragma once\nnamespace acme { inline int pick(int) { return 9; } }\n";
    let main = "#include \"kit.h\"\n#include \"dep/there.h\"\n\
                inline int pick(long) { return 1; }\nint main() {\n  using namespace legacy;\n  \
                namespace K = tools::kit;\n  return K::grade() - 5 + pick(1);\n}\n";
    let list = refused("other", main, &[("dep/there.h", there)], [2, 1]);
    let tried = vec![("pick", vec!["binding", "denotes_other"], 1)];
    let expected = [(["proof", "digest_different"], ("m.cpp", 4, 5), tried)];
    assert_eq!(found(&list), expected, "{list:?}");
}

/// A macro writes the directive, whole or in part. It has no row, so no form is tried.
#[test]
fn wp1076_a_block_directive_that_a_macro_writes_has_no_row() {
    let written = [
        ("macro-whole", "#define OPEN using namespace legacy;", "OPEN", (2, 30)),
        ("macro-part", "#define OPEN using namespace", "OPEN legacy;", (4, 8)),
    ];
    for (tag, define, open, (line, column)) in written {
        let block = BLOCK.replace("using namespace legacy;", open);
        let main = format!("#include \"kit.h\"\n{define}\nint main() {{\n{block}}}\n");
        let list = refused(tag, &main, &[], [1, 0]);
        assert_eq!(found(&list), [(NO_NAMESPACE, ("m.cpp", line, column), vec![])], "{list:?}");
    }
}

/// `keep` stays by policy and `kit` moves. The plan keeps the directive and writes the use in
/// full, so no second directive is needed.
#[test]
fn wp1076_a_block_directive_of_a_namespace_that_is_divided_is_kept() {
    let tools =
        "#pragma once\nnamespace legacy { namespace tools { inline int keep() { return 3; } } }\n";
    let main = "#include \"kit.h\"\n#include \"tools.h\"\nint main() {\n  \
                using namespace legacy;\n  namespace K = tools::kit;\n  \
                return K::grade() + tools::keep() - 7;\n}\n";
    let policy = "stay legacy::tools::keep\n";
    let run = published("divided", main, &[("tools.h", tools)], policy, (1, 1), &NEW[1..]);
    assert!(!run.patch.contains("-  using namespace"), "{}", run.patch);
}

/// `keep` stays and `grade` moves, and read-only macros use both through the directive. Only the
/// old name with the new one after it would do. The plan does not write that in a block, where it
/// adds a statement that the front end's digest reads as another body. The error is at the use.
#[test]
fn limit_wp1076_a_block_directive_that_needs_both_names_is_an_item_at_the_use() {
    let both = "#pragma once\nnamespace legacy { namespace tools { inline int keep() { return 3; } } }\n\
                #define KEEP() keep()\n#define GRADE() grade()\n";
    let own =
        "#pragma once\nnamespace legacy { namespace tools { inline int grade() { return 4; } } }\n";
    let main = "#include \"own.h\"\n#include \"dep/both.h\"\nint main() {\n  \
                using namespace legacy::tools;\n  return GRADE() + KEEP() - 7;\n}\n";
    let list = refused("both", main, &[("dep/both.h", both), ("own.h", own)], [1, 0]);
    let undeclared = ["spelling", "sema_undeclared_var_use"];
    assert_eq!(found(&list), [(undeclared, ("both.h", 4, 17), vec![])], "{list:?}");
}

/// Two readers of one header need two texts. `m.cpp` sees no part of `legacy` that stays and
/// `other.cpp` finds `keep(int)` in one, through a macro. The new name alone loses `other.cpp`,
/// which then finds `keep(long)`. Both names are judged too: `m.cpp` cannot read the old one, and
/// in `other.cpp`, where the text is right, the second directive makes the body another one.
#[test]
fn wp1076_a_block_directive_whose_readers_need_two_texts_is_an_item_with_its_forms() {
    let more = "#pragma once\nnamespace legacy { inline int keep(int) { return 3; } }\n";
    let used = "#pragma once\n#include \"kit.h\"\n#include \"dep/keep.h\"\n\
                inline int keep(long) { return 1; }\nstatic inline int mark() {\n  \
                using namespace legacy;\n  namespace K = tools::kit;\n  \
                return K::grade() + KEEP(1);\n}\n";
    let main = "#include \"use.h\"\nint other();\nint main() { return mark() - 5 + other(); }\n";
    let other = "#include \"dep/more.h\"\n#include \"use.h\"\nint other() { return mark() - 7; }\n";
    let files = [
        ("dep/keep.h", "#pragma once\n#define KEEP(n) keep(n)\n"),
        ("dep/more.h", more),
        ("use.h", used),
        ("other.cpp", other),
    ];
    let list = refused("readers", main, &files, [3, 0]);
    let tried = vec![
        ("legacy", vec![NO_NAMESPACE[1]], 1),
        ("::legacy; using namespace ::acme", vec!["Changed", NO_NAMESPACE[1]], 2),
        ("::acme", vec!["Changed"], 1),
    ];
    assert_eq!(found(&list), [(NO_NAMESPACE, ("use.h", 6, 19), tried)], "{list:?}");
}

/// The destination has a class template `Box` too, in a file that no run edits.
const THERE: (&str, &str) = (
    "dep/there.h",
    "#pragma once\nnamespace acme { template<class T> struct Box { static constexpr int v = 9; }; }\n",
);
/// The mover is declared directly in `legacy`, so the plan writes the directive.
const FLAT: (&str, &str) =
    ("kit.h", "#pragma once\nnamespace legacy { inline int grade() { return 4; } }\n");
const TAKES_A_TEMPLATE: &str =
    "template<template<class> class C> struct Use { static constexpr int v = C<int>::v; };\n";

/// A program with a class template `Box` of its own in the global namespace, and then `rest`.
fn with_a_box(rest: &str) -> String {
    format!(
        "#include \"kit.h\"\n#include \"dep/there.h\"\n\
         template<class T> struct Box {{ static constexpr int v = 1; }};\n{rest}"
    )
}

/// `main` with the directive and the alias of [`BLOCK`], and these lines after them.
fn block_with(lines: &str) -> String {
    format!("int main() {{\n  using namespace legacy;\n  namespace K = tools::kit;\n{lines}}}\n")
}

/// The judge writes the new name in the directive of the block. Then the unqualified `Box` at
/// `place` is an error in the image, and nothing is published. The step to `::Box` comes only in
/// the first half of the judgments, which the directive has used up at a limit of 3 or 4. With
/// more of them the line is `line` and the image is right. With the global template named `Crate`
/// the program is published as it was.
#[track_caller]
fn ambiguous_in_a_block(tag: &str, rest: &str, place: (&str, u64, u64), line: &str) {
    let main = with_a_box(rest);
    for limit in ["3", "4"] {
        let list = refused_within(limit, &format!("{tag}-{limit}"), &main, &[THERE], [2, 0]);
        let ambiguous = "sema_ambiguous_reference";
        let tried = vec![("Box", vec![ambiguous], 1)];
        assert_eq!(found(&list), [(["spelling", ambiguous], place, tried)], "{tag}: {list:?}");
    }
    let new = [NEW[0], NEW[1], line];
    published_within("5", &format!("{tag}-5"), &main, &[THERE], "", (3, 0), &new);
    let crate_ = main.replace("Box", "Crate");
    published(&format!("{tag}-crate"), &crate_, &[THERE], "", (2, 0), &NEW);
}

/// The image `struct D : Box<int>` beside `using namespace ::acme;` is built by no compiler.
#[test]
fn wp1076_a_template_name_the_new_namespace_also_has_in_a_base_clause() {
    let rest = block_with("  struct D : Box<int> {};\n  return K::grade() + D::v - 5;\n");
    ambiguous_in_a_block("base", &rest, ("m.cpp", 7, 14), "  struct D : ::Box<int> {};");
}

#[test]
fn wp1076_a_template_name_the_new_namespace_also_has_as_a_template_argument() {
    let rest = block_with("  return K::grade() + Use<Box>::v - 5;\n");
    let rest = format!("{TAKES_A_TEMPLATE}{rest}");
    let line = "  return K::grade() + Use<::Box>::v - 5;";
    ambiguous_in_a_block("argument", &rest, ("m.cpp", 8, 27), line);
}

/// In an expression the name is written in full by the same step.
#[test]
fn wp1076_a_template_name_the_new_namespace_also_has_in_an_expression() {
    let rest = block_with("  return K::grade() + Box<int>::v - 5;\n");
    let line = "  return K::grade() + ::Box<int>::v - 5;";
    ambiguous_in_a_block("expression", &rest, ("m.cpp", 7, 23), line);
}

/// The plan itself writes the directive, so the first image has the error and there is a judgment
/// left for `::Box`: published, and right. With `Crate` the first image is.
#[track_caller]
fn ambiguous_beside_the_plan(tag: &str, rest: &str, new: [&str; 2]) {
    let main = with_a_box(rest);
    published(tag, &main, &[FLAT, THERE], "", (2, 0), &new);
    let crate_ = main.replace("Box", "Crate");
    published(&format!("{tag}-crate"), &crate_, &[FLAT, THERE], "", (1, 0), &new[..1]);
}

#[test]
fn wp1076_a_template_name_in_a_base_clause_at_file_scope_is_qualified() {
    let rest = "using namespace legacy;\nstruct D : Box<int> {};\n\
                int main() { return D::v + grade() - 5; }\n";
    let new = ["using namespace acme;", "struct D : ::Box<int> {};"];
    ambiguous_beside_the_plan("file-base", rest, new);
}

#[test]
fn wp1076_a_template_name_beside_a_block_directive_of_the_plan_is_qualified() {
    let rest = "int main() {\n  using namespace legacy;\n  struct D : Box<int> {};\n  \
                return D::v + grade() - 5;\n}\n";
    let new = ["  using namespace acme;", "  struct D : ::Box<int> {};"];
    ambiguous_beside_the_plan("flat-base", rest, new);
}

//! WP-1077 (`spec/landed/migrate/WP-1077.md`). A list is included inside the namespace
//! that moves, and each of its entries is a macro call that writes an unnamed namespace.
//! The name to edit is in the includer, so the text of the list needs no edit and moves
//! whole. Two rules of the plan held it: macro-written braces (`macro_body`), and an
//! opening that no edit writes. Now the image is made, and its digest judges each reader.
use super::conflict_list::{at, entities, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::*;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];
const LIST: (&str, &str) = ("prices.inc", "PRICE(tea, 1)\nPRICE(salt, 2)\n");
const POST: &str = "namespace prices { inline int table = 0; \
                    inline int post(int code) { table += code; return code; } }\n";
const ENTRY: &str = "namespace { int NAME##_price = prices::post(CODE); }";
const TEA: &str = "legacy::shop::(anonymous namespace)::tea_price";
const SALT: &str = "legacy::shop::(anonymous namespace)::salt_price";

/// `middle` in `legacy::shop`, after `prices`. The value is 0 if both entries were posted.
fn program(middle: &str) -> String {
    format!(
        "namespace legacy {{ namespace shop {{\n{POST}{middle}}} }}\n\
         int main() {{ return legacy::shop::prices::table == 3 ? 0 : 1; }}\n"
    )
}

/// The list between the definition of `PRICE` as `entry` and its `#undef`.
fn listed(entry: &str) -> String {
    format!("#define PRICE(NAME, CODE) {entry}\n#include \"prices.inc\"\n#undef PRICE\n")
}

/// The patch of [`program`] when all of it moves: the two lines of the includer.
fn both_names(middle: &str) -> String {
    let context: Vec<_> = middle.lines().chain(["} }"]).map(|line| format!(" {line}\n")).collect();
    let n = context.len() + 3;
    format!(
        "--- m.cpp\n+++ m.cpp\n@@ -1,{n} +1,{n} @@\n\
         -namespace legacy {{ namespace shop {{\n+namespace acme {{ namespace shop {{\n {POST}{}\
         -int main() {{ return legacy::shop::prices::table == 3 ? 0 : 1; }}\n\
         +int main() {{ return acme::shop::prices::table == 3 ? 0 : 1; }}\n",
        context.concat()
    )
}

/// The run ends with exit 0 and `stop`, `stayers` declarations stay, and the program has
/// the value 0 before and after, with each compiler.
fn ends(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    steps: &str,
    (stop, stayers): (&str, usize),
) -> Run {
    let tag = format!("wp1077-{tag}");
    let run = migrate_limited("3", &["-std=c++23"], &tag, main, files, steps, &OPTIONS);
    assert_eq!((run.code, run.stop()), (0, stop), "{tag}: {:?}", run.summary);
    assert_eq!(run.side("stayers").len(), stayers, "{tag}: {:?}", run.summary);
    same_value("c++23", &run.root, &run.summary, 0);
    run
}

/// All of the program moves, and only the includer is edited.
fn moves_whole(tag: &str, middle: &str, files: &[(&str, &str)]) {
    let run = ends(tag, &program(middle), files, "", ("refusal_free", 0));
    assert_eq!(run.patch, both_names(middle), "{tag}");
}

/// One item: what it is, where, and the start of what it says.
type Item = ([String; 4], (String, u64, u64), String);

/// The items of a run that publishes nothing, and the entities of each.
fn conflicts(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    steps: &str,
) -> Vec<(Item, Vec<String>)> {
    let root = test_root(&format!("wp1077-{tag}"));
    let rounds = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, "3", main, steps, files, (&options, "c++23"), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    same_value("c++23", &root, &summary, 0);
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    let row = |item: &Value| {
        let (path, line, column) = at(item);
        let message = get_str(item, "message").unwrap_or_default();
        let message = message.split(", at ").next().unwrap().to_owned();
        let names =
            entities(item).iter().map(|[name, _, side]| format!("{name}: {side}")).collect();
        ((what(item).map(str::to_owned), (path.to_owned(), line, column), message), names)
    };
    items(&list).iter().map(row).collect()
}

fn item(what: [&str; 4], at: (&str, u64, u64), message: &str) -> Item {
    (what.map(str::to_owned), (at.0.to_owned(), at.1, at.2), message.to_owned())
}

const NOT_WRITTEN: [&str; 4] = ["spelling", "opening_not_written", "gap", "refused"];

#[test]
fn wp1077_a_list_whose_macro_writes_the_braces_moves_with_its_includer() {
    moves_whole("program", &listed(ENTRY), &[LIST]);
}

#[test]
fn wp1077_the_braces_can_hold_a_directive() {
    let entry = "namespace { using namespace prices; int NAME##_price = post(CODE); }";
    moves_whole("directive", &listed(entry), &[LIST]);
}

#[test]
fn wp1077_the_braces_can_hold_an_assertion() {
    let entry = "namespace { static_assert(CODE > 0, \"positive\"); \
                 int NAME##_price = prices::post(CODE); }";
    moves_whole("assertion", &listed(entry), &[LIST]);
}

/// Control, with the patch it had. No entry writes a brace.
#[test]
fn wp1077_a_list_without_braces_has_the_patch_it_had() {
    moves_whole("no-braces", &listed("int NAME##_price = prices::post(CODE);"), &[LIST]);
}

/// Control, with the patch it had. The same calls are in the file that opens the root.
#[test]
fn wp1077_calls_in_the_includer_itself_have_the_patch_they_had() {
    let calls = format!("#define PRICE(NAME, CODE) {ENTRY}\n{}", LIST.1);
    moves_whole("no-list", &calls, &[]);
}

/// The braces are the text of the list. No refusal fired here, and the second rule alone
/// held the two entries: the front end was told that they stay, and it refuses a stay in
/// an unnamed namespace (`digest_unknown`, `StayInUnnamedNamespace`).
#[test]
fn wp1077_plain_braces_in_the_list_move_with_the_includer() {
    let list = "namespace { int tea_price = prices::post(1); }\n\
                namespace { int salt_price = prices::post(2); }\n";
    moves_whole("plain", "#include \"prices.inc\"\n", &[("prices.inc", list)]);
}

/// Control. A step keeps one entry. The includer's root cannot be cut inside the list, so
/// all of it stays, and there is no image in which a list is split.
#[test]
fn wp1077_a_stay_of_one_entry_leaves_the_list_whole() {
    let main = program(&listed(ENTRY));
    let run = ends("stay", &main, &[LIST], &format!("stay {TEA}\n"), ("base_verified", 4));
    assert_eq!(run.patch, "");
}

/// Control. A step keeps one of the two declarations of one entry, so its braces hold a
/// stayer and a mover (`Mixed`).
#[test]
fn wp1077_a_stay_inside_one_entry_is_no_split_either() {
    let entry = "namespace { int NAME##_price = prices::post(CODE); int NAME##_tax = 0; }";
    let main = program(&listed(entry));
    let run = ends("mixed", &main, &[LIST], &format!("stay {TEA}\n"), ("base_verified", 6));
    assert_eq!(run.patch, "");
}

/// The macro is in a read-only header.
#[test]
fn wp1077_the_macro_can_be_in_a_read_only_header() {
    let header = format!("#pragma once\n#define PRICE(NAME, CODE) {ENTRY}\n");
    let main = format!("#include \"dep/price.h\"\n{}", program("#include \"prices.inc\"\n"));
    let files = [("dep/price.h", &*header), LIST];
    let run = ends("read-only", &main, &files, "", ("refusal_free", 0));
    let edits: Vec<_> = run.patch.lines().filter(|l| l.starts_with(['+', '-'])).collect();
    assert_eq!(edits, ["--- m.cpp", "+++ m.cpp", FROM, TO, MAIN_FROM, MAIN_TO]);
}

const FROM: &str = "-namespace legacy { namespace shop {";
const TO: &str = "+namespace acme { namespace shop {";
const MAIN_FROM: &str = "-int main() { return legacy::shop::prices::table == 3 ? 0 : 1; }";
const MAIN_TO: &str = "+int main() { return acme::shop::prices::table == 3 ? 0 : 1; }";

/// Control, with the patches they had. A macro opens the root, or closes it, in the file
/// itself. The first is cut behind the macro, and the second stays.
#[test]
fn wp1077_a_root_that_a_macro_opens_or_closes_has_the_patch_it_had() {
    let rest = "namespace legacy { int two() { return 2; } }\n\
                int main() { return legacy::one() + legacy::two() - 3; }\n";
    let one = "int one() { return 1; }";
    let open = format!("#define OPEN namespace legacy {{\nOPEN\n{one}\n}}\n{rest}");
    let run = ends("open", &open, &[], "", ("refusal_free", 0));
    assert_eq!(run.patch, OPENED);
    let shut = format!("#define SHUT }}\nnamespace legacy {{\n{one}\nSHUT\n{rest}");
    let run = ends("shut", &shut, &[], "", ("refusal_free", 1));
    assert_eq!(run.patch, SHUT);
}

const OPENED: &str = "--- m.cpp
+++ m.cpp
@@ -1,6 +1,6 @@
 #define OPEN namespace legacy {
 OPEN
-int one() { return 1; }
+} namespace acme { int one() { return 1; }
 }
-namespace legacy { int two() { return 2; } }
-int main() { return legacy::one() + legacy::two() - 3; }
+namespace acme { int two() { return 2; } }
+int main() { return acme::one() + acme::two() - 3; }
";
const SHUT: &str = "--- m.cpp
+++ m.cpp
@@ -2,5 +2,5 @@
 namespace legacy {
 int one() { return 1; }
 SHUT
-namespace legacy { int two() { return 2; } }
-int main() { return legacy::one() + legacy::two() - 3; }
+namespace acme { int two() { return 2; } }
+int main() { return legacy::one() + acme::two() - 3; }
";

const PRICES_H: &str = "#pragma once
namespace legacy { namespace shop { namespace prices {
inline int table = 0; inline int post(int code) { table += code; return code; } } } }
";
const DIRECTIVE: &str = "namespace { using namespace prices; int NAME##_price = post(CODE); }";

/// A source that includes the list in `legacy::shop` and has `f` after it.
fn source(f: &str) -> String {
    let list = listed(DIRECTIVE);
    format!("#include \"prices.h\"\nnamespace legacy {{ namespace shop {{\n{list}{f}\n}} }}\n")
}

/// The first source of two. Its value is 0 if `of_b` returns 3 and `table` ends as `sum`.
fn first_of_two(sum: i32) -> String {
    source("int of_m() { return tea_price + salt_price; }")
        + "namespace legacy { namespace shop { int of_b(); } }\n"
        + &format!(
            "int main() {{ return legacy::shop::of_m() + legacy::shop::of_b()\n\
             \x20   + legacy::shop::prices::table - {}; }}\n",
            sum + 6
        )
}

/// Two sources include the list. Each is a reader of its own, and both are accepted.
#[test]
fn wp1077_a_list_of_two_sources_moves_under_both() {
    let b = source("int of_b() { return tea_price + salt_price; }");
    let files = [("prices.h", PRICES_H), LIST, ("b.cpp", &*b)];
    let run = ends("two", &first_of_two(6), &files, "", ("refusal_free", 0));
    let table = get_field(&run.summary, "digest_table").unwrap();
    let accepted = get_field(table, "accepted").unwrap();
    assert_eq!(get_u64(accepted, "equal"), Some(2), "{table:?}");
    assert_eq!(run.patch.matches(FROM).count(), 4, "{}", run.patch);
    assert_eq!(run.patch.matches(TO).count(), 4, "{}", run.patch);
    assert!(!run.patch.contains("prices.inc\n@@"), "{}", run.patch);
}

/// One includer's root is written and the other's is not: a step keeps `one`, which has
/// one declaration with `two`, so nothing can be cut out of that root. The list has no
/// row of its own. The row of the root in `b.cpp` has its entries, and holds them.
#[test]
fn wp1077_an_includer_whose_root_is_not_written_holds_the_list() {
    let b = source("int one = 1, two = 2;\nint of_b() { return tea_price + salt_price; }");
    let files = [("prices.h", PRICES_H), LIST, ("b.cpp", &*b)];
    let steps = "stay legacy::shop::one\n";
    let found = conflicts("held", &first_of_two(6), &files, steps);
    let [(of_b, names)] = &found[..] else { panic!("{found:?}") };
    assert_eq!(*of_b, item(NOT_WRITTEN, ("b.cpp", 2, 11), "stay_not_honoured"));
    for entry in [TEA, SALT] {
        assert!(names.contains(&format!("{entry}: stays")), "{names:?}");
    }
}

/// Control. Both sources include the list inside the root, but the macro of the second
/// writes another namespace. The two do not read one opening there, so it is refused as
/// it was, now with `include_split` alone.
#[test]
fn wp1077_a_list_that_two_sources_read_differently_is_refused() {
    let b = source("int of_b() { return own::tea_price + own::salt_price; }")
        .replace("CODE) namespace {", "CODE) namespace own {");
    let files = [("prices.h", PRICES_H), LIST, ("b.cpp", &*b)];
    let found = conflicts("differently", &first_of_two(6), &files, "");
    let found: Vec<_> = found.into_iter().map(|(item, _)| item).collect();
    let line = |n| item(NOT_WRITTEN, ("prices.inc", n, 1), "include_split");
    let of_b = item(NOT_WRITTEN, ("b.cpp", 2, 11), "stay_not_honoured");
    assert_eq!(found, [of_b, line(1), line(2)]);
}

/// Control. One source includes the list inside the root, and in the other its macro
/// writes a root of its own. The list has an opening to write there, and it is refused.
#[test]
fn wp1077_a_list_that_opens_the_root_for_one_source_is_refused() {
    let b = "#include \"prices.h\"
#define PRICE(NAME, CODE) namespace legacy { namespace shop { namespace { int NAME##_own = CODE; } } }
#include \"prices.inc\"
#undef PRICE
namespace legacy { namespace shop { int of_b() { return tea_own + salt_own; } } }
";
    let files = [("prices.h", PRICES_H), LIST, ("b.cpp", b)];
    let found = conflicts("both", &first_of_two(3), &files, "");
    let found: Vec<_> = found.into_iter().map(|(item, _)| item).collect();
    let unknown = format!(
        "the outcome digest is unknown: source: the front end refuses the move of the plan: \
         StayInUnnamedNamespace: `{TEA}`"
    );
    let refused = ["proof", "digest_unknown", "gap", "refused"];
    let line = |n| item(NOT_WRITTEN, ("prices.inc", n, 1), "include_split");
    assert_eq!(found, [item(refused, ("prices.inc", 1, 1), &unknown), line(1), line(2)]);
}

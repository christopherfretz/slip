//! WP-1088 (`spec/migrate.md` §2.2, `spec/landed/migrate/WP-1088.md`). The destination has
//! entities already, and an owned using-directive names the namespace that moves. The plan
//! used to keep each such directive, since a lookup could find a resident through the new
//! one. Where no part of the old root stays declared for a reader, that image does not
//! parse. There the first image now has the new directive, and the digest judges what a
//! resident changes. Where a reader shows the plan a part that stays, the directive is kept
//! as written, as before.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::report;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::*;

pub(super) const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];
pub(super) const RES: (&str, &str) =
    ("res.h", "#pragma once\nnamespace acme { struct Resident {}; }\n");
const LIB_H: (&str, &str) =
    ("lib.h", "#pragma once\nnamespace legacy { struct Widget { int n; }; int twice(int); }\n");
const LIB: (&str, &str) = (
    "lib.cpp",
    "#include \"lib.h\"
using namespace legacy;
int legacy::twice(int v) { Widget w{v}; return 2 * w.n; }
",
);
const USE: &str = "#include \"lib.h\"
#include \"res.h\"
using namespace legacy;
int main() { Widget w{1}; return twice(w.n) - 2; }
";

/// The first image is published, `stayers` declarations stay, and the program has the
/// value 0 before and after, with each compiler. Only one judgment is allowed.
pub(super) fn published(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    steps: &str,
    stayers: usize,
) -> Run {
    let tag = format!("wp1088-{tag}");
    let run = migrate_limited("1", &["-std=c++23"], &tag, main, files, steps, &OPTIONS);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    assert_eq!(judgments(&run.summary), 1, "{tag}: {:?}", run.summary);
    assert_eq!(run.side("stayers").len(), stayers, "{tag}: {:?}", run.summary);
    same_value("c++23", &run.root, &run.summary, 0);
    run
}

pub(super) fn judgments(summary: &Value) -> u64 {
    get_u64(report(summary).get("judged_control").unwrap(), "judgments").unwrap()
}

/// The lines that the patch writes in `path`, without their mark.
pub(super) fn written<'a>(run: &'a Run, path: &str) -> Vec<&'a str> {
    let from = run.patch.split("--- ").find(|part| part.starts_with(&format!("{path}\n")));
    let lines = from.unwrap_or_default().lines().skip(2);
    lines.filter_map(|line| line.strip_prefix('+')).collect()
}

/// Class, kind and label of an item, with its file and line.
pub(super) type Item = ([&'static str; 3], &'static str, u64);

/// Nothing is published after `judged` judgments of at most `rounds`, and the list is `want`.
pub(super) fn refused(
    tag: &str,
    files: &[(&str, &str)],
    main: &str,
    (rounds, judged): (&str, u64),
    want: &[Item],
) {
    let root = test_root(&format!("wp1088-{tag}-{rounds}"));
    let out = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", out.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, rounds, main, "", files, (&options, "c++23"), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    assert_eq!(judgments(&summary), judged, "{tag}: {summary:?}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    let of = |item| {
        let ([class, kind, label, _], (file, line, _)) = (what(item), at(item));
        ([class, kind, label], file, line)
    };
    let listed: Vec<_> = items(&list).iter().map(of).collect();
    assert_eq!(listed, want, "{tag}: {list:?}");
    same_value("c++23", &root, &summary, 0);
}

/// (1) Before, one judgment ended with `expected namespace name` at both directives.
#[test]
fn wp1088_the_first_image_has_the_new_directive_beside_a_resident() {
    let run = published("program", USE, &[RES, LIB_H, LIB], "", 0);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
}

/// (2) Control. The images with and without a resident are the same, and the one without
/// is what it was before.
#[test]
fn wp1088_an_empty_destination_gives_the_same_image() {
    let resident = published("resident", USE, &[RES, LIB_H, LIB], "", 0);
    let empty = published("empty", USE, &[("res.h", "#pragma once\n"), LIB_H, LIB], "", 0);
    assert_eq!(empty.patch, EMPTY);
    assert_eq!(resident.patch, empty.patch);
}

const EMPTY: &str = "--- lib.cpp
+++ lib.cpp
@@ -1,3 +1,3 @@
 #include \"lib.h\"
-using namespace legacy;
-int legacy::twice(int v) { Widget w{v}; return 2 * w.n; }
+using namespace acme;
+int acme::twice(int v) { Widget w{v}; return 2 * w.n; }
--- lib.h
+++ lib.h
@@ -1,2 +1,2 @@
 #pragma once
-namespace legacy { struct Widget { int n; }; int twice(int); }
+namespace acme { struct Widget { int n; }; int twice(int); }
--- m.cpp
+++ m.cpp
@@ -1,4 +1,4 @@
 #include \"lib.h\"
 #include \"res.h\"
-using namespace legacy;
+using namespace acme;
 int main() { Widget w{1}; return twice(w.n) - 2; }
";

/// (3) `Widget` stays, and both functions reach it through the directive. Beside a resident
/// the directive is kept as written, as before, and what moved is qualified.
#[test]
fn wp1088_a_directive_that_reaches_a_stayer_is_kept_beside_a_resident() {
    let run = published("stayer", USE, &[RES, LIB_H, LIB], "stay legacy::Widget\n", 1);
    let line = "int main() { Widget w{1}; return ::acme::twice(w.n) - 2; }";
    assert_eq!(written(&run, "m.cpp"), [line], "{}", run.patch);
    let line = "int acme::twice(int v) { ::legacy::Widget w{v}; return 2 * w.n; }";
    assert_eq!(written(&run, "lib.cpp"), [line], "{}", run.patch);
}

/// (3) The same with an empty destination: the directive names both parts, as before.
#[test]
fn wp1088_a_directive_that_reaches_a_stayer_names_both_parts_of_an_empty_destination() {
    let files = [("res.h", "#pragma once\n"), LIB_H, LIB];
    let run = published("stayer-empty", USE, &files, "stay legacy::Widget\n", 1);
    assert_eq!(run.patch, BOTH_PARTS);
}

const BOTH_PARTS: &str = "--- lib.cpp
+++ lib.cpp
@@ -1,3 +1,3 @@
 #include \"lib.h\"
-using namespace legacy;
-int legacy::twice(int v) { Widget w{v}; return 2 * w.n; }
+using namespace legacy; using namespace ::acme;
+int acme::twice(int v) { ::legacy::Widget w{v}; return 2 * w.n; }
--- lib.h
+++ lib.h
@@ -1,2 +1,2 @@
 #pragma once
-namespace legacy { struct Widget { int n; }; int twice(int); }
+namespace acme { } namespace legacy { struct Widget { int n; }; } namespace acme { int twice(int); }
--- m.cpp
+++ m.cpp
@@ -1,4 +1,4 @@
 #include \"lib.h\"
 #include \"res.h\"
-using namespace legacy;
+using namespace legacy; using namespace ::acme;
 int main() { Widget w{1}; return twice(w.n) - 2; }
";

/// (4) A directive in the body of a function of another namespace. Before, no search
/// published this program.
#[test]
fn wp1088_a_directive_in_a_block_is_written() {
    let main = "#include \"lib.h\"
#include \"res.h\"
namespace shop {
int run() {
using namespace legacy;
Widget w{1}; return twice(w.n); }
}
int main() { return shop::run() - 2; }
";
    let run = published("block", main, &[RES, LIB_H, LIB], "", 0);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
}

/// (5) The directive names a namespace below the root, and that one has a resident or not.
#[test]
fn wp1088_a_directive_that_names_a_namespace_below_the_root_is_written() {
    let below = |text: &str| {
        let text = text.replace("using namespace legacy", "using namespace legacy::tools");
        text.replace("legacy::twice", "legacy::tools::twice")
    };
    let header = "#pragma once
namespace legacy { namespace tools { struct Widget { int n; }; int twice(int); } }\n";
    let inside =
        ("res.h", "#pragma once\nnamespace acme { namespace tools { struct Resident {}; } }\n");
    let (lib, main) = (below(LIB.1), below(USE));
    for (tag, res) in [("below", RES), ("below-both", inside)] {
        let run = published(tag, &main, &[res, ("lib.h", header), ("lib.cpp", &lib)], "", 0);
        assert_eq!(written(&run, "m.cpp"), ["using namespace acme::tools;"], "{}", run.patch);
    }
}

/// A header with the directive is read with a resident and without one.
#[test]
fn wp1088_a_header_with_a_directive_is_written_for_every_reader() {
    let open = "#pragma once
#include \"lib.h\"
using namespace legacy;
inline int three() { return twice(1) + 1; }
";
    let main = "#include \"res.h\"
#include \"open.h\"
int four();
int main() { Widget w{1}; return twice(w.n) + three() + four() - 9; }
";
    let four = "#include \"open.h\"\nint four() { return three() + 1; }\n";
    let files = [RES, LIB_H, LIB, ("open.h", open), ("four.cpp", four)];
    let run = published("header", main, &files, "", 0);
    assert_eq!(written(&run, "open.h"), ["using namespace acme;"], "{}", run.patch);
    assert!(written(&run, "m.cpp").is_empty(), "{}", run.patch);
}

/// (8) A read-only header has the directive, and declares a part of `legacy` that stays.
#[test]
fn wp1088_a_read_only_directive_is_not_touched() {
    let opens = "#pragma once
namespace legacy { struct Old { int o; }; }
using namespace legacy;
";
    let main = "#include \"dep/opens.h\"
#include \"lib.h\"
#include \"res.h\"
int main() { Old o{0}; Widget w{1}; return twice(w.n) - 2 + o.o; }
";
    let run = published("read-only", main, &[RES, LIB_H, LIB, ("dep/opens.h", opens)], "", 1);
    assert!(!run.patch.contains("opens.h\n+++"), "{}", run.patch);
    let line = "int main() { Old o{0}; ::acme::Widget w{1}; return ::acme::twice(w.n) - 2 + o.o; }";
    assert_eq!(written(&run, "m.cpp"), [line], "{}", run.patch);
    assert_eq!(written(&run, "lib.cpp")[0], "using namespace acme;", "{}", run.patch);
}

/// A program whose call or name finds the resident too through the new directive. With one
/// judgment it is refused with `want`. With three, the search writes `line`, which names
/// what the program named before, and the value is the same.
fn found_too(tag: &str, resident: &str, main: &str, want: &[Item], line: &str) {
    let res = format!("#pragma once\nnamespace acme {{ struct Resident {{}}; {resident} }}\n");
    let files = [LIB_H, LIB, ("res.h", res.as_str())];
    refused(tag, &files, main, ("1", 1), want);
    let tag = format!("wp1088-{tag}-three");
    let run = migrate_limited("3", &["-std=c++23"], &tag, main, &files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 2), "{:?}", run.summary);
    assert!(run.side("stayers").is_empty(), "{:?}", run.summary);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;", line], "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);
}

/// (6) The call found a function of the file. In the image it finds the resident too.
#[test]
fn wp1088_a_call_that_a_resident_makes_ambiguous_is_refused() {
    let main = "#include \"lib.h\"
#include \"res.h\"
int twice(long) { return 0; }
using namespace legacy;
int main() { Widget w{1}; return twice(1L) + w.n - 1; }
";
    found_too(
        "ambiguous-call",
        "inline int twice(long) { return 7; }",
        main,
        &[(["spelling", "sema_ovl_ambiguous_call", "gap"], "m.cpp", 5)],
        "int main() { Widget w{1}; return ::twice(1L) + w.n - 1; }",
    );
}

/// (6) The image parses, and the resident is the better match: the program would give 7.
/// Only the digest sees it.
#[test]
fn wp1088_a_call_that_a_resident_takes_is_refused() {
    let main = "#include \"lib.h\"
#include \"res.h\"
int half(double) { return 0; }
using namespace legacy;
int main() { Widget w{1}; return half(1L) + w.n - 1; }
";
    found_too(
        "taken-call",
        "inline int half(long) { return 7; }",
        main,
        &[(["proof", "digest_different", "gap"], "m.cpp", 5)],
        "int main() { Widget w{1}; return ::half(1L) + w.n - 1; }",
    );
}

/// (7) A class of the file and a resident have one name.
#[test]
fn wp1088_a_name_that_a_resident_makes_ambiguous_is_refused() {
    let main = "#include \"lib.h\"
#include \"res.h\"
struct Gadget { int g; };
using namespace legacy;
int main() { Widget w{1}; Gadget g{2}; return twice(w.n) - g.g; }
";
    found_too(
        "ambiguous-name",
        "struct Gadget { int g; };",
        main,
        &[
            (["spelling", "sema_ambiguous_reference", "gap"], "m.cpp", 5),
            (["spelling", "sema_undeclared_var_use", "gap"], "m.cpp", 5),
        ],
        "int main() { Widget w{1}; ::Gadget g{2}; return twice(w.n) - g.g; }",
    );
}

/// The cost of the rule. `legacy::inner` is opened by a macro too and does not go, and the
/// destination's `inner` brings a function that competes with the call `pick(1)`. The kept
/// directive was right by luck: this program was published with one judgment before.
/// Now that one is refused, and the second image writes the call.
#[test]
fn wp1088_a_competing_import_of_the_destination_takes_a_second_judgment() {
    let opened = "#define OPEN namespace legacy { namespace inner {
#define CLOSE } }
OPEN
static_assert(true);
CLOSE
#include \"shared.h\"
";
    let shared = "namespace legacy { namespace inner { inline int moving() { return 4; } } }
using namespace legacy::inner;
";
    let main = format!(
        "namespace other {{ inline int pick(int) {{ return 3; }} }}
{opened}namespace helper {{ inline int pick(int) {{ return 70; }} }}
namespace acme::inner {{ using namespace helper; }}
using namespace other;
int main() {{ return pick(1) + moving() - 7; }}
"
    );
    let files = [("shared.h", shared)];
    let line = main.lines().count() as u64;
    let want: [Item; 1] = [(["spelling", "sema_ovl_ambiguous_call", "gap"], "m.cpp", line)];
    refused("competing", &files, &main, ("1", 1), &want);
    let tag = "wp1088-competing-three";
    let run = migrate_limited("3", &["-std=c++23"], tag, &main, &files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 2), "{:?}", run.summary);
    assert_eq!(written(&run, "shared.h")[1], "using namespace acme::inner;", "{}", run.patch);
    let call = "int main() { return other::pick(1) + moving() - 7; }";
    assert_eq!(written(&run, "m.cpp"), [call], "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);
}

const PART: &str = "#include \"lib.h\"
#include \"res.h\"
int half(double) { return 0; }
using namespace legacy;
template <class T> int part(T t) { return half(t); }
int main() { Widget w{1}; return twice(w.n) - 2; }
";
const HALF: &str = "#pragma once\nnamespace acme { inline int half(long) { return 7; } }\n";

/// A template that a reader instantiates is judged: `part(1L)` would call the resident.
/// The search has no text for a name in a template that has two answers.
#[test]
fn wp1088_a_dependent_call_that_a_resident_takes_is_refused() {
    let main = PART.replace("return twice", "return part(1L) + twice");
    let want: [Item; 1] = [(["proof", "digest_different", "gap"], "m.cpp", 5)];
    for rounds in ["1", "3", "8"] {
        refused("dependent-call", &[LIB_H, LIB, ("res.h", HALF)], &main, (rounds, 1), &want);
    }
}

/// Known limit. No build given instantiates the template, so no reader shows that a later
/// `part(1L)` would call the resident. The search gave the same directive before, in the
/// second image.
#[test]
fn limit_wp1088_a_template_that_nothing_instantiates_is_not_judged() {
    let run = published("template", PART, &[LIB_H, LIB, ("res.h", HALF)], "", 0);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);

    // New with the rule: where `legacy` is still opened, the directive was kept before.
    let main = format!("#include \"dep/opened.h\"\n{PART}");
    let opened = ("dep/opened.h", "#pragma once\nnamespace legacy {}\n");
    let files = [LIB_H, LIB, ("res.h", HALF), opened];
    let run = published("template-opened", &main, &files, "", 0);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
}

const PICK_RES: (&str, &str) =
    ("res.h", "#pragma once\nnamespace acme { inline int pick(int) { return 2; } }\n");
const OLD_H: (&str, &str) = (
    "lib.h",
    "#pragma once\nnamespace legacy { struct Widget { int n; }; struct Old { int o; }; }\n",
);

/// `main` is published at judgment 1 with its directive as written and the value 0.
fn kept(tag: &str, main: &str, files: &[(&str, &str)], steps: &str, line: (&str, &str)) -> Run {
    let run = published(tag, main, files, steps, 1);
    let (from, to) = line;
    assert_eq!(main.matches(from).count(), 1, "{tag}");
    let changed = main.lines().find(|l| l.contains(from)).unwrap().replace(from, to);
    assert_eq!(written(&run, "m.cpp"), [changed.as_str()], "{tag}: {}", run.patch);
    run
}

const WIDGET: (&str, &str) = ("Widget w{", "::acme::Widget w{");
const PICKED: &str = "#include \"lib.h\"
#include \"res.h\"
int pick(long) { return 1; }
using namespace legacy;
template<class T> int call(T t) { return pick(t); }
int main() { Old o{0}; Widget w{0}; return w.n + o.o + call(1) - 1; }
";

/// (a) A part of `legacy` stays, so the directive can stay as written, and the resident
/// does not come into view for the call in the instantiation.
#[test]
fn wp1088_a_directive_beside_a_stayer_is_kept_for_a_dependent_call() {
    kept("kept-call", PICKED, &[OLD_H, PICK_RES], "stay legacy::Old\n", WIDGET);
}

#[test]
fn wp1088_a_directive_beside_a_stayer_is_kept_for_a_requires_expression() {
    let main = "#include \"lib.h\"
#include \"res.h\"
int pick(long) { return 1; }
using namespace legacy;
template<class T> concept Has = requires(T v){ pick(v); };
int main() { Old o{0}; Widget w{0}; return w.n + o.o + Has<int> - 1; }
";
    let res = ("res.h", "#pragma once\nnamespace acme { inline void pick(int) {} }\n");
    kept("kept-concept", main, &[OLD_H, res], "stay legacy::Old\n", WIDGET);
}

#[test]
fn wp1088_a_directive_beside_a_stayer_is_kept_for_an_operator_symbol() {
    let main = "struct S {};
#include \"lib.h\"
#include \"res.h\"
int operator+(S, long) { return 1; }
using namespace legacy;
int main() { Old o{0}; Widget w{0}; return w.n + o.o + (S{} + 1) - 1; }
";
    let res =
        ("res.h", "#pragma once\nnamespace acme { inline int operator+(S, int) { return 2; } }\n");
    kept("kept-operator", main, &[OLD_H, res], "stay legacy::Old\n", WIDGET);
}

#[test]
fn wp1088_a_directive_beside_a_stayer_is_kept_for_a_literal_suffix() {
    let main = "#include \"lib.h\"
#include \"res.h\"
int operator\"\"_x(const char *) { return 1; }
using namespace legacy;
int main() { Old o{0}; Widget w{0}; return w.n + o.o + 1_x - 1; }
";
    let res = (
        "res.h",
        "#pragma once
namespace acme { inline int operator\"\"_x(unsigned long long) { return 2; } }\n",
    );
    kept("kept-suffix", main, &[OLD_H, res], "stay legacy::Old\n", WIDGET);
}

const ONLY_WIDGET: (&str, &str) =
    ("lib.h", "#pragma once\nnamespace legacy { struct Widget { int n; }; }\n");
const OLD: (&str, &str) =
    ("dep/old.h", "#pragma once\nnamespace legacy { struct Old { int o; }; }\n");

/// (c) The part that stays is in a header that no run edits.
#[test]
fn wp1088_a_directive_beside_a_read_only_part_is_kept() {
    let main = PICKED.replace("#include \"res.h\"", "#include \"dep/old.h\"\n#include \"res.h\"");
    kept("kept-read-only", &main, &[ONLY_WIDGET, OLD, PICK_RES], "", WIDGET);
}

/// The part that stays is declared after the directive, an opening with nothing in it
/// before, and only what moves is found through the directive. With an empty destination
/// the directive is refused (`refuse_visibility`), which the report names as an unknown
/// visibility. Beside a resident it is kept, so the report has nothing of the kind.
#[test]
fn wp1088_a_directive_before_a_stayer_is_kept_beside_a_resident() {
    let main = "#include \"dep/opened.h\"
#include \"lib.h\"
#include \"res.h\"
int pick(long) { return 1; }
using namespace legacy;
#include \"dep/old.h\"
template<class T> int call(T t) { return pick(t); }
int main() { legacy::Old o{0}; Widget w{0}; return w.n + o.o + call(1) - 1; }
";
    let opened = ("dep/opened.h", "#pragma once\nnamespace legacy {}\n");
    let empty = ("res.h", "#pragma once\n");
    for (tag, res, refused) in [("kept-before", PICK_RES, false), ("refused-before", empty, true)] {
        let run = kept(tag, main, &[ONLY_WIDGET, OLD, opened, res], "", WIDGET);
        let named = format!("{:?}", run.summary).contains("directive_visibility_unknown");
        assert_eq!(named, refused, "{tag}: {:?}", run.summary);
    }
}

/// Nothing is found through the directive, and the part that stays is declared after it.
#[test]
fn wp1088_an_unused_directive_before_a_stayer_is_kept_beside_a_resident() {
    let main = "#include \"dep/opened.h\"
#include \"lib.h\"
#include \"res.h\"
int pick(long) { return 1; }
using namespace legacy;
#include \"dep/old.h\"
template<class T> int call(T t) { return pick(t); }
int main() { legacy::Old o{0}; legacy::Widget w{0}; return w.n + o.o + call(1) - 1; }
";
    let opened = ("dep/opened.h", "#pragma once\nnamespace legacy {}\n");
    let line = ("legacy::Widget w", "acme::Widget w");
    kept("kept-unused", main, &[ONLY_WIDGET, OLD, opened, PICK_RES], "", line);
}

const INNER_OLD: (&str, &str) = (
    "dep/old.h",
    "#pragma once\nnamespace legacy { namespace inner { struct Old { int o; }; } }\n",
);
const OPEN_H: &str = "#include \"lib.h\"
using namespace legacy;
inline int get() { Widget w{1}; return w.n; }
";

/// One reader of a header declares a part that stays, in a namespace below `legacy`, and
/// the other one only opens `legacy`. The directive is kept for both.
#[test]
fn wp1088_a_header_with_a_stayer_in_one_reader_keeps_its_directive() {
    let open = format!("#pragma once\n#include \"dep/opened.h\"\n{OPEN_H}");
    let main = "#include \"dep/old.h\"
#include \"res.h\"
#include \"open.h\"
int four();
int pick(long) { return 1; }
template<class T> int call(T t) { return pick(t); }
int main() { legacy::inner::Old o{0}; return get() + o.o + four() + call(1) - 3; }
";
    let four = ("four.cpp", "#include \"open.h\"\nint four() { return get(); }\n");
    let opened = ("dep/opened.h", "#pragma once\nnamespace legacy {}\n");
    let files = [ONLY_WIDGET, INNER_OLD, PICK_RES, opened, ("open.h", &open), four];
    let run = published("kept-header", main, &files, "", 1);
    let line = "inline int get() { ::acme::Widget w{1}; return w.n; }";
    assert_eq!(written(&run, "open.h"), [line], "{}", run.patch);
    assert!(written(&run, "m.cpp").is_empty(), "{}", run.patch);
}

/// No reader of the directive declares the part that stays. That another file does keeps
/// nothing.
#[test]
fn wp1088_a_stayer_that_no_reader_declares_does_not_keep_the_directive() {
    let open = format!("#pragma once\n{OPEN_H}");
    let main = "#include \"res.h\"
#include \"open.h\"
int four();
int main() { return get() + four() - 1; }
";
    let four = "#include \"dep/old.h\"
int four() { legacy::inner::Old o{0}; return o.o; }
";
    let files = [ONLY_WIDGET, INNER_OLD, RES, ("open.h", &open), ("four.cpp", four)];
    let run = published("elsewhere", main, &files, "", 1);
    assert_eq!(written(&run, "open.h"), ["using namespace acme;"], "{}", run.patch);
}

/// Known limit, as before WP-1088: one reader of the kept directive declares no part of
/// `legacy` any more, or declares it only after the directive. That image does not parse,
/// and the second one has the new name.
#[test]
fn limit_wp1088_a_directive_kept_for_one_reader_takes_a_second_judgment() {
    let open = format!("#pragma once\n{OPEN_H}");
    let main = "#include \"dep/old.h\"
#include \"res.h\"
#include \"open.h\"
int four();
int main() { legacy::inner::Old o{0}; return get() + o.o + four() - 2; }
";
    let four = ("four.cpp", "#include \"open.h\"\nint four() { return get(); }\n");
    let files = [ONLY_WIDGET, INNER_OLD, RES, ("open.h", open.as_str()), four];
    let error = ["spelling", "parse_expected_namespace_name", "gap"];
    refused("one-reader", &files, main, ("1", 1), &[(error, "open.h", 3)]);
    second("one-reader", main, &files, "open.h");

    let main = "#include \"lib.h\"
#include \"res.h\"
using namespace legacy;
#include \"dep/old.h\"
int main() { legacy::Old o{0}; legacy::Widget w{0}; return w.n + o.o; }
";
    let files = [ONLY_WIDGET, OLD, RES];
    refused("declared-after", &files, main, ("1", 1), &[(error, "m.cpp", 3)]);
    second("declared-after", main, &files, "m.cpp");
}

/// The second image is published, and the directive of `path` has the new name alone.
fn second(tag: &str, main: &str, files: &[(&str, &str)], path: &str) {
    let tag = format!("wp1088-{tag}-three");
    let run = migrate_limited("3", &["-std=c++23"], &tag, main, files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 2), "{:?}", run.summary);
    assert_eq!(written(&run, path)[0], "using namespace ::acme;", "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);
}

/// A kind of use for which a resident competes: its name, the resident, what the file
/// declares, and the use. Nothing of `legacy` stays.
type Kind = (&'static str, &'static str, &'static str, &'static str);
const KINDS: [Kind; 5] = [
    ("call", "inline int pick(int) { return 2; }", "int pick(long) { return 1; }", "pick(1)"),
    ("dependent", "inline int pick(int) { return 2; }", "int pick(long) { return 1; }", "call(1)"),
    (
        "operator",
        "inline int operator+(S, int) { return 2; }",
        "int operator+(S, long) { return 1; }",
        "(S{} + 1)",
    ),
    (
        "suffix",
        "inline int operator\"\"_x(unsigned long long) { return 2; }",
        "int operator\"\"_x(const char *) { return 1; }",
        "1_x",
    ),
    // The resident makes the answer `true`, and it was `false`.
    ("concept", "inline void pick(int) {}", "int pick(S) { return 1; }", "!Has<int>"),
];

/// The program of a kind, where `opened` is what stands before everything else.
fn program(kind: &Kind, opened: &str) -> (String, String) {
    let &(name, resident, own, used) = kind;
    let after = match name {
        "dependent" => "template<class T> int call(T t) { return pick(t); }",
        "concept" => "template<class T> concept Has = requires(T v) { pick(v); };",
        _ => "",
    };
    let main = format!(
        "{opened}struct S {{}};
#include \"lib.h\"
#include \"res.h\"
{own}
using namespace legacy;
{after}
int main() {{ Widget w{{0}}; return w.n + {used} - 1; }}
"
    );
    (main, format!("#pragma once\nnamespace acme {{ {resident} }}\n"))
}

/// An operator symbol, a literal suffix and a requires-expression have no text that leaves
/// the resident out, as the dependent call above has none. More judgments change nothing.
#[test]
fn limit_wp1088_a_use_that_has_no_other_text_is_refused_at_every_limit() {
    for kind in &KINDS[2..] {
        let (main, res) = program(kind, "");
        for rounds in ["1", "8"] {
            let files = [ONLY_WIDGET, ("res.h", res.as_str())];
            let tag = format!("no-text-{}", kind.0);
            let want: [Item; 1] = [(["proof", "digest_different", "gap"], "m.cpp", 7)];
            refused(&tag, &files, &main, (rounds, 1), &want);
        }
    }
}

/// Known limit, and the cost of the rule. Nothing of `legacy` stays declared, but a
/// read-only header opens it, so a kept directive would parse. The facts of the plan do not
/// show an opening with nothing in it. Before, each program was published at judgment 1.
/// Now that image is refused, and the third one has the directive as written.
#[test]
fn limit_wp1088_an_opening_with_nothing_in_it_does_not_keep_the_directive() {
    for kind in &KINDS {
        let (main, res) = program(kind, "#include \"dep/opened.h\"\n");
        let opened = ("dep/opened.h", "#pragma once\nnamespace legacy {}\n");
        let files = [ONLY_WIDGET, opened, ("res.h", res.as_str())];
        let tag = format!("wp1088-opened-{}", kind.0);
        let root = test_root(&format!("{tag}-one"));
        let (code, said, summary) =
            run_to_end(&root, "1", &main, "", &files, (&OPTIONS, "c++23"), |_| {});
        assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{said}");
        let run = migrate_limited("8", &["-std=c++23"], &tag, &main, &files, "", &OPTIONS);
        assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 3), "{:?}", run.summary);
        let line = main.lines().last().unwrap().replace("Widget w", "acme::Widget w");
        assert_eq!(written(&run, "m.cpp"), [line], "{}", run.patch);
        same_value("c++23", &run.root, &run.summary, 0);
    }
}

/// Known limit. A read-only header declares in `legacy` only `body`, for which the plan has
/// no member row. So nothing shows it that a kept directive would parse: the directive is
/// retargeted, the resident comes into view for the call in the instantiation, and the
/// reader is refused at a limit of 1. At a limit of 3 the last image has the directive as
/// written and the class without its path, so it does not parse. Nothing is published at
/// either. With no `--judge-rounds` the third image has the directive as written and the
/// class with its path, and it is published.
fn not_shown_to_the_plan(tag: &str, body: &str) {
    let main = "#include \"dep/x.h\"
#include \"lib.h\"
#include \"res.h\"
int pick(long) { return 1; }
using namespace legacy;
template<class T> int call(T t) { return pick(t); }
int main() { Widget w{0}; return w.n + call(1) - 1; }
";
    let dep = format!("#pragma once\n{body}\n");
    let files = [ONLY_WIDGET, ("dep/x.h", dep.as_str()), PICK_RES];
    let tag = format!("not-shown-{tag}");
    let want: [Item; 1] = [(["proof", "digest_different", "gap"], "m.cpp", 6)];
    refused(&tag, &files, main, ("1", 1), &want);
    let want: [Item; 1] = [(["spelling", "sema_unknown_typename", "gap"], "m.cpp", 7)];
    refused(&tag, &files, main, ("3", 2), &want);
    let tag = format!("wp1088-{tag}-default");
    let run = migrate_limited("", &["-std=c++23"], &tag, main, &files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 3), "{:?}", run.summary);
    let line = main.lines().last().unwrap().replace("Widget w", "acme::Widget w");
    assert_eq!(written(&run, "m.cpp"), [line], "{}", run.patch);
    assert!(run.patch.contains("\n using namespace legacy;\n"), "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);
}

#[test]
fn limit_wp1088_a_using_declaration_alone_does_not_keep_the_directive() {
    let body = "namespace real { struct Old {}; }\nnamespace legacy { using real::Old; }";
    not_shown_to_the_plan("using-declaration", body);
}

#[test]
fn limit_wp1088_a_namespace_alias_alone_does_not_keep_the_directive() {
    let body = "namespace outer {}\nnamespace legacy { namespace fs = ::outer; }";
    not_shown_to_the_plan("namespace-alias", body);
}

#[test]
fn limit_wp1088_a_using_directive_alone_does_not_keep_the_directive() {
    let body = "namespace real {}\nnamespace legacy { using namespace real; }";
    not_shown_to_the_plan("using-directive", body);
}

#[test]
fn limit_wp1088_a_static_assert_alone_does_not_keep_the_directive() {
    not_shown_to_the_plan("static-assert", "namespace legacy { static_assert(true); }");
}

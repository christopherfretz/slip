//! WP-1088 (`spec/migrate.md` §2.2, `spec/landed/migrate/WP-1088.md`). The destination has
//! entities already, and an owned using-directive names the namespace that moves. The plan
//! used to keep each such directive, since a lookup could find a resident through the new
//! one. Now the first image has the directive that an empty destination would give, and
//! the digest of the image judges what a resident changes.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::report;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::*;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];
const RES: (&str, &str) = ("res.h", "#pragma once\nnamespace acme { struct Resident {}; }\n");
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
fn published(tag: &str, main: &str, files: &[(&str, &str)], steps: &str, stayers: usize) -> Run {
    let tag = format!("wp1088-{tag}");
    let run = migrate_limited("1", &["-std=c++23"], &tag, main, files, steps, &OPTIONS);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    assert_eq!(judgments(&run.summary), 1, "{tag}: {:?}", run.summary);
    assert_eq!(run.side("stayers").len(), stayers, "{tag}: {:?}", run.summary);
    same_value("c++23", &run.root, &run.summary, 0);
    run
}

fn judgments(summary: &Value) -> u64 {
    get_u64(report(summary).get("judged_control").unwrap(), "judgments").unwrap()
}

/// The lines that the patch writes in `path`, without their mark.
fn written<'a>(run: &'a Run, path: &str) -> Vec<&'a str> {
    let from = run.patch.split("--- ").find(|part| part.starts_with(&format!("{path}\n")));
    let lines = from.unwrap_or_default().lines().skip(2);
    lines.filter_map(|line| line.strip_prefix('+')).collect()
}

/// Class, kind and label of an item, with its file and line.
type Item = ([&'static str; 3], &'static str, u64);

/// Nothing is published after `judged` judgments of at most `rounds`, and the list is `want`.
fn refused(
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

/// (3) `Widget` stays, and both functions reach it through the directive: it names both
/// parts. Before, it named only the old one, and `twice` was qualified.
#[test]
fn wp1088_a_directive_that_reaches_a_stayer_names_both_parts() {
    let run = published("stayer", USE, &[RES, LIB_H, LIB], "stay legacy::Widget\n", 1);
    let both = "using namespace legacy; using namespace ::acme;";
    assert_eq!(written(&run, "m.cpp"), [both], "{}", run.patch);
    assert_eq!(written(&run, "lib.cpp")[0], both, "{}", run.patch);
}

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
        &[(["proof", "denotes_other", "gap"], "m.cpp", 5)],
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
    let want: [Item; 2] = [
        (["proof", "Changed", "gap"], "m.cpp", 5),
        (["proof", "DerivedChanged", "gap"], "m.cpp", 5),
    ];
    for rounds in ["1", "3"] {
        refused("dependent-call", &[LIB_H, LIB, ("res.h", HALF)], &main, (rounds, 1), &want);
    }
}

/// Known limit. No build given instantiates the template, so no reader shows that a later
/// `part(1L)` would call the resident. The search gave the same directive before.
#[test]
fn limit_wp1088_a_template_that_nothing_instantiates_is_not_judged() {
    let run = published("template", PART, &[LIB_H, LIB, ("res.h", HALF)], "", 0);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
}

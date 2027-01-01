//! WP-1107 (`spec/migrate.md` §2.2, `spec/landed/migrate/WP-1107.md`). Beside residents, a
//! using-directive is kept only where one of its own readers shows a part of its namespace
//! that stays. A part that stays in another file of the run keeps nothing, whatever the
//! number of names declared before the directive, its scope or the namespace it names.
use super::wp571_split::migrate_limited;
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::{
    Item, OPTIONS, RES, judgments, published, refused, written,
};

/// Ten names, so that the record of a directive, which has the first eight declared before
/// it, says that there are more.
const NAMES: (&str, &str) = (
    "names.h",
    "#pragma once
namespace legacy {
struct N1 { int n; }; struct N2 {}; struct N3 {}; struct N4 {}; struct N5 {};
struct N6 {}; struct N7 {}; struct N8 {}; struct N9 {}; struct N10 {};
}
",
);
const OLD: (&str, &str) =
    ("dep/old.h", "#pragma once\nnamespace legacy { struct Old { int o; }; }\n");
const FOUR: (&str, &str) =
    ("four.cpp", "#include \"dep/old.h\"\nint four() { legacy::Old o{0}; return o.o; }\n");
const MAIN: &str = "#include \"names.h\"
#include \"res.h\"
using namespace legacy;
int four();
int main() { N1 w{1}; return w.n + four() - 1; }
";

/// (1) The part that stays is in a file that `m.cpp` does not read, and the directive has
/// more names before it than its record holds.
#[test]
fn wp1107_a_stayer_of_another_file_keeps_no_directive_after_many_names() {
    let run = published("1107-names", MAIN, &[RES, NAMES, OLD, FOUR], "", 1);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
}

const LIB: (&str, &str) = (
    "lib.h",
    "#pragma once
namespace legacy { struct Widget { int n; }; inline int twice(int v) { return 2 * v; } }
",
);
const INNER_OLD: (&str, &str) = (
    "dep/inner_old.h",
    "#pragma once\nnamespace legacy { namespace inner { struct Old { int o; }; } }\n",
);
const FOUR_INNER: (&str, &str) = (
    "four.cpp",
    "#include \"dep/inner_old.h\"\nint four() { legacy::inner::Old o{0}; return o.o; }\n",
);
const BLOCK: &str = "#include \"lib.h\"
#include \"res.h\"
namespace shop {
int run() {
using namespace legacy;
Widget w{1}; return twice(w.n); }
}
int four();
int main() { return shop::run() + four() - 2; }
";

/// (2) The directive is in a block, and another file has a part that stays below the old
/// root.
#[test]
fn wp1107_a_stayer_of_another_file_keeps_no_directive_in_a_block() {
    let run = published("1107-block", BLOCK, &[RES, LIB, INNER_OLD, FOUR_INNER], "", 1);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
}

const KINDS: (&str, &str) = (
    "kinds.h",
    "#pragma once
namespace legacy { struct Kind { template <class T> struct Id; }; struct A; struct B;
#define ITEM(C) template <> struct Kind::Id<C> { static const int v = 1; };
#include \"dep/list.inc\"
#undef ITEM
}
",
);
const LIST: (&str, &str) = ("dep/list.inc", "ITEM(A)\nITEM(B)\n");
const K: (&str, &str) =
    ("k.cpp", "#include \"kinds.h\"\nint kinds() { return legacy::Kind::Id<legacy::A>::v; }\n");

/// (3) Specializations that a read-only list writes inside an opening of an owned header.
/// The plan has the two as stayers, since their text is not its to edit. They go with the
/// opening all the same.
#[test]
fn wp1107_a_list_in_a_read_only_file_keeps_no_directive_of_another_file() {
    let main = MAIN.replace("four()", "kinds()").replace("- 1;", "- 2;");
    let run = published("1107-list", &main, &[RES, NAMES, KINDS, LIST, K], "", 2);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
    let line = "int kinds() { return acme::Kind::Id<acme::A>::v; }";
    assert_eq!(written(&run, "k.cpp"), [line], "{}", run.patch);
}

/// `text` with `legacy::tools` for `legacy`.
fn below(text: &str) -> String {
    let text = text.replace("namespace legacy {", "namespace legacy { namespace tools {");
    let text = text.replace("}; }\n", "}; } }\n").replace("\n}\n", "\n} }\n");
    text.replace("legacy::", "legacy::tools::")
        .replace("using namespace legacy;", "using namespace legacy::tools;")
}

/// (4) The directive names a namespace below the root.
#[test]
fn wp1107_a_stayer_of_another_file_keeps_no_directive_of_a_namespace_below_the_root() {
    let [names, old, four] = [NAMES, OLD, FOUR].map(|(path, text)| (path, below(text)));
    let files = [&names, &old, &four].map(|(path, text)| (*path, text.as_str()));
    let files = [&[RES], &files[..]].concat();
    let run = published("1107-below", &below(MAIN), &files, "", 1);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme::tools;"], "{}", run.patch);
}

/// (5) Control. `m.cpp` finds the part that stays through its directive.
#[test]
fn wp1107_a_stayer_that_the_reader_finds_keeps_the_directive_after_many_names() {
    let main = MAIN
        .replace("names.h\"\n", "names.h\"\n#include \"dep/old.h\"\n")
        .replace("return w.n", "Old o{0}; return w.n + o.o");
    let run = published("1107-found", &main, &[RES, NAMES, OLD, FOUR], "", 1);
    let line = "int main() { ::acme::N1 w{1}; Old o{0}; return w.n + o.o + four() - 1; }";
    assert_eq!(written(&run, "m.cpp"), [line], "{}", run.patch);
}

/// (6) `m.cpp` declares the part that stays as the eleventh name before its directive and
/// finds nothing of it there. The record does not show that one. The directive was kept
/// before WP-1107, and is retargeted now. The value is the same.
#[test]
fn wp1107_a_stayer_past_the_eighth_name_that_nothing_finds_does_not_keep_the_directive() {
    let main = MAIN.replace("names.h\"\n", "names.h\"\n#include \"dep/old.h\"\n");
    let run = published("1107-eleventh", &main, &[RES, NAMES, OLD, FOUR], "", 1);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
}

/// (7) Control. The new directive lets a resident take a call (the program would give 7),
/// or makes it ambiguous. The judge refuses both.
#[test]
fn wp1107_a_resident_that_the_new_directive_brings_is_refused() {
    let main = "#include \"names.h\"
#include \"res.h\"
int half(double) { return 0; }
using namespace legacy;
int four();
int main() { N1 w{1}; return half(1L) + w.n + four() - 1; }
";
    let taken: Item = (["proof", "digest_different", "gap"], "m.cpp", 6);
    let ambiguous: Item = (["spelling", "sema_ovl_ambiguous_call", "gap"], "m.cpp", 6);
    for (tag, parameter, want) in [("long", "long", taken), ("same", "double", ambiguous)] {
        let res = format!(
            "#pragma once\nnamespace acme {{ inline int half({parameter}) {{ return 7; }} }}\n"
        );
        let files = [("res.h", res.as_str()), NAMES, OLD, FOUR];
        refused(&format!("1107-{tag}"), &files, main, ("1", 1), &[want]);
    }
}

/// Known limit. A read-only header only opens `legacy`, and every name of it is declared
/// after the directive, as is the destination. The facts of the plan do not show the opening
/// (`limit_wp1088_an_opening_with_nothing_in_it_does_not_keep_the_directive`). Before
/// WP-1107 the directive was kept and the program published at judgment 1. Now the new name
/// is not declared at the directive, and the third image has the directive as written.
#[test]
fn limit_wp1107_an_opening_with_nothing_in_it_before_every_name_takes_more_judgments() {
    let main = "#include \"dep/opened.h\"
using namespace legacy;
#include \"names.h\"
#include \"res.h\"
int main() { N1 w{1}; return w.n - 1; }
";
    let opened = ("dep/opened.h", "#pragma once\nnamespace legacy {}\n");
    let files = [RES, NAMES, opened];
    let want: [Item; 2] = [
        (["spelling", "parse_expected_namespace_name", "gap"], "m.cpp", 2),
        (["spelling", "sema_unknown_typename", "gap"], "m.cpp", 5),
    ];
    refused("1107-opened", &files, main, ("1", 1), &want);
    let tag = "wp1107-opened-eight";
    let run = migrate_limited("8", &["-std=c++23"], tag, main, &files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 3), "{:?}", run.summary);
    let line = "int main() { acme::N1 w{1}; return w.n - 1; }";
    assert_eq!(written(&run, "m.cpp"), [line], "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);

    // Where the destination is declared before the directive, one judgment is enough.
    let main = "#include \"dep/opened.h\"
#include \"res.h\"
using namespace legacy;
#include \"names.h\"
int main() { N1 w{1}; return w.n - 1; }
";
    let run = published("1107-opened-declared", main, &files, "", 0);
    assert_eq!(written(&run, "m.cpp"), ["using namespace acme;"], "{}", run.patch);
}

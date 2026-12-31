//! WP-1074 (`spec/landed/migrate/WP-1074.md`). A namespace is reopened with a
//! using-directive in it, and a call there finds its function only through that
//! directive. The plan used to refuse the opening (`unkeyed_unit`), as nothing proved in
//! advance what the call finds after the move. Now the opening is written with the
//! directive in its text, and the digest of the image judges the call.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::*;
use std::collections::BTreeSet;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];
const ROUNDS: &str = "3";
const GAUGE_H: &str = "#pragma once
namespace legacy { namespace meter {
struct Gauge { int level; int capped() const; };
} }
";
const GAUGE: &str = "#include \"gauge.h\"
#include <algorithm>
namespace legacy { namespace meter {
using namespace std;
int Gauge::capped() const { return max(level, 3); }
} }
";
const MAIN: &str = "#include \"gauge.h\"
int main() { legacy::meter::Gauge g{1}; return g.capped() - 3; }
";
const OPENING: &str =
    "-namespace legacy { namespace meter {\n+namespace acme { namespace meter {\n";

/// The run publishes, `stayers` declarations stay, and the program has the value 0 before
/// and after, with each compiler.
fn published(tag: &str, main: &str, files: &[(&str, &str)], steps: &str, stayers: usize) -> Run {
    let tag = format!("wp1074-{tag}");
    let run = migrate_limited(ROUNDS, &["-std=c++23"], &tag, main, files, steps, &OPTIONS);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    assert_eq!(run.side("stayers").len(), stayers, "{tag}: {:?}", run.summary);
    same_value("c++23", &run.root, &run.summary, 0);
    run
}

/// The sources whose reader is accepted. No other one is in the run.
fn accepted(summary: &Value) -> BTreeSet<&str> {
    let units = rows(summary, "units").iter();
    let source = |unit| {
        assert!(rows(unit, "final_refusal_reasons").is_empty(), "{unit:?}");
        get_str(unit, "main_path").unwrap().rsplit('/').next().unwrap()
    };
    let emitted = get_field(summary, "emitted_readers").unwrap();
    let count = |key| get_u64(emitted, key).unwrap();
    assert_eq!(
        ["refused", "not_accepted_by_verify", "undecided"].map(count),
        [0; 3],
        "{emitted:?}"
    );
    units.map(source).collect()
}

/// How many openings of `legacy::meter` the patch respells.
fn respelled(run: &Run) -> usize {
    run.patch.matches(OPENING).count()
}

/// `text` moves with the lines around it: no line of the patch writes it.
fn as_text(run: &Run, text: &str) {
    let written = |line: &&str| line.starts_with(['+', '-']) && line.contains(text);
    assert_eq!(run.patch.lines().find(written), None, "{}", run.patch);
}

#[test]
fn wp1074_an_opening_with_a_directive_that_a_call_needs_is_written() {
    let run = published("program", MAIN, &[("gauge.h", GAUGE_H), ("gauge.cpp", GAUGE)], "", 0);
    assert_eq!(respelled(&run), 2, "{}", run.patch);
    assert!(run.patch.contains("+int main() { acme::meter::Gauge g{1};"), "{}", run.patch);
    as_text(&run, "using namespace std;");
    as_text(&run, "max(level, 3)");
    assert_eq!(accepted(&run.summary), BTreeSet::from(["gauge.cpp", "m.cpp"]));
}

/// Control. The call names `std`, so nothing is found through the directive.
#[test]
fn wp1074_a_qualified_call_has_the_patch_it_had() {
    let gauge = GAUGE.replace("return max", "return std::max");
    let run = published("qualified", MAIN, &[("gauge.h", GAUGE_H), ("gauge.cpp", &gauge)], "", 0);
    let program = published("same", MAIN, &[("gauge.h", GAUGE_H), ("gauge.cpp", GAUGE)], "", 0);
    assert_eq!(run.patch, QUALIFIED);
    assert_eq!(program.patch, run.patch.replace("std::max", "max"));
}

/// Control. The directive is outside the namespace that moves.
#[test]
fn wp1074_a_directive_at_file_scope_has_the_patch_it_had() {
    let gauge = GAUGE
        .replace("using namespace std;\n", "")
        .replace("#include <algorithm>\n", "#include <algorithm>\nusing namespace std;\n");
    let run = published("file-scope", MAIN, &[("gauge.h", GAUGE_H), ("gauge.cpp", &gauge)], "", 0);
    assert_eq!(run.patch, FILE_SCOPE);
}

/// The directive names a namespace that moves too.
#[test]
fn wp1074_a_directive_that_names_an_owned_namespace_moves_with_it() {
    let tools = "#pragma once
namespace legacy { namespace tools { inline int top(int a, int b) { return a < b ? b : a; } } }
";
    let gauge = GAUGE
        .replace("<algorithm>", "\"tools.h\"")
        .replace("namespace std", "namespace tools")
        .replace("max(", "top(");
    let files = [("tools.h", tools), ("gauge.h", GAUGE_H), ("gauge.cpp", &gauge)];
    let run = published("owned", MAIN, &files, "", 0);
    assert_eq!(respelled(&run), 2, "{}", run.patch);
    assert!(run.patch.contains("+namespace acme { namespace tools {"), "{}", run.patch);
    as_text(&run, "using namespace tools;");
}

/// A read-only header has a `max` in the destination.
const THERE: &str = "#pragma once
namespace acme { inline int max(int a, int) { return a + 100; } }
";

/// After the move the call finds a function of the destination before it gets to what the
/// directive brings, and the program would return 98. The digest of that image is
/// different, and one judged pass publishes nothing. Verify sees the other function too,
/// so the items of the list are its rows, with the class that has to stay.
#[test]
fn wp1074_a_call_that_the_destination_catches_is_a_conflict() {
    let gauge = GAUGE.replacen("#include", "#include \"dep/there.h\"\n#include", 1);
    let files = [("dep/there.h", THERE), ("gauge.h", GAUGE_H), ("gauge.cpp", &gauge)];
    let root = test_root("wp1074-caught");
    let rounds = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, "1", MAIN, "", &files, (&options, "c++23"), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    let [call, holder] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(call), ["proof", "denotes_other", "gap", "refused"]);
    assert_eq!(what(holder), ["proof", "Changed", "gap", "refused"]);
    assert_eq!([at(call), at(holder)], [("gauge.cpp", 6, 36), ("gauge.cpp", 6, 39)]);
    let found = rows(call, "entities").iter().map(|of| get_str(of, "name"));
    assert_eq!(found.collect::<Vec<_>>()[0], Some("acme::max(int, int)"));
    let refused = get_field(get_field(&summary, "digest_table").unwrap(), "refused").unwrap();
    assert_eq!(get_u64(refused, "different"), Some(1), "{summary:?}");
    assert!(!root.join("final.patch").exists(), "{said}");
    same_value("c++23", &root, &summary, 0);
}

/// The same program with more judgments. The refused image makes the run offer the call
/// with its namespace, and that image is accepted.
#[test]
fn wp1074_a_second_judgment_spells_the_call_that_the_destination_catches() {
    let gauge = GAUGE.replacen("#include", "#include \"dep/there.h\"\n#include", 1);
    let files = [("dep/there.h", THERE), ("gauge.h", GAUGE_H), ("gauge.cpp", &gauge)];
    let run = published("spelled", MAIN, &files, "", 0);
    let spelled = "+int Gauge::capped() const { return std::max(level, 3); }\n";
    assert!(run.patch.contains(spelled), "{}", run.patch);
}

/// The holder of the call is a `static_assert`, which has no unit key.
#[test]
fn wp1074_a_holder_without_a_unit_key_does_not_hold_the_opening() {
    let line = "static_assert(max(2, 3) == 3, \"\");\n";
    let gauge = GAUGE.replace("int Gauge", &format!("{line}int Gauge"));
    let run = published("assertion", MAIN, &[("gauge.h", GAUGE_H), ("gauge.cpp", &gauge)], "", 0);
    assert_eq!(respelled(&run), 2, "{}", run.patch);
    as_text(&run, "static_assert");
}

/// The definition of the member finds its class through a directive of the outer namespace.
#[test]
fn wp1074_a_definition_that_finds_its_class_through_the_directive_moves() {
    let gauge = "#include \"gauge.h\"
namespace legacy { using namespace meter; int Gauge::capped() const { return 3; } }
";
    let run = published("outer", MAIN, &[("gauge.h", GAUGE_H), ("gauge.cpp", gauge)], "", 0);
    assert!(run.patch.contains("+namespace acme { using namespace meter;"), "{}", run.patch);
}

/// Control. The class stays by a step, and the opening with it.
#[test]
fn wp1074_a_class_that_stays_keeps_the_opening() {
    let files = [("gauge.h", GAUGE_H), ("gauge.cpp", GAUGE)];
    let root = test_root("wp1074-stay");
    let steps = "stay legacy::meter::Gauge\n";
    let (code, said, summary) =
        run_to_end(&root, ROUNDS, MAIN, steps, &files, (&OPTIONS, "c++23"), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (0, Some("base_verified")), "{said}");
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap_or_default(), "");
    same_value("c++23", &root, &summary, 0);
}

/// Two sources reopen the namespace, each with the directive. Both readers are accepted.
#[test]
fn wp1074_two_sources_with_the_directive_are_two_accepted_readers() {
    let header = GAUGE_H.replace("capped() const;", "capped() const; int floored() const; ");
    let other = GAUGE.replace("capped", "floored").replace("max(level, 3)", "min(level, 0)");
    let main = MAIN.replace("g.capped() - 3", "g.capped() - 3 + g.floored()");
    let files = [("gauge.h", header.as_str()), ("gauge.cpp", GAUGE), ("floor.cpp", &other)];
    let run = published("two", &main, &files, "", 0);
    assert_eq!(respelled(&run), 3, "{}", run.patch);
    let sources: Vec<_> = accepted(&run.summary).into_iter().collect();
    assert_eq!(sources, ["floor.cpp", "gauge.cpp", "m.cpp"]);
}

/// `legacy::in` has a directive and a class that stays by a step, with `body` in it. The
/// classes around it move.
fn beside_a_stay(body: &str) -> String {
    format!(
        "#pragma once
namespace ext2 {{ struct W {{ int w; }}; }}
namespace ext {{
constexpr int h(int) {{ return 1; }}
inline int operator+(ext2::W, ext2::W) {{ return 5; }}
}}
constexpr int h(long) {{ return 2; }}
namespace legacy {{
struct M {{ int m; }};
namespace in {{ using namespace ::ext; struct S {{ {body} int s; }}; }}
struct N {{ int n; }};
}}
"
    )
}

const STAY_S: &str = "stay legacy::in::S\n";

/// The holder of the call stays and the directive moves. The pin kept all of `legacy` for
/// it. Now the rest moves, and the call gets the namespace that the directive brought.
#[test]
fn wp1074_a_call_that_stays_without_its_directive_is_spelled() {
    let header = beside_a_stay("static constexpr int f() { return h(1); }");
    let main = "#include \"x.h\"
int main() { return legacy::M{1}.m + legacy::in::S::f() + legacy::N{3}.n - 5; }
";
    let run = published("beside", main, &[("x.h", &header)], STAY_S, 1);
    assert!(run.patch.contains("return ::ext::h(1);"), "{}", run.patch);
    assert!(run.patch.contains("+int main() { return acme::M{1}.m"), "{}", run.patch);
}

type Files<'a> = &'a [(&'a str, &'a str)];

/// The run ends with `conflicts` and the items `listed`: class, kind and place. It writes
/// no patch, and the program returns 0.
fn refused_as(tag: &str, main: &str, files: Files<'_>, steps: &str, listed: &[&str]) {
    let root = test_root(&format!("wp1074-held-{tag}"));
    let rounds = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, ROUNDS, main, steps, files, (&options, "c++23"), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    let item = |item: &Value| {
        let place = match get_field(item, "place") {
            Some(Value::Null) => "-".into(),
            _ => format!("{}:{}", at(item).0, at(item).1),
        };
        format!("{} {} {place}", what(item)[0], what(item)[1])
    };
    assert_eq!(items(&list).iter().map(item).collect::<Vec<_>>(), listed, "{tag}: {list:?}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    same_value("c++23", &root, &summary, 0);
}

/// What only the pin held, and what no other spelling helps: the plan lets it go, and the
/// run lists what the image broke. On main each of these ended with everything in place,
/// or with an opening that is not written (`unkeyed_unit`).
#[test]
fn wp1074_what_only_a_pin_held_is_an_item() {
    // A function template that has no unit key, so it stays.
    let keyless = "template <class T> requires ([] { return true; }()) \
                   constexpr int rf(T) { return 3; }\n";
    let k = "struct K { int v; };\n";
    let around = format!("#pragma once\nnamespace legacy {{\n{keyless}{k}}}\n");
    let nested =
        format!("#pragma once\nnamespace legacy {{\nnamespace in {{\n{keyless}}}\n{k}}}\n");
    let asserts = "#pragma once
#include \"x.h\"
namespace legacy {
static_assert(sizeof(rf(0)) == sizeof(int));
struct Q { int v = 2; };
}
";
    let caller = "#include \"x.h\"
namespace legacy {
using namespace in;
int caller() { return rf(0); }
struct Q { int v = 2; };
}
int qv() { return legacy::Q{}.v; }
";
    let operator = beside_a_stay("static int f() { ext2::W a{1}; return a + a; }");
    let member = beside_a_stay("template <class T> static constexpr int g(T t) { return h(t); }");
    let uses = |more: &str, value: i32| {
        format!(
            "#include \"x.h\"\n{more}\nint main() {{ return legacy::M{{1}}.m + \
             legacy::N{{3}}.n + legacy::in::S{{}}.s - {value}; }}\n"
        )
    };
    let library = "namespace legacy {
namespace impl { inline int f(int) { return 1; } }
using namespace impl;
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::g(1) == 1 && legacy::g(1L) == 2 ? legacy::unrelated() : 1; }
";
    let unknown = "proof digest_unknown -";
    let (plus, uses_g) = (uses("", 4), uses("static_assert(legacy::in::S::g(1) == 1);", 4));
    let cases: [(&str, &str, Files<'_>, &str, &[&str]); 5] = [
        (
            "operator",
            &plus,
            &[("x.h", &operator)],
            STAY_S,
            &["spelling sema_invalid_operands x.h:10"],
        ),
        (
            "instance",
            &uses_g,
            &[("x.h", &member)],
            STAY_S,
            &["spelling sema_static_assert_requirement_failed m.cpp:2"],
        ),
        (
            "definition",
            library,
            &[],
            "stay legacy::impl::f\n",
            &["proof DerivedChanged m.cpp:5", "proof Changed m.cpp:5"],
        ),
        (
            "assertion",
            "#include \"y.h\"\nint main() { return legacy::Q{}.v + legacy::K{}.v - 2; }\n",
            &[("x.h", &around), ("y.h", asserts)],
            "",
            &[unknown],
        ),
        (
            "keyless",
            "#include \"x.h\"
namespace legacy { int caller(); }
int qv();
int main() { return legacy::caller() + qv() + legacy::K{}.v - 5; }
",
            &[("x.h", &nested), ("c.cpp", caller)],
            "",
            &[unknown],
        ),
    ];
    for (tag, main, files, steps, listed) in cases {
        refused_as(tag, main, files, steps, listed);
    }
}

/// Limit. A step keeps one of two openings that have the same directive, and the other one
/// moves. The directive has one key, which is then on both sides, and the fold refuses that
/// (`content_key_split`). The run ends with a line of text and no conflict list. While the
/// call pinned both openings, this program was published in part: `k` moved.
#[test]
fn wp1074_limit_one_directive_on_two_sides_ends_the_run() {
    let header = "#pragma once
namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace legacy { using namespace ::ext; struct S { int s; }; }
namespace legacy { using namespace ::ext; }
namespace legacy { constexpr int k() { return h(1); } }
";
    let main = "#include \"x.h\"
int main() { return legacy::S{1}.s + legacy::k() - 2; }
";
    let root = test_root("wp1074-two-sides");
    let rounds = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let parse = (&options[..], "c++23");
    let (code, said, summary) =
        run_to_end(&root, ROUNDS, main, "stay legacy::S\n", &[("x.h", header)], parse, |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("fold_error")), "{said}");
    let copies = ["stays at ", " and moves at "].map(|word| said.find(word).unwrap());
    assert!(said.contains("fold: content_key_split: unit ") && copies[0] < copies[1], "{said}");
    assert!(!rounds.join("conflicts.json").exists(), "{said}");
    assert!(!root.join("final.patch").exists(), "{said}");
    same_value("c++23", &root, &summary, 0);
}

const QUALIFIED: &str = r#"--- gauge.cpp
+++ gauge.cpp
@@ -1,6 +1,6 @@
 #include "gauge.h"
 #include <algorithm>
-namespace legacy { namespace meter {
+namespace acme { namespace meter {
 using namespace std;
 int Gauge::capped() const { return std::max(level, 3); }
 } }
--- gauge.h
+++ gauge.h
@@ -1,4 +1,4 @@
 #pragma once
-namespace legacy { namespace meter {
+namespace acme { namespace meter {
 struct Gauge { int level; int capped() const; };
 } }
--- m.cpp
+++ m.cpp
@@ -1,2 +1,2 @@
 #include "gauge.h"
-int main() { legacy::meter::Gauge g{1}; return g.capped() - 3; }
+int main() { acme::meter::Gauge g{1}; return g.capped() - 3; }
"#;

const FILE_SCOPE: &str = r#"--- gauge.cpp
+++ gauge.cpp
@@ -1,6 +1,6 @@
 #include "gauge.h"
 #include <algorithm>
 using namespace std;
-namespace legacy { namespace meter {
+namespace acme { namespace meter {
 int Gauge::capped() const { return max(level, 3); }
 } }
--- gauge.h
+++ gauge.h
@@ -1,4 +1,4 @@
 #pragma once
-namespace legacy { namespace meter {
+namespace acme { namespace meter {
 struct Gauge { int level; int capped() const; };
 } }
--- m.cpp
+++ m.cpp
@@ -1,2 +1,2 @@
 #include "gauge.h"
-int main() { legacy::meter::Gauge g{1}; return g.capped() - 3; }
+int main() { acme::meter::Gauge g{1}; return g.capped() - 3; }
"#;

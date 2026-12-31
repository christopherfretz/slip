//! WP-1074 (`spec/landed/migrate/WP-1074.md`). A namespace is reopened with a
//! using-directive in it, and a call there finds its function only through that
//! directive. The plan used to refuse the opening (`unkeyed_unit`), as nothing proved in
//! advance what the call finds after the move. Now the opening is written with the
//! directive in its text, and the digest of the image judges the call.
use super::conflict_list::{at, entities, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::*;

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
const OPENING: &str = "-namespace legacy { namespace meter {\n+namespace acme { namespace meter {\n";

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
/// directive brings, and the program would return 98. The digest refuses that image, and
/// one judged pass publishes nothing.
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
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(item)[1..3], ["digest_different", "conflict"], "{item:?}");
    assert_eq!(at(item).0, "gauge.cpp", "{item:?}");
    assert!(entities(item).iter().any(|e| e[0].contains("Gauge::capped")), "{item:?}");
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
    let units = get_field(&run.summary, "units").and_then(Value::as_array).unwrap();
    assert_eq!(units.len(), 3, "{:?}", run.summary);
    eprintln!("UNITS {:?}", run.summary);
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

//! WP-1074 (`spec/landed/migrate/WP-1074.md`). A namespace is reopened with a
//! using-directive in it, and a call there finds its function only through that
//! directive. The plan used to refuse the opening (`unkeyed_unit`), as nothing proved in
//! advance what the call finds after the move. Now the opening is written with the
//! directive in its text, and the digest of the image judges the call.
use super::conflict_list::{at, entities, items, records, what};
use super::conflict_resolutions::file;
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::{report, rows};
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
/// different, and one judged pass publishes nothing. The list has one item, that of the
/// digest, with the class that has to stay. Verify sees the other function too: the call and
/// its holder are findings in that item (WP-1084).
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
    assert_eq!(what(item), ["proof", "digest_different", "gap", "refused"]);
    // The first row that differs is `std::max`, which the image does not call.
    assert_eq!(at(item).0, "stl_algobase.h", "{item:?}");
    assert_eq!(entities(item), [["legacy::meter::Gauge", "subject", "moves"]]);
    let [holder, call] = records(item) else { panic!("{item:?}") };
    assert_eq!(
        [call, holder].map(|of| get_str(of, "kind")),
        [Some("denotes_other"), Some("Changed")]
    );
    assert_eq!([at(call), at(holder)], [("gauge.cpp", 6, 36), ("gauge.cpp", 6, 39)]);
    assert_eq!(get_str(call, "entity"), Some("acme::max(int, int)"));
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

/// The run ends with `conflicts` and the items `listed`: class, kind and place. An item of the
/// digest has what verify's records find in its readers, and each finding is a line `records:`
/// after it, with its kind and place (WP-1084). The run writes no patch, and the program
/// returns 0.
fn refused_as(tag: &str, main: &str, files: Files<'_>, steps: &str, listed: &[&str]) {
    let root = test_root(&format!("wp1074-held-{tag}"));
    let rounds = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, ROUNDS, main, steps, files, (&options, "c++23"), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    let place = |of: &Value| match get_field(of, "place") {
        Some(Value::Null) => "-".into(),
        _ => format!("{}:{}", at(of).0, at(of).1),
    };
    let lines = items(&list).iter().flat_map(|item| {
        let record =
            |of: &Value| format!("records: {} {}", get_str(of, "kind").unwrap(), place(of));
        let mut found: Vec<_> = records(item).iter().map(record).collect();
        found.sort_unstable();
        let [class, kind, ..] = what(item);
        [vec![format!("{class} {kind} {}", place(item))], found].concat()
    });
    assert_eq!(lines.collect::<Vec<_>>(), listed, "{tag}: {list:?}");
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
            &[
                "proof digest_different m.cpp:5",
                "records: Changed m.cpp:5",
                "records: DerivedChanged m.cpp:5",
            ],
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

/// How many units with no key the last round has on both sides.
fn on_two_sides(run: &Run) -> u64 {
    get_u64(rows(&run.summary, "rounds").last().unwrap(), "unnamed_splits").unwrap()
}

/// The lines that the patch writes.
fn written(run: &Run) -> Vec<&str> {
    run.patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")).collect()
}

/// `ext::pick(int)` returns 1, and only a directive brings it.
const PICK: &str = "#pragma once
namespace ext { constexpr int pick(int) { return 1; } }
constexpr int pick(long) { return 2; }
";
const STAY_KEEP: &str = "stay legacy::Keep\n";

/// The program is published. The patch writes the lines `lines` and no other one, and
/// `splits` units with no key are on both sides.
fn written_as(tag: &str, x: &str, main: &str, steps: (&str, usize), splits: u64, lines: &[&str]) {
    let main = format!("#include \"x.h\"\nint main() {{ return {main}; }}\n");
    let run = published(tag, &main, &[("x.h", x)], steps.0, steps.1);
    assert_eq!(written(&run), lines, "{tag}");
    assert_eq!(on_two_sides(&run), splits, "{tag}: {:?}", run.summary);
}

/// `spec/migrate.md` §2.2, Collision. One directive in three openings has one key. Each
/// copy goes with its opening, and the run is no error.
#[test]
fn wp1074_each_copy_of_a_directive_goes_with_its_opening() {
    let x = format!(
        "{PICK}namespace legacy {{ using namespace ::ext; struct Keep {{ int v; }}; }}
namespace legacy {{ using namespace ::ext; }}
namespace legacy {{ constexpr int go() {{ return pick(1); }} }}
"
    );
    let lines = [
        "+int main() { return legacy::Keep{1}.v + acme::go() - 2; }",
        "+namespace acme { using namespace ::ext; }",
        "+namespace acme { constexpr int go() { return ::ext::pick(1); } }",
    ];
    written_as("sides", &x, "legacy::Keep{1}.v + legacy::go() - 2", (STAY_KEEP, 1), 1, &lines);
}

/// The unit is a `static_assert`.
#[test]
fn wp1074_each_copy_of_an_assertion_goes_with_its_opening() {
    let x = "#pragma once
namespace legacy { static_assert(sizeof(int) >= 2, \"\"); struct Keep { int v; }; }
namespace legacy { static_assert(sizeof(int) >= 2, \"\"); struct Move { int w; }; }
";
    let lines = [
        "+int main() { return legacy::Keep{1}.v + acme::Move{2}.w - 3; }",
        "+namespace acme { static_assert(sizeof(int) >= 2, \"\"); struct Move { int w; }; }",
    ];
    let main = "legacy::Keep{1}.v + legacy::Move{2}.w - 3";
    written_as("assertions", x, main, (STAY_KEEP, 1), 1, &lines);
}

/// `spec/harness.md` and `spec/migrate.md` §2.2, Collision: `unnamed_splits` is the number
/// of the units with copies on both sides. Here two assertions have one copy on each side.
#[test]
fn wp1074_two_units_on_two_sides_count_as_two() {
    let x = "#pragma once
namespace legacy { static_assert(sizeof(char) == 1, \"\"); static_assert(sizeof(int) >= 2, \"\"); struct Keep { int v; }; }
namespace legacy { static_assert(sizeof(char) == 1, \"\"); static_assert(sizeof(int) >= 2, \"\"); struct Move { int w; }; }
";
    let lines = [
        "+int main() { return legacy::Keep{1}.v + acme::Move{2}.w - 3; }",
        "+namespace acme { static_assert(sizeof(char) == 1, \"\"); \
         static_assert(sizeof(int) >= 2, \"\"); struct Move { int w; }; }",
    ];
    let main = "legacy::Keep{1}.v + legacy::Move{2}.w - 3";
    written_as("two-assertions", x, main, (STAY_KEEP, 1), 2, &lines);
}

/// The copies are in two files. The readers of the copy that stays have a stale row and
/// are accepted, and the reader of the other one has none.
#[test]
fn wp1074_the_copies_of_a_directive_are_in_two_files() {
    let files = [
        ("ext.h", "#pragma once\nnamespace ext { constexpr int unit() { return 1; } }\n"),
        (
            "a.h",
            "#pragma once
#include \"ext.h\"
namespace legacy { using namespace ::ext; struct Keep { int v = unit(); }; }
",
        ),
        (
            "b.h",
            "#pragma once
#include \"ext.h\"
namespace legacy { using namespace ::ext; inline int twice() { return 2 * unit(); } }
",
        ),
        ("a.cpp", "#include \"a.h\"\nint of_a() { return legacy::Keep{}.v; }\n"),
        ("b.cpp", "#include \"b.h\"\nint of_b() { return legacy::twice(); }\n"),
    ];
    let main = "#include \"a.h\"
#include \"b.h\"
int of_a();
int of_b();
int main() { return legacy::Keep{}.v + legacy::twice() + of_a() + of_b() - 6; }
";
    let run = published("files", main, &files, STAY_KEEP, 1);
    assert_eq!(on_two_sides(&run), 1);
    let lines = [
        "+int of_b() { return acme::twice(); }",
        "+namespace acme { using namespace ::ext; inline int twice() { return 2 * ::ext::unit(); } }",
        "+int main() { return legacy::Keep{}.v + acme::twice() + of_a() + of_b() - 6; }",
    ];
    assert_eq!(written(&run), lines);
    assert_eq!(accepted(&run.summary), BTreeSet::from(["a.cpp", "b.cpp", "m.cpp"]));
    let publication = rows(&run.summary, "rounds").last().unwrap().get("publication").unwrap();
    assert_eq!(get_u64(publication, "unverified"), Some(2), "{publication:?}");
    let control = report(&run.summary).get("judged_control").unwrap();
    let stale = rows(control, "unverified").iter().map(|reader| {
        assert_eq!(get_str(reader, "reasons"), Some("stale"), "{reader:?}");
        assert_eq!(reader.get("accepted"), Some(&Value::Bool(true)), "{reader:?}");
        get_str(reader, "main").unwrap().rsplit('/').next().unwrap()
    });
    assert_eq!(stale.collect::<BTreeSet<_>>(), BTreeSet::from(["a.cpp", "m.cpp"]));
}

/// No step. A read-only header names the class of one opening, which stays for it, and
/// `k` stays too. The plan moves the opening that has only the directive, and `k` gets the
/// name of its function. The second judgment leaves that opening as it is, for nothing
/// needs it to move. `Other` moves, and the run is no error.
#[test]
fn wp1074_a_read_only_header_keeps_one_of_two_openings() {
    let x = "#pragma once
namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace legacy { using namespace ::ext; struct S { int s; }; }
namespace legacy { using namespace ::ext; }
namespace legacy { constexpr int k() { return h(1); } }
";
    let reader = "#pragma once
#include \"../x.h\"
inline int use() { legacy::S s{1}; return s.s; }
";
    let files = [
        ("x.h", x),
        ("dep/r.h", reader),
        ("o.h", "#pragma once\nnamespace legacy { struct Other { int o = 0; }; }\n"),
    ];
    let main = "#include \"dep/r.h\"
#include \"o.h\"
int main() { return use() + legacy::k() + legacy::Other{}.o - 2; }
";
    // The stayers are `S` and `k`, for the read-only header.
    let run = published("read-only", main, &files, "", 2);
    let lines = [
        "+int main() { return use() + legacy::k() + acme::Other{}.o - 2; }",
        "+namespace acme { struct Other { int o = 0; }; }",
        "+namespace legacy { constexpr int k() { return ::ext::h(1); } }",
    ];
    assert_eq!(written(&run), lines);
    assert_eq!(on_two_sides(&run), 1);
    // The read-only header finds `x.h` beside its directory, so only the patched sources
    // are the image.
    apply(&run.root);
    assert_eq!(value_of(&run.root, "src", &["m.cpp"], "c++23"), 0, "{}", run.patch);
}

/// Controls. All copies are on one side, or the other copy is read-only.
#[test]
fn wp1074_copies_on_one_side_are_no_split() {
    let x = format!(
        "{PICK}namespace legacy {{ using namespace ::ext; struct Keep {{ int v; }}; }}
namespace legacy {{ using namespace ::ext; struct Also {{ int w = pick(1); }}; }}
namespace legacy {{ struct Move {{ int m = 0; }}; }}
"
    );
    let main = "legacy::Keep{1}.v + legacy::Also{}.w + legacy::Move{}.m - 2";
    let stays = "stay legacy::Keep\nstay legacy::Also\n";
    // The two classes, and the directive once.
    let lines = [
        "+int main() { return legacy::Keep{1}.v + legacy::Also{}.w + acme::Move{}.m - 2; }",
        "+namespace acme { struct Move { int m = 0; }; }",
    ];
    written_as("both-stay", &x, main, (stays, 3), 0, &lines);
    let lines = [
        "+int main() { return acme::Keep{1}.v + acme::Also{}.w + acme::Move{}.m - 2; }",
        "+namespace acme { using namespace ::ext; struct Keep { int v; }; }",
        "+namespace acme { using namespace ::ext; struct Also { int w = pick(1); }; }",
        "+namespace acme { struct Move { int m = 0; }; }",
    ];
    written_as("both-move", &x, main, ("", 0), 0, &lines);

    let fixed = "namespace legacy { using namespace ::ext; struct Fixed { int f = pick(1); }; }\n";
    let x = "#pragma once
#include \"dep/r.h\"
namespace legacy { using namespace ::ext; inline int go() { return pick(1); } }
";
    let files = [("dep/r.h", &*format!("{PICK}{fixed}")), ("x.h", x)];
    let main = "#include \"x.h\"\nint main() { return legacy::Fixed{}.f + legacy::go() - 2; }\n";
    // `Fixed` stays, for it is read-only.
    let run = published("read-only-copy", main, &files, "", 1);
    let lines = [
        "+int main() { return legacy::Fixed{}.f + acme::go() - 2; }",
        "+namespace acme { using namespace ::ext; inline int go() { return ::ext::pick(1); } }",
    ];
    assert_eq!(written(&run), lines);
    assert_eq!(on_two_sides(&run), 0);
}

/// Three openings with the directive: each is renamed iff its member moves.
#[test]
fn wp1074_three_copies_go_two_ways() {
    let opening = |name: &str| {
        format!(
            "namespace legacy {{ using namespace ::ext; struct {name} {{ int v = pick(1); }}; }}\n"
        )
    };
    let x = format!("{PICK}{}{}{}", opening("A"), opening("B"), opening("C"));
    let main = "legacy::A{}.v + legacy::B{}.v + legacy::C{}.v - 3";
    for (steps, stays) in [("stay legacy::A\nstay legacy::C\n", "AC"), ("stay legacy::B\n", "B")] {
        let tag = format!("three-{stays}");
        let main = format!("#include \"x.h\"\nint main() {{ return {main}; }}\n");
        let run = published(&tag, &main, &[("x.h", &x)], steps, stays.len());
        assert_eq!(on_two_sides(&run), 1, "{tag}");
        for name in ["A", "B", "C"] {
            let renamed = format!("+namespace acme {{ using namespace ::ext; struct {name} ");
            assert_eq!(run.patch.contains(&renamed), !stays.contains(name), "{tag}: {}", run.patch);
        }
    }
}

/// The two openings are nested.
#[test]
fn wp1074_the_openings_of_the_copies_are_nested() {
    let x = format!(
        "{PICK}namespace legacy {{ namespace inner {{ using namespace ::ext; \
         struct Keep {{ int v = pick(1); }}; }} }}
namespace legacy {{ namespace inner {{ using namespace ::ext; \
         inline int go() {{ return pick(1); }} }} }}
"
    );
    let main = "legacy::inner::Keep{}.v + legacy::inner::go() - 2";
    let lines = [
        "+int main() { return legacy::inner::Keep{}.v + acme::inner::go() - 2; }",
        "+namespace acme { namespace inner { using namespace ::ext; \
         inline int go() { return ::ext::pick(1); } } }",
    ];
    written_as("nested", &x, main, ("stay legacy::inner::Keep\n", 1), 1, &lines);
}

/// Control. In an opening with a member of each side the directive moves, as the one of
/// the other opening does.
#[test]
fn wp1074_the_directive_of_a_mixed_opening_moves() {
    let x = format!(
        "{PICK}namespace legacy {{ using namespace ::ext; struct Keep {{ int v = pick(1); }}; \
         struct Move {{ int w = pick(1); }}; }}
namespace legacy {{ using namespace ::ext; struct Other {{ int o = pick(1); }}; }}
"
    );
    let main = "legacy::Keep{}.v + legacy::Move{}.w + legacy::Other{}.o - 3";
    let lines = [
        "+int main() { return legacy::Keep{}.v + acme::Move{}.w + acme::Other{}.o - 3; }",
        "+namespace acme { using namespace ::ext; } namespace legacy { struct Keep { int v = \
         ::ext::pick(1); }; } namespace acme { struct Move { int w = pick(1); }; }",
        "+namespace acme { using namespace ::ext; struct Other { int o = pick(1); }; }",
    ];
    written_as("mixed", &x, main, (STAY_KEEP, 1), 0, &lines);
}

/// `rate` is another function without the directive. `Keep` stays, and the namespace that
/// its directive names moves. `get` and `go` hold the calls.
fn rated(directive: &str, get: &str, call: &str) -> String {
    format!(
        "namespace tools {{ constexpr int rate(int) {{ return 2; }} }}
namespace legacy {{ namespace tools {{ constexpr int rate(int) {{ return 1; }} }} }}
namespace legacy {{ {directive} struct Keep {{ {get} }}; }}
namespace legacy {{ {directive} inline int go() {{ return {call}; }} }}
"
    )
}

const USE_TOOLS: &str = "#define USE_TOOLS using namespace tools;\n#define CALL rate(1)\n";
const GET: &str = "int get() const { return rate(1); }";

/// The staying copy of `using namespace tools` finds another namespace in the image. The
/// call of the class that stays gets the name of its function, so the value is the same.
/// From a read-only macro the directive is in an opening with a member of each side, and
/// both copies move.
#[test]
fn wp1074_a_call_whose_directive_means_another_namespace_is_spelled() {
    let main = "legacy::Keep{}.get() + legacy::go() - 2";
    let spelled = "struct Keep { int get() const { return ::acme::tools::rate(1); } };";
    let tools = "+namespace acme { namespace tools { constexpr int rate(int) { return 1; } } }";
    let returns = "+int main() { return legacy::Keep{}.get() + acme::go() - 2; }";
    let x = format!("#pragma once\n{}", rated("using namespace tools;", GET, "rate(1)"));
    let keep = format!("+namespace legacy {{ using namespace tools; {spelled} }}");
    let go = "+namespace acme { using namespace tools; inline int go() { return \
              ::acme::tools::rate(1); } }";
    written_as("tools", &x, main, (STAY_KEEP, 1), 1, &[returns, tools, &keep, go]);

    let x = format!("#pragma once\n#include \"dep/use.h\"\n{}", rated("USE_TOOLS", GET, "rate(1)"));
    let main = format!("#include \"x.h\"\nint main() {{ return {main}; }}\n");
    let files = [("dep/use.h", USE_TOOLS), ("x.h", &x)];
    let run = published("tools-macro", &main, &files, STAY_KEEP, 1);
    let keep = format!(
        "+namespace acme {{ USE_TOOLS }} namespace legacy {{ {spelled} }} namespace acme {{ }}"
    );
    let go = "+namespace acme { USE_TOOLS inline int go() { return rate(1); } }";
    assert_eq!(written(&run), [returns, tools, &keep, go]);
    assert_eq!(on_two_sides(&run), 0);
}

/// The same where the call cannot be spelled: its text is in a read-only macro, or its
/// argument is dependent. The image would call another function, and nothing is published.
#[test]
fn wp1074_a_call_that_the_moved_directive_changes_is_an_item() {
    let main = |get: &str| {
        format!(
            "#include \"x.h\"\nint main() {{ return legacy::Keep{{}}.{get} + legacy::go() - 2; }}\n"
        )
    };
    let dependent = "template <class T> int get(T t) const { return rate(t); }";
    let in_macro = "int get() const { return CALL; }";
    let differs = "proof digest_different x.h:5";
    let [added, changed] = ["records: Added x.h:5", "records: Changed x.h:5"];
    let cases: [([&str; 5], &[&str]); 4] = [
        (
            ["macro-t", "USE_TOOLS", dependent, "rate(1)", "get(1)"],
            &["spelling sema_undeclared_var_use x.h:5"],
        ),
        (
            ["macro-c", "USE_TOOLS", in_macro, "CALL", "get()"],
            &["spelling sema_undeclared_var_use use.h:2"],
        ),
        (
            ["text-t", "using namespace tools;", dependent, "rate(1)", "get(1)"],
            &[differs, added, changed, "records: DerivedChanged x.h:5"],
        ),
        (
            ["text-c", "using namespace tools;", in_macro, "CALL", "get()"],
            &[differs, added, changed],
        ),
    ];
    for ([tag, directive, get, call, by], listed) in cases {
        let x = format!("#pragma once\n#include \"dep/use.h\"\n{}", rated(directive, get, call));
        refused_as(tag, &main(by), &[("dep/use.h", USE_TOOLS), ("x.h", &x)], STAY_KEEP, listed);
    }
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

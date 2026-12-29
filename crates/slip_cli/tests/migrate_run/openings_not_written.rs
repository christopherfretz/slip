//! WP-980, `spec/landed/migrate/WP-980.md`: a judged run whose movers stay for an
//! opening that is not written publishes nothing. Each such opening is one item of the
//! list, with a `stay` line for each mover, and the run with these lines publishes.
//!
//! `--back-out` still publishes with movers that nobody declared, so its patch is the one
//! that the lines have to give.
use super::conflict_list::{at, entities, id, items, strings, what};
use super::conflict_resolutions::{file, steps};
use super::refused_openings::{ASSUME, FN, Files, LISTED, MASK, STANDARDS, TABLE, command, header};
use super::wp463_ladders::{report, rows};
use super::*;

const JUDGED: &[&str] = &["--judged-control", "--judge-rounds", "40"];
const GAP: [&str; 4] = ["spelling", "opening_not_written", "gap", "refused"];
/// One invocation writes two openings, and no cut parts them.
const TWO_OPENINGS: &str = "#define OPEN namespace legacy
#define BOTH(N) OPEN { } namespace N { void f() {} }
BOTH(legacy)
";
const USER: &str = "namespace legacy { void f(); }\nint main() { legacy::f(); }\n";
/// A name that the new namespace has already.
const TAKEN: &str = "namespace acme { struct T { int v; }; }\nnamespace legacy { struct T {}; }\n";
/// The refusal of the opening names `Mask` and not `Other`.
const NAMED: &str = "#define BOTH class Fn; class Mask;\nBOTH\n";
const OTHER: &str = "class Other {\npublic:\n  int o = 1;\n};\n";
const SIZES: &str = "#pragma once
namespace legacy {
class Mask;
class Other;
int size(const Mask &);
int size(const Other &);
}
";
const SIZE: &str = "int legacy::size(const Mask &m) { return m.bits; }
int legacy::size(const Other &m) { return m.o; }
";

const MORE: &str = "#include \"c.h\"\n#include \"b.h\"\n#include \"g.h\"\n";

/// How a run ended.
struct Ran {
    code: i32,
    out: String,
    summary: Value,
    patch: Option<Vec<u8>>,
    list: Option<Value>,
}

/// A run in a new directory, with a steps file if there is one.
fn ran(root: &Path, files: &Files, standard: &str, options: &[&str], lines: Option<&str>) -> Ran {
    let mut args = command(root, files, standard, options);
    if let Some(lines) = lines {
        let steps = root.join("steps");
        fs::write(&steps, lines).unwrap();
        args.extend(["--steps".into(), steps.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    let read = |name: &str| fs::read(root.join(name)).ok();
    let value = |bytes: Vec<u8>| json::parse(&bytes).unwrap();
    let summary = value(read("summary.json").unwrap_or_else(|| panic!("{out}\n{err}")));
    let list = read("rounds/conflicts.json").map(value);
    Ran { code, out, summary, patch: read("final.patch"), list }
}

impl Ran {
    /// Nothing is published. The items of the list.
    fn refused(&self) -> &[Value] {
        assert_eq!((self.code, &self.patch), (1, &None), "{}", self.out);
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("conflicts"), "{}", self.out);
        items(self.list.as_ref().unwrap())
    }

    fn published(&self) -> &[u8] {
        assert_eq!((self.code, &self.list), (0, &None), "{}", self.out);
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"), "{}", self.out);
        self.patch.as_deref().unwrap()
    }

    /// The number of openings and the movers, as the summary has them.
    fn not_written(&self) -> (u64, Vec<&str>) {
        let count = get_u64(&self.summary, "openings_not_written").unwrap();
        (count, strings(&self.summary, "openings_not_written_movers"))
    }

    /// How many units the census has under `rule`.
    fn by(&self, rule: &str) -> u64 {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        get_u64(get_field(census, "by_rule").unwrap(), rule).unwrap_or(0)
    }

    /// The units that the rule of WP-726 kept back, in all its plans.
    fn held(&self) -> usize {
        let plans = rows(report(&self.summary), "unwritten_openings").iter();
        plans.map(|plan| rows(plan, "units").len()).sum()
    }
}

fn stay(mover: &str) -> String {
    format!("stay {mover}")
}

/// The item of an opening: where it is, the refusal, and what stays for it.
#[track_caller]
fn is_gap(item: &Value, place: (&str, u64, u64), refusal: &str, movers: &[&str]) {
    assert_eq!((what(item), at(item)), (GAP, place), "{item:?}");
    assert_eq!(get_str(item, "message"), Some(refusal));
    let expected: Vec<_> = movers.iter().map(|mover| [*mover, "subject", "stays"]).collect();
    assert_eq!(entities(item), expected);
    let lines: Vec<_> = movers.iter().map(|mover| stay(mover)).collect();
    let expected: Vec<_> = lines.iter().map(|line| [Some("stay"), Some(&**line), None]).collect();
    assert_eq!(steps(item), expected);
    for step in rows(item, "resolutions") {
        assert_eq!(step.get("workaround"), Some(&Value::Bool(true)), "{item:?}");
    }
}

/// The run keeps `movers` back and publishes nothing. `check` has its items. The lines that
/// it proposes are the movers', and with them a run publishes what `--back-out` does.
#[track_caller]
fn two_passes(tag: &str, files: &Files, extra: &[&str], movers: &[&str], check: impl Fn(&[Value])) {
    for standard in STANDARDS {
        let root = |pass: &str| test_root(&format!("wp980-{tag}-{pass}-{standard}"));
        let options = [JUDGED, extra].concat();
        let first_root = root("first");
        let first = ran(&first_root, files, standard, &options, None);
        check(first.refused());
        let mut sorted = movers.to_vec();
        sorted.sort_unstable();
        assert_eq!(first.not_written(), (first.refused().len() as u64, sorted));
        assert_eq!((first.held(), first.by("S6:pin")), (movers.len(), movers.len() as u64));
        let lines: String = movers.iter().map(|mover| stay(mover) + "\n").collect();
        assert_eq!(file(&first_root, "steps.proposed"), lines, "{tag} {standard}");

        let second = ran(&root("second"), files, standard, &options, Some(&lines));
        let by_itself = [&options[..], &["--back-out"]].concat();
        let before = ran(&root("before"), files, standard, &by_itself, None);
        assert_eq!(before.held(), movers.len(), "{tag} {standard}");
        assert!(second.published() == before.published(), "{tag} {standard}: {}", second.out);
        assert_eq!(second.not_written(), (0, vec![]));
        let declared = movers.len() as u64;
        assert_eq!((second.held(), second.by("S6:pin"), second.by("S3:policy")), (0, 0, declared));
        assert!(second.out.contains(&format!(", declared stays {declared}, waived 0\n")));
        assert_eq!(get_str(&second.summary, "plan_state"), Some("declared_partial"));
    }
}

/// §1, §2: the program of WP-726 whose function has a declaration in another file.
#[test]
fn wp980_an_opening_that_is_not_written_is_an_item_and_its_line_publishes() {
    let files = vec![("m.cpp", TWO_OPENINGS.into()), ("b.cpp", USER.into())];
    two_passes("one", &files, &[], &["legacy::f()"], |items| {
        let [item] = items else { panic!("{items:?}") };
        is_gap(item, ("m.cpp", 3, 1), "include_split", &["legacy::f()"]);
    });
}

/// The files of the first step of WP-726: the refusal of `a.h` names `Mask` alone.
fn named() -> Files {
    let mut files = header(&[NAMED, FN, MASK, OTHER].concat(), false);
    let main =
        "int main() { return legacy::size(legacy::Mask()) + legacy::size(legacy::Other()); }\n";
    let main = ["#include \"a.h\"\n#include \"c.h\"\n", SIZE, main].concat();
    files.extend([("c.h", SIZES.into()), ("m.cpp", main)]);
    files
}

/// §1: only the movers that the refusal names stay in the first step, and only they have
/// a line. `Other` is in the same opening and moves.
#[test]
fn wp980_the_first_step_proposes_only_what_the_refusal_names() {
    two_passes("named", &named(), &[], &["legacy::Mask"], |items| {
        let [item] = items else { panic!("{items:?}") };
        is_gap(item, ("a.h", 3, 11), "stay_not_honoured", &["legacy::Mask"]);
    });
}

/// §1: two openings are two items, and one of them keeps two movers back.
#[test]
fn wp980_two_openings_are_two_items_with_a_line_for_each_mover() {
    let mut files = named();
    let main = files.pop().unwrap().1.replace(
        "int main() { return",
        "int far(const legacy::Two &t) { return t.t; }\nint far(const legacy::Six &t) { return t.s; }
int main() { return far(legacy::Two()) + far(legacy::Six()) +",
    );
    let kind = "#pragma once\nnamespace legacy {\nenum class Kind {
#define HANDLE_VALUE(Name) Name##Val,\n#include \"table.def\"\n};\n}\n";
    let b = "#pragma once\n#include \"dep.h\"\n#include \"kind.h\"\nnamespace legacy {\nclass Fn;
class Two { public: int t = 1; };\nclass Six { public: int s = 1; };\n}\n";
    let g = "#pragma once\nnamespace legacy {\nclass Two;\nclass Six;\n}
int far(const legacy::Two &);\nint far(const legacy::Six &);\n";
    files.extend([
        ("b.h", b.into()),
        ("g.h", g.into()),
        ("kind.h", kind.into()),
        ("table.def", TABLE.into()),
        ("m.cpp", main.replace("#include \"c.h\"\n", MORE)),
    ]);
    let movers = ["legacy::Mask", "legacy::Two", "legacy::Six"];
    two_passes("two", &files, &[], &movers, |items| {
        let [a, b] = items else { panic!("{items:?}") };
        is_gap(a, ("a.h", 3, 11), "stay_not_honoured", &movers[..1]);
        let refusal = "stay_not_honoured: placement:conditional_arm_changes_scope";
        is_gap(b, ("b.h", 4, 11), refusal, &movers[1..]);
        assert_ne!(id(a), id(b));
    });
}

/// §1: an opening that is refused in two plans is one item with the movers of both.
#[test]
fn wp980_an_opening_refused_twice_is_one_item() {
    let low = "class Low {\n  friend class Mask;\npublic:\n  int l = 1;\n};\n";
    let again = LISTED.replace("list.def", "low.def");
    let mut files = header(&[LISTED, &again, FN, MASK, low, OTHER].concat(), false);
    let main = "int main() { return legacy::size(legacy::Mask()) + legacy::size(legacy::Other()) \
                + legacy::Low().l; }\n";
    let main = ["#include \"a.h\"\n#include \"c.h\"\n", SIZE, main].concat();
    files.extend([("low.def", "ITEM(Low)\nITEM(Other)\n#undef ITEM\n".into())]);
    files.extend([("c.h", SIZES.into()), ("m.cpp", main)]);
    let movers = ["legacy::Mask", "legacy::Other"];
    two_passes("again", &files, &[ASSUME], &movers, |items| {
        let [item] = items else { panic!("{items:?}") };
        is_gap(item, ("a.h", 3, 11), "stay_not_honoured", &movers);
    });
}

/// §1: beside a reader that is refused for a collision the opening is an item too. That
/// reader's item is what it is where no opening is refused.
#[test]
fn wp980_an_opening_is_listed_beside_a_collision() {
    let whole = "namespace legacy { void f() {} }\n";
    for standard in STANDARDS {
        let list = |tag: &str, m: &str| {
            let files = vec![("m.cpp", m.into()), ("b.cpp", USER.into()), ("c.cpp", TAKEN.into())];
            let root = test_root(&format!("wp980-collision-{tag}-{standard}"));
            let run = ran(&root, &files, standard, JUDGED, None);
            (run.refused().to_vec(), run.not_written().0, file(&root, "steps.proposed"))
        };
        let (both, count, lines) = list("both", TWO_OPENINGS);
        let [collision, gap] = &both[..] else { panic!("{both:?}") };
        is_gap(gap, ("m.cpp", 3, 1), "include_split", &["legacy::f()"]);
        assert_eq!((count, lines.ends_with("\nstay legacy::f()\n")), (1, true), "{lines}");

        let (alone, count, line) = list("alone", whole);
        let [expected] = &alone[..] else { panic!("{alone:?}") };
        assert_eq!((count, line + "stay legacy::f()\n"), (0, lines));
        assert_eq!(what(collision)[0], "collision/declaration");
        assert_eq!(what(collision), what(expected));
        for key in ["id", "evidence"] {
            assert_eq!(get_str(collision, key), get_str(expected, key), "{key}");
        }
    }
}

/// §3: the lines of the steps file are asked before the rule. Where nothing is kept back
/// the run publishes as before.
#[test]
fn wp980_a_run_that_keeps_nothing_back_publishes() {
    let main = "#include \"a.h\"\nint main() { return legacy::Mask().bits; }\n";
    let mut files = header(&[FN, MASK].concat(), false);
    files.push(("m.cpp", main.into()));
    for standard in STANDARDS {
        let root = |tag: &str| test_root(&format!("wp980-nothing-{tag}-{standard}"));
        let now = ran(&root("now"), &files, standard, JUDGED, None);
        let before = [JUDGED, &["--back-out"]].concat();
        let before = ran(&root("before"), &files, standard, &before, None);
        assert!(now.published() == before.published(), "{}", now.out);
        assert_eq!((now.not_written(), now.by("S6:pin")), ((0, vec![]), 0));
        assert_eq!(
            report(&now.summary).get("judged_control").unwrap().get("openings_not_written"),
            None
        );
    }
}

/// §3: the ladders without the judged control keep the mover back and publish.
#[test]
fn wp980_the_ladders_still_publish_what_the_rule_leaves() {
    let ladders = ["--site-ladders", "--judge-rounds", "20"];
    let files = vec![("m.cpp", TWO_OPENINGS.into()), ("b.cpp", USER.into())];
    for standard in STANDARDS {
        let root = test_root(&format!("wp980-ladders-{standard}"));
        let run = ran(&root, &files, standard, &ladders, None);
        let patch = String::from_utf8(run.published().to_vec()).unwrap();
        assert!(patch.contains("\n+#define OPEN namespace acme\n"), "{patch}");
        assert_eq!((run.held(), run.by("S6:pin")), (1, 1));
        assert_eq!(get_field(&run.summary, "openings_not_written"), None);
    }
}

mod zz_review_820;

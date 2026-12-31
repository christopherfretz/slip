//! WP-980, `spec/landed/migrate/WP-980.md`: a judged run whose movers stay for an
//! opening that is not written publishes nothing. Each such opening is one item of the
//! list, with a `stay` line for each mover, and the run with these lines publishes.
//!
//! `--back-out` still publishes with movers that nobody declared, so its patch is the one
//! that the lines have to give.
use super::conflict_list::{at, entities, id, items, strings, what};
use super::conflict_resolutions::{file, steps};
use super::one_pass::by_compiler;
use super::refused_openings::{ASSUME, FN, Files, LISTED, MASK, STANDARDS, TABLE, command, header};
use super::stay_spreads::after_stay;
use super::wp463_ladders::{report, rows};
use super::*;
use std::collections::BTreeSet;

/// The one pass, which the outcome digest judges.
const JUDGED: &[&str] = &["--judged-control", "--outcome-digest", "only", "--judge-rounds", "40"];
const GAP: [&str; 4] = ["spelling", "opening_not_written", "gap", "refused"];
/// One invocation writes two openings, and no cut parts them.
pub(super) const TWO_OPENINGS: &str = "#define OPEN namespace legacy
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
    go(root, command(root, files, standard, options), lines)
}

fn go(root: &Path, mut args: Vec<OsString>, lines: Option<&str>) -> Ran {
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
    Ran { code, out: out + &err, summary, patch: read("final.patch"), list }
}

/// A run that publishes nothing for an opening, the lines that it proposes, and the run
/// of the same command with these lines as the steps file.
struct Twice {
    first: Ran,
    lines: String,
    second: Ran,
}

/// §2: the run with the proposed lines ends with exit 0, it publishes byte for byte what
/// `--back-out` does, where the rule keeps the movers back by itself, and it has no line
/// to propose. The two runs are of one directory, as a person's are: the id of an entity
/// that is local to a file is of the file's whole path.
#[track_caller]
fn proposed_lines_publish(tag: &str, files: &Files, standard: &str, options: &[&str]) -> Twice {
    let root = |pass: &str| test_root(&format!("wp980-{tag}-{pass}-{standard}"));
    let now = root("now");
    let args = command(&now, files, standard, options);
    let first = go(&now, args.clone(), None);
    first.refused();
    let lines = file(&now, "steps.proposed");
    let second = go(&now, args, Some(&lines));
    let by_itself = [options, &["--back-out"]].concat();
    let before = ran(&root("before"), files, standard, &by_itself, None);
    let at = format!("{tag} {standard}: {lines}");
    assert!(second.code == 0 && before.code == 0, "{at}{}{}", second.out, before.out);
    assert!(second.published() == before.published(), "{at}{}", second.out);
    assert_eq!(second.not_written(), (0, vec![]), "{at}");
    assert!(!now.join("rounds/steps.proposed").exists(), "{at}");
    // The same movers stay in both, and the lines name each of them.
    let stay = |run: &Ran| run.by("S6:pin") + run.by("S3:policy");
    assert_eq!(stay(&second), stay(&before), "{at}");
    Twice { first, lines, second }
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
        let options = [JUDGED, extra].concat();
        let Twice { first, lines, second } = proposed_lines_publish(tag, files, standard, &options);
        check(first.refused());
        let mut sorted = movers.to_vec();
        sorted.sort_unstable();
        let gaps = first.refused().iter().filter(|i| get_str(i, "class") != Some("stay")).count();
        assert_eq!(first.not_written(), (gaps as u64, sorted));
        assert_eq!((first.held(), first.by("S6:pin")), (movers.len(), movers.len() as u64));
        let expected: String = movers.iter().map(|mover| stay(mover) + "\n").collect();
        assert_eq!(lines, expected, "{tag} {standard}");
        let declared = movers.len() as u64;
        assert_eq!((second.held(), second.by("S6:pin"), second.by("S3:policy")), (0, 0, declared));
        // No reader is waived, and none is accepted for a text or over the records.
        let said = second.out.lines().find(|line| line.starts_with("moved ")).unwrap();
        let start = format!(", declared stays {declared}, waived 0; ");
        let end =
            " equal, 0 equal_in_core, 0 refused_over_records, 0 records_accept_digest_unknown";
        assert!(said.contains(&start) && said.ends_with(end), "{tag} {standard}: {said}");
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
        // `Low` has a friend line for `Mask`, which stays for the opening (WP-1068).
        let items = after_stay(items, ("legacy::Mask", "S6", 1));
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

/// §1: with `only` the digest judges each reader and no compiler is asked (WP-984). A reader
/// that it accepts for its texts, by the rule or by the line, one whose digest is equal, and
/// these together publish nothing past an opening whose stays nobody declared.
#[test]
fn wp980_what_only_accepts_does_not_publish_past_an_opening() {
    let spelled = "inline void report(const char *) {}
#define CHECK(x) do { if (!(x)) { report(\"failed: \" #x); } } while (false)
namespace legacy { inline bool ok() { return true; } }
int checked() { CHECK(legacy::ok()); return 0; }
";
    let name = "inline void print(const char *) {}
template <class T> void named() { print(__PRETTY_FUNCTION__); }
namespace legacy { struct U { int n; }; }
int says() { named<legacy::U>(); return 0; }
";
    // The records refuse it, and its digest is equal.
    let equal = "#define SHARED part::shared
namespace legacy::part::shared { class Info { public: int v() const { return 1; } }; }
namespace legacy::part::shared { struct Own { int n; }; }
namespace legacy {
using namespace SHARED;
int own(const Info *i) { return i ? i->v() : Own{0}.n; }
}
int own() { return legacy::own(nullptr); }
";
    let line = "waive-class name-text \"names in the log only\"\n";
    for standard in STANDARDS {
        for (tag, more, lines) in [
            ("spelled", &[spelled][..], None),
            ("name", &[name], Some(line)),
            ("equal", &[equal], None),
            ("all", &[spelled, name, equal], Some(line)),
        ] {
            let mut files: Files = vec![("m.cpp", TWO_OPENINGS.into()), ("b.cpp", USER.into())];
            let mains = ["c.cpp", "d.cpp", "e.cpp"];
            files.extend(mains.into_iter().zip(more).map(|(main, text)| (main, (*text).into())));
            let now = test_root(&format!("wp980-only-{tag}-{standard}"));
            let args = command(&now, &files, standard, JUDGED);
            let first = go(&now, args.clone(), lines);
            let gap = |item: &&Value| what(item) == GAP;
            let gaps: Vec<_> = first.refused().iter().filter(gap).collect();
            let [item] = gaps[..] else { panic!("{tag}: {}", first.out) };
            is_gap(item, ("m.cpp", 3, 1), "include_split", &["legacy::f()"]);
            assert_eq!(first.not_written(), (1, vec!["legacy::f()"]), "{tag}");
            // The digest accepts each of these readers, so the opening alone is in the way.
            let split = get_field(&first.summary, "decided_by_digest_as").unwrap();
            let core = get_field(split, "equal_in_core").unwrap();
            let core = ["spelled_text", "name_text"].map(|key| get_u64(core, key).unwrap());
            let has = |text: &str| u64::from(more.contains(&text));
            assert_eq!(core, [has(spelled), has(name)], "{tag}: {}", first.out);
            for key in ["refused_over_records", "records_accept_digest_unknown"] {
                let of = get_field(&first.summary, key).unwrap();
                assert_eq!(get_u64(of, "readers"), Some(0), "{tag}: {}", first.out);
            }
            // With the stay declared it publishes.
            let declared = format!("{}stay legacy::f()\n", lines.unwrap_or_default());
            let second = go(&now, args, Some(&declared));
            assert!(!second.published().is_empty(), "{tag}: {}", second.out);
        }
    }
}

/// §1: verify's records refuse a reader and its outcome digest accepts it (WP-979), so no
/// reader is against the image. The opening still ends the run, and its line publishes.
#[test]
fn wp980_an_equal_digest_does_not_publish_past_an_opening() {
    // The argument becomes `(const ::legacy::Fn &)`, and the message has its text.
    let message = "#include \"dep.h\"
#define TEXT(...) TEXT_I(__VA_ARGS__)
#define TEXT_I(...) #__VA_ARGS__
#define METHOD(R, name, args) \\
  static_assert(true, TEXT(args) \" should be in parentheses.\"); R name args const { return R(); }
namespace legacy { struct Ctx { METHOD(bool, blocked, (const Fn &)) }; }
int ctx(const legacy::Fn &f) { return legacy::Ctx().blocked(f); }
";
    let digest = ["--judged-control", "--outcome-digest", "first", "--judge-rounds", "40"];
    let whole = "namespace legacy { void f() {} }\n";
    for standard in STANDARDS {
        let files =
            |m: &str| vec![("m.cpp", m.into()), ("b.cpp", USER.into()), ("c.cpp", message.into())];
        let root = |tag: &str| test_root(&format!("wp980-digest-{tag}-{standard}"));
        let overruled =
            |run: &Ran| get_u64(&run.summary, "decided_by_digest_over_records").unwrap();
        // Without the opening the digest publishes.
        let alone = ran(&root("alone"), &files(whole), standard, &digest, None);
        assert!(!alone.published().is_empty() && overruled(&alone) == 1, "{}", alone.out);

        let now = root("now");
        let args = command(&now, &files(TWO_OPENINGS), standard, &digest);
        let first = go(&now, args.clone(), None);
        let [item] = first.refused() else { panic!("{}", first.out) };
        is_gap(item, ("m.cpp", 3, 1), "include_split", &["legacy::f()"]);
        assert_eq!((first.not_written(), overruled(&first)), ((1, vec!["legacy::f()"]), 1));
        let lines = file(&now, "steps.proposed");
        assert_eq!(lines, "stay legacy::f()\n");
        let second = go(&now, args, Some(&lines));
        assert!(!second.published().is_empty(), "{}", second.out);
        assert_eq!((second.not_written(), overruled(&second)), ((0, vec![]), 1));
    }
}

/// §1: only a text that the preprocessor made from an edited name differs in a reader, and
/// the rule for such texts accepts it (WP-982). The opening still ends the run, and its line
/// publishes.
#[test]
fn wp980_a_spelled_text_does_not_publish_past_an_opening() {
    let message = "inline void report(const char *) {}
#define CHECK(x) do { if (!(x)) { report(\"failed: \" #x); } } while (false)
namespace legacy { inline bool ok() { return true; } }
int checked() { CHECK(legacy::ok()); return 0; }
";
    let whole = "namespace legacy { void f() {} }\n";
    for standard in STANDARDS {
        let files =
            |m: &str| vec![("m.cpp", m.into()), ("b.cpp", USER.into()), ("c.cpp", message.into())];
        let root = |tag: &str| test_root(&format!("wp980-spelled-{tag}-{standard}"));
        // Readers and rows that the rule accepts, and the readers that an equal digest does.
        let accepted = |run: &Ran| {
            let of = get_field(&run.summary, "accepted_spelled_text").unwrap();
            let [readers, rows] = ["readers", "rows"].map(|key| get_u64(of, key).unwrap());
            [readers, rows, get_u64(&run.summary, "decided_by_digest_over_records").unwrap()]
        };
        // Without the opening the rule publishes.
        let alone = ran(&root("alone"), &files(whole), standard, JUDGED, None);
        assert!(!alone.published().is_empty() && accepted(&alone) == [1, 1, 0], "{}", alone.out);

        let now = root("now");
        let args = command(&now, &files(TWO_OPENINGS), standard, JUDGED);
        let first = go(&now, args.clone(), None);
        let [item] = first.refused() else { panic!("{}", first.out) };
        is_gap(item, ("m.cpp", 3, 1), "include_split", &["legacy::f()"]);
        assert_eq!((first.not_written(), accepted(&first)), ((1, vec!["legacy::f()"]), [1, 1, 0]));
        let lines = file(&now, "steps.proposed");
        assert_eq!(lines, "stay legacy::f()\n");
        let second = go(&now, args, Some(&lines));
        assert!(!second.published().is_empty(), "{}", second.out);
        assert_eq!((second.not_written(), accepted(&second)), ((0, vec![]), [1, 1, 0]));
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

/// Text that a macro writes in the second of its two openings, and the same namespace
/// opened again for `again`.
fn written(before: &str, text: &str, again: &str, main: &str) -> String {
    format!(
        "{before}#define OPEN namespace legacy
#define BOTH(N, ...) OPEN {{ }} namespace N {{ __VA_ARGS__ }}
BOTH(legacy, {text})
namespace legacy {{ {again} }}
int main() {{ {main} }}
"
    )
}

/// The lines that a program of one opening proposes at each standard. The name of each
/// kept entity that the item has is `names`.
#[track_caller]
fn lines(tag: &str, files: &Files, names: &[&str], check: impl Fn(&[&str])) {
    for standard in STANDARDS {
        let Twice { first, lines, .. } = proposed_lines_publish(tag, files, standard, JUDGED);
        let [item] = first.refused() else { panic!("{tag}: {:?}", first.refused()) };
        assert_eq!(what(item), GAP, "{tag}");
        let expected: Vec<_> = names.iter().map(|name| [*name, "subject", "stays"]).collect();
        assert_eq!(entities(item), expected, "{tag}");
        let lines: Vec<_> = lines.lines().collect();
        let own: Vec<_> = steps(item).into_iter().map(|step| step[1].unwrap()).collect();
        assert_eq!(own.iter().collect::<BTreeSet<_>>(), lines.iter().collect(), "{tag}");
        check(&lines);
    }
}

/// Each line is of one unit, by its id.
fn by_id(count: usize) -> impl Fn(&[&str]) {
    move |lines| {
        assert_eq!(lines.len(), count, "{lines:?}");
        for line in lines {
            let id = line.strip_prefix("stay @").unwrap_or_else(|| panic!("{lines:?}"));
            assert!(Digest::from_hex(id).is_some(), "{line}");
        }
    }
}

/// §1: the name of a mover that stays is that of an entity that moves too. The policy
/// binds both to it, so the line is the unit id.
#[test]
fn wp980_a_name_that_binds_what_moves_is_no_line() {
    let overload = written(
        "",
        "template <class T> int f(T) { return 1; }",
        "template <class T> int f(T); int f(long) { return 2; }",
        "return legacy::f(1) + legacy::f(1L) - 3;",
    );
    let templates = written(
        "",
        "template <class T> int f(T) { return 1; }",
        "template <class T> int f(T); template <class T> int f(T *, int) { return 2; }",
        "int x = 0; return legacy::f(1) + legacy::f(&x, 1) - 3;",
    );
    let class = written(
        "",
        "struct v { int a = 1; };",
        "struct v; int v = 2;",
        "struct legacy::v x; return x.a + legacy::v - 3;",
    );
    for (tag, main, name) in [
        ("overload", overload, "legacy::f"),
        ("templates", templates, "legacy::f"),
        ("class", class, "legacy::v"),
    ] {
        lines(tag, &vec![("m.cpp", main)], &[name], by_id(1));
    }
}

/// §1: if all that has the name stays, the name is the line, once.
#[test]
fn wp980_a_name_that_binds_only_what_stays_is_the_line() {
    let both = written(
        "",
        "template <class T> int f(T) { return 1; } template <class T> int f(T *, int) { return 2; }",
        "template <class T> int f(T); template <class T> int f(T *, int);",
        "int x = 0; return legacy::f(1) + legacy::f(&x, 1) - 3;",
    );
    lines("both", &vec![("m.cpp", both)], &["legacy::f", "legacy::f"], |lines| {
        assert_eq!(lines, ["stay legacy::f"]);
    });
}

/// §1: a function that is local to a file has the name of one that is local to another.
/// The policy refuses that name, and the line is the unit id.
#[test]
fn wp980_a_name_that_two_files_have_is_no_line() {
    // The digest takes the function of the other file for one that stays: see WP-1063.
    let _judge = by_compiler();
    let local = |text: &str, again: &str| written("", text, again, "return legacy::g() - 1;");
    let user = "int use_b() { return legacy::g(); }\n";
    let statics = vec![
        ("m.cpp", local("static int g() { return 1; }", "static int g();")),
        ("b.cpp", format!("namespace legacy {{ static int g() {{ return 2; }} }}\n{user}")),
    ];
    let unnamed = vec![
        ("m.cpp", local("namespace { int g() { return 1; } }", "namespace { int g(); }")),
        (
            "b.cpp",
            format!("namespace legacy {{ namespace {{ int g() {{ return 2; }} }} }}\n{user}"),
        ),
    ];
    let header = local("static inline int g() { return 1; }", "static inline int g();");
    let (header, main) = header.split_once("int main").unwrap();
    let inlines = vec![
        ("h.h", format!("#pragma once\n{header}")),
        ("m.cpp", format!("#include \"h.h\"\nint main{main}")),
        ("c.cpp", format!("#include \"h.h\"\n{}", user.replace("use_b", "use_c"))),
        ("b.cpp", format!("namespace legacy {{ static inline int g() {{ return 2; }} }}\n{user}")),
    ];
    for (tag, files, name) in [
        ("static", statics, "legacy::g()"),
        ("unnamed", unnamed, "legacy::(anonymous namespace)::g()"),
        ("inline", inlines, "legacy::g()"),
    ] {
        lines(tag, &files, &[name], by_id(1));
    }
}

/// §1: the rule keeps a using-declaration back too, which is no entity that a line can
/// name. It is no entity of the item, and the line of what it brings in is enough.
#[test]
fn wp980_a_using_declaration_has_no_line() {
    for (tag, before, text, main, line) in [
        (
            "using",
            "int gg() { return 1; }\n",
            "using ::gg;",
            "return legacy::gg() - 1;",
            "stay legacy::gg",
        ),
        (
            "using-of-another",
            "namespace lib { int h() { return 1; } }\n",
            "using ::lib::h;",
            "return legacy::h() - 1;",
            "stay legacy::h",
        ),
        (
            "using-type",
            "struct T { int a = 1; };\n",
            "using ::T;",
            "return legacy::T().a - 1;",
            "stay legacy::T",
        ),
    ] {
        let files = vec![("m.cpp", written(before, text, text, main))];
        let name = line.strip_prefix("stay ").unwrap();
        lines(tag, &files, &[name], |lines| assert_eq!(lines, [line]));
    }
}

/// §1, WP-952 §3: an opening that is not written beside a `waive` line. The list is there
/// for the one who corrects the line, and the run ends as with any line that is stale.
#[test]
fn wp980_a_stale_waiver_beside_an_opening_has_the_list() {
    let files = vec![("m.cpp", TWO_OPENINGS.into()), ("b.cpp", USER.into())];
    let line = "waive 1111111111111111 2222222222222222 \"x\"\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp980-waive-{standard}"));
        let args = command(&root, &files, standard, JUDGED);
        let steps = root.join("steps");
        fs::write(&steps, line).unwrap();
        let args = [args, vec!["--steps".into(), steps.into()]].concat();
        let (code, _, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 3, "{err}");
        assert!(err.contains("`waive 1111111111111111` in line 1 of the steps file"), "{err}");
        assert!(!err.contains("the judge accepts every reader"), "{err}");
        assert!(!root.join("final.patch").exists());
        let list = fs::read(root.join("rounds/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let [item] = items(&list) else { panic!("{list:?}") };
        is_gap(item, ("m.cpp", 3, 1), "include_split", &["legacy::f()"]);
    }
}

/// §4: the fold refuses the plan in which `cf` stays, since the using-directive of its
/// opening would stay and the copy in the other one move. So nothing is kept back. The two
/// halves of a function with C linkage are one function in the image as well, so the judge
/// accepts it, and the run publishes what `--back-out` does. Its opening is no item.
#[test]
fn wp980_an_opening_that_keeps_nothing_back_is_no_item() {
    let main = "namespace ext { struct E {}; }
#define OPEN namespace legacy
#define BOTH(N, ...) OPEN { } namespace N { __VA_ARGS__ }
namespace legacy { using namespace ::ext; extern \"C\" int cf(int); }
namespace legacy { using namespace ::ext; struct T { E e; }; }
BOTH(legacy, extern \"C\" int cf(int);)
int main() { legacy::T t; (void)t; return 0; }
";
    let files = vec![("m.cpp", main.into())];
    for standard in STANDARDS {
        let root = |pass: &str| test_root(&format!("wp980-kept-refused-{pass}-{standard}"));
        let now = ran(&root("now"), &files, standard, JUDGED, None);
        let by_itself = [JUDGED, &["--back-out"]].concat();
        let before = ran(&root("before"), &files, standard, &by_itself, None);
        for run in [&now, &before] {
            let [step] = rows(report(&run.summary), "unwritten_openings") else {
                panic!("{:?}", run.summary)
            };
            assert!(get_str(step, "refused").unwrap().starts_with("fold: content_key_split: "));
        }
        assert!(!now.published().is_empty() && now.published() == before.published());
        assert_eq!((now.not_written(), now.by("S6:pin")), ((0, vec![]), 0));
    }
}

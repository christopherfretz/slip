//! `spec/landed/verify/WP-1066.md`: a rename to a fresh name in a reader that
//! has findings beside the undecided keys. The tier decides those as in a
//! reader that has no others. Work package WP-1066.

use slip_model::json::Value;

use super::oracle;
use super::wp957::{End, Run};

const WIDGET: (&str, &str) = ("legacy::Widget", "Widget_legacy");

/// The class, a function whose default argument stays pending, and a concept
/// of which the front end leaves one row undecided.
const CLASS: &str = "namespace acme {}\nnamespace legacy { class Widget {}; }\n";
const PENDING: &str = "template<class T> void f(int = 0);\ntemplate<> void f<int>(int);\n";
const CONCEPT: &str = "template<class T> concept HasElement = requires { typename T::element_type; };\n\
     static_assert(!HasElement<legacy::Widget>);\n";

fn renamed(name: &str, text: &str, rename: (&str, &str)) -> End {
    let name = format!("1066-{name}");
    let more = ["--kind", "class", "--free-in", "acme"];
    Run {
        name: &name,
        std: "gnu++23",
        files: &[("src/a.cpp", text)],
        rename,
        more: &more,
        ..Run::default()
    }
    .end()
}

/// How many findings beside the keys the tier accepted.
fn beside(end: &End) -> u64 {
    end.row().get("beside").and_then(Value::as_u64).unwrap_or(0)
}

/// Decided by the records with `keys` and `others` findings beside them, and
/// what is written is `text` with the class's name exchanged.
#[track_caller]
fn released(end: &End, text: &str, keys: u64, others: u64) {
    end.released();
    end.written();
    assert_eq!((end.keys(), beside(end)), (keys, others), "{:?}", end.out);
    assert_eq!(end.t.read("src/a.cpp"), text.replace("Widget", "Widget_legacy"));
    let line = format!(" keys {}", keys + others);
    let shown = end.out.stdout.lines().find(|l| l.starts_with("verified_by_outcome "));
    assert!(shown.is_none_or(|l| l.ends_with(&line)), "{:?}", end.out);
}

/// Test (a), §2: each finding passes alone, so both together do.
#[test]
fn wp1066_a_pending_default_beside_an_undecided_constraint() {
    let text = format!("{CLASS}{PENDING}{CONCEPT}");
    released(&renamed("both", &text, WIDGET), &text, 1, 1);
}

/// Test (b), §2: each part alone, as before the rule.
#[test]
fn wp1066_each_finding_alone_passes_as_before() {
    let text = format!("{CLASS}{}{CONCEPT}", PENDING.replace("int = 0", "int"));
    released(&renamed("keys", &text, WIDGET), &text, 1, 0);

    let text = format!("{CLASS}{PENDING}");
    let end = renamed("pending", &text, WIDGET);
    assert!(end.out.has_line("state verified_by_outcome"), "{:?}", end.out);
    assert!(!end.out.has_line("decided by records"), "{:?}", end.out);
    assert_eq!((end.keys(), beside(&end)), (0, 0));
    end.written();
}

/// Test (c), §2: several keys, of a constraint that is no library's.
#[test]
fn wp1066_three_keys_beside_a_pending_default() {
    let more = "struct One {}; struct Two {};\n\
                static_assert(!HasElement<One>);\nstatic_assert(!HasElement<Two>);\n";
    let text = format!("{CLASS}{PENDING}{CONCEPT}{more}");
    released(&renamed("three", &text, WIDGET), &text, 3, 1);
}

/// The same with the constraints of libstdc++ 13, where a host has it: 79 keys
/// that the tier leaves open, among many that it accepts too.
#[test]
fn wp1066_the_constraints_of_the_library_beside_a_pending_default() {
    let Some(gcc) = oracle::find_subject(&["g++-13"]) else {
        println!("SKIP: no g++-13: the constraints of libstdc++ 13");
        return;
    };
    let text = include_str!("wp1066_library.cpp");
    let name = "1066-library";
    let t = super::Tree::new(name);
    t.write("src/a.cpp", text);
    t.db(&["src/a.cpp"]);
    let db = t
        .read("cdb.json")
        .replace("clang++ -std=c++17", &format!("{} -std=gnu++23", gcc.path().display()));
    t.write("cdb.json", &db);
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        WIDGET.0,
        "--to",
        WIDGET.1,
        "--kind",
        "class",
        "--free-in",
        "acme",
        "--owned",
        "src",
        "--store",
        "store",
        "--report",
        "report.json",
        "--write",
    ]);
    assert!(out.has_line("state verified_by_outcome"), "{out:?}");
    let report = super::wp957::report(&t);
    let row = &report.get("fresh_name").and_then(Value::as_array).unwrap()[0];
    let count = |word: &str| row.get(word).and_then(Value::as_u64).unwrap();
    assert!(count("keys") >= 79, "{row:?}");
    assert_eq!(count("beside"), 1, "{row:?}");
    let open = report.get("not_waived").and_then(Value::as_array).unwrap();
    let open: Vec<_> = open.iter().filter_map(|n| n.get("keys")?.as_u64()).collect();
    assert_eq!(open, [79]);
    assert_eq!(t.read("src/a.cpp"), text.replace("Widget", "Widget_legacy"));
}

/// Test (d), §2: the conditions on the names are asked as before, with a
/// finding beside the keys and without.
#[test]
fn wp1066_a_dependent_name_still_refuses() {
    let dependent = "template<class T> int read(T t) { return t.Widget; }\n";
    for (name, pending, others) in [("single", "", 0), ("single-beside", PENDING, 1)] {
        let end = renamed(name, &format!("{CLASS}{pending}{CONCEPT}{dependent}"), WIDGET);
        end.unreleased();
        assert_eq!(end.condition("n2"), ["fails", "a dependent name", "Widget"]);
        assert_eq!((end.keys(), beside(&end)), (1, others), "{:?}", end.out);
    }
}

/// Test (e), §3: a finding that the tier refuses alone stops the reader, and the
/// report names it: the length of a string made of the class's name.
#[test]
fn wp1066_a_finding_that_the_tier_refuses_is_named() {
    let differs = "template<class T> constexpr unsigned long length() \
                   { return sizeof(__PRETTY_FUNCTION__); }\n\
                   int table[length<legacy::Widget>()];\n";
    for (name, text) in [
        ("differs", format!("{CLASS}{PENDING}{CONCEPT}{differs}")),
        ("differs-alone", format!("{CLASS}{CONCEPT}{differs}")),
    ] {
        let end = renamed(name, &text, WIDGET);
        end.unreleased();
        assert_eq!((end.keys(), beside(&end)), (0, 0), "{:?}", end.out);
        for word in ["n1", "n2", "n3", "records"] {
            assert_eq!(end.condition(word)[0], "holds", "{:?}", end.out);
        }
        let why = "the tier does not accept it: R1: a finding of kind Changed";
        assert_eq!(end.condition("others"), ["fails", why, "table"], "{:?}", end.out);
        let line = format!("  others fails: {why}: table at ");
        assert!(end.out.stdout.contains(&line), "{:?}", end.out);
    }
}

/// Test (f), §2: a new name with a fixed meaning.
#[test]
fn wp1066_a_fixed_name_still_refuses() {
    let end = renamed("fixed", &format!("{CLASS}{PENDING}{CONCEPT}"), (WIDGET.0, "final"));
    end.unreleased();
    let [state, why, name] = end.condition("n3");
    assert_eq!((state, name), ("fails", "final"), "{:?}", end.out);
    assert!(why.contains("ContextualKeyword"), "{why}");
    assert_eq!((end.keys(), beside(&end)), (1, 1));
}

/// §2: `records` is asked as before: a directive names the new name.
#[test]
fn wp1066_a_directive_that_asks_for_the_new_name_still_refuses() {
    let text = format!("#ifdef Widget_legacy\n#endif\n{CLASS}{PENDING}{CONCEPT}");
    let end = renamed("directive", &text, WIDGET);
    end.unreleased();
    let want = ["fails", "a directive names it", "Widget_legacy"];
    assert_eq!(end.condition("records"), want, "{:?}", end.out);
    assert_eq!((end.keys(), beside(&end)), (1, 1));
}

/// §3: section 72 counts alike for each rename of a batch.
#[test]
fn wp1066_two_renames_in_one_run_beside_a_pending_default() {
    let class = CLASS.replace("class Widget {};", "class Widget {}; class Gadget {};");
    let text = format!("{class}{PENDING}{CONCEPT}static_assert(!HasElement<legacy::Gadget>);\n");
    let t = super::Tree::new("1066-batch");
    t.write("src/a.cpp", &text);
    t.write(
        "renames.txt",
        "rename legacy::Widget Widget_legacy class\nrename legacy::Gadget Gadget_legacy class\n",
    );
    t.db(&["src/a.cpp"]);
    t.write("cdb.json", &t.read("cdb.json").replace("c++17", "gnu++23"));
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--renames",
        "renames.txt",
        "--free-in",
        "acme",
        "--owned",
        "src",
        "--store",
        "store",
        "--report",
        "report.json",
        "--write",
    ]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let decided = "decided by records: 1, of which fresh_name: 1 readers, 2 keys";
    assert!(out.has_line(decided), "{out:?}");
    let report = super::wp957::report(&t);
    let rows = report.get("fresh_name").and_then(Value::as_array).unwrap();
    let count = |row: &Value, word: &str| row.get(word).and_then(Value::as_u64);
    let counts: Vec<_> = rows.iter().map(|r| (count(r, "keys"), count(r, "beside"))).collect();
    assert_eq!(counts, [(Some(2), Some(1)); 2]);
    let want = text.replace("Widget", "Widget_legacy").replace("Gadget", "Gadget_legacy");
    assert_eq!(t.read("src/a.cpp"), want);
}

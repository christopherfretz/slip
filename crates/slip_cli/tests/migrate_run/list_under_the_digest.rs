//! WP-1084 (`spec/landed/migrate/WP-1084.md`): where the outcome digest is the judge, the
//! list has the digest's cause of a refused reader, once, and says where no step exists.
use super::conflict_list::{id, items, readers, strings, what};
use super::plan_gaps::{Ran, TAKEN, run_after};
use super::wp463_ladders::{report, rows};
use super::*;
use std::collections::{BTreeMap, BTreeSet};

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const UNKNOWN: [&str; 4] = ["proof", "digest_unknown", "gap", "refused"];
const NO_STEP: &str = "none, a gap of the tool (digest)";
/// The attribute names a symbol of `legacy` that nothing declares. It can be a member of the
/// namespace that moves, so the digest does not know what the declaration is.
const WEAK: &str = "source: SymbolNameString";
/// A function that uses an unnamed class which no variable and no typedef name of its own
/// names. The typedef name is of a pointer to it, which cannot be its key.
const UNNAMED: &str = "source: RefersToUnkeyable(UnnamedClass)";

/// `n` weak references that the digest does not know, and a function that moves.
fn weak(unit: &str, n: u32) -> String {
    let one = |i| {
        format!(
            "static __typeof(absent) held_{unit}{i} \
             __attribute__((__weakref__(\"_ZN6legacy8other_{unit}{i}Ei\")));\n\
             int use_{unit}{i}() {{ return held_{unit}{i} ? 1 : 0; }}\n"
        )
    };
    let all: String = (0..n).map(one).collect();
    format!(
        "extern \"C\" int absent(int);\n{all}\
         namespace legacy {{ int moved_{unit}() {{ return {n}; }} }}\n"
    )
}

/// A function that moves and reads an unnamed class through a pointer.
fn unnamed(unit: &str) -> String {
    format!(
        "namespace legacy {{ typedef struct {{ int id; }} *Row_{unit}; Row_{unit} row_{unit};\n\
         int count_{unit}() {{ return row_{unit} ? row_{unit}->id : 0; }} }}\n"
    )
}

/// The list and its text of a run that publishes nothing.
fn listed(name: &str, standard: &str, files: &[(&str, &str)]) -> (Ran, Value, String) {
    listed_after(name, standard, files, |_| ())
}

/// [`listed`], where `configure` can change the compile database before the run.
fn listed_after(
    name: &str,
    standard: &str,
    files: &[(&str, &str)],
    configure: impl FnOnce(&Path),
) -> (Ran, Value, String) {
    let ran = run_after(&format!("wp1084-{name}"), standard, "", files, &[], configure);
    assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
    let list = ran.list();
    let text = fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap();
    (ran, list, text)
}

/// The items of a list, without the spellings tried: the end of a search knows more of them.
fn but_tried(list: &Value) -> Vec<Value> {
    let fields = |item: &Value| match item {
        Value::Object(fields) => {
            Value::Object(fields.iter().filter(|(name, _)| name != "tried").cloned().collect())
        }
        _ => panic!("{item:?}"),
    };
    items(list).iter().map(fields).collect()
}

/// The lines of an item in the text.
fn lines<'a>(text: &'a str, item: &Value) -> Vec<&'a str> {
    let item = text.split("\n\n").find(|lines| lines.starts_with(id(item)));
    item.unwrap_or_else(|| panic!("{text}")).lines().map(str::trim).collect()
}

/// How many readers have each reason that the digest does not know.
fn of_summary(ran: &Ran) -> BTreeMap<&str, u64> {
    let all = rows(&ran.summary, "digest_unknown_reasons").iter();
    all.map(|r| (get_str(r, "reason").unwrap(), get_u64(r, "readers").unwrap())).collect()
}

/// The reason of each item of the digest, with the number of its readers.
fn of_items(list: &Value) -> BTreeMap<&str, u64> {
    let all = items(list).iter().filter(|item| what(item) == UNKNOWN);
    all.map(|item| {
        (get_str(item, "digest_reason").unwrap(), get_u64(readers(item), "count").unwrap())
    })
    .collect()
}

/// L1. A member function reads an unnamed class through a pointer, which the digest has no key
/// for ([`UNNAMED`]), and the text of an assertion holds the old name. So the records have
/// three findings about the class, and each was an item with `stay legacy::Ctx`, which ends
/// none of it.
#[test]
fn wp1084_the_records_are_lines_of_the_item_of_the_digest() {
    let main = "#define TEXT(...) TEXT_I(__VA_ARGS__)\n#define TEXT_I(...) #__VA_ARGS__\n\
        #define METHOD(R, name, args) \\\n  \
        static_assert(true, TEXT(args) \" should be in parentheses.\"); \\\n  \
        R name args const { return R(); }\n\
        namespace legacy {\nstruct Handle {};\n\
        typedef struct { int id; } *Row;\nRow row;\n\
        struct Ctx { METHOD(bool, blocked, (const legacy::Handle &))\n\
        int first() const { return row ? row->id : 0; } };\n}\n\
        int main() { return legacy::Ctx().blocked(legacy::Handle()) ? 1 : \
        legacy::Ctx().first(); }\n";
    for standard in STANDARDS {
        let (ran, list, text) = listed("records", standard, &[("m.cpp", main)]);
        let [item] = items(&list) else { panic!("{text}") };
        assert_eq!((what(item), get_str(item, "digest_reason")), (UNKNOWN, Some(UNNAMED)));
        let records = get_field(item, "records").unwrap();
        let first: BTreeSet<_> = rows(records, "first")
            .iter()
            .map(|r| (get_str(r, "kind").unwrap(), get_str(r, "entity").unwrap()))
            .collect();
        let found = [
            ("Changed", "legacy::Ctx"),
            ("Added", "acme::Ctx::<static_assert>"),
            ("Removed", "legacy::Ctx::<static_assert>"),
        ];
        assert_eq!((get_u64(records, "count"), first), (Some(3), found.into()), "{text}");
        let lines = lines(&text, item);
        for (kind, entity) in found {
            assert!(lines.contains(&&*format!("records: {kind} {entity}")), "{text}");
        }
        assert!(lines.contains(&"records: 3 finding(s) in all"), "{text}");
        assert!(rows(item, "resolutions").is_empty(), "{text}");
        assert!(!lines.iter().any(|line| line.starts_with('>')), "{text}");
        let proposed = fs::read_to_string(ran.root.join("rounds/steps.proposed")).unwrap();
        assert!(!proposed.contains("stay "), "{proposed}");
        // The list of a judgment (WP-1091) is under the digest too.
        let control = report(&ran.summary).get("judged_control").unwrap();
        let number = get_u64(control, "judgments").unwrap();
        let judged = format!("rounds/conflicts.judgment-{number}.json");
        let judged = json::parse(&fs::read(ran.root.join(judged)).unwrap()).unwrap();
        assert_eq!(but_tried(&judged), but_tried(&list), "{text}");
    }
}

/// L2. Three units with one cause, and 1, 2 and 5 rows that are not equal.
#[test]
fn wp1084_one_cause_is_one_item_whatever_the_count_of_its_rows() {
    let units = [("a", 1), ("b", 2), ("c", 5)].map(|(unit, n)| weak(unit, n));
    let [a, b, c] = &units;
    let files = [("m.cpp", "int main() {}\n"), ("a.cpp", a), ("b.cpp", b), ("c.cpp", c)];
    let (ran, list, text) = listed("counts", "c++17", &files);
    let [item] = items(&list) else { panic!("{text}") };
    assert_eq!((what(item), get_str(item, "digest_reason")), (UNKNOWN, Some(WEAK)));
    assert_eq!(get_u64(readers(item), "count"), Some(3), "{text}");
    let first = strings(readers(item), "first");
    let first: Vec<_> = first.iter().map(|path| path.rsplit('/').next().unwrap()).collect();
    assert_eq!(first, ["a.cpp", "b.cpp", "c.cpp"], "{text}");
    let lines = lines(&text, item);
    assert!(lines.iter().any(|line| line.starts_with("readers: 3 (")), "{text}");
    assert!(lines.contains(&"live rows not equal in a reader: 1 to 5"), "{text}");
    assert_eq!(of_items(&list), of_summary(&ran), "{text}");

    // The identity is the same in a run where another reader is the only one.
    let alone = [("m.cpp", "int main() {}\n"), ("c.cpp", &**c)];
    let (_, other, text) = listed("alone", "c++17", &alone);
    let [other] = items(&other) else { panic!("{text}") };
    assert_eq!((id(other), get_u64(readers(other), "count")), (id(item), Some(1)), "{text}");
}

/// L2. A cause of its own is an item of its own, and a reader with both is in both. The
/// readers of each item are those that the summary counts for the reason.
#[test]
fn wp1084_two_causes_are_two_items_with_the_readers_of_the_summary() {
    let (a, b) = (weak("a", 1), weak("b", 2));
    let (c, d) = (unnamed("c"), weak("d", 1) + &unnamed("d"));
    let files =
        [("m.cpp", "int main() {}\n"), ("a.cpp", &a), ("b.cpp", &b), ("c.cpp", &c), ("d.cpp", &d)];
    let (ran, list, text) = listed("two", "c++17", &files);
    let found = of_items(&list);
    assert_eq!((items(&list).len(), &found), (2, &[(WEAK, 3), (UNNAMED, 2)].into()), "{text}");
    let summary = of_summary(&ran);
    for (reason, readers) in found {
        assert_eq!(summary.get(reason), Some(&readers), "{reason}: {summary:?}");
    }
}

/// L4. A collision has steps, and the two causes of the digest have none. The list, its
/// text and the summary say how many have none.
#[test]
fn wp1084_an_item_without_a_step_says_so_and_is_counted() {
    let (b, c) = (weak("b", 1), unnamed("c"));
    let files = [("m.cpp", "int main() {}\n"), ("a.cpp", TAKEN), ("b.cpp", &b), ("c.cpp", &c)];
    let (ran, list, text) = listed("no-step", "c++17", &files);
    assert_eq!(items(&list).len(), 3, "{text}");
    for item in items(&list) {
        let none = rows(item, "resolutions").is_empty();
        assert_eq!(none, what(item) == UNKNOWN, "{text}");
        assert_eq!(get_str(item, "step"), none.then_some(NO_STEP), "{text}");
        let said = lines(&text, item).into_iter().filter(|line| line.starts_with("step: "));
        let wanted = none.then(|| format!("step: {NO_STEP}"));
        assert_eq!(said.collect::<Vec<_>>(), wanted.iter().collect::<Vec<_>>(), "{text}");
    }
    assert!(text.lines().any(|line| line == "items without a step: 2 of 3"), "{text}");
    let counts = |of: &Value, all| [get_u64(of, "items_without_a_step"), get_u64(of, all)];
    assert_eq!(counts(&list, "items_total"), [Some(2), Some(3)]);
    let control = report(&ran.summary).get("judged_control").unwrap();
    let of_run = get_field(control, "conflicts").unwrap();
    assert_eq!(counts(of_run, "items"), [Some(2), Some(3)], "{:?}", ran.summary);
}

const MAIN: (&str, &str) = ("m.cpp", "int main() {}\n");

/// The items of one kind.
fn of_kind<'a>(list: &'a Value, kind: &str) -> Vec<&'a Value> {
    items(list).iter().filter(|item| what(item)[1] == kind).collect()
}

/// The `stay` lines that an item proposes.
fn stays(item: &Value) -> Vec<&str> {
    let steps = rows(item, "resolutions").iter();
    steps
        .filter(|s| get_str(s, "step") == Some("stay"))
        .filter_map(|s| get_str(s, "line"))
        .collect()
}

/// WP-1092 §1. A call finds another function in the image, and nothing else explains that the
/// reader differs. So it has the item of the two functions and none of its difference. The
/// digest does not know something of it too, and it is a reader of the item of such a reason
/// if another reader is refused for it.
///
/// This is the stated rule: a reason of such readers alone has no item, and the summary counts
/// more readers for it than the list names.
#[test]
fn wp1092_a_reader_with_a_conflict_of_its_own_is_in_the_items_of_its_reasons() {
    let bound = "namespace acme { inline int pick(int) { return 2; } }\n\
                 namespace legacy { inline int pick(long) { return 1; }\n\
                 int use_a() { return pick(0); } }\n";
    let (w, a) = (weak("w", 1), weak("a", 1) + bound);
    let both = unnamed("a") + &a;
    for (name, files, reasons, counted) in [
        ("beside", &[("w.cpp", &*w), ("a.cpp", &*a)][..], &[(WEAK, 2)][..], &[(WEAK, 2)][..]),
        ("alone", &[("a.cpp", &*a)], &[], &[(WEAK, 1)]),
        ("each", &[("w.cpp", &*w), ("a.cpp", &*both)], &[(WEAK, 2)], &[(WEAK, 2), (UNNAMED, 1)]),
    ] {
        let files = [&[MAIN], files].concat();
        let (ran, list, text) = listed(&format!("own-{name}"), "c++17", &files);
        let reasons: BTreeMap<_, _> = reasons.iter().copied().collect();
        assert_eq!(of_items(&list), reasons, "{name}: {text}");
        let summary = of_summary(&ran);
        for (reason, readers) in counted {
            assert_eq!(summary.get(reason), Some(readers), "{name}: {summary:?}");
        }
        assert_eq!(of_kind(&list, "denotes_other").len(), 1, "{name}: {text}");
        assert_eq!(items(&list).len(), reasons.len() + 1, "{name}: {text}");
        let without = format!("items without a step: {} of {}", reasons.len(), reasons.len() + 1);
        assert!(text.lines().any(|line| line == without), "{name}: {text}");
    }
}

/// WP-1092 §1. A conflict alone is one item and no gap, whether both functions are live in both
/// images or each in one of them, which the digest then does not know.
#[test]
fn wp1092_a_conflict_alone_is_one_item() {
    for (name, more, call) in [
        ("live", "int k() { return acme::pick(0) + legacy::pick(0L); }\n", " + k()"),
        ("one-side", "", ""),
    ] {
        let a = format!(
            "namespace acme {{ inline int pick(int) {{ return 2; }} }}\n\
             namespace legacy {{ inline int pick(long) {{ return 1; }}\n\
             int use_a() {{ return pick(0); }} }}\n{more}\
             int a() {{ return legacy::use_a(){call}; }}\n"
        );
        let (ran, list, text) =
            listed(&format!("conflict-{name}"), "c++17", &[MAIN, ("a.cpp", &a)]);
        let [item] = items(&list) else { panic!("{name}: {text}") };
        assert_eq!(what(item), ["collision/binding", "denotes_other", "conflict", "refused"]);
        let counts = ["conflict", "gap"].map(|kind| get_u64(&list, kind));
        assert_eq!(counts, [Some(1), Some(0)], "{name}: {text}");
        let reasons: Vec<_> = of_summary(&ran).into_keys().collect();
        let known = if more.is_empty() { &["LiveOnOneSide"][..] } else { &[] };
        assert_eq!(reasons, known, "{name}: {text}");
    }
}

/// A function of one file whose value has the length of its own name.
fn measures(name: &str, more: u32) -> String {
    format!("int {name}() {{ return {more} + (int)sizeof(__PRETTY_FUNCTION__); }}\n")
}

/// WP-1092 §2. Two functions of one name, each local to its file, are two causes, whether the
/// plan moves them or has no unit for them. The identity of each is the same in another tree.
#[test]
fn wp1092_two_entities_of_one_name_are_two_items() {
    let moving = |caller: &str, more| {
        let twin = measures("twin", more);
        format!("namespace legacy {{ static {twin}int {caller}() {{ return twin(); }} }}\n")
    };
    let apart = |caller: &str, more| {
        format!(
            "namespace legacy {{ struct T_{caller} {{}}; }}\n\
             template<class T> static int len() {{ return (int)sizeof(__PRETTY_FUNCTION__); }}\n\
             static int twin() {{ return {more} + len<legacy::T_{caller}>(); }}\n\
             int {caller}() {{ return twin(); }}\n"
        )
    };
    for (name, a, b, entity) in [
        ("moving", moving("a", 0), moving("b", 7), "function `legacy::twin()`"),
        ("apart", apart("a", 0), apart("b", 7), "function `len"),
    ] {
        let files = [MAIN, ("a.cpp", &a), ("b.cpp", &b)];
        let ids = ["", "-again"].map(|tree| {
            let (_, list, text) = listed(&format!("twins-{name}{tree}"), "c++17", &files);
            let found = of_kind(&list, "digest_different");
            assert_eq!((found.len(), items(&list).len()), (2, 2), "{name}: {text}");
            for item in &found {
                assert_eq!(get_u64(readers(item), "count"), Some(1), "{name}: {text}");
                let said = get_str(item, "message").unwrap();
                assert!(said.contains(&format!("first {entity}")), "{name}: {text}");
            }
            found.iter().map(|item| id(item).to_owned()).collect::<BTreeSet<_>>()
        });
        assert_eq!(ids[0].len(), 2, "{name}");
        assert_eq!(ids[0], ids[1], "{name}");
    }
}

/// WP-1092 §2. A function of one header is one entity in each unit that includes it, also if
/// it is `static`.
#[test]
fn wp1092_one_entity_of_a_header_is_one_item() {
    for (name, of) in [("inline", "inline"), ("static", "static")] {
        let header = format!("namespace legacy {{ {of} {} }}\n", measures("shared_len", 0));
        let [a, b] = ["a", "b"].map(|unit| {
            format!("#include \"h.h\"\nint {unit}() {{ return legacy::shared_len(); }}\n")
        });
        let files = [MAIN, ("h.h", &header), ("a.cpp", &a), ("b.cpp", &b)];
        let (_, list, text) = listed(&format!("header-{name}"), "c++17", &files);
        let [item] = items(&list) else { panic!("{text}") };
        assert_eq!(what(item)[1], "digest_different", "{text}");
        assert_eq!(get_u64(readers(item), "count"), Some(2), "{text}");
        assert!(get_field(item, "also_differs").is_none(), "{text}");
    }
}

/// A header whose function the plan does not list, for it does not move.
const GLOBAL: &str = "#pragma once\nnamespace legacy { struct T { int x; }; }\n\
    static int glob_len(legacy::T) { return (int)sizeof(__PRETTY_FUNCTION__); }\n";

/// Replaces the one `from` of the command of `b.cpp` in the compile database.
fn command_of_b(cdb: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(cdb).unwrap();
    let change = |line: &str| {
        if !line.contains("b.cpp") {
            return line.to_owned();
        }
        assert!(line.contains(from), "{line}");
        line.replace(from, to)
    };
    let lines: Vec<_> = text.lines().map(change).collect();
    fs::write(cdb, lines.join("\n") + "\n").unwrap();
}

/// Makes the command of `b.cpp` run in `dep` with a relative `-I`.
fn from_dep(cdb: &Path) {
    let src = cdb.parent().unwrap().display().to_string();
    command_of_b(cdb, &format!("\"directory\": \"{src}\""), "\"directory\": \"SRC/dep\"");
    command_of_b(cdb, &format!("-I{src}"), "-I..");
    command_of_b(cdb, "SRC/dep", &format!("{src}/dep"));
}

/// Makes the command of `b.cpp` have a relative `-I` and a relative file.
fn all_relative(cdb: &Path) {
    let src = cdb.parent().unwrap().display().to_string();
    command_of_b(cdb, &format!("-I{src}"), "-I.");
    command_of_b(cdb, &format!("\"-c\", \"{src}/b.cpp\""), "\"-c\", \"b.cpp\"");
}

/// A second name of each header.
fn linked(cdb: &Path) {
    for header in ["h.h", "g.h"] {
        let link = cdb.with_file_name(format!("link_{header}"));
        std::os::unix::fs::symlink(header, link).unwrap();
    }
}

/// How `b.cpp` reaches a header that `a.cpp` includes as `"h.h"`: what is before the name in
/// its `#include` and after it, and what is done to the compile database.
type Spelled = (&'static str, [&'static str; 2], fn(&Path));
const SPELLED: [Spelled; 6] = [
    ("dot", ["\"./", "\""], |_| ()),
    ("up", ["\"../src/", "\""], |_| ()),
    ("relative", ["<", ">"], from_dep),
    ("here", ["\"", "\""], all_relative),
    ("link", ["\"link_", "\""], linked),
    ("same", ["\"", "\""], |_| ()),
];

/// WP-1092 §2. A function of one header is one entity however the units spell the header, also
/// if the plan does not list it.
#[test]
fn wp1092_one_header_entity_under_two_spellings_is_one_item() {
    let a = "#include \"h.h\"\nint a() { return glob_len({}); }\n";
    for (name, [open, close], configure) in SPELLED {
        let b = format!("#include {open}h.h{close}\nint b() {{ return glob_len({{}}); }}\n");
        let files = [MAIN, ("h.h", GLOBAL), ("g.h", ""), ("a.cpp", a), ("b.cpp", &b)];
        let (_, list, text) = listed_after(&format!("way-{name}"), "c++17", &files, configure);
        let [item] = items(&list) else { panic!("{name}: {text}") };
        assert_eq!(what(item)[1], "digest_different", "{name}: {text}");
        assert!(get_str(item, "message").unwrap().contains("glob_len"), "{name}: {text}");
        assert_eq!(get_u64(readers(item), "count"), Some(2), "{name}: {text}");
        assert!(get_field(item, "also_differs").is_none(), "{name}: {text}");
    }
}

/// WP-1092 §3. Such a function is named once in `also differs`, beside the first that differs,
/// and the `stay` of a function that moves is proposed once.
#[test]
fn wp1092_a_header_entity_under_two_spellings_is_named_once() {
    let header =
        format!("#pragma once\nnamespace legacy {{ inline {} }}\n", measures("shared_len", 0));
    let unit = |name: &str, [open, close]: [&str; 2]| {
        format!(
            "#include {open}h.h{close}\n#include {open}g.h{close}\n\
             int {name}() {{ return legacy::shared_len() + glob_len({{}}); }}\n"
        )
    };
    let a = unit("a", ["\"", "\""]);
    for (name, spelled, configure) in SPELLED {
        let b = unit("b", spelled);
        let files = [MAIN, ("h.h", &*header), ("g.h", GLOBAL), ("a.cpp", &a), ("b.cpp", &b)];
        let (_, list, text) = listed_after(&format!("once-{name}"), "c++17", &files, configure);
        let [item] = items(&list) else { panic!("{name}: {text}") };
        assert_eq!(get_u64(readers(item), "count"), Some(2), "{name}: {text}");
        let lines = lines(&text, item);
        let also: Vec<_> = lines.iter().filter(|line| line.starts_with("also differs: ")).collect();
        let once = ["also differs: function glob_len(legacy::T)", "also differs: 1 in all"];
        assert_eq!(also, once.iter().collect::<Vec<_>>(), "{name}: {text}");
        assert_eq!(stays(item), ["stay legacy::shared_len()"], "{name}: {text}");
    }
}

/// WP-1092 §3. No `stay` can be proposed for what differs in the witness, for its function does
/// not move. The step that is proposed is of an entity of another reader.
#[test]
fn wp1092_the_proposed_step_can_be_of_another_reader() {
    let header = GLOBAL.replace("static int", "inline int");
    let a = "#include \"h.h\"\nint a() { return glob_len({}); }\n";
    let b = format!(
        "#include \"h.h\"\nnamespace legacy {{ {} }}\n\
         int b() {{ return glob_len({{}}) + legacy::other_b(); }}\n",
        measures("other_b", 0)
    );
    let files = [MAIN, ("h.h", &header), ("a.cpp", a), ("b.cpp", &b)];
    let (ran, list, text) = listed("other-step", "c++17", &files);
    let [item] = items(&list) else { panic!("{text}") };
    assert_eq!(get_u64(readers(item), "count"), Some(2), "{text}");
    assert!(get_str(item, "message").unwrap().contains("first function `glob_len"), "{text}");
    assert_eq!(stays(item), ["stay legacy::other_b()"], "{text}");
    let proposed = fs::read_to_string(ran.root.join("rounds/steps.proposed")).unwrap();
    let steps: Vec<_> = proposed.lines().filter(|line| line.starts_with("stay ")).collect();
    assert_eq!(steps, ["stay legacy::other_b()"], "{proposed}");
}

/// WP-1092 §3. Another reader of the item has a second function that differs, which the
/// witness does not read.
#[test]
fn wp1092_an_item_names_what_differs_in_each_of_its_readers() {
    let header = format!("namespace legacy {{ inline {} }}\n", measures("shared_len", 0));
    let a = "#include \"h.h\"\nint a() { return legacy::shared_len(); }\n";
    let b = format!(
        "#include \"h.h\"\nnamespace legacy {{ {} }}\nint b() {{ return legacy::shared_len(); }}\n",
        measures("other_b", 0)
    );
    let files = [MAIN, ("h.h", &header), ("a.cpp", a), ("b.cpp", &b)];
    let (_, list, text) = listed("also", "c++17", &files);
    let [item] = items(&list) else { panic!("{text}") };
    assert_eq!(what(item)[1], "digest_different", "{text}");
    assert_eq!(get_u64(readers(item), "count"), Some(2), "{text}");
    assert_eq!(stays(item), ["stay legacy::shared_len()", "stay legacy::other_b()"], "{text}");
    let lines = lines(&text, item);
    let also: Vec<_> = lines.iter().filter(|line| line.starts_with("also differs: ")).collect();
    assert_eq!(also, [&"also differs: function legacy::other_b()", &"also differs: 1 in all"]);
}

/// WP-1092 §3. The steps for an entity of the witness come first, also if the witness spells
/// the header in a way of its own.
#[test]
fn wp1092_the_first_step_is_of_the_witness_however_it_spells_the_header() {
    let header =
        format!("#pragma once\nnamespace legacy {{ inline {} }}\n", measures("shared_len", 0));
    let a = "#include \"./h.h\"\nint a() { return legacy::shared_len(); }\n";
    // The keys of some of these are before that of the function of the header.
    for other in ["other_1", "other_8", "other_10", "other_19"] {
        let b = format!(
            "#include \"h.h\"\nnamespace legacy {{ {} }}\n\
             int b() {{ return legacy::shared_len() + legacy::{other}(); }}\n",
            measures(other, 0)
        );
        let files = [MAIN, ("h.h", &*header), ("a.cpp", a), ("b.cpp", &b)];
        let (ran, list, text) = listed(&format!("first-{other}"), "c++17", &files);
        let [item] = items(&list) else { panic!("{text}") };
        let other = format!("stay legacy::{other}()");
        assert_eq!(stays(item), ["stay legacy::shared_len()", &other], "{text}");
        let proposed = fs::read_to_string(ran.root.join("rounds/steps.proposed")).unwrap();
        let steps: Vec<_> = proposed.lines().filter(|line| line.starts_with("stay ")).collect();
        assert_eq!(steps, ["stay legacy::shared_len()"], "{proposed}");
    }
}

/// WP-1092 §2, WP-1084 §2. Two files each have a function of one name that is local to them,
/// and a declaration of it in the destination. The front end refuses the move of each.
#[test]
fn wp1092_a_refused_move_in_two_files_is_two_items() {
    let [a, b] = [("a", 3), ("b", 5)].map(|(unit, n)| {
        format!(
            "namespace acme {{ static int held(); }}\n\
             namespace legacy {{ static int held() {{ return {n}; }}\n\
             int {unit}() {{ return held(); }} }}\n"
        )
    });
    let files = [MAIN, ("a.cpp", &a), ("b.cpp", &b)];
    let (_, list, text) = listed("refused", "c++17", &files);
    let found = of_kind(&list, "digest_unknown");
    assert_eq!(found.len(), 2, "{text}");
    let said = "DestinationCollision OneEntity(Function): `legacy::held()` and `acme::held()`";
    for item in found {
        assert!(get_str(item, "message").unwrap().contains(said), "{text}");
        assert_eq!(get_u64(readers(item), "count"), Some(1), "{text}");
    }
}

/// WP-1092 §2, known limit. An inline function that the plan does not list, and that two
/// files each define for themselves, is one entity. It is two items, for it is told by its file.
#[test]
fn limit_wp1092_an_unlisted_function_of_two_files_is_two_items() {
    let of = |unit: &str| {
        format!(
            "#include \"h.h\"\n\
             template<class T> inline int len() {{ return (int)sizeof(__PRETTY_FUNCTION__); }}\n\
             int {unit}() {{ return len<legacy::Row>(); }}\n"
        )
    };
    let (a, b) = (of("a"), of("b"));
    let header = "namespace legacy { struct Row {}; }\n";
    let files = [MAIN, ("h.h", header), ("a.cpp", &a), ("b.cpp", &b)];
    let (_, list, text) = listed("unlisted", "c++17", &files);
    let found = of_kind(&list, "digest_different");
    assert_eq!((found.len(), items(&list).len()), (2, 2), "{text}");
    for item in found {
        assert!(get_str(item, "message").unwrap().contains("first function `len"), "{text}");
        assert_eq!(get_u64(readers(item), "count"), Some(1), "{text}");
    }
}

#[test]
fn zz_a_member_of_a_class_of_two_files_is_one_item() {
    let of = |t: &str| {
        format!(
            "namespace legacy {{ struct C {{ int len() {{ return (int)sizeof(__PRETTY_FUNCTION__); }} }};\n\
             int {t}() {{ return C().len(); }} }}\n"
        )
    };
    let (a, b) = (of("a"), of("b"));
    let (_, list, text) = listed("zz-member", "c++17", &[MAIN, ("a.cpp", &a), ("b.cpp", &b)]);
    let [item] = items(&list) else { panic!("{text}") };
    assert_eq!(get_u64(readers(item), "count"), Some(2), "{text}");
}

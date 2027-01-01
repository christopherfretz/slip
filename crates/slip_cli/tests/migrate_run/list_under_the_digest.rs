//! WP-1084 (`spec/landed/migrate/WP-1084.md`): where the outcome digest is the judge, the
//! list has the digest's cause of a refused reader, once, and says where no step exists.
use super::conflict_list::{id, items, readers, strings, what};
use super::plan_gaps::{Ran, TAKEN, run};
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
    let ran = run(&format!("wp1084-{name}"), standard, "", files, &[]);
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

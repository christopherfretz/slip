//! WP-974, `spec/landed/migrate/WP-974.md`: the list counts the rows
//! that are equal in both images and only not certified, and has no item for them.
use super::conflict_list::{id, items, strings, what};
use super::emitted_images::{clang, compiled_by};
use super::equal_undecided::{ENGINE, VALUES, asking};
use super::wp438_judge::run_text;
use super::wp463_ladders::rows;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const RECORDS: &str = "--records-only";
const EQUAL: &str = "DerivedIndeterminate";

/// A read-only macro has a name of the destination in it. Before the move `LEN` is a
/// variable, and verify cannot decide an array with that bound; after it `LEN` is a
/// constant. So the row is undecided in one image alone.
const BOUND: &str = "#pragma once\n#define LEN N\n\
    namespace acme { constexpr int N = 1; }\nstatic int N = 1;\n";

/// A function that moves, and that refuses its reader by itself. No spelling cures it.
fn refusing(name: &str) -> String {
    format!("namespace legacy {{ int {name}() {{ int a[LEN]; a[0] = 0; return a[0]; }} }}\n")
}

/// What a run left.
struct Ended {
    code: i32,
    stop: String,
    out: String,
    list: Value,
    text: String,
    proposed: String,
}

impl Ended {
    fn kinds(&self) -> Vec<&str> {
        items(&self.list).iter().map(|item| what(item)[1]).collect()
    }

    /// The rows and the readers that the header counts.
    fn counted(&self) -> [u64; 2] {
        let count = get_field(&self.list, "equal_uncertified").unwrap();
        ["rows", "readers"].map(|key| get_u64(count, key).unwrap())
    }

    /// No waiver is proposed, and what the text says of the rows is its sixth line.
    fn says(&self, rows: u64) {
        assert!(!self.proposed.contains("waive"), "{}", self.proposed);
        let line = self.text.lines().position(|line| line.contains(" are equal on both sides"));
        assert_eq!(line, (rows > 0).then_some(5), "{}", self.text);
        if rows > 0 {
            let says = format!(
                "{rows} row(s) of 1 reader(s) are equal on both sides and only not certified: \
                 the compiled comparison settles them once the reader's other causes are gone"
            );
            assert_eq!(self.text.lines().nth(5), Some(&says[..]));
        }
    }
}

/// `m.cpp` has five rows, in three items, that are equal in both images and that verify
/// cannot decide. `more`
/// comes after them.
fn run(root: &Path, more: &str, files: &[(&str, &str)], standard: &str, how: &[&str]) -> Ended {
    let rest = "int main() { char a[ASK]; return sizeof a + legacy::g(); }\n";
    let case = asking("wp974", "other", "int g() { return 0; }", VALUES, rest);
    let main = format!("#include \"dep/bound.h\"\n{}{more}", case.file("m.cpp"));
    let own = [("dep/dep.h", case.file("dep/dep.h")), ("dep/bound.h", BOUND)];
    let files = [&own[..], files].concat();
    let rounds = root.join("rounds");
    let options = [&[ENGINE, "--rounds-dir", rounds.to_str().unwrap()], how].concat();
    let (code, out) = run_text(root, "40", &main, "", &files, (&options, standard), |db| {
        compiled_by(db, clang().path.to_str().unwrap());
    });
    let read = |name: &str| fs::read_to_string(rounds.join(name)).unwrap();
    let list = json::parse(read("conflicts.json").as_bytes()).unwrap();
    assert!(!root.join("final.patch").exists(), "{out}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
    Ended { code, stop, out, list, text: read("conflicts.txt"), proposed: read("steps.proposed") }
}

fn offers_waive(item: &Value) -> bool {
    rows(item, "resolutions").iter().any(|step| get_str(step, "step") == Some("waive"))
}

fn uncertified(item: &Value) -> Option<u64> {
    get_u64(item, "equal_uncertified_rows")
}

/// §1: the items that are left are those that say more than that a row is not certified.
#[test]
fn wp974_rows_that_are_only_not_certified_are_counted_and_not_listed() {
    for standard in STANDARDS {
        let root = test_root(&format!("wp974-beside-{standard}"));
        let ended = run(&root, &refusing("h"), &[], standard, &[]);
        assert_eq!((ended.code, &ended.stop[..]), (1, "conflicts"), "{}", ended.out);
        assert_eq!(ended.kinds(), [EQUAL, "Indeterminate"]);
        assert!(!items(&ended.list).iter().any(offers_waive), "{}", ended.text);
        let numbers: Vec<_> = items(&ended.list).iter().map(uncertified).collect();
        assert_eq!(numbers, [Some(5), Some(5)]);
        assert_eq!(ended.counted(), [5, 1]);
        ended.says(5);
        assert_eq!(get_u64(&ended.list, "gap"), Some(2));
        assert_eq!(ended.proposed, "stay legacy::h()\n");
    }
}

/// §1: such a row can be of an entity that moves. Its `stay` is not proposed either.
#[test]
fn wp974_no_step_is_proposed_for_a_row_that_is_not_listed() {
    let more = format!(
        "{}namespace legacy {{ int v() {{ int n = 1; int a[n]; a[0] = 0; return a[0]; }} }}\n",
        refusing("h")
    );
    let root = test_root("wp974-stay");
    let ended = run(&root, &more, &[], "c++17", &[]);
    assert_eq!(ended.proposed, "stay legacy::h()\n");
    assert_eq!((ended.kinds(), ended.counted()), (vec![EQUAL, "Indeterminate"], [7, 1]));
    assert_eq!(ended.stop, "conflicts", "{}", ended.out);
    ended.says(7);
}

/// §1: the header counts the readers that have such rows, and an item says it of its
/// witness alone.
#[test]
fn wp974_a_reader_without_such_rows_is_not_counted() {
    let other = format!("#include \"dep/bound.h\"\n{}", refusing("k"));
    for standard in STANDARDS {
        let root = test_root(&format!("wp974-two-{standard}"));
        let ended = run(&root, &refusing("h"), &[("o.cpp", &other)], standard, &[]);
        assert_eq!((ended.code, ended.counted()), (1, [5, 1]), "{}", ended.out);
        assert_eq!(ended.stop, "conflicts");
        let of = |file: &str| -> Vec<_> {
            let mine = |item: &&Value| {
                let readers = get_field(item, "readers").unwrap();
                matches!(strings(readers, "first")[..], [one] if one.ends_with(file))
            };
            items(&ended.list).iter().filter(mine).map(uncertified).collect()
        };
        assert_eq!(of("/m.cpp"), [Some(5), Some(5)]);
        assert_eq!(of("/o.cpp"), [None, None]);
        ended.says(5);
    }
}

/// §2: nothing else refuses the reader, and no comparison answered. Its rows are all
/// that the list can say of it.
#[test]
fn wp974_a_reader_with_no_other_cause_keeps_its_rows() {
    for standard in STANDARDS {
        let root = test_root(&format!("wp974-alone-{standard}"));
        let ended = run(&root, "", &[], standard, &[RECORDS]);
        assert_eq!(ended.kinds(), [EQUAL; 3], "{}", ended.out);
        assert!(items(&ended.list).iter().all(offers_waive));
        assert_eq!((ended.code, ended.counted()), (1, [0, 0]));
        assert_eq!(ended.stop, "conflicts", "{}", ended.out);
        ended.says(0);
    }
}

/// §2: Clang compiles both images and emits another text, for the name of the function
/// that moves is in it. That is the one item, as before.
#[test]
fn wp974_what_the_comparison_finds_different_is_the_item() {
    let more = "namespace legacy { const char *said() { return __PRETTY_FUNCTION__; } }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp974-compiled-{standard}"));
        let ended = run(&root, more, &[], standard, &[]);
        assert_eq!((ended.code, ended.kinds()), (1, vec!["compiled"]), "{}", ended.out);
        let [item] = items(&ended.list) else { panic!("{}", ended.text) };
        assert_eq!((id(item).len(), uncertified(item)), (16, None));
        assert_eq!((&ended.stop[..], ended.counted()), ("conflicts", [0, 0]));
        ended.says(0);
    }
}
